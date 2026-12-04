//! Dados do contato e galeria da conversa (Fase 14b, E04 e D15): grupos em comum e a mídia, os documentos e os links
//! trocados, da mensagem mais nova para a mais antiga.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Binary, Nullable, Text};
use serde::{Deserialize, Serialize};

use crate::R;

use crate::cached::fixed;

/// Um grupo de que esta conta e a pessoa participam.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommonGroup {
    pub jid: String,
    pub title: String,
}

/// Grupos em comum com `person` (pelos participantes guardados).
pub fn common_groups(c: &mut SqliteConnection, person: &str) -> R<Vec<CommonGroup>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        jid: String,
        #[diesel(sql_type = Nullable<Text>)]
        title: Option<String>,
    }
    let rows: Vec<Row> = fixed(
        "SELECT g.grp AS jid, c.name AS title
         FROM group_members g
         JOIN group_members me ON me.grp = g.grp AND me.me = 1
         LEFT JOIN chats c ON c.jid = g.grp
         WHERE g.jid = ?
         ORDER BY lower(coalesce(c.name, g.grp))",
    )
    .bind::<Text, _>(person)
    .load(c)?;
    Ok(rows
        .into_iter()
        .map(|r| CommonGroup {
            title: r
                .title
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| r.jid.clone()),
            jid: r.jid,
        })
        .collect())
}

/// O que a galeria mostra.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GalleryKind {
    /// Fotos e vídeos.
    Media,
    /// Documentos.
    Docs,
    /// Mensagens com link.
    Links,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GalleryItem {
    pub id: String,
    pub ts_ms: i64,
    pub kind: String,
    /// Arquivo baixado (para abrir); `None` = ainda não baixado.
    pub file: Option<String>,
    /// Miniatura JPEG enviada junto com a mídia.
    pub thumb: Option<Vec<u8>>,
    pub name: Option<String>,
    pub size: i64,
    pub body: Option<String>,
}

/// Itens da galeria de `chat`, mais novos primeiro, antes de `before_ms` (paginação).
pub fn gallery(
    c: &mut SqliteConnection,
    chat: &str,
    kind: GalleryKind,
    before_ms: Option<i64>,
    limit: i64,
) -> R<Vec<GalleryItem>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = BigInt)]
        ts: i64,
        #[diesel(sql_type = Text)]
        kind: String,
        #[diesel(sql_type = Nullable<Text>)]
        file: Option<String>,
        #[diesel(sql_type = Nullable<Binary>)]
        thumb: Option<Vec<u8>>,
        #[diesel(sql_type = Nullable<Text>)]
        name: Option<String>,
        #[diesel(sql_type = BigInt)]
        size: i64,
        #[diesel(sql_type = Nullable<Text>)]
        body: Option<String>,
    }
    let filter = match kind {
        GalleryKind::Media => "m.kind IN ('image', 'video')",
        GalleryKind::Docs => "m.kind = 'document'",
        GalleryKind::Links => {
            "m.kind = 'text' AND (m.body LIKE '%http://%' OR m.body LIKE '%https://%' OR m.body LIKE '%www.%')"
        }
    };
    let join = if kind == GalleryKind::Links {
        "LEFT JOIN"
    } else {
        "JOIN"
    };
    let sql = format!(
        "SELECT m.id, m.ts, m.kind, d.local_file AS file, d.thumb, d.file_name AS name, coalesce(d.length, 0) AS size, m.body
         FROM messages m {join} media d ON d.chat = m.chat AND d.id = m.id
         WHERE m.chat = ?1 AND m.ts < ?2 AND {filter}
           AND NOT EXISTS (SELECT 1 FROM message_revokes r WHERE r.chat = m.chat AND r.id = m.id)
         ORDER BY m.ts DESC, m.id DESC LIMIT ?3"
    );
    let rows: Vec<Row> = diesel::sql_query(sql)
        .bind::<Text, _>(chat)
        .bind::<BigInt, _>(before_ms.unwrap_or(i64::MAX))
        .bind::<BigInt, _>(limit)
        .load(c)?;
    Ok(rows
        .into_iter()
        .map(|r| GalleryItem {
            id: r.id,
            ts_ms: r.ts,
            kind: r.kind,
            file: r.file,
            thumb: r.thumb,
            name: r.name,
            size: r.size,
            body: r.body,
        })
        .collect())
}
