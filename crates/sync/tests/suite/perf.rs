//! Medição (não roda por padrão): materializar 5 000 conversas com 20 mensagens cada no banco cifrado e
//! cronometrar as consultas da lista. Rodar com `cargo test -p ponte-sync --release --test perf -- --ignored --nocapture`.

// Teste de medição: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::time::Instant;

use ponte_core_domain::chat::{MessageKind, MessageRecord, SyncFact};
use ponte_security::MasterKey;
use ponte_store::AppDb;
use ponte_sync::{ChatFilter, apply, list_chats, messages, search_messages};

const CHATS: u32 = 5_000;
const PER_CHAT: u32 = 20;

fn jid(i: u32) -> String {
    if i.is_multiple_of(10) {
        format!("1203630000{i:08}@g.us")
    } else {
        format!("5500900{i:06}@s.whatsapp.net")
    }
}

fn measure(c: &mut diesel::SqliteConnection, label: &str, report: &mut Vec<String>) {
    report.push(format!("-- {label}"));
    for (name, filter, q) in [
        ("tudo", ChatFilter::All, None),
        ("não lidas", ChatFilter::Unread, None),
        ("grupos", ChatFilter::Groups, None),
        ("arquivadas", ChatFilter::Archived, None),
        ("busca", ChatFilter::All, Some("Conversa 12")),
    ] {
        list_chats(c, filter, q).unwrap(); // aquece o cache de páginas
        let t = Instant::now();
        let n = list_chats(c, filter, q).unwrap().chats.len();
        report.push(format!(
            "lista {name}: {n} conversas em {:.1} ms",
            t.elapsed().as_secs_f64() * 1e3
        ));
    }
}

#[test]
#[ignore = "medição; rodar manualmente em release"]
fn list_5000_chats() {
    let dir = std::env::temp_dir().join(format!("ponte-perf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = AppDb::open(&dir.join("app.db"), &MasterKey::generate()).unwrap();
    let mut c = db.conn().unwrap();

    let mut facts = Vec::new();
    for i in 0..CHATS {
        facts.push(SyncFact::ChatSeen {
            chat: jid(i),
            name: Some(format!("Conversa {i}")),
            at_ms: 1,
        });
        facts.push(SyncFact::UnreadHint {
            chat: jid(i),
            count: i % 4,
            at_ms: 1,
        });
        for m in 0..PER_CHAT {
            facts.push(SyncFact::Message(MessageRecord {
                quoted: None,
                chat: jid(i),
                id: format!("M{i}-{m}"),
                sender: None,
                from_me: m % 3 == 0,
                ts_ms: i64::from(i) * 1_000 + i64::from(m),
                kind: MessageKind::Text,
                text: Some(format!("mensagem número {m} da conversa {i}")),
            }));
        }
        if i % 7 == 0 {
            facts.push(SyncFact::Archived {
                chat: jid(i),
                archived: true,
                at_ms: 2,
            });
        }
    }
    let t = Instant::now();
    for chunk in facts.chunks(2_000) {
        apply(&mut c, chunk).unwrap();
    }
    let materialize = t.elapsed();

    let mut report = vec![format!(
        "materializar {} fatos ({CHATS} conversas × {PER_CHAT} mensagens): {:.0} ms",
        facts.len(),
        materialize.as_secs_f64() * 1e3
    )];
    measure(&mut c, "pior caso, todas não lidas", &mut report);
    // Cenário realista: 90 % das conversas lidas no celular.
    let reads: Vec<_> = (0..CHATS)
        .filter(|i| !i.is_multiple_of(10))
        .map(|i| SyncFact::MarkedRead {
            chat: jid(i),
            read: true,
            at_ms: i64::from(i) * 1_000 + 100,
        })
        .collect();
    apply(&mut c, &reads).unwrap();
    measure(&mut c, "90 % lidas", &mut report);
    let t = Instant::now();
    let n = messages(&mut c, &jid(4_321), None, 60).unwrap().len();
    report.push(format!(
        "página de {n} mensagens: {:.2} ms",
        t.elapsed().as_secs_f64() * 1e3
    ));
    // Busca de texto (C29/C30) em 100 mil mensagens: meta < 100 ms.
    for q in ["conversa 4321", "mensagem número 7"] {
        search_messages(&mut c, q, None, 50).unwrap();
        let t = Instant::now();
        let n = search_messages(&mut c, q, None, 50).unwrap().len();
        report.push(format!(
            "busca \"{q}\": {n} resultados em {:.1} ms",
            t.elapsed().as_secs_f64() * 1e3
        ));
    }
    drop(c);
    drop(db);
    let _ = std::fs::remove_dir_all(&dir);
    println!("{}", report.join("\n"));
}
