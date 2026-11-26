//! Entradas aleatórias nos parsers do domínio (Fase 13): nunca entram em pânico, e o que aceitam respeita as regras.

// Testes: falhar com pânico é o comportamento desejado.
#![allow(clippy::unwrap_used)]

use ponte_core_domain::Jid;
use ponte_core_domain::call::{from_phone_log, parse_call_link};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    #[test]
    fn call_links_never_panic(s in "\\PC{0,200}", tail in "[A-Za-z0-9_/?#:.-]{0,80}") {
        for input in [s.clone(), format!("https://call.whatsapp.com/{tail}"), format!("https://call.whatsapp.com/video/{tail}")] {
            if let Some((_, token)) = parse_call_link(&input) {
                prop_assert!(!token.is_empty() && token.len() <= 64);
                prop_assert!(token.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
            }
        }
    }

    #[test]
    fn jids_never_panic(s in "\\PC{0,120}") {
        if let Ok(j) = Jid::parse(&s) {
            prop_assert!(j.expose().contains('@'));
        }
    }

    #[test]
    fn phone_log_never_panics(id in "\\PC{0,20}", peer in "\\PC{0,30}", start in any::<i64>(), dur in any::<i64>(), r in "[A-Z]{0,20}", me: bool, video: bool) {
        if let Some(rec) = from_phone_log(&id, &peer, me, video, None, start, dur, &r) {
            prop_assert!(rec.started_ms > 0);
            prop_assert!(!rec.id.is_empty());
        }
    }
}
