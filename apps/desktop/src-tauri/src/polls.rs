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

/// Cria e envia um evento (C18); devolve o id da mensagem. Horários em ms.
#[tauri::command]
#[specta::specta]
pub(crate) async fn send_event(
    core: State<'_, Core>,
    chat: String,
    name: String,
    description: Option<String>,
    start_ms: f64,
    end_ms: Option<f64>,
    join_link: Option<String>,
) -> Result<String, String> {
    valid_chat(&chat)?;
    let name = name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 100 {
        return Err("dê um nome de até 100 caracteres ao evento".into());
    }
    if !start_ms.is_finite()
        || start_ms <= 0.0
        || end_ms.is_some_and(|e| !e.is_finite() || e <= start_ms)
    {
        return Err("horário do evento inválido".into());
    }
    let join_link = join_link
        .map(|l| l.trim().to_owned())
        .filter(|l| !l.is_empty());
    if join_link
        .as_deref()
        .is_some_and(|l| ponte_core_domain::card::web_url(l).is_none())
    {
        return Err("link do evento inválido".into());
    }
    let draft = ponte_wa_adapter::EventDraft {
        name,
        description: description
            .map(|d| d.trim().chars().take(2048).collect())
            .filter(|d: &String| !d.is_empty()),
        start_ms: start_ms as i64,
        end_ms: end_ms.map(|e| e as i64),
        join_link,
    };
    engine(&core)
        .await?
        .create_event(&chat, &draft)
        .await
        .map_err(|e| e.to_string())
}

/// Responde a um evento (C18): "going", "maybe" ou "not_going".
#[tauri::command]
#[specta::specta]
pub(crate) async fn respond_event(
    core: State<'_, Core>,
    chat: String,
    id: String,
    response: String,
) -> Result<(), String> {
    valid_chat(&chat)?;
    if !matches!(response.as_str(), "going" | "maybe" | "not_going") {
        return Err("resposta inválida".into());
    }
    engine(&core)
        .await?
        .respond_event(&chat, &id, &response)
        .await
        .map_err(|e| e.to_string())
}

/// O evento com as respostas (C18); `None` se ainda não chegou.
#[tauri::command]
#[specta::specta]
pub(crate) async fn event_view(
    core: State<'_, Core>,
    chat: String,
    id: String,
) -> Result<Option<ponte_sync::EventView>, String> {
    with_db(&core, move |c| ponte_sync::event_view(c, &chat, &id)).await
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
