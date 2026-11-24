//! Ponte: aplicativo desktop (Fase 2, Fundação).
//!
//! O núcleo (chave mestra, banco cifrado, motor, logs) sobe antes de qualquer janela e continua vivo com o WebView
//! destruído na bandeja (ADR 0002). A interface só lê estado via IPC tipado (tauri-specta).

mod ipc;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use ponte_core_domain::{ConnectionState, DomainEvent};
use ponte_security::MasterKey;
use ponte_store::AppDb;
use ponte_wa_adapter::WaEngine;
use ponte_wa_engine_sim::{SimulatedEngine, scripts};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
use tauri_specta::Event as _;

pub use ipc::{AppStatus, ConnectionChangedEvent, EngineKind};

static PROCESS_START: OnceLock<Instant> = OnceLock::new();

/// Estado do núcleo compartilhado com os comandos IPC.
pub struct Core {
    pub db: Result<AppDb, String>,
    pub engine: Option<Arc<dyn WaEngine>>,
    pub engine_kind: EngineKind,
    pub smoke_out: Option<PathBuf>,
    _telemetry: Mutex<Option<ponte_telemetry::TelemetryGuard>>,
}

impl Core {
    pub fn connection(&self) -> ConnectionState {
        self.engine
            .as_ref()
            .map(|e| e.state())
            .unwrap_or(ConnectionState::NotLinked)
    }
}

fn data_dir(app: &AppHandle) -> PathBuf {
    std::env::var_os("PONTE_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| app.path().app_local_data_dir().ok())
        .unwrap_or_else(|| std::env::temp_dir().join("ponte"))
}

/// Motor da Fase 2: nenhum (a vinculação real chega na Fase 3) ou o simulado, só com `PONTE_ENGINE=sim`.
fn select_engine() -> (Option<Arc<dyn WaEngine>>, EngineKind) {
    match std::env::var("PONTE_ENGINE").as_deref() {
        Ok("sim") => {
            let script = match std::env::var("PONTE_SIM_SCRIPT").as_deref() {
                Ok("pairing") => scripts::pairing_then_connected(),
                Ok("flaky") => scripts::flaky_network(),
                _ => scripts::linked(),
            };
            (
                Some(Arc::new(SimulatedEngine::new(script))),
                EngineKind::Simulated,
            )
        }
        _ => (None, EngineKind::None),
    }
}

fn boot_core(app: &AppHandle) -> Core {
    let dir = data_dir(app);
    let _ = std::fs::create_dir_all(&dir);
    let telemetry = ponte_telemetry::init(Some(&dir.join("logs")));
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        ms = uptime_ms(),
        "marco: núcleo iniciando"
    );

    let db = MasterKey::load_or_create(&dir.join("master-key.dpapi"))
        .map_err(|e| e.to_string())
        .and_then(|key| AppDb::open(&dir.join("app.db"), &key).map_err(|e| e.to_string()));
    if let Err(e) = &db {
        tracing::error!(erro = %e, "falha ao abrir o banco local");
    }
    tracing::info!(ms = uptime_ms(), "marco: chave e banco prontos");
    let (engine, engine_kind) = select_engine();
    Core {
        db,
        engine,
        engine_kind,
        smoke_out: std::env::var_os("PONTE_SMOKE_OUT").map(PathBuf::from),
        _telemetry: Mutex::new(Some(telemetry)),
    }
}

fn start_engine(app: &AppHandle) {
    let Some(engine) = app.state::<Core>().engine.clone() else {
        return;
    };
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut rx = engine.subscribe();
        if let Err(e) = engine.start().await {
            tracing::error!(erro = %e, "motor não iniciou");
            return;
        }
        loop {
            match rx.recv().await {
                Ok(DomainEvent::ConnectionChanged(s)) => {
                    tracing::info!(estado = ?s, "conexão mudou");
                    let _ = ConnectionChangedEvent(s).emit(&handle);
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    tracing::warn!(perdidos = n, "eventos atrasados")
                }
                Err(_) => break,
            }
        }
    });
}

pub(crate) fn open_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    if let Err(e) = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("Ponte")
        .inner_size(1100.0, 760.0)
        .min_inner_size(420.0, 520.0)
        .on_page_load(|_w, p| {
            let fase = match p.event() {
                tauri::webview::PageLoadEvent::Started => "página iniciada",
                tauri::webview::PageLoadEvent::Finished => "página carregada",
            };
            tracing::info!(ms = uptime_ms(), "marco: {fase}");
        })
        .build()
    {
        tracing::error!(erro = %e, "falha ao criar a janela");
    }
}

pub fn run() {
    PROCESS_START.get_or_init(Instant::now);
    let specta = ipc::specta_builder();
    #[cfg(debug_assertions)]
    if let Err(e) = ipc::export_bindings(&specta) {
        eprintln!("falha ao exportar bindings TypeScript: {e}");
    }

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            open_window(app)
        }))
        .invoke_handler(specta.invoke_handler())
        .setup(move |app| {
            specta.mount_events(app);
            app.manage(boot_core(app.handle()));
            tracing::info!(ms = uptime_ms(), "marco: núcleo pronto");

            let show = MenuItem::with_id(app, "show", "Mostrar o Ponte", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            let mut tray = TrayIconBuilder::with_id("ponte")
                .tooltip("Ponte")
                .menu(&menu)
                .show_menu_on_left_click(false);
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.on_menu_event(|app, ev| match ev.id.as_ref() {
                "show" => open_window(app),
                "quit" => app.exit(0),
                _ => {}
            })
            .on_tray_icon_event(|tray, ev| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = ev
                {
                    open_window(tray.app_handle());
                }
            })
            .build(app)?;

            tracing::info!(ms = uptime_ms(), "marco: bandeja pronta");
            start_engine(app.handle());
            if !std::env::args().any(|a| a == "--minimized") {
                open_window(app.handle());
            }
            tracing::info!(ms = uptime_ms(), "marco: janela criada");
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("falha ao iniciar o Tauri");

    app.run(|_app, event| {
        // Fechar a janela destrói o WebView; o núcleo continua na bandeja (ADR 0002). Só "Sair" encerra.
        if let RunEvent::ExitRequested {
            api, code: None, ..
        } = event
        {
            api.prevent_exit();
        }
    });
}

pub(crate) fn uptime_ms() -> u128 {
    PROCESS_START
        .get()
        .map(|t| t.elapsed().as_millis())
        .unwrap_or(0)
}
