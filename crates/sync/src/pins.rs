//! Mensagens fixadas (Fase 14b, C11): até três por conversa, cada uma com prazo (24 h, 7 dias ou 30 dias). A faixa
//! no topo da conversa mostra a mais recente.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Nullable, Text};
use serde::{Deserialize, Serialize};

use crate::R;

pub(crate) fn apply_pin(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
    until_ms: i64,
    at_ms: i64,
) -> R<()> {
    // O mais recente vence; no empate, o maior prazo (a ordem de chegada não muda o resultado).
    diesel::sql_query(
        "INSERT INTO message_pins (chat, id, until, at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (chat, id) DO UPDATE SET until = excluded.until, at = excluded.at
         WHERE excluded.at > at OR (excluded.at = at AND excluded.until > until)",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .bind::<BigInt, _>(until_ms)
    .bind::<BigInt, _>(at_ms)
    .execute(c)?;
    Ok(())
}

/// Mensagem fixada, para a faixa no topo da conversa.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PinnedView {
    pub id: String,
    pub from_me: bool,
    pub sender_name: Option<String>,
    /// Texto curto da mensagem ("Foto", o começo do texto…).
    pub preview: Option<String>,
}

/// As mensagens fixadas e ainda no prazo, da fixada mais recente para a mais antiga (no máximo três, como no
/// WhatsApp). Mensagens apagadas não aparecem.
pub fn pinned_messages(c: &mut SqliteConnection, chat: &str, now_ms: i64) -> R<Vec<PinnedView>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = BigInt)]
        from_me: i64,
        #[diesel(sql_type = Nullable<Text>)]
        sender_name: Option<String>,
        #[diesel(sql_type = Text)]
        kind: String,
        #[diesel(sql_type = Nullable<Text>)]
        body: Option<String>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT m.id, m.from_me, COALESCE(ct.full_name, ct.first_name, ct.push_name) AS sender_name,
                m.kind, COALESCE(e.body, m.body) AS body
           FROM message_pins p
           JOIN messages m ON m.chat = p.chat AND m.id = p.id
           LEFT JOIN contacts ct ON ct.jid = m.sender
           LEFT JOIN message_edits e ON e.chat = m.chat AND e.id = m.id
          WHERE p.chat = ?1 AND p.until > ?2
            AND NOT EXISTS (SELECT 1 FROM message_revokes r WHERE r.chat = m.chat AND r.id = m.id)
          ORDER BY p.at DESC, m.id, m.from_me
          LIMIT 3",
    )
    .bind::<Text, _>(chat)
    .bind::<BigInt, _>(now_ms)
    .load(c)?;
    Ok(rows
        .into_iter()
        .map(|r| PinnedView {
            preview: crate::preview(ponte_core_domain::chat::MessageKind::parse(&r.kind), r.body),
            id: r.id,
            from_me: r.from_me == 1,
            sender_name: r.sender_name,
        })
        .collect())
}
