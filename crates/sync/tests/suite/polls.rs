//! Enquetes (Fase 14b, C17): pergunta, opções, segredo e votos (o mais recente de cada pessoa vence).

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::SyncFact;
use ponte_sync::{apply, poll_secret, poll_view};

const G: &str = "1-1@g.us";
const ANA: &str = "5511900000001@s.whatsapp.net";

fn opts(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn poll_results_last_vote_wins() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    apply(
        &mut c,
        &[SyncFact::Poll {
            chat: G.into(),
            id: "P1".into(),
            creator: "me".into(),
            question: "Pizza ou sushi?".into(),
            options: opts(&["Pizza", "Sushi"]),
            selectable: 1,
            secret: vec![7; 32],
        }],
    )
    .unwrap();
    let vote = |voter: &str, o: &[&str], at: i64| SyncFact::PollVote {
        chat: G.into(),
        poll_id: "P1".into(),
        voter: voter.into(),
        options: opts(o),
        at_ms: at,
    };
    apply(
        &mut c,
        &[
            vote(ANA, &["Pizza"], 10),
            vote("me", &["Sushi"], 11),
            vote(ANA, &["Sushi"], 20),
            vote(ANA, &["Pizza"], 15),
        ],
    )
    .unwrap();
    let v = poll_view(&mut c, G, "P1").unwrap().unwrap();
    assert_eq!(v.voters, 2);
    assert_eq!(
        v.options[0].voters.len(),
        0,
        "o voto mais recente da Ana é Sushi"
    );
    assert_eq!(v.options[1].voters.len(), 2);
    assert!(v.options[1].mine && !v.options[0].mine);
    // Tirar o voto.
    apply(&mut c, &[vote("me", &[], 30)]).unwrap();
    assert_eq!(poll_view(&mut c, G, "P1").unwrap().unwrap().voters, 1);
    let (creator, o, secret) = poll_secret(&mut c, G, "P1").unwrap().unwrap();
    assert_eq!((creator.as_str(), o.len(), secret.len()), ("me", 2, 32));
    // Reenvio da criação sem segredo (histórico) não apaga o segredo guardado.
    apply(
        &mut c,
        &[SyncFact::Poll {
            chat: G.into(),
            id: "P1".into(),
            creator: "me".into(),
            question: "Pizza ou sushi?".into(),
            options: opts(&["Pizza", "Sushi"]),
            selectable: 1,
            secret: vec![],
        }],
    )
    .unwrap();
    assert!(poll_secret(&mut c, G, "P1").unwrap().is_some());
    assert!(poll_view(&mut c, G, "nao-existe").unwrap().is_none());
}
