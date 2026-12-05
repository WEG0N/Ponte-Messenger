//! Fotos de perfil (Fase 6c): cache de 24 h, "sem foto" também guardado, e troca de foto invalida a anterior.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::SyncFact;
use ponte_sync::{AVATAR_TTL_MS, apply, avatar, media_file_mime, set_avatar, take_media_trash};

const A: &str = "5511900000001@s.whatsapp.net";

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

#[test]
fn cache_expires_and_change_trashes_old_file() {
    let mut c = db();
    assert_eq!(avatar(&mut c, A, 0).unwrap(), None, "nunca buscada");
    set_avatar(&mut c, A, Some("aa01"), 1_000).unwrap();
    assert_eq!(avatar(&mut c, A, 2_000).unwrap(), Some(Some("aa01".into())));
    assert_eq!(
        media_file_mime(&mut c, "aa01").unwrap(),
        Some(Some("image/jpeg".into()))
    );
    assert_eq!(
        avatar(&mut c, A, 1_000 + AVATAR_TTL_MS).unwrap(),
        None,
        "expirou"
    );

    // Foto nova: a antiga vai para a lixeira.
    set_avatar(&mut c, A, Some("bb02"), 5_000).unwrap();
    assert_eq!(take_media_trash(&mut c).unwrap(), ["aa01"]);

    // O WhatsApp avisa que a foto mudou: a guardada deixa de valer.
    apply(&mut c, &[SyncFact::AvatarChanged { jid: A.into() }]).unwrap();
    assert_eq!(avatar(&mut c, A, 6_000).unwrap(), None);
    assert_eq!(take_media_trash(&mut c).unwrap(), ["bb02"]);

    // Sem foto também fica guardado (não pergunta de novo a cada rolagem).
    set_avatar(&mut c, A, None, 7_000).unwrap();
    assert_eq!(avatar(&mut c, A, 8_000).unwrap(), Some(None));
}
