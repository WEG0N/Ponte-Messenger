//! IPC tipado (tauri-specta): comandos e eventos, com bindings TypeScript gerados em
//! `apps/desktop/src/lib/ipc/bindings.ts`. O CI regenera o arquivo e falha se ele estiver desatualizado.
//!
//! Comandos são assíncronos: rodam no runtime do Tokio, nunca na thread principal da janela.

use ponte_core_domain::ConnectionState;
use ponte_core_domain::chat::ChatAction;
use ponte_sync::{ChatFilter, ChatList, ContactView, MessageView};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::Core;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum EngineKind {
    /// Nenhum motor (`PONTE_ENGINE=none`): só para diagnóstico.
    None,
    /// Motor simulado de desenvolvimento (`PONTE_ENGINE=sim`): não conecta ao WhatsApp.
    Simulated,
    /// Motor real (whatsapp-rust).
    Real,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct AppStatus {
    pub version: String,
    pub engine: EngineKind,
    pub connection: ConnectionState,
    pub db_cipher_version: String,
    /// Nome com que este computador aparece no celular, em "Dispositivos conectados".
    pub device_name: String,
}

/// QR de vinculação pronto para exibir (SVG gerado no núcleo).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct PairingQr {
    pub svg: String,
    pub valid_for_secs: u32,
}

/// Emitido sempre que o estado da conexão muda.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct ConnectionChangedEvent(pub ConnectionState);

/// Novo QR de vinculação (eles se renovam a cada ~20–60 s).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct PairingQrEvent(pub PairingQr);

/// Os QRs se esgotaram sem leitura: a interface oferece "Gerar novo QR".
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct PairingQrExhaustedEvent;

/// O pedido de código por número falhou.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct PairingCodeFailedEvent {
    pub retry_in_secs: Option<u32>,
}

/// Conversas mudaram no banco local: a interface recarrega a lista (eventos agrupados no núcleo).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct ChatsChangedEvent;

/// Progresso da sincronização inicial do histórico (0–100).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct HistorySyncProgressEvent {
    pub percent: u32,
}

/// A conta foi desvinculada e os dados locais foram apagados; uma nova vinculação começou.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct SessionWipedEvent;

#[tauri::command]
#[specta::specta]
async fn app_status(core: State<'_, Core>) -> Result<AppStatus, String> {
    let session = core.session.read().await;
    let db = session
        .db
        .as_ref()
        .map_err(|e| format!("banco local indisponível: {e}"))?;
    Ok(AppStatus {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        engine: core.engine_kind,
        connection: session
            .engine
            .as_ref()
            .map(|e| e.state())
            .unwrap_or(ConnectionState::NotLinked),
        db_cipher_version: db.cipher_version().map_err(|e| e.to_string())?,
        device_name: ponte_wa_adapter::real::DEVICE_NAME.to_owned(),
    })
}

/// QR atual, se houver (a janela pode ter sido recriada a partir da bandeja no meio da vinculação).
#[tauri::command]
#[specta::specta]
async fn current_pairing_qr(core: State<'_, Core>) -> Result<Option<PairingQr>, String> {
    Ok(core.last_qr.lock().map_err(|e| e.to_string())?.clone())
}

/// Vinculação por número (A02): devolve o código de 8 caracteres para digitar no celular.
#[tauri::command]
#[specta::specta]
async fn request_pair_code(core: State<'_, Core>, phone: String) -> Result<String, String> {
    let engine = core
        .session
        .read()
        .await
        .engine
        .clone()
        .ok_or("nenhum motor ativo")?;
    let code = engine
        .request_pair_code(&phone)
        .await
        .map_err(|e| e.to_string())?;
    let c = code.expose();
    // Exibição no formato do WhatsApp: ABCD-1234.
    Ok(if c.len() == 8 {
        format!("{}-{}", &c[..4], &c[4..])
    } else {
        c.to_owned()
    })
}

/// Reinicia o motor: novo ciclo de QR (A01) ou "usar aqui" depois de sessão substituída (A06).
#[tauri::command]
#[specta::specta]
async fn restart_engine(app: AppHandle, core: State<'_, Core>) -> Result<(), String> {
    let engine = core
        .session
        .read()
        .await
        .engine
        .clone()
        .ok_or("nenhum motor ativo")?;
    let _ = engine.stop().await;
    crate::start_engine(&app, engine)
        .await
        .map_err(|e| e.to_string())
}

/// "Desconectar este computador": desvincula no servidor; o núcleo então apaga os dados locais.
#[tauri::command]
#[specta::specta]
async fn logout(core: State<'_, Core>) -> Result<(), String> {
    let engine = core
        .session
        .read()
        .await
        .engine
        .clone()
        .ok_or("nenhum motor ativo")?;
    engine.logout().await.map_err(|e| e.to_string())
}

async fn with_db<T: Send + 'static>(
    core: &Core,
    f: impl FnOnce(&mut diesel::SqliteConnection) -> Result<T, ponte_sync::SyncError> + Send + 'static,
) -> Result<T, String> {
    let db = core
        .session
        .read()
        .await
        .db
        .clone()
        .map_err(|e| format!("banco local indisponível: {e}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut conn = db.conn().map_err(|e| e.to_string())?;
        f(&mut conn).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Lista de conversas (B01, B07): filtro, busca por nome e contadores de arquivadas e não lidas.
#[tauri::command]
#[specta::specta]
async fn list_chats(
    core: State<'_, Core>,
    filter: ChatFilter,
    query: Option<String>,
) -> Result<ChatList, String> {
    with_db(&core, move |c| {
        ponte_sync::list_chats(c, filter, query.as_deref())
    })
    .await
}

/// Mensagens sincronizadas de uma conversa (leitura). `before_ms` pagina para trás.
#[tauri::command]
#[specta::specta]
async fn chat_messages(
    core: State<'_, Core>,
    jid: String,
    before_ms: Option<f64>,
    limit: u32,
) -> Result<Vec<MessageView>, String> {
    with_db(&core, move |c| {
        ponte_sync::messages(c, &jid, before_ms.map(|b| b as i64), limit)
    })
    .await
}

/// Contatos sincronizados do celular (E01, E02).
#[tauri::command]
#[specta::specta]
async fn list_contacts(
    core: State<'_, Core>,
    query: Option<String>,
) -> Result<Vec<ContactView>, String> {
    with_db(&core, move |c| ponte_sync::contacts(c, query.as_deref())).await
}

/// Fixar, arquivar, silenciar, marcar como lida/não lida, apagar ou limpar (B02–B06): vai para o WhatsApp
/// (sincroniza com o celular) e para o banco local.
#[tauri::command]
#[specta::specta]
async fn chat_action(core: State<'_, Core>, jid: String, action: ChatAction) -> Result<(), String> {
    let engine = core
        .session
        .read()
        .await
        .engine
        .clone()
        .ok_or("nenhum motor ativo")?;
    if let ChatAction::Pin { pinned: true } = action {
        let n = with_db(&core, ponte_sync::pinned_count).await?;
        if n >= ponte_sync::MAX_PINNED {
            return Err(format!(
                "Só é possível fixar até {} conversas. Desafixe uma para fixar esta.",
                ponte_sync::MAX_PINNED
            ));
        }
    }
    engine
        .chat_action(&jid, action)
        .await
        .map_err(|e| e.to_string())
}

/// A interface chama isto depois da 1ª pintura. No modo de fumaça (`PONTE_SMOKE_OUT`), grava o tempo e encerra.
#[tauri::command]
#[specta::specta]
async fn ui_ready(app: AppHandle, core: State<'_, Core>) -> Result<(), String> {
    let ms = crate::uptime_ms();
    tracing::info!(ms, "interface pronta");
    if let Some(out) = &core.smoke_out {
        let ok = core.session.read().await.db.is_ok();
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
        .commands(tauri_specta::collect_commands![
            app_status,
            current_pairing_qr,
            request_pair_code,
            restart_engine,
            logout,
            list_chats,
            chat_messages,
            list_contacts,
            chat_action,
            ui_ready
        ])
        .events(tauri_specta::collect_events![
            ConnectionChangedEvent,
            PairingQrEvent,
            PairingQrExhaustedEvent,
            PairingCodeFailedEvent,
            ChatsChangedEvent,
            HistorySyncProgressEvent,
            SessionWipedEvent
        ])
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
            "currentPairingQr",
            "requestPairCode",
            "restartEngine",
            "logout",
            "uiReady",
            "connectionChangedEvent",
            "pairingQrEvent",
            "sessionWipedEvent",
            "listChats",
            "chatMessages",
            "listContacts",
            "chatAction",
            "chatsChangedEvent",
            "ChatSummary",
            "ConnectionState",
            "EngineKind",
        ] {
            assert!(ts.contains(needle), "bindings sem {needle}");
        }
    }

    #[test]
    fn qr_svg_renders() {
        let svg = crate::qr_svg("2@exemplo,abc").unwrap();
        assert!(svg.contains("<svg") && svg.contains("</svg>"));
    }
}
