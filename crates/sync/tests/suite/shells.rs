//! Conversas sem nenhuma mensagem que vêm no histórico do celular (cascas): não aparecem na lista, como no app
//! oficial. Grupos, fixadas e com rascunho continuam; abrir uma casca pelo número continua funcionando.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, SyncFact};
use ponte_sync::{ChatFilter, apply, chat_summary, list_chats, set_draft};

const ANA: &str = "5511900000001@s.whatsapp.net";
const BIA: &str = "5511900000002@s.whatsapp.net";
const CAIO: &str = "5511900000003@s.whatsapp.net";
const DANI: &str = "5511900000004@s.whatsapp.net";
const GRUPO: &str = "120363000000000001@g.us";

fn seen(chat: &str) -> SyncFact {
    SyncFact::ChatSeen {
        chat: chat.into(),
        name: None,
        at_ms: 10,
    }
}

#[test]
fn empty_history_chats_stay_out_of_the_list() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    apply(
        &mut c,
        &[
            seen(ANA),
            seen(BIA),
            seen(CAIO),
            seen(DANI),
            seen(GRUPO),
            SyncFact::Message(MessageRecord {
                chat: ANA.into(),
                id: "M1".into(),
                sender: None,
                from_me: false,
                ts_ms: 20,
                kind: MessageKind::Text,
                text: Some("oi".into()),
                quoted: None,
            }),
            SyncFact::Pinned {
                chat: CAIO.into(),
                pinned: true,
                at_ms: 30,
            },
        ],
    )
    .unwrap();
    set_draft(&mut c, DANI, "rascunho", 40).unwrap();
    let l = list_chats(&mut c, ChatFilter::All, None).unwrap();
    let mut jids: Vec<&str> = l.chats.iter().map(|s| s.jid.as_str()).collect();
    jids.sort_unstable();
    assert_eq!(
        jids,
        vec![GRUPO, ANA, CAIO, DANI],
        "a casca da Bia fica de fora"
    );
    assert_eq!(l.total, 4);
    // Abrir pelo número (Nova conversa) ainda acha a conversa vazia.
    assert!(chat_summary(&mut c, BIA).unwrap().is_some());
}
