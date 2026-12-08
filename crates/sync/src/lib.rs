//! Materializador da sincronização (Fase 4).
//!
//! Aplica [`SyncFact`]s no `app.db` com a regra **o mais recente vence**, campo a campo, com desempate
//! determinístico quando dois fatos têm o mesmo carimbo. Por isso o estado final não depende da ordem de chegada
//! nem de repetições — propriedade verificada pelos testes de propriedade (`tests/convergence.rs`).
//!
//! Também responde às consultas da interface: lista de conversas, mensagens de uma conversa e contatos.

use diesel::connection::SimpleConnection;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Binary, Integer, Nullable, Text};
use ponte_core_domain::chat::{
    ChatKind, MediaRef, MessageKind, MessageRecord, MessageStatus, Mute, Quote, SyncFact,
};
use ponte_core_domain::lang::pick;
use serde::{Deserialize, Serialize};

use crate::cached::fixed;

mod actions;
mod cached;
mod calls;
mod gallery;
mod pins;
pub use actions::{
    QueuedAction, action_kind, bump_action, due_actions, enqueue_action, finish_action,
};
mod polls;
pub use pins::{PinnedView, pinned_messages};
mod timers;
pub use polls::{PollKey, PollOptionView, PollView, PollVoterView, poll_secret, poll_view};
pub use timers::{chat_timer, expire_due};
mod settings;
mod stickers;
pub use gallery::{CommonGroup, GalleryItem, GalleryKind, common_groups, gallery};
mod storage;
pub use calls::{CallView, list_calls};
pub use settings::{account_setting, set_account_setting};
pub use stickers::{StickerItem, set_sticker_favorite, stickers};
mod scheduled;
pub use scheduled::{
    SCHEDULED_MAX, ScheduledView, cancel_scheduled, mark_scheduled_sent, next_due,
    schedule_message, scheduled_messages,
};
pub use storage::{
    DownloadedMedia, LocalMedia, clear_media, clear_media_items, downloaded_media, local_media,
};
mod channels;
pub use channels::{
    ChannelPostView, ChannelView, ReactionCount, channel_posts, channel_server_id, list_channels,
    oldest_server_id,
};
mod events;
mod groups;
mod inbox;
pub use events::{EventView, event_secret, event_view};
mod lids;
pub use inbox::{drop_history_chunk, keep_history_chunk, kept_history_chunks};
pub use lids::unmapped_lids;
mod status;
pub use groups::{
    GROUP_TTL_MS, GroupView, MemberView, MentionView, ReactorView, ReceiptView, admin_groups,
    group_receipts, group_snapshot, group_view, mention_candidates, person_name, reactors,
    unread_mentions,
};
pub use status::{
    STATUS_CHAT, StatusItem, StatusOverview, StatusPerson, address_book, record_status_sent,
    status_author, status_overview, status_sent_to, status_viewers,
};

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("erro do banco: {0}")]
    Db(#[from] diesel::result::Error),
    /// Pedido recusado por uma regra (mensagem para a interface, em português).
    #[error("{0}")]
    Rejected(String),
}

type R<T> = Result<T, SyncError>;

fn kind_of(jid: &str) -> ChatKind {
    ChatKind::from_server(jid.split_once('@').map(|(_, s)| s).unwrap_or(""))
}

fn ensure_chat(c: &mut SqliteConnection, jid: &str) -> R<()> {
    fixed("INSERT OR IGNORE INTO chats (jid, kind) VALUES (?, ?)")
        .bind::<Text, _>(jid)
        .bind::<Text, _>(kind_of(jid).as_str())
        .execute(c)?;
    Ok(())
}

/// Atualização "o mais recente vence" de um par (valor inteiro, carimbo). Desempate: maior valor.
fn lww_int(c: &mut SqliteConnection, col: &str, at_col: &str, jid: &str, v: i64, at: i64) -> R<()> {
    let sql = format!(
        "UPDATE chats SET {col} = ?, {at_col} = ? WHERE jid = ? AND (? > {at_col} OR (? = {at_col} AND ? > {col}))"
    );
    diesel::sql_query(sql)
        .bind::<BigInt, _>(v)
        .bind::<BigInt, _>(at)
        .bind::<Text, _>(jid)
        .bind::<BigInt, _>(at)
        .bind::<BigInt, _>(at)
        .bind::<BigInt, _>(v)
        .execute(c)?;
    Ok(())
}

fn mute_value(m: Mute) -> i64 {
    match m {
        Mute::Off => 0,
        Mute::Forever => -1,
        Mute::Until(t) => t.max(1),
    }
}

pub(crate) fn apply_one(c: &mut SqliteConnection, f: &SyncFact) -> R<()> {
    match f {
        SyncFact::Call(r) => calls::apply_call(c, r)?,
        SyncFact::LidMapped { lid, pn } => lids::apply_mapping(c, lid, pn)?,
        SyncFact::Poll {
            chat,
            id,
            creator,
            question,
            options,
            selectable,
            secret,
        } => polls::apply_poll(c, chat, id, creator, question, options, *selectable, secret)?,
        SyncFact::PollVote {
            chat,
            poll_id,
            voter,
            options,
            at_ms,
        } => polls::apply_vote(c, chat, poll_id, voter, options, *at_ms)?,
        SyncFact::ChatTimer { chat, secs, at_ms } => timers::apply_timer(c, chat, *secs, *at_ms)?,
        SyncFact::MessagePin {
            chat,
            id,
            until_ms,
            at_ms,
        } => pins::apply_pin(c, chat, id, *until_ms, *at_ms)?,
        SyncFact::Card { chat, id, card } => {
            // O cartão de uma mensagem não muda; a localização em tempo real fica com a última recebida (mesmo
            // id): o JSON maior vence, para dar o mesmo resultado em qualquer ordem.
            if !gone(c, chat, id)? {
                let json = serde_json::to_string(card).unwrap_or_default();
                diesel::sql_query(
                    "INSERT INTO message_cards (chat, id, card) VALUES (?1, ?2, ?3)
                     ON CONFLICT (chat, id) DO UPDATE SET card = excluded.card WHERE excluded.card > card",
                )
                .bind::<Text, _>(chat)
                .bind::<Text, _>(id)
                .bind::<Text, _>(json)
                .execute(c)?;
            }
        }
        SyncFact::GroupParent {
            chat,
            parent,
            at_ms,
        } => {
            // O mais recente vence; no empate, o maior (vazio perde), para dar o mesmo resultado em qualquer ordem.
            diesel::sql_query(
                "INSERT INTO group_parents (chat, parent, at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (chat) DO UPDATE SET parent = excluded.parent, at = excluded.at
                 WHERE excluded.at > at OR (excluded.at = at AND COALESCE(excluded.parent, '') > COALESCE(parent, ''))",
            )
            .bind::<Text, _>(chat)
            .bind::<Nullable<Text>, _>(parent.as_deref())
            .bind::<BigInt, _>(*at_ms)
            .execute(c)?;
        }
        SyncFact::CommunityName { jid, name, at_ms } => {
            diesel::sql_query(
                "INSERT INTO community_names (jid, name, at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (jid) DO UPDATE SET name = excluded.name, at = excluded.at
                 WHERE excluded.at > at OR (excluded.at = at AND excluded.name > name)",
            )
            .bind::<Text, _>(jid)
            .bind::<Text, _>(name)
            .bind::<BigInt, _>(*at_ms)
            .execute(c)?;
        }
        SyncFact::RevokedByAdmin { chat, id, admin } => {
            // O menor vence (mesmo resultado em qualquer ordem; na prática só há um).
            diesel::sql_query(
                "INSERT INTO message_admin_revokes (chat, id, admin) VALUES (?1, ?2, ?3)
                 ON CONFLICT (chat, id) DO UPDATE SET admin = excluded.admin WHERE excluded.admin < admin",
            )
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .bind::<Text, _>(admin)
            .execute(c)?;
        }
        SyncFact::ListEdit {
            id,
            name,
            deleted,
            custom,
            business,
            color,
            order,
            at_ms,
        } => {
            // O mais recente vence; no empate, a linha "maior" (mesmo resultado em qualquer ordem).
            diesel::sql_query(
                "INSERT INTO chat_lists (id, name, deleted, custom, business, color, ord, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (id) DO UPDATE SET name = excluded.name, deleted = excluded.deleted,
                     custom = excluded.custom, business = excluded.business, color = excluded.color,
                     ord = excluded.ord, at = excluded.at
                 WHERE excluded.at > at OR (excluded.at = at AND (excluded.deleted, excluded.name, excluded.custom,
                     excluded.business, excluded.color, excluded.ord) > (deleted, name, custom, business, color, ord))",
            )
            .bind::<Text, _>(id)
            .bind::<Text, _>(name)
            .bind::<Integer, _>(i32::from(*deleted))
            .bind::<Integer, _>(i32::from(*custom))
            .bind::<Integer, _>(i32::from(*business))
            .bind::<Integer, _>(color.unwrap_or(-1))
            .bind::<Integer, _>(*order)
            .bind::<BigInt, _>(*at_ms)
            .execute(c)?;
        }
        SyncFact::QuickReply {
            id,
            shortcut,
            message,
            keywords,
            count,
            deleted,
            at_ms,
        } => {
            let keywords = keywords.join("\n");
            diesel::sql_query(
                "INSERT INTO quick_replies (id, shortcut, message, keywords, count, deleted, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT (id) DO UPDATE SET shortcut = excluded.shortcut, message = excluded.message,
                     keywords = excluded.keywords, count = excluded.count, deleted = excluded.deleted,
                     at = excluded.at
                 WHERE excluded.at > at OR (excluded.at = at AND (excluded.deleted, excluded.shortcut,
                     excluded.message, excluded.keywords, excluded.count) > (deleted, shortcut, message, keywords,
                     count))",
            )
            .bind::<Text, _>(id)
            .bind::<Text, _>(shortcut)
            .bind::<Text, _>(message)
            .bind::<Text, _>(keywords)
            .bind::<Integer, _>(*count)
            .bind::<Integer, _>(i32::from(*deleted))
            .bind::<BigInt, _>(*at_ms)
            .execute(c)?;
        }
        SyncFact::ListMember {
            list,
            chat,
            member,
            at_ms,
        } => {
            diesel::sql_query(
                "INSERT INTO chat_list_members (list, chat, member, at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (list, chat) DO UPDATE SET member = excluded.member, at = excluded.at
                 WHERE excluded.at > at OR (excluded.at = at AND excluded.member > member)",
            )
            .bind::<Text, _>(list)
            .bind::<Text, _>(chat)
            .bind::<Integer, _>(i32::from(*member))
            .bind::<BigInt, _>(*at_ms)
            .execute(c)?;
        }
        SyncFact::MemberLabel {
            chat,
            member,
            label,
            at_ms,
        } => {
            diesel::sql_query(
                "INSERT INTO member_labels (chat, member, label, at) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (chat, member) DO UPDATE SET label = excluded.label, at = excluded.at
                 WHERE excluded.at > at OR (excluded.at = at AND excluded.label > label)",
            )
            .bind::<Text, _>(chat)
            .bind::<Text, _>(member)
            .bind::<Text, _>(label.trim())
            .bind::<BigInt, _>(*at_ms)
            .execute(c)?;
        }
        SyncFact::Event(e) => events::apply_event(c, e)?,
        SyncFact::EventResponse {
            chat,
            event_id,
            responder,
            response,
            at_ms,
        } => events::apply_response(c, chat, event_id, responder, response, *at_ms)?,
        SyncFact::ChatLocked {
            chat,
            locked,
            at_ms,
        } => {
            diesel::sql_query(
                "INSERT INTO chat_locks (chat, locked, at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (chat) DO UPDATE SET locked = excluded.locked, at = excluded.at
                 WHERE excluded.at > at OR (excluded.at = at AND excluded.locked > locked)",
            )
            .bind::<Text, _>(chat)
            .bind::<Integer, _>(i32::from(*locked))
            .bind::<BigInt, _>(*at_ms)
            .execute(c)?;
        }
        SyncFact::Favorites { chats, at_ms } => {
            // A mais recente vence; no empate, a maior (mesmo resultado em qualquer ordem).
            let list = serde_json::to_string(chats).unwrap_or_else(|_| "[]".into());
            diesel::sql_query(
                "INSERT INTO favorites (id, list, at) VALUES (1, ?1, ?2)
                 ON CONFLICT (id) DO UPDATE SET list = excluded.list, at = excluded.at
                 WHERE excluded.at > at OR (excluded.at = at AND excluded.list > list)",
            )
            .bind::<Text, _>(list)
            .bind::<BigInt, _>(*at_ms)
            .execute(c)?;
        }
        SyncFact::AlbumItem { chat, id, album } => {
            // O álbum de uma mensagem não muda; o menor vence (mesmo resultado em qualquer ordem).
            if !gone(c, chat, id)? {
                diesel::sql_query(
                    "INSERT INTO message_albums (chat, id, album) VALUES (?1, ?2, ?3)
                     ON CONFLICT (chat, id) DO UPDATE SET album = excluded.album WHERE excluded.album < album",
                )
                .bind::<Text, _>(chat)
                .bind::<Text, _>(id)
                .bind::<Text, _>(album)
                .execute(c)?;
            }
        }
        SyncFact::RoundVideo { chat, id } => {
            if !gone(c, chat, id)? {
                fixed("INSERT OR IGNORE INTO message_round (chat, id) VALUES (?, ?)")
                    .bind::<Text, _>(chat)
                    .bind::<Text, _>(id)
                    .execute(c)?;
            }
        }
        SyncFact::Gif { chat, id } => {
            if !gone(c, chat, id)? {
                fixed("INSERT OR IGNORE INTO message_gifs (chat, id) VALUES (?, ?)")
                    .bind::<Text, _>(chat)
                    .bind::<Text, _>(id)
                    .execute(c)?;
            }
        }
        SyncFact::ViewOnce { chat, id } => {
            if !gone(c, chat, id)? {
                fixed("INSERT OR IGNORE INTO message_view_once (chat, id) VALUES (?, ?)")
                    .bind::<Text, _>(chat)
                    .bind::<Text, _>(id)
                    .execute(c)?;
            }
        }
        SyncFact::Expiring { chat, id, secs } => timers::apply_expiring(c, chat, id, *secs)?,
        SyncFact::Channel(ch) => channels::apply_channel(c, ch)?,
        SyncFact::ChannelLeft { chat, at_ms } => channels::apply_left(c, chat, *at_ms)?,
        SyncFact::ChannelPost {
            chat,
            id,
            server_id,
            reactions,
            at_ms,
        } => channels::apply_post(c, chat, id, *server_id, reactions, *at_ms)?,
        SyncFact::Group(g) => {
            groups::apply_group(c, g)?;
            // O nome do grupo também é o nome da conversa.
            apply_one(
                c,
                &SyncFact::ChatSeen {
                    chat: g.jid.clone(),
                    name: g.subject.clone(),
                    at_ms: g.fetched_ms,
                },
            )?;
        }
        SyncFact::GroupStale { chat, at_ms } => groups::apply_stale(c, chat, *at_ms)?,
        SyncFact::GroupReceipt {
            chat,
            id,
            participant,
            status,
        } => groups::apply_receipt(c, chat, id, participant, *status)?,
        SyncFact::StatusViewed { id } => {
            fixed("INSERT OR IGNORE INTO status_views (id) VALUES (?)")
                .bind::<Text, _>(id)
                .execute(c)?;
        }
        SyncFact::StatusMuted { jid, muted, at_ms } => {
            diesel::sql_query(
                "INSERT INTO status_mutes (jid, muted, at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (jid) DO UPDATE SET muted = excluded.muted, at = excluded.at
                 WHERE excluded.at > at OR (excluded.at = at AND excluded.muted > muted)",
            )
            .bind::<Text, _>(jid)
            .bind::<Integer, _>(i32::from(*muted))
            .bind::<BigInt, _>(*at_ms)
            .execute(c)?;
        }
        SyncFact::StatusStyle {
            id,
            background,
            font,
        } => {
            fixed(
                "INSERT INTO status_style (id, background, font) VALUES (?, ?, ?)
                 ON CONFLICT (id) DO UPDATE SET background = MAX(background, excluded.background),
                                                font = MAX(font, excluded.font)",
            )
            .bind::<Text, _>(id)
            .bind::<BigInt, _>(i64::from(*background))
            .bind::<Integer, _>(*font)
            .execute(c)?;
        }
        SyncFact::Mentions { chat, id, mentions } => groups::apply_mentions(c, chat, id, mentions)?,
        SyncFact::ChatSeen { chat, name, at_ms } => {
            ensure_chat(c, chat)?;
            fixed("UPDATE chats SET seen_at = MAX(seen_at, ?) WHERE jid = ?")
                .bind::<BigInt, _>(*at_ms)
                .bind::<Text, _>(chat)
                .execute(c)?;
            if let Some(n) = name.as_deref().filter(|n| !n.trim().is_empty()) {
                diesel::sql_query(
                    "UPDATE chats SET name = ?, name_at = ? WHERE jid = ? \
                     AND (? > name_at OR (? = name_at AND ? > COALESCE(name, '')))",
                )
                .bind::<Text, _>(n)
                .bind::<BigInt, _>(*at_ms)
                .bind::<Text, _>(chat)
                .bind::<BigInt, _>(*at_ms)
                .bind::<BigInt, _>(*at_ms)
                .bind::<Text, _>(n)
                .execute(c)?;
            }
        }
        SyncFact::UnreadHint { chat, count, at_ms } => {
            ensure_chat(c, chat)?;
            lww_int(
                c,
                "unread_hint",
                "unread_hint_at",
                chat,
                i64::from(*count),
                *at_ms,
            )?;
        }
        SyncFact::Message(m) => insert_message(c, m)?,
        SyncFact::Status { chat, id, status } => {
            diesel::sql_query(
                "INSERT INTO message_status (chat, id, status) VALUES (?, ?, ?) \
                 ON CONFLICT (chat, id) DO UPDATE SET status = MAX(status, excluded.status)",
            )
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .bind::<BigInt, _>(status.rank())
            .execute(c)?;
            if *status >= MessageStatus::Sent {
                // O servidor confirmou: sai da fila de saída.
                fixed("DELETE FROM outbox WHERE chat = ? AND id = ?")
                    .bind::<Text, _>(chat)
                    .bind::<Text, _>(id)
                    .execute(c)?;
            }
        }
        SyncFact::SendFailed {
            chat,
            id,
            failed,
            at_ms,
        } => {
            fixed("INSERT OR IGNORE INTO message_status (chat, id) VALUES (?, ?)")
                .bind::<Text, _>(chat)
                .bind::<Text, _>(id)
                .execute(c)?;
            diesel::sql_query(
                "UPDATE message_status SET failed = ?, failed_at = ? WHERE chat = ? AND id = ? \
                 AND (? > failed_at OR (? = failed_at AND ? > failed))",
            )
            .bind::<BigInt, _>(i64::from(*failed))
            .bind::<BigInt, _>(*at_ms)
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .bind::<BigInt, _>(*at_ms)
            .bind::<BigInt, _>(*at_ms)
            .bind::<BigInt, _>(i64::from(*failed))
            .execute(c)?;
        }
        SyncFact::Media { chat, id, media } => {
            if gone(c, chat, id)? {
                return Ok(());
            }
            fixed(
                "INSERT OR IGNORE INTO media (chat, id, kind, direct_path, media_key, enc_sha, sha, length,
                     mimetype, file_name, width, height, duration, thumb, waveform, url, sidecar, key_ts)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .bind::<Text, _>(media.kind.as_str())
            .bind::<Text, _>(&media.direct_path)
            .bind::<Binary, _>(&media.media_key)
            .bind::<Binary, _>(&media.file_enc_sha256)
            .bind::<Binary, _>(&media.file_sha256)
            .bind::<BigInt, _>(i64::try_from(media.file_length).unwrap_or(i64::MAX))
            .bind::<Nullable<Text>, _>(media.mimetype.as_deref())
            .bind::<Nullable<Text>, _>(media.file_name.as_deref())
            .bind::<Nullable<BigInt>, _>(media.width.map(i64::from))
            .bind::<Nullable<BigInt>, _>(media.height.map(i64::from))
            .bind::<Nullable<BigInt>, _>(media.duration_secs.map(i64::from))
            .bind::<Nullable<Binary>, _>(media.thumbnail.as_deref())
            .bind::<Nullable<Binary>, _>(media.waveform.as_deref())
            .bind::<Nullable<Text>, _>(media.url.as_deref())
            .bind::<Nullable<Binary>, _>(media.sidecar.as_deref())
            .bind::<Nullable<BigInt>, _>(media.key_timestamp)
            .execute(c)?;
        }
        SyncFact::Forwarded { chat, id, score } => {
            if gone(c, chat, id)? {
                return Ok(());
            }
            // A contagem só sobe (o mesmo fato pode chegar de novo pelo histórico).
            fixed(
                "INSERT INTO message_forwarded (chat, id, score) VALUES (?, ?, ?)
                 ON CONFLICT (chat, id) DO UPDATE SET score = MAX(score, excluded.score)",
            )
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .bind::<BigInt, _>(i64::from((*score).max(1)))
            .execute(c)?;
        }
        SyncFact::AvatarChanged { jid } => {
            fixed(
                "INSERT OR IGNORE INTO media_trash (file) SELECT file FROM avatars WHERE jid = ? AND file IS NOT NULL",
            )
            .bind::<Text, _>(jid)
            .execute(c)?;
            fixed("DELETE FROM avatars WHERE jid = ?")
                .bind::<Text, _>(jid)
                .execute(c)?;
        }
        SyncFact::Reaction {
            chat,
            target_id,
            reactor,
            emoji,
            at_ms,
        } => {
            if gone(c, chat, target_id)? {
                return Ok(());
            }
            let emoji = emoji.as_deref().filter(|e| !e.is_empty());
            fixed(
                "INSERT OR IGNORE INTO reactions (chat, target_id, reactor, emoji, at) VALUES (?, ?, ?, NULL, -1)",
            )
            .bind::<Text, _>(chat)
            .bind::<Text, _>(target_id)
            .bind::<Text, _>(reactor)
            .execute(c)?;
            fixed(
                "UPDATE reactions SET emoji = ?, at = ? WHERE chat = ? AND target_id = ? AND reactor = ?
                   AND (? > at OR (? = at AND ? > COALESCE(emoji, '')))",
            )
            .bind::<Nullable<Text>, _>(emoji)
            .bind::<BigInt, _>(*at_ms)
            .bind::<Text, _>(chat)
            .bind::<Text, _>(target_id)
            .bind::<Text, _>(reactor)
            .bind::<BigInt, _>(*at_ms)
            .bind::<BigInt, _>(*at_ms)
            .bind::<Text, _>(emoji.unwrap_or(""))
            .execute(c)?;
        }
        SyncFact::Edited {
            chat,
            id,
            text,
            at_ms,
        } => {
            if gone(c, chat, id)? {
                return Ok(());
            }
            fixed("INSERT OR IGNORE INTO message_edits (chat, id, body, at) VALUES (?, ?, '', -1)")
                .bind::<Text, _>(chat)
                .bind::<Text, _>(id)
                .execute(c)?;
            fixed(
                "UPDATE message_edits SET body = ?, at = ? WHERE chat = ? AND id = ?
                   AND (? > at OR (? = at AND ? > body))",
            )
            .bind::<Text, _>(text)
            .bind::<BigInt, _>(*at_ms)
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .bind::<BigInt, _>(*at_ms)
            .bind::<BigInt, _>(*at_ms)
            .bind::<Text, _>(text)
            .execute(c)?;
        }
        SyncFact::Revoked { chat, id, at_ms } => {
            fixed("INSERT OR IGNORE INTO message_revokes (chat, id, at) VALUES (?, ?, ?)")
                .bind::<Text, _>(chat)
                .bind::<Text, _>(id)
                .bind::<BigInt, _>(*at_ms)
                .execute(c)?;
            drop_interactions(c, chat, id)?;
            hide_revoked(c, chat, id)?;
        }
        SyncFact::DeletedForMe { chat, id, .. } => {
            fixed("INSERT OR IGNORE INTO message_tombstones (chat, id) VALUES (?, ?)")
                .bind::<Text, _>(chat)
                .bind::<Text, _>(id)
                .execute(c)?;
            fixed("DELETE FROM messages WHERE chat = ? AND id = ?")
                .bind::<Text, _>(chat)
                .bind::<Text, _>(id)
                .execute(c)?;
            drop_interactions(c, chat, id)?;
            refresh_last(c, chat)?;
        }
        SyncFact::Starred {
            chat,
            id,
            starred,
            at_ms,
        } => {
            if gone(c, chat, id)? {
                return Ok(());
            }
            fixed(
                "INSERT OR IGNORE INTO message_stars (chat, id, starred, at) VALUES (?, ?, 0, -1)",
            )
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .execute(c)?;
            fixed(
                "UPDATE message_stars SET starred = ?, at = ? WHERE chat = ? AND id = ?
                   AND (? > at OR (? = at AND ? > starred))",
            )
            .bind::<BigInt, _>(i64::from(*starred))
            .bind::<BigInt, _>(*at_ms)
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .bind::<BigInt, _>(*at_ms)
            .bind::<BigInt, _>(*at_ms)
            .bind::<BigInt, _>(i64::from(*starred))
            .execute(c)?;
        }
        SyncFact::Pinned {
            chat,
            pinned,
            at_ms,
        } => {
            ensure_chat(c, chat)?;
            lww_int(c, "pinned", "pinned_at", chat, i64::from(*pinned), *at_ms)?;
        }
        SyncFact::Archived {
            chat,
            archived,
            at_ms,
        } => {
            ensure_chat(c, chat)?;
            lww_int(
                c,
                "archived",
                "archived_at",
                chat,
                i64::from(*archived),
                *at_ms,
            )?;
        }
        SyncFact::Muted { chat, mute, at_ms } => {
            ensure_chat(c, chat)?;
            lww_int(
                c,
                "muted_until",
                "muted_at",
                chat,
                mute_value(*mute),
                *at_ms,
            )?;
        }
        SyncFact::MarkedRead { chat, read, at_ms } => {
            ensure_chat(c, chat)?;
            lww_int(
                c,
                "marked_unread",
                "read_at",
                chat,
                i64::from(!*read),
                *at_ms,
            )?;
            if *read {
                fixed("UPDATE chats SET read_through = MAX(read_through, ?) WHERE jid = ?")
                    .bind::<BigInt, _>(*at_ms)
                    .bind::<Text, _>(chat)
                    .execute(c)?;
            }
        }
        SyncFact::ChatDeleted { chat, at_ms } | SyncFact::ChatCleared { chat, at_ms } => {
            ensure_chat(c, chat)?;
            let col = if matches!(f, SyncFact::ChatDeleted { .. }) {
                "deleted_at"
            } else {
                "cleared_at"
            };
            diesel::sql_query(format!(
                "UPDATE chats SET {col} = MAX({col}, ?) WHERE jid = ?"
            ))
            .bind::<BigInt, _>(*at_ms)
            .bind::<Text, _>(chat)
            .execute(c)?;
            // Privacidade: o que foi apagado sai do disco, não só da tela (com reações, edições e favoritas).
            for sql in [
                "INSERT OR IGNORE INTO media_trash (file) SELECT local_file FROM media WHERE chat = ?1
                   AND local_file IS NOT NULL AND id IN (SELECT id FROM messages WHERE chat = ?1 AND ts <= ?2)",
                "DELETE FROM media WHERE chat = ?1 AND id IN (SELECT id FROM messages WHERE chat = ?1 AND ts <= ?2)",
                "DELETE FROM message_forwarded WHERE chat = ?1 AND id IN (SELECT id FROM messages WHERE chat = ?1 AND ts <= ?2)",
                "DELETE FROM reactions WHERE chat = ?1 AND target_id IN (SELECT id FROM messages WHERE chat = ?1 AND ts <= ?2)",
                "DELETE FROM message_edits WHERE chat = ?1 AND id IN (SELECT id FROM messages WHERE chat = ?1 AND ts <= ?2)",
                "DELETE FROM message_stars WHERE chat = ?1 AND id IN (SELECT id FROM messages WHERE chat = ?1 AND ts <= ?2)",
            ] {
                diesel::sql_query(sql)
                    .bind::<Text, _>(chat)
                    .bind::<BigInt, _>(*at_ms)
                    .execute(c)?;
            }
            fixed("DELETE FROM messages WHERE chat = ? AND ts <= ?")
                .bind::<Text, _>(chat)
                .bind::<BigInt, _>(*at_ms)
                .execute(c)?;
            refresh_last(c, chat)?;
        }
        SyncFact::ContactName {
            jid,
            full_name,
            first_name,
            at_ms,
        } => {
            let key = format!(
                "{}|{}",
                full_name.as_deref().unwrap_or(""),
                first_name.as_deref().unwrap_or("")
            );
            fixed("INSERT OR IGNORE INTO contacts (jid) VALUES (?)")
                .bind::<Text, _>(jid)
                .execute(c)?;
            diesel::sql_query(
                "UPDATE contacts SET full_name = ?, first_name = ?, contact_at = ? WHERE jid = ? \
                 AND (? > contact_at OR (? = contact_at AND ? > COALESCE(full_name, '') || '|' || COALESCE(first_name, '')))",
            )
            .bind::<Nullable<Text>, _>(full_name.as_deref())
            .bind::<Nullable<Text>, _>(first_name.as_deref())
            .bind::<BigInt, _>(*at_ms)
            .bind::<Text, _>(jid)
            .bind::<BigInt, _>(*at_ms)
            .bind::<BigInt, _>(*at_ms)
            .bind::<Text, _>(key)
            .execute(c)?;
        }
        SyncFact::PushName { jid, name, at_ms } => {
            if name.trim().is_empty() {
                return Ok(());
            }
            fixed("INSERT OR IGNORE INTO contacts (jid) VALUES (?)")
                .bind::<Text, _>(jid)
                .execute(c)?;
            diesel::sql_query(
                "UPDATE contacts SET push_name = ?, push_name_at = ? WHERE jid = ? \
                 AND (? > push_name_at OR (? = push_name_at AND ? > COALESCE(push_name, '')))",
            )
            .bind::<Text, _>(name)
            .bind::<BigInt, _>(*at_ms)
            .bind::<Text, _>(jid)
            .bind::<BigInt, _>(*at_ms)
            .bind::<BigInt, _>(*at_ms)
            .bind::<Text, _>(name)
            .execute(c)?;
        }
    }
    Ok(())
}

fn insert_message(c: &mut SqliteConnection, m: &MessageRecord) -> R<()> {
    ensure_chat(c, &m.chat)?;
    let q = m.quoted.as_ref();
    // Mensagens anteriores a um "apagar"/"limpar" já aplicado não entram, nem as apagadas só para mim
    // (mesmo resultado em qualquer ordem).
    let inserted = fixed(
        "INSERT OR IGNORE INTO messages (chat, id, from_me, sender, ts, kind, body,
             quoted_id, quoted_sender, quoted_from_me, quoted_preview, quoted_status, quoted_remote)
         SELECT ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ? FROM chats WHERE jid = ? AND ? > MAX(deleted_at, cleared_at)
           AND NOT EXISTS (SELECT 1 FROM message_tombstones t WHERE t.chat = ? AND t.id = ?)",
    )
    .bind::<Text, _>(&m.chat)
    .bind::<Text, _>(&m.id)
    .bind::<Integer, _>(i32::from(m.from_me))
    .bind::<Nullable<Text>, _>(m.sender.as_deref())
    .bind::<BigInt, _>(m.ts_ms)
    .bind::<Text, _>(m.kind.as_str())
    .bind::<Nullable<Text>, _>(m.text.as_deref())
    .bind::<Nullable<Text>, _>(q.map(|q| q.id.as_str()))
    .bind::<Nullable<Text>, _>(q.and_then(|q| q.sender.as_deref()))
    .bind::<Nullable<Integer>, _>(q.map(|q| i32::from(q.from_me)))
    .bind::<Nullable<Text>, _>(q.and_then(|q| q.preview.as_deref()))
    .bind::<Integer, _>(i32::from(q.is_some_and(|q| q.status)))
    .bind::<Nullable<Text>, _>(q.and_then(|q| q.remote.as_deref()))
    .bind::<Text, _>(&m.chat)
    .bind::<BigInt, _>(m.ts_ms)
    .bind::<Text, _>(&m.chat)
    .bind::<Text, _>(&m.id)
    .execute(c)?
        > 0;
    // C20: a mensagem decifrada toma o lugar do "aguardando" com o mesmo id (o contrário nunca: um "aguardando"
    // atrasado não apaga a de verdade, porque a inserção acima o ignora). Se a mensagem acabou de entrar, não havia
    // "aguardando" com o mesmo id (a chave é a mesma): pula as duas atualizações, o caso comum na sincronização.
    if !inserted && m.kind != MessageKind::Pending {
        fixed(
            "UPDATE messages SET sender = ?, ts = ?, kind = ?, body = ?, quoted_id = ?, quoted_sender = ?,
                 quoted_from_me = ?, quoted_preview = ?, quoted_status = ?, quoted_remote = ?
             WHERE chat = ? AND id = ? AND from_me = ? AND kind = 'pending'",
        )
        .bind::<Nullable<Text>, _>(m.sender.as_deref())
        .bind::<BigInt, _>(m.ts_ms)
        .bind::<Text, _>(m.kind.as_str())
        .bind::<Nullable<Text>, _>(m.text.as_deref())
        .bind::<Nullable<Text>, _>(q.map(|q| q.id.as_str()))
        .bind::<Nullable<Text>, _>(q.and_then(|q| q.sender.as_deref()))
        .bind::<Nullable<Integer>, _>(q.map(|q| i32::from(q.from_me)))
        .bind::<Nullable<Text>, _>(q.and_then(|q| q.preview.as_deref()))
        .bind::<Integer, _>(i32::from(q.is_some_and(|q| q.status)))
        .bind::<Nullable<Text>, _>(q.and_then(|q| q.remote.as_deref()))
        .bind::<Text, _>(&m.chat)
        .bind::<Text, _>(&m.id)
        .bind::<Integer, _>(i32::from(m.from_me))
        .execute(c)?;
        fixed(
            "UPDATE chats SET last_kind = ?, last_body = ?
             WHERE jid = ? AND last_id = ? AND last_from_me = ? AND last_kind = 'pending'",
        )
        .bind::<Text, _>(m.kind.as_str())
        .bind::<Nullable<Text>, _>(m.text.as_deref())
        .bind::<Text, _>(&m.chat)
        .bind::<Text, _>(&m.id)
        .bind::<Integer, _>(i32::from(m.from_me))
        .execute(c)?;
    }
    // Última mensagem: a maior (ts, id, from_me) vence, em qualquer ordem de chegada. Mesma condição de
    // aceitação da inserção acima, para nunca apontar para uma mensagem que não entrou.
    fixed(
        "UPDATE chats SET last_ts = ?, last_id = ?, last_from_me = ?, last_kind = ?, last_body = ?
         WHERE jid = ? AND ? > MAX(deleted_at, cleared_at)
           AND NOT EXISTS (SELECT 1 FROM message_tombstones t WHERE t.chat = ? AND t.id = ?)
           AND (last_ts IS NULL OR (?, ?, ?) > (last_ts, last_id, last_from_me))",
    )
    .bind::<BigInt, _>(m.ts_ms)
    .bind::<Text, _>(&m.id)
    .bind::<Integer, _>(i32::from(m.from_me))
    .bind::<Text, _>(m.kind.as_str())
    .bind::<Nullable<Text>, _>(m.text.as_deref())
    .bind::<Text, _>(&m.chat)
    .bind::<BigInt, _>(m.ts_ms)
    .bind::<Text, _>(&m.chat)
    .bind::<Text, _>(&m.id)
    .bind::<BigInt, _>(m.ts_ms)
    .bind::<Text, _>(&m.id)
    .bind::<Integer, _>(i32::from(m.from_me))
    .execute(c)?;
    // Já apagada para todos: o conteúdo não fica no disco (verificação barata antes das atualizações).
    if gone(c, &m.chat, &m.id)? {
        hide_revoked(c, &m.chat, &m.id)?;
    }
    Ok(())
}

/// A mensagem foi apagada para todos ou só para mim (interações atrasadas são descartadas).
fn gone(c: &mut SqliteConnection, chat: &str, id: &str) -> R<bool> {
    #[derive(QueryableByName)]
    struct N {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let r: N = fixed(
        "SELECT EXISTS (SELECT 1 FROM message_revokes WHERE chat = ? AND id = ?)
              + EXISTS (SELECT 1 FROM message_tombstones WHERE chat = ? AND id = ?) AS n",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .get_result(c)?;
    Ok(r.n > 0)
}

/// Remove o conteúdo de uma mensagem apagada para todos (texto, prévia da citação e a prévia na lista).
fn hide_revoked(c: &mut SqliteConnection, chat: &str, id: &str) -> R<()> {
    fixed(
        "DELETE FROM transcripts WHERE chat = ? AND id = ?
           AND EXISTS (SELECT 1 FROM message_revokes r WHERE r.chat = ? AND r.id = ?)",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .execute(c)?;
    fixed(
        "UPDATE messages SET body = NULL, quoted_preview = NULL WHERE chat = ? AND id = ?
           AND EXISTS (SELECT 1 FROM message_revokes r WHERE r.chat = ? AND r.id = ?)",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .execute(c)?;
    fixed(
        "UPDATE chats SET last_body = NULL WHERE jid = ? AND last_id = ?
           AND EXISTS (SELECT 1 FROM message_revokes r WHERE r.chat = ? AND r.id = ?)",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .execute(c)?;
    Ok(())
}

/// Apaga reações, edição, favorita e mídia de uma mensagem (o arquivo baixado vai para a lixeira do app).
fn drop_interactions(c: &mut SqliteConnection, chat: &str, id: &str) -> R<()> {
    for sql in [
        "INSERT OR IGNORE INTO media_trash (file)
           SELECT local_file FROM media WHERE chat = ? AND id = ? AND local_file IS NOT NULL",
        "DELETE FROM media WHERE chat = ? AND id = ?",
        "DELETE FROM message_forwarded WHERE chat = ? AND id = ?",
        "DELETE FROM message_view_once WHERE chat = ? AND id = ?",
        "DELETE FROM message_gifs WHERE chat = ? AND id = ?",
        "DELETE FROM message_round WHERE chat = ? AND id = ?",
        "DELETE FROM message_albums WHERE chat = ? AND id = ?",
        "DELETE FROM message_pins WHERE chat = ? AND id = ?",
        "DELETE FROM message_cards WHERE chat = ? AND id = ?",
        "DELETE FROM reactions WHERE chat = ? AND target_id = ?",
        "DELETE FROM message_edits WHERE chat = ? AND id = ?",
        "DELETE FROM message_stars WHERE chat = ? AND id = ?",
    ] {
        diesel::sql_query(sql)
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .execute(c)?;
    }
    Ok(())
}

/// Recalcula a última mensagem a partir do que sobrou (depois de apagar ou limpar).
fn refresh_last(c: &mut SqliteConnection, chat: &str) -> R<()> {
    diesel::sql_query(
        "UPDATE chats SET (last_ts, last_id, last_from_me, last_kind, last_body) = \
           (SELECT ts, id, from_me, kind, body FROM messages WHERE chat = ? \
            ORDER BY ts DESC, id DESC, from_me DESC LIMIT 1) \
         WHERE jid = ?",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(chat)
    .execute(c)?;
    Ok(())
}

/// Aplica um lote de fatos numa transação (tudo ou nada). Usado antes de confirmar mensagens ao servidor.
pub fn apply(c: &mut SqliteConnection, facts: &[SyncFact]) -> R<()> {
    c.immediate_transaction(|c| {
        // LIDs de número já conhecido vão para o número (uma conversa só por pessoa).
        let canonical = lids::canonical(c, facts)?;
        for f in canonical.as_deref().unwrap_or(facts) {
            apply_one(c, f)?;
        }
        Ok::<_, SyncError>(())
    })
}

/// Tamanho de cada pedaço de [`apply_chunked`]: perto de 0,1 s de trava de escrita (cerca de 11 000 fatos por segundo,
/// medido em `tests/perf.rs`, com as consultas guardadas preparadas; antes eram 3 700).
pub const APPLY_CHUNK: usize = 1_000;

/// Como [`apply`], mas os lotes grandes (blocos de histórico, com dezenas de milhares de fatos) vão em pedaços de
/// [`APPLY_CHUNK`], cada um na sua transação. Uma transação só segurava a trava de escrita do banco por 10 a 15 s: o
/// bloco seguinte desistia ("database is locked") e o resto do app ficava sem conexão.
///
/// O resultado é o mesmo de [`apply`]: os fatos convergem em qualquer ordem e repetidos (`tests/convergence.rs`).
/// Os mapeamentos LID → número vão primeiro, para os pedaços seguintes já os acharem no banco. Se um pedaço falhar,
/// os anteriores ficam gravados e quem chamou reenvia o lote inteiro (reaplicar não muda nada).
pub fn apply_chunked(c: &mut SqliteConnection, facts: &[SyncFact]) -> R<()> {
    if facts.len() <= APPLY_CHUNK {
        return apply(c, facts);
    }
    let (maps, rest): (Vec<&SyncFact>, Vec<&SyncFact>) = facts
        .iter()
        .partition(|f| matches!(f, SyncFact::LidMapped { .. }));
    let ordered: Vec<SyncFact> = maps.into_iter().chain(rest).cloned().collect();
    for part in ordered.chunks(APPLY_CHUNK) {
        apply(c, part)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- consultas

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ChatFilter {
    All,
    Unread,
    Groups,
    Archived,
    /// Favoritas (B09).
    Favorites,
    /// Trancadas (B10).
    Locked,
}

/// Minha etiqueta no grupo (F11); vazia = nenhuma.
pub fn my_member_label(c: &mut SqliteConnection, chat: &str) -> R<String> {
    #[derive(QueryableByName)]
    struct L {
        #[diesel(sql_type = Text)]
        label: String,
    }
    Ok(
        fixed("SELECT label FROM member_labels WHERE chat = ? AND member = 'me'")
            .bind::<Text, _>(chat)
            .get_result::<L>(c)
            .optional()?
            .map(|l| l.label)
            .unwrap_or_default(),
    )
}

/// Conversas trancadas (B10).
pub fn locked_chats(c: &mut SqliteConnection) -> R<std::collections::HashSet<String>> {
    #[derive(QueryableByName)]
    struct J {
        #[diesel(sql_type = Text)]
        chat: String,
    }
    let rows: Vec<J> = fixed("SELECT chat FROM chat_locks WHERE locked = 1").load(c)?;
    Ok(rows.into_iter().map(|r| r.chat).collect())
}

/// Lista de conversas criada pela pessoa (B08), com quem está nela.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChatListView {
    pub id: String,
    pub name: String,
    pub chats: Vec<String>,
    /// Etiqueta do WhatsApp Business (C32): editada no celular; aqui só se põe e tira conversas.
    pub business: bool,
    /// Cor da etiqueta (índice da paleta do WhatsApp), quando houver.
    pub color: Option<i32>,
}

/// Resposta rápida do WhatsApp Business (C32).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct QuickReplyView {
    pub id: String,
    /// Sem a barra: "obrigado" para "/obrigado".
    pub shortcut: String,
    pub message: String,
    pub keywords: Vec<String>,
    pub count: i32,
}

/// Respostas rápidas, por atalho.
pub fn quick_replies(c: &mut SqliteConnection) -> R<Vec<QuickReplyView>> {
    #[derive(QueryableByName)]
    struct Q {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = Text)]
        shortcut: String,
        #[diesel(sql_type = Text)]
        message: String,
        #[diesel(sql_type = Text)]
        keywords: String,
        #[diesel(sql_type = Integer)]
        count: i32,
    }
    let rows: Vec<Q> = fixed(
        "SELECT id, shortcut, message, keywords, count FROM quick_replies
         WHERE deleted = 0 AND shortcut <> '' AND message <> '' ORDER BY shortcut COLLATE NOCASE, id",
    )
    .load(c)?;
    Ok(rows
        .into_iter()
        .map(|q| QuickReplyView {
            id: q.id,
            shortcut: q.shortcut,
            message: q.message,
            keywords: q
                .keywords
                .split('\n')
                .filter(|k| !k.is_empty())
                .map(str::to_owned)
                .collect(),
            count: q.count,
        })
        .collect())
}

/// Conta do WhatsApp Business (C32): o celular sincroniza etiquetas comerciais (o Business já vem com as suas) ou
/// respostas rápidas. Conta comum não tem nenhuma das duas, e a interface comercial não aparece.
pub fn is_business(c: &mut SqliteConnection) -> R<bool> {
    #[derive(QueryableByName)]
    struct B {
        #[diesel(sql_type = Integer)]
        b: i32,
    }
    let r: B = fixed(
        "SELECT (EXISTS (SELECT 1 FROM chat_lists WHERE business = 1 AND deleted = 0)
              OR EXISTS (SELECT 1 FROM quick_replies WHERE deleted = 0)) AS b",
    )
    .get_result(c)?;
    Ok(r.b != 0)
}

/// Respostas prontas pessoais (conta comum): só neste computador. O id leva o prefixo `p` para não se confundir
/// com o das respostas sincronizadas.
pub fn personal_replies(c: &mut SqliteConnection) -> R<Vec<QuickReplyView>> {
    #[derive(QueryableByName)]
    struct Q {
        #[diesel(sql_type = BigInt)]
        id: i64,
        #[diesel(sql_type = Text)]
        shortcut: String,
        #[diesel(sql_type = Text)]
        message: String,
    }
    let rows: Vec<Q> = fixed(
        "SELECT id, shortcut, message FROM personal_replies ORDER BY shortcut COLLATE NOCASE, id",
    )
    .load(c)?;
    Ok(rows
        .into_iter()
        .map(|q| QuickReplyView {
            id: format!("p{}", q.id),
            shortcut: q.shortcut,
            message: q.message,
            keywords: vec![],
            count: 0,
        })
        .collect())
}

fn personal_id(id: &str) -> Option<i64> {
    id.strip_prefix('p')?.parse().ok()
}

/// Cria (`id` = None) ou edita uma resposta pronta pessoal; devolve o id. O atalho já vem validado.
pub fn save_personal_reply(
    c: &mut SqliteConnection,
    id: Option<&str>,
    shortcut: &str,
    message: &str,
) -> R<String> {
    if let Some(id) = id {
        let n = personal_id(id)
            .ok_or_else(|| SyncError::Rejected("resposta pronta não encontrada".into()))?;
        let changed = fixed("UPDATE personal_replies SET shortcut = ?, message = ? WHERE id = ?")
            .bind::<Text, _>(shortcut)
            .bind::<Text, _>(message)
            .bind::<BigInt, _>(n)
            .execute(c)?;
        if changed == 0 {
            return Err(SyncError::Rejected("resposta pronta não encontrada".into()));
        }
        return Ok(id.to_owned());
    }
    #[derive(QueryableByName)]
    struct N {
        #[diesel(sql_type = BigInt)]
        id: i64,
    }
    let r: N = fixed("INSERT INTO personal_replies (shortcut, message) VALUES (?, ?) RETURNING id")
        .bind::<Text, _>(shortcut)
        .bind::<Text, _>(message)
        .get_result(c)?;
    Ok(format!("p{}", r.id))
}

/// Apaga a resposta pronta pessoal.
pub fn delete_personal_reply(c: &mut SqliteConnection, id: &str) -> R<()> {
    let n = personal_id(id)
        .ok_or_else(|| SyncError::Rejected("resposta pronta não encontrada".into()))?;
    fixed("DELETE FROM personal_replies WHERE id = ?")
        .bind::<BigInt, _>(n)
        .execute(c)?;
    Ok(())
}

/// A conversa avisa mesmo com o Não perturbe ligado (M08).
pub fn dnd_exception(c: &mut SqliteConnection, chat: &str) -> R<bool> {
    #[derive(QueryableByName)]
    struct N {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let r: N = fixed("SELECT EXISTS (SELECT 1 FROM dnd_exceptions WHERE chat = ?) AS n")
        .bind::<Text, _>(chat)
        .get_result(c)?;
    Ok(r.n == 1)
}

/// Liga ou desliga a exceção do Não perturbe para a conversa.
pub fn set_dnd_exception(c: &mut SqliteConnection, chat: &str, on: bool) -> R<()> {
    if on {
        fixed("INSERT OR IGNORE INTO dnd_exceptions (chat) VALUES (?)")
    } else {
        fixed("DELETE FROM dnd_exceptions WHERE chat = ?")
    }
    .bind::<Text, _>(chat)
    .execute(c)?;
    Ok(())
}

/// Próximo id de resposta rápida livre.
pub fn next_quick_reply_id(c: &mut SqliteConnection) -> R<String> {
    #[derive(QueryableByName)]
    struct N {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let n: N = fixed(
        "SELECT COALESCE(MAX(CAST(id AS INTEGER)), 0) + 1 AS n FROM quick_replies WHERE id GLOB '[0-9]*'",
    )
    .get_result(c)?;
    Ok(n.n.max(1).to_string())
}

/// Listas criadas pela pessoa (B08), na ordem do celular.
pub fn chat_lists(c: &mut SqliteConnection) -> R<Vec<ChatListView>> {
    #[derive(QueryableByName)]
    struct L {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = Text)]
        name: String,
        #[diesel(sql_type = Integer)]
        business: i32,
        #[diesel(sql_type = Integer)]
        color: i32,
    }
    #[derive(QueryableByName)]
    struct M {
        #[diesel(sql_type = Text)]
        list: String,
        #[diesel(sql_type = Text)]
        chat: String,
    }
    let lists: Vec<L> = diesel::sql_query(
        // As criadas pela pessoa e as etiquetas do WhatsApp Business (C32); as embutidas do celular ficam de fora.
        "SELECT id, name, business, color FROM chat_lists
         WHERE deleted = 0 AND name <> '' AND (custom = 1 OR business = 1)
         ORDER BY business, ord, name, id",
    )
    .load(c)?;
    let members: Vec<M> =
        fixed("SELECT list, chat FROM chat_list_members WHERE member = 1 ORDER BY list, chat")
            .load(c)?;
    Ok(lists
        .into_iter()
        .map(|l| ChatListView {
            chats: members
                .iter()
                .filter(|m| m.list == l.id)
                .map(|m| m.chat.clone())
                .collect(),
            id: l.id,
            name: l.name,
            business: l.business != 0,
            color: (l.color >= 0).then_some(l.color),
        })
        .collect())
}

/// Próximo id de lista livre (o WhatsApp numera as etiquetas).
pub fn next_list_id(c: &mut SqliteConnection) -> R<String> {
    #[derive(QueryableByName)]
    struct N {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let n: N = fixed(
        "SELECT COALESCE(MAX(CAST(id AS INTEGER)), 0) + 1 AS n FROM chat_lists WHERE id GLOB '[0-9]*'",
    )
    .get_result(c)?;
    Ok(n.n.max(1).to_string())
}

/// Mensagem recebida que acompanha uma denúncia (E10): a indicada, ou a mais recente recebida na conversa
/// (de `sender`, num grupo, quando dado). Devolve (id, horário em ms, autor).
pub fn report_target(
    c: &mut SqliteConnection,
    chat: &str,
    id: Option<&str>,
    sender: Option<&str>,
) -> R<Option<(String, i64, Option<String>)>> {
    #[derive(QueryableByName)]
    struct M {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = BigInt)]
        ts: i64,
        #[diesel(sql_type = Nullable<Text>)]
        sender: Option<String>,
    }
    let m: Option<M> = diesel::sql_query(
        "SELECT id, ts, sender FROM messages
         WHERE chat = ?1 AND from_me = 0 AND kind <> 'system'
           AND (?2 IS NULL OR id = ?2) AND (?3 IS NULL OR sender = ?3)
         ORDER BY ts DESC, id DESC LIMIT 1",
    )
    .bind::<Text, _>(chat)
    .bind::<Nullable<Text>, _>(id)
    .bind::<Nullable<Text>, _>(sender)
    .get_result(c)
    .optional()?;
    Ok(m.map(|m| (m.id, m.ts, m.sender)))
}

/// Conversas favoritas (B09), na ordem do celular.
pub fn favorites(c: &mut SqliteConnection) -> R<Vec<String>> {
    #[derive(QueryableByName)]
    struct L {
        #[diesel(sql_type = Text)]
        list: String,
    }
    let l: Option<L> = fixed("SELECT list FROM favorites WHERE id = 1")
        .get_result(c)
        .optional()?;
    Ok(l.and_then(|l| serde_json::from_str(&l.list).ok())
        .unwrap_or_default())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LastMessage {
    pub from_me: bool,
    pub kind: MessageKind,
    pub preview: Option<String>,
    pub ts_ms: f64,
    /// Estado de entrega quando a última mensagem é desta conta.
    pub status: Option<MessageStatus>,
    pub failed: bool,
}

// Tempos em `f64`: o TypeScript não tem i64, e milissegundos cabem com folga num f64 (2^53).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChatSummary {
    pub jid: String,
    pub kind: ChatKind,
    pub title: String,
    pub last_message: Option<LastMessage>,
    pub last_activity_ms: f64,
    pub unread: u32,
    pub marked_unread: bool,
    pub pinned: bool,
    pub archived: bool,
    /// 0 = som ativo; -1 = para sempre; > 0 = até (ms).
    pub muted_until_ms: f64,
    /// Nome da comunidade de que o grupo faz parte (G01), quando conhecido.
    pub community: Option<String>,
    /// Está nas favoritas (B09).
    pub favorite: bool,
    /// Trancada (B10): só aparece na pasta das trancadas.
    pub locked: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChatList {
    pub chats: Vec<ChatSummary>,
    /// Quantas conversas passam no filtro e na busca (a página pode trazer menos).
    pub total: u32,
    pub archived_count: u32,
    pub unread_chats: u32,
    /// Quantas trancadas (B10), para a entrada da pasta.
    pub locked_count: u32,
}

#[derive(QueryableByName)]
struct ChatRow {
    #[diesel(sql_type = Text)]
    jid: String,
    #[diesel(sql_type = Text)]
    kind: String,
    #[diesel(sql_type = Nullable<Text>)]
    title: Option<String>,
    #[diesel(sql_type = BigInt)]
    seen_at: i64,
    #[diesel(sql_type = BigInt)]
    pinned: i64,
    #[diesel(sql_type = BigInt)]
    pinned_at: i64,
    #[diesel(sql_type = BigInt)]
    archived: i64,
    #[diesel(sql_type = BigInt)]
    muted_until: i64,
    #[diesel(sql_type = BigInt)]
    marked_unread: i64,
    #[diesel(sql_type = BigInt)]
    read_through: i64,
    #[diesel(sql_type = BigInt)]
    unread_hint: i64,
    #[diesel(sql_type = BigInt)]
    unread_hint_at: i64,
    #[diesel(sql_type = BigInt)]
    unread_live: i64,
    #[diesel(sql_type = Nullable<BigInt>)]
    last_ts: Option<i64>,
    #[diesel(sql_type = Nullable<Text>)]
    last_kind: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    last_body: Option<String>,
    #[diesel(sql_type = Nullable<BigInt>)]
    last_from_me: Option<i64>,
    #[diesel(sql_type = Nullable<BigInt>)]
    last_status: Option<i64>,
    #[diesel(sql_type = Nullable<BigInt>)]
    last_failed: Option<i64>,
    #[diesel(sql_type = Nullable<Text>)]
    last_edit_body: Option<String>,
    #[diesel(sql_type = BigInt)]
    last_revoked: i64,
    #[diesel(sql_type = Nullable<Text>)]
    community: Option<String>,
}

static CHAT_SELECT: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    CHAT_SELECT_TEMPLATE
        .replace(
            "{group_status}",
            &groups::group_status_sql("c.jid", "c.last_id"),
        )
        .replace("{self_title}", SELF_TITLE)
});

const CHAT_SELECT_TEMPLATE: &str = "\
SELECT c.jid, c.kind,
       CASE WHEN c.jid = (SELECT value FROM meta WHERE key = 'conta.own_jid') THEN '{self_title}'
            ELSE COALESCE(c.name, ct.full_name, ct.first_name, ct.push_name) END AS title,
       c.seen_at, c.pinned, c.pinned_at, c.archived, c.muted_until, c.marked_unread, c.read_through,
       c.unread_hint, c.unread_hint_at,
       -- Só conta quando a última mensagem é posterior à última leitura (caso raro numa lista grande).
       CASE WHEN c.last_ts > MAX(c.read_through, c.unread_hint_at)
            THEN (SELECT COUNT(*) FROM messages m WHERE m.chat = c.jid AND m.from_me = 0 AND m.kind <> 'system'
                    AND m.ts > MAX(c.read_through, c.unread_hint_at))
            ELSE 0 END AS unread_live,
       c.last_ts, c.last_kind, c.last_body, c.last_from_me,
       NULLIF(MAX(COALESCE(s.status, 0), COALESCE(CASE WHEN c.kind = 'group' AND c.last_from_me = 1
                                                      THEN {group_status} END, 0)), 0) AS last_status,
       s.failed AS last_failed,
       le.body AS last_edit_body, (lr.id IS NOT NULL) AS last_revoked, cn.name AS community
FROM chats c LEFT JOIN contacts ct ON ct.jid = c.jid
LEFT JOIN group_parents gp ON gp.chat = c.jid
LEFT JOIN community_names cn ON cn.jid = gp.parent
LEFT JOIN message_edits le ON le.chat = c.jid AND le.id = c.last_id
LEFT JOIN message_revokes lr ON lr.chat = c.jid AND lr.id = c.last_id
LEFT JOIN message_status s ON c.last_from_me = 1 AND s.chat = c.jid AND s.id = c.last_id
WHERE c.jid <> 'status@broadcast' AND c.kind <> 'newsletter' AND (c.deleted_at = 0 OR c.seen_at > c.deleted_at OR c.last_ts IS NOT NULL)";

/// Título de reserva: número com "+" para conversas diretas por telefone; texto genérico para o resto.
fn fallback_title(jid: &str, kind: ChatKind) -> String {
    let (user, server) = jid.split_once('@').unwrap_or((jid, ""));
    let user = user.split([':', '.']).next().unwrap_or(user);
    match (kind, server) {
        (ChatKind::Direct, "s.whatsapp.net" | "c.us")
            if user.chars().all(|c| c.is_ascii_digit()) =>
        {
            format!("+{user}")
        }
        (ChatKind::Group, _) => pick("Grupo sem nome", "Unnamed group").into(),
        (ChatKind::Newsletter, _) => pick("Canal", "Channel").into(),
        _ => pick("Contato sem nome", "Unnamed contact").into(),
    }
}

/// Título da conversa consigo mesmo (B12), como a consulta devolve.
const SELF_TITLE: &str = "Você (mensagem para você)";

/// Título guardado, no idioma da interface, ou o de reserva.
fn shown_title(title: Option<String>, jid: &str, kind: ChatKind) -> String {
    match title.filter(|t| !t.trim().is_empty()) {
        Some(t) if t == SELF_TITLE => pick(SELF_TITLE, "You (message yourself)").into(),
        Some(t) => t,
        None => fallback_title(jid, kind),
    }
}

pub(crate) fn preview(kind: MessageKind, body: Option<String>) -> Option<String> {
    let body = body.filter(|b| !b.trim().is_empty());
    let (pt, en) = match (kind, body) {
        // Linha de sistema: o texto é montado depois, com os nomes (ver `system_previews`).
        (MessageKind::System, b) => return b,
        (_, Some(b)) => return Some(b.chars().take(140).collect()),
        (MessageKind::Image, None) => ("Foto", "Photo"),
        (MessageKind::Video, None) => ("Vídeo", "Video"),
        (MessageKind::Audio, None) => ("Áudio", "Audio"),
        (MessageKind::VoiceNote, None) => ("Mensagem de voz", "Voice message"),
        (MessageKind::Document, None) => ("Documento", "Document"),
        (MessageKind::Sticker, None) => ("Figurinha", "Sticker"),
        (MessageKind::Location, None) => ("Localização", "Location"),
        (MessageKind::Contact, None) => ("Contato", "Contact"),
        (MessageKind::Poll, None) => ("Enquete", "Poll"),
        (MessageKind::Event, None) => ("Evento", "Event"),
        (MessageKind::Pending, None) => (
            "Aguardando esta mensagem. Isso pode levar algum tempo.",
            "Waiting for this message. This may take a while.",
        ),
        _ => return None,
    };
    Some(pick(pt, en).into())
}

/// "Mensagem apagada" no idioma da interface.
fn revoked_text() -> String {
    pick(REVOKED, "This message was deleted").into()
}

/// Estado exibido de uma mensagem enviada: sem registro, ela veio de outro aparelho desta conta e já foi
/// aceita pelo servidor. "Falhou" só aparece enquanto não chegou ao servidor.
fn shown_status(
    from_me: bool,
    status: Option<i64>,
    failed: Option<i64>,
) -> (Option<MessageStatus>, bool) {
    if !from_me {
        return (None, false);
    }
    let st = status
        .and_then(MessageStatus::from_rank)
        .unwrap_or(MessageStatus::Sent);
    (Some(st), st == MessageStatus::Pending && failed == Some(1))
}

/// Resumo da conversa e o carimbo de quando foi fixada (para ordenar as fixadas).
fn summary(r: ChatRow) -> (ChatSummary, i64) {
    let kind = ChatKind::parse(&r.kind);
    // Retrato do celular (histórico) mais novo que a última leitura: vale até o carimbo dele, e só as
    // recebidas depois somam. Sem retrato mais novo: as recebidas depois da última leitura.
    let unread = if r.unread_hint_at > r.read_through {
        r.unread_hint + r.unread_live
    } else {
        r.unread_live
    };
    let last_message = r.last_ts.map(|ts| {
        let k = MessageKind::parse(r.last_kind.as_deref().unwrap_or("other"));
        let from_me = r.last_from_me == Some(1);
        let (status, failed) = shown_status(from_me, r.last_status, r.last_failed);
        LastMessage {
            from_me,
            kind: k,
            preview: if r.last_revoked == 1 {
                Some(revoked_text())
            } else {
                preview(k, r.last_edit_body.or(r.last_body))
            },
            ts_ms: ts as f64,
            status,
            failed,
        }
    });
    let s = ChatSummary {
        title: shown_title(r.title, &r.jid, kind),
        kind,
        last_activity_ms: r.last_ts.unwrap_or(0).max(r.seen_at) as f64,
        last_message,
        unread: u32::try_from(unread.max(0)).unwrap_or(u32::MAX),
        marked_unread: r.marked_unread == 1,
        pinned: r.pinned == 1,
        archived: r.archived == 1,
        muted_until_ms: r.muted_until as f64,
        community: r.community.filter(|n| !n.trim().is_empty()),
        favorite: false,
        locked: false,
        jid: r.jid,
    };
    (s, r.pinned_at)
}

/// Lista de conversas: fixadas primeiro (a fixada mais recentemente no topo), depois por atividade.
pub fn list_chats(
    c: &mut SqliteConnection,
    filter: ChatFilter,
    query: Option<&str>,
) -> R<ChatList> {
    let rows: Vec<ChatRow> = diesel::sql_query(CHAT_SELECT.as_str()).load(c)?;
    let mut all: Vec<(ChatSummary, i64)> = rows.into_iter().map(summary).collect();
    let favs: std::collections::HashSet<String> = favorites(c)?.into_iter().collect();
    let locked = locked_chats(c)?;
    for (s, _) in &mut all {
        system_preview(c, s);
        s.favorite = favs.contains(&s.jid);
        s.locked = locked.contains(&s.jid);
    }
    // Cascas: o histórico do celular manda conversas sem nenhuma mensagem (o contato foi aberto e nada foi enviado,
    // muitas vezes alguém da agenda). O celular e o WhatsApp Web não mostram; aqui também não. Ficam os grupos, as
    // fixadas, as favoritas, as que têm rascunho e as limpas (já tiveram mensagens; "limpar" mantém a conversa). Abrir uma delas por "Nova conversa" continua funcionando (`chat_summary`).
    let drafted = kept_empty_chats(c)?;
    all.retain(|(s, _)| {
        s.last_message.is_some()
            || s.kind == ChatKind::Group
            || s.pinned
            || s.favorite
            || drafted.contains(&s.jid)
    });
    let locked_count = all.iter().filter(|(s, _)| s.locked).count() as u32;
    // Trancadas (B10) ficam fora de tudo, menos da própria pasta.
    if filter != ChatFilter::Locked {
        all.retain(|(s, _)| !s.locked);
    }
    let archived_count = all.iter().filter(|(s, _)| s.archived).count() as u32;
    let unread_chats = all
        .iter()
        .filter(|(s, _)| !s.archived && (s.unread > 0 || s.marked_unread))
        .count() as u32;
    let q = query
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(str::to_lowercase);
    all.retain(|(s, _)| {
        let by_filter = match filter {
            ChatFilter::All => !s.archived,
            ChatFilter::Unread => !s.archived && (s.unread > 0 || s.marked_unread),
            ChatFilter::Groups => !s.archived && s.kind == ChatKind::Group,
            ChatFilter::Favorites => !s.archived && s.favorite,
            ChatFilter::Locked => s.locked,
            ChatFilter::Archived => s.archived,
        };
        by_filter
            && q.as_ref()
                .is_none_or(|q| s.title.to_lowercase().contains(q.as_str()))
    });
    all.sort_by(|(a, a_pin), (b, b_pin)| {
        b.pinned
            .cmp(&a.pinned)
            .then(if a.pinned {
                b_pin.cmp(a_pin)
            } else {
                std::cmp::Ordering::Equal
            })
            .then(b.last_activity_ms.total_cmp(&a.last_activity_ms))
            .then(a.jid.cmp(&b.jid))
    });
    Ok(ChatList {
        total: u32::try_from(all.len()).unwrap_or(u32::MAX),
        chats: all.into_iter().map(|(s, _)| s).collect(),
        archived_count,
        unread_chats,
        locked_count,
    })
}

/// Texto exibido no lugar de uma mensagem apagada para todos.
pub const REVOKED: &str = "Mensagem apagada";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct QuotedView {
    pub id: String,
    pub from_me: bool,
    pub sender_name: Option<String>,
    pub preview: Option<String>,
    /// A citada é um status (resposta a status).
    pub status: bool,
    /// Nome da conversa de onde veio a citada, quando é outra (resposta em particular, C04).
    pub remote_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ReactionView {
    pub emoji: String,
    pub count: u32,
    /// Esta conta reagiu com este emoji.
    pub mine: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MessageView {
    pub id: String,
    pub from_me: bool,
    /// Nome do autor em grupos.
    pub sender_name: Option<String>,
    pub ts_ms: f64,
    pub kind: MessageKind,
    /// Texto atual (com a edição mais recente, se houver).
    pub body: Option<String>,
    /// Texto de reserva para mídia sem legenda ("Foto", "Mensagem de voz"…) e para apagadas.
    pub placeholder: Option<String>,
    /// Estado de entrega (só nas enviadas por esta conta).
    pub status: Option<MessageStatus>,
    /// O envio desistiu; a interface oferece "Tentar de novo".
    pub failed: bool,
    pub quoted: Option<QuotedView>,
    pub media: Option<MediaView>,
    pub reactions: Vec<ReactionView>,
    pub edited: bool,
    pub revoked: bool,
    pub starred: bool,
    pub forwarded: bool,
    /// Encaminhada muitas vezes (C05): "Encaminhada com frequência".
    pub forwarded_many: bool,
    /// Visualização única (C16): o conteúdo não aparece aqui.
    pub view_once: bool,
    /// O vídeo é um GIF (D04): toca em loop, sem som.
    pub gif: bool,
    /// Vídeo-mensagem circular (D09).
    pub round: bool,
    /// Figurinha com som: o áudio fica na mídia `{id}#audio` (0.1.14).
    pub sticker_audio: bool,
    /// Álbum de que a foto ou o vídeo faz parte (D02).
    pub album: Option<String>,
    /// Etiqueta de quem mandou, no grupo (F11).
    pub sender_label: Option<String>,
    /// Contato compartilhado ou localização (C24, C25).
    pub card: Option<ponte_core_domain::card::Card>,
    /// Pessoas citadas com "@" (C10).
    pub mentions: Vec<MentionView>,
    /// Autor (em grupos e status).
    pub sender: Option<String>,
    /// Transcrição local da mensagem de voz (D08), quando feita.
    pub transcript: Option<String>,
}

/// Guarda a transcrição local de uma mensagem de voz (D08). Só se a mensagem ainda existe e não foi apagada.
pub fn set_transcript(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
    text: &str,
    at_ms: i64,
) -> R<bool> {
    let n = diesel::sql_query(
        "INSERT OR REPLACE INTO transcripts (chat, id, body, at)
         SELECT ?1, ?2, ?3, ?4 WHERE EXISTS (SELECT 1 FROM messages WHERE chat = ?1 AND id = ?2)
           AND NOT EXISTS (SELECT 1 FROM message_revokes WHERE chat = ?1 AND id = ?2)",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .bind::<Text, _>(text)
    .bind::<BigInt, _>(at_ms)
    .execute(c)?;
    Ok(n > 0)
}

/// Mídia como a interface mostra: dados para o espaço reservado e a miniatura; o arquivo vem por `media_url`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MediaView {
    pub kind: MessageKind,
    pub mimetype: Option<String>,
    pub file_name: Option<String>,
    /// Tamanho em bytes.
    pub size: f64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_secs: Option<u32>,
    /// Miniatura como `data:image/jpeg;base64,…`.
    pub thumbnail: Option<String>,
    pub waveform: Option<Vec<u8>>,
    pub downloaded: bool,
}

#[derive(QueryableByName)]
struct MsgRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = BigInt)]
    from_me: i64,
    #[diesel(sql_type = Nullable<Text>)]
    sender_name: Option<String>,
    #[diesel(sql_type = BigInt)]
    ts: i64,
    #[diesel(sql_type = Text)]
    kind: String,
    #[diesel(sql_type = Nullable<Text>)]
    body: Option<String>,
    #[diesel(sql_type = Nullable<BigInt>)]
    status: Option<i64>,
    #[diesel(sql_type = Nullable<BigInt>)]
    failed: Option<i64>,
    #[diesel(sql_type = Nullable<Text>)]
    quoted_id: Option<String>,
    #[diesel(sql_type = Nullable<BigInt>)]
    quoted_from_me: Option<i64>,
    /// A citada, quando está no banco, é desta conta (vale mesmo se a citação veio com outro identificador).
    #[diesel(sql_type = Nullable<Integer>)]
    quoted_orig_me: Option<i32>,
    #[diesel(sql_type = Nullable<Text>)]
    quoted_sender: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    quoted_sender_name: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    quoted_preview: Option<String>,
    #[diesel(sql_type = Integer)]
    quoted_status: i32,
    #[diesel(sql_type = Nullable<Text>)]
    quoted_remote_name: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    sender: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    transcript: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    edit_body: Option<String>,
    #[diesel(sql_type = BigInt)]
    revoked: i64,
    #[diesel(sql_type = BigInt)]
    starred: i64,
    #[diesel(sql_type = Nullable<Text>)]
    md_kind: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    md_mime: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    md_name: Option<String>,
    #[diesel(sql_type = Nullable<BigInt>)]
    md_len: Option<i64>,
    #[diesel(sql_type = Nullable<BigInt>)]
    md_w: Option<i64>,
    #[diesel(sql_type = Nullable<BigInt>)]
    md_h: Option<i64>,
    #[diesel(sql_type = Nullable<BigInt>)]
    md_dur: Option<i64>,
    #[diesel(sql_type = Nullable<Binary>)]
    md_thumb: Option<Vec<u8>>,
    #[diesel(sql_type = Nullable<Binary>)]
    md_wave: Option<Vec<u8>>,
    #[diesel(sql_type = Nullable<BigInt>)]
    md_local: Option<i64>,
    #[diesel(sql_type = BigInt)]
    fwd: i64,
    #[diesel(sql_type = BigInt)]
    vo: i64,
    #[diesel(sql_type = BigInt)]
    gif: i64,
    #[diesel(sql_type = BigInt)]
    round: i64,
    #[diesel(sql_type = BigInt)]
    sticker_audio: i64,
    #[diesel(sql_type = Nullable<Text>)]
    album: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    sender_label: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    card: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    revoked_by: Option<String>,
}

#[derive(QueryableByName)]
struct ReactionRow {
    #[diesel(sql_type = Text)]
    target_id: String,
    #[diesel(sql_type = Text)]
    emoji: String,
    #[diesel(sql_type = Text)]
    reactor: String,
}

/// O cartão guardado da mensagem (C19, C24, C25), se houver.
pub fn message_card(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
) -> R<Option<ponte_core_domain::card::Card>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        card: String,
    }
    let r: Option<Row> = fixed("SELECT card FROM message_cards WHERE chat = ? AND id = ?")
        .bind::<Text, _>(chat)
        .bind::<Text, _>(id)
        .get_result(c)
        .optional()?;
    Ok(r.and_then(|r| serde_json::from_str(&r.card).ok()))
}

/// Álbum da mensagem a enviar (D02): o motor a manda como parte dele.
pub fn album_of(c: &mut SqliteConnection, chat: &str, id: &str) -> R<Option<String>> {
    #[derive(QueryableByName)]
    struct A {
        #[diesel(sql_type = Text)]
        album: String,
    }
    Ok(
        fixed("SELECT album FROM message_albums WHERE chat = ? AND id = ?")
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .get_result::<A>(c)
            .optional()?
            .map(|a| a.album),
    )
}

/// O vídeo a enviar é um GIF (D04): o motor o envia para tocar em loop.
pub fn is_gif(c: &mut SqliteConnection, chat: &str, id: &str) -> R<bool> {
    #[derive(QueryableByName)]
    struct N {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let r: N = fixed("SELECT COUNT(*) AS n FROM message_gifs WHERE chat = ? AND id = ?")
        .bind::<Text, _>(chat)
        .bind::<Text, _>(id)
        .get_result(c)?;
    Ok(r.n > 0)
}

/// A mensagem é de visualização única (C16): o motor a envia com a marca.
pub fn is_view_once(c: &mut SqliteConnection, chat: &str, id: &str) -> R<bool> {
    #[derive(QueryableByName)]
    struct N {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let r: N = fixed("SELECT COUNT(*) AS n FROM message_view_once WHERE chat = ? AND id = ?")
        .bind::<Text, _>(chat)
        .bind::<Text, _>(id)
        .get_result(c)?;
    Ok(r.n > 0)
}

/// Mensagem mais antiga: id, se é desta conta, autor e horário (ms).
pub type OldestMessage = (String, bool, Option<String>, i64);

/// A mensagem mais antiga guardada da conversa (sem linhas de sistema): id, se é desta conta, autor e horário. É a
/// âncora para pedir histórico mais antigo ao celular (C31).
pub fn oldest_message(c: &mut SqliteConnection, chat: &str) -> R<Option<OldestMessage>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = BigInt)]
        from_me: i64,
        #[diesel(sql_type = Nullable<Text>)]
        sender: Option<String>,
        #[diesel(sql_type = BigInt)]
        ts: i64,
    }
    let r: Option<Row> = fixed(
        "SELECT id, from_me, sender, ts FROM messages WHERE chat = ? AND kind <> 'system'
          ORDER BY ts, id, from_me LIMIT 1",
    )
    .bind::<Text, _>(chat)
    .get_result(c)
    .optional()?;
    Ok(r.map(|r| (r.id, r.from_me == 1, r.sender, r.ts)))
}

/// Mensagens de uma conversa, da mais antiga para a mais nova; `before_ms` pagina para trás.
pub fn messages(
    c: &mut SqliteConnection,
    chat: &str,
    before_ms: Option<i64>,
    limit: u32,
) -> R<Vec<MessageView>> {
    // Em grupos, "entregue"/"lida" só quando todos os participantes receberam/leram (C13).
    let st = if kind_of(chat) == ChatKind::Group {
        format!(
            "NULLIF(MAX(COALESCE(s.status, 0), COALESCE(CASE WHEN m.from_me = 1 THEN {} END, 0)), 0)",
            groups::group_status_sql("m.chat", "m.id")
        )
    } else {
        "s.status".to_owned()
    };
    let rows: Vec<MsgRow> = diesel::sql_query(format!(
        "SELECT m.id, m.from_me, COALESCE(ct.full_name, ct.first_name, ct.push_name) AS sender_name,
                NULLIF(ml.label, '') AS sender_label,
                m.ts, m.kind, m.body, {st} AS status, s.failed,
                m.quoted_id, m.quoted_from_me, m.quoted_sender,
                (SELECT MAX(qm.from_me) FROM messages qm WHERE qm.chat = m.chat AND qm.id = m.quoted_id) AS quoted_orig_me,
                COALESCE(qc.full_name, qc.first_name, qc.push_name,
                         (SELECT COALESCE(qmc.full_name, qmc.first_name, qmc.push_name) FROM messages qm
                            JOIN contacts qmc ON qmc.jid = qm.sender
                           WHERE qm.chat = m.chat AND qm.id = m.quoted_id AND qm.from_me = 0 LIMIT 1),
                         qlc.full_name, qlc.first_name, qlc.push_name) AS quoted_sender_name,
                COALESCE(qe.body, m.quoted_preview) AS quoted_preview, m.quoted_status, m.sender, tr.body AS transcript,
                CASE WHEN m.quoted_remote IS NOT NULL THEN COALESCE(rc.name, m.quoted_remote) END AS quoted_remote_name,
                e.body AS edit_body, (r.id IS NOT NULL) AS revoked, COALESCE(st.starred, 0) AS starred,
                md.kind AS md_kind, md.mimetype AS md_mime, md.file_name AS md_name, md.length AS md_len,
                md.width AS md_w, md.height AS md_h, md.duration AS md_dur, md.thumb AS md_thumb,
                md.waveform AS md_wave, (md.local_file IS NOT NULL) AS md_local,
                COALESCE(fw.score, 0) AS fwd, (vo.id IS NOT NULL) AS vo, (gf.id IS NOT NULL) AS gif, (rv.id IS NOT NULL) AS round,
                EXISTS (SELECT 1 FROM media sa WHERE sa.chat = m.chat AND sa.id = m.id || '#audio') AS sticker_audio,
                al.album, cd.card,
                CASE WHEN ar.admin = 'me' THEN 'me'
                     ELSE COALESCE(ac.full_name, ac.first_name, ac.push_name, ar.admin) END AS revoked_by
         FROM messages m
         LEFT JOIN media md ON md.chat = m.chat AND md.id = m.id
         LEFT JOIN message_forwarded fw ON fw.chat = m.chat AND fw.id = m.id
         LEFT JOIN message_view_once vo ON vo.chat = m.chat AND vo.id = m.id
         LEFT JOIN message_gifs gf ON gf.chat = m.chat AND gf.id = m.id
         LEFT JOIN message_round rv ON rv.chat = m.chat AND rv.id = m.id
         LEFT JOIN message_albums al ON al.chat = m.chat AND al.id = m.id
         LEFT JOIN member_labels ml ON ml.chat = m.chat AND ml.member = m.sender
         LEFT JOIN message_cards cd ON cd.chat = m.chat AND cd.id = m.id
         LEFT JOIN message_admin_revokes ar ON ar.chat = m.chat AND ar.id = m.id
         LEFT JOIN contacts ac ON ac.jid = ar.admin
         LEFT JOIN transcripts tr ON tr.chat = m.chat AND tr.id = m.id
         LEFT JOIN contacts ct ON ct.jid = m.sender
         LEFT JOIN contacts qc ON qc.jid = m.quoted_sender
         LEFT JOIN lid_map qlm ON qlm.lid = m.quoted_sender
         LEFT JOIN contacts qlc ON qlc.jid = qlm.pn
         LEFT JOIN chats rc ON rc.jid = m.quoted_remote
         LEFT JOIN message_status s ON m.from_me = 1 AND s.chat = m.chat AND s.id = m.id
         LEFT JOIN message_edits e ON e.chat = m.chat AND e.id = m.id
         LEFT JOIN message_edits qe ON qe.chat = m.chat AND qe.id = m.quoted_id
         LEFT JOIN message_revokes r ON r.chat = m.chat AND r.id = m.id
         LEFT JOIN message_stars st ON st.chat = m.chat AND st.id = m.id
         WHERE m.chat = ? AND m.ts < ? ORDER BY m.ts DESC, m.id DESC, m.from_me DESC LIMIT ?"
    ))
    .bind::<Text, _>(chat)
    .bind::<BigInt, _>(before_ms.unwrap_or(i64::MAX))
    .bind::<BigInt, _>(i64::from(limit.min(500)))
    .load(c)?;
    // Reações da página inteira numa consulta só (faixa de horários da página).
    let (lo, hi) = rows.iter().fold((i64::MAX, i64::MIN), |(lo, hi), r| {
        (lo.min(r.ts), hi.max(r.ts))
    });
    let reactions: Vec<ReactionRow> = if rows.is_empty() {
        vec![]
    } else {
        diesel::sql_query(
            "SELECT target_id, emoji, reactor FROM reactions
             WHERE chat = ?1 AND emoji IS NOT NULL
               AND target_id IN (SELECT id FROM messages WHERE chat = ?1 AND ts BETWEEN ?2 AND ?3)
             ORDER BY at, reactor",
        )
        .bind::<Text, _>(chat)
        .bind::<BigInt, _>(lo)
        .bind::<BigInt, _>(hi)
        .load(c)?
    };
    let mentions = if rows.is_empty() {
        Default::default()
    } else {
        groups::mentions_for(c, chat, lo, hi)?
    };
    let mut out: Vec<MessageView> = rows
        .into_iter()
        .map(|r| {
            let kind = MessageKind::parse(&r.kind);
            let from_me = r.from_me == 1;
            let revoked = r.revoked == 1;
            let (status, failed) = shown_status(from_me, r.status, r.failed);
            let edited = !revoked && r.edit_body.is_some();
            let body = if revoked {
                None
            } else {
                r.edit_body.or(r.body)
            };
            let mut rv: Vec<ReactionView> = vec![];
            for x in reactions.iter().filter(|x| x.target_id == r.id) {
                match rv.iter_mut().find(|v| v.emoji == x.emoji) {
                    Some(v) => {
                        v.count += 1;
                        v.mine |= x.reactor == "me";
                    }
                    None => rv.push(ReactionView {
                        emoji: x.emoji.clone(),
                        count: 1,
                        mine: x.reactor == "me",
                    }),
                }
            }
            MessageView {
                placeholder: if revoked {
                    Some(match r.revoked_by.as_deref() {
                        Some("me") => pick(
                            "Você apagou esta mensagem como admin",
                            "You deleted this message as admin",
                        )
                        .into(),
                        Some(admin) => {
                            format!("{} {admin}", pick("Apagada pelo admin", "Deleted by admin"))
                        }
                        None if from_me => {
                            pick("Você apagou esta mensagem", "You deleted this message").into()
                        }
                        None => revoked_text(),
                    })
                } else if r.vo == 1 {
                    Some(match kind {
                        MessageKind::Video => {
                            pick("Vídeo de visualização única", "View once video").into()
                        }
                        _ => pick("Foto de visualização única", "View once photo").into(),
                    })
                } else if body.is_none() {
                    preview(kind, None)
                } else {
                    None
                },
                status,
                failed,
                // Quem foi citado: o nome do contato, o do autor da citada (se ela está aqui), o do número por
                // trás de um LID e, por último, o número; "Contato" só quando nada disso existe.
                quoted: r.quoted_id.map(|id| QuotedView {
                    id,
                    from_me: r.quoted_from_me == Some(1) || r.quoted_orig_me == Some(1),
                    sender_name: r
                        .quoted_sender_name
                        .or_else(|| r.quoted_sender.as_deref().and_then(groups::phone_of)),
                    preview: r.quoted_preview,
                    status: r.quoted_status == 1,
                    remote_name: r.quoted_remote_name,
                }),
                media: r.md_kind.filter(|_| r.vo == 0).map(|k| {
                    use base64::Engine as _;
                    let u = |v: Option<i64>| v.and_then(|x| u32::try_from(x).ok());
                    MediaView {
                        kind: MessageKind::parse(&k),
                        mimetype: r.md_mime,
                        file_name: r.md_name,
                        size: r.md_len.unwrap_or(0) as f64,
                        width: u(r.md_w),
                        height: u(r.md_h),
                        duration_secs: u(r.md_dur),
                        thumbnail: r.md_thumb.map(|t| {
                            format!(
                                "data:image/jpeg;base64,{}",
                                base64::engine::general_purpose::STANDARD.encode(t)
                            )
                        }),
                        waveform: r.md_wave,
                        downloaded: r.md_local == Some(1),
                    }
                }),
                reactions: rv,
                edited,
                revoked,
                starred: r.starred == 1,
                forwarded: r.fwd >= 1,
                forwarded_many: r.fwd >= i64::from(FORWARDED_MANY),
                view_once: r.vo == 1,
                gif: r.gif == 1,
                round: r.round == 1,
                sticker_audio: r.sticker_audio == 1,
                album: r.album,
                sender_label: r.sender_label,
                card: if revoked {
                    None
                } else {
                    r.card.as_deref().and_then(|j| serde_json::from_str(j).ok())
                },
                mentions: mentions.get(&r.id).cloned().unwrap_or_default(),
                id: r.id,
                from_me,
                sender_name: r.sender_name,
                sender: r.sender,
                transcript: if revoked { None } else { r.transcript },
                ts_ms: r.ts as f64,
                kind,
                body,
            }
        })
        .collect();
    for m in &mut out {
        if m.kind == MessageKind::System {
            m.body = m.body.as_deref().and_then(|b| groups::render_system(c, b));
            m.sender_name = None;
        }
    }
    out.reverse();
    Ok(out)
}

/// O que é preciso saber de uma mensagem para agir sobre ela (responder, reagir, editar, apagar, favoritar).
#[derive(Clone, PartialEq, Eq)]
pub struct MessageTarget {
    pub id: String,
    pub from_me: bool,
    /// Autor, em grupos.
    pub sender: Option<String>,
    pub ts_ms: i64,
    pub kind: MessageKind,
    /// Texto atual (com edição), para a prévia da citação.
    pub body: Option<String>,
    pub revoked: bool,
}

impl std::fmt::Debug for MessageTarget {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MessageTarget")
            .field("from_me", &self.from_me)
            .field("ts_ms", &self.ts_ms)
            .finish()
    }
}

pub fn message_target(c: &mut SqliteConnection, chat: &str, id: &str) -> R<Option<MessageTarget>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = BigInt)]
        from_me: i64,
        #[diesel(sql_type = Nullable<Text>)]
        sender: Option<String>,
        #[diesel(sql_type = BigInt)]
        ts: i64,
        #[diesel(sql_type = Text)]
        kind: String,
        #[diesel(sql_type = Nullable<Text>)]
        body: Option<String>,
        #[diesel(sql_type = BigInt)]
        revoked: i64,
    }
    let r: Option<Row> = fixed(
        "SELECT m.id, m.from_me, m.sender, m.ts, m.kind, COALESCE(e.body, m.body) AS body,
                (r.id IS NOT NULL) AS revoked
         FROM messages m
         LEFT JOIN message_edits e ON e.chat = m.chat AND e.id = m.id
         LEFT JOIN message_revokes r ON r.chat = m.chat AND r.id = m.id
         WHERE m.chat = ? AND m.id = ? ORDER BY m.from_me DESC LIMIT 1",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .get_result(c)
    .optional()?;
    Ok(r.map(|r| MessageTarget {
        id: r.id,
        from_me: r.from_me == 1,
        sender: r.sender,
        ts_ms: r.ts,
        kind: MessageKind::parse(&r.kind),
        body: r.body,
        revoked: r.revoked == 1,
    }))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ContactView {
    pub jid: String,
    pub name: String,
    /// Nome que a própria pessoa definiu, quando difere do nome da agenda.
    pub push_name: Option<String>,
    pub has_chat: bool,
}

#[derive(QueryableByName)]
struct ContactRow {
    #[diesel(sql_type = Text)]
    jid: String,
    #[diesel(sql_type = Nullable<Text>)]
    name: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    push_name: Option<String>,
    #[diesel(sql_type = BigInt)]
    has_chat: i64,
}

/// Contatos com nome (agenda ou nome do WhatsApp), em ordem alfabética.
/// Busca por número: "+55 (11) 9…" casa com o usuário do JID quando a busca é só número e sinais.
fn digits_match(jid: &str, query: &str) -> bool {
    if !query
        .chars()
        .all(|c| c.is_ascii_digit() || " +()-.".contains(c))
    {
        return false;
    }
    let digits: String = query.chars().filter(char::is_ascii_digit).collect();
    let user = jid.split_once('@').map_or(jid, |(u, _)| u);
    digits.len() >= 3 && user.contains(&digits)
}

/// Limite oficial de conversas fixadas.
pub const MAX_PINNED: i64 = 3;

/// Quantas conversas visíveis estão fixadas agora.
pub fn pinned_count(c: &mut SqliteConnection) -> R<i64> {
    #[derive(QueryableByName)]
    struct N {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let r: N = diesel::sql_query(
        "SELECT COUNT(*) AS n FROM chats c WHERE c.pinned = 1 \
         AND (c.deleted_at = 0 OR c.seen_at > c.deleted_at OR c.last_ts IS NOT NULL)",
    )
    .get_result(c)?;
    Ok(r.n)
}

/// Contatos (aba Contatos, adicionar participantes, compartilhar contato), como no app oficial: a lista mostra só quem
/// está salvo na agenda do celular; a busca também acha quem não está salvo mas já conversou com esta conta. Quem só
/// tem nome de perfil (gente dos grupos, o bloco de nomes do histórico, que traz milhares) fica de fora.
pub fn contacts(c: &mut SqliteConnection, query: Option<&str>) -> R<Vec<ContactView>> {
    let rows: Vec<ContactRow> = diesel::sql_query(
        "SELECT ct.jid, COALESCE(ct.full_name, ct.first_name) AS name, ct.push_name, \
         EXISTS (SELECT 1 FROM messages m WHERE m.chat = ct.jid) AS has_chat \
         FROM contacts ct WHERE COALESCE(ct.full_name, ct.first_name, ct.push_name) IS NOT NULL",
    )
    .load(c)?;
    let q = query
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(str::to_lowercase);
    let mut out: Vec<ContactView> = rows
        .into_iter()
        .filter(|r| r.name.is_some() || (q.is_some() && r.has_chat == 1))
        .map(|r| {
            let name = r
                .name
                .clone()
                .or_else(|| r.push_name.clone())
                .unwrap_or_default();
            ContactView {
                push_name: r
                    .push_name
                    .filter(|p| r.name.as_deref() != Some(p.as_str()) && r.name.is_some()),
                jid: r.jid,
                name,
                has_chat: r.has_chat == 1,
            }
        })
        .filter(|v| {
            q.as_ref().is_none_or(|q| {
                v.name.to_lowercase().contains(q.as_str())
                    || digits_match(&v.jid, q)
                    || v.push_name
                        .as_ref()
                        .is_some_and(|p| p.to_lowercase().contains(q.as_str()))
            })
        })
        .collect();
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then(a.jid.cmp(&b.jid))
    });
    Ok(out)
}

/// Quantas mensagens e conversas o banco tem (diagnóstico e testes).
pub fn counts(c: &mut SqliteConnection) -> R<(i64, i64)> {
    #[derive(QueryableByName)]
    struct N {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let m: Vec<N> = fixed("SELECT COUNT(*) AS n FROM messages").load(c)?;
    let ch: Vec<N> = fixed("SELECT COUNT(*) AS n FROM chats").load(c)?;
    Ok((ch.first().map_or(0, |x| x.n), m.first().map_or(0, |x| x.n)))
}

/// Apaga todas as tabelas de conversa (usado só em testes).
#[doc(hidden)]
pub fn reset(c: &mut SqliteConnection) -> R<()> {
    c.batch_execute("DELETE FROM messages; DELETE FROM chats; DELETE FROM contacts; DELETE FROM message_status; DELETE FROM outbox; DELETE FROM drafts; DELETE FROM reactions; DELETE FROM message_edits; DELETE FROM message_revokes; DELETE FROM message_tombstones; DELETE FROM message_stars; DELETE FROM message_rowids; DELETE FROM messages_fts; DELETE FROM media; DELETE FROM media_trash; DELETE FROM avatars; DELETE FROM message_forwarded; DELETE FROM chat_timers; DELETE FROM message_timers; DELETE FROM message_view_once; DELETE FROM message_gifs; DELETE FROM message_round; DELETE FROM message_albums; DELETE FROM favorites; DELETE FROM chat_lists; DELETE FROM chat_list_members; DELETE FROM chat_locks; DELETE FROM member_labels; DELETE FROM events; DELETE FROM event_responses; DELETE FROM message_pins; DELETE FROM message_cards; DELETE FROM action_queue; DELETE FROM message_admin_revokes; DELETE FROM group_parents; DELETE FROM community_names; DELETE FROM polls; DELETE FROM poll_votes; DELETE FROM scheduled_messages;")?;
    Ok(())
}

// ---------------------------------------------------------------- envio (Fase 5)

/// Mensagem na fila de saída.
#[derive(Clone, PartialEq, Eq)]
pub struct OutboxItem {
    pub chat: String,
    pub id: String,
    pub body: String,
    pub attempts: i64,
    /// Mensagem respondida, se for uma resposta.
    pub quote: Option<Quote>,
}

impl std::fmt::Debug for OutboxItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Sem conversa nem texto: dados pessoais.
        f.debug_struct("OutboxItem")
            .field("attempts", &self.attempts)
            .finish()
    }
}

/// Grava a mensagem como pendente e a põe na fila de saída, numa transação: ou as duas coisas, ou nada.
/// `id` é o identificador definitivo da mensagem (gerado pelo motor antes do envio).
pub fn enqueue_text(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
    text: &str,
    quote: Option<Quote>,
    now_ms: i64,
) -> R<()> {
    c.immediate_transaction(|c| {
        apply_one(
            c,
            &SyncFact::Message(MessageRecord {
                quoted: quote,
                chat: chat.to_owned(),
                id: id.to_owned(),
                sender: None,
                from_me: true,
                ts_ms: now_ms,
                kind: MessageKind::Text,
                text: Some(text.to_owned()),
            }),
        )?;
        apply_one(
            c,
            &SyncFact::Status {
                chat: chat.to_owned(),
                id: id.to_owned(),
                status: MessageStatus::Pending,
            },
        )?;
        fixed(
            "INSERT OR IGNORE INTO outbox (chat, id, created_at, attempts, next_at) VALUES (?, ?, ?, 0, 0)",
        )
        .bind::<Text, _>(chat)
        .bind::<Text, _>(id)
        .bind::<BigInt, _>(now_ms)
        .execute(c)?;
        Ok::<_, SyncError>(())
    })
}

#[derive(QueryableByName)]
struct OutboxRow {
    #[diesel(sql_type = Text)]
    chat: String,
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Nullable<Text>)]
    body: Option<String>,
    #[diesel(sql_type = BigInt)]
    attempts: i64,
    #[diesel(sql_type = Nullable<Text>)]
    quoted_id: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    quoted_sender: Option<String>,
    #[diesel(sql_type = Nullable<BigInt>)]
    quoted_from_me: Option<i64>,
    #[diesel(sql_type = Nullable<Text>)]
    quoted_preview: Option<String>,
    #[diesel(sql_type = Integer)]
    quoted_status: i32,
    #[diesel(sql_type = Nullable<Text>)]
    quoted_remote: Option<String>,
}

/// Itens com envio vencido, na ordem em que foram escritos. Itens cuja mensagem foi apagada saem da fila.
pub fn due_outbox(c: &mut SqliteConnection, now_ms: i64, limit: u32) -> R<Vec<OutboxItem>> {
    // Itens cuja mensagem foi apagada: só grava quando existem (a consulta roda a cada volta da fila).
    #[derive(QueryableByName)]
    struct Orphans {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    const ORPHAN: &str = "FROM outbox WHERE NOT EXISTS (SELECT 1 FROM messages m
         WHERE m.chat = outbox.chat AND m.id = outbox.id AND m.from_me = 1)";
    let o: Orphans = diesel::sql_query(format!("SELECT COUNT(*) AS n {ORPHAN}")).get_result(c)?;
    if o.n > 0 {
        c.batch_execute(&format!("DELETE {ORPHAN}"))?;
    }
    let rows: Vec<OutboxRow> = fixed(
        "SELECT o.chat, o.id, m.body, o.attempts, m.quoted_id, m.quoted_sender, m.quoted_from_me, m.quoted_preview,
                m.quoted_status, m.quoted_remote
         FROM outbox o
         JOIN messages m ON m.chat = o.chat AND m.id = o.id AND m.from_me = 1
         WHERE o.next_at <= ? ORDER BY o.created_at, o.id LIMIT ?",
    )
    .bind::<BigInt, _>(now_ms)
    .bind::<BigInt, _>(i64::from(limit))
    .load(c)?;
    Ok(rows
        .into_iter()
        .map(|r| OutboxItem {
            chat: r.chat,
            id: r.id,
            body: r.body.unwrap_or_default(),
            attempts: r.attempts,
            quote: r.quoted_id.map(|id| Quote {
                id,
                sender: r.quoted_sender,
                from_me: r.quoted_from_me == Some(1),
                preview: r.quoted_preview,
                status: r.quoted_status == 1,
                remote: r.quoted_remote,
            }),
        })
        .collect())
}

/// Quando vence o próximo item da fila (para o laço de envio dormir até lá).
pub fn next_outbox_at(c: &mut SqliteConnection) -> R<Option<i64>> {
    #[derive(QueryableByName)]
    struct N {
        #[diesel(sql_type = Nullable<BigInt>)]
        n: Option<i64>,
    }
    let r: N = fixed("SELECT MIN(next_at) AS n FROM outbox").get_result(c)?;
    Ok(r.n)
}

/// Registra uma tentativa e reagenda.
pub fn outbox_reschedule(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
    attempts: i64,
    next_at: i64,
) -> R<()> {
    fixed("UPDATE outbox SET attempts = ?, next_at = ? WHERE chat = ? AND id = ?")
        .bind::<BigInt, _>(attempts)
        .bind::<BigInt, _>(next_at)
        .bind::<Text, _>(chat)
        .bind::<Text, _>(id)
        .execute(c)?;
    Ok(())
}

/// Desiste do envio: sai da fila e a mensagem aparece como "não enviada".
pub fn outbox_give_up(c: &mut SqliteConnection, chat: &str, id: &str, now_ms: i64) -> R<()> {
    c.immediate_transaction(|c| {
        fixed("DELETE FROM outbox WHERE chat = ? AND id = ?")
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .execute(c)?;
        apply_one(
            c,
            &SyncFact::SendFailed {
                chat: chat.to_owned(),
                id: id.to_owned(),
                failed: true,
                at_ms: now_ms,
            },
        )
    })
}

/// "Tentar de novo": volta para a fila, com o mesmo id. `false` se a mensagem não existe ou já foi enviada.
pub fn retry_send(c: &mut SqliteConnection, chat: &str, id: &str, now_ms: i64) -> R<bool> {
    c.immediate_transaction(|c| {
        let n = fixed(
            "INSERT OR IGNORE INTO outbox (chat, id, created_at, attempts, next_at)
             SELECT m.chat, m.id, ?, 0, 0 FROM messages m
             LEFT JOIN message_status s ON s.chat = m.chat AND s.id = m.id
             WHERE m.chat = ? AND m.id = ? AND m.from_me = 1 AND COALESCE(s.status, 2) < 2",
        )
        .bind::<BigInt, _>(now_ms)
        .bind::<Text, _>(chat)
        .bind::<Text, _>(id)
        .execute(c)?;
        if n > 0 {
            apply_one(
                c,
                &SyncFact::SendFailed {
                    chat: chat.to_owned(),
                    id: id.to_owned(),
                    failed: false,
                    at_ms: now_ms,
                },
            )?;
        }
        Ok(n > 0)
    })
}

/// Mensagem recebida ainda não lida (para enviar a confirmação de leitura ao abrir a conversa).
#[derive(Clone, PartialEq, Eq)]
pub struct UnreadIncoming {
    pub id: String,
    /// Autor, em grupos.
    pub sender: Option<String>,
    pub ts_ms: i64,
}

impl std::fmt::Debug for UnreadIncoming {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UnreadIncoming")
            .field("ts_ms", &self.ts_ms)
            .finish()
    }
}

/// Recebidas depois da última leitura (as 300 mais novas).
pub fn unread_incoming(c: &mut SqliteConnection, chat: &str) -> R<Vec<UnreadIncoming>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = Nullable<Text>)]
        sender: Option<String>,
        #[diesel(sql_type = BigInt)]
        ts: i64,
    }
    let rows: Vec<Row> = fixed(
        "SELECT m.id, m.sender, m.ts FROM messages m JOIN chats c ON c.jid = m.chat
         WHERE m.chat = ? AND m.from_me = 0 AND m.kind <> 'system' AND m.ts > c.read_through
         ORDER BY m.ts DESC LIMIT 300",
    )
    .bind::<Text, _>(chat)
    .load(c)?;
    Ok(rows
        .into_iter()
        .map(|r| UnreadIncoming {
            id: r.id,
            sender: r.sender,
            ts_ms: r.ts,
        })
        .collect())
}

/// Rascunho da conversa (B11).
pub fn draft(c: &mut SqliteConnection, chat: &str) -> R<Option<String>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        body: String,
    }
    let r: Option<Row> = fixed("SELECT body FROM drafts WHERE chat = ?")
        .bind::<Text, _>(chat)
        .get_result(c)
        .optional()?;
    Ok(r.map(|r| r.body))
}

/// Grava o rascunho; texto vazio apaga.
/// Conversas vazias que continuam na lista: com rascunho guardado (B11) ou limpas (B06).
fn kept_empty_chats(c: &mut SqliteConnection) -> R<std::collections::HashSet<String>> {
    #[derive(QueryableByName)]
    struct D {
        #[diesel(sql_type = Text)]
        chat: String,
    }
    Ok(
        fixed("SELECT chat FROM drafts UNION SELECT jid AS chat FROM chats WHERE cleared_at > 0")
            .load::<D>(c)?
            .into_iter()
            .map(|d| d.chat)
            .collect(),
    )
}

pub fn set_draft(c: &mut SqliteConnection, chat: &str, body: &str, now_ms: i64) -> R<()> {
    if body.trim().is_empty() {
        fixed("DELETE FROM drafts WHERE chat = ?")
            .bind::<Text, _>(chat)
            .execute(c)?;
    } else {
        fixed(
            "INSERT INTO drafts (chat, body, updated_at) VALUES (?, ?, ?)
             ON CONFLICT (chat) DO UPDATE SET body = excluded.body, updated_at = excluded.updated_at",
        )
        .bind::<Text, _>(chat)
        .bind::<Text, _>(body)
        .bind::<BigInt, _>(now_ms)
        .execute(c)?;
    }
    Ok(())
}

/// A mensagem ainda está na fila de saída (não chegou ao servidor).
pub fn is_pending(c: &mut SqliteConnection, chat: &str, id: &str) -> R<bool> {
    #[derive(QueryableByName)]
    struct N {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let r: N = fixed(
        "SELECT EXISTS (SELECT 1 FROM outbox WHERE chat = ? AND id = ?)
              + EXISTS (SELECT 1 FROM message_status WHERE chat = ? AND id = ? AND status = 1 AND failed = 1) AS n",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .get_result(c)?;
    Ok(r.n > 0)
}

// ---------------------------------------------------------------- busca (Fase 5c)

/// Mensagem encontrada na busca. `snippet` traz o trecho com os termos entre `\u{1}` e `\u{2}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SearchHit {
    pub chat: String,
    pub chat_title: String,
    pub id: String,
    pub from_me: bool,
    pub ts_ms: f64,
    pub snippet: String,
    /// Tipo da mensagem (a interface mostra "Foto", "Documento"… quando não há texto).
    pub kind: MessageKind,
}

/// Busca de texto: cada palavra vira um prefixo exigido ("ola mun" acha "Olá, mundo"). `None` se não há termo útil.
pub fn fts_query(q: &str) -> Option<String> {
    let terms: Vec<String> = q
        .split(|c: char| c.is_whitespace() || "\"*^():{}[]-+".contains(c))
        .filter(|t| t.chars().count() >= 2)
        .take(8)
        .map(|t| format!("\"{}\"*", t))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

/// Busca nas mensagens (C30), ou só numa conversa (C29). Mais recentes primeiro.
pub fn search_messages(
    c: &mut SqliteConnection,
    query: &str,
    chat: Option<&str>,
    limit: u32,
) -> R<Vec<SearchHit>> {
    let filter = SearchFilter {
        chat: chat.map(str::to_owned),
        ..SearchFilter::default()
    };
    search_filtered(c, query, &filter, limit)
}

/// Tipo de mensagem na busca com filtros.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum SearchKind {
    Photos,
    Videos,
    Documents,
    Links,
    Audio,
    /// Mensagens favoritadas (de todas as conversas, ou da escolhida).
    Starred,
}

impl SearchKind {
    /// Condição em SQL sobre a mensagem `m` (texto fixo, sem nada vindo de fora).
    fn sql(self) -> &'static str {
        match self {
            Self::Photos => "m.kind = 'image'",
            Self::Videos => "m.kind = 'video'",
            Self::Documents => "m.kind = 'document'",
            Self::Audio => "m.kind IN ('audio', 'voice_note')",
            Self::Starred => {
                "EXISTS (SELECT 1 FROM message_stars st WHERE st.chat = m.chat AND st.id = m.id AND st.starred = 1)"
            }
            Self::Links => {
                "(m.body LIKE '%http://%' OR m.body LIKE '%https://%' OR m.body LIKE '%www.%')"
            }
        }
    }
}

/// Filtros da busca: tipo de mensagem, uma conversa (a pessoa, nas individuais) e desde quando.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct SearchFilter {
    pub kind: Option<SearchKind>,
    pub chat: Option<String>,
    /// Só mensagens a partir deste instante (ms).
    pub since_ms: Option<f64>,
}

/// Busca de mensagens com filtros. Com texto, usa o índice de texto; sem texto mas com um tipo escolhido, lista tudo
/// daquele tipo, do mais novo para o mais antigo. Sem texto nem tipo, nada.
pub fn search_filtered(
    c: &mut SqliteConnection,
    query: &str,
    filter: &SearchFilter,
    limit: u32,
) -> R<Vec<SearchHit>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        chat: String,
        #[diesel(sql_type = Text)]
        kind: String,
        #[diesel(sql_type = Nullable<Text>)]
        title: Option<String>,
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = BigInt)]
        from_me: i64,
        #[diesel(sql_type = BigInt)]
        ts: i64,
        #[diesel(sql_type = Text)]
        snippet: String,
        #[diesel(sql_type = Text)]
        msg_kind: String,
    }
    let kind_sql = filter.kind.map_or("1", SearchKind::sql);
    let since = filter.since_ms.map(|s| s as i64);
    let fq = fts_query(query);
    let rows: Vec<Row> = match (&fq, filter.kind) {
        (Some(fq), _) => diesel::sql_query(format!(
            "SELECT m.chat, ch.kind, COALESCE(ch.name, ct.full_name, ct.first_name, ct.push_name) AS title,
                    m.id, m.from_me, m.ts, m.kind AS msg_kind,
                    snippet(messages_fts, 0, char(1), char(2), '…', 14) AS snippet
             FROM messages_fts f
             JOIN message_rowids r ON r.rid = f.rowid
             JOIN messages m ON m.chat = r.chat AND m.id = r.id AND m.from_me = r.from_me
             JOIN chats ch ON ch.jid = m.chat
             LEFT JOIN contacts ct ON ct.jid = m.chat
             WHERE messages_fts MATCH ?1 AND (?2 IS NULL OR r.chat = ?2) AND m.kind <> 'system'
               AND m.chat <> 'status@broadcast' AND (?3 IS NULL OR m.ts >= ?3) AND {kind_sql}
             -- O número no índice segue o horário: do mais novo para o mais antigo, sem ordenar tudo.
             ORDER BY f.rowid DESC LIMIT ?4"
        ))
        .bind::<Text, _>(fq)
        .bind::<Nullable<Text>, _>(filter.chat.as_deref())
        .bind::<Nullable<BigInt>, _>(since)
        .bind::<BigInt, _>(i64::from(limit.min(200)))
        .load(c)?,
        (None, Some(_)) => diesel::sql_query(format!(
            "SELECT m.chat, ch.kind, COALESCE(ch.name, ct.full_name, ct.first_name, ct.push_name) AS title,
                    m.id, m.from_me, m.ts, m.kind AS msg_kind, COALESCE(m.body, '') AS snippet
             FROM messages m
             JOIN chats ch ON ch.jid = m.chat
             LEFT JOIN contacts ct ON ct.jid = m.chat
             WHERE (?1 IS NULL OR m.chat = ?1) AND m.chat <> 'status@broadcast'
               AND (?2 IS NULL OR m.ts >= ?2) AND {kind_sql}
               AND NOT EXISTS (SELECT 1 FROM message_revokes rv WHERE rv.chat = m.chat AND rv.id = m.id)
             ORDER BY m.ts DESC LIMIT ?3"
        ))
        .bind::<Nullable<Text>, _>(filter.chat.as_deref())
        .bind::<Nullable<BigInt>, _>(since)
        .bind::<BigInt, _>(i64::from(limit.min(200)))
        .load(c)?,
        (None, None) => return Ok(vec![]),
    };
    // Trancadas (B10) não aparecem na busca.
    let locked = locked_chats(c)?;
    Ok(rows
        .into_iter()
        .filter(|r| !locked.contains(&r.chat))
        .map(|r| SearchHit {
            chat_title: shown_title(r.title, &r.chat, ChatKind::parse(&r.kind)),
            chat: r.chat,
            id: r.id,
            from_me: r.from_me == 1,
            ts_ms: r.ts as f64,
            snippet: r.snippet,
            kind: MessageKind::parse(&r.msg_kind),
        })
        .collect())
}

/// Abre (ou cria) uma conversa sem mensagens, para começar a escrever (B13).
pub fn touch_chat(c: &mut SqliteConnection, chat: &str, now_ms: i64) -> R<()> {
    apply(
        c,
        &[SyncFact::ChatSeen {
            chat: chat.to_owned(),
            name: None,
            at_ms: now_ms,
        }],
    )
}

/// Resumo de uma conversa pelo identificador (também as arquivadas).
pub fn chat_summary(c: &mut SqliteConnection, chat: &str) -> R<Option<ChatSummary>> {
    let rows: Vec<ChatRow> = diesel::sql_query(format!(
        "SELECT * FROM ({}) WHERE jid = ?",
        CHAT_SELECT.as_str()
    ))
    .bind::<Text, _>(chat)
    .load(c)?;
    Ok(rows.into_iter().next().map(|r| {
        let mut s = summary(r).0;
        system_preview(c, &mut s);
        s.locked = locked_chats(c).is_ok_and(|l| l.contains(&s.jid));
        s
    }))
}

/// Prévia da lista quando a última mensagem é uma linha de sistema de grupo: texto com os nomes.
fn system_preview(c: &mut SqliteConnection, s: &mut ChatSummary) {
    if let Some(m) = s.last_message.as_mut()
        && m.kind == MessageKind::System
    {
        m.preview = m
            .preview
            .as_deref()
            .and_then(|b| groups::render_system(c, b))
            .map(|t| t.chars().take(140).collect());
    }
}

// ---------------------------------------------------------------- mídia (Fase 6)

/// Descrição completa da mídia da mensagem e o arquivo local, se já baixado (ou, no envio, o original cifrado).
pub fn media_ref(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
) -> R<Option<(MediaRef, Option<String>)>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        kind: String,
        #[diesel(sql_type = Text)]
        direct_path: String,
        #[diesel(sql_type = Binary)]
        media_key: Vec<u8>,
        #[diesel(sql_type = Binary)]
        enc_sha: Vec<u8>,
        #[diesel(sql_type = Binary)]
        sha: Vec<u8>,
        #[diesel(sql_type = BigInt)]
        length: i64,
        #[diesel(sql_type = Nullable<Text>)]
        mimetype: Option<String>,
        #[diesel(sql_type = Nullable<Text>)]
        file_name: Option<String>,
        #[diesel(sql_type = Nullable<BigInt>)]
        width: Option<i64>,
        #[diesel(sql_type = Nullable<BigInt>)]
        height: Option<i64>,
        #[diesel(sql_type = Nullable<BigInt>)]
        duration: Option<i64>,
        #[diesel(sql_type = Nullable<Binary>)]
        thumb: Option<Vec<u8>>,
        #[diesel(sql_type = Nullable<Binary>)]
        waveform: Option<Vec<u8>>,
        #[diesel(sql_type = Nullable<Text>)]
        url: Option<String>,
        #[diesel(sql_type = Nullable<Binary>)]
        sidecar: Option<Vec<u8>>,
        #[diesel(sql_type = Nullable<BigInt>)]
        key_ts: Option<i64>,
        #[diesel(sql_type = Nullable<Text>)]
        local_file: Option<String>,
    }
    let r: Option<Row> = fixed(
        "SELECT kind, direct_path, media_key, enc_sha, sha, length, mimetype, file_name, width, height, duration,
                thumb, waveform, url, sidecar, key_ts, local_file
         FROM media WHERE chat = ? AND id = ?",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .get_result(c)
    .optional()?;
    let u = |v: Option<i64>| v.and_then(|x| u32::try_from(x).ok());
    Ok(r.map(|r| {
        (
            MediaRef {
                kind: MessageKind::parse(&r.kind),
                direct_path: r.direct_path,
                media_key: r.media_key,
                file_enc_sha256: r.enc_sha,
                file_sha256: r.sha,
                file_length: u64::try_from(r.length).unwrap_or(0),
                mimetype: r.mimetype,
                file_name: r.file_name,
                width: u(r.width),
                height: u(r.height),
                duration_secs: u(r.duration),
                thumbnail: r.thumb,
                waveform: r.waveform,
                url: r.url,
                sidecar: r.sidecar,
                key_timestamp: r.key_ts,
            },
            r.local_file,
        )
    }))
}

/// Registra o arquivo baixado. Se a mensagem foi apagada nesse meio-tempo, o arquivo vai direto para a lixeira.
/// Quem mandou a mensagem (para pedir a mídia de novo ao celular, D16): (é minha, autor num grupo).
pub fn message_origin(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
) -> R<Option<(bool, Option<String>)>> {
    #[derive(QueryableByName)]
    struct M {
        #[diesel(sql_type = Integer)]
        from_me: i32,
        #[diesel(sql_type = Nullable<Text>)]
        sender: Option<String>,
    }
    let m: Option<M> =
        fixed("SELECT from_me, sender FROM messages WHERE chat = ? AND id = ? LIMIT 1")
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .get_result(c)
            .optional()?;
    Ok(m.map(|m| (m.from_me != 0, m.sender)))
}

/// O celular reenviou a mídia expirada (D16): o caminho novo no servidor.
pub fn set_media_path(c: &mut SqliteConnection, chat: &str, id: &str, path: &str) -> R<()> {
    fixed("UPDATE media SET direct_path = ? WHERE chat = ? AND id = ?")
        .bind::<Text, _>(path)
        .bind::<Text, _>(chat)
        .bind::<Text, _>(id)
        .execute(c)?;
    Ok(())
}

pub fn set_media_file(c: &mut SqliteConnection, chat: &str, id: &str, file: &str) -> R<()> {
    let n = fixed("UPDATE media SET local_file = ? WHERE chat = ? AND id = ?")
        .bind::<Text, _>(file)
        .bind::<Text, _>(chat)
        .bind::<Text, _>(id)
        .execute(c)?;
    if n == 0 {
        fixed("INSERT OR IGNORE INTO media_trash (file) VALUES (?)")
            .bind::<Text, _>(file)
            .execute(c)?;
    }
    Ok(())
}

/// Tipo de conteúdo de um arquivo baixado (para o protocolo `media://`). `None` se o arquivo não é conhecido.
pub fn media_file_mime(c: &mut SqliteConnection, file: &str) -> R<Option<Option<String>>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Nullable<Text>)]
        mimetype: Option<String>,
    }
    let r: Option<Row> = diesel::sql_query(
        "SELECT mimetype FROM media WHERE local_file = ?1
         UNION ALL SELECT 'image/jpeg' FROM avatars WHERE file = ?1 LIMIT 1",
    )
    .bind::<Text, _>(file)
    .get_result(c)
    .optional()?;
    Ok(r.map(|r| r.mimetype))
}

/// Retira da lixeira os arquivos a apagar do disco.
pub fn take_media_trash(c: &mut SqliteConnection) -> R<Vec<String>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        file: String,
    }
    c.immediate_transaction(|c| {
        let rows: Vec<Row> = fixed("SELECT file FROM media_trash").load(c)?;
        if !rows.is_empty() {
            c.batch_execute("DELETE FROM media_trash")?;
        }
        Ok(rows.into_iter().map(|r| r.file).collect())
    })
}

/// Mídia a enviar (D01, D03, D05): grava a mensagem pendente, a mídia (o original já cifrado em `local_file`) e o
/// item da fila de saída, numa transação. O upload acontece na fila, uma vez só.
#[allow(clippy::too_many_arguments)]
/// Guarda uma mídia extra de uma mensagem, com o arquivo local já cifrado (o som de uma figurinha, 0.1.14).
pub fn attach_local_media(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
    media: MediaRef,
    local_file: &str,
) -> R<()> {
    c.immediate_transaction(|c| {
        apply_one(
            c,
            &SyncFact::Media {
                chat: chat.to_owned(),
                id: id.to_owned(),
                media,
            },
        )?;
        fixed("UPDATE media SET local_file = ? WHERE chat = ? AND id = ?")
            .bind::<Text, _>(local_file)
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .execute(c)?;
        Ok(())
    })
}

#[allow(clippy::too_many_arguments)]
pub fn enqueue_media(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
    caption: Option<&str>,
    quote: Option<Quote>,
    media: MediaRef,
    local_file: &str,
    now_ms: i64,
) -> R<()> {
    c.immediate_transaction(|c| {
        apply_one(
            c,
            &SyncFact::Message(MessageRecord {
                chat: chat.to_owned(),
                id: id.to_owned(),
                sender: None,
                from_me: true,
                ts_ms: now_ms,
                kind: media.kind,
                text: caption.map(str::to_owned).filter(|t| !t.trim().is_empty()),
                quoted: quote,
            }),
        )?;
        apply_one(
            c,
            &SyncFact::Media {
                chat: chat.to_owned(),
                id: id.to_owned(),
                media,
            },
        )?;
        fixed("UPDATE media SET local_file = ? WHERE chat = ? AND id = ?")
            .bind::<Text, _>(local_file)
            .bind::<Text, _>(chat)
            .bind::<Text, _>(id)
            .execute(c)?;
        apply_one(
            c,
            &SyncFact::Status {
                chat: chat.to_owned(),
                id: id.to_owned(),
                status: MessageStatus::Pending,
            },
        )?;
        fixed(
            "INSERT OR IGNORE INTO outbox (chat, id, created_at, attempts, next_at) VALUES (?, ?, ?, 0, 0)",
        )
        .bind::<Text, _>(chat)
        .bind::<Text, _>(id)
        .bind::<BigInt, _>(now_ms)
        .execute(c)?;
        Ok::<_, SyncError>(())
    })
}

/// Guarda o resultado do upload: um reenvio (ACK perdido, queda) manda a mesma mídia sem subir de novo.
pub fn set_media_uploaded(c: &mut SqliteConnection, chat: &str, id: &str, up: &MediaRef) -> R<()> {
    fixed(
        "UPDATE media SET direct_path = ?, media_key = ?, enc_sha = ?, sha = ?, length = ?, url = ?, sidecar = ?,
                key_ts = ?
         WHERE chat = ? AND id = ?",
    )
    .bind::<Text, _>(&up.direct_path)
    .bind::<Binary, _>(&up.media_key)
    .bind::<Binary, _>(&up.file_enc_sha256)
    .bind::<Binary, _>(&up.file_sha256)
    .bind::<BigInt, _>(i64::try_from(up.file_length).unwrap_or(i64::MAX))
    .bind::<Nullable<Text>, _>(up.url.as_deref())
    .bind::<Nullable<Binary>, _>(up.sidecar.as_deref())
    .bind::<Nullable<BigInt>, _>(up.key_timestamp)
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .execute(c)?;
    Ok(())
}

/// Validade da foto de perfil guardada (e da resposta "sem foto").
pub const AVATAR_TTL_MS: i64 = 24 * 60 * 60 * 1000;

/// Foto guardada e ainda válida: `Some(Some(arquivo))`, `Some(None)` = sem foto; `None` = buscar de novo.
pub fn avatar(c: &mut SqliteConnection, jid: &str, now_ms: i64) -> R<Option<Option<String>>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Nullable<Text>)]
        file: Option<String>,
        #[diesel(sql_type = BigInt)]
        fetched_at: i64,
    }
    let r: Option<Row> = fixed("SELECT file, fetched_at FROM avatars WHERE jid = ?")
        .bind::<Text, _>(jid)
        .get_result(c)
        .optional()?;
    Ok(r.filter(|r| now_ms - r.fetched_at < AVATAR_TTL_MS)
        .map(|r| r.file))
}

/// Arquivo da foto guardada, mesmo vencida (para o aviso do Windows, sem buscar de novo na rede).
pub fn avatar_file(c: &mut SqliteConnection, jid: &str) -> R<Option<String>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        file: String,
    }
    Ok(
        fixed("SELECT file FROM avatars WHERE jid = ? AND file IS NOT NULL")
            .bind::<Text, _>(jid)
            .get_result::<Row>(c)
            .optional()?
            .map(|r| r.file),
    )
}

/// Guarda o resultado da busca (arquivo novo ou "sem foto"); o arquivo anterior vai para a lixeira.
pub fn set_avatar(c: &mut SqliteConnection, jid: &str, file: Option<&str>, now_ms: i64) -> R<()> {
    c.immediate_transaction(|c| {
        fixed(
            "INSERT OR IGNORE INTO media_trash (file)
               SELECT file FROM avatars WHERE jid = ? AND file IS NOT NULL AND file IS NOT ?",
        )
        .bind::<Text, _>(jid)
        .bind::<Nullable<Text>, _>(file)
        .execute(c)?;
        fixed(
            "INSERT INTO avatars (jid, file, fetched_at) VALUES (?, ?, ?)
             ON CONFLICT (jid) DO UPDATE SET file = excluded.file, fetched_at = excluded.fetched_at",
        )
        .bind::<Text, _>(jid)
        .bind::<Nullable<Text>, _>(file)
        .bind::<BigInt, _>(now_ms)
        .execute(c)?;
        Ok::<_, SyncError>(())
    })
}

/// A mensagem está marcada como encaminhada.
pub fn is_forwarded(c: &mut SqliteConnection, chat: &str, id: &str) -> R<bool> {
    Ok(forward_score(c, chat, id)?.is_some())
}

/// Quantas vezes a mensagem já foi encaminhada (C05); `None` se não é encaminhada.
pub fn forward_score(c: &mut SqliteConnection, chat: &str, id: &str) -> R<Option<u32>> {
    #[derive(QueryableByName)]
    struct N {
        #[diesel(sql_type = BigInt)]
        score: i64,
    }
    let r: Option<N> = fixed("SELECT score FROM message_forwarded WHERE chat = ? AND id = ?")
        .bind::<Text, _>(chat)
        .bind::<Text, _>(id)
        .get_result(c)
        .optional()?;
    Ok(r.map(|n| u32::try_from(n.score).unwrap_or(1).max(1)))
}

/// A partir de quantas vezes encaminhada aparece "Encaminhada com frequência" (como o app oficial).
pub const FORWARDED_MANY: u32 = 5;

/// Encaminhar (C05): nova mensagem pendente em `to`, com o texto atual e a mídia da original. A mídia reaproveita o
/// arquivo que já está no servidor (como o app oficial: nada é enviado de novo). `Err` se não dá para encaminhar.
pub fn enqueue_forward(
    c: &mut SqliteConnection,
    to: &str,
    new_id: &str,
    from_chat: &str,
    from_id: &str,
    now_ms: i64,
) -> R<Result<(), &'static str>> {
    let Some(t) = message_target(c, from_chat, from_id)? else {
        return Ok(Err("mensagem não encontrada"));
    };
    if t.revoked {
        return Ok(Err("esta mensagem foi apagada"));
    }
    let media = media_ref(c, from_chat, from_id)?.map(|(m, _)| m);
    if media.as_ref().is_some_and(|m| !m.uploaded()) {
        return Ok(Err("a mídia ainda não foi enviada"));
    }
    if media.is_none() && t.body.as_deref().is_none_or(|b| b.trim().is_empty()) {
        return Ok(Err("esta mensagem não pode ser encaminhada"));
    }
    // A nova leva a contagem da original + 1 (a original, se não era encaminhada, conta 0).
    let score = forward_score(c, from_chat, from_id)?.unwrap_or(0) + 1;
    c.immediate_transaction(|c| {
        apply_one(
            c,
            &SyncFact::Message(MessageRecord {
                chat: to.to_owned(),
                id: new_id.to_owned(),
                sender: None,
                from_me: true,
                ts_ms: now_ms,
                kind: t.kind,
                text: t.body.clone(),
                quoted: None,
            }),
        )?;
        if let Some(m) = media {
            apply_one(
                c,
                &SyncFact::Media {
                    chat: to.to_owned(),
                    id: new_id.to_owned(),
                    media: m,
                },
            )?;
        }
        for f in [
            SyncFact::Forwarded {
                chat: to.to_owned(),
                id: new_id.to_owned(),
                score,
            },
            SyncFact::Status {
                chat: to.to_owned(),
                id: new_id.to_owned(),
                status: MessageStatus::Pending,
            },
        ] {
            apply_one(c, &f)?;
        }
        fixed(
            "INSERT OR IGNORE INTO outbox (chat, id, created_at, attempts, next_at) VALUES (?, ?, ?, 0, 0)",
        )
        .bind::<Text, _>(to)
        .bind::<Text, _>(new_id)
        .bind::<BigInt, _>(now_ms)
        .execute(c)?;
        Ok::<_, SyncError>(Ok(()))
    })
}
