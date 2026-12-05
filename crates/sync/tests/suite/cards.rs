//! Cartões da mensagem (Fase 14b, C24, C25): contato compartilhado e localização aparecem na bolha; apagada, o
//! cartão some.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::card::{Card, CardPhone, ContactCard, LocationCard};
use ponte_core_domain::chat::{MessageKind, MessageRecord, SyncFact};
use ponte_sync::{apply, messages};

const ANA: &str = "5511900000001@s.whatsapp.net";

fn msg(id: &str, kind: MessageKind) -> SyncFact {
    SyncFact::Message(MessageRecord {
        chat: ANA.into(),
        id: id.into(),
        sender: None,
        from_me: false,
        ts_ms: 1,
        kind,
        text: None,
        quoted: None,
    })
}

#[test]
fn cards_show_in_the_bubble() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    let contact = Card::Contacts {
        contacts: vec![ContactCard {
            name: "Bia".into(),
            phones: vec![CardPhone {
                number: "+55 11 90000-0002".into(),
                wa: Some("5511900000002@s.whatsapp.net".into()),
            }],
        }],
    };
    let place = Card::Location(LocationCard {
        lat_e6: -23_550_500,
        lng_e6: -46_633_300,
        name: Some("Praça da Sé".into()),
        address: None,
        live: false,
    });
    // O cartão pode chegar antes da mensagem.
    apply(
        &mut c,
        &[
            SyncFact::Card {
                chat: ANA.into(),
                id: "C1".into(),
                card: contact.clone(),
            },
            msg("C1", MessageKind::Contact),
            msg("L1", MessageKind::Location),
            SyncFact::Card {
                chat: ANA.into(),
                id: "L1".into(),
                card: place.clone(),
            },
        ],
    )
    .unwrap();
    let ms = messages(&mut c, ANA, None, 10).unwrap();
    let card = |id: &str| ms.iter().find(|m| m.id == id).unwrap().card.clone();
    assert_eq!(card("C1"), Some(contact));
    assert_eq!(card("L1"), Some(place));
    apply(
        &mut c,
        &[SyncFact::Revoked {
            chat: ANA.into(),
            id: "L1".into(),
            at_ms: 5,
        }],
    )
    .unwrap();
    let ms = messages(&mut c, ANA, None, 10).unwrap();
    assert_eq!(ms.iter().find(|m| m.id == "L1").unwrap().card, None);
}
