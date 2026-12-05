//! Mídia (Fase 6): descrição guardada, arquivo baixado registrado e, ao apagar, enviado para a lixeira do app.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MediaRef, MessageKind, MessageRecord, SyncFact};
use ponte_sync::{apply, media_file_mime, media_ref, messages, set_media_file, take_media_trash};

const A: &str = "5511900000001@s.whatsapp.net";

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

fn photo(id: &str, ts: i64) -> Vec<SyncFact> {
    vec![
        SyncFact::Message(MessageRecord {
            chat: A.into(),
            id: id.into(),
            sender: None,
            from_me: false,
            ts_ms: ts,
            kind: MessageKind::Image,
            text: Some("praia".into()),
            quoted: None,
        }),
        SyncFact::Media {
            chat: A.into(),
            id: id.into(),
            media: MediaRef {
                kind: MessageKind::Image,
                direct_path: "/v/t62/abc".into(),
                media_key: vec![1; 32],
                file_enc_sha256: vec![2; 32],
                file_sha256: vec![3; 32],
                file_length: 123_456,
                mimetype: Some("image/jpeg".into()),
                file_name: None,
                width: Some(800),
                height: Some(600),
                duration_secs: None,
                thumbnail: Some(vec![0xFF, 0xD8, 0xFF]),
                waveform: None,
                url: None,
                sidecar: None,
                key_timestamp: None,
            },
        },
    ]
}

#[test]
fn media_shows_with_thumbnail_and_tracks_download() {
    let mut c = db();
    apply(&mut c, &photo("1", 1)).unwrap();
    let m = messages(&mut c, A, None, 10).unwrap().pop().unwrap();
    let v = m.media.unwrap();
    assert_eq!(v.kind, MessageKind::Image);
    assert_eq!(
        (v.width, v.height, v.size),
        (Some(800), Some(600), 123_456.0)
    );
    assert!(v.thumbnail.unwrap().starts_with("data:image/jpeg;base64,"));
    assert!(!v.downloaded);
    assert_eq!(
        m.body.as_deref(),
        Some("praia"),
        "a legenda continua como texto"
    );

    let (r, local) = media_ref(&mut c, A, "1").unwrap().unwrap();
    assert_eq!((r.file_length, local), (123_456, None));
    set_media_file(&mut c, A, "1", "abcdef").unwrap();
    assert!(
        messages(&mut c, A, None, 10).unwrap()[0]
            .media
            .as_ref()
            .unwrap()
            .downloaded
    );
    assert_eq!(
        media_file_mime(&mut c, "abcdef").unwrap(),
        Some(Some("image/jpeg".into()))
    );
}

#[test]
fn deleting_sends_downloaded_file_to_trash() {
    let mut c = db();
    apply(&mut c, &photo("1", 1)).unwrap();
    apply(&mut c, &photo("2", 2)).unwrap();
    set_media_file(&mut c, A, "1", "aa11").unwrap();
    set_media_file(&mut c, A, "2", "bb22").unwrap();
    apply(
        &mut c,
        &[SyncFact::Revoked {
            chat: A.into(),
            id: "1".into(),
            at_ms: 5,
        }],
    )
    .unwrap();
    assert_eq!(take_media_trash(&mut c).unwrap(), ["aa11"]);
    assert!(
        take_media_trash(&mut c).unwrap().is_empty(),
        "lixeira esvaziada"
    );
    apply(
        &mut c,
        &[SyncFact::ChatCleared {
            chat: A.into(),
            at_ms: 10,
        }],
    )
    .unwrap();
    assert_eq!(take_media_trash(&mut c).unwrap(), ["bb22"]);
    // Download que termina depois de a mensagem ser apagada vai direto para a lixeira.
    set_media_file(&mut c, A, "2", "cc33").unwrap();
    assert_eq!(take_media_trash(&mut c).unwrap(), ["cc33"]);
}
