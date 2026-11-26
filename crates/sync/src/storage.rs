//! Armazenamento (Fase 11b, L05): quais arquivos de mídia baixados existem, por tipo e por conversa, e liberar
//! espaço. Liberar só tira o que pode ser baixado de novo: mídia ainda não enviada (sem endereço no servidor) fica.
//! Os arquivos vão para a lixeira de mídia, que o app apaga do disco.

use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text};
use serde::{Deserialize, Serialize};

use crate::R;

/// Um arquivo local de mídia: de qual conversa, o tipo e o nome do arquivo em `media/`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalMedia {
    pub chat: String,
    pub kind: String,
    pub file: String,
    /// Pode ser baixada de novo (tem endereço no servidor).
    pub refetchable: bool,
}

/// Todos os arquivos de mídia baixados, mais as fotos de perfil guardadas (tipo `avatar`).
pub fn local_media(c: &mut SqliteConnection) -> R<Vec<LocalMedia>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        chat: String,
        #[diesel(sql_type = Text)]
        kind: String,
        #[diesel(sql_type = Text)]
        file: String,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        refetchable: i32,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT chat, kind, local_file AS file, (direct_path <> '') AS refetchable FROM media WHERE local_file IS NOT NULL
         UNION ALL
         SELECT jid AS chat, 'avatar' AS kind, file, 1 AS refetchable FROM avatars WHERE file IS NOT NULL",
    )
    .load(c)?;
    Ok(rows
        .into_iter()
        .map(|r| LocalMedia {
            chat: r.chat,
            kind: r.kind,
            file: r.file,
            refetchable: r.refetchable != 0,
        })
        .collect())
}

/// Libera os arquivos que podem ser baixados de novo: de uma conversa (`chat`) ou de todas, e de um tipo (`kind`,
/// `avatar` = fotos de perfil) ou de todos. Devolve quantos arquivos foram para a lixeira.
pub fn clear_media(c: &mut SqliteConnection, chat: Option<&str>, kind: Option<&str>) -> R<usize> {
    c.immediate_transaction(|c| {
        let mut n = 0;
        if kind != Some("avatar") {
            n += diesel::sql_query(
                "INSERT OR IGNORE INTO media_trash (file)
                 SELECT local_file FROM media
                 WHERE local_file IS NOT NULL AND direct_path <> ''
                   AND (?1 IS NULL OR chat = ?1) AND (?2 IS NULL OR kind = ?2)",
            )
            .bind::<Nullable<Text>, _>(chat)
            .bind::<Nullable<Text>, _>(kind)
            .execute(c)?;
            diesel::sql_query(
                "UPDATE media SET local_file = NULL
                 WHERE local_file IS NOT NULL AND direct_path <> ''
                   AND (?1 IS NULL OR chat = ?1) AND (?2 IS NULL OR kind = ?2)",
            )
            .bind::<Nullable<Text>, _>(chat)
            .bind::<Nullable<Text>, _>(kind)
            .execute(c)?;
        }
        if kind.is_none() || kind == Some("avatar") {
            n += diesel::sql_query(
                "INSERT OR IGNORE INTO media_trash (file)
                 SELECT file FROM avatars WHERE file IS NOT NULL AND (?1 IS NULL OR jid = ?1)",
            )
            .bind::<Nullable<Text>, _>(chat)
            .execute(c)?;
            // Vencidas: a foto é buscada de novo quando aparecer.
            diesel::sql_query(
                "UPDATE avatars SET file = NULL, fetched_at = 0 WHERE (?1 IS NULL OR jid = ?1)",
            )
            .bind::<Nullable<Text>, _>(chat)
            .execute(c)?;
        }
        Ok(n)
    })
}
