//! Histórico de chamadas (Fase 10, J08): cada chamada é atualizada ao longo dela; a versão mais recente vence, e no
//! empate a mais "final" (atendida ganha de perdida).

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::call::{CallOutcome, CallRecord};
use ponte_core_domain::chat::SyncFact;
use ponte_sync::{apply, list_calls};

const ANA: &str = "5511900000001@s.whatsapp.net";

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

fn rec(id: &str, started: i64, outcome: CallOutcome, duration: u32, at: i64) -> SyncFact {
    SyncFact::Call(CallRecord {
        id: id.into(),
        peer: ANA.into(),
        from_me: false,
        video: false,
        group: None,
        started_ms: started,
        duration_secs: duration,
        outcome,
        at_ms: at,
    })
}

#[test]
fn newest_version_of_each_call_wins() {
    let mut c = db();
    apply(
        &mut c,
        &[
            SyncFact::ContactName {
                jid: ANA.into(),
                full_name: Some("Ana".into()),
                first_name: None,
                at_ms: 1,
            },
            // Chegam fora de ordem: a final (atendida, 95 s) vence a provisória (perdida).
            rec("C1", 1_000, CallOutcome::Answered, 95, 30),
            rec("C1", 1_000, CallOutcome::Missed, 0, 10),
            // Empate de carimbo: atendida vence perdida.
            rec("C2", 2_000, CallOutcome::Missed, 0, 50),
            rec("C2", 2_000, CallOutcome::Answered, 0, 50),
            rec("C3", 3_000, CallOutcome::Missed, 0, 60),
        ],
    )
    .unwrap();
    let l = list_calls(&mut c, 10).unwrap();
    let got: Vec<(&str, CallOutcome, u32)> = l
        .iter()
        .map(|v| (v.id.as_str(), v.outcome, v.duration_secs))
        .collect();
    assert_eq!(
        got,
        [
            ("C3", CallOutcome::Missed, 0),
            ("C2", CallOutcome::Answered, 0),
            ("C1", CallOutcome::Answered, 95)
        ]
    );
    assert_eq!(l[0].name, "Ana");
}
