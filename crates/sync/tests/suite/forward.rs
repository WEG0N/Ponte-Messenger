//! Encaminhar (Fase 6e): cópia pendente na conversa de destino, com rótulo, texto atual e a mídia já no servidor.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, MessageStatus, SyncFact};
use ponte_sync::{
    FORWARDED_MANY, apply, due_outbox, enqueue_forward, forward_score, is_forwarded, messages,
};

const A: &str = "5511900000001@s.whatsapp.net";
const B: &str = "5511900000002@s.whatsapp.net";

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

#[test]
fn forward_copies_current_text_with_label() {
    let mut c = db();
    apply(
        &mut c,
        &[
            SyncFact::Message(MessageRecord {
                chat: A.into(),
                id: "1".into(),
                sender: None,
                from_me: false,
                ts_ms: 1,
                kind: MessageKind::Text,
                text: Some("original".into()),
                quoted: None,
            }),
            SyncFact::Edited {
                chat: A.into(),
                id: "1".into(),
                text: "editada".into(),
                at_ms: 2,
            },
        ],
    )
    .unwrap();
    enqueue_forward(&mut c, B, "F1", A, "1", 10)
        .unwrap()
        .unwrap();
    let m = messages(&mut c, B, None, 10).unwrap().pop().unwrap();
    assert!(m.from_me && m.forwarded);
    assert_eq!(m.body.as_deref(), Some("editada"));
    assert_eq!(m.status, Some(MessageStatus::Pending));
    assert!(is_forwarded(&mut c, B, "F1").unwrap());
    assert_eq!(due_outbox(&mut c, 10, 10).unwrap().len(), 1);

    // Apagada para todos não pode ser encaminhada.
    apply(
        &mut c,
        &[SyncFact::Revoked {
            chat: A.into(),
            id: "1".into(),
            at_ms: 20,
        }],
    )
    .unwrap();
    assert!(
        enqueue_forward(&mut c, B, "F2", A, "1", 30)
            .unwrap()
            .is_err()
    );
}

#[test]
fn chat_summary_returns_the_requested_chat() {
    let mut c = db();
    for (chat, id) in [(A, "1"), (B, "2")] {
        apply(
            &mut c,
            &[SyncFact::Message(MessageRecord {
                chat: chat.into(),
                id: id.into(),
                sender: None,
                from_me: false,
                ts_ms: 1,
                kind: MessageKind::Text,
                text: Some("oi".into()),
                quoted: None,
            })],
        )
        .unwrap();
    }
    // Regressão: o filtro por conversa precisa valer mesmo com o OR do filtro de visibilidade.
    assert_eq!(ponte_sync::chat_summary(&mut c, B).unwrap().unwrap().jid, B);
    assert_eq!(ponte_sync::chat_summary(&mut c, A).unwrap().unwrap().jid, A);
    assert!(
        ponte_sync::chat_summary(&mut c, "5511900000009@s.whatsapp.net")
            .unwrap()
            .is_none()
    );
}

/// C05: a contagem de encaminhamentos sobe a cada reencaminhamento; com 5 ou mais, "Encaminhada com frequência".
#[test]
fn forward_score_grows_and_marks_frequently_forwarded() {
    let mut c = db();
    apply(
        &mut c,
        &[
            SyncFact::Message(MessageRecord {
                chat: A.into(),
                id: "R".into(),
                sender: None,
                from_me: false,
                ts_ms: 1,
                kind: MessageKind::Text,
                text: Some("corrente".into()),
                quoted: None,
            }),
            SyncFact::Forwarded {
                chat: A.into(),
                id: "R".into(),
                score: 4,
            },
            // O mesmo fato de novo, com contagem menor (histórico): não desce.
            SyncFact::Forwarded {
                chat: A.into(),
                id: "R".into(),
                score: 2,
            },
        ],
    )
    .unwrap();
    assert_eq!(forward_score(&mut c, A, "R").unwrap(), Some(4));
    let m = messages(&mut c, A, None, 10).unwrap().pop().unwrap();
    assert!(m.forwarded && !m.forwarded_many);

    enqueue_forward(&mut c, B, "F", A, "R", 10)
        .unwrap()
        .unwrap();
    assert_eq!(forward_score(&mut c, B, "F").unwrap(), Some(FORWARDED_MANY));
    let m = messages(&mut c, B, None, 10).unwrap().pop().unwrap();
    assert!(m.forwarded && m.forwarded_many);

    // Uma mensagem comum encaminhada conta 1.
    assert_eq!(forward_score(&mut c, A, "nada").unwrap(), None);
}
