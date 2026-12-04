//! Mensagens temporárias (Fase 14b, C15): o temporizador de cada conversa e o prazo de cada mensagem. Ao vencer, a
//! mensagem é apagada só neste computador, pelo mesmo caminho de "apagar para mim" (mídia vai para a lixeira, e a
//! lápide impede que o histórico a traga de volta).

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Text};
use ponte_core_domain::chat::SyncFact;

use crate::R;

use crate::cached::fixed;

pub(crate) fn apply_timer(c: &mut SqliteConnection, chat: &str, secs: u32, at_ms: i64) -> R<()> {
    // O mais recente vence; no empate, o maior temporizador (ordem de chegada não muda o resultado).
    diesel::sql_query(
        "INSERT INTO chat_timers (chat, secs, at) VALUES (?1, ?2, ?3)
         ON CONFLICT (chat) DO UPDATE SET secs = excluded.secs, at = excluded.at
         WHERE excluded.at > at OR (excluded.at = at AND excluded.secs > secs)",
    )
    .bind::<Text, _>(chat)
    .bind::<BigInt, _>(i64::from(secs))
    .bind::<BigInt, _>(at_ms)
    .execute(c)?;
    Ok(())
}

pub(crate) fn apply_expiring(c: &mut SqliteConnection, chat: &str, id: &str, secs: u32) -> R<()> {
    if secs == 0 {
        return Ok(());
    }
    diesel::sql_query(
        "INSERT INTO message_timers (chat, id, secs) VALUES (?1, ?2, ?3)
         ON CONFLICT (chat, id) DO UPDATE SET secs = MIN(secs, excluded.secs)",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .bind::<BigInt, _>(i64::from(secs))
    .execute(c)?;
    Ok(())
}

/// Temporizador atual da conversa, em segundos (0 = desligado).
pub fn chat_timer(c: &mut SqliteConnection, chat: &str) -> R<u32> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = BigInt)]
        secs: i64,
    }
    let r: Option<Row> = fixed("SELECT secs FROM chat_timers WHERE chat = ?")
        .bind::<Text, _>(chat)
        .get_result(c)
        .optional()?;
    Ok(r.and_then(|r| u32::try_from(r.secs).ok()).unwrap_or(0))
}

/// Apaga as mensagens temporárias vencidas até `now_ms` (no máximo `limit` por vez). Devolve quantas apagou.
pub fn expire_due(c: &mut SqliteConnection, now_ms: i64, limit: i32) -> R<usize> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        chat: String,
        #[diesel(sql_type = Text)]
        id: String,
    }
    let due: Vec<Row> = diesel::sql_query(
        "SELECT DISTINCT m.chat, m.id FROM messages m
           JOIN message_timers t ON t.chat = m.chat AND t.id = m.id
          WHERE m.ts + t.secs * 1000 <= ?1
          LIMIT ?2",
    )
    .bind::<BigInt, _>(now_ms)
    .bind::<Integer, _>(limit)
    .load(c)?;
    let n = due.len();
    if n == 0 {
        return Ok(0);
    }
    let facts: Vec<SyncFact> = due
        .into_iter()
        .map(|r| SyncFact::DeletedForMe {
            chat: r.chat,
            id: r.id,
            at_ms: now_ms,
        })
        .collect();
    crate::apply(c, &facts)?;
    fixed(
        "DELETE FROM message_timers WHERE NOT EXISTS
           (SELECT 1 FROM messages m WHERE m.chat = message_timers.chat AND m.id = message_timers.id)
           AND EXISTS (SELECT 1 FROM message_tombstones t WHERE t.chat = message_timers.chat AND t.id = message_timers.id)",
    )
    .execute(c)?;
    Ok(n)
}
