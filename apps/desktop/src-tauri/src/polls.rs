//! Enquetes (Fase 14b, C17): criar, votar e ver o resultado.

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::Core;
use crate::ipc::{engine, with_db};

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct PollVoter {
    pub jid: String,
    pub name: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct PollOption {
    pub name: String,
    pub voters: Vec<PollVoter>,
    /// Esta conta escolheu esta opção.
    pub mine: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct PollInfo {
    pub question: String,
    /// Pode marcar mais de uma opção.
    pub multiple: bool,
    pub options: Vec<PollOption>,
    /// Quantas pessoas votaram.
    pub voters: u32,
}

fn valid_chat(chat: &str) -> Result<(), String> {
    ponte_core_domain::Jid::parse(chat)
        .map(|_| ())
        .map_err(|_| "conversa inválida".to_owned())
}

/// Cria e envia uma enquete; devolve o id da mensagem.
#[tauri::command]
#[specta::specta]
pub(crate) async fn send_poll(
    core: State<'_, Core>,
    chat: String,
    question: String,
    options: Vec<String>,
    multiple: bool,
) -> Result<String, String> {
    valid_chat(&chat)?;
    let options =
        ponte_wa_adapter::validate_poll(&question, &options).map_err(|e| e.to_string())?;
    engine(&core)
        .await?
        .create_poll(&chat, &question, &options, if multiple { 0 } else { 1 })
        .await
        .map_err(|e| e.to_string())
}

/// Vota (ou muda o voto); lista vazia tira o voto.
#[tauri::command]
#[specta::specta]
pub(crate) async fn vote_poll(
    core: State<'_, Core>,
    chat: String,
    id: String,
    options: Vec<String>,
) -> Result<(), String> {
    valid_chat(&chat)?;
    if options.len() > ponte_wa_adapter::POLL_MAX_OPTIONS {
        return Err("opção da enquete inválida".into());
    }
    engine(&core)
        .await?
        .vote_poll(&chat, &id, &options)
        .await
        .map_err(|e| e.to_string())
}

/// A enquete com o resultado; `None` se ainda não chegou.
#[tauri::command]
#[specta::specta]
pub(crate) async fn poll_view(
    core: State<'_, Core>,
    chat: String,
    id: String,
) -> Result<Option<PollInfo>, String> {
    let v = with_db(&core, move |c| ponte_sync::poll_view(c, &chat, &id)).await?;
    Ok(v.map(|p| PollInfo {
        question: p.question,
        multiple: p.selectable != 1,
        voters: p.voters,
        options: p
            .options
            .into_iter()
            .map(|o| PollOption {
                name: o.name,
                mine: o.mine,
                voters: o
                    .voters
                    .into_iter()
                    .map(|v| PollVoter {
                        jid: v.jid,
                        name: v.name,
                    })
                    .collect(),
            })
            .collect(),
    }))
}
