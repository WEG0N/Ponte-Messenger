//! Denunciar (Fase 14b, E10): a mensagem que acompanha a denúncia é a indicada ou a recebida mais recente.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, SyncFact};
use ponte_sync::{apply, report_target};

const A: &str = "5511900000001@s.whatsapp.net";

fn msg(id: &str, ts: i64, from_me: bool) -> SyncFact {
    SyncFact::Message(MessageRecord {
        quoted: None,
        chat: A.into(),
        id: id.into(),
        sender: None,
        from_me,
        ts_ms: ts,
        kind: MessageKind::Text,
        text: Some("oi".into()),
    })
}

#[test]
fn latest_received_or_the_given_one() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    assert!(report_target(&mut c, A, None, None).unwrap().is_none());
    apply(
        &mut c,
        &[
            msg("R1", 10, false),
            msg("R2", 20, false),
            msg("M", 30, true),
        ],
    )
    .unwrap();
    let (id, ts, _) = report_target(&mut c, A, None, None).unwrap().unwrap();
    assert_eq!(
        (id.as_str(), ts),
        ("R2", 20),
        "a mais recente recebida, nunca a minha"
    );
    let (id, _, _) = report_target(&mut c, A, Some("R1"), None).unwrap().unwrap();
    assert_eq!(id, "R1");
    assert!(report_target(&mut c, A, Some("M"), None).unwrap().is_none());
}
