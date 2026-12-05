//! WhatsApp Business (Fase 14b, C32): etiquetas comerciais com cor e respostas rápidas; a interface comercial só
//! aparece quando a conta tem uma das duas.

// Funções auxiliares de teste: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use diesel::{Connection, SqliteConnection};
use ponte_core_domain::chat::SyncFact;
use ponte_sync::{
    apply, chat_lists, delete_personal_reply, is_business, next_quick_reply_id, personal_replies,
    quick_replies, save_personal_reply,
};

fn db() -> SqliteConnection {
    let mut c = SqliteConnection::establish(":memory:").unwrap();
    ponte_store::run_migrations(&mut c).unwrap();
    c
}

fn reply(id: &str, shortcut: &str, message: &str, deleted: bool, at_ms: i64) -> SyncFact {
    SyncFact::QuickReply {
        id: id.into(),
        shortcut: shortcut.into(),
        message: message.into(),
        keywords: vec!["obg".into(), "valeu".into()],
        count: 2,
        deleted,
        at_ms,
    }
}

#[test]
fn business_labels_show_with_color() {
    let mut c = db();
    assert!(!is_business(&mut c).unwrap());
    let label = |id: &str, name: &str, business: bool, color: Option<i32>| SyncFact::ListEdit {
        id: id.into(),
        name: name.into(),
        deleted: false,
        custom: false,
        business,
        color,
        order: 0,
        at_ms: 10,
    };
    apply(
        &mut c,
        &[
            label("1", "Novo cliente", true, Some(3)),
            label("2", "Não lidas", false, None),
        ],
    )
    .unwrap();
    let l = chat_lists(&mut c).unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].name, "Novo cliente");
    assert!(l[0].business);
    assert_eq!(l[0].color, Some(3));
    assert!(is_business(&mut c).unwrap());
}

#[test]
fn quick_replies_newest_wins_and_delete_hides() {
    let mut c = db();
    assert_eq!(next_quick_reply_id(&mut c).unwrap(), "1");
    apply(
        &mut c,
        &[
            reply("1", "obrigado", "Obrigado pela preferência!", false, 10),
            reply("2", "Endereco", "Rua A, 10", false, 10),
            // Edição mais antiga chegando depois: não vale.
            reply("1", "obrigado", "texto antigo", false, 5),
        ],
    )
    .unwrap();
    let q = quick_replies(&mut c).unwrap();
    assert_eq!(q.len(), 2);
    assert_eq!(q[0].shortcut, "Endereco");
    assert_eq!(q[1].message, "Obrigado pela preferência!");
    assert_eq!(q[1].keywords, vec!["obg".to_owned(), "valeu".to_owned()]);
    assert_eq!(q[1].count, 2);
    assert!(is_business(&mut c).unwrap());
    assert_eq!(next_quick_reply_id(&mut c).unwrap(), "3");

    apply(
        &mut c,
        &[reply("1", "", "", true, 20), reply("2", "", "", true, 20)],
    )
    .unwrap();
    assert!(quick_replies(&mut c).unwrap().is_empty());
    assert!(!is_business(&mut c).unwrap());
}

/// Conta comum: respostas prontas pessoais, só neste computador, sem tornar a conta "comercial".
#[test]
fn personal_replies_stay_local() {
    let mut c = db();
    let a = save_personal_reply(&mut c, None, "pix", "Pix: chave aleatória").unwrap();
    let b = save_personal_reply(&mut c, None, "chego", "Chego em 10 min").unwrap();
    assert!(a.starts_with('p') && b.starts_with('p') && a != b);
    let l = personal_replies(&mut c).unwrap();
    assert_eq!(
        l.iter().map(|q| q.shortcut.as_str()).collect::<Vec<_>>(),
        ["chego", "pix"]
    );
    assert!(!is_business(&mut c).unwrap());
    assert!(quick_replies(&mut c).unwrap().is_empty());

    save_personal_reply(&mut c, Some(&a), "pix", "Pix: outra chave").unwrap();
    let l = personal_replies(&mut c).unwrap();
    assert_eq!(l[1].message, "Pix: outra chave");
    assert!(save_personal_reply(&mut c, Some("p999"), "x", "y").is_err());
    assert!(save_personal_reply(&mut c, Some("7"), "x", "y").is_err());

    delete_personal_reply(&mut c, &b).unwrap();
    assert_eq!(personal_replies(&mut c).unwrap().len(), 1);
}
