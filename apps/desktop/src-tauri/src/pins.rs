//! Mensagens fixadas (Fase 14b, C11): a faixa no topo da conversa. Fixar e desafixar vão por `message_action`.

use tauri::State;

use crate::Core;
use crate::ipc::with_db;

/// As fixadas ainda no prazo, da mais recente para a mais antiga (até três).
#[tauri::command]
#[specta::specta]
pub(crate) async fn pinned_messages(
    core: State<'_, Core>,
    chat: String,
) -> Result<Vec<ponte_sync::PinnedView>, String> {
    let now = ponte_wa_adapter::now_ms();
    with_db(&core, move |c| ponte_sync::pinned_messages(c, &chat, now)).await
}
