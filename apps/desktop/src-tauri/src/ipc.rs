//! IPC tipado (tauri-specta): comandos e eventos, com bindings TypeScript gerados em
//! `apps/desktop/src/lib/ipc/bindings.ts`. O CI regenera o arquivo e falha se ele estiver desatualizado.

use ponte_core_domain::ConnectionState;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::Core;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum EngineKind {
    /// Nenhum motor (Fase 2): a vinculação real chega na Fase 3.
    None,
    /// Motor simulado de desenvolvimento (`PONTE_ENGINE=sim`): não conecta ao WhatsApp.
    Simulated,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct AppStatus {
    pub version: String,
    pub engine: EngineKind,
    pub connection: ConnectionState,
    pub db_cipher_version: String,
}

/// Emitido sempre que o estado da conexão muda.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct ConnectionChangedEvent(pub ConnectionState);

// Comandos assíncronos: rodam no runtime do Tokio, nunca na thread principal da janela.
#[tauri::command]
#[specta::specta]
async fn app_status(core: State<'_, Core>) -> Result<AppStatus, String> {
    let db = core
        .db
        .as_ref()
        .map_err(|e| format!("banco local indisponível: {e}"))?;
    Ok(AppStatus {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        engine: core.engine_kind,
        connection: core.connection(),
        db_cipher_version: db.cipher_version().map_err(|e| e.to_string())?,
    })
}

/// A interface chama isto depois da 1ª pintura. No modo de fumaça (`PONTE_SMOKE_OUT`), grava o tempo e encerra.
#[tauri::command]
#[specta::specta]
async fn ui_ready(app: AppHandle, core: State<'_, Core>) -> Result<(), String> {
    let ms = crate::uptime_ms();
    tracing::info!(ms, "interface pronta");
    if let Some(out) = &core.smoke_out {
        let ok = core.db.is_ok();
        let _ = std::fs::write(out, format!("{{\"ui_ready_ms\":{ms},\"db_ok\":{ok}}}"));
        let handle = app.clone();
        std::thread::spawn(move || {
            // Dá tempo para o medidor de memória amostrar a janela aberta.
            std::thread::sleep(std::time::Duration::from_secs(8));
            handle.exit(0);
        });
    }
    Ok(())
}

pub fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        .commands(tauri_specta::collect_commands![app_status, ui_ready])
        .events(tauri_specta::collect_events![ConnectionChangedEvent])
}

/// Só em desenvolvimento e testes: o release não regenera os bindings.
#[cfg(any(debug_assertions, test))]
pub fn export_bindings(b: &tauri_specta::Builder<tauri::Wry>) -> Result<(), String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/ipc/bindings.ts");
    b.export(
        specta_typescript::Typescript::default()
            .header("// Gerado por tauri-specta. Não edite à mão.\n"),
        path,
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn exports_typescript_bindings() {
        super::export_bindings(&super::specta_builder()).expect("export");
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/ipc/bindings.ts");
        let ts = std::fs::read_to_string(path).unwrap();
        for needle in [
            "appStatus",
            "uiReady",
            "connectionChangedEvent",
            "AppStatus",
            "ConnectionState",
            "EngineKind",
        ] {
            assert!(ts.contains(needle), "bindings sem {needle}");
        }
    }
}
