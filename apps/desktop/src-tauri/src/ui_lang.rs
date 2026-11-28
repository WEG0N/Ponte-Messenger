//! Idioma dos textos que o núcleo escreve sozinho (L07): avisos do Windows, títulos de chamada e nomes padrão. A
//! interface informa o idioma ao abrir (`set_ui_language`); até lá, português.

use std::sync::atomic::{AtomicBool, Ordering};

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// O texto fixo no idioma da interface.
pub fn tr(pt: &'static str) -> &'static str {
    if !english() {
        return pt;
    }
    match pt {
        "Nova mensagem" => "New message",
        "Monitor" => "Monitor",
        "principal" => "main",
        "Mensagem" => "Message",
        "Alguém" => "Someone",
        "Grupo" => "Group",
        "Responder" => "Reply",
        "Enviar" => "Send",
        "Marcar como lida" => "Mark as read",
        "Atender" => "Answer",
        "Recusar" => "Decline",
        "Atenda pelo celular" => "Answer on your phone",
        "Chamada de voz" => "Voice call",
        "Chamada de vídeo" => "Video call",
        "Chamada de voz em grupo" => "Group voice call",
        "Chamada de vídeo em grupo" => "Group video call",
        other => other,
    }
}

/// "3 mensagens novas".
pub fn new_messages(n: u32) -> String {
    if english() {
        format!("{n} new messages")
    } else {
        format!("{n} mensagens novas")
    }
}

/// Nome da chamada por link: "Chamada de Ana".
pub fn call_from(name: &str) -> String {
    if english() {
        format!("Call from {name}")
    } else {
        format!("Chamada de {name}")
    }
}

/// A interface informa o idioma escolhido ("pt-BR" ou "en").
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_ui_language(lang: String) -> Result<(), String> {
    ENGLISH.store(lang == "en", Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_fixed_texts() {
        ENGLISH.store(false, Ordering::Relaxed);
        assert_eq!(tr("Atender"), "Atender");
        assert_eq!(new_messages(3), "3 mensagens novas");
        ENGLISH.store(true, Ordering::Relaxed);
        assert_eq!(tr("Atender"), "Answer");
        assert_eq!(tr("texto sem tradução"), "texto sem tradução");
        assert_eq!(new_messages(2), "2 new messages");
        assert_eq!(call_from("Ana"), "Call from Ana");
        ENGLISH.store(false, Ordering::Relaxed);
    }
}
