//! Links externos (Fase 13, segurança): a janela do app nunca navega para fora dele, e os links (licenças, código-fonte)
//! abrem no navegador padrão do Windows, só se forem `https://` bem formados.

/// A janela pode carregar este endereço? Só o próprio app (o build e o servidor de desenvolvimento).
pub fn internal(url: &tauri::Url) -> bool {
    match url.scheme() {
        "tauri" => url.host_str() == Some("localhost"),
        "http" | "https" => {
            matches!(
                url.host_str(),
                Some("tauri.localhost") | Some("localhost") | Some("127.0.0.1")
            ) && (url.host_str() == Some("tauri.localhost") || url.port() == Some(5174))
        }
        "about" => url.as_str() == "about:blank",
        _ => false,
    }
}

/// O endereço pode ir para o navegador? `https://`, com servidor, sem usuário/senha e sem espaços ou controles.
pub fn safe_web(url: &str) -> Option<tauri::Url> {
    if url.len() > 2048 || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let u = tauri::Url::parse(url).ok()?;
    (u.scheme() == "https"
        && u.host_str().is_some_and(|h| !h.is_empty())
        && u.username().is_empty()
        && u.password().is_none())
    .then_some(u)
}

/// Abre o link no navegador padrão do Windows.
#[tauri::command]
#[specta::specta]
pub(crate) async fn open_external(url: String) -> Result<(), String> {
    let u = safe_web(&url).ok_or("link inválido")?;
    #[cfg(windows)]
    {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::{HSTRING, w};
        // SAFETY: chamada documentada; os textos vivem até ela voltar. O endereço já foi validado como https.
        let r = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &HSTRING::from(u.as_str()),
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
        if (r.0 as isize) <= 32 {
            return Err("não foi possível abrir o navegador".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_app_loads_in_the_window() {
        let ok = |s: &str| internal(&tauri::Url::parse(s).unwrap());
        assert!(ok("http://tauri.localhost/index.html"));
        assert!(ok("tauri://localhost/"));
        assert!(ok("http://localhost:5174/"));
        assert!(!ok("https://example.org/"));
        assert!(!ok("http://localhost:8080/"));
        assert!(!ok("file:///C:/Windows/win.ini"));
        assert!(!ok("javascript:alert(1)"));
        assert!(!ok("http://tauri.localhost.evil.example/"));
    }

    #[test]
    fn only_clean_https_goes_to_the_browser() {
        assert!(safe_web("https://www.gnu.org/licenses/agpl-3.0.html").is_some());
        assert!(safe_web("http://example.org").is_none());
        assert!(safe_web("javascript:alert(1)").is_none());
        assert!(safe_web("file:///C:/x").is_none());
        assert!(safe_web("https://user:pw@example.org").is_none());
        assert!(safe_web("https://example.org/a b").is_none());
        assert!(safe_web("https://").is_none());
        assert!(safe_web(&format!("https://e.org/{}", "a".repeat(3000))).is_none());
    }
}
