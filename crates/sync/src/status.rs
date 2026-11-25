//! Status (Fase 9, I01–I09) no banco local: os das últimas 24 horas, por pessoa, com visto, silenciado e aparência;
//! quem viu os meus; e para quem cada status meu foi enviado.

use std::collections::{HashMap, HashSet};

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Nullable, Text};
use ponte_core_domain::status::STATUS_TTL_MS;
use serde::{Deserialize, Serialize};

use crate::{MessageView, R};

/// Conversa em que o WhatsApp entrega os status.
pub const STATUS_CHAT: &str = "status@broadcast";

/// Um status como a interface mostra: a mensagem (texto ou mídia) e o que é só de status.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct StatusItem {
    pub message: MessageView,
    pub viewed: bool,
    /// Cor de fundo do status de texto (0xAARRGGBB).
    pub background: Option<u32>,
    pub font: Option<i32>,
}

/// Os status de uma pessoa, do mais antigo para o mais novo.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct StatusPerson {
    pub jid: String,
    pub name: String,
    pub items: Vec<StatusItem>,
    /// Todos já vistos (vai para "Vistos").
    pub all_viewed: bool,
    pub muted: bool,
    pub last_ms: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct StatusOverview {
    pub mine: Vec<StatusItem>,
    /// Pessoas com status, a mais recente primeiro.
    pub people: Vec<StatusPerson>,
}

fn viewed_set(c: &mut SqliteConnection) -> R<HashSet<String>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        id: String,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT v.id FROM status_views v JOIN messages m ON m.chat = 'status@broadcast' AND m.id = v.id",
    )
    .load(c)?;
    Ok(rows.into_iter().map(|r| r.id).collect())
}

fn muted_set(c: &mut SqliteConnection) -> R<HashSet<String>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        jid: String,
    }
    let rows: Vec<Row> =
        diesel::sql_query("SELECT jid FROM status_mutes WHERE muted = 1").load(c)?;
    Ok(rows.into_iter().map(|r| r.jid).collect())
}

fn styles(c: &mut SqliteConnection) -> R<HashMap<String, (u32, i32)>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = BigInt)]
        background: i64,
        #[diesel(sql_type = Integer)]
        font: i32,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT s.id, s.background, s.font FROM status_style s
         JOIN messages m ON m.chat = 'status@broadcast' AND m.id = s.id",
    )
    .load(c)?;
    Ok(rows
        .into_iter()
        .map(|r| (r.id, (u32::try_from(r.background).unwrap_or(0), r.font)))
        .collect())
}

/// Status das últimas 24 horas (I01): os meus e os de cada pessoa. Apagados e linhas de sistema não entram.
pub fn status_overview(c: &mut SqliteConnection, now_ms: i64) -> R<StatusOverview> {
    let since = now_ms - STATUS_TTL_MS;
    let msgs: Vec<MessageView> = crate::messages(c, STATUS_CHAT, None, 500)?
        .into_iter()
        .filter(|m| {
            (m.ts_ms as i64) > since
                && !m.revoked
                && m.kind != ponte_core_domain::chat::MessageKind::System
        })
        .collect();
    let viewed = viewed_set(c)?;
    let muted = muted_set(c)?;
    let style = styles(c)?;
    let mut mine = vec![];
    let mut by: Vec<(String, Vec<StatusItem>)> = vec![];
    for m in msgs {
        let st = style.get(&m.id).copied();
        let item = StatusItem {
            viewed: m.from_me || viewed.contains(&m.id),
            background: st.map(|s| s.0),
            font: st.map(|s| s.1),
            message: m,
        };
        if item.message.from_me {
            mine.push(item);
            continue;
        }
        let Some(who) = item.message.sender.clone() else {
            continue;
        };
        match by.iter_mut().find(|(j, _)| *j == who) {
            Some((_, v)) => v.push(item),
            None => by.push((who, vec![item])),
        }
    }
    let mut people: Vec<StatusPerson> = by
        .into_iter()
        .map(|(jid, items)| {
            let last_ms = items.last().map_or(0.0, |i| i.message.ts_ms);
            StatusPerson {
                name: crate::groups::person_name(c, &jid),
                all_viewed: items.iter().all(|i| i.viewed),
                muted: muted.contains(&jid),
                jid,
                items,
                last_ms,
            }
        })
        .collect();
    people.sort_by(|a, b| b.last_ms.total_cmp(&a.last_ms).then(a.jid.cmp(&b.jid)));
    Ok(StatusOverview { mine, people })
}

/// Quem viu um status meu (I07), do mais recente para o mais antigo por nome.
pub fn status_viewers(c: &mut SqliteConnection, id: &str) -> R<Vec<String>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        participant: String,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT participant FROM group_receipts WHERE chat = 'status@broadcast' AND id = ? AND status >= ?
         ORDER BY participant",
    )
    .bind::<Text, _>(id)
    .bind::<BigInt, _>(ponte_core_domain::chat::MessageStatus::Read.rank())
    .load(c)?;
    let mut names: Vec<String> = rows
        .into_iter()
        .map(|r| crate::groups::person_name(c, &r.participant))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    Ok(names)
}

/// Guarda para quem um status meu foi enviado (apagar precisa da mesma lista).
pub fn record_status_sent(c: &mut SqliteConnection, id: &str, recipients: &[String]) -> R<()> {
    diesel::sql_query("INSERT OR REPLACE INTO status_sent (id, recipients) VALUES (?, ?)")
        .bind::<Text, _>(id)
        .bind::<Text, _>(recipients.join(","))
        .execute(c)?;
    Ok(())
}

/// Para quem um status meu foi enviado; `None` se foi publicado em outro aparelho.
pub fn status_sent_to(c: &mut SqliteConnection, id: &str) -> R<Option<Vec<String>>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        recipients: String,
    }
    let r: Option<Row> = diesel::sql_query("SELECT recipients FROM status_sent WHERE id = ?")
        .bind::<Text, _>(id)
        .get_result(c)
        .optional()?;
    Ok(r.map(|r| {
        r.recipients
            .split(',')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    }))
}

/// Contatos da agenda com número (quem pode receber um status "Meus contatos").
pub fn address_book(c: &mut SqliteConnection) -> R<Vec<String>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        jid: String,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT jid FROM contacts WHERE jid LIKE '%@s.whatsapp.net'
           AND (COALESCE(full_name, '') <> '' OR COALESCE(first_name, '') <> '') ORDER BY jid",
    )
    .load(c)?;
    Ok(rows.into_iter().map(|r| r.jid).collect())
}

/// Status recebido para o qual ainda não foi mandada a confirmação de "visto".
pub fn status_author(c: &mut SqliteConnection, id: &str) -> R<Option<(String, i64)>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Nullable<Text>)]
        sender: Option<String>,
        #[diesel(sql_type = BigInt)]
        ts: i64,
    }
    let r: Option<Row> = diesel::sql_query(
        "SELECT sender, ts FROM messages WHERE chat = 'status@broadcast' AND id = ? AND from_me = 0",
    )
    .bind::<Text, _>(id)
    .get_result(c)
    .optional()?;
    Ok(r.and_then(|r| r.sender.map(|s| (s, r.ts))))
}
