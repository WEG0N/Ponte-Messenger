//! Conversa em janela separada: uma janela do Windows só com uma conversa, para deixar ao lado de outro programa ou
//! noutro monitor. Usa a mesma interface (`index.html#chat=<conversa>`) e os mesmos comandos da janela principal; abrir
//! de novo a mesma conversa só traz a janela dela para a frente.

use std::hash::{Hash as _, Hasher as _};

use tauri::{AppHandle, Manager as _, WebviewUrl, WebviewWindowBuilder};

/// Rótulo da janela de uma conversa (o Tauri só aceita letras, números e poucos sinais).
fn label_for(jid: &str) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    jid.hash(&mut h);
    format!("chat-{:016x}", h.finish())
}

/// É a janela de uma conversa (e não a principal).
pub fn is_chat_window(label: &str) -> bool {
    label.starts_with("chat-")
}

/// Abre (ou traz para a frente) a janela separada da conversa `jid`. Assíncrono: no Windows, criar janela num comando
/// síncrono pode travar a fila de mensagens.
#[tauri::command]
#[specta::specta]
pub(crate) async fn open_chat_window(
    app: AppHandle,
    jid: String,
    title: String,
) -> Result<(), String> {
    if crate::jumplist::chat_from_args(&[crate::jumplist::OPEN_ARG.into(), jid.clone()]).is_none() {
        return Err("conversa inválida".into());
    }
    let label = label_for(&jid);
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let title: String = title.chars().filter(|c| !c.is_control()).take(80).collect();
    WebviewWindowBuilder::new(
        &app,
        label,
        WebviewUrl::App(format!("index.html#chat={jid}").into()),
    )
    .title(if title.trim().is_empty() {
        "Ponte Messenger".to_owned()
    } else {
        format!("{title} · Ponte Messenger")
    })
    .inner_size(520.0, 760.0)
    .min_inner_size(360.0, 420.0)
    // Segurança: como a principal, só carrega o próprio app.
    .on_navigation(crate::external::internal)
    .build()
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Vídeo em janela flutuante (0.1.14): uma janela pequena, sempre por cima, que toca o vídeo de uma mensagem a partir
/// de `at_secs`. O rótulo começa com "chat-" para contar como janela secundária (fechar não mexe na principal).
#[tauri::command]
#[specta::specta]
pub(crate) async fn open_video_window(
    app: AppHandle,
    chat: String,
    id: String,
    at_secs: f64,
) -> Result<(), String> {
    if crate::jumplist::chat_from_args(&[crate::jumplist::OPEN_ARG.into(), chat.clone()]).is_none()
        || id.is_empty()
        || !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("vídeo inválido".into());
    }
    let label = format!("{}-video", label_for(&format!("{chat}/{id}")));
    if let Some(w) = app.get_webview_window(&label) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return Ok(());
    }
    let at = if at_secs.is_finite() {
        at_secs.max(0.0)
    } else {
        0.0
    };
    WebviewWindowBuilder::new(
        &app,
        label,
        WebviewUrl::App(format!("index.html#video={chat}|{id}|{at:.1}").into()),
    )
    .title("Vídeo · Ponte Messenger")
    .inner_size(480.0, 300.0)
    .min_inner_size(240.0, 150.0)
    .always_on_top(true)
    .on_navigation(crate::external::internal)
    .build()
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// Janela da conversa sempre por cima das outras (0.1.14). Só vale para as janelas separadas, não para a principal.
#[tauri::command]
#[specta::specta]
pub(crate) fn set_window_on_top(window: tauri::WebviewWindow, on: bool) -> Result<(), String> {
    if !is_chat_window(window.label()) {
        return Err("só a janela separada de uma conversa fica sempre por cima".into());
    }
    window.set_always_on_top(on).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_chat_has_its_own_window_label() {
        let a = label_for("5511900000001@s.whatsapp.net");
        assert!(is_chat_window(&a));
        assert_eq!(a, label_for("5511900000001@s.whatsapp.net"));
        assert_ne!(a, label_for("5511900000002@s.whatsapp.net"));
        assert!(a.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
        assert!(!is_chat_window("main"));
        assert!(is_chat_window(&format!(
            "{}-video",
            label_for("x@s.whatsapp.net/ABC")
        )));
    }
}
