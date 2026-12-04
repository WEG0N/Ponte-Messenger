//! Figurinhas (Fase 14b, D10): as já baixadas (recebidas ou enviadas), da mais recente para a mais antiga, sem repetir
//! o mesmo conteúdo, e as favoritas. Enviar uma figurinha reaproveita o arquivo de uma delas.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Text};
use serde::{Deserialize, Serialize};

use crate::R;

use crate::cached::fixed;

/// Uma figurinha disponível neste computador.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StickerItem {
    /// Hash do conteúdo (hex): identifica a figurinha.
    pub sha: String,
    pub chat: String,
    pub id: String,
    pub file: String,
    pub favorite: bool,
}

#[derive(QueryableByName)]
struct Row {
    #[diesel(sql_type = Text)]
    sha: String,
    #[diesel(sql_type = Text)]
    chat: String,
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    file: String,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    fav: i32,
}

/// Favoritas primeiro (da marcada por último), depois as recentes; até `limit`.
pub fn stickers(c: &mut SqliteConnection, limit: i64) -> R<Vec<StickerItem>> {
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT lower(hex(m.sha)) AS sha, m.chat, m.id, m.local_file AS file,
                (f.sha IS NOT NULL) AS fav, MAX(g.ts) AS ts, f.at AS fav_at
         FROM media m
         JOIN messages g ON g.chat = m.chat AND g.id = m.id
         LEFT JOIN sticker_favorites f ON f.sha = lower(hex(m.sha))
         WHERE m.kind = 'sticker' AND m.local_file IS NOT NULL AND length(m.sha) > 0
         GROUP BY m.sha
         ORDER BY fav DESC, fav_at DESC, ts DESC
         LIMIT ?",
    )
    .bind::<BigInt, _>(limit)
    .load(c)?;
    Ok(rows
        .into_iter()
        .map(|r| StickerItem {
            sha: r.sha,
            chat: r.chat,
            id: r.id,
            file: r.file,
            favorite: r.fav != 0,
        })
        .collect())
}

/// Marca ou desmarca como favorita (pela figurinha de `chat`/`id`).
pub fn set_sticker_favorite(
    c: &mut SqliteConnection,
    sha: &str,
    chat: &str,
    id: &str,
    on: bool,
    now_ms: i64,
) -> R<()> {
    if on {
        diesel::sql_query(
            "INSERT INTO sticker_favorites (sha, chat, id, at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (sha) DO UPDATE SET chat = excluded.chat, id = excluded.id, at = excluded.at",
        )
        .bind::<Text, _>(sha)
        .bind::<Text, _>(chat)
        .bind::<Text, _>(id)
        .bind::<BigInt, _>(now_ms)
        .execute(c)?;
    } else {
        fixed("DELETE FROM sticker_favorites WHERE sha = ?")
            .bind::<Text, _>(sha)
            .execute(c)?;
    }
    Ok(())
}
