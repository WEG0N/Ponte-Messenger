//! Transcrição de mensagens de voz (D08), toda neste computador (Whisper). Desativada por padrão: ativar baixa o
//! modelo oficial (~141 MB, conferido por SHA-256) e desativar o apaga. O modelo só fica na memória durante uma
//! transcrição, e uma de cada vez.

use std::io::Read;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use ponte_transcribe::{MODEL_FILE, MODEL_SIZE};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_specta::Event as _;

use crate::Core;
use crate::ipc::{ChatsChangedEvent, with_db};

/// Andamento do download do modelo.
#[derive(Clone, Debug, Default, Serialize, Deserialize, specta::Type)]
pub struct TranscriptionState {
    /// O processador tem as instruções necessárias (AVX2).
    pub supported: bool,
    /// O modelo está baixado: dá para transcrever.
    pub installed: bool,
    pub downloading: bool,
    /// 0 a 1, durante o download.
    pub progress: f64,
    /// Tamanho do modelo, em bytes (para avisar antes de baixar).
    pub size: f64,
    pub error: Option<String>,
}

/// Emitido durante o download e quando ele termina (com sucesso ou erro).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct TranscriptionStateEvent(pub TranscriptionState);

static DOWNLOAD: Mutex<Option<(f64, Option<String>)>> = Mutex::new(None);
static CANCEL: AtomicBool = AtomicBool::new(false);
static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn models_dir(core: &Core) -> std::path::PathBuf {
    core.dir.join("models")
}

fn state(core: &Core) -> TranscriptionState {
    let d = DOWNLOAD.lock().unwrap_or_else(|p| p.into_inner()).clone();
    TranscriptionState {
        supported: ponte_transcribe::cpu_supported(),
        installed: models_dir(core).join(MODEL_FILE).is_file(),
        downloading: d.as_ref().is_some_and(|(_, e)| e.is_none()),
        progress: d.as_ref().map_or(0.0, |(p, _)| *p),
        size: MODEL_SIZE as f64,
        error: d.and_then(|(_, e)| e),
    }
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn transcription_state(
    core: State<'_, Core>,
) -> Result<TranscriptionState, String> {
    Ok(state(&core))
}

/// Ativa a transcrição: baixa o modelo em segundo plano (o andamento chega por `TranscriptionStateEvent`).
#[tauri::command]
#[specta::specta]
pub(crate) async fn enable_transcription(
    app: AppHandle,
    core: State<'_, Core>,
) -> Result<(), String> {
    if !ponte_transcribe::cpu_supported() {
        return Err(
            "este processador não tem as instruções AVX2 necessárias para transcrever".into(),
        );
    }
    {
        let mut d = DOWNLOAD.lock().unwrap_or_else(|p| p.into_inner());
        if d.as_ref().is_some_and(|(_, e)| e.is_none()) {
            return Ok(()); // já baixando
        }
        *d = Some((0.0, None));
    }
    if models_dir(&core).join(MODEL_FILE).is_file() {
        *DOWNLOAD.lock().unwrap_or_else(|p| p.into_inner()) = None;
        return Ok(());
    }
    CANCEL.store(false, Ordering::Relaxed);
    let dir = models_dir(&core);
    tauri::async_runtime::spawn_blocking(move || {
        let mut last = 0.0;
        let r = ponte_transcribe::download_model(
            &dir,
            |got, total| {
                let p = got as f64 / total.max(1) as f64;
                if p - last >= 0.01 || got >= total {
                    last = p;
                    *DOWNLOAD.lock().unwrap_or_else(|x| x.into_inner()) = Some((p, None));
                    let core = app.state::<Core>();
                    let _ = TranscriptionStateEvent(state(&core)).emit(&app);
                }
            },
            &CANCEL,
        );
        *DOWNLOAD.lock().unwrap_or_else(|x| x.into_inner()) = match r {
            Ok(_) => None,
            Err(e) => {
                tracing::warn!(erro = %e, "download do modelo de transcrição falhou");
                Some((0.0, Some(e.to_string())))
            }
        };
        let core = app.state::<Core>();
        let _ = TranscriptionStateEvent(state(&core)).emit(&app);
    });
    Ok(())
}

/// Desativa: cancela o download, se houver, e apaga o modelo. As transcrições já feitas continuam nas mensagens.
#[tauri::command]
#[specta::specta]
pub(crate) async fn disable_transcription(
    app: AppHandle,
    core: State<'_, Core>,
) -> Result<(), String> {
    CANCEL.store(true, Ordering::Relaxed);
    let _guard = BUSY.lock().await;
    let dir = models_dir(&core);
    for f in [MODEL_FILE.to_owned(), format!("{MODEL_FILE}.part")] {
        let p = dir.join(f);
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| format!("não deu para apagar o modelo: {e}"))?;
        }
    }
    *DOWNLOAD.lock().unwrap_or_else(|p| p.into_inner()) = None;
    let _ = TranscriptionStateEvent(state(&core)).emit(&app);
    Ok(())
}

/// Transcreve uma mensagem de voz ou de áudio (baixa a mídia se preciso) e guarda o texto na mensagem.
#[tauri::command]
#[specta::specta]
pub(crate) async fn transcribe_message(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    id: String,
) -> Result<String, String> {
    let model = models_dir(&core).join(MODEL_FILE);
    if !model.is_file() {
        return Err("ative a transcrição em Configurações para baixar o modelo".into());
    }
    let (j, i) = (jid.clone(), id.clone());
    let (media, _) = with_db(&core, move |c| ponte_sync::media_ref(c, &j, &i))
        .await?
        .ok_or("esta mensagem não tem áudio")?;
    if !matches!(
        media.kind,
        ponte_core_domain::chat::MessageKind::VoiceNote
            | ponte_core_domain::chat::MessageKind::Audio
    ) {
        return Err("só dá para transcrever mensagens de voz".into());
    }
    if media.file_length > 32 * 1024 * 1024 {
        return Err("áudio grande demais para transcrever".into());
    }
    let file = crate::media::ensure_downloaded(&core, &jid, &id).await?;
    let key = core
        .session
        .read()
        .await
        .key
        .clone()
        .ok_or("chave indisponível")?;
    let path = crate::media::media_dir(&core).join(&file);
    // Uma transcrição de cada vez (o Whisper usa vários núcleos e ~300 MB enquanto roda).
    let _guard = BUSY.lock().await;
    let text = tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        let mut f = ponte_security::media_file::EncFile::open(&path, &key, &file)
            .map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        let pcm = ponte_transcribe::decode_voice(&bytes).map_err(|e| e.to_string())?;
        ponte_transcribe::transcribe(&model, &pcm, None).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    let text = if text.trim().is_empty() {
        "(sem fala reconhecida)".to_owned()
    } else {
        text
    };
    let (j, i, t) = (jid, id, text.clone());
    with_db(&core, move |c| {
        ponte_sync::set_transcript(c, &j, &i, &t, ponte_wa_adapter::now_ms())
    })
    .await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(text)
}

/// Salva uma mensagem de voz (ou áudio em OGG/Opus) como MP3 na pasta Downloads e mostra no Explorador (0.1.14).
/// Áudios que já vêm em outro formato (MP3, M4A…) são salvos como estão. Devolve o caminho.
#[tauri::command]
#[specta::specta]
pub(crate) async fn save_voice_mp3(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    id: String,
) -> Result<String, String> {
    let (j, i) = (jid.clone(), id.clone());
    let (media, _) = with_db(&core, move |c| ponte_sync::media_ref(c, &j, &i))
        .await?
        .ok_or("esta mensagem não tem áudio")?;
    if !matches!(
        media.kind,
        ponte_core_domain::chat::MessageKind::VoiceNote
            | ponte_core_domain::chat::MessageKind::Audio
    ) {
        return Err("esta mensagem não é um áudio".into());
    }
    let file = crate::media::ensure_downloaded(&core, &jid, &id).await?;
    let key = core
        .session
        .read()
        .await
        .key
        .clone()
        .ok_or("chave indisponível")?;
    let path = crate::media::media_dir(&core).join(&file);
    let downloads = app.path().download_dir().map_err(|e| e.to_string())?;
    let stamp = id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(8)
        .collect::<String>();
    let out =
        tauri::async_runtime::spawn_blocking(move || -> Result<std::path::PathBuf, String> {
            let mut f = ponte_security::media_file::EncFile::open(&path, &key, &file)
                .map_err(|e| e.to_string())?;
            let mut bytes = Vec::new();
            f.read_to_end(&mut bytes).map_err(|e| e.to_string())?;
            if !bytes.starts_with(b"OggS") {
                return Err("este áudio já está num formato comum: use Salvar".into());
            }
            // 48 kHz, até 3 horas.
            let pcm = ponte_transcribe::decode_opus(&bytes, 48_000, 3 * 3600)
                .map_err(|e| e.to_string())?;
            #[allow(clippy::cast_possible_truncation)]
            let pcm: Vec<i16> = pcm
                .iter()
                .map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16)
                .collect();
            let out = crate::reports::unique(&downloads, &format!("Mensagem de voz {stamp}.mp3"));
            #[cfg(windows)]
            ponte_video::mp3::write_mp3(&pcm, 48_000, &out).map_err(|e| e.to_string())?;
            Ok(out)
        })
        .await
        .map_err(|e| e.to_string())??;
    crate::reports::reveal(&out);
    Ok(out.display().to_string())
}
