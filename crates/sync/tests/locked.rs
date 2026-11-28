//! Conversas trancadas (Fase 14b, B10): saem das listas, das contagens e da busca; só a pasta delas as mostra.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, SyncFact};
use ponte_sync::{ChatFilter, apply, list_chats, search_messages};

const A: &str = "5511900000001@s.whatsapp.net";
const B: &str = "5511900000002@s.whatsapp.net";

fn msg(chat: &str, id: &str, text: &str) -> SyncFact {
    SyncFact::Message(MessageRecord {
        quoted: None,
        chat: chat.into(),
        id: id.into(),
        sender: None,
        from_me: false,
        ts_ms: 10,
        kind: MessageKind::Text,
        text: Some(text.into()),
    })
}

#[test]
fn locked_chats_are_hidden_everywhere_else() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    apply(
        &mut c,
        &[
            msg(A, "1", "segredo de família"),
            msg(B, "2", "segredo do trabalho"),
            SyncFact::ChatLocked {
                chat: A.into(),
                locked: true,
                at_ms: 20,
            },
        ],
    )
    .unwrap();
    let all = list_chats(&mut c, ChatFilter::All, None).unwrap();
    assert_eq!(all.chats.len(), 1);
    assert_eq!(all.chats[0].jid, B);
    assert_eq!(all.unread_chats, 1, "a trancada não conta nas não lidas");
    assert_eq!(all.locked_count, 1);
    let locked = list_chats(&mut c, ChatFilter::Locked, None).unwrap();
    assert_eq!(locked.chats.len(), 1);
    assert!(locked.chats[0].locked);
    let hits = search_messages(&mut c, "segredo", None, 10).unwrap();
    assert_eq!(hits.len(), 1, "a busca não mostra a trancada");
    assert_eq!(hits[0].chat, B);
    // Destrancada depois: volta.
    apply(
        &mut c,
        &[SyncFact::ChatLocked {
            chat: A.into(),
            locked: false,
            at_ms: 30,
        }],
    )
    .unwrap();
    assert_eq!(
        list_chats(&mut c, ChatFilter::All, None)
            .unwrap()
            .chats
            .len(),
        2
    );
}
