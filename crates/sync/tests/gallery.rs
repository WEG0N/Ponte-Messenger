//! Dados do contato e galeria (Fase 14b, E04 e D15).

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, RunQueryDsl, SqliteConnection};
use ponte_sync::{GalleryKind, common_groups, gallery};

fn exec(c: &mut SqliteConnection, sql: &str) {
    diesel::sql_query(sql).execute(c).unwrap();
}

#[test]
fn common_groups_and_gallery() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    let ana = "5511900000001@s.whatsapp.net";
    exec(
        &mut c,
        "INSERT INTO chats (jid, kind, name) VALUES ('1-1@g.us', 'group', 'Família'), ('2-2@g.us', 'group', 'Trabalho')",
    );
    exec(
        &mut c,
        &format!(
            "INSERT INTO group_members (grp, jid, role, me) VALUES ('1-1@g.us', '{ana}', 'member', 0), ('1-1@g.us', 'eu', 'member', 1), ('2-2@g.us', '{ana}', 'member', 0), ('3-3@g.us', 'eu', 'member', 1)"
        ),
    );
    let g = common_groups(&mut c, ana).unwrap();
    assert_eq!(
        g.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(),
        ["Família"],
        "só onde esta conta também está"
    );

    for (id, ts, kind, body) in [
        ("1", 10, "image", ""),
        ("2", 20, "document", ""),
        ("3", 30, "text", "veja https://exemplo.org"),
        ("4", 40, "text", "sem link"),
        ("5", 50, "video", ""),
    ] {
        exec(
            &mut c,
            &format!(
                "INSERT INTO messages (chat, id, from_me, ts, kind, body) VALUES ('{ana}', '{id}', 0, {ts}, '{kind}', '{body}')"
            ),
        );
        if kind != "text" {
            exec(
                &mut c,
                &format!(
                    "INSERT INTO media (chat, id, kind, direct_path, media_key, enc_sha, sha, length, file_name) VALUES ('{ana}', '{id}', '{kind}', '/v', x'00', x'00', x'00', 7, 'a.pdf')"
                ),
            );
        }
    }
    exec(
        &mut c,
        &format!("INSERT INTO message_revokes (chat, id, at) VALUES ('{ana}', '5', 1)"),
    );
    let mut ids = |k| {
        gallery(&mut c, ana, k, None, 50)
            .unwrap()
            .into_iter()
            .map(|x| x.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(GalleryKind::Media), ["1"], "vídeo apagado some");
    assert_eq!(ids(GalleryKind::Docs), ["2"]);
    assert_eq!(ids(GalleryKind::Links), ["3"]);
    assert!(
        gallery(&mut c, ana, GalleryKind::Media, Some(10), 50)
            .unwrap()
            .is_empty(),
        "paginação"
    );
}
