//! Eventos (Fase 14b, C18): o convite, a edição mais recente e as respostas de cada pessoa.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{EventRecord, SyncFact};
use ponte_sync::{apply, event_secret, event_view};

const G: &str = "120363000000000001@g.us";
const ANA: &str = "5511900000001@s.whatsapp.net";

fn event(name: &str, canceled: bool, secret: Vec<u8>, at_ms: i64) -> SyncFact {
    SyncFact::Event(EventRecord {
        chat: G.into(),
        id: "E1".into(),
        creator: ANA.into(),
        name: name.into(),
        description: Some("na praça".into()),
        start_ms: 1_800_000_000_000,
        end_ms: None,
        location: None,
        join_link: None,
        canceled,
        secret,
        at_ms,
    })
}

fn answer(who: &str, r: &str, at_ms: i64) -> SyncFact {
    SyncFact::EventResponse {
        chat: G.into(),
        event_id: "E1".into(),
        responder: who.into(),
        response: r.into(),
        at_ms,
    }
}

#[test]
fn invite_edits_and_answers() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    assert!(event_view(&mut c, G, "E1").unwrap().is_none());
    // A resposta pode chegar antes do convite.
    apply(&mut c, &[answer(ANA, "going", 5)]).unwrap();
    apply(&mut c, &[event("Festa", false, vec![7; 32], 1)]).unwrap();
    let v = event_view(&mut c, G, "E1").unwrap().unwrap();
    assert_eq!(v.name, "Festa");
    assert_eq!(v.going.len(), 1);
    assert_eq!(v.mine, None);
    // Edição mais nova sem segredo: o segredo fica.
    apply(&mut c, &[event("Festa junina", true, vec![], 9)]).unwrap();
    let v = event_view(&mut c, G, "E1").unwrap().unwrap();
    assert_eq!(v.name, "Festa junina");
    assert!(v.canceled);
    assert_eq!(
        event_secret(&mut c, G, "E1").unwrap().unwrap().1,
        vec![7; 32]
    );
    // Minha resposta; a mais recente de cada pessoa vale.
    apply(
        &mut c,
        &[answer("me", "maybe", 10), answer(ANA, "not_going", 11)],
    )
    .unwrap();
    let v = event_view(&mut c, G, "E1").unwrap().unwrap();
    assert_eq!(v.mine.as_deref(), Some("maybe"));
    assert!(v.going.is_empty());
    assert_eq!(v.not_going, 1);
    assert_eq!(v.maybe, vec!["Você".to_owned()]);
}
