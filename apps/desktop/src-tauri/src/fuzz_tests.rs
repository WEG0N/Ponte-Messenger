//! Entradas aleatórias nos parsers do app (Fase 13): cabeçalho Range do protocolo de mídia, argumentos dos avisos do
//! Windows (vêm de fora do app), nomes de arquivo de mídia e endereços externos. Nunca entram em pânico, e o que
//! aceitam respeita as regras.

use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    #[test]
    fn range_header_stays_in_bounds(h in "\\PC{0,40}", n in "bytes=[0-9]{0,12}-[0-9]{0,12}", len in 0u64..10_000_000_000) {
        for header in [h.as_str(), n.as_str()] {
            if let Ok(Some((a, b))) = crate::media::parse_range(Some(header), len) {
                prop_assert!(a <= b && b < len, "{header} -> {a}..{b} de {len}");
            }
        }
    }

    #[test]
    fn toast_arguments_never_panic(args in "\\PC{0,200}", reply in proptest::option::of("\\PC{0,50}")) {
        let _ = crate::notify::parse_action(&args, reply);
    }

    #[test]
    fn media_file_names_are_plain(f in "\\PC{0,80}") {
        if crate::media::valid_file_name(&f) {
            prop_assert!(!f.contains(['.', '/', '\\', ':']));
        }
    }

    #[test]
    fn external_links_are_https(u in "\\PC{0,120}", path in "[a-z0-9/._~%-]{0,60}") {
        for s in [u.clone(), format!("https://example.org/{path}"), format!("javascript:{path}")] {
            if let Some(url) = crate::external::safe_web(&s) {
                prop_assert_eq!(url.scheme(), "https");
            }
        }
    }
}
