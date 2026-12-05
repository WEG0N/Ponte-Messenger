//! Histórico antigo (Fase 14b, C31): a âncora do pedido ao celular é a mensagem mais antiga guardada, sem contar
//! linhas de sistema.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, SyncFact};
use ponte_sync::{apply, oldest_message};

const G: &str = "120363000000000001@g.us";

fn msg(id: &str, ts_ms: i64, kind: MessageKind, from_me: bool) -> SyncFact {
    SyncFact::Message(MessageRecord {
        chat: G.into(),
        id: id.into(),
        sender: (!from_me).then(|| "5511900000001@s.whatsapp.net".to_owned()),
        from_me,
        ts_ms,
        kind,
        text: Some("x".into()),
        quoted: None,
    })
}

#[test]
fn oldest_message_skips_system_lines() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    assert_eq!(oldest_message(&mut c, G).unwrap(), None);
    apply(
        &mut c,
        &[
            msg("S0", 1, MessageKind::System, false),
            msg("M2", 20, MessageKind::Text, true),
            msg("M1", 10, MessageKind::Image, false),
        ],
    )
    .unwrap();
    let (id, from_me, sender, ts) = oldest_message(&mut c, G).unwrap().unwrap();
    assert_eq!((id.as_str(), from_me, ts), ("M1", false, 10));
    assert_eq!(sender.as_deref(), Some("5511900000001@s.whatsapp.net"));
}
