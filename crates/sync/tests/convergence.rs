//! Teste de propriedade (critério da Fase 4, ampliado na Fase 5): aplicar os mesmos fatos em qualquer ordem, com repetições,
//! leva sempre ao mesmo estado visível. Carimbos num intervalo pequeno forçam empates (testa os desempates).
//!
//! Casos: `PONTE_PROPTEST_CASES` (padrão 1 000; o critério da fase é rodado com 10 000).

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

mod common;

use ponte_core_domain::chat::{Mention, MessageKind, MessageRecord, MessageStatus, Mute, SyncFact};
use ponte_core_domain::group::{GroupInfo, GroupMember, GroupRole};
use ponte_sync::{ChatFilter, apply, contacts, group_receipts, group_view, list_chats, messages};
use proptest::prelude::*;

const CHATS: [&str; 4] = [
    "5511900000001@s.whatsapp.net",
    "5511900000002@s.whatsapp.net",
    "120363000000000001@g.us",
    "status@broadcast",
];

fn chat() -> impl Strategy<Value = String> {
    prop::sample::select(&CHATS[..]).prop_map(str::to_owned)
}

fn at() -> impl Strategy<Value = i64> {
    1i64..12
}

/// Mensagens com o mesmo (chat, id, from_me) são sempre idênticas — como na vida real.
fn message() -> impl Strategy<Value = SyncFact> {
    (chat(), 0u8..6, any::<bool>()).prop_map(|(chat, id, from_me)| {
        SyncFact::Message(MessageRecord {
            quoted: None,
            ts_ms: i64::from(id) * 2 + 1,
            text: Some(format!("texto {id}")),
            kind: if id % 3 == 0 {
                MessageKind::Image
            } else {
                MessageKind::Text
            },
            sender: None,
            id: format!("M{id}"),
            from_me,
            chat,
        })
    })
}

const GROUP: &str = "120363000000000001@g.us";
const PEOPLE: [&str; 3] = [
    "5511900000001@s.whatsapp.net",
    "5511900000002@s.whatsapp.net",
    "5511900000003@s.whatsapp.net",
];

/// Retratos do grupo: participantes, papéis e travas variam; carimbos pequenos forçam empates.
fn group_snapshot() -> impl Strategy<Value = SyncFact> {
    (
        prop::sample::subsequence(&PEOPLE[..], 0..=3),
        any::<bool>(),
        any::<bool>(),
        prop::option::of(prop::sample::select(vec!["Grupo A", "Grupo B"])),
        at(),
    )
        .prop_map(|(ps, admin, locked, subject, fetched_ms)| {
            let mut members: Vec<GroupMember> = ps
                .iter()
                .enumerate()
                .map(|(i, j)| GroupMember {
                    jid: (*j).to_owned(),
                    role: if i == 0 && admin {
                        GroupRole::Admin
                    } else {
                        GroupRole::Member
                    },
                    me: false,
                })
                .collect();
            members.push(GroupMember {
                jid: "5511999999999@s.whatsapp.net".into(),
                role: GroupRole::Member,
                me: true,
            });
            SyncFact::Group(GroupInfo {
                jid: GROUP.into(),
                subject: subject.map(str::to_owned),
                description: None,
                description_id: None,
                creator: None,
                created_ms: None,
                locked,
                announce: false,
                approval: false,
                all_can_add: false,
                members,
                fetched_ms,
            })
        })
}

fn status() -> impl Strategy<Value = MessageStatus> {
    prop::sample::select(vec![
        MessageStatus::Delivered,
        MessageStatus::Read,
        MessageStatus::Played,
    ])
}

fn fact() -> impl Strategy<Value = SyncFact> {
    prop_oneof![
        3 => message(),
        1 => (chat(), prop::option::of(prop::sample::select(vec!["Ana", "Bia", "Grupo X"])), at())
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
            |(jid, full_name, at_ms)| SyncFact::ContactName {
                jid,
                full_name: full_name.map(str::to_owned),
                first_name: None,
                at_ms
            }
        ),
        // Recibos e falhas de envio (Fase 5): podem chegar antes da própria mensagem.
        1 => (chat(), 0u8..6, prop::sample::select(vec![
                MessageStatus::Pending, MessageStatus::Sent, MessageStatus::Delivered,
                MessageStatus::Read, MessageStatus::Played,
            ]))
            .prop_map(|(chat, id, status)| SyncFact::Status { chat, id: format!("M{id}"), status }),
        1 => (chat(), 0u8..6, any::<bool>(), at())
            .prop_map(|(chat, id, failed, at_ms)| SyncFact::SendFailed { chat, id: format!("M{id}"), failed, at_ms }),
        // Interações (Fase 5b): podem chegar antes da mensagem, depois de apagada etc.
        1 => (chat(), 0u8..6, prop::sample::select(vec!["me", "a@s.whatsapp.net"]),
              prop::option::of(prop::sample::select(vec!["👍", "❤️"])), at())
            .prop_map(|(chat, id, r, e, at_ms)| SyncFact::Reaction {
                chat, target_id: format!("M{id}"), reactor: r.into(), emoji: e.map(str::to_owned), at_ms }),
        1 => (chat(), 0u8..6, prop::sample::select(vec!["editada", "outra"]), at())
            .prop_map(|(chat, id, t, at_ms)| SyncFact::Edited { chat, id: format!("M{id}"), text: t.into(), at_ms }),
        1 => (chat(), 0u8..6, at()).prop_map(|(chat, id, at_ms)| SyncFact::Revoked { chat, id: format!("M{id}"), at_ms }),
        1 => (chat(), 0u8..6, at()).prop_map(|(chat, id, at_ms)| SyncFact::DeletedForMe { chat, id: format!("M{id}"), at_ms }),
        1 => (chat(), 0u8..6, any::<bool>(), at())
            .prop_map(|(chat, id, starred, at_ms)| SyncFact::Starred { chat, id: format!("M{id}"), starred, at_ms }),
        1 => group_snapshot(),
        1 => (0u8..6).prop_map(|id| SyncFact::StatusViewed { id: format!("M{id}") }),
        1 => (prop::sample::select(&PEOPLE[..]), any::<bool>(), at())
            .prop_map(|(p, muted, at_ms)| SyncFact::StatusMuted { jid: p.to_owned(), muted, at_ms }),
        1 => (0u8..6, prop::sample::select(vec![0xFF00FF00u32, 0xFF0000FF]), 0i32..3)
            .prop_map(|(id, background, font)| SyncFact::StatusStyle { id: format!("M{id}"), background, font }),
        1 => at().prop_map(|at_ms| SyncFact::GroupStale { chat: GROUP.into(), at_ms }),
        2 => (0u8..6, prop::sample::select(&PEOPLE[..]), status()).prop_map(|(id, p, status)| {
            SyncFact::GroupReceipt { chat: GROUP.into(), id: format!("M{id}"), participant: p.to_owned(), status }
        }),
        1 => (0u8..6, prop::sample::select(&PEOPLE[..])).prop_map(|(id, p)| SyncFact::Mentions {
            chat: GROUP.into(),
            id: format!("M{id}"),
            mentions: vec![Mention { token: "5511900000001".into(), jid: p.to_owned() }],
        }),
        1 => (chat(), prop::sample::select(vec!["ana", "Ana!", "bia"]), at())
            .prop_map(|(jid, n, at_ms)| SyncFact::PushName { jid, name: n.to_owned(), at_ms }),
        // Mensagens temporárias (C15): o temporizador mais recente vence; o prazo da mensagem pode chegar antes dela.
        1 => (chat(), prop::sample::select(vec![0u32, 86_400, 604_800]), at())
            .prop_map(|(chat, secs, at_ms)| SyncFact::ChatTimer { chat, secs, at_ms }),
        1 => (chat(), 0u8..6, prop::sample::select(vec![86_400u32, 604_800]))
            .prop_map(|(chat, id, secs)| SyncFact::Expiring { chat, id: format!("M{id}"), secs }),
        // Fixar (C11): a fixação pode chegar antes da mensagem; o mais recente vence.
        1 => (chat(), 0u8..6, prop::sample::select(vec![0i64, 40, 90]), at())
            .prop_map(|(chat, id, until_ms, at_ms)| SyncFact::MessagePin { chat, id: format!("M{id}"), until_ms, at_ms }),
        // Cartões (C24, C25): a localização em tempo real pode chegar várias vezes para a mesma mensagem.
        1 => (chat(), 0u8..6, -3i32..3).prop_map(|(chat, id, d)| SyncFact::Card {
            chat,
            id: format!("M{id}"),
            card: ponte_core_domain::card::Card::Location(ponte_core_domain::card::LocationCard {
                lat_e6: d * 1_000,
                lng_e6: 7,
                name: None,
                address: None,
                live: true,
            }),
        }),
        // Comunidade do grupo (G01): o vínculo e o nome mais recentes vencem.
        1 => (prop::option::of(prop::sample::select(vec!["c1@g.us", "c2@g.us"])), at())
            .prop_map(|(p, at_ms)| SyncFact::GroupParent { chat: GROUP.into(), parent: p.map(str::to_owned), at_ms }),
        1 => (prop::sample::select(vec!["c1@g.us", "c2@g.us"]), prop::sample::select(vec!["Bairro", "Escola"]), at())
            .prop_map(|(j, n, at_ms)| SyncFact::CommunityName { jid: j.into(), name: n.into(), at_ms }),
        // Apagada por um admin (C08).
        1 => (0u8..6, prop::sample::select(&PEOPLE[..])).prop_map(|(id, p)| SyncFact::RevokedByAdmin {
            chat: GROUP.into(),
            id: format!("M{id}"),
            admin: p.to_owned(),
        }),
        // Visualização única (C16): a marca pode chegar antes ou depois da mensagem.
        1 => (chat(), 0u8..6).prop_map(|(chat, id)| SyncFact::ViewOnce { chat, id: format!("M{id}") }),
        // GIF (D04): a marca pode chegar antes ou depois do vídeo.
        1 => (chat(), 0u8..6).prop_map(|(chat, id)| SyncFact::Gif { chat, id: format!("M{id}") }),
        1 => (chat(), 0u8..6).prop_map(|(chat, id)| SyncFact::RoundVideo { chat, id: format!("M{id}") }),
        // Listas (B08): a lista e quem está nela; o mais recente vence.
        1 => (prop::sample::select(vec!["1", "2"]), prop::sample::select(vec!["Família", "Trabalho"]), any::<bool>(), any::<bool>(), at())
            .prop_map(|(id, n, deleted, custom, at_ms)| SyncFact::ListEdit { id: id.into(), name: n.into(), deleted, custom, business: !custom, color: (!custom).then_some(2), order: 0, at_ms }),
        // Respostas rápidas (C32): o mais recente vence.
        1 => (prop::sample::select(vec!["1", "2"]), prop::sample::select(vec!["oi", "tchau"]), any::<bool>(), at())
            .prop_map(|(id, s, deleted, at_ms)| SyncFact::QuickReply { id: id.into(), shortcut: s.into(), message: format!("{s}!"), keywords: vec![], count: 0, deleted, at_ms }),
        1 => (prop::sample::select(vec!["1", "2"]), chat(), any::<bool>(), at())
            .prop_map(|(l, chat, member, at_ms)| SyncFact::ListMember { list: l.into(), chat, member, at_ms }),
        // Evento (C18): o convite pode ser editado; a resposta pode chegar antes do convite.
        1 => (0u8..3, prop::sample::select(vec!["Festa", "Reunião"]), any::<bool>(), at()).prop_map(|(id, n, canceled, at_ms)| {
            SyncFact::Event(ponte_core_domain::chat::EventRecord {
                chat: GROUP.into(),
                id: format!("M{id}"),
                creator: "me".into(),
                name: n.into(),
                description: None,
                start_ms: 1_000,
                end_ms: None,
                location: None,
                join_link: None,
                canceled,
                secret: vec![],
                at_ms,
            })
        }),
        1 => (0u8..3, prop::sample::select(vec!["me", PEOPLE[0]]), prop::sample::select(vec!["going", "maybe", "not_going", ""]), at())
            .prop_map(|(id, r, resp, at_ms)| SyncFact::EventResponse {
                chat: GROUP.into(),
                event_id: format!("M{id}"),
                responder: r.into(),
                response: resp.into(),
                at_ms,
            }),
        // Etiqueta de membro (F11): a mais recente vence.
        1 => (prop::sample::select(&PEOPLE[..]), prop::sample::select(vec!["", "Mãe", "Tesoureira"]), at())
            .prop_map(|(p, l, at_ms)| SyncFact::MemberLabel { chat: GROUP.into(), member: p.into(), label: l.into(), at_ms }),
        // Trancada (B10): o mais recente vence; trancadas saem das outras listas.
        1 => (chat(), any::<bool>(), at()).prop_map(|(chat, locked, at_ms)| SyncFact::ChatLocked { chat, locked, at_ms }),
        // Favoritas (B09): a lista inteira; a mais recente vence.
        1 => (prop::sample::subsequence(&CHATS[..2], 0..=2), at())
            .prop_map(|(cs, at_ms)| SyncFact::Favorites { chats: cs.into_iter().map(str::to_owned).collect(), at_ms }),
        // Álbum (D02): o vínculo pode chegar antes da foto; repetido com outro álbum, o menor vence.
        1 => (chat(), 0u8..6, prop::sample::select(vec!["A1", "A2"]))
            .prop_map(|(chat, id, a)| SyncFact::AlbumItem { chat, id: format!("M{id}"), album: a.into() }),
        // Enquetes (C17): o voto pode chegar antes da enquete; o mais recente de cada pessoa vence.
        1 => (0u8..3, any::<bool>()).prop_map(|(id, secret)| SyncFact::Poll {
            chat: GROUP.into(),
            id: format!("M{id}"),
            creator: "me".into(),
            question: format!("Pergunta {id}"),
            options: vec!["Sim".into(), "Não".into(), "Talvez".into()],
            selectable: 0,
            secret: if secret { vec![7; 32] } else { vec![] },
        }),
        2 => (0u8..3, prop::sample::select(vec!["me", PEOPLE[0], PEOPLE[1]]),
              prop::sample::subsequence(vec!["Sim", "Não", "Talvez"], 0..=2), at())
            .prop_map(|(id, voter, opts, at_ms)| SyncFact::PollVote {
                chat: GROUP.into(),
                poll_id: format!("M{id}"),
                voter: voter.into(),
                options: opts.into_iter().map(str::to_owned).collect(),
                at_ms,
            }),
    ]
}

/// Estado visível completo: todas as listas, todas as mensagens e os contatos.
fn visible_state(facts: &[SyncFact], one_by_one: bool) -> String {
    let mut c = common::fresh_db();
    if one_by_one {
        for f in facts {
            apply(&mut c, std::slice::from_ref(f)).unwrap();
        }
    } else {
        apply(&mut c, facts).unwrap();
    }
    let mut out = String::new();
    for filter in [
        ChatFilter::All,
        ChatFilter::Unread,
        ChatFilter::Groups,
        ChatFilter::Archived,
        ChatFilter::Favorites,
        ChatFilter::Locked,
    ] {
        out += &format!(
            "{filter:?}: {:?}\n",
            list_chats(&mut c, filter, None).unwrap()
        );
    }
    for ch in CHATS {
        out += &format!("{ch}: {:?}\n", messages(&mut c, ch, None, 500).unwrap());
    }
    out += &format!("contatos: {:?}\n", contacts(&mut c, None).unwrap());
    out += &format!("listas: {:?}\n", ponte_sync::chat_lists(&mut c).unwrap());
    out += &format!(
        "respostas rápidas: {:?}\n",
        ponte_sync::quick_replies(&mut c).unwrap()
    );
    out += &format!("grupo: {:?}\n", group_view(&mut c, GROUP).unwrap());
    out += &format!(
        "status: {:?}\n",
        ponte_sync::status_overview(&mut c, 1_000).unwrap()
    );
    for id in 0..6 {
        let r = group_receipts(&mut c, GROUP, &format!("M{id}")).unwrap();
        out += &format!("recibos M{id}: {r:?}\n");
    }
    for ch in CHATS {
        out += &format!(
            "fixadas {ch}: {:?}\n",
            ponte_sync::pinned_messages(&mut c, ch, 30).unwrap()
        );
        out += &format!(
            "temporizador {ch}: {}\n",
            ponte_sync::chat_timer(&mut c, ch).unwrap()
        );
    }
    for id in 0..3 {
        let p = ponte_sync::poll_view(&mut c, GROUP, &format!("M{id}")).unwrap();
        let s = ponte_sync::poll_secret(&mut c, GROUP, &format!("M{id}")).unwrap();
        out += &format!("enquete M{id}: {p:?} segredo={}\n", s.is_some());
        out += &format!(
            "evento M{id}: {:?}\n",
            ponte_sync::event_view(&mut c, GROUP, &format!("M{id}")).unwrap()
        );
    }
    out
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
    fn same_facts_any_order_with_duplicates_converge(
        (original, reordered) in prop::collection::vec(fact(), 0..40).prop_flat_map(|v| {
            let n = v.len();
            let dups = prop::collection::vec(0..n.max(1), 0..=n);
            (Just(v.clone()), (Just(v), dups).prop_map(|(mut v, d)| {
                let extra: Vec<_> = d.into_iter().filter_map(|i| v.get(i).cloned()).collect();
                v.extend(extra);
                v
            }).prop_shuffle())
        })
    ) {
        let a = visible_state(&original, false);
        let b = visible_state(&reordered, true);
        prop_assert_eq!(a, b);
    }
}
