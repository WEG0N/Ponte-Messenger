//! Idioma dos textos que o núcleo escreve sozinho (L07): avisos do Windows, títulos de chamada e nomes padrão. A
//! interface informa o idioma ao abrir (`set_ui_language`); até lá, português.

/// A interface está em inglês (o mesmo sinal vale para os textos montados no núcleo).
pub fn english() -> bool {
    ponte_core_domain::lang::english()
}

/// O texto fixo no idioma da interface.
pub fn tr(pt: &'static str) -> &'static str {
    if !english() {
        return pt;
    }
    match pt {
        "Nova mensagem" => "New message",
        "Conversas recentes" => "Recent chats",
        "Monitor" => "Monitor",
        "principal" => "main",
        "Janela" => "Window",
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
        "Criadas no Ponte" => "Made in Ponte",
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
pub(crate) async fn set_ui_language(app: tauri::AppHandle, lang: String) -> Result<(), String> {
    ponte_core_domain::lang::set_english(lang == "en");
    crate::tray::refresh(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translates_fixed_texts() {
        let set = ponte_core_domain::lang::set_english;
        set(false);
        assert_eq!(tr("Atender"), "Atender");
        assert_eq!(new_messages(3), "3 mensagens novas");
        set(true);
        assert_eq!(tr("Atender"), "Answer");
        assert_eq!(tr("texto sem tradução"), "texto sem tradução");
        assert_eq!(new_messages(2), "2 new messages");
        assert_eq!(call_from("Ana"), "Call from Ana");
        set(false);
    }
}
