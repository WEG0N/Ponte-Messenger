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

/// Uma menção a você ainda não lida (0.1.14): o botão "@" pula até ela.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub struct UnreadMention {
    pub id: String,
    pub ts_ms: f64,
}

/// Menções a você (ou "@todos") entre as `unread` mensagens recebidas mais novas da conversa.
#[tauri::command]
#[specta::specta]
pub(crate) async fn unread_mentions(
    core: State<'_, Core>,
    chat: String,
    unread: u32,
) -> Result<Vec<UnreadMention>, String> {
    if !chat.ends_with("@g.us") || unread == 0 {
        return Ok(vec![]);
    }
    let list = with_db(&core, move |c| {
        ponte_sync::unread_mentions(c, &chat, i64::from(unread))
    })
    .await?;
    #[allow(clippy::cast_precision_loss)]
    Ok(list
        .into_iter()
        .map(|(id, ts)| UnreadMention {
            id,
            ts_ms: ts as f64,
        })
        .collect())
}
