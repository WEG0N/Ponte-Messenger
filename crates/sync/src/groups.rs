//! Grupos no banco local (Fase 8): retrato dos dados do grupo, participantes, recibos por participante e
//! menções. O retrato vem do servidor sob demanda; avisos de mudança só o marcam como velho.

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Nullable, Text};
use ponte_core_domain::chat::{Mention, MessageStatus};
use ponte_core_domain::group::{GroupInfo, GroupMember, GroupRole};
use serde::{Deserialize, Serialize};

use crate::R;

use crate::cached::fixed;

/// Retrato com mais de 10 minutos é buscado de novo quando a conversa é aberta.
pub const GROUP_TTL_MS: i64 = 10 * 60 * 1000;

/// Chave determinística do conteúdo do retrato (desempate entre dois retratos do mesmo instante).
fn snap_key(g: &GroupInfo) -> String {
    let mut members: Vec<String> = g
        .members
        .iter()
        .map(|m| format!("{}:{}:{}", m.jid, m.role.as_str(), u8::from(m.me)))
        .collect();
    members.sort();
    format!(
        "{:?}\u{1}{:?}\u{1}{:?}\u{1}{:?}\u{1}{:?}\u{1}{}{}{}{}\u{1}{}",
        g.subject,
        g.description,
        g.description_id,
        g.creator,
        g.created_ms,
        u8::from(g.locked),
        u8::from(g.announce),
        u8::from(g.approval),
        u8::from(g.all_can_add),
        members.join(",")
    )
}

pub(crate) fn apply_group(c: &mut SqliteConnection, g: &GroupInfo) -> R<()> {
    let key = snap_key(g);
    fixed("INSERT OR IGNORE INTO groups (jid) VALUES (?)")
        .bind::<Text, _>(&g.jid)
        .execute(c)?;
    let n = fixed(
        "UPDATE groups SET subject = ?, description = ?, description_id = ?, creator = ?, created_ms = ?,
                locked = ?, announce = ?, approval = ?, all_can_add = ?, fetched_ms = ?, snap_key = ?
         WHERE jid = ? AND (? > fetched_ms OR (? = fetched_ms AND ? > snap_key))",
    )
    .bind::<Nullable<Text>, _>(g.subject.as_deref())
    .bind::<Nullable<Text>, _>(g.description.as_deref())
    .bind::<Nullable<Text>, _>(g.description_id.as_deref())
    .bind::<Nullable<Text>, _>(g.creator.as_deref())
    .bind::<Nullable<BigInt>, _>(g.created_ms)
    .bind::<Integer, _>(i32::from(g.locked))
    .bind::<Integer, _>(i32::from(g.announce))
    .bind::<Integer, _>(i32::from(g.approval))
    .bind::<Integer, _>(i32::from(g.all_can_add))
    .bind::<BigInt, _>(g.fetched_ms)
    .bind::<Text, _>(&key)
    .bind::<Text, _>(&g.jid)
    .bind::<BigInt, _>(g.fetched_ms)
    .bind::<BigInt, _>(g.fetched_ms)
    .bind::<Text, _>(&key)
    .execute(c)?;
    if n == 0 {
        return Ok(()); // retrato mais antigo que o guardado
    }
    fixed("DELETE FROM group_members WHERE grp = ?")
        .bind::<Text, _>(&g.jid)
        .execute(c)?;
    for m in &g.members {
        fixed(
            "INSERT INTO group_members (grp, jid, role, me) VALUES (?, ?, ?, ?)
             ON CONFLICT (grp, jid) DO UPDATE SET me = MAX(me, excluded.me),
               role = CASE WHEN excluded.role = 'superadmin' OR (excluded.role = 'admin' AND role = 'member')
                           THEN excluded.role ELSE role END",
        )
        .bind::<Text, _>(&g.jid)
        .bind::<Text, _>(&m.jid)
        .bind::<Text, _>(m.role.as_str())
        .bind::<Integer, _>(i32::from(m.me))
        .execute(c)?;
    }
    Ok(())
}

pub(crate) fn apply_stale(c: &mut SqliteConnection, chat: &str, at_ms: i64) -> R<()> {
    fixed("INSERT OR IGNORE INTO groups (jid) VALUES (?)")
        .bind::<Text, _>(chat)
        .execute(c)?;
    fixed("UPDATE groups SET stale_at = MAX(stale_at, ?) WHERE jid = ?")
        .bind::<BigInt, _>(at_ms)
        .bind::<Text, _>(chat)
        .execute(c)?;
    Ok(())
}

pub(crate) fn apply_receipt(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
    participant: &str,
    status: MessageStatus,
) -> R<()> {
    fixed(
        "INSERT INTO group_receipts (chat, id, participant, status) VALUES (?, ?, ?, ?)
         ON CONFLICT (chat, id, participant) DO UPDATE SET status = MAX(status, excluded.status)",
    )
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .bind::<Text, _>(participant)
    .bind::<BigInt, _>(status.rank())
    .execute(c)?;
    Ok(())
}

pub(crate) fn apply_mentions(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
    mentions: &[Mention],
) -> R<()> {
    for m in mentions {
        if m.token.is_empty() || m.jid.is_empty() {
            continue;
        }
        fixed(
            "INSERT INTO message_mentions (chat, id, token, jid) VALUES (?, ?, ?, ?)
             ON CONFLICT (chat, id, token) DO UPDATE SET jid = MAX(jid, excluded.jid)",
        )
        .bind::<Text, _>(chat)
        .bind::<Text, _>(id)
        .bind::<Text, _>(&m.token)
        .bind::<Text, _>(&m.jid)
        .execute(c)?;
    }
    Ok(())
}

/// Estado agregado de uma mensagem desta conta num grupo (C13), como expressão SQL: "entregue" quando todos os
/// outros participantes atuais receberam, "lida" quando todos leram. `NULL` sem participantes conhecidos ou
/// enquanto alguém não recebeu (aí vale o estado do servidor, "enviada").
pub(crate) fn group_status_sql(chat: &str, id: &str) -> String {
    format!(
        "(SELECT CASE WHEN COUNT(*) > 0 AND MIN(COALESCE(gr.status, 0)) >= {d}
                      THEN MIN(COALESCE(gr.status, 0)) END
          FROM group_members gm
          LEFT JOIN group_receipts gr ON gr.chat = gm.grp AND gr.id = {id} AND gr.participant = gm.jid
          WHERE gm.grp = {chat} AND gm.me = 0)",
        d = MessageStatus::Delivered.rank()
    )
}

#[derive(QueryableByName)]
struct GroupRow {
    #[diesel(sql_type = Text)]
    jid: String,
    #[diesel(sql_type = Nullable<Text>)]
    subject: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    description: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    description_id: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    creator: Option<String>,
    #[diesel(sql_type = Nullable<BigInt>)]
    created_ms: Option<i64>,
    #[diesel(sql_type = Integer)]
    locked: i32,
    #[diesel(sql_type = Integer)]
    announce: i32,
    #[diesel(sql_type = Integer)]
    approval: i32,
    #[diesel(sql_type = Integer)]
    all_can_add: i32,
    #[diesel(sql_type = BigInt)]
    fetched_ms: i64,
    #[diesel(sql_type = BigInt)]
    stale_at: i64,
}

#[derive(QueryableByName)]
struct MemberRow {
    #[diesel(sql_type = Text)]
    jid: String,
    #[diesel(sql_type = Text)]
    role: String,
    #[diesel(sql_type = Integer)]
    me: i32,
    #[diesel(sql_type = Nullable<Text>)]
    name: Option<String>,
}

const NAME_SQL: &str = "COALESCE(ct.full_name, ct.first_name, ct.push_name)";

fn members(c: &mut SqliteConnection, grp: &str) -> R<Vec<MemberRow>> {
    Ok(diesel::sql_query(format!(
        "SELECT gm.jid, gm.role, gm.me, {NAME_SQL} AS name
         FROM group_members gm LEFT JOIN contacts ct ON ct.jid = gm.jid WHERE gm.grp = ?"
    ))
    .bind::<Text, _>(grp)
    .load(c)?)
}

/// Retrato guardado e se precisa ser buscado de novo (velho, avisado pelo servidor ou nunca buscado).
pub fn group_snapshot(
    c: &mut SqliteConnection,
    jid: &str,
    now_ms: i64,
) -> R<Option<(GroupInfo, bool)>> {
    let row: Option<GroupRow> = fixed("SELECT * FROM groups WHERE jid = ?")
        .bind::<Text, _>(jid)
        .get_result(c)
        .optional()?;
    let Some(r) = row else {
        return Ok(None);
    };
    if r.fetched_ms == 0 {
        return Ok(None);
    }
    let stale = r.stale_at >= r.fetched_ms || now_ms - r.fetched_ms > GROUP_TTL_MS;
    let ms = members(c, jid)?
        .into_iter()
        .map(|m| GroupMember {
            jid: m.jid,
            role: GroupRole::parse(&m.role),
            me: m.me == 1,
        })
        .collect();
    Ok(Some((
        GroupInfo {
            jid: r.jid,
            subject: r.subject,
            description: r.description,
            description_id: r.description_id,
            creator: r.creator,
            created_ms: r.created_ms,
            locked: r.locked == 1,
            announce: r.announce == 1,
            approval: r.approval == 1,
            all_can_add: r.all_can_add == 1,
            members: ms,
            fetched_ms: r.fetched_ms,
        },
        stale,
    )))
}

/// Participante como a interface mostra.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MemberView {
    pub jid: String,
    /// Nome na agenda ou o que a pessoa definiu; número com "+" quando não há nome.
    pub name: String,
    /// Número com "+", quando o identificador é um número.
    pub phone: Option<String>,
    pub role: GroupRole,
    pub me: bool,
}

/// Dados do grupo como a interface mostra, com o que esta conta pode fazer (o núcleo confere de novo).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct GroupView {
    pub jid: String,
    pub subject: Option<String>,
    pub description: Option<String>,
    pub created_ms: Option<f64>,
    pub creator_name: Option<String>,
    pub locked: bool,
    pub announce: bool,
    pub approval: bool,
    pub all_can_add: bool,
    /// Papel desta conta; `None` se não participa mais.
    pub my_role: Option<GroupRole>,
    pub can_send: bool,
    pub can_edit_info: bool,
    pub can_add: bool,
    pub i_am_admin: bool,
    /// Esta conta primeiro, depois administradores, depois em ordem alfabética.
    pub members: Vec<MemberView>,
}

pub(crate) fn phone_of(jid: &str) -> Option<String> {
    let (user, server) = jid.split_once('@')?;
    (server == "s.whatsapp.net" && !user.is_empty() && user.chars().all(|c| c.is_ascii_digit()))
        .then(|| format!("+{user}"))
}

fn display_name(jid: &str, name: Option<String>) -> String {
    name.filter(|n| !n.trim().is_empty())
        .or_else(|| phone_of(jid))
        .unwrap_or_else(|| ponte_core_domain::lang::pick("Participante", "Participant").into())
}

/// Quem reagiu a uma mensagem, e com o quê (como no app oficial, ao tocar nas reações).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ReactorView {
    /// A pessoa ("me" para esta conta).
    pub jid: String,
    pub name: String,
    pub emoji: String,
    /// A reação é desta conta (dá para tirar).
    pub mine: bool,
}

/// Reações de uma mensagem, uma por pessoa (a mais nova vale), da mais recente para a mais antiga; a desta conta
/// vem primeiro.
pub fn reactors(c: &mut SqliteConnection, chat: &str, id: &str) -> R<Vec<ReactorView>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        jid: String,
        #[diesel(sql_type = Text)]
        emoji: String,
        #[diesel(sql_type = Nullable<Text>)]
        name: Option<String>,
    }
    let rows: Vec<Row> = diesel::sql_query(format!(
        "SELECT r.reactor AS jid, r.emoji, {NAME_SQL} AS name
         FROM reactions r LEFT JOIN contacts ct ON ct.jid = r.reactor
         WHERE r.chat = ?1 AND r.target_id = ?2 AND r.emoji IS NOT NULL AND r.emoji <> ''
         ORDER BY r.reactor = 'me' DESC, r.at DESC, r.reactor"
    ))
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .load(c)?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let mine = r.jid == "me";
            ReactorView {
                name: if mine {
                    ponte_core_domain::lang::pick("Você", "You").into()
                } else {
                    display_name(&r.jid, r.name)
                },
                jid: r.jid,
                emoji: r.emoji,
                mine,
            }
        })
        .collect())
}

/// Dados do grupo guardados, para a tela "Dados do grupo". `None` se nunca foram buscados.
pub fn group_view(c: &mut SqliteConnection, jid: &str) -> R<Option<GroupView>> {
    let Some((g, _)) = group_snapshot(c, jid, 0)? else {
        return Ok(None);
    };
    let mut ms: Vec<MemberView> = members(c, jid)?
        .into_iter()
        .map(|m| MemberView {
            phone: phone_of(&m.jid),
            name: if m.me == 1 {
                ponte_core_domain::lang::pick("Você", "You").into()
            } else {
                display_name(&m.jid, m.name)
            },
            role: GroupRole::parse(&m.role),
            me: m.me == 1,
            jid: m.jid,
        })
        .collect();
    ms.sort_by(|a, b| {
        (!a.me, !a.role.is_admin(), a.name.to_lowercase()).cmp(&(
            !b.me,
            !b.role.is_admin(),
            b.name.to_lowercase(),
        ))
    });
    let creator_name = g.creator.as_deref().map(|cr| {
        ms.iter()
            .find(|m| m.jid == cr)
            .map(|m| m.name.clone())
            .unwrap_or_else(|| contact_name(c, cr))
    });
    Ok(Some(GroupView {
        my_role: g.my_role(),
        can_send: g.can_send(),
        can_edit_info: g.can_edit_info(),
        can_add: g.can_add(),
        i_am_admin: g.i_am_admin(),
        jid: g.jid,
        subject: g.subject,
        description: g.description,
        created_ms: g.created_ms.map(|t| t as f64),
        creator_name,
        locked: g.locked,
        announce: g.announce,
        approval: g.approval,
        all_can_add: g.all_can_add,
        members: ms,
    }))
}

/// Texto (no idioma da interface) de uma linha de sistema guardada (C21, F10), com os nomes atuais.
pub(crate) fn render_system(c: &mut SqliteConnection, body: &str) -> Option<String> {
    let ev = ponte_core_domain::group::SystemEvent::decode(body)?;
    let mut names = std::collections::HashMap::new();
    for j in ev.actor.iter().chain(ev.targets.iter()) {
        if j != ponte_core_domain::group::SystemEvent::ME && !names.contains_key(j) {
            names.insert(j.clone(), contact_name(c, j));
        }
    }
    Some(ev.render(|j| {
        names
            .get(j)
            .cloned()
            .unwrap_or_else(|| display_name(j, None))
    }))
}

/// Menção como a interface mostra: o "@token" do texto vira "@nome".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct MentionView {
    pub token: String,
    pub name: String,
    /// A menção é a esta conta (destaque mais forte).
    pub me: bool,
}

/// Menções das mensagens `ids` de uma conversa, por id.
pub(crate) fn mentions_for(
    c: &mut SqliteConnection,
    chat: &str,
    lo: i64,
    hi: i64,
) -> R<std::collections::HashMap<String, Vec<MentionView>>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = Text)]
        token: String,
        #[diesel(sql_type = Text)]
        jid: String,
        #[diesel(sql_type = Nullable<Text>)]
        name: Option<String>,
        #[diesel(sql_type = Integer)]
        me: i32,
    }
    let rows: Vec<Row> = diesel::sql_query(format!(
        "SELECT mm.id, mm.token, mm.jid, {NAME_SQL} AS name,
                EXISTS (SELECT 1 FROM group_members gm WHERE gm.grp = mm.chat AND gm.jid = mm.jid AND gm.me = 1) AS me
         FROM message_mentions mm LEFT JOIN contacts ct ON ct.jid = mm.jid
         WHERE mm.chat = ?1 AND mm.id IN (SELECT id FROM messages WHERE chat = ?1 AND ts BETWEEN ?2 AND ?3)
         ORDER BY mm.token"
    ))
    .bind::<Text, _>(chat)
    .bind::<BigInt, _>(lo)
    .bind::<BigInt, _>(hi)
    .load(c)?;
    let mut out: std::collections::HashMap<String, Vec<MentionView>> = Default::default();
    for r in rows {
        // "@todos" inclui esta conta: destaque forte e aviso mesmo com o grupo silenciado.
        let all = r.jid == ponte_core_domain::chat::MENTION_ALL;
        let me = all || r.me == 1;
        out.entry(r.id).or_default().push(MentionView {
            token: r.token,
            name: if all {
                ponte_core_domain::lang::pick("todos", "everyone").into()
            } else if me {
                ponte_core_domain::lang::pick("Você", "You").into()
            } else {
                display_name(&r.jid, r.name)
            },
            me,
        });
    }
    Ok(out)
}

/// Nome de uma pessoa como a interface mostra (agenda, nome que ela definiu ou o número com "+").
pub fn person_name(c: &mut SqliteConnection, jid: &str) -> String {
    contact_name(c, jid)
}

fn contact_name(c: &mut SqliteConnection, jid: &str) -> String {
    #[derive(QueryableByName)]
    struct N {
        #[diesel(sql_type = Nullable<Text>)]
        name: Option<String>,
    }
    let n: Option<N> = diesel::sql_query(format!(
        "SELECT {NAME_SQL} AS name FROM contacts ct WHERE ct.jid = ?"
    ))
    .bind::<Text, _>(jid)
    .get_result(c)
    .optional()
    .ok()
    .flatten();
    display_name(jid, n.and_then(|n| n.name))
}

/// Recibo de um participante, para a tela "Dados da mensagem".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ReceiptView {
    pub jid: String,
    pub name: String,
    /// `None`: ainda não recebeu.
    pub status: Option<MessageStatus>,
}

/// Quem recebeu e quem leu uma mensagem desta conta num grupo: os participantes atuais (menos esta conta) e,
/// ao fim, quem saiu depois de receber.
pub fn group_receipts(c: &mut SqliteConnection, chat: &str, id: &str) -> R<Vec<ReceiptView>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        jid: String,
        #[diesel(sql_type = Nullable<Text>)]
        name: Option<String>,
        #[diesel(sql_type = Nullable<BigInt>)]
        status: Option<i64>,
    }
    let rows: Vec<Row> = diesel::sql_query(format!(
        "SELECT gm.jid, {NAME_SQL} AS name, gr.status FROM group_members gm
           LEFT JOIN group_receipts gr ON gr.chat = gm.grp AND gr.id = ?2 AND gr.participant = gm.jid
           LEFT JOIN contacts ct ON ct.jid = gm.jid
          WHERE gm.grp = ?1 AND gm.me = 0
         UNION ALL
         SELECT gr.participant, {NAME_SQL} AS name, gr.status FROM group_receipts gr
           LEFT JOIN contacts ct ON ct.jid = gr.participant
          WHERE gr.chat = ?1 AND gr.id = ?2
            AND NOT EXISTS (SELECT 1 FROM group_members gm WHERE gm.grp = ?1 AND gm.jid = gr.participant)"
    ))
    .bind::<Text, _>(chat)
    .bind::<Text, _>(id)
    .load(c)?;
    let mut out: Vec<ReceiptView> = rows
        .into_iter()
        .map(|r| ReceiptView {
            name: display_name(&r.jid, r.name),
            status: r.status.and_then(MessageStatus::from_rank),
            jid: r.jid,
        })
        .collect();
    out.sort_by(|a, b| {
        b.status
            .map(MessageStatus::rank)
            .cmp(&a.status.map(MessageStatus::rank))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(out)
}

/// Participantes para sugerir depois do "@" no compositor (sem esta conta).
pub fn mention_candidates(c: &mut SqliteConnection, grp: &str) -> R<Vec<MemberView>> {
    let mut v: Vec<MemberView> = members(c, grp)?
        .into_iter()
        .filter(|m| m.me == 0)
        .map(|m| MemberView {
            phone: phone_of(&m.jid),
            name: display_name(&m.jid, m.name),
            role: GroupRole::parse(&m.role),
            me: false,
            jid: m.jid,
        })
        .collect();
    v.sort_by_key(|m| m.name.to_lowercase());
    Ok(v)
}

/// Grupos em que esta conta é administradora (para vincular a uma comunidade, G03): (JID, nome).
pub fn admin_groups(c: &mut SqliteConnection) -> R<Vec<(String, String)>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        jid: String,
        #[diesel(sql_type = Nullable<Text>)]
        subject: Option<String>,
    }
    let rows: Vec<Row> = fixed(
        "SELECT g.jid, g.subject FROM groups g JOIN group_members gm ON gm.grp = g.jid AND gm.me = 1
         WHERE gm.role IN ('admin', 'superadmin') ORDER BY g.subject",
    )
    .load(c)?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.subject.unwrap_or_else(|| {
                    ponte_core_domain::lang::pick("Grupo sem nome", "Unnamed group").into()
                }),
                r.jid,
            )
        })
        .map(|(n, j)| (j, n))
        .collect())
}

/// Menções a esta conta (ou "@todos") entre as `last_incoming` mensagens recebidas mais novas da conversa, da mais
/// antiga para a mais nova (0.1.14: o botão "@" pula de uma em uma). Devolve (id, horário).
pub fn unread_mentions(
    c: &mut SqliteConnection,
    chat: &str,
    last_incoming: i64,
) -> R<Vec<(String, i64)>> {
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = BigInt)]
        ts: i64,
    }
    if last_incoming <= 0 {
        return Ok(vec![]);
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT m.id, m.ts FROM messages m
         WHERE m.chat = ?1 AND m.from_me = 0
           AND m.ts >= (SELECT MIN(ts) FROM (SELECT ts FROM messages WHERE chat = ?1 AND from_me = 0
                                             ORDER BY ts DESC LIMIT ?2))
           AND EXISTS (SELECT 1 FROM message_mentions mm WHERE mm.chat = m.chat AND mm.id = m.id
                       AND (mm.jid = ?3 OR EXISTS (SELECT 1 FROM group_members gm
                                                   WHERE gm.grp = mm.chat AND gm.jid = mm.jid AND gm.me = 1)))
         ORDER BY m.ts, m.id",
    )
    .bind::<Text, _>(chat)
    .bind::<BigInt, _>(last_incoming.min(5000))
    .bind::<Text, _>(ponte_core_domain::chat::MENTION_ALL)
    .load(c)?;
    Ok(rows.into_iter().map(|r| (r.id, r.ts)).collect())
}
