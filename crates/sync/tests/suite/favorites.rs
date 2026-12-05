//! Favoritas (Fase 14b, B09): a lista inteira vem do celular; a mais recente vence; o filtro mostra só elas.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::SyncFact;
use ponte_sync::{ChatFilter, apply, favorites, list_chats};

const A: &str = "5511900000001@s.whatsapp.net";
const B: &str = "5511900000002@s.whatsapp.net";

#[test]
fn latest_list_wins_and_filters() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    for (jid, n) in [(A, "Ana"), (B, "Bia")] {
        apply(
            &mut c,
            &[SyncFact::ChatSeen {
                chat: jid.into(),
                name: Some(n.into()),
                at_ms: 1,
            }],
        )
        .unwrap();
    }
    let fav = |c: &mut SqliteConnection| -> Vec<String> {
        list_chats(c, ChatFilter::Favorites, None)
            .unwrap()
            .chats
            .into_iter()
            .map(|s| s.jid)
            .collect()
    };
    assert!(fav(&mut c).is_empty());
    apply(
        &mut c,
        &[SyncFact::Favorites {
            chats: vec![B.into(), A.into()],
            at_ms: 10,
        }],
    )
    .unwrap();
    assert_eq!(favorites(&mut c).unwrap(), vec![B.to_owned(), A.to_owned()]);
    assert_eq!(fav(&mut c).len(), 2);
    // Uma lista mais antiga chegando depois não volta atrás.
    apply(
        &mut c,
        &[SyncFact::Favorites {
            chats: vec![],
            at_ms: 5,
        }],
    )
    .unwrap();
    assert_eq!(fav(&mut c).len(), 2);
    apply(
        &mut c,
        &[SyncFact::Favorites {
            chats: vec![A.into()],
            at_ms: 20,
        }],
    )
    .unwrap();
    assert_eq!(fav(&mut c), vec![A.to_owned()]);
    let all = list_chats(&mut c, ChatFilter::All, None).unwrap().chats;
    assert!(all.iter().any(|s| s.jid == A && s.favorite));
    // A Bia deixou de ser favorita e nunca teve mensagem: é uma casca e sai da lista, como no app oficial.
    assert!(!all.iter().any(|s| s.jid == B));
}
