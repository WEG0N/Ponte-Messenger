//! Armazenamento (Fase 11b, L05): listar a mídia baixada e liberar só o que pode ser baixado de novo.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, RunQueryDsl, SqliteConnection};
use ponte_sync::{clear_media, local_media, take_media_trash};

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

fn media(
    c: &mut SqliteConnection,
    chat: &str,
    id: &str,
    kind: &str,
    path: &str,
    file: Option<&str>,
) {
    let file = file.map_or("NULL".to_owned(), |f| format!("'{f}'"));
    diesel::sql_query(format!(
        "INSERT INTO media (chat, id, kind, direct_path, media_key, enc_sha, sha, length, local_file)
         VALUES ('{chat}', '{id}', '{kind}', '{path}', x'00', x'00', x'00', 10, {file})"
    ))
    .execute(c)
    .unwrap();
}

#[test]
fn lists_and_clears_only_refetchable_media() {
    let mut c = db();
    let (a, b) = ("5511900000001@s.whatsapp.net", "1-2@g.us");
    media(&mut c, a, "1", "image", "/v/1", Some("f1"));
    media(&mut c, a, "2", "video", "/v/2", Some("f2"));
    media(&mut c, b, "3", "image", "/v/3", Some("f3"));
    media(&mut c, a, "4", "image", "", Some("pendente")); // ainda não enviada
    media(&mut c, a, "5", "image", "/v/5", None); // não baixada
    diesel::sql_query(format!(
        "INSERT INTO avatars (jid, file, fetched_at) VALUES ('{a}', 'av', 5)"
    ))
    .execute(&mut c)
    .unwrap();

    let all = local_media(&mut c).unwrap();
    assert_eq!(all.len(), 5);
    assert!(all.iter().any(|m| m.file == "pendente" && !m.refetchable));
    assert!(all.iter().any(|m| m.kind == "avatar" && m.file == "av"));

    // Só as imagens de uma conversa.
    assert_eq!(clear_media(&mut c, Some(a), Some("image")).unwrap(), 1);
    assert_eq!(take_media_trash(&mut c).unwrap(), vec!["f1".to_owned()]);
    // Tudo: o vídeo, a outra conversa e a foto de perfil; a mídia pendente fica.
    assert_eq!(clear_media(&mut c, None, None).unwrap(), 3);
    let mut trash = take_media_trash(&mut c).unwrap();
    trash.sort();
    assert_eq!(trash, vec!["av", "f2", "f3"]);
    let left = local_media(&mut c).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].file, "pendente");
}
