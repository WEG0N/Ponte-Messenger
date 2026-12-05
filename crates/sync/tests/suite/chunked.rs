//! Lotes grandes gravados em pedaços (`apply_chunked`) chegam ao mesmo estado de uma transação só, inclusive com o
//! mapeamento LID → número no fim do lote.
#![allow(clippy::unwrap_used)]

use crate::common;

use ponte_core_domain::chat::{MessageKind, MessageRecord, SyncFact};
use ponte_sync::{APPLY_CHUNK, ChatFilter, apply, apply_chunked, list_chats, messages};

fn facts() -> Vec<SyncFact> {
    let mut out = Vec::new();
    for i in 0..(APPLY_CHUNK as u32 * 2 + 300) {
        let chat = if i % 3 == 0 {
            "100000000000001@lid".to_owned()
        } else {
            format!("55009000{:05}@s.whatsapp.net", i % 40)
        };
        out.push(SyncFact::Message(MessageRecord {
            quoted: None,
            chat,
            id: format!("M{i}"),
            sender: None,
            from_me: i % 2 == 0,
            ts_ms: i64::from(i),
            kind: MessageKind::Text,
            text: Some(format!("mensagem {i}")),
        }));
    }
    // O mapeamento chega no fim do bloco: as mensagens do LID têm de ir para a conversa do número.
    out.push(SyncFact::LidMapped {
        lid: "100000000000001@lid".into(),
        pn: "5500900000077@s.whatsapp.net".into(),
    });
    out
}

fn state(c: &mut diesel::SqliteConnection) -> String {
    let mut s = format!("{:?}\n", list_chats(c, ChatFilter::All, None).unwrap());
    for chat in [
        "5500900000077@s.whatsapp.net",
        "100000000000001@lid",
        "5500900000001@s.whatsapp.net",
    ] {
        s += &format!("{chat}: {:?}\n", messages(c, chat, None, 5_000).unwrap());
    }
    s
}

#[test]
fn chunked_matches_one_transaction() {
    let f = facts();
    assert!(f.len() > APPLY_CHUNK * 2);
    let mut one = common::fresh_db();
    apply(&mut one, &f).unwrap();
    let mut parts = common::fresh_db();
    apply_chunked(&mut parts, &f).unwrap();
    assert_eq!(state(&mut one), state(&mut parts));
    // E reaplicar tudo (o bloco reenviado depois de uma falha) não muda nada.
    apply_chunked(&mut parts, &f).unwrap();
    assert_eq!(state(&mut one), state(&mut parts));
    // As mensagens do LID foram para a conversa do número (a consulta devolve no máximo 500 por página).
    let pn = messages(&mut parts, "5500900000077@s.whatsapp.net", None, 5_000).unwrap();
    assert_eq!(pn.len(), 500);
    assert!(
        pn.iter()
            .all(|m| m.id.trim_start_matches('M').parse::<u32>().unwrap() % 3 == 0)
    );
    assert!(
        messages(&mut parts, "100000000000001@lid", None, 5_000)
            .unwrap()
            .is_empty()
    );
}
