//! Fila de ações sem conexão (Fase 14b): reagir, editar, apagar, favoritar e fixar feitos offline. A ação já vale
//! aqui na hora (o fato local é aplicado por quem enfileira); a fila só a leva ao WhatsApp quando reconectar.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Nullable, Text};
use ponte_core_domain::chat::MessageAction;

use crate::R;

/// Ação esperando conexão.
#[derive(Clone, PartialEq, Eq)]
pub struct QueuedAction {
    pub chat: String,
    pub id: String,
    pub kind: String,
    pub action: MessageAction,
    pub from_me: bool,
    pub sender: Option<String>,
    pub ts_ms: i64,
    pub attempts: i64,
}

impl std::fmt::Debug for QueuedAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Sem conversa nem conteúdo: dados pessoais.
        write!(
            f,
            "QueuedAction({}, {} tentativas)",
            self.kind, self.attempts
        )
    }
}

/// O tipo da ação, para guardar uma só por mensagem ("react", "edit"…).
pub fn action_kind(a: &MessageAction) -> &'static str {
    match a {
        MessageAction::React { .. } => "react",
        MessageAction::Edit { .. } => "edit",
        MessageAction::Revoke => "revoke",
        MessageAction::DeleteForMe => "delete_for_me",
        MessageAction::Star { .. } => "star",
        MessageAction::Pin { .. } => "pin",
    }
}

/// Guarda a ação para enviar ao reconectar (a mais recente do mesmo tipo substitui a anterior).
#[allow(clippy::too_many_arguments)]
pub fn enqueue_action(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
    action: &MessageAction,
    from_me: bool,
    sender: Option<&str>,
    ts_ms: i64,
    now_ms: i64,
) -> R<()> {
    let json = serde_json::to_string(action).unwrap_or_default();
    diesel::sql_query(
        "INSERT INTO action_queue (chat, id, kind, action, from_me, sender, ts, at, attempts)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0)
         ON CONFLICT (chat, id, kind) DO UPDATE SET action = excluded.action, at = excluded.at, attempts = 0",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .bind::<Text, _>(action_kind(action))
    .bind::<Text, _>(json)
    .bind::<Integer, _>(i32::from(from_me))
    .bind::<Nullable<Text>, _>(sender)
    .bind::<BigInt, _>(ts_ms)
    .bind::<BigInt, _>(now_ms)
    .execute(c)?;
    Ok(())
}

/// As ações na ordem em que foram feitas.
pub fn due_actions(c: &mut SqliteConnection, limit: u32) -> R<Vec<QueuedAction>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        chat: String,
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = Text)]
        kind: String,
        #[diesel(sql_type = Text)]
        action: String,
        #[diesel(sql_type = BigInt)]
        from_me: i64,
        #[diesel(sql_type = Nullable<Text>)]
        sender: Option<String>,
        #[diesel(sql_type = BigInt)]
        ts: i64,
        #[diesel(sql_type = BigInt)]
        attempts: i64,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT chat, id, kind, action, from_me, sender, ts, attempts FROM action_queue ORDER BY at, chat, id, kind LIMIT ?",
    )
    .bind::<BigInt, _>(i64::from(limit))
    .load(c)?;
    let mut out = Vec::new();
    for r in rows {
        match serde_json::from_str::<MessageAction>(&r.action) {
            Ok(action) => out.push(QueuedAction {
                chat: r.chat,
                id: r.id,
                kind: r.kind,
                action,
                from_me: r.from_me == 1,
                sender: r.sender,
                ts_ms: r.ts,
                attempts: r.attempts,
            }),
            // Ação ilegível (versão antiga): descarta.
            Err(_) => finish_action(c, &r.chat, &r.id, &r.kind)?,
        }
    }
    Ok(out)
}

/// Enviada (ou desistida): sai da fila.
pub fn finish_action(c: &mut SqliteConnection, chat: &str, id: &str, kind: &str) -> R<()> {
    diesel::sql_query("DELETE FROM action_queue WHERE chat = ? AND id = ? AND kind = ?")
        .bind::<Text, _>(chat)
        .bind::<Text, _>(id)
        .bind::<Text, _>(kind)
        .execute(c)?;
    Ok(())
}

/// Falhou de novo: conta a tentativa.
pub fn bump_action(c: &mut SqliteConnection, chat: &str, id: &str, kind: &str) -> R<()> {
    diesel::sql_query(
        "UPDATE action_queue SET attempts = attempts + 1 WHERE chat = ? AND id = ? AND kind = ?",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .bind::<Text, _>(kind)
    .execute(c)?;
    Ok(())
}
