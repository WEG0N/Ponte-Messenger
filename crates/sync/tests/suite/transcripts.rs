//! Transcrição de voz (D08): o texto aparece na mensagem e some quando ela é apagada (para mim ou para todos).

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, SyncFact};
use ponte_sync::{apply, messages, set_transcript};

const A: &str = "5511900000001@s.whatsapp.net";

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

fn voice(id: &str, ts: i64) -> SyncFact {
    SyncFact::Message(MessageRecord {
        quoted: None,
        chat: A.into(),
        id: id.into(),
        sender: None,
        from_me: false,
        ts_ms: ts,
        kind: MessageKind::VoiceNote,
        text: None,
    })
}

#[test]
fn transcript_shows_and_goes_away_with_the_message() {
    let mut c = db();
    apply(&mut c, &[voice("V1", 10), voice("V2", 20)]).unwrap();
    assert!(set_transcript(&mut c, A, "V1", "olá, tudo bem?", 30).unwrap());
    assert!(set_transcript(&mut c, A, "V2", "até amanhã", 30).unwrap());
    assert!(!set_transcript(&mut c, A, "NAO-EXISTE", "x", 30).unwrap());
    let ms = messages(&mut c, A, None, 10).unwrap();
    assert_eq!(ms[0].transcript.as_deref(), Some("olá, tudo bem?"));

    // Apagada para todos: a transcrição some e não volta.
    apply(
        &mut c,
        &[SyncFact::Revoked {
            chat: A.into(),
            id: "V1".into(),
            at_ms: 40,
        }],
    )
    .unwrap();
    assert!(!set_transcript(&mut c, A, "V1", "de novo", 50).unwrap());
    let ms = messages(&mut c, A, None, 10).unwrap();
    assert!(ms[0].transcript.is_none());

    // Apagada só para mim: sai com a mensagem.
    apply(
        &mut c,
        &[SyncFact::DeletedForMe {
            chat: A.into(),
            id: "V2".into(),
            at_ms: 60,
        }],
    )
    .unwrap();
    assert!(
        messages(&mut c, A, None, 10)
            .unwrap()
            .iter()
            .all(|m| m.id != "V2")
    );
    apply(&mut c, &[voice("V2", 20)]).unwrap();
    assert!(
        messages(&mut c, A, None, 10)
            .unwrap()
            .iter()
            .all(|m| m.transcript.is_none())
    );
}
