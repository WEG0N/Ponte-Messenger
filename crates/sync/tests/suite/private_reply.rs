//! Resposta em particular (Fase 14b, C04): a resposta vai na conversa com a pessoa, citando a mensagem do grupo. A
//! citação guarda o grupo, para a fila reenviar igual e a bolha mostrar de onde veio.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{Quote, SyncFact};
use ponte_sync::{apply, due_outbox, enqueue_text, messages};

const ANA: &str = "5511900000001@s.whatsapp.net";
const G: &str = "120363000000000001@g.us";

#[test]
fn private_reply_keeps_the_group() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    apply(
        &mut c,
        &[SyncFact::ChatSeen {
            chat: G.into(),
            name: Some("Família".into()),
            at_ms: 1,
        }],
    )
    .unwrap();
    let quote = Quote {
        id: "G1".into(),
        sender: Some(ANA.into()),
        from_me: false,
        preview: Some("Quem leva o bolo?".into()),
        status: false,
        remote: Some(G.into()),
    };
    enqueue_text(&mut c, ANA, "R1", "Eu levo!", Some(quote.clone()), 10).unwrap();
    let item = due_outbox(&mut c, 10, 10).unwrap().remove(0);
    assert_eq!(item.quote, Some(quote), "a fila reenvia com o grupo");
    let m = messages(&mut c, ANA, None, 10).unwrap().remove(0);
    let q = m.quoted.unwrap();
    assert_eq!(q.remote_name.as_deref(), Some("Família"));
    assert_eq!(q.id, "G1");
}
