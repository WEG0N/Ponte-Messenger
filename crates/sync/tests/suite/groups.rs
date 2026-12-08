//! Grupos (Fase 8): retrato dos dados do grupo (o mais recente vence), o que esta conta pode fazer, quando buscar
//! de novo e recibos por participante (C13: "entregue"/"lida" só quando todos receberam/leram).

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{Mention, MessageKind, MessageRecord, MessageStatus, SyncFact};
use ponte_core_domain::group::{GroupInfo, GroupMember, GroupRole, SystemEvent, SystemOp};
use ponte_sync::{
    ChatFilter, GROUP_TTL_MS, apply, group_receipts, group_snapshot, group_view, list_chats,
    mention_candidates, messages, search_messages, unread_incoming,
};

const G: &str = "120363000000000001@g.us";
const ME: &str = "5511999999999@s.whatsapp.net";
const ANA: &str = "5511900000001@s.whatsapp.net";
const BIA: &str = "5511900000002@s.whatsapp.net";
const CAIO: &str = "5511900000003@s.whatsapp.net";

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

fn member(jid: &str, role: GroupRole) -> GroupMember {
    GroupMember {
        jid: jid.into(),
        role,
        me: jid == ME,
    }
}

fn snapshot(fetched_ms: i64, subject: &str, members: Vec<GroupMember>) -> SyncFact {
    SyncFact::Group(GroupInfo {
        jid: G.into(),
        subject: Some(subject.into()),
        description: Some("Regras do grupo".into()),
        description_id: Some("D1".into()),
        creator: Some(ANA.into()),
        created_ms: Some(1_700_000_000_000),
        locked: true,
        announce: false,
        approval: false,
        all_can_add: false,
        members,
        fetched_ms,
    })
}

fn names(c: &mut SqliteConnection) {
    apply(
        c,
        &[
            SyncFact::ContactName {
                jid: ANA.into(),
                full_name: Some("Ana".into()),
                first_name: None,
                at_ms: 1,
            },
            SyncFact::PushName {
                jid: BIA.into(),
                name: "Bia".into(),
                at_ms: 1,
            },
        ],
    )
    .unwrap();
}

#[test]
fn newest_snapshot_wins_and_replaces_members() {
    let mut c = db();
    names(&mut c);
    let new = snapshot(
        20,
        "Novo nome",
        vec![
            member(ANA, GroupRole::SuperAdmin),
            member(ME, GroupRole::Member),
            member(CAIO, GroupRole::Admin),
        ],
    );
    let old = snapshot(
        10,
        "Nome antigo",
        vec![
            member(ANA, GroupRole::SuperAdmin),
            member(BIA, GroupRole::Member),
        ],
    );
    apply(&mut c, &[new, old]).unwrap();
    let v = group_view(&mut c, G).unwrap().unwrap();
    assert_eq!(v.subject.as_deref(), Some("Novo nome"));
    // Esta conta primeiro, depois administradores (em ordem alfabética), depois o resto.
    let order: Vec<&str> = v.members.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(order, ["Você", "+5511900000003", "Ana"]);
    assert_eq!(v.creator_name.as_deref(), Some("Ana"));
    assert_eq!(v.my_role, Some(GroupRole::Member));
    // Trava ligada: membro comum não edita os dados; envia normalmente.
    assert!(v.can_send && !v.can_edit_info && !v.can_add && !v.i_am_admin);
    // O nome do grupo também é o nome da conversa.
    let chats = list_chats(&mut c, ChatFilter::Groups, None).unwrap();
    assert_eq!(chats.chats[0].title, "Novo nome");
    // Sugestões de menção: participantes sem esta conta.
    let cand: Vec<String> = mention_candidates(&mut c, G)
        .unwrap()
        .into_iter()
        .map(|m| m.name)
        .collect();
    assert_eq!(cand, ["+5511900000003", "Ana"]);
}

#[test]
fn stale_after_ttl_or_server_notice() {
    let mut c = db();
    assert!(
        group_snapshot(&mut c, G, 0).unwrap().is_none(),
        "nunca buscado"
    );
    apply(
        &mut c,
        &[SyncFact::GroupStale {
            chat: G.into(),
            at_ms: 5,
        }],
    )
    .unwrap();
    assert!(group_snapshot(&mut c, G, 0).unwrap().is_none());
    assert!(group_view(&mut c, G).unwrap().is_none());

    apply(
        &mut c,
        &[snapshot(100, "G", vec![member(ME, GroupRole::Admin)])],
    )
    .unwrap();
    let (g, stale) = group_snapshot(&mut c, G, 200).unwrap().unwrap();
    assert!(!stale && g.i_am_admin());
    let (_, stale) = group_snapshot(&mut c, G, 100 + GROUP_TTL_MS + 1)
        .unwrap()
        .unwrap();
    assert!(stale, "retrato velho");
    apply(
        &mut c,
        &[SyncFact::GroupStale {
            chat: G.into(),
            at_ms: 150,
        }],
    )
    .unwrap();
    let (_, stale) = group_snapshot(&mut c, G, 200).unwrap().unwrap();
    assert!(stale, "o servidor avisou que mudou");
}

fn my_message(c: &mut SqliteConnection, id: &str, ts: i64) {
    apply(
        c,
        &[
            SyncFact::Message(MessageRecord {
                chat: G.into(),
                id: id.into(),
                sender: None,
                from_me: true,
                ts_ms: ts,
                kind: MessageKind::Text,
                text: Some("oi, grupo".into()),
                quoted: None,
            }),
            SyncFact::Status {
                chat: G.into(),
                id: id.into(),
                status: MessageStatus::Sent,
            },
        ],
    )
    .unwrap();
}

fn receipt(c: &mut SqliteConnection, id: &str, who: &str, status: MessageStatus) {
    apply(
        c,
        &[SyncFact::GroupReceipt {
            chat: G.into(),
            id: id.into(),
            participant: who.into(),
            status,
        }],
    )
    .unwrap();
}

fn shown(c: &mut SqliteConnection) -> (Option<MessageStatus>, Option<MessageStatus>) {
    let m = messages(c, G, None, 10).unwrap().pop().unwrap();
    let list = list_chats(c, ChatFilter::Groups, None).unwrap();
    (
        m.status,
        list.chats[0].last_message.as_ref().unwrap().status,
    )
}

#[test]
fn group_status_needs_everyone() {
    let mut c = db();
    names(&mut c);
    apply(
        &mut c,
        &[snapshot(
            1,
            "G",
            vec![
                member(ANA, GroupRole::SuperAdmin),
                member(BIA, GroupRole::Member),
                member(ME, GroupRole::Member),
            ],
        )],
    )
    .unwrap();
    my_message(&mut c, "M1", 10);
    assert_eq!(
        shown(&mut c),
        (Some(MessageStatus::Sent), Some(MessageStatus::Sent))
    );

    receipt(&mut c, "M1", ANA, MessageStatus::Read);
    assert_eq!(
        shown(&mut c).0,
        Some(MessageStatus::Sent),
        "só uma pessoa recebeu"
    );
    receipt(&mut c, "M1", BIA, MessageStatus::Delivered);
    assert_eq!(
        shown(&mut c),
        (
            Some(MessageStatus::Delivered),
            Some(MessageStatus::Delivered)
        )
    );
    receipt(&mut c, "M1", BIA, MessageStatus::Read);
    assert_eq!(
        shown(&mut c),
        (Some(MessageStatus::Read), Some(MessageStatus::Read))
    );
    // Recibo repetido ou menor não volta o estado.
    receipt(&mut c, "M1", BIA, MessageStatus::Delivered);
    assert_eq!(shown(&mut c).0, Some(MessageStatus::Read));

    // "Dados da mensagem": quem leu, com nome.
    let r = group_receipts(&mut c, G, "M1").unwrap();
    let names: Vec<(&str, Option<MessageStatus>)> =
        r.iter().map(|x| (x.name.as_str(), x.status)).collect();
    assert_eq!(
        names,
        [
            ("Ana", Some(MessageStatus::Read)),
            ("Bia", Some(MessageStatus::Read))
        ]
    );
}

#[test]
fn group_status_follows_current_members() {
    let mut c = db();
    apply(
        &mut c,
        &[snapshot(
            1,
            "G",
            vec![
                member(ANA, GroupRole::Admin),
                member(BIA, GroupRole::Member),
                member(ME, GroupRole::Member),
            ],
        )],
    )
    .unwrap();
    my_message(&mut c, "M1", 10);
    receipt(&mut c, "M1", ANA, MessageStatus::Delivered);
    assert_eq!(shown(&mut c).0, Some(MessageStatus::Sent));
    // Bia saiu do grupo: agora todos os participantes receberam.
    apply(
        &mut c,
        &[snapshot(
            2,
            "G",
            vec![member(ANA, GroupRole::Admin), member(ME, GroupRole::Member)],
        )],
    )
    .unwrap();
    assert_eq!(shown(&mut c).0, Some(MessageStatus::Delivered));
    // Quem saiu depois de receber continua na lista de recibos, ao fim.
    receipt(&mut c, "M1", BIA, MessageStatus::Read);
    let r = group_receipts(&mut c, G, "M1").unwrap();
    assert_eq!(r.len(), 2);
    assert_eq!(r[0].status, Some(MessageStatus::Read));
}

#[test]
fn unknown_members_keep_server_status() {
    let mut c = db();
    my_message(&mut c, "M1", 10);
    receipt(&mut c, "M1", ANA, MessageStatus::Read);
    assert_eq!(
        shown(&mut c).0,
        Some(MessageStatus::Sent),
        "sem saber quem participa, não dá para dizer que todos leram"
    );
    // Mensagem ainda pendente não vira "entregue" por causa de recibo de grupo vazio.
    apply(
        &mut c,
        &[snapshot(1, "G", vec![member(ME, GroupRole::Member)])],
    )
    .unwrap();
    assert_eq!(shown(&mut c).0, Some(MessageStatus::Sent));
}

fn system(id: &str, ts: i64, ev: &SystemEvent) -> SyncFact {
    SyncFact::Message(MessageRecord {
        chat: G.into(),
        id: id.into(),
        sender: ev.actor.clone().filter(|a| a != SystemEvent::ME),
        from_me: false,
        ts_ms: ts,
        kind: MessageKind::System,
        text: Some(ev.encode()),
        quoted: None,
    })
}

#[test]
fn system_lines_show_names_and_do_not_count_as_unread() {
    let mut c = db();
    names(&mut c);
    let add = SystemEvent {
        op: SystemOp::Add,
        actor: Some(ANA.into()),
        targets: vec![BIA.into(), SystemEvent::ME.into()],
        value: None,
    };
    let subject = SystemEvent {
        op: SystemOp::Subject,
        actor: Some(SystemEvent::ME.into()),
        targets: vec![],
        value: Some("Família adicionou".into()),
    };
    apply(
        &mut c,
        &[system("S1", 10, &add), system("S2", 20, &subject)],
    )
    .unwrap();
    let ms = messages(&mut c, G, None, 10).unwrap();
    let bodies: Vec<&str> = ms.iter().map(|m| m.body.as_deref().unwrap()).collect();
    assert_eq!(
        bodies,
        [
            "Ana adicionou Bia e você",
            "Você mudou o nome do grupo para “Família adicionou”"
        ]
    );
    assert!(
        ms.iter()
            .all(|m| m.sender_name.is_none() && m.kind == MessageKind::System)
    );
    // Prévia da lista com o texto pronto; linhas de sistema não são "não lidas" nem recebem confirmação de leitura.
    let l = list_chats(&mut c, ChatFilter::Groups, None).unwrap();
    let s = &l.chats[0];
    assert_eq!(
        s.last_message.as_ref().unwrap().preview.as_deref(),
        Some("Você mudou o nome do grupo para “Família adicionou”")
    );
    assert_eq!(s.unread, 0);
    assert!(unread_incoming(&mut c, G).unwrap().is_empty());
    // E não aparecem na busca (o texto guardado é a codificação, não o que a pessoa lê).
    assert!(
        search_messages(&mut c, "adicionou", None, 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn mentions_render_as_names() {
    let mut c = db();
    names(&mut c);
    apply(
        &mut c,
        &[
            snapshot(
                1,
                "G",
                vec![member(ANA, GroupRole::Admin), member(ME, GroupRole::Member)],
            ),
            SyncFact::Message(MessageRecord {
                chat: G.into(),
                id: "M1".into(),
                sender: Some(ANA.into()),
                from_me: false,
                ts_ms: 10,
                kind: MessageKind::Text,
                text: Some("@5511999999999 e @5511900000002, olhem".into()),
                quoted: None,
            }),
            SyncFact::Mentions {
                chat: G.into(),
                id: "M1".into(),
                mentions: vec![
                    Mention {
                        token: "5511999999999".into(),
                        jid: ME.into(),
                    },
                    Mention {
                        token: "5511900000002".into(),
                        jid: BIA.into(),
                    },
                ],
            },
        ],
    )
    .unwrap();
    let m = messages(&mut c, G, None, 10).unwrap().pop().unwrap();
    let ms: Vec<(&str, &str, bool)> = m
        .mentions
        .iter()
        .map(|x| (x.token.as_str(), x.name.as_str(), x.me))
        .collect();
    assert_eq!(
        ms,
        [
            ("5511900000002", "Bia", false),
            ("5511999999999", "Você", true)
        ]
    );
}

/// "@todos" (menção a todos, `nonJidMentions`): aparece como "todos" e conta como menção a esta conta.
#[test]
fn mention_all_reaches_me() {
    let mut c = db();
    names(&mut c);
    apply(
        &mut c,
        &[
            snapshot(
                1,
                "G",
                vec![member(ANA, GroupRole::Admin), member(ME, GroupRole::Member)],
            ),
            SyncFact::Message(MessageRecord {
                chat: G.into(),
                id: "M2".into(),
                sender: Some(ANA.into()),
                from_me: false,
                ts_ms: 20,
                kind: MessageKind::Text,
                text: Some("@all reunião às 10".into()),
                quoted: None,
            }),
            SyncFact::Mentions {
                chat: G.into(),
                id: "M2".into(),
                mentions: vec![Mention {
                    token: ponte_core_domain::chat::MENTION_ALL.into(),
                    jid: ponte_core_domain::chat::MENTION_ALL.into(),
                }],
            },
        ],
    )
    .unwrap();
    let m = messages(&mut c, G, None, 10).unwrap().pop().unwrap();
    let ms: Vec<(&str, &str, bool)> = m
        .mentions
        .iter()
        .map(|x| (x.token.as_str(), x.name.as_str(), x.me))
        .collect();
    assert_eq!(ms, [("all", "todos", true)]);
}

/// Botão "@" (0.1.14): só as menções a esta conta (e "@todos") entre as últimas recebidas, da mais antiga à mais nova.
#[test]
fn unread_mentions_point_to_me() {
    let mut c = db();
    names(&mut c);
    let msg = |id: &str, ts: i64| {
        SyncFact::Message(MessageRecord {
            chat: G.into(),
            id: id.into(),
            sender: Some(ANA.into()),
            from_me: false,
            ts_ms: ts,
            kind: MessageKind::Text,
            text: Some("oi".into()),
            quoted: None,
        })
    };
    let to = |id: &str, jid: &str| SyncFact::Mentions {
        chat: G.into(),
        id: id.into(),
        mentions: vec![Mention {
            token: jid.split('@').next().unwrap_or(jid).into(),
            jid: jid.into(),
        }],
    };
    apply(
        &mut c,
        &[
            snapshot(
                1,
                "G",
                vec![member(ANA, GroupRole::Admin), member(ME, GroupRole::Member)],
            ),
            msg("A", 10),
            to("A", ME),
            msg("B", 20),
            to("B", BIA),
            msg("C", 30),
            to("C", ponte_core_domain::chat::MENTION_ALL),
            msg("D", 40),
            msg("E", 50),
            to("E", ME),
        ],
    )
    .unwrap();
    let mut ids = |n: i64| {
        ponte_sync::unread_mentions(&mut c, G, n)
            .unwrap()
            .into_iter()
            .map(|(id, _)| id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(5), ["A", "C", "E"]);
    assert_eq!(ids(3), ["C", "E"]);
    assert_eq!(ids(1), ["E"]);
    assert!(ids(0).is_empty());
}

/// Critério F09: grupo de 1 024 participantes (o máximo do WhatsApp) abre em menos de 300 ms.
#[test]
fn large_group_opens_fast() {
    let mut c = db();
    let mut members: Vec<GroupMember> = (0..1023)
        .map(|i| member(&format!("55119{i:08}@s.whatsapp.net"), GroupRole::Member))
        .collect();
    members.push(member(ME, GroupRole::Admin));
    let t = std::time::Instant::now();
    apply(&mut c, &[snapshot(1, "Grande", members)]).unwrap();
    let saved = t.elapsed();
    let t = std::time::Instant::now();
    let v = group_view(&mut c, G).unwrap().unwrap();
    let cand = mention_candidates(&mut c, G).unwrap();
    let opened = t.elapsed();
    assert_eq!((v.members.len(), cand.len()), (1024, 1023));
    assert!(opened.as_millis() < 300, "abrir levou {opened:?}");
    assert!(saved.as_millis() < 2_000, "gravar levou {saved:?}");
    println!("grupo de 1 024: gravar {saved:?}, abrir {opened:?}");
}
