//! Comunidade na lista de conversas (Fase 14b, G01): o grupo mostra o nome da comunidade de que faz parte.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::SyncFact;
use ponte_sync::{ChatFilter, apply, list_chats};

const G: &str = "120363000000000001@g.us";
const COM: &str = "120363000000000099@g.us";

#[test]
fn group_shows_its_community() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    let community = |c: &mut SqliteConnection| {
        list_chats(c, ChatFilter::All, None).unwrap().chats[0]
            .community
            .clone()
    };
    apply(
        &mut c,
        &[SyncFact::ChatSeen {
            chat: G.into(),
            name: Some("Vizinhos".into()),
            at_ms: 1,
        }],
    )
    .unwrap();
    assert_eq!(community(&mut c), None);
    // O vínculo pode chegar antes do nome da comunidade.
    apply(
        &mut c,
        &[SyncFact::GroupParent {
            chat: G.into(),
            parent: Some(COM.into()),
            at_ms: 5,
        }],
    )
    .unwrap();
    assert_eq!(community(&mut c), None);
    apply(
        &mut c,
        &[SyncFact::CommunityName {
            jid: COM.into(),
            name: "Bairro".into(),
            at_ms: 6,
        }],
    )
    .unwrap();
    assert_eq!(community(&mut c).as_deref(), Some("Bairro"));
    // Desvinculado depois: some.
    apply(
        &mut c,
        &[SyncFact::GroupParent {
            chat: G.into(),
            parent: None,
            at_ms: 7,
        }],
    )
    .unwrap();
    assert_eq!(community(&mut c), None);
}
