//! Mensagens fixadas (Fase 14b, C11): o mais recente vence, o prazo vence sozinho, e no máximo três aparecem.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, SyncFact};
use ponte_sync::{apply, pinned_messages};

const ANA: &str = "5511900000001@s.whatsapp.net";

fn msg(id: &str) -> SyncFact {
    SyncFact::Message(MessageRecord {
        chat: ANA.into(),
        id: id.into(),
        sender: None,
        from_me: false,
        ts_ms: 1,
        kind: MessageKind::Text,
        text: Some(format!("texto {id}")),
        quoted: None,
    })
}

fn pin(id: &str, until_ms: i64, at_ms: i64) -> SyncFact {
    SyncFact::MessagePin {
        chat: ANA.into(),
        id: id.into(),
        until_ms,
        at_ms,
    }
}

fn ids(c: &mut SqliteConnection, now: i64) -> Vec<String> {
    pinned_messages(c, ANA, now)
        .unwrap()
        .into_iter()
        .map(|p| p.id)
        .collect()
}

#[test]
fn pins_latest_wins_expire_and_cap_at_three() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    // A fixação pode chegar antes da mensagem.
    apply(
        &mut c,
        &[
            pin("M1", 1_000, 10),
            msg("M1"),
            msg("M2"),
            msg("M3"),
            msg("M4"),
        ],
    )
    .unwrap();
    assert_eq!(ids(&mut c, 500), ["M1"]);
    let p = &pinned_messages(&mut c, ANA, 500).unwrap()[0];
    assert_eq!(p.preview.as_deref(), Some("texto M1"));
    // Venceu o prazo: sai da faixa.
    assert!(ids(&mut c, 1_000).is_empty());
    // Desafixar mais recente vence; desafixar antigo não.
    apply(
        &mut c,
        &[pin("M2", 9_000, 20), pin("M2", 0, 30), pin("M2", 9_000, 25)],
    )
    .unwrap();
    assert!(
        ids(&mut c, 1_000).is_empty(),
        "M1 venceu e M2 foi desafixada"
    );
    // Até três, da fixada mais recente para a mais antiga.
    apply(
        &mut c,
        &[
            pin("M1", 9_000, 40),
            pin("M3", 9_000, 41),
            pin("M4", 9_000, 42),
            pin("M2", 9_000, 43),
        ],
    )
    .unwrap();
    assert_eq!(ids(&mut c, 500), ["M2", "M4", "M3"]);
    // Apagada para mim: some da faixa.
    apply(
        &mut c,
        &[SyncFact::DeletedForMe {
            chat: ANA.into(),
            id: "M2".into(),
            at_ms: 50,
        }],
    )
    .unwrap();
    assert_eq!(ids(&mut c, 500), ["M4", "M3", "M1"]);
}
