//! Encaminhar (Fase 6e): cópia pendente na conversa de destino, com rótulo, texto atual e a mídia já no servidor.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, MessageStatus, SyncFact};
use ponte_sync::{apply, due_outbox, enqueue_forward, is_forwarded, messages};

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
