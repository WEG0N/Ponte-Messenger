//! Semântica do materializador: cada regra com um caso pequeno e legível.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{ChatKind, MessageKind, MessageRecord, Mute, SyncFact};
use ponte_sync::{ChatFilter, MAX_PINNED, apply, contacts, list_chats, messages, pinned_count};

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

const A: &str = "5511900000001@s.whatsapp.net";
const B: &str = "5511900000002@s.whatsapp.net";
const G: &str = "120363000000000001@g.us";

fn msg(chat: &str, id: &str, from_me: bool, ts: i64, text: &str) -> SyncFact {
    SyncFact::Message(MessageRecord {
        quoted: None,
        chat: chat.into(),
        id: id.into(),
        sender: None,
        from_me,
        ts_ms: ts,
        kind: MessageKind::Text,
        text: Some(text.into()),
    })
}

#[test]
fn newest_action_wins_even_when_it_arrives_first() {
    let mut c = db();
    apply(
        &mut c,
        &[SyncFact::Pinned {
            chat: A.into(),
            pinned: true,
            at_ms: 20,
        }],
    )
    .unwrap();
    apply(
        &mut c,
        &[SyncFact::Pinned {
            chat: A.into(),
            pinned: false,
            at_ms: 10,
        }],
    )
    .unwrap(); // atrasado
    let l = list_chats(&mut c, ChatFilter::All, None).unwrap();
    assert!(
        l.chats[0].pinned,
        "ação mais antiga não pode desfazer a mais nova"
    );
}

#[test]
fn pinned_first_then_by_activity() {
    let mut c = db();
    apply(
        &mut c,
        &[
            msg(A, "1", false, 100, "oi"),
            msg(B, "2", false, 300, "olá"),
            msg(G, "3", false, 200, "bom dia"),
            SyncFact::Pinned {
                chat: A.into(),
                pinned: true,
                at_ms: 50,
            },
        ],
    )
    .unwrap();
    let order: Vec<_> = list_chats(&mut c, ChatFilter::All, None)
        .unwrap()
        .chats
        .into_iter()
        .map(|s| s.jid)
        .collect();
    assert_eq!(order, vec![A, B, G]);
}

#[test]
fn archived_leave_main_list_and_groups_filter() {
    let mut c = db();
    apply(
        &mut c,
        &[
            msg(A, "1", false, 1, "a"),
            msg(G, "2", false, 2, "g"),
            SyncFact::Archived {
                chat: A.into(),
                archived: true,
                at_ms: 5,
            },
        ],
    )
    .unwrap();
    let all = list_chats(&mut c, ChatFilter::All, None).unwrap();
    assert_eq!(all.chats.len(), 1);
    assert_eq!(all.archived_count, 1);
    assert_eq!(
        list_chats(&mut c, ChatFilter::Archived, None)
            .unwrap()
            .chats[0]
            .jid,
        A
    );
    let groups = list_chats(&mut c, ChatFilter::Groups, None).unwrap();
    assert_eq!(groups.chats.len(), 1);
    assert_eq!(groups.chats[0].kind, ChatKind::Group);
}

#[test]
fn unread_counts_incoming_after_read_mark_and_respects_history_hint() {
    let mut c = db();
    apply(
        &mut c,
        &[
            msg(A, "1", false, 10, "1"),
            msg(A, "2", true, 11, "minha"),
            msg(A, "3", false, 12, "3"),
            SyncFact::MarkedRead {
                chat: A.into(),
                read: true,
                at_ms: 10,
            },
        ],
    )
    .unwrap();
    assert_eq!(
        list_chats(&mut c, ChatFilter::All, None).unwrap().chats[0].unread,
        1
    );

    // O celular diz que há 5 não lidas num retrato mais novo que a última leitura (mensagens antigas que não vieram).
    apply(
        &mut c,
        &[SyncFact::UnreadHint {
            chat: A.into(),
            count: 5,
            at_ms: 15,
        }],
    )
    .unwrap();
    assert_eq!(
        list_chats(&mut c, ChatFilter::All, None).unwrap().chats[0].unread,
        5
    );

    apply(
        &mut c,
        &[SyncFact::MarkedRead {
            chat: A.into(),
            read: true,
            at_ms: 20,
        }],
    )
    .unwrap();
    let s = &list_chats(&mut c, ChatFilter::All, None).unwrap().chats[0];
    assert_eq!(s.unread, 0);
    assert!(!s.marked_unread);

    apply(
        &mut c,
        &[SyncFact::MarkedRead {
            chat: A.into(),
            read: false,
            at_ms: 30,
        }],
    )
    .unwrap();
    let l = list_chats(&mut c, ChatFilter::Unread, None).unwrap();
    assert!(
        l.chats[0].marked_unread,
        "marcar como não lida põe a conversa no filtro Não lidas"
    );
}

#[test]
fn history_snapshot_with_zero_unread_does_not_count_old_messages() {
    let mut c = db();
    // Histórico: conversa lida no celular (0 não lidas no instante 100), com mensagens recebidas antes disso.
    apply(
        &mut c,
        &[
            msg(A, "1", false, 90, "antiga"),
            msg(A, "2", false, 95, "antiga"),
            SyncFact::UnreadHint {
                chat: A.into(),
                count: 0,
                at_ms: 100,
            },
        ],
    )
    .unwrap();
    assert_eq!(
        list_chats(&mut c, ChatFilter::All, None).unwrap().chats[0].unread,
        0
    );
    assert_eq!(
        list_chats(&mut c, ChatFilter::Unread, None)
            .unwrap()
            .chats
            .len(),
        0
    );
    // Chega uma nova ao vivo: só ela conta.
    apply(&mut c, &[msg(A, "3", false, 101, "nova")]).unwrap();
    assert_eq!(
        list_chats(&mut c, ChatFilter::All, None).unwrap().chats[0].unread,
        1
    );
}

#[test]
fn last_message_follows_deletes_and_out_of_order_arrival() {
    let mut c = db();
    apply(
        &mut c,
        &[
            msg(A, "2", false, 20, "segunda"),
            msg(A, "1", false, 10, "primeira"),
        ],
    )
    .unwrap();
    let last = |c: &mut SqliteConnection| {
        list_chats(c, ChatFilter::All, None).unwrap().chats[0]
            .last_message
            .clone()
            .and_then(|m| m.preview)
    };
    assert_eq!(last(&mut c).as_deref(), Some("segunda"));
    // Limpar até 15 não mexe na última; limpar até 20 a remove e a conversa fica sem prévia.
    apply(
        &mut c,
        &[SyncFact::ChatCleared {
            chat: A.into(),
            at_ms: 15,
        }],
    )
    .unwrap();
    assert_eq!(last(&mut c).as_deref(), Some("segunda"));
    apply(
        &mut c,
        &[SyncFact::ChatCleared {
            chat: A.into(),
            at_ms: 20,
        }],
    )
    .unwrap();
    assert_eq!(last(&mut c), None);
}

#[test]
fn delete_removes_messages_from_disk_and_new_message_revives_chat() {
    let mut c = db();
    apply(
        &mut c,
        &[
            msg(A, "1", false, 10, "antiga"),
            SyncFact::ChatDeleted {
                chat: A.into(),
                at_ms: 15,
            },
        ],
    )
    .unwrap();
    assert!(
        list_chats(&mut c, ChatFilter::All, None)
            .unwrap()
            .chats
            .is_empty()
    );
    assert_eq!(
        ponte_sync::counts(&mut c).unwrap().1,
        0,
        "mensagem apagada continua no disco"
    );
    // Mensagem anterior ao apagar chegando atrasada não ressuscita nada.
    apply(&mut c, &[msg(A, "0", false, 5, "atrasada")]).unwrap();
    assert!(
        list_chats(&mut c, ChatFilter::All, None)
            .unwrap()
            .chats
            .is_empty()
    );
    apply(&mut c, &[msg(A, "2", false, 20, "nova")]).unwrap();
    let l = list_chats(&mut c, ChatFilter::All, None).unwrap();
    assert_eq!(l.chats.len(), 1);
    assert_eq!(messages(&mut c, A, None, 50).unwrap().len(), 1);
}

#[test]
fn clear_keeps_chat_without_messages() {
    let mut c = db();
    apply(
        &mut c,
        &[
            msg(A, "1", false, 10, "x"),
            SyncFact::ChatCleared {
                chat: A.into(),
                at_ms: 10,
            },
        ],
    )
    .unwrap();
    let l = list_chats(&mut c, ChatFilter::All, None).unwrap();
    assert_eq!(l.chats.len(), 1);
    assert!(l.chats[0].last_message.is_none());
    assert!(messages(&mut c, A, None, 50).unwrap().is_empty());
}

#[test]
fn titles_prefer_address_book_then_push_name_then_number() {
    let mut c = db();
    apply(
        &mut c,
        &[
            msg(A, "1", false, 1, "x"),
            msg(B, "2", false, 2, "y"),
            msg("123456789012345@lid", "3", false, 3, "z"),
            SyncFact::PushName {
                jid: A.into(),
                name: "Ana (WhatsApp)".into(),
                at_ms: 1,
            },
            SyncFact::ContactName {
                jid: A.into(),
                full_name: Some("Ana Souza".into()),
                first_name: None,
                at_ms: 1,
            },
        ],
    )
    .unwrap();
    let titles: Vec<_> = list_chats(&mut c, ChatFilter::All, None)
        .unwrap()
        .chats
        .into_iter()
        .map(|s| s.title)
        .collect();
    assert!(titles.contains(&"Ana Souza".to_string()));
    assert!(titles.contains(&"+5511900000002".to_string()));
    assert!(titles.contains(&"Contato sem nome".to_string()));
    let cts = contacts(&mut c, Some("ana")).unwrap();
    assert_eq!(cts.len(), 1);
    assert_eq!(cts[0].push_name.as_deref(), Some("Ana (WhatsApp)"));
}

#[test]
fn mute_and_search() {
    let mut c = db();
    apply(
        &mut c,
        &[
            msg(A, "1", false, 1, "x"),
            SyncFact::ContactName {
                jid: A.into(),
                full_name: Some("Bruno".into()),
                first_name: None,
                at_ms: 1,
            },
            SyncFact::Muted {
                chat: A.into(),
                mute: Mute::Forever,
                at_ms: 2,
            },
        ],
    )
    .unwrap();
    let l = list_chats(&mut c, ChatFilter::All, Some("bru")).unwrap();
    assert_eq!(l.chats.len(), 1);
    assert_eq!(l.chats[0].muted_until_ms, -1.0);
    assert!(
        list_chats(&mut c, ChatFilter::All, Some("zzz"))
            .unwrap()
            .chats
            .is_empty()
    );
}

#[test]
fn messages_paginate_backwards_in_order() {
    let mut c = db();
    let facts: Vec<_> = (0..10)
        .map(|i| msg(A, &format!("m{i}"), i % 2 == 0, 100 + i, "t"))
        .collect();
    apply(&mut c, &facts).unwrap();
    let last3 = messages(&mut c, A, None, 3).unwrap();
    assert_eq!(
        last3.iter().map(|m| m.ts_ms as i64).collect::<Vec<_>>(),
        vec![107, 108, 109]
    );
    let before = messages(&mut c, A, Some(107), 3).unwrap();
    assert_eq!(
        before.iter().map(|m| m.ts_ms as i64).collect::<Vec<_>>(),
        vec![104, 105, 106]
    );
}

#[test]
fn contacts_are_found_by_name_number_or_profile_name() {
    let mut c = db();
    apply(
        &mut c,
        &[
            SyncFact::ContactName {
                jid: A.into(),
                full_name: Some("Ana Souza".into()),
                first_name: None,
                at_ms: 1,
            },
            SyncFact::PushName {
                jid: B.into(),
                name: "Bia".into(),
                at_ms: 1,
            },
            // Só nome de perfil e nenhuma conversa (gente de grupo, bloco de nomes do histórico): fica de fora.
            SyncFact::PushName {
                jid: "5511900000077@s.whatsapp.net".into(),
                name: "Bianca do grupo".into(),
                at_ms: 1,
            },
            msg(B, "1", false, 1, "oi"),
        ],
    )
    .unwrap();
    // A lista mostra só quem está salvo na agenda.
    let all: Vec<String> = contacts(&mut c, None)
        .unwrap()
        .into_iter()
        .map(|v| v.name)
        .collect();
    assert_eq!(all, ["Ana Souza"]);
    let names = |c: &mut SqliteConnection, q: &str| -> Vec<String> {
        contacts(c, Some(q))
            .unwrap()
            .into_iter()
            .map(|v| v.name)
            .collect()
    };
    assert_eq!(names(&mut c, "souza"), ["Ana Souza"]);
    assert_eq!(names(&mut c, "+55 11 90000-0001"), ["Ana Souza"]);
    // A busca acha quem não está salvo mas conversou; quem só tem nome de perfil, não.
    assert_eq!(names(&mut c, "bia"), ["Bia"]);
    assert!(
        names(&mut c, "12").is_empty(),
        "poucos dígitos não casam com tudo"
    );
}

#[test]
fn pinned_count_ignores_deleted_chats() {
    let mut c = db();
    let pin = |chat: &str| SyncFact::Pinned {
        chat: chat.into(),
        pinned: true,
        at_ms: 5,
    };
    apply(
        &mut c,
        &[
            msg(A, "1", false, 1, "a"),
            msg(B, "2", false, 1, "b"),
            pin(A),
            pin(B),
            pin(G),
        ],
    )
    .unwrap();
    assert_eq!(pinned_count(&mut c).unwrap(), MAX_PINNED);
    apply(
        &mut c,
        &[SyncFact::ChatDeleted {
            chat: B.into(),
            at_ms: 10,
        }],
    )
    .unwrap();
    assert_eq!(pinned_count(&mut c).unwrap(), 2);
}
