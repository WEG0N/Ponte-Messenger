//! Tradução de mensagens (0.1.14), toda neste computador (MADLAD-400). Desativada por padrão: ativar baixa o modelo
//! (~1,7 GB, conferido por SHA-256) e desativar o apaga. O modelo fica na memória (~2 GB) só enquanto é usado: some
//! três minutos depois da última tradução. Uma tradução por vez; o texto nunca sai do computador.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use ponte_translate::{MODEL_SIZE, Translator};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tauri_specta::Event as _;

use crate::Core;

/// Estado do modelo de tradução, para Configurações.
#[derive(Clone, Debug, Default, Serialize, Deserialize, specta::Type)]
pub struct TranslationState {
    /// O modelo está baixado: dá para traduzir.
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
pub struct TranslationStateEvent(pub TranslationState);

static DOWNLOAD: Mutex<Option<(f64, Option<String>)>> = Mutex::new(None);
static CANCEL: AtomicBool = AtomicBool::new(false);
static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// O modelo carregado (some depois de [`IDLE`] sem uso).
static LOADED: Mutex<Option<Translator>> = Mutex::new(None);
/// Conta as traduções, para saber se houve outra durante a espera antes de descarregar.
static USES: AtomicU64 = AtomicU64::new(0);
const IDLE: Duration = Duration::from_secs(180);
/// Mensagens maiores que isto não são traduzidas (levaria minutos).
const MAX_CHARS: usize = 4000;

fn models_dir(core: &Core) -> std::path::PathBuf {
    core.dir.join("models")
}

fn state(core: &Core) -> TranslationState {
    let d = DOWNLOAD.lock().unwrap_or_else(|p| p.into_inner()).clone();
    TranslationState {
        installed: ponte_translate::installed(&models_dir(core)),
        downloading: d.as_ref().is_some_and(|(_, e)| e.is_none()),
        progress: d.as_ref().map_or(0.0, |(p, _)| *p),
        size: MODEL_SIZE as f64,
        error: d.and_then(|(_, e)| e),
    }
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn translation_state(core: State<'_, Core>) -> Result<TranslationState, String> {
    Ok(state(&core))
}

/// Ativa a tradução: baixa o modelo em segundo plano (o andamento chega por `TranslationStateEvent`).
#[tauri::command]
#[specta::specta]
pub(crate) async fn enable_translation(
    app: AppHandle,
    core: State<'_, Core>,
) -> Result<(), String> {
    {
        let mut d = DOWNLOAD.lock().unwrap_or_else(|p| p.into_inner());
        if d.as_ref().is_some_and(|(_, e)| e.is_none()) {
            return Ok(()); // já baixando
        }
        *d = Some((0.0, None));
    }
    let dir = models_dir(&core);
    if ponte_translate::installed(&dir) {
        *DOWNLOAD.lock().unwrap_or_else(|p| p.into_inner()) = None;
        return Ok(());
    }
    CANCEL.store(false, Ordering::Relaxed);
    tauri::async_runtime::spawn_blocking(move || {
        let mut last = 0.0;
        let r = ponte_translate::download_model(
            &dir,
            |got, total| {
                let p = got as f64 / total.max(1) as f64;
                if p - last >= 0.005 || got >= total {
                    last = p;
                    *DOWNLOAD.lock().unwrap_or_else(|x| x.into_inner()) = Some((p, None));
                    let core = app.state::<Core>();
                    let _ = TranslationStateEvent(state(&core)).emit(&app);
                }
            },
            &CANCEL,
        );
        *DOWNLOAD.lock().unwrap_or_else(|x| x.into_inner()) = match r {
            Ok(()) => None,
            Err(ponte_translate::Error::Cancelled) => None,
            Err(e) => {
                tracing::warn!(erro = %e, "download do modelo de tradução falhou");
                Some((0.0, Some(e.to_string())))
            }
        };
        let core = app.state::<Core>();
        let _ = TranslationStateEvent(state(&core)).emit(&app);
    });
    Ok(())
}

/// Desativa: cancela o download, descarrega e apaga o modelo.
#[tauri::command]
#[specta::specta]
pub(crate) async fn disable_translation(
    app: AppHandle,
    core: State<'_, Core>,
) -> Result<(), String> {
    CANCEL.store(true, Ordering::Relaxed);
    let _guard = BUSY.lock().await;
    *LOADED.lock().unwrap_or_else(|p| p.into_inner()) = None;
    ponte_translate::remove(&models_dir(&core));
    *DOWNLOAD.lock().unwrap_or_else(|p| p.into_inner()) = None;
    let _ = TranslationStateEvent(state(&core)).emit(&app);
    Ok(())
}

/// Língua para a qual traduzir: a da interface.
fn target() -> &'static str {
    if crate::ui_lang::english() {
        "en"
    } else {
        "pt"
    }
}

/// Línguas para "traduzir antes de enviar" (0.1.14), pelos códigos que o modelo usa.
pub const OUTGOING: [&str; 14] = [
    "pt", "en", "es", "fr", "de", "it", "nl", "pl", "ru", "tr", "ar", "hi", "ja", "zh",
];

/// Traduz um texto (de qualquer língua) para a língua do Ponte, ou para `to` (uma de [`OUTGOING`], ao escrever).
/// Nada é guardado: a interface mostra e esquece.
#[tauri::command]
#[specta::specta]
pub(crate) async fn translate_text(
    core: State<'_, Core>,
    text: String,
    to: Option<String>,
) -> Result<String, String> {
    let to: &'static str = match to.as_deref() {
        None => target(),
        Some(code) => OUTGOING
            .iter()
            .copied()
            .find(|c| *c == code)
            .ok_or("língua não disponível")?,
    };
    let dir = models_dir(&core);
    if !ponte_translate::installed(&dir) {
        return Err("ative a tradução em Configurações para baixar o modelo".into());
    }
    if text.trim().is_empty() {
        return Ok(String::new());
    }
    if text.chars().count() > MAX_CHARS {
        return Err("mensagem longa demais para traduzir".into());
    }
    let _guard = BUSY.lock().await;
    CANCEL.store(false, Ordering::Relaxed);
    let out = tauri::async_runtime::spawn_blocking(move || -> Result<String, String> {
        let mut slot = LOADED.lock().unwrap_or_else(|p| p.into_inner());
        if slot.is_none() {
            *slot = Some(Translator::load(&dir).map_err(|e| e.to_string())?);
        }
        let t = slot.as_mut().ok_or("modelo indisponível")?;
        t.translate(&text, to, &CANCEL).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())??;
    // Descarrega depois de um tempo sem uso (o modelo ocupa ~2 GB).
    let n = USES.fetch_add(1, Ordering::Relaxed) + 1;
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(IDLE).await;
        if USES.load(Ordering::Relaxed) == n {
            let _guard = BUSY.lock().await;
            if USES.load(Ordering::Relaxed) == n {
                *LOADED.lock().unwrap_or_else(|p| p.into_inner()) = None;
            }
        }
    });
    Ok(out)
}
