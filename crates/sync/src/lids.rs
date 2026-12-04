//! A mesma pessoa por LID e por número (Fase 14b). O WhatsApp às vezes endereça uma pessoa por um identificador
//! interno (`…@lid`) em vez do número. Quando o número é descoberto ([`SyncFact::LidMapped`]):
//! - o que já estava gravado pelo LID passa para o número. Mensagens, mídia e afins são movidas (o arquivo baixado
//!   continua valendo); o que segue "o mais recente vence" (nome, fixar, arquivar, silenciar, reações, edições,
//!   favoritas, estados de entrega…) é reaplicado como fatos, com as regras de sempre. O resultado é o mesmo de ter
//!   recebido tudo já pelo número;
//! - os fatos seguintes que ainda citem o LID também vão para o número.
//!
//! O primeiro número conhecido de um LID vale; uma junção não se desfaz.

use std::collections::HashMap;

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Nullable, Text};
use ponte_core_domain::chat::{MessageStatus, Mute, SyncFact};

use crate::{R, SyncError, apply_one, ensure_chat, refresh_last};

/// Só LID → número (nada de grupo, canal ou o contrário).
pub(crate) fn valid(lid: &str, pn: &str) -> bool {
    lid.len() > "@lid".len()
        && lid.ends_with("@lid")
        && pn.len() > "@s.whatsapp.net".len()
        && pn.ends_with("@s.whatsapp.net")
}

#[derive(QueryableByName)]
struct Pn {
    #[diesel(sql_type = Text)]
    pn: String,
}

fn known(c: &mut SqliteConnection, lid: &str) -> R<Option<String>> {
    Ok(diesel::sql_query("SELECT pn FROM lid_map WHERE lid = ?")
        .bind::<Text, _>(lid)
        .get_result::<Pn>(c)
        .optional()?
        .map(|r| r.pn))
}

/// Troca nos fatos os LIDs de número conhecido (no banco ou num [`SyncFact::LidMapped`] do próprio lote).
/// `None` quando nada muda: o lote segue como veio, sem cópia.
pub(crate) fn canonical(c: &mut SqliteConnection, facts: &[SyncFact]) -> R<Option<Vec<SyncFact>>> {
    let mut batch: HashMap<String, String> = HashMap::new();
    for f in facts {
        if let SyncFact::LidMapped { lid, pn } = f
            && valid(lid, pn)
        {
            batch.entry(lid.clone()).or_insert_with(|| pn.clone());
        }
    }
    #[derive(QueryableByName)]
    struct N {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let stored = diesel::sql_query("SELECT EXISTS (SELECT 1 FROM lid_map) AS n")
        .get_result::<N>(c)?
        .n
        > 0;
    if batch.is_empty() && !stored {
        return Ok(None);
    }
    // O mapeamento do banco vence o do lote (o primeiro conhecido vale).
    let mut cache: HashMap<String, Option<String>> = HashMap::new();
    let mut failed: Option<SyncError> = None;
    let mut changed = false;
    let mut out = facts.to_vec();
    for f in &mut out {
        f.for_each_jid_mut(|j| {
            if !j.ends_with("@lid") || failed.is_some() {
                return;
            }
            let pn = match cache.get(j.as_str()) {
                Some(p) => p.clone(),
                None => {
                    let p = if stored {
                        match known(c, j) {
                            Ok(p) => p,
                            Err(e) => {
                                failed = Some(e);
                                return;
                            }
                        }
                    } else {
                        None
                    }
                    .or_else(|| batch.get(j.as_str()).cloned());
                    cache.insert(j.clone(), p.clone());
                    p
                }
            };
            if let Some(pn) = pn {
                *j = pn;
                changed = true;
            }
        });
    }
    if let Some(e) = failed {
        return Err(e);
    }
    Ok(changed.then_some(out))
}

/// Aplica [`SyncFact::LidMapped`]: guarda o mapeamento e, na primeira vez, junta o LID ao número.
pub(crate) fn apply_mapping(c: &mut SqliteConnection, lid: &str, pn: &str) -> R<()> {
    if !valid(lid, pn) {
        return Ok(());
    }
    let new = diesel::sql_query("INSERT OR IGNORE INTO lid_map (lid, pn) VALUES (?, ?)")
        .bind::<Text, _>(lid)
        .bind::<Text, _>(pn)
        .execute(c)?;
    if new == 0 {
        return Ok(());
    }
    merge(c, lid, pn)
}

/// LIDs que ainda aparecem como conversa, contato ou participante (para perguntar o número ao conectar).
pub fn unmapped_lids(c: &mut SqliteConnection, limit: i64) -> R<Vec<String>> {
    #[derive(QueryableByName)]
    struct J {
        #[diesel(sql_type = Text)]
        jid: String,
    }
    let rows: Vec<J> = diesel::sql_query(
        "SELECT jid FROM (
             SELECT jid FROM chats WHERE jid LIKE '%@lid'
             UNION SELECT jid FROM contacts WHERE jid LIKE '%@lid'
             UNION SELECT jid FROM group_members WHERE jid LIKE '%@lid')
         WHERE jid NOT IN (SELECT lid FROM lid_map) LIMIT ?",
    )
    .bind::<BigInt, _>(limit)
    .load(c)?;
    Ok(rows.into_iter().map(|r| r.jid).collect())
}

/// Tabelas ligadas a uma conversa que só mudam de dono (na colisão, fica a linha que já estava no número).
const MOVED: [&str; 23] = [
    "messages",
    "message_rowids",
    "media",
    "message_forwarded",
    "message_mentions",
    "transcripts",
    "sticker_favorites",
    "polls",
    "poll_votes",
    "message_view_once",
    "message_gifs",
    "message_round",
    "message_albums",
    "chat_list_members",
    "chat_locks",
    "events",
    "event_responses",
    "message_cards",
    "action_queue",
    "message_admin_revokes",
    "outbox",
    "drafts",
    "scheduled_messages",
];

fn merge(c: &mut SqliteConnection, lid: &str, pn: &str) -> R<()> {
    let mut facts = Vec::new();
    let had_chat = chat_facts(c, lid, &mut facts)?;
    contact_facts(c, lid, &mut facts)?;
    interaction_facts(c, lid, &mut facts)?;

    // Mensagens, mídia e afins mudam de conversa. `messages` antes de `message_rowids` (o índice da busca segue a
    // mensagem); as que colidirem saem com os gatilhos de sempre.
    for t in MOVED {
        diesel::sql_query(format!(
            "UPDATE OR IGNORE {t} SET chat = ?1 WHERE chat = ?2"
        ))
        .bind::<Text, _>(pn)
        .bind::<Text, _>(lid)
        .execute(c)?;
        diesel::sql_query(format!("DELETE FROM {t} WHERE chat = ?"))
            .bind::<Text, _>(lid)
            .execute(c)?;
    }
    // Favoritas (B09): o LID na lista vira o número.
    diesel::sql_query("UPDATE favorites SET list = REPLACE(list, ?1, ?2)")
        .bind::<Text, _>(format!("\"{lid}\""))
        .bind::<Text, _>(format!("\"{pn}\""))
        .execute(c)?;
    // A pessoa em outras conversas (autor nos grupos, citações, votos, participantes, chamadas).
    for sql in [
        "UPDATE messages SET sender = ?1 WHERE sender = ?2",
        "UPDATE messages SET quoted_sender = ?1 WHERE quoted_sender = ?2",
        "UPDATE messages SET quoted_remote = ?1 WHERE quoted_remote = ?2",
        "UPDATE message_mentions SET jid = ?1 WHERE jid = ?2",
        "UPDATE message_admin_revokes SET admin = ?1 WHERE admin = ?2",
        "UPDATE OR IGNORE poll_votes SET voter = ?1 WHERE voter = ?2",
        "UPDATE OR IGNORE group_members SET jid = ?1 WHERE jid = ?2",
        "UPDATE groups SET creator = ?1 WHERE creator = ?2",
        "UPDATE calls SET peer = ?1 WHERE peer = ?2",
    ] {
        diesel::sql_query(sql)
            .bind::<Text, _>(pn)
            .bind::<Text, _>(lid)
            .execute(c)?;
    }
    for sql in [
        "DELETE FROM poll_votes WHERE voter = ?",
        "DELETE FROM group_members WHERE jid = ?",
        "INSERT OR IGNORE INTO media_trash (file) SELECT file FROM avatars WHERE jid = ? AND file IS NOT NULL",
        "DELETE FROM avatars WHERE jid = ?",
        "DELETE FROM contacts WHERE jid = ?",
        "DELETE FROM chats WHERE jid = ?",
    ] {
        diesel::sql_query(sql).bind::<Text, _>(lid).execute(c)?;
    }

    // O que já estava apagado no número vale também para o que veio do LID.
    if had_chat {
        ensure_chat(c, pn)?;
    }
    chat_deletions(c, pn, &mut facts)?;
    removed_facts(c, pn, &mut facts)?;
    for f in &mut facts {
        f.for_each_jid_mut(|j| {
            if j == lid {
                pn.clone_into(j);
            }
        });
    }
    for f in &facts {
        apply_one(c, f)?;
    }
    refresh_last(c, pn)?;
    Ok(())
}

#[derive(QueryableByName)]
struct ChatRow {
    #[diesel(sql_type = Nullable<Text>)]
    name: Option<String>,
    #[diesel(sql_type = BigInt)]
    name_at: i64,
    #[diesel(sql_type = BigInt)]
    seen_at: i64,
    #[diesel(sql_type = BigInt)]
    pinned: i64,
    #[diesel(sql_type = BigInt)]
    pinned_at: i64,
    #[diesel(sql_type = BigInt)]
    archived: i64,
    #[diesel(sql_type = BigInt)]
    archived_at: i64,
    #[diesel(sql_type = BigInt)]
    muted_until: i64,
    #[diesel(sql_type = BigInt)]
    muted_at: i64,
    #[diesel(sql_type = BigInt)]
    marked_unread: i64,
    #[diesel(sql_type = BigInt)]
    read_at: i64,
    #[diesel(sql_type = BigInt)]
    read_through: i64,
    #[diesel(sql_type = BigInt)]
    unread_hint: i64,
    #[diesel(sql_type = BigInt)]
    unread_hint_at: i64,
    #[diesel(sql_type = BigInt)]
    deleted_at: i64,
    #[diesel(sql_type = BigInt)]
    cleared_at: i64,
}

/// O estado da conversa pelo LID, como fatos. `false` quando ela não existe.
fn chat_facts(c: &mut SqliteConnection, lid: &str, out: &mut Vec<SyncFact>) -> R<bool> {
    let row: Option<ChatRow> = diesel::sql_query(
        "SELECT name, name_at, seen_at, pinned, pinned_at, archived, archived_at, muted_until, muted_at,
                marked_unread, read_at, read_through, unread_hint, unread_hint_at, deleted_at, cleared_at
         FROM chats WHERE jid = ?",
    )
    .bind::<Text, _>(lid)
    .get_result(c)
    .optional()?;
    let Some(r) = row else {
        return Ok(false);
    };
    let chat = || lid.to_owned();
    out.push(SyncFact::ChatSeen {
        chat: chat(),
        name: None,
        at_ms: r.seen_at,
    });
    if r.name.is_some() {
        out.push(SyncFact::ChatSeen {
            chat: chat(),
            name: r.name,
            at_ms: r.name_at,
        });
    }
    out.push(SyncFact::Pinned {
        chat: chat(),
        pinned: r.pinned != 0,
        at_ms: r.pinned_at,
    });
    out.push(SyncFact::Archived {
        chat: chat(),
        archived: r.archived != 0,
        at_ms: r.archived_at,
    });
    out.push(SyncFact::Muted {
        chat: chat(),
        mute: match r.muted_until {
            0 => Mute::Off,
            v if v < 0 => Mute::Forever,
            v => Mute::Until(v),
        },
        at_ms: r.muted_at,
    });
    out.push(SyncFact::MarkedRead {
        chat: chat(),
        read: r.marked_unread == 0,
        at_ms: r.read_at,
    });
    if r.read_through > 0 {
        out.push(SyncFact::MarkedRead {
            chat: chat(),
            read: true,
            at_ms: r.read_through,
        });
    }
    out.push(SyncFact::UnreadHint {
        chat: chat(),
        count: u32::try_from(r.unread_hint).unwrap_or(0),
        at_ms: r.unread_hint_at,
    });
    if r.deleted_at > 0 {
        out.push(SyncFact::ChatDeleted {
            chat: chat(),
            at_ms: r.deleted_at,
        });
    }
    if r.cleared_at > 0 {
        out.push(SyncFact::ChatCleared {
            chat: chat(),
            at_ms: r.cleared_at,
        });
    }
    Ok(true)
}

/// "Apagar conversa" e "limpar" já aplicados ao número: valem de novo depois que as mensagens do LID chegam.
fn chat_deletions(c: &mut SqliteConnection, pn: &str, out: &mut Vec<SyncFact>) -> R<()> {
    #[derive(QueryableByName)]
    struct D {
        #[diesel(sql_type = BigInt)]
        deleted_at: i64,
        #[diesel(sql_type = BigInt)]
        cleared_at: i64,
    }
    let d: Option<D> = diesel::sql_query("SELECT deleted_at, cleared_at FROM chats WHERE jid = ?")
        .bind::<Text, _>(pn)
        .get_result(c)
        .optional()?;
    if let Some(d) = d {
        if d.deleted_at > 0 {
            out.push(SyncFact::ChatDeleted {
                chat: pn.to_owned(),
                at_ms: d.deleted_at,
            });
        }
        if d.cleared_at > 0 {
            out.push(SyncFact::ChatCleared {
                chat: pn.to_owned(),
                at_ms: d.cleared_at,
            });
        }
    }
    Ok(())
}

fn contact_facts(c: &mut SqliteConnection, lid: &str, out: &mut Vec<SyncFact>) -> R<()> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Nullable<Text>)]
        full_name: Option<String>,
        #[diesel(sql_type = Nullable<Text>)]
        first_name: Option<String>,
        #[diesel(sql_type = BigInt)]
        contact_at: i64,
        #[diesel(sql_type = Nullable<Text>)]
        push_name: Option<String>,
        #[diesel(sql_type = BigInt)]
        push_name_at: i64,
    }
    let row: Option<Row> = diesel::sql_query(
        "SELECT full_name, first_name, contact_at, push_name, push_name_at FROM contacts WHERE jid = ?",
    )
    .bind::<Text, _>(lid)
    .get_result(c)
    .optional()?;
    if let Some(r) = row {
        out.push(SyncFact::ContactName {
            jid: lid.to_owned(),
            full_name: r.full_name,
            first_name: r.first_name,
            at_ms: r.contact_at,
        });
        if let Some(name) = r.push_name {
            out.push(SyncFact::PushName {
                jid: lid.to_owned(),
                name,
                at_ms: r.push_name_at,
            });
        }
    }
    Ok(())
}

#[derive(QueryableByName)]
struct Keyed {
    #[diesel(sql_type = Text)]
    chat: String,
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Nullable<Text>)]
    who: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    text: Option<String>,
    #[diesel(sql_type = BigInt)]
    v: i64,
    #[diesel(sql_type = BigInt)]
    at: i64,
}

/// Lê e apaga linhas de uma tabela "o mais recente vence"; cada uma volta como fato.
fn take(
    c: &mut SqliteConnection,
    select: &str,
    delete: &str,
    lid: &str,
    to_fact: impl Fn(Keyed) -> Option<SyncFact>,
    out: &mut Vec<SyncFact>,
) -> R<()> {
    let rows: Vec<Keyed> = diesel::sql_query(select).bind::<Text, _>(lid).load(c)?;
    out.extend(rows.into_iter().filter_map(to_fact));
    diesel::sql_query(delete).bind::<Text, _>(lid).execute(c)?;
    Ok(())
}

/// Reações, edições, favoritas, estados, fixações, temporizadores e afins do LID, como fatos.
fn interaction_facts(c: &mut SqliteConnection, lid: &str, out: &mut Vec<SyncFact>) -> R<()> {
    take(
        c,
        "SELECT chat, target_id AS id, reactor AS who, emoji AS text, 0 AS v, at FROM reactions
         WHERE chat = ?1 OR reactor = ?1",
        "DELETE FROM reactions WHERE chat = ?1 OR reactor = ?1",
        lid,
        |r| {
            Some(SyncFact::Reaction {
                chat: r.chat,
                target_id: r.id,
                reactor: r.who.unwrap_or_default(),
                emoji: r.text,
                at_ms: r.at,
            })
        },
        out,
    )?;
    take(
        c,
        "SELECT chat, id, NULL AS who, body AS text, 0 AS v, at FROM message_edits WHERE chat = ?",
        "DELETE FROM message_edits WHERE chat = ?",
        lid,
        |r| {
            Some(SyncFact::Edited {
                chat: r.chat,
                id: r.id,
                text: r.text.unwrap_or_default(),
                at_ms: r.at,
            })
        },
        out,
    )?;
    take(
        c,
        "SELECT chat, id, NULL AS who, NULL AS text, starred AS v, at FROM message_stars WHERE chat = ?",
        "DELETE FROM message_stars WHERE chat = ?",
        lid,
        |r| {
            Some(SyncFact::Starred {
                chat: r.chat,
                id: r.id,
                starred: r.v != 0,
                at_ms: r.at,
            })
        },
        out,
    )?;
    // Estado de entrega e falha de envio: a linha volta como os dois fatos que a formam.
    let rows: Vec<Keyed> = diesel::sql_query(
        "SELECT chat, id, NULL AS who, CAST(failed AS TEXT) AS text, status AS v, failed_at AS at
         FROM message_status WHERE chat = ?",
    )
    .bind::<Text, _>(lid)
    .load(c)?;
    for r in rows {
        if let Some(status) = MessageStatus::from_rank(r.v) {
            out.push(SyncFact::Status {
                chat: r.chat.clone(),
                id: r.id.clone(),
                status,
            });
        }
        out.push(SyncFact::SendFailed {
            chat: r.chat,
            id: r.id,
            failed: r.text.as_deref() == Some("1"),
            at_ms: r.at,
        });
    }
    diesel::sql_query("DELETE FROM message_status WHERE chat = ?")
        .bind::<Text, _>(lid)
        .execute(c)?;
    take(
        c,
        "SELECT chat, id, NULL AS who, NULL AS text, until AS v, at FROM message_pins WHERE chat = ?",
        "DELETE FROM message_pins WHERE chat = ?",
        lid,
        |r| {
            Some(SyncFact::MessagePin {
                chat: r.chat,
                id: r.id,
                until_ms: r.v,
                at_ms: r.at,
            })
        },
        out,
    )?;
    take(
        c,
        "SELECT chat, '' AS id, NULL AS who, NULL AS text, secs AS v, at FROM chat_timers WHERE chat = ?",
        "DELETE FROM chat_timers WHERE chat = ?",
        lid,
        |r| {
            Some(SyncFact::ChatTimer {
                chat: r.chat,
                secs: u32::try_from(r.v).ok()?,
                at_ms: r.at,
            })
        },
        out,
    )?;
    take(
        c,
        "SELECT chat, id, NULL AS who, NULL AS text, secs AS v, 0 AS at FROM message_timers WHERE chat = ?",
        "DELETE FROM message_timers WHERE chat = ?",
        lid,
        |r| {
            Some(SyncFact::Expiring {
                chat: r.chat,
                id: r.id,
                secs: u32::try_from(r.v).ok()?,
            })
        },
        out,
    )?;
    take(
        c,
        "SELECT chat, id, participant AS who, NULL AS text, status AS v, 0 AS at FROM group_receipts
         WHERE chat = ?1 OR participant = ?1",
        "DELETE FROM group_receipts WHERE chat = ?1 OR participant = ?1",
        lid,
        |r| {
            Some(SyncFact::GroupReceipt {
                chat: r.chat,
                id: r.id,
                participant: r.who?,
                status: MessageStatus::from_rank(r.v)?,
            })
        },
        out,
    )?;
    take(
        c,
        "SELECT '' AS chat, '' AS id, jid AS who, NULL AS text, muted AS v, at FROM status_mutes WHERE jid = ?",
        "DELETE FROM status_mutes WHERE jid = ?",
        lid,
        |r| {
            Some(SyncFact::StatusMuted {
                jid: r.who?,
                muted: r.v != 0,
                at_ms: r.at,
            })
        },
        out,
    )?;
    // Apagadas para todos e só para mim: tiram o conteúdo e as interações das mensagens movidas.
    take(
        c,
        "SELECT chat, id, NULL AS who, NULL AS text, 0 AS v, at FROM message_revokes WHERE chat = ?",
        "DELETE FROM message_revokes WHERE chat = ?",
        lid,
        |r| {
            Some(SyncFact::Revoked {
                chat: r.chat,
                id: r.id,
                at_ms: r.at,
            })
        },
        out,
    )?;
    take(
        c,
        "SELECT chat, id, NULL AS who, NULL AS text, 0 AS v, 0 AS at FROM message_tombstones WHERE chat = ?",
        "DELETE FROM message_tombstones WHERE chat = ?",
        lid,
        |r| {
            Some(SyncFact::DeletedForMe {
                chat: r.chat,
                id: r.id,
                at_ms: 0,
            })
        },
        out,
    )?;
    Ok(())
}

/// Apagadas para todos e só para mim que já estavam no número: valem também para as mensagens que chegaram do LID.
fn removed_facts(c: &mut SqliteConnection, pn: &str, out: &mut Vec<SyncFact>) -> R<()> {
    let rows: Vec<Keyed> = diesel::sql_query(
        "SELECT chat, id, NULL AS who, NULL AS text, 0 AS v, at FROM message_revokes WHERE chat = ?",
    )
    .bind::<Text, _>(pn)
    .load(c)?;
    out.extend(rows.into_iter().map(|r| SyncFact::Revoked {
        chat: r.chat,
        id: r.id,
        at_ms: r.at,
    }));
    let rows: Vec<Keyed> = diesel::sql_query(
        "SELECT chat, id, NULL AS who, NULL AS text, 0 AS v, 0 AS at FROM message_tombstones WHERE chat = ?",
    )
    .bind::<Text, _>(pn)
    .load(c)?;
    out.extend(rows.into_iter().map(|r| SyncFact::DeletedForMe {
        chat: r.chat,
        id: r.id,
        at_ms: 0,
    }));
    Ok(())
}
