//! Busca nas mensagens (Fase 5c): o índice acompanha edição, apagada e limpeza; ignora acentos.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, SyncFact};
use ponte_sync::{apply, fts_query, search_messages};

const A: &str = "5511900000001@s.whatsapp.net";
const B: &str = "5511900000002@s.whatsapp.net";

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

fn msg(chat: &str, id: &str, ts: i64, text: &str) -> SyncFact {
    SyncFact::Message(MessageRecord {
        chat: chat.into(),
        id: id.into(),
        sender: None,
        from_me: false,
        ts_ms: ts,
        kind: MessageKind::Text,
        text: Some(text.into()),
        quoted: None,
    })
}

fn ids(c: &mut SqliteConnection, q: &str, chat: Option<&str>) -> Vec<String> {
    search_messages(c, q, chat, 50)
        .unwrap()
        .into_iter()
        .map(|h| h.id)
        .collect()
}

#[test]
fn finds_by_prefix_without_accents_newest_first() {
    let mut c = db();
    apply(
        &mut c,
        &[
            msg(A, "1", 1, "Reunião amanhã às 10h"),
            msg(B, "2", 2, "a reuniao foi adiada"),
            msg(A, "3", 3, "outra coisa"),
        ],
    )
    .unwrap();
    assert_eq!(ids(&mut c, "reuni", None), ["2", "1"]);
    assert_eq!(ids(&mut c, "reuniao amanha", None), ["1"]);
    assert_eq!(
        ids(&mut c, "reuni", Some(A)),
        ["1"],
        "busca numa conversa só"
    );
    let hit = &search_messages(&mut c, "adiada", None, 5).unwrap()[0];
    assert!(hit.snippet.contains('\u{1}') && hit.snippet.contains('\u{2}'));
    assert_eq!(hit.chat_title, "+5511900000002");
}

#[test]
fn index_follows_edit_revoke_delete_and_clear() {
    let mut c = db();
    apply(
        &mut c,
        &[
            msg(A, "1", 1, "texto antigo"),
            msg(A, "2", 2, "segredo apagado"),
            msg(A, "3", 3, "só para mim"),
            msg(B, "4", 4, "limpar esta conversa"),
        ],
    )
    .unwrap();
    apply(
        &mut c,
        &[
            SyncFact::Edited {
                chat: A.into(),
                id: "1".into(),
                text: "texto novo".into(),
                at_ms: 5,
            },
            SyncFact::Revoked {
                chat: A.into(),
                id: "2".into(),
                at_ms: 5,
            },
            SyncFact::DeletedForMe {
                chat: A.into(),
                id: "3".into(),
                at_ms: 5,
            },
            SyncFact::ChatCleared {
                chat: B.into(),
                at_ms: 10,
            },
        ],
    )
    .unwrap();
    assert!(ids(&mut c, "antigo", None).is_empty());
    assert_eq!(ids(&mut c, "novo", None), ["1"]);
    assert!(
        ids(&mut c, "segredo", None).is_empty(),
        "apagada para todos sai do índice"
    );
    assert!(ids(&mut c, "para mim", None).is_empty());
    assert!(ids(&mut c, "limpar", None).is_empty());
}

#[test]
fn query_is_sanitized() {
    assert_eq!(fts_query("a"), None);
    assert_eq!(
        fts_query("  olá  mundo "),
        Some("\"olá\"* \"mundo\"*".into())
    );
    assert_eq!(fts_query("\"x\" OR (y*)"), Some("\"OR\"*".into()));
}
