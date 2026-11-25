//! Materializador da sincronização (Fase 4).
//!
//! Aplica [`SyncFact`]s no `app.db` com a regra **o mais recente vence**, campo a campo, com desempate
//! determinístico quando dois fatos têm o mesmo carimbo. Por isso o estado final não depende da ordem de chegada
//! nem de repetições — propriedade verificada pelos testes de propriedade (`tests/convergence.rs`).
//!
//! Também responde às consultas da interface: lista de conversas, mensagens de uma conversa e contatos.

use diesel::connection::SimpleConnection;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Nullable, Text};
use ponte_core_domain::chat::{ChatKind, MessageKind, MessageRecord, Mute, SyncFact};
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("erro do banco: {0}")]
    Db(#[from] diesel::result::Error),
}

type R<T> = Result<T, SyncError>;

fn kind_of(jid: &str) -> ChatKind {
    ChatKind::from_server(jid.split_once('@').map(|(_, s)| s).unwrap_or(""))
}

fn ensure_chat(c: &mut SqliteConnection, jid: &str) -> R<()> {
    diesel::sql_query("INSERT OR IGNORE INTO chats (jid, kind) VALUES (?, ?)")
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

fn apply_one(c: &mut SqliteConnection, f: &SyncFact) -> R<()> {
    match f {
        SyncFact::ChatSeen { chat, name, at_ms } => {
            ensure_chat(c, chat)?;
            diesel::sql_query("UPDATE chats SET seen_at = MAX(seen_at, ?) WHERE jid = ?")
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
                diesel::sql_query(
                    "UPDATE chats SET read_through = MAX(read_through, ?) WHERE jid = ?",
                )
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
            // Privacidade: o que foi apagado sai do disco, não só da tela.
            diesel::sql_query("DELETE FROM messages WHERE chat = ? AND ts <= ?")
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
            diesel::sql_query("INSERT OR IGNORE INTO contacts (jid) VALUES (?)")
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
            diesel::sql_query("INSERT OR IGNORE INTO contacts (jid) VALUES (?)")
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
    // Mensagens anteriores a um "apagar"/"limpar" já aplicado não entram (mesmo resultado em qualquer ordem).
    diesel::sql_query(
        "INSERT OR IGNORE INTO messages (chat, id, from_me, sender, ts, kind, body) \
         SELECT ?, ?, ?, ?, ?, ?, ? FROM chats WHERE jid = ? AND ? > MAX(deleted_at, cleared_at)",
    )
    .bind::<Text, _>(&m.chat)
    .bind::<Text, _>(&m.id)
    .bind::<Integer, _>(i32::from(m.from_me))
    .bind::<Nullable<Text>, _>(m.sender.as_deref())
    .bind::<BigInt, _>(m.ts_ms)
    .bind::<Text, _>(m.kind.as_str())
    .bind::<Nullable<Text>, _>(m.text.as_deref())
    .bind::<Text, _>(&m.chat)
    .bind::<BigInt, _>(m.ts_ms)
    .execute(c)?;
    // Última mensagem: a maior (ts, id, from_me) vence, em qualquer ordem de chegada. Mesma condição de
    // aceitação da inserção acima, para nunca apontar para uma mensagem que não entrou.
    diesel::sql_query(
        "UPDATE chats SET last_ts = ?, last_id = ?, last_from_me = ?, last_kind = ?, last_body = ? \
         WHERE jid = ? AND ? > MAX(deleted_at, cleared_at) \
           AND (last_ts IS NULL OR (?, ?, ?) > (last_ts, last_id, last_from_me))",
    )
    .bind::<BigInt, _>(m.ts_ms)
    .bind::<Text, _>(&m.id)
    .bind::<Integer, _>(i32::from(m.from_me))
    .bind::<Text, _>(m.kind.as_str())
    .bind::<Nullable<Text>, _>(m.text.as_deref())
    .bind::<Text, _>(&m.chat)
    .bind::<BigInt, _>(m.ts_ms)
    .bind::<BigInt, _>(m.ts_ms)
    .bind::<Text, _>(&m.id)
    .bind::<Integer, _>(i32::from(m.from_me))
    .execute(c)?;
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
    c.transaction(|c| {
        for f in facts {
            apply_one(c, f)?;
        }
        Ok::<_, SyncError>(())
    })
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
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LastMessage {
    pub from_me: bool,
    pub kind: MessageKind,
    pub preview: Option<String>,
    pub ts_ms: f64,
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
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChatList {
    pub chats: Vec<ChatSummary>,
    pub archived_count: u32,
    pub unread_chats: u32,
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
}

const CHAT_SELECT: &str = "\
SELECT c.jid, c.kind,
       COALESCE(c.name, ct.full_name, ct.first_name, ct.push_name) AS title,
       c.seen_at, c.pinned, c.pinned_at, c.archived, c.muted_until, c.marked_unread, c.read_through,
       c.unread_hint, c.unread_hint_at,
       -- Só conta quando a última mensagem é posterior à última leitura (caso raro numa lista grande).
       CASE WHEN c.last_ts > MAX(c.read_through, c.unread_hint_at)
            THEN (SELECT COUNT(*) FROM messages m WHERE m.chat = c.jid AND m.from_me = 0
                    AND m.ts > MAX(c.read_through, c.unread_hint_at))
            ELSE 0 END AS unread_live,
       c.last_ts, c.last_kind, c.last_body, c.last_from_me
FROM chats c LEFT JOIN contacts ct ON ct.jid = c.jid
WHERE c.deleted_at = 0 OR c.seen_at > c.deleted_at OR c.last_ts IS NOT NULL";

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
        (ChatKind::Group, _) => "Grupo sem nome".into(),
        (ChatKind::Newsletter, _) => "Canal".into(),
        _ => "Contato sem nome".into(),
    }
}

fn preview(kind: MessageKind, body: Option<String>) -> Option<String> {
    let body = body.filter(|b| !b.trim().is_empty());
    match (kind, body) {
        (_, Some(b)) => Some(b.chars().take(140).collect()),
        (MessageKind::Image, None) => Some("Foto".into()),
        (MessageKind::Video, None) => Some("Vídeo".into()),
        (MessageKind::Audio, None) => Some("Áudio".into()),
        (MessageKind::VoiceNote, None) => Some("Mensagem de voz".into()),
        (MessageKind::Document, None) => Some("Documento".into()),
        (MessageKind::Sticker, None) => Some("Figurinha".into()),
        (MessageKind::Location, None) => Some("Localização".into()),
        (MessageKind::Contact, None) => Some("Contato".into()),
        (MessageKind::Poll, None) => Some("Enquete".into()),
        _ => None,
    }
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
        LastMessage {
            from_me: r.last_from_me == Some(1),
            kind: k,
            preview: preview(k, r.last_body),
            ts_ms: ts as f64,
        }
    });
    let s = ChatSummary {
        title: r
            .title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| fallback_title(&r.jid, kind)),
        kind,
        last_activity_ms: r.last_ts.unwrap_or(0).max(r.seen_at) as f64,
        last_message,
        unread: u32::try_from(unread.max(0)).unwrap_or(u32::MAX),
        marked_unread: r.marked_unread == 1,
        pinned: r.pinned == 1,
        archived: r.archived == 1,
        muted_until_ms: r.muted_until as f64,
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
    let rows: Vec<ChatRow> = diesel::sql_query(CHAT_SELECT).load(c)?;
    let mut all: Vec<(ChatSummary, i64)> = rows.into_iter().map(summary).collect();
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
        chats: all.into_iter().map(|(s, _)| s).collect(),
        archived_count,
        unread_chats,
    })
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
    pub body: Option<String>,
    /// Texto de reserva para mídia sem legenda ("Foto", "Mensagem de voz"…).
    pub placeholder: Option<String>,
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
}

/// Mensagens de uma conversa, da mais antiga para a mais nova; `before_ms` pagina para trás.
pub fn messages(
    c: &mut SqliteConnection,
    chat: &str,
    before_ms: Option<i64>,
    limit: u32,
) -> R<Vec<MessageView>> {
    let rows: Vec<MsgRow> = diesel::sql_query(
        "SELECT m.id, m.from_me, COALESCE(ct.full_name, ct.first_name, ct.push_name) AS sender_name, m.ts, m.kind, m.body \
         FROM messages m LEFT JOIN contacts ct ON ct.jid = m.sender \
         WHERE m.chat = ? AND m.ts < ? ORDER BY m.ts DESC, m.id DESC, m.from_me DESC LIMIT ?",
    )
    .bind::<Text, _>(chat)
    .bind::<BigInt, _>(before_ms.unwrap_or(i64::MAX))
    .bind::<BigInt, _>(i64::from(limit.min(500)))
    .load(c)?;
    let mut out: Vec<MessageView> = rows
        .into_iter()
        .map(|r| {
            let kind = MessageKind::parse(&r.kind);
            MessageView {
                placeholder: if r.body.is_none() {
                    preview(kind, None)
                } else {
                    None
                },
                id: r.id,
                from_me: r.from_me == 1,
                sender_name: r.sender_name,
                ts_ms: r.ts as f64,
                kind,
                body: r.body,
            }
        })
        .collect();
    out.reverse();
    Ok(out)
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
    let m: Vec<N> = diesel::sql_query("SELECT COUNT(*) AS n FROM messages").load(c)?;
    let ch: Vec<N> = diesel::sql_query("SELECT COUNT(*) AS n FROM chats").load(c)?;
    Ok((ch.first().map_or(0, |x| x.n), m.first().map_or(0, |x| x.n)))
}

/// Apaga todas as tabelas de conversa (usado só em testes).
#[doc(hidden)]
pub fn reset(c: &mut SqliteConnection) -> R<()> {
    c.batch_execute("DELETE FROM messages; DELETE FROM chats; DELETE FROM contacts;")?;
    Ok(())
}
