//! Mensagens agendadas (ponte_sync::scheduled): os comandos da interface e o agendador, que confere a cada 15 s e
//! entrega à fila de saída a próxima que venceu, uma por vez e com pelo menos 10 s entre elas. Com o Ponte fechado na
//! hora marcada, sai assim que ele abrir. O envio passa pelos mesmos limites de uma mensagem digitada (ADR 0011).

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager as _, State};
use tauri_specta::Event as _;

use crate::Core;
use crate::ipc::with_db;

/// Uma mensagem agendada saiu (`late`: depois da hora, porque o Ponte estava fechado ou sem conexão).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct ScheduledSentEvent {
    pub chat: String,
    pub late: bool,
}

/// A lista de agendadas mudou (a interface atualiza).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct ScheduledChangedEvent;

/// Agenda um texto. Devolve o número da agendada.
#[tauri::command]
#[specta::specta]
pub(crate) async fn schedule_message(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    text: String,
    due_ms: f64,
) -> Result<f64, String> {
    let body = text.trim_end().to_owned();
    if body.trim().is_empty() {
        return Err("mensagem vazia".into());
    }
    if body.chars().count() > crate::ipc::MAX_TEXT_CHARS {
        return Err("mensagem longa demais".into());
    }
    if ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err("conversa inválida".into());
    }
    let now = ponte_wa_adapter::now_ms();
    let id = with_db(&core, move |c| {
        ponte_sync::schedule_message(c, &jid, &body, due_ms as i64, now)
    })
    .await?;
    let _ = ScheduledChangedEvent.emit(&app);
    Ok(id as f64)
}

/// As agendadas que ainda vão sair (de uma conversa ou de todas).
#[tauri::command]
#[specta::specta]
pub(crate) async fn scheduled_list(
    core: State<'_, Core>,
    jid: Option<String>,
) -> Result<Vec<ponte_sync::ScheduledView>, String> {
    with_db(&core, move |c| {
        ponte_sync::scheduled_messages(c, jid.as_deref())
    })
    .await
}

/// Desiste de uma agendada.
#[tauri::command]
#[specta::specta]
pub(crate) async fn cancel_scheduled(
    app: AppHandle,
    core: State<'_, Core>,
    id: f64,
) -> Result<(), String> {
    with_db(&core, move |c| ponte_sync::cancel_scheduled(c, id as i64)).await?;
    let _ = ScheduledChangedEvent.emit(&app);
    Ok(())
}

/// Atraso acima do qual a mensagem conta como "enviada com atraso".
const LATE_MS: i64 = 5 * 60_000;

/// O agendador: roda enquanto o app estiver aberto (inclusive na bandeja).
pub fn spawn(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        // Dá tempo de o motor subir na abertura.
        tokio::time::sleep(Duration::from_secs(20)).await;
        loop {
            let wait = match send_next(&app).await {
                Ok(true) => 10,
                Ok(false) => 15,
                Err(e) => {
                    tracing::debug!(erro = %e, "agendada não saiu agora; tento de novo");
                    60
                }
            };
            tokio::time::sleep(Duration::from_secs(wait)).await;
        }
    });
}

/// Entrega a próxima que venceu. `true` se saiu uma.
async fn send_next(app: &AppHandle) -> Result<bool, String> {
    let core = app.state::<Core>();
    let now = ponte_wa_adapter::now_ms();
    let Some(due) = with_db(&core, move |c| ponte_sync::next_due(c, now)).await? else {
        return Ok(false);
    };
    let id = crate::ipc::queue_text(
        app,
        &core,
        due.chat.clone(),
        due.body.clone(),
        None,
        None,
        None,
        false,
    )
    .await?;
    let sid = due.id as i64;
    with_db(&core, move |c| {
        ponte_sync::mark_scheduled_sent(c, sid, &id, ponte_wa_adapter::now_ms())
    })
    .await?;
    let late = now - due.due_ms as i64 > LATE_MS;
    tracing::info!(
        atrasada = late,
        "mensagem agendada entregue à fila de saída"
    );
    let _ = ScheduledSentEvent {
        chat: due.chat,
        late,
    }
    .emit(app);
    let _ = ScheduledChangedEvent.emit(app);
    Ok(true)
}
