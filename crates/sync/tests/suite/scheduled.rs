//! Mensagens agendadas: limites para não parecer robô, ordem de envio e cancelar.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_sync::{
    SCHEDULED_MAX, cancel_scheduled, mark_scheduled_sent, next_due, schedule_message,
    scheduled_messages,
};

const A: &str = "5511900000001@s.whatsapp.net";
const MIN: i64 = 60_000;

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

#[test]
fn schedule_send_in_order_and_cancel() {
    let mut c = db();
    let now = 1_000_000;
    assert!(
        schedule_message(&mut c, A, "cedo demais", now + 10_000, now).is_err(),
        "menos de 1 minuto"
    );
    let b = schedule_message(&mut c, A, "segunda", now + 5 * MIN, now).unwrap();
    let a = schedule_message(&mut c, A, "primeira", now + 2 * MIN, now).unwrap();
    let x = schedule_message(&mut c, A, "cancelada", now + 3 * MIN, now).unwrap();
    cancel_scheduled(&mut c, x).unwrap();
    let list: Vec<String> = scheduled_messages(&mut c, Some(A))
        .unwrap()
        .into_iter()
        .map(|s| s.body)
        .collect();
    assert_eq!(list, ["primeira", "segunda"]);
    assert!(
        next_due(&mut c, now + MIN).unwrap().is_none(),
        "nada venceu ainda"
    );
    let due = next_due(&mut c, now + 10 * MIN).unwrap().unwrap();
    assert_eq!((due.id as i64, due.body.as_str()), (a, "primeira"));
    mark_scheduled_sent(&mut c, a, "M1", now + 10 * MIN).unwrap();
    assert_eq!(
        next_due(&mut c, now + 10 * MIN).unwrap().unwrap().id as i64,
        b
    );
}

#[test]
fn at_most_max_waiting() {
    let mut c = db();
    let now = 1_000_000;
    for i in 0..SCHEDULED_MAX {
        schedule_message(&mut c, A, &format!("m{i}"), now + 2 * MIN + i, now).unwrap();
    }
    assert!(schedule_message(&mut c, A, "uma a mais", now + 2 * MIN, now).is_err());
}
