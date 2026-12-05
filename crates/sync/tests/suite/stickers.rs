//! Figurinhas (Fase 14b, D10): recentes sem repetir o conteúdo, favoritas primeiro.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, RunQueryDsl, SqliteConnection};
use ponte_sync::{set_sticker_favorite, stickers};

fn add(c: &mut SqliteConnection, chat: &str, id: &str, ts: i64, sha: &str, file: Option<&str>) {
    diesel::sql_query(format!("INSERT INTO messages (chat, id, from_me, ts, kind) VALUES ('{chat}', '{id}', 0, {ts}, 'sticker')"))
        .execute(c)
        .unwrap();
    let file = file.map_or("NULL".into(), |f| format!("'{f}'"));
    diesel::sql_query(format!(
        "INSERT INTO media (chat, id, kind, direct_path, media_key, enc_sha, sha, length, local_file)
         VALUES ('{chat}', '{id}', 'sticker', '/v', x'00', x'00', x'{sha}', 10, {file})"
    ))
    .execute(c)
    .unwrap();
}

#[test]
fn recent_unique_and_favorites_first() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    let (a, b) = (
        "5511900000001@s.whatsapp.net",
        "5511900000002@s.whatsapp.net",
    );
    add(&mut c, a, "1", 100, "aa", Some("f1"));
    add(&mut c, b, "2", 300, "aa", Some("f2")); // mesma figurinha em outra conversa
    add(&mut c, a, "3", 200, "bb", Some("f3"));
    add(&mut c, a, "4", 400, "cc", None); // não baixada: não entra
    let list = stickers(&mut c, 50).unwrap();
    assert_eq!(
        list.iter().map(|s| s.sha.as_str()).collect::<Vec<_>>(),
        ["aa", "bb"]
    );
    set_sticker_favorite(&mut c, "bb", a, "3", true, 1).unwrap();
    let list = stickers(&mut c, 50).unwrap();
    assert_eq!(list[0].sha, "bb");
    assert!(list[0].favorite && !list[1].favorite);
    set_sticker_favorite(&mut c, "bb", a, "3", false, 2).unwrap();
    assert!(!stickers(&mut c, 50).unwrap().iter().any(|s| s.favorite));
}
