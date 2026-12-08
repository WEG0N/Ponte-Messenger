//! Mídia no app (Fase 6): baixar sob demanda para um arquivo cifrado, servir ao WebView pelo protocolo
//! `media://` (com leitura parcial, para o player de vídeo buscar sem carregar tudo) e apagar do disco o que foi
//! apagado na conversa.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use ponte_security::media_file::EncFile;
use tauri::http::{Request, Response, StatusCode};
use tauri::{AppHandle, Manager, UriSchemeResponder};

use crate::Core;

/// Maior trecho entregue por resposta: vídeos grandes são lidos aos pedaços, sem ocupar memória.
pub const MAX_CHUNK: u64 = 4 * 1024 * 1024;

/// Anexos preparados e ainda não enviados (arquivo → tipo): o protocolo `media://` os serve para a prévia e o
/// editor antes de existirem no banco. Só na memória; some ao descartar ou ao fechar o app.
static PREPARED: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, String>>> =
    std::sync::LazyLock::new(Default::default);

fn remember_prepared(p: &PreparedMedia) {
    PREPARED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(p.file.clone(), p.mimetype.clone());
}

/// O anexo preparado foi descartado (ou enviado e já está no banco).
pub fn forget_prepared(file: &str) {
    PREPARED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(file);
}

fn prepared_mime(file: &str) -> Option<String> {
    PREPARED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(file)
        .cloned()
}

pub fn media_dir(core: &Core) -> PathBuf {
    core.dir.join("media")
}

/// URL pela qual o WebView lê o arquivo (no Windows, protocolos próprios usam `http://<nome>.localhost`).
pub fn url_for(file: &str) -> String {
    format!("http://media.localhost/{file}")
}

/// Nome de arquivo gerado pelo app: só hexadecimal (nada de caminhos vindos de fora).
pub fn valid_file_name(f: &str) -> bool {
    !f.is_empty() && f.len() <= 64 && f.chars().all(|c| c.is_ascii_hexdigit())
}

/// Faixa pedida em `Range: bytes=a-b` → (início, fim inclusivo), limitada a `MAX_CHUNK`. `None` = arquivo todo.
pub fn parse_range(header: Option<&str>, len: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(h) = header else {
        return Ok(None);
    };
    let spec = h.trim().strip_prefix("bytes=").ok_or(())?;
    let (a, b) = spec.split_once('-').ok_or(())?;
    let (start, end) = if a.is_empty() {
        // Sufixo: últimos N bytes.
        let n: u64 = b.parse().map_err(|_| ())?;
        (len.saturating_sub(n), len.saturating_sub(1))
    } else {
        let s: u64 = a.parse().map_err(|_| ())?;
        let e: u64 = if b.is_empty() {
            len.saturating_sub(1)
        } else {
            b.parse().map_err(|_| ())?
        };
        (s, e.min(len.saturating_sub(1)))
    };
    if len == 0 || start > end || start >= len {
        return Err(());
    }
    Ok(Some((start, end.min(start + MAX_CHUNK - 1))))
}

fn respond(status: StatusCode, body: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .body(body)
        .unwrap_or_else(|_| Response::new(Vec::new()))
}

/// Protocolo `media://`: responde em segundo plano (leitura e decifração fora da thread da janela).
pub fn handle(app: AppHandle, req: Request<Vec<u8>>, responder: UriSchemeResponder) {
    tauri::async_runtime::spawn(async move {
        let res = serve(&app, &req)
            .await
            .unwrap_or_else(|(s, msg)| respond(s, msg.into_bytes()));
        responder.respond(res);
    });
}

async fn serve(
    app: &AppHandle,
    req: &Request<Vec<u8>>,
) -> Result<Response<Vec<u8>>, (StatusCode, String)> {
    // App travado (K09): nenhuma mídia sai até desbloquear.
    if crate::applock::is_locked() {
        return Err((StatusCode::FORBIDDEN, "app bloqueado".to_owned()));
    }
    let file = req.uri().path().trim_start_matches('/').to_owned();
    // Vídeo da chamada (J03): o quadro mais recente, só na memória.
    if let Some(which) = file.strip_prefix("video/") {
        let frame = crate::calls::latest_frame(which);
        let (seq, jpg) = frame.ok_or((StatusCode::NOT_FOUND, "sem vídeo".to_owned()))?;
        return Response::builder()
            .status(StatusCode::OK)
            .header("Content-Type", "image/jpeg")
            .header("Cache-Control", "no-store")
            .header("X-Frame-Seq", seq.to_string())
            .header("Access-Control-Allow-Origin", "http://tauri.localhost")
            .header("Access-Control-Expose-Headers", "X-Frame-Seq")
            .body(jpg)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()));
    }
    if !valid_file_name(&file) {
        return Err((StatusCode::BAD_REQUEST, "arquivo inválido".into()));
    }
    let range = req
        .headers()
        .get("range")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let core = app.state::<Core>();
    let (db, key) = {
        let s = core.session.read().await;
        (s.db.clone(), s.key.clone())
    };
    let db = db.map_err(|e| (StatusCode::SERVICE_UNAVAILABLE, e))?;
    let key = key.ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "chave indisponível".to_owned(),
    ))?;
    let path = media_dir(&core).join(&file);
    tauri::async_runtime::spawn_blocking(move || {
        let mut c = db
            .conn()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        let known = ponte_sync::media_file_mime(&mut c, &file)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
        // Anexo ainda não enviado: não está no banco, mas a prévia e o editor precisam dele.
        let mime = match known {
            Some(m) => m.unwrap_or_else(|| "application/octet-stream".into()),
            None => prepared_mime(&file)
                .ok_or((StatusCode::NOT_FOUND, "mídia não encontrada".to_owned()))?,
        };
        drop(c);
        let io = |e: std::io::Error| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
        let mut f = EncFile::open(&path, &key, &file).map_err(io)?;
        let len = f.len().map_err(io)?;
        let r = parse_range(range.as_deref(), len).map_err(|()| {
            (
                StatusCode::RANGE_NOT_SATISFIABLE,
                "faixa inválida".to_owned(),
            )
        })?;
        let (start, end, status) = match r {
            Some((s, e)) => (s, e, StatusCode::PARTIAL_CONTENT),
            // Sem Range: arquivos pequenos inteiros; grandes, o primeiro trecho (o player pede o resto).
            None if len <= MAX_CHUNK => (0, len.saturating_sub(1), StatusCode::OK),
            None => (0, MAX_CHUNK - 1, StatusCode::PARTIAL_CONTENT),
        };
        let n = if len == 0 { 0 } else { end - start + 1 };
        let mut buf = vec![0u8; usize::try_from(n).unwrap_or(0)];
        f.seek(SeekFrom::Start(start)).map_err(io)?;
        f.read_exact(&mut buf).map_err(io)?;
        let mut b = Response::builder()
            .status(status)
            .header("Content-Type", mime)
            .header("Accept-Ranges", "bytes")
            .header("Cache-Control", "no-store")
            // A interface gera a miniatura em canvas: precisa ler a imagem/vídeo sem "contaminar" o canvas.
            .header("Access-Control-Allow-Origin", "http://tauri.localhost")
            .header("Content-Length", n.to_string());
        if status == StatusCode::PARTIAL_CONTENT {
            b = b.header("Content-Range", format!("bytes {start}-{end}/{len}"));
        }
        b.body(buf)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
}

/// Garante a mídia da mensagem no disco (cifrada); devolve o nome do arquivo.
pub async fn ensure_downloaded(core: &Core, jid: &str, id: &str) -> Result<String, String> {
    let (j, i) = (jid.to_owned(), id.to_owned());
    let (media, local) = crate::ipc::with_db(core, move |c| ponte_sync::media_ref(c, &j, &i))
        .await?
        .ok_or("esta mensagem não tem mídia")?;
    let dir = media_dir(core);
    if let Some(f) = local
        && dir.join(&f).exists()
    {
        return Ok(f);
    }
    let (engine, key) = {
        let s = core.session.read().await;
        (s.engine.clone(), s.key.clone())
    };
    let engine = engine.ok_or("nenhum motor ativo")?;
    let key = key.ok_or("chave indisponível")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = hex::encode(rand::random::<[u8; 16]>());
    let path = dir.join(&file);
    let dest = EncFile::create(&path, &key, &file).map_err(|e| e.to_string())?;
    let first = engine.download_media(&media, dest).await;
    let result = match first {
        Ok(f) => Ok(f),
        // Expirada no servidor (D16): pede ao aparelho de origem que envie de novo e tenta uma vez mais.
        Err(e) if !media.media_key.is_empty() => {
            let _ = std::fs::remove_file(&path);
            let (j, i) = (jid.to_owned(), id.to_owned());
            let origin = crate::ipc::with_db(core, move |c| ponte_sync::message_origin(c, &j, &i))
                .await?
                .ok_or_else(|| e.to_string())?;
            let new_path = engine
                .recover_media(jid, id, origin.0, origin.1.as_deref(), &media.media_key)
                .await
                .map_err(|_| e.to_string())?
                .ok_or("a mídia não está mais disponível no celular")?;
            let (j, i, np) = (jid.to_owned(), id.to_owned(), new_path.clone());
            crate::ipc::with_db(core, move |c| ponte_sync::set_media_path(c, &j, &i, &np)).await?;
            let mut again = media.clone();
            again.direct_path = new_path;
            let dest = EncFile::create(&path, &key, &file).map_err(|e| e.to_string())?;
            engine.download_media(&again, dest).await
        }
        Err(e) => Err(e),
    };
    match result {
        Ok(_) => {
            let (j, i, f) = (jid.to_owned(), id.to_owned(), file.clone());
            crate::ipc::with_db(core, move |c| ponte_sync::set_media_file(c, &j, &i, &f)).await?;
            Ok(file)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&path);
            Err(e.to_string())
        }
    }
}

/// Cópia decifrada em `dest_dir` (por exemplo, Downloads), com nome livre de conflito. Devolve o caminho.
pub fn export_copy(
    src: &Path,
    key: &ponte_security::MasterKey,
    file: &str,
    dest_dir: &Path,
    name: &str,
) -> std::io::Result<PathBuf> {
    let clean: String = name
        .chars()
        .map(|c| {
            if "\\/:*?\"<>|".contains(c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = if clean.trim().is_empty() {
        file.to_owned()
    } else {
        clean
    };
    let (stem, ext) = match clean.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_owned(), format!(".{e}")),
        _ => (clean.clone(), String::new()),
    };
    let mut out = dest_dir.join(&clean);
    let mut k = 1;
    while out.exists() {
        out = dest_dir.join(format!("{stem} ({k}){ext}"));
        k += 1;
    }
    let mut f = EncFile::open(src, key, file)?;
    let mut w = std::fs::File::create(&out)?;
    std::io::copy(&mut f, &mut w)?;
    w.sync_all()?;
    Ok(out)
}

/// Apaga do disco os arquivos de mídias apagadas na conversa.
pub async fn sweep_trash(core: &Core) {
    let dir = media_dir(core);
    match crate::ipc::with_db(core, ponte_sync::take_media_trash).await {
        Ok(files) => {
            for f in files.into_iter().filter(|f| valid_file_name(f)) {
                let _ = std::fs::remove_file(dir.join(f));
            }
        }
        Err(e) => tracing::debug!(erro = %e, "lixeira de mídia indisponível"),
    }
}

/// Arquivo escolhido para enviar, já copiado (cifrado) para a pasta de mídia.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct PreparedMedia {
    pub file: String,
    pub url: String,
    pub kind: ponte_core_domain::chat::MessageKind,
    pub mimetype: String,
    pub name: String,
    pub size: f64,
    /// Um GIF convertido em vídeo (D04): vai como GIF (loop, sem som).
    pub gif: bool,
}

/// Maior GIF aceito para converter em vídeo.
const GIF_MAX_BYTES: u64 = 32 * 1024 * 1024;

/// Limite de tamanho do WhatsApp para arquivos (2 GB).
pub const MAX_SEND: u64 = 2 * 1024 * 1024 * 1024;

/// Tipo de mensagem e de conteúdo pela extensão. Formatos que o celular talvez não toque vão como documento.
pub fn classify_path(path: &Path) -> (ponte_core_domain::chat::MessageKind, &'static str) {
    use ponte_core_domain::chat::MessageKind as K;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => (K::Image, "image/jpeg"),
        "png" => (K::Image, "image/png"),
        "webp" => (K::Image, "image/webp"),
        "mp4" | "m4v" => (K::Video, "video/mp4"),
        "mp3" => (K::Audio, "audio/mpeg"),
        "ogg" | "opus" => (K::Audio, "audio/ogg; codecs=opus"),
        "m4a" | "aac" => (K::Audio, "audio/mp4"),
        "pdf" => (K::Document, "application/pdf"),
        "gif" => (K::Document, "image/gif"),
        "txt" => (K::Document, "text/plain"),
        "zip" => (K::Document, "application/zip"),
        "docx" => (
            K::Document,
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        ),
        "xlsx" => (
            K::Document,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
        "pptx" => (
            K::Document,
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        ),
        _ => (K::Document, "application/octet-stream"),
    }
}

/// Copia o arquivo escolhido para a pasta de mídia, cifrado, em fluxo (memória constante).
pub fn prepare(
    path: &Path,
    dir: &Path,
    key: &ponte_security::MasterKey,
) -> Result<PreparedMedia, String> {
    let p = prepare_file(path, dir, key)?;
    remember_prepared(&p);
    Ok(p)
}

fn prepare_file(
    path: &Path,
    dir: &Path,
    key: &ponte_security::MasterKey,
) -> Result<PreparedMedia, String> {
    let meta =
        std::fs::metadata(path).map_err(|e| format!("não foi possível ler o arquivo: {e}"))?;
    if !meta.is_file() {
        return Err("escolha um arquivo".into());
    }
    if meta.len() == 0 {
        return Err("o arquivo está vazio".into());
    }
    if meta.len() > MAX_SEND {
        return Err("o arquivo passa do limite de 2 GB".into());
    }
    let (kind, mime) = classify_path(path);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let file = hex::encode(rand::random::<[u8; 16]>());
    let dest = dir.join(&file);
    // GIF (D04): vira vídeo MP4 sem som, como o WhatsApp manda. Se não converter, vai como documento.
    #[cfg(windows)]
    if mime == "image/gif"
        && meta.len() <= GIF_MAX_BYTES
        && let Ok(gif) = std::fs::read(path)
        && let Ok(v) = ponte_video::gif::gif_to_mp4(&gif, &dir.join(format!("{file}.tmp.mp4")))
    {
        let write = || -> std::io::Result<()> {
            use std::io::Write;
            let mut enc = EncFile::create(&dest, key, &file)?;
            enc.write_all(&v.mp4)?;
            enc.sync()
        };
        write().map_err(|e| {
            let _ = std::fs::remove_file(&dest);
            e.to_string()
        })?;
        return Ok(PreparedMedia {
            url: url_for(&file),
            file,
            kind: ponte_core_domain::chat::MessageKind::Video,
            mimetype: "video/mp4".into(),
            name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            size: v.mp4.len() as f64,
            gif: true,
        });
    }
    let copy = || -> std::io::Result<u64> {
        let mut src = std::io::BufReader::with_capacity(256 * 1024, std::fs::File::open(path)?);
        let mut enc =
            std::io::BufWriter::with_capacity(256 * 1024, EncFile::create(&dest, key, &file)?);
        let n = std::io::copy(&mut src, &mut enc)?;
        enc.into_inner().map_err(|e| e.into_error())?.sync()?;
        Ok(n)
    };
    let n = copy().map_err(|e| {
        let _ = std::fs::remove_file(&dest);
        e.to_string()
    })?;
    Ok(PreparedMedia {
        url: url_for(&file),
        file,
        kind,
        mimetype: mime.to_owned(),
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        size: n as f64,
        gif: false,
    })
}

/// Imagem colada da área de transferência (C27): os bytes vão direto para um arquivo cifrado.
pub fn prepare_bytes(
    name: &str,
    bytes: &[u8],
    dir: &Path,
    key: &ponte_security::MasterKey,
) -> Result<PreparedMedia, String> {
    let p = prepare_bytes_file(name, bytes, dir, key)?;
    remember_prepared(&p);
    Ok(p)
}

fn prepare_bytes_file(
    name: &str,
    bytes: &[u8],
    dir: &Path,
    key: &ponte_security::MasterKey,
) -> Result<PreparedMedia, String> {
    use std::io::Write;
    if bytes.is_empty() || bytes.len() > 16 * 1024 * 1024 {
        return Err("arquivo vazio ou grande demais (até 16 MB)".into());
    }
    let (kind, mime) = classify_path(Path::new(name));
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let file = hex::encode(rand::random::<[u8; 16]>());
    let dest = dir.join(&file);
    let write = || -> std::io::Result<()> {
        let mut enc = EncFile::create(&dest, key, &file)?;
        enc.write_all(bytes)?;
        enc.sync()
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&dest);
        e.to_string()
    })?;
    Ok(PreparedMedia {
        url: url_for(&file),
        file,
        kind,
        mimetype: mime.to_owned(),
        name: name.to_owned(),
        size: bytes.len() as f64,
        gif: false,
    })
}

/// Seletor de arquivos nativo do Windows (vários de uma vez). Lista vazia = cancelado.
#[cfg(windows)]
/// O que o seletor de arquivos mostra.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PickFilter {
    All,
    Media,
    Images,
}

pub fn pick_files_blocking(
    owner: Option<isize>,
    filter: PickFilter,
) -> Result<Vec<String>, String> {
    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
        CoInitializeEx, CoTaskMemFree, CoUninitialize,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FileOpenDialog,
        IFileOpenDialog, SIGDN_FILESYSPATH,
    };
    use windows::core::{HRESULT, w};
    let s = |e: windows::core::Error| e.to_string();
    // SAFETY: chamadas COM numa thread própria (inicializada como STA aqui e finalizada no fim); os ponteiros
    // devolvidos pelo diálogo são liberados com CoTaskMemFree.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let result = (|| {
            let dlg: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(s)?;
            let opts = dlg.GetOptions().map_err(s)?;
            dlg.SetOptions(opts | FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM)
                .map_err(s)?;
            let _ = dlg.SetTitle(w!("Anexar arquivos"));
            let images = w!("*.jpg;*.jpeg;*.png;*.webp;*.gif;*.bmp;*.heic");
            let media = w!(
                "*.jpg;*.jpeg;*.png;*.webp;*.gif;*.bmp;*.heic;*.mp4;*.mov;*.m4v;*.webm;*.avi;*.mkv;*.3gp"
            );
            let spec = match filter {
                PickFilter::All => None,
                PickFilter::Media => Some(COMDLG_FILTERSPEC {
                    pszName: w!("Fotos e vídeos"),
                    pszSpec: media,
                }),
                PickFilter::Images => Some(COMDLG_FILTERSPEC {
                    pszName: w!("Imagens"),
                    pszSpec: images,
                }),
            };
            if let Some(spec) = spec {
                dlg.SetFileTypes(&[spec]).map_err(s)?;
            }
            let hwnd = owner.map(|h| HWND(h as *mut core::ffi::c_void));
            if let Err(e) = dlg.Show(hwnd) {
                if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                    return Ok(vec![]);
                }
                return Err(e.to_string());
            }
            let items = dlg.GetResults().map_err(s)?;
            let mut out = vec![];
            for i in 0..items.GetCount().map_err(s)? {
                let p = items
                    .GetItemAt(i)
                    .map_err(s)?
                    .GetDisplayName(SIGDN_FILESYSPATH)
                    .map_err(s)?;
                out.push(p.to_string().map_err(|e| e.to_string())?);
                CoTaskMemFree(Some(p.0 as *const core::ffi::c_void));
            }
            Ok(out)
        })();
        CoUninitialize();
        result
    }
}

/// Foto de perfil (E03): guardada cifrada e reaproveitada por 24 h; no máximo 3 buscas ao mesmo tempo.
pub async fn avatar_url(core: &Core, jid: &str) -> Result<Option<String>, String> {
    static LIMIT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);
    let j = jid.to_owned();
    let now = ponte_wa_adapter::now_ms();
    if let Some(cached) = crate::ipc::with_db(core, move |c| ponte_sync::avatar(c, &j, now)).await?
    {
        return Ok(cached.map(|f| url_for(&f)));
    }
    // Ritmo de busca no servidor: acima do limite, fica com as iniciais por enquanto (sem guardar "sem foto").
    if crate::limits::AVATAR_MINUTE.take(now).is_err() {
        return Ok(None);
    }
    let _permit = LIMIT.acquire().await.map_err(|e| e.to_string())?;
    let (engine, key) = {
        let s = core.session.read().await;
        (s.engine.clone(), s.key.clone())
    };
    let (engine, key) = (
        engine.ok_or("nenhum motor ativo")?,
        key.ok_or("chave indisponível")?,
    );
    let bytes = match engine.profile_picture(jid).await {
        Ok(b) => b,
        // Sem conexão: tenta de novo mais tarde, sem guardar "sem foto".
        Err(ponte_wa_adapter::EngineError::Offline | ponte_wa_adapter::EngineError::NotRunning) => {
            return Ok(None);
        }
        Err(e) => return Err(e.to_string()),
    };
    let file = match bytes {
        Some(b) => {
            let dir = media_dir(core);
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let file = hex::encode(rand::random::<[u8; 16]>());
            let path = dir.join(&file);
            let f2 = file.clone();
            tauri::async_runtime::spawn_blocking(move || -> std::io::Result<()> {
                use std::io::Write;
                let mut enc = EncFile::create(&path, &key, &f2)?;
                enc.write_all(&b)?;
                enc.sync()
            })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
            Some(file)
        }
        None => None,
    };
    let (j, f) = (jid.to_owned(), file.clone());
    crate::ipc::with_db(core, move |c| {
        ponte_sync::set_avatar(c, &j, f.as_deref(), now)
    })
    .await?;
    Ok(file.map(|f| url_for(&f)))
}

/// Extensão sugerida a partir do tipo de conteúdo (para salvar sem nome original).
pub fn ext_for(mime: Option<&str>) -> &'static str {
    match mime.unwrap_or("").split(';').next().unwrap_or("") {
        "image/jpeg" => ".jpg",
        "image/png" => ".png",
        "image/webp" => ".webp",
        "video/mp4" => ".mp4",
        "audio/ogg" => ".ogg",
        "audio/mpeg" => ".mp3",
        "audio/mp4" => ".m4a",
        "application/pdf" => ".pdf",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range(None, 100), Ok(None));
        assert_eq!(parse_range(Some("bytes=0-9"), 100), Ok(Some((0, 9))));
        assert_eq!(parse_range(Some("bytes=90-"), 100), Ok(Some((90, 99))));
        assert_eq!(parse_range(Some("bytes=-10"), 100), Ok(Some((90, 99))));
        assert_eq!(parse_range(Some("bytes=50-500"), 100), Ok(Some((50, 99))));
        assert!(parse_range(Some("bytes=100-"), 100).is_err());
        assert!(parse_range(Some("itens=0-1"), 100).is_err());
        // Trecho limitado para não ocupar memória com arquivos grandes.
        let big = 2 * 1024 * 1024 * 1024;
        assert_eq!(
            parse_range(Some("bytes=0-"), big),
            Ok(Some((0, MAX_CHUNK - 1)))
        );
    }

    #[test]
    fn prepared_attachments_are_servable_until_discarded() {
        let key = ponte_security::MasterKey::generate();
        let dir = std::env::temp_dir().join(format!("ponte-prep-{}", std::process::id()));
        // O tipo vem da extensão; o conteúdo não importa aqui.
        let p = prepare_bytes("print.png", b"conteudo de teste", &dir, &key).unwrap();
        assert_eq!(prepared_mime(&p.file).as_deref(), Some(p.mimetype.as_str()));
        assert!(p.url.ends_with(&p.file));
        forget_prepared(&p.file);
        assert!(prepared_mime(&p.file).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_names_and_export() {
        assert!(valid_file_name("0a1b2c"));
        assert!(!valid_file_name("../app.db"));
        assert!(!valid_file_name(""));
        let key = ponte_security::MasterKey::generate();
        let dir = std::env::temp_dir().join(format!("ponte-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("abc123");
        {
            use std::io::Write;
            let mut f = EncFile::create(&src, &key, "abc123").unwrap();
            f.write_all(b"conteudo do documento").unwrap();
        }
        let a = export_copy(&src, &key, "abc123", &dir, "rel:atório.pdf").unwrap();
        let b = export_copy(&src, &key, "abc123", &dir, "rel:atório.pdf").unwrap();
        assert_eq!(std::fs::read(&a).unwrap(), b"conteudo do documento");
        assert!(a.ends_with("rel_atório.pdf") && b.ends_with("rel_atório (1).pdf"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Corta um vídeo preparado e ainda não enviado (0.1.14): `start_ms`..`end_ms`, com ou sem som. Devolve um novo
/// preparado (o original continua lá; a interface descarta o que não for enviado). O vídeo passa decifrado por dois
/// arquivos temporários na pasta da conta, apagados ao sair, como na conversão de GIF.
#[tauri::command]
#[specta::specta]
pub(crate) async fn trim_prepared_video(
    core: tauri::State<'_, Core>,
    file: String,
    name: String,
    start_ms: f64,
    end_ms: f64,
    mute: bool,
) -> Result<PreparedMedia, String> {
    if !valid_file_name(&file) {
        return Err("arquivo inválido".into());
    }
    if !(start_ms >= 0.0 && end_ms > start_ms + 500.0) {
        return Err("o trecho escolhido é curto demais".into());
    }
    let key = core
        .session
        .read()
        .await
        .key
        .clone()
        .ok_or("chave indisponível")?;
    let dir = media_dir(&core);
    let tmp = core.dir.join("tmp");
    tauri::async_runtime::spawn_blocking(move || -> Result<PreparedMedia, String> {
        trim_blocking(
            &dir,
            &tmp,
            &key,
            &file,
            &name,
            start_ms as u64,
            end_ms as u64,
            mute,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn trim_blocking(
    dir: &Path,
    tmp: &Path,
    key: &ponte_security::MasterKey,
    file: &str,
    name: &str,
    start_ms: u64,
    end_ms: u64,
    mute: bool,
) -> Result<PreparedMedia, String> {
    struct Gone(PathBuf);
    impl Drop for Gone {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    std::fs::create_dir_all(tmp).map_err(|e| e.to_string())?;
    let n = hex::encode(rand::random::<[u8; 8]>());
    let input = Gone(tmp.join(format!("corte-{n}-in.mp4")));
    let output = Gone(tmp.join(format!("corte-{n}-out.mp4")));
    {
        let mut src = EncFile::open(&dir.join(file), key, file).map_err(|e| e.to_string())?;
        let mut dst = std::fs::File::create(&input.0).map_err(|e| e.to_string())?;
        std::io::copy(&mut src, &mut dst).map_err(|e| e.to_string())?;
    }
    ponte_video::trim::trim(
        &input.0,
        &output.0,
        ponte_video::trim::TrimOpts {
            start_ms,
            end_ms,
            mute,
        },
    )
    .map_err(|e| {
        tracing::warn!(erro = %e, "corte de vídeo falhou");
        "não deu para cortar este vídeo".to_owned()
    })?;
    let bytes = std::fs::read(&output.0).map_err(|e| e.to_string())?;
    let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
    prepare_bytes(&format!("{stem}.mp4"), &bytes, dir, key)
}

#[cfg(not(windows))]
#[allow(clippy::too_many_arguments)]
fn trim_blocking(
    _dir: &Path,
    _tmp: &Path,
    _key: &ponte_security::MasterKey,
    _file: &str,
    _name: &str,
    _start_ms: u64,
    _end_ms: u64,
    _mute: bool,
) -> Result<PreparedMedia, String> {
    Err("cortar vídeo só no Windows".into())
}
