//! Mensagens temporárias (Fase 14b, C15): temporizador por conversa (o mais recente vence) e mensagens que somem
//! neste computador quando o prazo vence, sem voltar pelo histórico.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, SyncFact};
use ponte_sync::{apply, chat_timer, expire_due, messages};

const ANA: &str = "5511900000001@s.whatsapp.net";

fn msg(id: &str, ts_ms: i64) -> SyncFact {
    SyncFact::Message(MessageRecord {
        chat: ANA.into(),
        id: id.into(),
        sender: None,
        from_me: false,
        ts_ms,
        kind: MessageKind::Text,
        text: Some(format!("texto {id}")),
        quoted: None,
    })
}

#[test]
fn timer_latest_wins_and_messages_expire() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    let timer = |secs: u32, at_ms: i64| SyncFact::ChatTimer {
        chat: ANA.into(),
        secs,
        at_ms,
    };
    assert_eq!(chat_timer(&mut c, ANA).unwrap(), 0);
    apply(&mut c, &[timer(604_800, 20), timer(86_400, 10)]).unwrap();
    assert_eq!(chat_timer(&mut c, ANA).unwrap(), 604_800);
    apply(&mut c, &[timer(0, 30)]).unwrap();
    assert_eq!(chat_timer(&mut c, ANA).unwrap(), 0);

    // M1 some depois de 1 dia; M2 não é temporária.
    let exp = SyncFact::Expiring {
        chat: ANA.into(),
        id: "M1".into(),
        secs: 86_400,
    };
    apply(&mut c, &[exp.clone(), msg("M1", 1_000), msg("M2", 1_000)]).unwrap();
    assert_eq!(expire_due(&mut c, 1_000 + 86_399_000, 100).unwrap(), 0);
    assert_eq!(expire_due(&mut c, 1_000 + 86_400_000, 100).unwrap(), 1);
    let left: Vec<String> = messages(&mut c, ANA, None, 50)
        .unwrap()
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(left, ["M2"]);
    // O histórico trazendo a mesma mensagem de novo não a ressuscita.
    apply(&mut c, &[msg("M1", 1_000), exp]).unwrap();
    assert_eq!(messages(&mut c, ANA, None, 50).unwrap().len(), 1);
    assert_eq!(expire_due(&mut c, i64::MAX / 2, 100).unwrap(), 0);
}
