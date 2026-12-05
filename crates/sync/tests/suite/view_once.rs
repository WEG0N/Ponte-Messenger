//! Visualização única (Fase 14b, C16): a mensagem aparece só com o aviso, sem mídia nem legenda, e a marca vale
//! para o envio.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::{MediaRef, MessageKind, MessageRecord, SyncFact};
use ponte_sync::{apply, is_view_once, messages};

const ANA: &str = "5511900000001@s.whatsapp.net";

#[test]
fn view_once_hides_content() {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    let media = MediaRef {
        kind: MessageKind::Image,
        direct_path: "/v/t62/x".into(),
        media_key: vec![1; 32],
        file_enc_sha256: vec![2; 32],
        file_sha256: vec![3; 32],
        file_length: 10,
        mimetype: Some("image/jpeg".into()),
        file_name: None,
        width: Some(10),
        height: Some(10),
        duration_secs: None,
        thumbnail: Some(vec![9; 8]),
        waveform: None,
        url: None,
        sidecar: None,
        key_timestamp: None,
    };
    // A marca pode chegar antes da mensagem.
    apply(
        &mut c,
        &[
            SyncFact::ViewOnce {
                chat: ANA.into(),
                id: "V1".into(),
            },
            SyncFact::Message(MessageRecord {
                chat: ANA.into(),
                id: "V1".into(),
                sender: None,
                from_me: false,
                ts_ms: 5,
                kind: MessageKind::Image,
                text: None,
                quoted: None,
            }),
            SyncFact::Media {
                chat: ANA.into(),
                id: "V1".into(),
                media,
            },
        ],
    )
    .unwrap();
    assert!(is_view_once(&mut c, ANA, "V1").unwrap());
    assert!(!is_view_once(&mut c, ANA, "V2").unwrap());
    let m = messages(&mut c, ANA, None, 10).unwrap().remove(0);
    assert!(m.view_once);
    assert!(m.media.is_none(), "o conteúdo nunca aparece aqui");
    assert_eq!(m.placeholder.as_deref(), Some("Foto de visualização única"));
}
