//! Apagada por um admin (Fase 14b, C08): a bolha diz quem apagou a mensagem de outra pessoa no grupo.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, SyncFact};
use ponte_sync::{apply, messages};

const G: &str = "120363000000000001@g.us";
const ANA: &str = "5511900000001@s.whatsapp.net";
const BIA: &str = "5511900000002@s.whatsapp.net";

fn msg(id: &str) -> SyncFact {
    SyncFact::Message(MessageRecord {
        chat: G.into(),
        id: id.into(),
        sender: Some(BIA.into()),
        from_me: false,
        ts_ms: 1,
        kind: MessageKind::Text,
        text: Some("oi".into()),
        quoted: None,
    })
}

#[test]
fn admin_revoke_shows_who_deleted() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    let revoke = |id: &str| SyncFact::Revoked {
        chat: G.into(),
        id: id.into(),
        at_ms: 5,
    };
    apply(
        &mut c,
        &[
            SyncFact::PushName {
                jid: ANA.into(),
                name: "Ana".into(),
                at_ms: 1,
            },
            // O "quem apagou" pode chegar antes da própria revogação.
            SyncFact::RevokedByAdmin {
                chat: G.into(),
                id: "M1".into(),
                admin: ANA.into(),
            },
            msg("M1"),
            msg("M2"),
            msg("M3"),
            revoke("M1"),
            revoke("M2"),
            revoke("M3"),
            SyncFact::RevokedByAdmin {
                chat: G.into(),
                id: "M3".into(),
                admin: "me".into(),
            },
        ],
    )
    .unwrap();
    let ms = messages(&mut c, G, None, 10).unwrap();
    let ph = |id: &str| {
        ms.iter()
            .find(|m| m.id == id)
            .unwrap()
            .placeholder
            .clone()
            .unwrap()
    };
    assert_eq!(ph("M1"), "Apagada pelo admin Ana");
    assert_eq!(ph("M2"), "Mensagem apagada");
    assert_eq!(ph("M3"), "Você apagou esta mensagem como admin");
}
