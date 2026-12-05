//! Status (Fase 9): fora da lista de conversas; últimas 24 h por pessoa, com visto, silenciado e aparência; quem viu
//! os meus; e a resposta a um status sai citando o status.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, MessageStatus, Quote, SyncFact};
use ponte_core_domain::status::STATUS_TTL_MS;
use ponte_sync::{
    ChatFilter, STATUS_CHAT, address_book, apply, due_outbox, enqueue_text, list_chats,
    record_status_sent, search_messages, status_overview, status_sent_to, status_viewers,
};

const ANA: &str = "5511900000001@s.whatsapp.net";
const BIA: &str = "5511900000002@s.whatsapp.net";
const NOW: i64 = 1_800_000_000_000;

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

fn status(id: &str, who: Option<&str>, ago_min: i64, text: &str) -> SyncFact {
    SyncFact::Message(MessageRecord {
        quoted: None,
        chat: STATUS_CHAT.into(),
        id: id.into(),
        sender: who.map(str::to_owned),
        from_me: who.is_none(),
        ts_ms: NOW - ago_min * 60_000,
        kind: MessageKind::Text,
        text: Some(text.into()),
    })
}

fn seed(c: &mut SqliteConnection) {
    apply(
        c,
        &[
            SyncFact::ContactName {
                jid: ANA.into(),
                full_name: Some("Ana".into()),
                first_name: None,
                at_ms: 1,
            },
            SyncFact::ContactName {
                jid: BIA.into(),
                full_name: Some("Bia".into()),
                first_name: None,
                at_ms: 1,
            },
            status("A1", Some(ANA), 120, "bom dia"),
            status("A2", Some(ANA), 30, "almoço"),
            status("B1", Some(BIA), 60, "praia"),
            status("OLD", Some(BIA), STATUS_TTL_MS / 60_000 + 5, "ontem"),
            status("M1", None, 10, "meu status"),
            SyncFact::StatusStyle {
                id: "A1".into(),
                background: 0xFF2F7D4F,
                font: 2,
            },
        ],
    )
    .unwrap();
}

#[test]
fn statuses_stay_out_of_chats_and_search() {
    let mut c = db();
    seed(&mut c);
    let l = list_chats(&mut c, ChatFilter::All, None).unwrap();
    assert!(l.chats.iter().all(|s| s.jid != STATUS_CHAT));
    assert_eq!(l.unread_chats, 0);
    assert!(
        search_messages(&mut c, "praia", None, 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn overview_groups_by_person_within_24h() {
    let mut c = db();
    seed(&mut c);
    let o = status_overview(&mut c, NOW).unwrap();
    assert_eq!(o.mine.len(), 1);
    assert!(o.mine[0].viewed);
    // Mais recente primeiro: Ana (30 min) antes de Bia (60 min); o de ontem expirou.
    let people: Vec<(&str, usize)> = o
        .people
        .iter()
        .map(|p| (p.name.as_str(), p.items.len()))
        .collect();
    assert_eq!(people, [("Ana", 2), ("Bia", 1)]);
    let ana = &o.people[0];
    assert_eq!(
        ana.items[0].message.body.as_deref(),
        Some("bom dia"),
        "do mais antigo para o mais novo"
    );
    assert_eq!(
        (ana.items[0].background, ana.items[0].font),
        (Some(0xFF2F7D4F), Some(2))
    );
    assert!(!ana.all_viewed && !ana.muted);

    // Visto (aqui ou no celular) e silenciado (o mais recente vence).
    apply(
        &mut c,
        &[
            SyncFact::StatusViewed { id: "A1".into() },
            SyncFact::StatusViewed { id: "A2".into() },
            SyncFact::StatusMuted {
                jid: BIA.into(),
                muted: true,
                at_ms: 5,
            },
            SyncFact::StatusMuted {
                jid: BIA.into(),
                muted: false,
                at_ms: 3,
            },
        ],
    )
    .unwrap();
    let o = status_overview(&mut c, NOW).unwrap();
    assert!(o.people[0].all_viewed);
    assert!(o.people[1].muted);

    // Apagado por quem postou some.
    apply(
        &mut c,
        &[SyncFact::Revoked {
            chat: STATUS_CHAT.into(),
            id: "B1".into(),
            at_ms: NOW,
        }],
    )
    .unwrap();
    assert_eq!(status_overview(&mut c, NOW).unwrap().people.len(), 1);
}

#[test]
fn viewers_and_recipients_of_my_status() {
    let mut c = db();
    seed(&mut c);
    for who in [BIA, ANA] {
        apply(
            &mut c,
            &[SyncFact::GroupReceipt {
                chat: STATUS_CHAT.into(),
                id: "M1".into(),
                participant: who.into(),
                status: MessageStatus::Read,
            }],
        )
        .unwrap();
    }
    assert_eq!(status_viewers(&mut c, "M1").unwrap(), ["Ana", "Bia"]);
    assert!(status_sent_to(&mut c, "M1").unwrap().is_none());
    record_status_sent(&mut c, "M1", &[ANA.into(), BIA.into()]).unwrap();
    assert_eq!(status_sent_to(&mut c, "M1").unwrap().unwrap(), [ANA, BIA]);
    // Agenda: só contatos com nome salvo e número.
    assert_eq!(address_book(&mut c).unwrap(), [ANA, BIA]);
}

#[test]
fn reply_to_status_keeps_the_status_quote_for_the_outbox() {
    let mut c = db();
    seed(&mut c);
    let quote = Quote {
        id: "A2".into(),
        sender: Some(ANA.into()),
        from_me: false,
        preview: Some("almoço".into()),
        status: true,
        remote: None,
    };
    enqueue_text(&mut c, ANA, "R1", "que delícia", Some(quote), NOW).unwrap();
    let due = due_outbox(&mut c, NOW, 10).unwrap();
    let q = due[0].quote.as_ref().unwrap();
    assert!(q.status && q.id == "A2");
    let m = ponte_sync::messages(&mut c, ANA, None, 10)
        .unwrap()
        .pop()
        .unwrap();
    assert!(m.quoted.unwrap().status);
}
