//! Canais (Fase 8b): fora da lista de conversas; retrato do canal (o mais recente vence); deixar de seguir;
//! publicações com número no servidor e reações (a contagem mais recente vence); não lidas desde a abertura.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::channel::{ChannelInfo, ChannelRole};
use ponte_core_domain::chat::{MessageKind, MessageRecord, SyncFact};
use ponte_sync::{
    ChatFilter, apply, channel_posts, channel_server_id, list_channels, list_chats,
    oldest_server_id,
};

const CH: &str = "120363777000000001@newsletter";

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

fn info(name: &str, followers: u64, fetched_ms: i64) -> SyncFact {
    SyncFact::Channel(ChannelInfo {
        jid: CH.into(),
        name: name.into(),
        description: None,
        followers,
        verified: true,
        role: ChannelRole::Follower,
        muted: false,
        invite: Some("0029VaTESTE00001".into()),
        fetched_ms,
    })
}

fn post(id: &str, sid: u64, ts: i64, likes: u64, at_ms: i64) -> Vec<SyncFact> {
    vec![
        SyncFact::Message(MessageRecord {
            quoted: None,
            chat: CH.into(),
            id: id.into(),
            sender: None,
            from_me: false,
            ts_ms: ts,
            kind: MessageKind::Text,
            text: Some(format!("publicação {sid}")),
        }),
        SyncFact::ChannelPost {
            chat: CH.into(),
            id: id.into(),
            server_id: sid,
            reactions: vec![("👍".into(), likes)],
            at_ms,
        },
    ]
}

#[test]
fn channels_live_outside_the_chat_list() {
    let mut c = db();
    let mut facts = vec![info("Novo nome", 200, 20), info("Nome antigo", 100, 10)];
    facts.extend(post("P1", 101, 1_000, 5, 1));
    facts.extend(post("P2", 102, 2_000, 9, 1));
    apply(&mut c, &facts).unwrap();
    assert!(
        list_chats(&mut c, ChatFilter::All, None)
            .unwrap()
            .chats
            .is_empty()
    );
    let l = list_channels(&mut c).unwrap();
    assert_eq!(l.len(), 1);
    let ch = &l[0];
    assert_eq!((ch.name.as_str(), ch.followers), ("Novo nome", 200.0));
    assert_eq!(ch.last_preview.as_deref(), Some("publicação 102"));
    assert_eq!(ch.unread, 2);
    assert_eq!(
        ch.link.as_deref(),
        Some("https://whatsapp.com/channel/0029VaTESTE00001")
    );

    // Abrir marca como lido.
    apply(
        &mut c,
        &[SyncFact::MarkedRead {
            chat: CH.into(),
            read: true,
            at_ms: 3_000,
        }],
    )
    .unwrap();
    assert_eq!(list_channels(&mut c).unwrap()[0].unread, 0);

    // Deixar de seguir tira da lista; seguir de novo (retrato mais novo) volta.
    apply(
        &mut c,
        &[SyncFact::ChannelLeft {
            chat: CH.into(),
            at_ms: 30,
        }],
    )
    .unwrap();
    assert!(list_channels(&mut c).unwrap().is_empty());
    apply(&mut c, &[info("Novo nome", 200, 40)]).unwrap();
    assert_eq!(list_channels(&mut c).unwrap().len(), 1);
}

#[test]
fn posts_keep_server_id_and_newest_reaction_counts() {
    let mut c = db();
    let mut facts = vec![info("Canal", 1, 1)];
    facts.extend(post("P1", 101, 1_000, 5, 10));
    facts.extend(post("P1", 101, 1_000, 3, 5)); // contagem mais antiga chega depois: não vale
    facts.extend(post("P2", 102, 2_000, 1, 10));
    apply(&mut c, &facts).unwrap();
    let ps = channel_posts(&mut c, CH, None, 50).unwrap();
    assert_eq!(ps.len(), 2);
    assert_eq!(ps[0].server_id, Some(101.0));
    assert_eq!(ps[0].reactions[0].emoji, "👍");
    assert_eq!(ps[0].reactions[0].count, 5.0);
    assert_eq!(channel_server_id(&mut c, CH, "P2").unwrap(), Some(102));
    assert_eq!(oldest_server_id(&mut c, CH).unwrap(), Some(101));
    // Apagada pelo canal: some o texto, fica a marca.
    apply(
        &mut c,
        &[SyncFact::Revoked {
            chat: CH.into(),
            id: "P2".into(),
            at_ms: 20,
        }],
    )
    .unwrap();
    let ps = channel_posts(&mut c, CH, None, 50).unwrap();
    assert!(ps[1].message.revoked && ps[1].message.body.is_none());
}
