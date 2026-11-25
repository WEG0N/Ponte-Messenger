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
    let file = req.uri().path().trim_start_matches('/').to_owned();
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
        let mime = ponte_sync::media_file_mime(&mut c, &file)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
            .ok_or((StatusCode::NOT_FOUND, "mídia não encontrada".to_owned()))?
            .unwrap_or_else(|| "application/octet-stream".into());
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
    match engine.download_media(&media, dest).await {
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
