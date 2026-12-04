//! Mensagens agendadas: guardadas aqui e enviadas por este computador na hora marcada. Para não parecer robô
//! (ADR 0011): no máximo `SCHEDULED_MAX` esperando ao mesmo tempo, pelo menos um minuto à frente, só texto, e o envio
//! passa pela mesma fila e pelos mesmos limites de uma mensagem digitada.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Nullable, Text};
use serde::{Deserialize, Serialize};

use crate::{R, SyncError};

/// Quantas mensagens podem esperar ao mesmo tempo.
pub const SCHEDULED_MAX: i64 = 25;
/// Antecedência mínima ao agendar.
pub const SCHEDULED_MIN_AHEAD_MS: i64 = 60_000;
/// Até quantos dias à frente.
pub const SCHEDULED_MAX_AHEAD_MS: i64 = 365 * 86_400_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ScheduledView {
    pub id: f64,
    pub chat: String,
    pub body: String,
    pub due_ms: f64,
}

#[derive(QueryableByName)]
struct Row {
    #[diesel(sql_type = BigInt)]
    id: i64,
    #[diesel(sql_type = Text)]
    chat: String,
    #[diesel(sql_type = Text)]
    body: String,
    #[diesel(sql_type = BigInt)]
    due_ms: i64,
}

impl From<Row> for ScheduledView {
    fn from(r: Row) -> Self {
        Self {
            id: r.id as f64,
            chat: r.chat,
            body: r.body,
            due_ms: r.due_ms as f64,
        }
    }
}

/// Agenda `body` para `chat` em `due_ms`. Erros em português, mostrados na interface.
pub fn schedule_message(
    c: &mut SqliteConnection,
    chat: &str,
    body: &str,
    due_ms: i64,
    now_ms: i64,
) -> R<i64> {
    if due_ms < now_ms + SCHEDULED_MIN_AHEAD_MS {
        return Err(SyncError::Rejected(
            "agende para pelo menos 1 minuto à frente".into(),
        ));
    }
    if due_ms > now_ms + SCHEDULED_MAX_AHEAD_MS {
        return Err(SyncError::Rejected(
            "agende para no máximo 1 ano à frente".into(),
        ));
    }
    #[derive(QueryableByName)]
    struct N {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    c.immediate_transaction(|c| {
        let n =
            diesel::sql_query("SELECT COUNT(*) AS n FROM scheduled_messages WHERE sent_ms IS NULL")
                .get_result::<N>(c)?
                .n;
        if n >= SCHEDULED_MAX {
            return Err(SyncError::Rejected(format!(
                "no máximo {SCHEDULED_MAX} mensagens agendadas ao mesmo tempo"
            )));
        }
        diesel::sql_query(
            "INSERT INTO scheduled_messages (chat, body, due_ms, created_ms) VALUES (?, ?, ?, ?)",
        )
        .bind::<Text, _>(chat)
        .bind::<Text, _>(body)
        .bind::<BigInt, _>(due_ms)
        .bind::<BigInt, _>(now_ms)
        .execute(c)?;
        Ok(diesel::sql_query("SELECT last_insert_rowid() AS n")
            .get_result::<N>(c)?
            .n)
    })
}

/// As que ainda vão sair (de uma conversa ou de todas), da mais próxima para a mais distante.
pub fn scheduled_messages(c: &mut SqliteConnection, chat: Option<&str>) -> R<Vec<ScheduledView>> {
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, chat, body, due_ms FROM scheduled_messages
         WHERE sent_ms IS NULL AND (?1 IS NULL OR chat = ?1) ORDER BY due_ms, id",
    )
    .bind::<Nullable<Text>, _>(chat)
    .load(c)?;
    Ok(rows.into_iter().map(Into::into).collect())
}

/// Desiste de uma agendada que ainda não saiu.
pub fn cancel_scheduled(c: &mut SqliteConnection, id: i64) -> R<()> {
    diesel::sql_query("DELETE FROM scheduled_messages WHERE id = ? AND sent_ms IS NULL")
        .bind::<BigInt, _>(id)
        .execute(c)?;
    Ok(())
}

/// A próxima que já venceu (uma por vez: o envio espaça as seguintes).
pub fn next_due(c: &mut SqliteConnection, now_ms: i64) -> R<Option<ScheduledView>> {
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, chat, body, due_ms FROM scheduled_messages
         WHERE sent_ms IS NULL AND due_ms <= ? ORDER BY due_ms, id LIMIT 1",
    )
    .bind::<BigInt, _>(now_ms)
    .load(c)?;
    Ok(rows.into_iter().next().map(Into::into))
}

/// Marca como enviada (com o id da mensagem que saiu).
pub fn mark_scheduled_sent(
    c: &mut SqliteConnection,
    id: i64,
    message_id: &str,
    now_ms: i64,
) -> R<()> {
    diesel::sql_query("UPDATE scheduled_messages SET sent_id = ?, sent_ms = ? WHERE id = ?")
        .bind::<Text, _>(message_id)
        .bind::<BigInt, _>(now_ms)
        .bind::<BigInt, _>(id)
        .execute(c)?;
    Ok(())
}
