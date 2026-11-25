//! Fila de saída, estado de entrega e rascunhos (Fase 5).

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, MessageStatus, SyncFact};
use ponte_sync::{
    ChatFilter, apply, draft, due_outbox, enqueue_text, list_chats, messages, next_outbox_at,
    outbox_give_up, outbox_reschedule, retry_send, set_draft, unread_incoming,
};

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

const A: &str = "5511900000001@s.whatsapp.net";

fn status(chat: &str, id: &str, status: MessageStatus) -> SyncFact {
    SyncFact::Status {
        chat: chat.into(),
        id: id.into(),
        status,
    }
}

fn shown(c: &mut SqliteConnection, id: &str) -> (Option<MessageStatus>, bool) {
    let m = messages(c, A, None, 50)
        .unwrap()
        .into_iter()
        .find(|m| m.id == id)
        .unwrap();
    (m.status, m.failed)
}

#[test]
fn enqueued_message_is_pending_until_server_confirms() {
    let mut c = db();
    enqueue_text(&mut c, A, "ID1", "olá", None, 1_000).unwrap();
    assert_eq!(shown(&mut c, "ID1"), (Some(MessageStatus::Pending), false));
    let due = due_outbox(&mut c, 1_000, 10).unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].body, "olá");

    // Tentativa feita, aguardando confirmação: não vence antes do prazo.
    outbox_reschedule(&mut c, A, "ID1", 1, 31_000).unwrap();
    assert!(due_outbox(&mut c, 2_000, 10).unwrap().is_empty());
    assert_eq!(next_outbox_at(&mut c).unwrap(), Some(31_000));

    // Servidor confirmou: sai da fila e aparece ✓.
    apply(&mut c, &[status(A, "ID1", MessageStatus::Sent)]).unwrap();
    assert!(due_outbox(&mut c, i64::MAX, 10).unwrap().is_empty());
    assert_eq!(shown(&mut c, "ID1"), (Some(MessageStatus::Sent), false));

    // Recibos fora de ordem nunca rebaixam.
    apply(
        &mut c,
        &[
            status(A, "ID1", MessageStatus::Read),
            status(A, "ID1", MessageStatus::Delivered),
            status(A, "ID1", MessageStatus::Pending),
        ],
    )
    .unwrap();
    assert_eq!(shown(&mut c, "ID1"), (Some(MessageStatus::Read), false));
    let last = list_chats(&mut c, ChatFilter::All, None).unwrap().chats[0]
        .last_message
        .clone()
        .unwrap();
    assert_eq!(last.status, Some(MessageStatus::Read));
}

#[test]
fn receipt_before_message_is_kept() {
    let mut c = db();
    apply(&mut c, &[status(A, "X", MessageStatus::Delivered)]).unwrap();
    apply(
        &mut c,
        &[SyncFact::Message(MessageRecord {
            quoted: None,
            chat: A.into(),
            id: "X".into(),
            sender: None,
            from_me: true,
            ts_ms: 5,
            kind: MessageKind::Text,
            text: Some("de outro aparelho".into()),
        })],
    )
    .unwrap();
    assert_eq!(shown(&mut c, "X"), (Some(MessageStatus::Delivered), false));
}

#[test]
fn give_up_shows_failed_and_retry_requeues_with_same_id() {
    let mut c = db();
    enqueue_text(&mut c, A, "ID2", "oi", None, 1_000).unwrap();
    outbox_give_up(&mut c, A, "ID2", 2_000).unwrap();
    assert!(due_outbox(&mut c, i64::MAX, 10).unwrap().is_empty());
    assert_eq!(shown(&mut c, "ID2"), (Some(MessageStatus::Pending), true));

    assert!(retry_send(&mut c, A, "ID2", 3_000).unwrap());
    assert_eq!(shown(&mut c, "ID2"), (Some(MessageStatus::Pending), false));
    let due = due_outbox(&mut c, 3_000, 10).unwrap();
    assert_eq!(due.len(), 1);
    assert_eq!(
        due[0].id, "ID2",
        "reenvio usa o mesmo id: o destinatário descarta duplicatas"
    );

    // Já enviada: não volta para a fila.
    apply(&mut c, &[status(A, "ID2", MessageStatus::Sent)]).unwrap();
    assert!(!retry_send(&mut c, A, "ID2", 4_000).unwrap());
}

#[test]
fn deleted_message_leaves_the_queue() {
    let mut c = db();
    enqueue_text(&mut c, A, "ID3", "apagar", None, 1_000).unwrap();
    apply(
        &mut c,
        &[SyncFact::ChatCleared {
            chat: A.into(),
            at_ms: 1_000,
        }],
    )
    .unwrap();
    assert!(due_outbox(&mut c, i64::MAX, 10).unwrap().is_empty());
}

#[test]
fn unread_incoming_lists_received_after_last_read() {
    let mut c = db();
    let m = |id: &str, from_me: bool, ts: i64| {
        SyncFact::Message(MessageRecord {
            quoted: None,
            chat: A.into(),
            id: id.into(),
            sender: None,
            from_me,
            ts_ms: ts,
            kind: MessageKind::Text,
            text: Some("t".into()),
        })
    };
    apply(
        &mut c,
        &[
            m("1", false, 10),
            m("2", true, 11),
            m("3", false, 12),
            SyncFact::MarkedRead {
                chat: A.into(),
                read: true,
                at_ms: 10,
            },
        ],
    )
    .unwrap();
    let ids: Vec<_> = unread_incoming(&mut c, A)
        .unwrap()
        .into_iter()
        .map(|u| u.id)
        .collect();
    assert_eq!(ids, ["3"]);
}

#[test]
fn drafts_persist_and_empty_clears() {
    let mut c = db();
    assert_eq!(draft(&mut c, A).unwrap(), None);
    set_draft(&mut c, A, "meio escrito", 1).unwrap();
    assert_eq!(draft(&mut c, A).unwrap().as_deref(), Some("meio escrito"));
    set_draft(&mut c, A, "  ", 2).unwrap();
    assert_eq!(draft(&mut c, A).unwrap(), None);
}
