//! Canais (Fase 8b, H01–H06) no banco local: retrato dos canais seguidos e as publicações (mensagens da conversa do
//! canal) com o número no servidor e a contagem de reações.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Nullable, Text};
use ponte_core_domain::channel::{ChannelInfo, ChannelRole, channel_link};
use serde::{Deserialize, Serialize};

use crate::{MessageView, R};

fn snap_key(c: &ChannelInfo) -> String {
    format!(
        "{}\u{1}{:?}\u{1}{}\u{1}{}\u{1}{}\u{1}{}\u{1}{:?}",
        c.name,
        c.description,
        c.followers,
        u8::from(c.verified),
        c.role.as_str(),
        u8::from(c.muted),
        c.invite
    )
}

pub(crate) fn apply_channel(c: &mut SqliteConnection, ch: &ChannelInfo) -> R<()> {
    let key = snap_key(ch);
    diesel::sql_query(
        "INSERT INTO channels (jid, name, description, followers, verified, role, muted, invite, fetched_ms, snap_key)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT (jid) DO UPDATE SET name = excluded.name, description = excluded.description,
             followers = excluded.followers, verified = excluded.verified, role = excluded.role,
             muted = excluded.muted, invite = excluded.invite, fetched_ms = excluded.fetched_ms,
             snap_key = excluded.snap_key
         WHERE excluded.fetched_ms > fetched_ms OR (excluded.fetched_ms = fetched_ms AND excluded.snap_key > snap_key)",
    )
    .bind::<Text, _>(&ch.jid)
    .bind::<Text, _>(&ch.name)
    .bind::<Nullable<Text>, _>(ch.description.as_deref())
    .bind::<BigInt, _>(i64::try_from(ch.followers).unwrap_or(i64::MAX))
    .bind::<Integer, _>(i32::from(ch.verified))
    .bind::<Text, _>(ch.role.as_str())
    .bind::<Integer, _>(i32::from(ch.muted))
    .bind::<Nullable<Text>, _>(ch.invite.as_deref())
    .bind::<BigInt, _>(ch.fetched_ms)
    .bind::<Text, _>(&key)
    .execute(c)?;
    // O nome do canal também é o nome da conversa (avisos e encaminhar mostram o nome).
    crate::apply_one(
        c,
        &ponte_core_domain::chat::SyncFact::ChatSeen {
            chat: ch.jid.clone(),
            name: Some(ch.name.clone()),
            at_ms: ch.fetched_ms,
        },
    )
}

pub(crate) fn apply_left(c: &mut SqliteConnection, chat: &str, at_ms: i64) -> R<()> {
    diesel::sql_query("UPDATE channels SET left_at = MAX(left_at, ?) WHERE jid = ?")
        .bind::<BigInt, _>(at_ms)
        .bind::<Text, _>(chat)
        .execute(c)?;
    Ok(())
}

pub(crate) fn apply_post(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
    server_id: u64,
    reactions: &[(String, u64)],
    at_ms: i64,
) -> R<()> {
    let r: String = reactions
        .iter()
        .filter(|(e, n)| !e.is_empty() && !e.contains([':', ',']) && *n > 0)
        .map(|(e, n)| format!("{e}:{n}"))
        .collect::<Vec<_>>()
        .join(",");
    diesel::sql_query(
        "INSERT INTO channel_posts (chat, id, server_id, reactions, at) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (chat, id) DO UPDATE SET server_id = excluded.server_id, reactions = excluded.reactions,
             at = excluded.at
         WHERE excluded.at > at OR (excluded.at = at AND excluded.reactions > reactions)",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .bind::<BigInt, _>(i64::try_from(server_id).unwrap_or(i64::MAX))
    .bind::<Text, _>(&r)
    .bind::<BigInt, _>(at_ms)
    .execute(c)?;
    Ok(())
}

/// Canal como a lista mostra.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChannelView {
    pub jid: String,
    pub name: String,
    pub description: Option<String>,
    pub followers: f64,
    pub verified: bool,
    pub role: ChannelRole,
    pub muted: bool,
    pub link: Option<String>,
    /// Prévia da publicação mais recente.
    pub last_preview: Option<String>,
    pub last_ms: Option<f64>,
    /// Publicações depois da última vez que o canal foi aberto.
    pub unread: u32,
}

/// Canais seguidos (H01), o com publicação mais recente primeiro.
pub fn list_channels(c: &mut SqliteConnection) -> R<Vec<ChannelView>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        jid: String,
        #[diesel(sql_type = Text)]
        name: String,
        #[diesel(sql_type = Nullable<Text>)]
        description: Option<String>,
        #[diesel(sql_type = BigInt)]
        followers: i64,
        #[diesel(sql_type = Integer)]
        verified: i32,
        #[diesel(sql_type = Text)]
        role: String,
        #[diesel(sql_type = Integer)]
        muted: i32,
        #[diesel(sql_type = Nullable<Text>)]
        invite: Option<String>,
        #[diesel(sql_type = Nullable<Text>)]
        last_body: Option<String>,
        #[diesel(sql_type = Nullable<Text>)]
        last_kind: Option<String>,
        #[diesel(sql_type = Nullable<BigInt>)]
        last_ts: Option<i64>,
        #[diesel(sql_type = BigInt)]
        unread: i64,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT ch.jid, ch.name, ch.description, ch.followers, ch.verified, ch.role, ch.muted, ch.invite,
                c.last_body, c.last_kind, c.last_ts,
                (SELECT COUNT(*) FROM messages m WHERE m.chat = ch.jid AND m.ts > COALESCE(c.read_through, 0)) AS unread
         FROM channels ch LEFT JOIN chats c ON c.jid = ch.jid
         WHERE ch.left_at < ch.fetched_ms
         ORDER BY COALESCE(c.last_ts, 0) DESC, ch.name",
    )
    .load(c)?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let kind = ponte_core_domain::chat::MessageKind::parse(
                r.last_kind.as_deref().unwrap_or("other"),
            );
            ChannelView {
                last_preview: crate::preview(kind, r.last_body),
                last_ms: r.last_ts.map(|t| t as f64),
                unread: u32::try_from(r.unread).unwrap_or(u32::MAX),
                link: r.invite.as_deref().map(channel_link),
                role: ChannelRole::parse(&r.role),
                jid: r.jid,
                name: r.name,
                description: r.description,
                followers: r.followers as f64,
                verified: r.verified == 1,
                muted: r.muted == 1,
            }
        })
        .collect())
}

/// Reação contada numa publicação.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ReactionCount {
    pub emoji: String,
    pub count: f64,
}

/// Publicação de canal: a mensagem e o que é só de canal.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChannelPostView {
    pub message: MessageView,
    pub server_id: Option<f64>,
    pub reactions: Vec<ReactionCount>,
}

/// Publicações do canal, da mais antiga para a mais nova (antes de `before_ms`, como as mensagens).
pub fn channel_posts(
    c: &mut SqliteConnection,
    chat: &str,
    before_ms: Option<i64>,
    limit: u32,
) -> R<Vec<ChannelPostView>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = BigInt)]
        server_id: i64,
        #[diesel(sql_type = Text)]
        reactions: String,
    }
    let msgs = crate::messages(c, chat, before_ms, limit)?;
    let rows: Vec<Row> =
        diesel::sql_query("SELECT id, server_id, reactions FROM channel_posts WHERE chat = ?")
            .bind::<Text, _>(chat)
            .load(c)?;
    let by: std::collections::HashMap<String, (i64, String)> = rows
        .into_iter()
        .map(|r| (r.id, (r.server_id, r.reactions)))
        .collect();
    Ok(msgs
        .into_iter()
        .map(|m| {
            let (sid, reactions) = by
                .get(&m.id)
                .map(|(s, r)| {
                    let rc = r
                        .split(',')
                        .filter_map(|p| p.rsplit_once(':'))
                        .filter_map(|(e, n)| {
                            Some(ReactionCount {
                                emoji: e.to_owned(),
                                count: n.parse::<f64>().ok()?,
                            })
                        })
                        .collect();
                    (Some(*s as f64), rc)
                })
                .unwrap_or((None, vec![]));
            ChannelPostView {
                message: m,
                server_id: sid,
                reactions,
            }
        })
        .collect())
}

/// Número no servidor de uma publicação (para reagir).
pub fn channel_server_id(c: &mut SqliteConnection, chat: &str, id: &str) -> R<Option<u64>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = BigInt)]
        server_id: i64,
    }
    let r: Option<Row> =
        diesel::sql_query("SELECT server_id FROM channel_posts WHERE chat = ? AND id = ?")
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .get_result(c)
            .optional()?;
    Ok(r.and_then(|r| u64::try_from(r.server_id).ok()))
}

/// Menor número no servidor já guardado (para buscar as publicações anteriores).
pub fn oldest_server_id(c: &mut SqliteConnection, chat: &str) -> R<Option<u64>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Nullable<BigInt>)]
        s: Option<i64>,
    }
    let r: Row = diesel::sql_query("SELECT MIN(server_id) AS s FROM channel_posts WHERE chat = ?")
        .bind::<Text, _>(chat)
        .get_result(c)?;
    Ok(r.s.and_then(|s| u64::try_from(s).ok()))
}
