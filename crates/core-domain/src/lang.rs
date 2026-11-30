//! Idioma dos textos que o núcleo monta sozinho (L07): marcadores de mídia ("Foto"), mensagens apagadas, linhas de
//! sistema dos grupos e nomes de reserva. A interface informa o idioma ao abrir; até lá, português.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// A interface está em inglês.
pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Muda o idioma dos textos montados daqui em diante.
pub fn set_english(on: bool) {
    ENGLISH.store(on, Ordering::Relaxed);
}

/// `pt` ou `en`, conforme o idioma da interface.
pub fn pick<'a>(pt: &'a str, en: &'a str) -> &'a str {
    if english() { en } else { pt }
}
