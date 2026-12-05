//! Listas de conversas (Fase 14b, B08): só as criadas pela pessoa aparecem; entrar e sair segue o mais recente.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::SyncFact;
use ponte_sync::{apply, chat_lists, next_list_id};

const A: &str = "5511900000001@s.whatsapp.net";

fn edit(id: &str, name: &str, deleted: bool, custom: bool, at_ms: i64) -> SyncFact {
    SyncFact::ListEdit {
        id: id.into(),
        name: name.into(),
        deleted,
        custom,
        business: false,
        color: None,
        order: 0,
        at_ms,
    }
}

#[test]
fn custom_lists_with_members() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    assert_eq!(next_list_id(&mut c).unwrap(), "1");
    apply(
        &mut c,
        &[
            edit("3", "Família", false, true, 10),
            edit("4", "Novo cliente", false, false, 10),
            SyncFact::ListMember {
                list: "3".into(),
                chat: A.into(),
                member: true,
                at_ms: 11,
            },
        ],
    )
    .unwrap();
    let l = chat_lists(&mut c).unwrap();
    assert_eq!(
        l.len(),
        1,
        "etiquetas que não são listas da pessoa ficam de fora"
    );
    assert_eq!(l[0].name, "Família");
    assert_eq!(l[0].chats, vec![A.to_owned()]);
    assert_eq!(next_list_id(&mut c).unwrap(), "5");
    // Saída mais antiga não vale; a mais nova, sim.
    apply(
        &mut c,
        &[SyncFact::ListMember {
            list: "3".into(),
            chat: A.into(),
            member: false,
            at_ms: 5,
        }],
    )
    .unwrap();
    assert_eq!(chat_lists(&mut c).unwrap()[0].chats.len(), 1);
    apply(
        &mut c,
        &[SyncFact::ListMember {
            list: "3".into(),
            chat: A.into(),
            member: false,
            at_ms: 12,
        }],
    )
    .unwrap();
    assert!(chat_lists(&mut c).unwrap()[0].chats.is_empty());
    // Apagada some.
    apply(&mut c, &[edit("3", "Família", true, true, 20)]).unwrap();
    assert!(chat_lists(&mut c).unwrap().is_empty());
}
