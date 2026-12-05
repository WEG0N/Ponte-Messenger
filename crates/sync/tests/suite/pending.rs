//! Mensagem que ainda não foi decifrada (Fase 14b, C20): "Aguardando esta mensagem" até a de verdade chegar com
//! o mesmo id. A ordem de chegada não muda o resultado.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, SyncFact};
use ponte_sync::{ChatFilter, apply, list_chats, messages};

const ANA: &str = "5511900000001@s.whatsapp.net";

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

fn msg(kind: MessageKind, text: Option<&str>) -> SyncFact {
    SyncFact::Message(MessageRecord {
        chat: ANA.into(),
        id: "P1".into(),
        sender: None,
        from_me: false,
        ts_ms: 1_000,
        kind,
        text: text.map(str::to_owned),
        quoted: None,
    })
}

#[test]
fn pending_is_replaced_by_the_real_message_in_any_order() {
    let pending = msg(MessageKind::Pending, None);
    let real = msg(MessageKind::Text, Some("oi"));
    for order in [
        [pending.clone(), real.clone()],
        [real.clone(), pending.clone()],
    ] {
        let mut c = db();
        for f in &order {
            apply(&mut c, std::slice::from_ref(f)).unwrap();
        }
        let ms = messages(&mut c, ANA, None, 10).unwrap();
        assert_eq!(ms.len(), 1);
        assert_eq!(ms[0].kind, MessageKind::Text);
        assert_eq!(ms[0].body.as_deref(), Some("oi"));
        let l = list_chats(&mut c, ChatFilter::All, None).unwrap();
        let last = l.chats[0].last_message.clone().unwrap();
        assert_eq!(
            last.kind,
            MessageKind::Text,
            "a prévia da lista também é trocada"
        );
        assert_eq!(last.preview.as_deref(), Some("oi"));
    }
}

#[test]
fn pending_alone_shows_the_waiting_text() {
    let mut c = db();
    apply(&mut c, &[msg(MessageKind::Pending, None)]).unwrap();
    let m = messages(&mut c, ANA, None, 10).unwrap().remove(0);
    assert_eq!(m.kind, MessageKind::Pending);
    assert!(m.body.is_none());
    assert_eq!(
        m.placeholder.as_deref(),
        Some("Aguardando esta mensagem. Isso pode levar algum tempo.")
    );
}
