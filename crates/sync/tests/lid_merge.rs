//! A mesma pessoa por LID e por número (Fase 14b): receber parte dos fatos pelo LID e descobrir o número em
//! qualquer momento leva ao mesmo estado visível que receber tudo já pelo número.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MessageKind, MessageRecord, MessageStatus, Mute, SyncFact};
use ponte_sync::{ChatFilter, apply, contacts, list_chats, messages};
use proptest::prelude::*;

const LID: &str = "100000012345678@lid";
const PN: &str = "5511900000001@s.whatsapp.net";
const OTHER: &str = "5511900000002@s.whatsapp.net";
const GROUP: &str = "120363000000000001@g.us";

fn chat() -> impl Strategy<Value = String> {
    prop::sample::select(vec![LID, PN, OTHER]).prop_map(str::to_owned)
}

fn at() -> impl Strategy<Value = i64> {
    1i64..12
}

fn id() -> impl Strategy<Value = String> {
    (0u8..6).prop_map(|i| format!("M{i}"))
}

/// Mensagens com o mesmo (id, from_me) são idênticas (como na vida real), venham pelo LID ou pelo número.
fn message() -> impl Strategy<Value = SyncFact> {
    (chat(), 0u8..6, any::<bool>()).prop_map(|(chat, i, from_me)| {
        SyncFact::Message(MessageRecord {
            quoted: None,
            ts_ms: i64::from(i) * 2 + 1,
            text: Some(format!("texto {i}")),
            kind: if i % 3 == 0 {
                MessageKind::Image
            } else {
                MessageKind::Text
            },
            sender: None,
            id: format!("M{i}"),
            from_me,
            chat,
        })
    })
}

/// Mensagem no grupo de alguém que pode estar pelo LID.
fn group_message() -> impl Strategy<Value = SyncFact> {
    (prop::sample::select(vec![LID, PN, OTHER]), 0u8..6).prop_map(|(who, i)| {
        SyncFact::Message(MessageRecord {
            quoted: None,
            ts_ms: i64::from(i) * 2 + 1,
            text: Some(format!("grupo {i}")),
            kind: MessageKind::Text,
            sender: Some(who.to_owned()),
            id: format!("G{i}{}", &who[..3]),
            from_me: false,
            chat: GROUP.into(),
        })
    })
}

fn fact() -> impl Strategy<Value = SyncFact> {
    prop_oneof![
        4 => message(),
        1 => group_message(),
        1 => (chat(), prop::option::of(prop::sample::select(vec!["Ana", "Bia"])), at())
            .prop_map(|(chat, n, at_ms)| SyncFact::ChatSeen { chat, name: n.map(str::to_owned), at_ms }),
        1 => (chat(), 0u32..7, at()).prop_map(|(chat, count, at_ms)| SyncFact::UnreadHint { chat, count, at_ms }),
        1 => (chat(), any::<bool>(), at()).prop_map(|(chat, pinned, at_ms)| SyncFact::Pinned { chat, pinned, at_ms }),
        1 => (chat(), any::<bool>(), at()).prop_map(|(chat, archived, at_ms)| SyncFact::Archived { chat, archived, at_ms }),
        1 => (chat(), prop_oneof![Just(Mute::Off), Just(Mute::Forever), (1i64..50).prop_map(Mute::Until)], at())
            .prop_map(|(chat, mute, at_ms)| SyncFact::Muted { chat, mute, at_ms }),
        1 => (chat(), any::<bool>(), at()).prop_map(|(chat, read, at_ms)| SyncFact::MarkedRead { chat, read, at_ms }),
        1 => (chat(), at()).prop_map(|(chat, at_ms)| SyncFact::ChatDeleted { chat, at_ms }),
        1 => (chat(), at()).prop_map(|(chat, at_ms)| SyncFact::ChatCleared { chat, at_ms }),
        1 => (chat(), prop::option::of(prop::sample::select(vec!["Ana Souza", "Ana S."])), at()).prop_map(
            |(jid, full_name, at_ms)| SyncFact::ContactName { jid, full_name: full_name.map(str::to_owned), first_name: None, at_ms }
        ),
        1 => (chat(), prop::sample::select(vec!["ana", "Ana!"]), at())
            .prop_map(|(jid, n, at_ms)| SyncFact::PushName { jid, name: n.to_owned(), at_ms }),
        1 => (chat(), id(), prop::sample::select(vec![MessageStatus::Sent, MessageStatus::Delivered, MessageStatus::Read]))
            .prop_map(|(chat, id, status)| SyncFact::Status { chat, id, status }),
        1 => (chat(), id(), any::<bool>(), at())
            .prop_map(|(chat, id, failed, at_ms)| SyncFact::SendFailed { chat, id, failed, at_ms }),
        1 => (chat(), id(), prop::sample::select(vec!["me", LID, PN]), prop::option::of(prop::sample::select(vec!["👍", "❤️"])), at())
            .prop_map(|(chat, target_id, r, e, at_ms)| SyncFact::Reaction {
                chat, target_id, reactor: r.into(), emoji: e.map(str::to_owned), at_ms }),
        1 => (chat(), id(), prop::sample::select(vec!["editada", "outra"]), at())
            .prop_map(|(chat, id, t, at_ms)| SyncFact::Edited { chat, id, text: t.into(), at_ms }),
        1 => (chat(), id(), at()).prop_map(|(chat, id, at_ms)| SyncFact::Revoked { chat, id, at_ms }),
        1 => (chat(), id(), at()).prop_map(|(chat, id, at_ms)| SyncFact::DeletedForMe { chat, id, at_ms }),
        1 => (chat(), id(), any::<bool>(), at())
            .prop_map(|(chat, id, starred, at_ms)| SyncFact::Starred { chat, id, starred, at_ms }),
        1 => (chat(), id(), prop::sample::select(vec![0i64, 40, 90]), at())
            .prop_map(|(chat, id, until_ms, at_ms)| SyncFact::MessagePin { chat, id, until_ms, at_ms }),
        1 => (chat(), prop::sample::select(vec![0u32, 86_400]), at())
            .prop_map(|(chat, secs, at_ms)| SyncFact::ChatTimer { chat, secs, at_ms }),
    ]
}

/// Tudo o que a interface mostra das três conversas, do grupo e dos contatos.
fn visible(facts: &[SyncFact]) -> String {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    for f in facts {
        apply(&mut c, std::slice::from_ref(f)).unwrap();
    }
    let mut out = String::new();
    for filter in [ChatFilter::All, ChatFilter::Archived] {
        out += &format!(
            "{filter:?}: {:?}\n",
            list_chats(&mut c, filter, None).unwrap()
        );
    }
    for ch in [PN, OTHER, GROUP, LID] {
        out += &format!("{ch}: {:?}\n", messages(&mut c, ch, None, 500).unwrap());
        out += &format!(
            "fixadas {ch}: {:?}\n",
            ponte_sync::pinned_messages(&mut c, ch, 30).unwrap()
        );
        out += &format!(
            "temporizador {ch}: {}\n",
            ponte_sync::chat_timer(&mut c, ch).unwrap()
        );
    }
    out += &format!("contatos: {:?}\n", contacts(&mut c, None).unwrap());
    out
}

fn to_pn(mut f: SyncFact) -> SyncFact {
    f.for_each_jid_mut(|j| {
        if j == LID {
            PN.clone_into(j);
        }
    });
    f
}

fn cases() -> u32 {
    std::env::var("PONTE_PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1_000)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(), ..ProptestConfig::default() })]

    #[test]
    fn learning_the_number_anytime_equals_knowing_it_from_the_start(
        (facts, pos) in prop::collection::vec(fact(), 0..40).prop_flat_map(|v| {
            let n = v.len();
            (Just(v), 0..=n)
        })
    ) {
        let expected: Vec<SyncFact> = facts.iter().cloned().map(to_pn).collect();
        let mut got = facts;
        got.insert(pos, SyncFact::LidMapped { lid: LID.into(), pn: PN.into() });
        prop_assert_eq!(visible(&got), visible(&expected));
    }
}

#[test]
fn merge_moves_messages_and_keeps_latest_settings() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    let msg = |chat: &str, id: &str, ts: i64| {
        SyncFact::Message(MessageRecord {
            quoted: None,
            ts_ms: ts,
            text: Some(id.into()),
            kind: MessageKind::Text,
            sender: None,
            id: id.into(),
            from_me: false,
            chat: chat.into(),
        })
    };
    apply(
        &mut c,
        &[
            msg(PN, "A", 10),
            msg(LID, "B", 20),
            SyncFact::Pinned {
                chat: LID.into(),
                pinned: true,
                at_ms: 30,
            },
            SyncFact::Pinned {
                chat: PN.into(),
                pinned: false,
                at_ms: 5,
            },
        ],
    )
    .unwrap();
    assert_eq!(
        list_chats(&mut c, ChatFilter::All, None)
            .unwrap()
            .chats
            .len(),
        2
    );
    apply(
        &mut c,
        &[SyncFact::LidMapped {
            lid: LID.into(),
            pn: PN.into(),
        }],
    )
    .unwrap();
    let list = list_chats(&mut c, ChatFilter::All, None).unwrap().chats;
    assert_eq!(list.len(), 1, "uma conversa só");
    assert_eq!(list[0].jid, PN);
    assert!(list[0].pinned, "a fixação mais recente (do LID) vale");
    let ids: Vec<String> = messages(&mut c, PN, None, 50)
        .unwrap()
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(ids.len(), 2);
    // Depois da junção, o que chega pelo LID vai para o número.
    apply(&mut c, &[msg(LID, "C", 40)]).unwrap();
    assert_eq!(messages(&mut c, PN, None, 50).unwrap().len(), 3);
    assert!(messages(&mut c, LID, None, 50).unwrap().is_empty());
    assert!(ponte_sync::unmapped_lids(&mut c, 10).unwrap().is_empty());
    // Mapeamentos que não são LID → número são ignorados.
    apply(
        &mut c,
        &[SyncFact::LidMapped {
            lid: GROUP.into(),
            pn: PN.into(),
        }],
    )
    .unwrap();
}

#[test]
fn search_finds_merged_messages() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    apply(
        &mut c,
        &[SyncFact::Message(MessageRecord {
            quoted: None,
            ts_ms: 10,
            text: Some("abacaxi maduro".into()),
            kind: MessageKind::Text,
            sender: None,
            id: "X".into(),
            from_me: false,
            chat: LID.into(),
        })],
    )
    .unwrap();
    assert_eq!(
        ponte_sync::unmapped_lids(&mut c, 10).unwrap(),
        vec![LID.to_owned()]
    );
    apply(
        &mut c,
        &[SyncFact::LidMapped {
            lid: LID.into(),
            pn: PN.into(),
        }],
    )
    .unwrap();
    let hits = ponte_sync::search_messages(&mut c, "abacaxi", None, 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].chat, PN);
}
