//! Nome de quem foi citado numa resposta de grupo: nunca "Contato" quando dá para saber quem é. A citada pode ser
//! desta conta (com outro identificador), de alguém com LID mapeado para um contato, ou de alguém só com número.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, Quote, SyncFact};
use ponte_sync::{apply, messages};

const G: &str = "120363000000000001@g.us";
const RODRIGO: &str = "5511900000010@s.whatsapp.net";

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

fn msg(
    id: &str,
    from_me: bool,
    sender: Option<&str>,
    ts: i64,
    text: &str,
    quoted: Option<Quote>,
) -> SyncFact {
    SyncFact::Message(MessageRecord {
        chat: G.into(),
        id: id.into(),
        sender: sender.map(str::to_owned),
        from_me,
        ts_ms: ts,
        kind: MessageKind::Text,
        text: Some(text.into()),
        quoted,
    })
}

fn quote(id: &str, sender: &str) -> Option<Quote> {
    Some(Quote {
        id: id.into(),
        sender: Some(sender.into()),
        from_me: false,
        preview: Some("Qt tempo sem?".into()),
        status: false,
        remote: None,
    })
}

/// (de mim, nome) da citação na resposta `id`.
fn quoted(c: &mut SqliteConnection, id: &str) -> (bool, Option<String>) {
    let m = messages(c, G, None, 50)
        .unwrap()
        .into_iter()
        .find(|m| m.id == id)
        .unwrap();
    let q = m.quoted.unwrap();
    (q.from_me, q.sender_name)
}

#[test]
fn quoted_author_is_found_or_shown_by_number() {
    let mut c = db();
    apply(
        &mut c,
        &[
            // Minha mensagem; a resposta a cita com o meu LID (não reconhecido como "eu" ao chegar).
            msg("M1", true, None, 1, "Qt tempo sem?", None),
            msg(
                "R1",
                false,
                Some(RODRIGO),
                2,
                "Pouco mais de um mês já kkk",
                quote("M1", "100000000000009@lid"),
            ),
            // Alguém citado por LID, que o banco sabe ser o número de um contato da agenda.
            SyncFact::ContactName {
                jid: "5511900000020@s.whatsapp.net".into(),
                full_name: Some("Bia Agenda".into()),
                first_name: None,
                at_ms: 1,
            },
            SyncFact::LidMapped {
                lid: "100000000000020@lid".into(),
                pn: "5511900000020@s.whatsapp.net".into(),
            },
            msg(
                "R2",
                false,
                Some(RODRIGO),
                3,
                "oi",
                quote("X2", "100000000000020@lid"),
            ),
            // Alguém sem nome em lugar nenhum: aparece o número.
            msg(
                "R3",
                false,
                Some(RODRIGO),
                4,
                "oi",
                quote("X3", "5511900000030@s.whatsapp.net"),
            ),
        ],
    )
    .unwrap();
    assert!(quoted(&mut c, "R1").0, "a citada é minha: mostra Você");
    assert_eq!(quoted(&mut c, "R2").1.as_deref(), Some("Bia Agenda"));
    assert_eq!(quoted(&mut c, "R3").1.as_deref(), Some("+5511900000030"));
}
