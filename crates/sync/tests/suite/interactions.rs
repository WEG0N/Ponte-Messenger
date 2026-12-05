//! Respostas, reações, edições, apagadas e favoritas (Fase 5b).

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, Quote, SyncFact};
use ponte_sync::{ChatFilter, MessageView, apply, list_chats, message_target, messages};

const A: &str = "5511900000001@s.whatsapp.net";

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

fn msg(id: &str, from_me: bool, ts: i64, text: &str) -> SyncFact {
    SyncFact::Message(MessageRecord {
        chat: A.into(),
        id: id.into(),
        sender: None,
        from_me,
        ts_ms: ts,
        kind: MessageKind::Text,
        text: Some(text.into()),
        quoted: None,
    })
}

fn view(c: &mut SqliteConnection, id: &str) -> MessageView {
    messages(c, A, None, 50)
        .unwrap()
        .into_iter()
        .find(|m| m.id == id)
        .unwrap()
}

fn react(reactor: &str, emoji: Option<&str>, at: i64) -> SyncFact {
    SyncFact::Reaction {
        chat: A.into(),
        target_id: "1".into(),
        reactor: reactor.into(),
        emoji: emoji.map(str::to_owned),
        at_ms: at,
    }
}

#[test]
fn reactions_group_by_emoji_and_latest_per_person_wins() {
    let mut c = db();
    apply(
        &mut c,
        &[
            react("me", Some("👍"), 5), // chegou antes da mensagem
            msg("1", false, 1, "oi"),
            react("b@s.whatsapp.net", Some("👍"), 6),
            react("c@s.whatsapp.net", Some("❤️"), 7),
            react("c@s.whatsapp.net", Some("😂"), 3), // atrasada: não vence a mais nova
        ],
    )
    .unwrap();
    let v = view(&mut c, "1");
    let thumbs = v.reactions.iter().find(|r| r.emoji == "👍").unwrap();
    assert_eq!((thumbs.count, thumbs.mine), (2, true));
    assert!(v.reactions.iter().any(|r| r.emoji == "❤️" && r.count == 1));
    assert!(!v.reactions.iter().any(|r| r.emoji == "😂"));

    // Quem reagiu: a desta conta primeiro, depois da mais nova para a mais antiga; a atrasada de C não aparece.
    let who: Vec<(String, String, bool)> = ponte_sync::reactors(&mut c, A, "1")
        .unwrap()
        .into_iter()
        .map(|r| (r.jid, r.emoji, r.mine))
        .collect();
    assert_eq!(
        who,
        [
            ("me".into(), "👍".into(), true),
            ("c@s.whatsapp.net".into(), "❤️".into(), false),
            ("b@s.whatsapp.net".into(), "👍".into(), false),
        ]
    );

    apply(&mut c, &[react("me", None, 9)]).unwrap(); // remover a minha
    let v = view(&mut c, "1");
    let thumbs = v.reactions.iter().find(|r| r.emoji == "👍").unwrap();
    assert_eq!((thumbs.count, thumbs.mine), (1, false));
}

#[test]
fn edit_replaces_text_in_view_and_list_preview() {
    let mut c = db();
    apply(
        &mut c,
        &[
            msg("1", true, 1, "orginal"),
            SyncFact::Edited {
                chat: A.into(),
                id: "1".into(),
                text: "original".into(),
                at_ms: 2,
            },
        ],
    )
    .unwrap();
    let v = view(&mut c, "1");
    assert_eq!(v.body.as_deref(), Some("original"));
    assert!(v.edited);
    let last = list_chats(&mut c, ChatFilter::All, None).unwrap().chats[0]
        .last_message
        .clone()
        .unwrap();
    assert_eq!(last.preview.as_deref(), Some("original"));
}

#[test]
fn revoke_removes_content_from_disk_even_if_it_arrives_first() {
    let mut c = db();
    apply(
        &mut c,
        &[
            SyncFact::Revoked {
                chat: A.into(),
                id: "1".into(),
                at_ms: 5,
            },
            msg("1", false, 1, "segredo"),
            react("me", Some("👍"), 6), // depois de apagada: descartada
        ],
    )
    .unwrap();
    let v = view(&mut c, "1");
    assert!(v.revoked);
    assert_eq!(v.body, None);
    assert_eq!(v.placeholder.as_deref(), Some("Mensagem apagada"));
    assert!(v.reactions.is_empty());
    let t = message_target(&mut c, A, "1").unwrap().unwrap();
    assert_eq!(t.body, None, "o texto não fica no disco");
    let last = list_chats(&mut c, ChatFilter::All, None).unwrap().chats[0]
        .last_message
        .clone()
        .unwrap();
    assert_eq!(last.preview.as_deref(), Some("Mensagem apagada"));
}

#[test]
fn deleted_for_me_never_comes_back() {
    let mut c = db();
    apply(
        &mut c,
        &[
            msg("1", false, 1, "primeira"),
            msg("2", false, 2, "segunda"),
            SyncFact::DeletedForMe {
                chat: A.into(),
                id: "2".into(),
                at_ms: 3,
            },
        ],
    )
    .unwrap();
    apply(&mut c, &[msg("2", false, 2, "segunda")]).unwrap(); // reenviada pelo histórico
    let ids: Vec<_> = messages(&mut c, A, None, 50)
        .unwrap()
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(ids, ["1"]);
    let last = list_chats(&mut c, ChatFilter::All, None).unwrap().chats[0]
        .last_message
        .clone()
        .unwrap();
    assert_eq!(last.preview.as_deref(), Some("primeira"));
}

#[test]
fn star_and_reply_are_shown() {
    let mut c = db();
    let mut reply = MessageRecord {
        chat: A.into(),
        id: "2".into(),
        sender: None,
        from_me: true,
        ts_ms: 2,
        kind: MessageKind::Text,
        text: Some("concordo".into()),
        quoted: None,
    };
    reply.quoted = Some(Quote {
        id: "1".into(),
        sender: None,
        from_me: false,
        preview: Some("vamos amanhã?".into()),
        status: false,
        remote: None,
    });
    apply(
        &mut c,
        &[
            msg("1", false, 1, "vamos amanhã?"),
            SyncFact::Message(reply),
            SyncFact::Starred {
                chat: A.into(),
                id: "1".into(),
                starred: true,
                at_ms: 3,
            },
        ],
    )
    .unwrap();
    assert!(view(&mut c, "1").starred);
    let q = view(&mut c, "2").quoted.unwrap();
    assert_eq!((q.id.as_str(), q.from_me), ("1", false));
    assert_eq!(q.preview.as_deref(), Some("vamos amanhã?"));
}
