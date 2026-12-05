//! Mensagem para você mesmo (Fase 14b, B12): a conversa com o próprio número aparece como "Você (mensagem para
//! você)", não com o nome do perfil.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, SyncFact};
use ponte_sync::{ChatFilter, apply, list_chats, set_account_setting};

const ME: &str = "5511999990000@s.whatsapp.net";

#[test]
fn own_chat_is_labelled() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    apply(
        &mut c,
        &[
            SyncFact::PushName {
                jid: ME.into(),
                name: "João".into(),
                at_ms: 1,
            },
            SyncFact::Message(MessageRecord {
                chat: ME.into(),
                id: "N1".into(),
                sender: None,
                from_me: true,
                ts_ms: 5,
                kind: MessageKind::Text,
                text: Some("comprar pão".into()),
                quoted: None,
            }),
        ],
    )
    .unwrap();
    let title = |c: &mut SqliteConnection| {
        list_chats(c, ChatFilter::All, None).unwrap().chats[0]
            .title
            .clone()
    };
    assert_eq!(title(&mut c), "João");
    set_account_setting(&mut c, "own_jid", ME).unwrap();
    assert_eq!(title(&mut c), "Você (mensagem para você)");

    // Com a interface em inglês, o título e os marcadores montados aqui saem em inglês (L07). Este arquivo de
    // teste tem um teste só: trocar o idioma, que vale para o processo inteiro, não atrapalha os outros.
    apply(
        &mut c,
        &[SyncFact::Message(MessageRecord {
            chat: ME.into(),
            id: "N2".into(),
            sender: None,
            from_me: true,
            ts_ms: 6,
            kind: MessageKind::Image,
            text: None,
            quoted: None,
        })],
    )
    .unwrap();
    let preview = |c: &mut SqliteConnection| {
        list_chats(c, ChatFilter::All, None).unwrap().chats[0]
            .last_message
            .as_ref()
            .unwrap()
            .preview
            .clone()
    };
    assert_eq!(preview(&mut c).as_deref(), Some("Foto"));
    ponte_core_domain::lang::set_english(true);
    assert_eq!(title(&mut c), "You (message yourself)");
    assert_eq!(preview(&mut c).as_deref(), Some("Photo"));
    ponte_core_domain::lang::set_english(false);
}
