//! Armazenamento (Fase 11b, L05): quais arquivos de mídia baixados existem, por tipo e por conversa, e liberar
//! espaço. Liberar só tira o que pode ser baixado de novo: mídia ainda não enviada (sem endereço no servidor) fica.
//! Os arquivos vão para a lixeira de mídia, que o app apaga do disco.

use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text};
use serde::{Deserialize, Serialize};

use crate::R;

use crate::cached::fixed;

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
    let rows: Vec<Row> = fixed(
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

/// Uma mídia baixada neste computador (galeria geral, para ver e liberar espaço).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DownloadedMedia {
    pub chat: String,
    pub id: String,
    pub kind: String,
    pub ts_ms: i64,
    pub file: String,
    pub thumb: Option<Vec<u8>>,
    pub name: Option<String>,
    /// Pode ser baixada de novo (tem endereço no servidor); senão, só existe neste computador.
    pub refetchable: bool,
}

/// Toda a mídia baixada, de um tipo ou de todos (sem as fotos de perfil), da mais nova para a mais antiga.
pub fn downloaded_media(c: &mut SqliteConnection, kind: Option<&str>) -> R<Vec<DownloadedMedia>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        chat: String,
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = Text)]
        kind: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        ts: i64,
        #[diesel(sql_type = Text)]
        file: String,
        #[diesel(sql_type = Nullable<diesel::sql_types::Binary>)]
        thumb: Option<Vec<u8>>,
        #[diesel(sql_type = Nullable<Text>)]
        name: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        refetchable: i32,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT md.chat, md.id, md.kind, COALESCE(m.ts, 0) AS ts, md.local_file AS file, md.thumb, md.file_name AS name,
                (md.direct_path <> '') AS refetchable
         FROM media md
         LEFT JOIN messages m ON m.chat = md.chat AND m.id = md.id
         WHERE md.local_file IS NOT NULL AND (?1 IS NULL OR md.kind = ?1)
         GROUP BY md.chat, md.id
         ORDER BY ts DESC",
    )
    .bind::<Nullable<Text>, _>(kind)
    .load(c)?;
    Ok(rows
        .into_iter()
        .map(|r| DownloadedMedia {
            chat: r.chat,
            id: r.id,
            kind: r.kind,
            ts_ms: r.ts,
            file: r.file,
            thumb: r.thumb,
            name: r.name,
            refetchable: r.refetchable == 1,
        })
        .collect())
}

/// Libera estas mídias do computador (só as que podem ser baixadas de novo). Devolve quantas saíram.
pub fn clear_media_items(c: &mut SqliteConnection, items: &[(String, String)]) -> R<usize> {
    c.immediate_transaction(|c| {
        let mut n = 0;
        for (chat, id) in items {
            n += diesel::sql_query(
                "INSERT OR IGNORE INTO media_trash (file)
                 SELECT local_file FROM media
                 WHERE chat = ?1 AND id = ?2 AND local_file IS NOT NULL AND direct_path <> ''",
            )
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .execute(c)?;
            diesel::sql_query(
                "UPDATE media SET local_file = NULL
                 WHERE chat = ?1 AND id = ?2 AND local_file IS NOT NULL AND direct_path <> ''",
            )
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .execute(c)?;
        }
        Ok(n)
    })
}
