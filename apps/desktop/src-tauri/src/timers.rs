//! Mensagens temporárias (Fase 14b, C15): ler e mudar o temporizador da conversa e apagar daqui as mensagens que
//! venceram (a cada 30 s e logo ao abrir).

use std::time::Duration;

use tauri::{AppHandle, Manager, State};
use tauri_specta::Event as _;

use crate::Core;
use crate::ipc::{engine, with_db};

/// Temporizador da conversa em segundos (0 = desligado).
#[tauri::command]
#[specta::specta]
pub(crate) async fn chat_timer(core: State<'_, Core>, chat: String) -> Result<u32, String> {
    with_db(&core, move |c| ponte_sync::chat_timer(c, &chat)).await
}

/// Liga ou desliga as mensagens temporárias: 0, 24 h, 7 dias ou 90 dias.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_chat_timer(
    core: State<'_, Core>,
    chat: String,
    secs: u32,
) -> Result<(), String> {
    ponte_core_domain::Jid::parse(&chat).map_err(|_| "conversa inválida".to_owned())?;
    if !ponte_core_domain::privacy::valid_timer(secs) {
        return Err("temporizador inválido".into());
    }
    engine(&core)
        .await?
        .set_chat_timer(&chat, secs)
        .await
        .map_err(|e| e.to_string())
}

/// Varredura das mensagens vencidas, enquanto o app roda.
pub(crate) fn schedule(app: &AppHandle) {
    let h = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            sweep(&h).await;
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    });
}

async fn sweep(app: &AppHandle) {
    let core = app.state::<Core>();
    let now = ponte_wa_adapter::now_ms();
    // Bloqueado ou sem conta: sem banco, nada a fazer.
    let Ok(n) = with_db(&core, move |c| ponte_sync::expire_due(c, now, 500)).await else {
        return;
    };
    if n > 0 {
        tracing::debug!(mensagens = n, "mensagens temporárias vencidas apagadas");
        let _ = crate::ipc::ChatsChangedEvent.emit(app);
        crate::media::sweep_trash(&core).await;
    }
}
