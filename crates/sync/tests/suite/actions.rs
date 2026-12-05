//! Fila de ações sem conexão (Fase 14b): uma por tipo e mensagem, a mais recente vence, e sai ao terminar.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::MessageAction;
use ponte_sync::{bump_action, due_actions, enqueue_action, finish_action};

const ANA: &str = "5511900000001@s.whatsapp.net";

#[test]
fn queue_keeps_the_latest_per_kind() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    let react = |e: &str| MessageAction::React { emoji: e.into() };
    enqueue_action(&mut c, ANA, "M1", &react("👍"), false, None, 5, 10).unwrap();
    enqueue_action(
        &mut c,
        ANA,
        "M1",
        &MessageAction::Star { starred: true },
        false,
        None,
        5,
        11,
    )
    .unwrap();
    // Reagir de novo troca a anterior (e zera as tentativas).
    bump_action(&mut c, ANA, "M1", "react").unwrap();
    enqueue_action(&mut c, ANA, "M1", &react(""), false, None, 5, 12).unwrap();
    let q = due_actions(&mut c, 10).unwrap();
    assert_eq!(q.len(), 2);
    assert_eq!(q[0].action, MessageAction::Star { starred: true });
    assert_eq!(q[1].action, react(""));
    assert_eq!(q[1].attempts, 0);
    assert_eq!((q[1].from_me, q[1].ts_ms), (false, 5));
    finish_action(&mut c, ANA, "M1", "star").unwrap();
    assert_eq!(due_actions(&mut c, 10).unwrap().len(), 1);
    assert!(
        !format!("{:?}", q[0]).contains(ANA),
        "o log não mostra a conversa"
    );
}
