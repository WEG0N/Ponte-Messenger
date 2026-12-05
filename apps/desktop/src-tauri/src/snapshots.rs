//! Capturas automáticas para a revisão visual (rodada 0.1.11). Com `PONTE_SNAPSHOT_DIR` e o motor simulado
//! (`PONTE_ENGINE=sim`), a interface percorre as telas principais sozinha. Cada tela é fotografada pelo próprio WebView2,
//! pelo protocolo de depuração (`Page.captureScreenshot`): só o conteúdo da janela do Ponte, sem mexer no mouse e sem
//! fotografar a tela (nunca aparece outro programa). `tools/visual.ps1` compara as fotos com as da versão anterior.
//! Com a conta real nunca liga: sem o motor simulado, `dir()` é `None`.

use std::path::PathBuf;

use tauri::AppHandle;

/// Pasta das capturas, só com o motor simulado.
pub fn dir() -> Option<PathBuf> {
    if std::env::var("PONTE_ENGINE").ok().as_deref() != Some("sim") {
        return None;
    }
    std::env::var_os("PONTE_SNAPSHOT_DIR").map(PathBuf::from)
}

/// Nome de arquivo aceito: minúsculas, dígitos e hífen.
pub fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 40
        && n.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A interface deve percorrer as telas e fotografar.
#[tauri::command]
#[specta::specta]
pub(crate) fn snapshot_mode() -> bool {
    dir().is_some()
}

/// Fotografa a janela agora e salva `<nome>.png` na pasta das capturas.
#[tauri::command]
#[specta::specta]
pub(crate) async fn snapshot(app: AppHandle, name: String) -> Result<(), String> {
    let Some(dir) = dir() else {
        return Err("capturas desligadas".into());
    };
    if !valid_name(&name) {
        return Err("nome de captura inválido".into());
    }
    let png = capture(&app).await?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(format!("{name}.png")), png).map_err(|e| e.to_string())
}

/// Terminou: grava `fim.json` (com o erro, se houve) e fecha o app.
#[tauri::command]
#[specta::specta]
pub(crate) fn snapshot_done(app: AppHandle, error: Option<String>) {
    if let Some(dir) = dir() {
        let body = serde_json::json!({ "ok": error.is_none(), "erro": error });
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("fim.json"), body.to_string());
    }
    app.exit(0);
}

#[cfg(windows)]
async fn capture(app: &AppHandle) -> Result<Vec<u8>, String> {
    use base64::Engine as _;
    use tauri::Manager as _;

    let w = app
        .get_webview_window("main")
        .ok_or("janela principal não encontrada")?;
    let (tx, rx) = tokio::sync::oneshot::channel::<Result<String, String>>();
    w.with_webview(move |pw| {
        // SAFETY: chamadas COM na thread da interface, onde o Tauri roda este bloco; o controlador é o do WebView2
        // desta janela e continua vivo durante a chamada.
        let core = match unsafe { pw.controller().CoreWebView2() } {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(Err(e.to_string()));
                return;
            }
        };
        let handler = webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
            move |res, json| {
                let _ = tx.send(res.map(|()| json).map_err(|e| e.to_string()));
                Ok(())
            },
        ));
        // SAFETY: os dois textos são literais terminados em zero; o handler é um objeto COM válido.
        let r = unsafe {
            core.CallDevToolsProtocolMethod(
                windows::core::w!("Page.captureScreenshot"),
                windows::core::w!("{\"format\":\"png\"}"),
                &handler,
            )
        };
        if let Err(e) = r {
            tracing::warn!(erro = %e, "captura não iniciada");
        }
    })
    .map_err(|e| e.to_string())?;
    let json = rx
        .await
        .map_err(|_| "a captura não respondeu".to_owned())??;
    #[derive(serde::Deserialize)]
    struct Shot {
        data: String,
    }
    let s: Shot = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    base64::engine::general_purpose::STANDARD
        .decode(s.data)
        .map_err(|e| e.to_string())
}

#[cfg(not(windows))]
async fn capture(_app: &AppHandle) -> Result<Vec<u8>, String> {
    Err("capturas só no Windows".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn names() {
        assert!(super::valid_name("01-lista") && super::valid_name("dark-03"));
        for bad in ["", "../x", "A", "a b", "a.png", "nul\0"] {
            assert!(!super::valid_name(bad), "{bad:?}");
        }
    }
}
