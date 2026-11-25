//! Ponte: aplicativo desktop.
//!
//! O núcleo (chave mestra, banco cifrado, motor, logs) sobe antes de qualquer janela e continua vivo com o WebView
//! destruído na bandeja (ADR 0002). A interface só lê estado e pede ações via IPC tipado (tauri-specta).

mod appearance;
mod ipc;
mod limits;
mod media;
mod outbox;
mod session;
mod voice;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use ponte_core_domain::{ConnectionState, DomainEvent};
use ponte_wa_adapter::{EngineError, WaEngine};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
use tauri_specta::Event as _;

use ipc::{
    ActivityEvent, ChatsChangedEvent, HistorySyncProgressEvent, PairingCodeFailedEvent, PairingQr,
    PairingQrEvent, PairingQrExhaustedEvent, SessionWipedEvent,
};
pub use ipc::{AppStatus, ConnectionChangedEvent, EngineKind};

static PROCESS_START: OnceLock<Instant> = OnceLock::new();

/// Estado do núcleo compartilhado com os comandos IPC.
pub struct Core {
    pub dir: PathBuf,
    pub session: tokio::sync::RwLock<session::Session>,
    pub engine_kind: EngineKind,
    pub last_qr: Mutex<Option<PairingQr>>,
    /// Há um aviso "conversas mudaram" agendado (agrupamento de rajadas).
    pub chats_dirty: std::sync::atomic::AtomicBool,
    /// Acorda a fila de saída na hora (mensagem nova).
    pub outbox_wake: Arc<tokio::sync::Notify>,
    /// Laço da fila de saída do motor atual (um só por vez).
    pub outbox_task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    /// Mensagem de voz sendo gravada (uma por vez).
    pub voice: Mutex<Option<voice::VoiceRecorder>>,
    pub smoke_out: Option<PathBuf>,
    _telemetry: Mutex<Option<ponte_telemetry::TelemetryGuard>>,
}

fn data_dir(app: &AppHandle) -> PathBuf {
    std::env::var_os("PONTE_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| app.path().app_local_data_dir().ok())
        .unwrap_or_else(|| std::env::temp_dir().join("ponte"))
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
    let engine_kind = session::engine_kind_from_env();
    let s = session::open(&dir, engine_kind);
    tracing::info!(ms = uptime_ms(), motor = ?engine_kind, "marco: chave e banco prontos");
    Core {
        dir,
        session: tokio::sync::RwLock::new(s),
        engine_kind,
        last_qr: Mutex::new(None),
        chats_dirty: std::sync::atomic::AtomicBool::new(false),
        outbox_wake: Arc::new(tokio::sync::Notify::new()),
        outbox_task: Mutex::new(None),
        voice: Mutex::new(None),
        smoke_out: std::env::var_os("PONTE_SMOKE_OUT").map(PathBuf::from),
        _telemetry: Mutex::new(Some(telemetry)),
    }
}

/// SVG do QR de vinculação. O conteúdo é um segredo: nunca vai para log.
pub(crate) fn qr_svg(payload: &str) -> Result<String, String> {
    let code = qrcode::QrCode::new(payload.as_bytes()).map_err(|e| e.to_string())?;
    Ok(code
        .render::<qrcode::render::svg::Color<'_>>()
        .min_dimensions(264, 264)
        .quiet_zone(true)
        .dark_color(qrcode::render::svg::Color("#111111"))
        .light_color(qrcode::render::svg::Color("#ffffff"))
        .build())
}

type EngineStart =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), EngineError>> + Send>>;

/// Inicia o motor e encaminha os eventos dele para a interface.
///
/// Devolve um futuro em `Box` com `Send` explícito: o encaminhador chama `wipe_and_restart`, que chama esta função
/// de novo (motor novo após desvinculação), e sem o `Box` o compilador não consegue provar `Send` no tipo recursivo.
pub(crate) fn start_engine(app: &AppHandle, engine: Arc<dyn WaEngine>) -> EngineStart {
    let handle = app.clone();
    Box::pin(async move { start_engine_inner(handle, engine).await })
}

async fn start_engine_inner(
    handle: AppHandle,
    engine: Arc<dyn WaEngine>,
) -> Result<(), EngineError> {
    let mut rx = engine.subscribe();
    engine.start().await?;
    start_outbox(&handle, engine.clone()).await;
    tauri::async_runtime::spawn(async move {
        loop {
            let ev = match rx.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    tracing::warn!(perdidos = n, "eventos atrasados");
                    continue;
                }
                Err(_) => break,
            };
            match ev {
                DomainEvent::ConnectionChanged(s) => {
                    tracing::info!(estado = ?s, "conexão mudou");
                    let core = handle.state::<Core>();
                    if !matches!(s, ConnectionState::Pairing | ConnectionState::NotLinked) {
                        *core.last_qr.lock().unwrap_or_else(|p| p.into_inner()) = None;
                    }
                    let _ = ConnectionChangedEvent(s.clone()).emit(&handle);
                    if s == ConnectionState::Connected {
                        // Conectou: "online" só se a janela está em uso (como o WhatsApp Web).
                        let focused = handle
                            .get_webview_window("main")
                            .and_then(|w| w.is_focused().ok())
                            .unwrap_or(false);
                        let e = handle.state::<Core>().session.read().await.engine.clone();
                        if let Some(e) = e {
                            let _ = e.set_presence(focused).await;
                        }
                    }
                    if s == ConnectionState::LoggedOut {
                        wipe_and_restart(&handle).await;
                        break; // o motor novo tem o próprio encaminhador
                    }
                }
                DomainEvent::PairingQr {
                    code,
                    valid_for_secs,
                } => {
                    // Só a validade vai para o log; o conteúdo do QR é segredo.
                    tracing::info!(valid_for_secs, "QR de vinculação recebido");
                    match qr_svg(code.expose()) {
                        Ok(svg) => {
                            let qr = PairingQr {
                                svg,
                                valid_for_secs,
                            };
                            *handle
                                .state::<Core>()
                                .last_qr
                                .lock()
                                .unwrap_or_else(|p| p.into_inner()) = Some(qr.clone());
                            let _ = PairingQrEvent(qr).emit(&handle);
                        }
                        Err(e) => tracing::error!(erro = %e, "falha ao desenhar o QR"),
                    }
                }
                DomainEvent::PairingQrExhausted => {
                    *handle
                        .state::<Core>()
                        .last_qr
                        .lock()
                        .unwrap_or_else(|p| p.into_inner()) = None;
                    let _ = PairingQrExhaustedEvent.emit(&handle);
                }
                DomainEvent::PairingCodeFailed { retry_in_secs } => {
                    let _ = PairingCodeFailedEvent { retry_in_secs }.emit(&handle);
                }
                DomainEvent::ChatsChanged => {
                    // Agrupa rajadas (histórico chega em muitos blocos): no máximo um aviso a cada 150 ms.
                    let core = handle.state::<Core>();
                    if !core
                        .chats_dirty
                        .swap(true, std::sync::atomic::Ordering::AcqRel)
                    {
                        let h = handle.clone();
                        tauri::async_runtime::spawn(async move {
                            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                            h.state::<Core>()
                                .chats_dirty
                                .store(false, std::sync::atomic::Ordering::Release);
                            let _ = ChatsChangedEvent.emit(&h);
                            // Mídias apagadas na conversa saem do disco.
                            media::sweep_trash(&h.state::<Core>()).await;
                        });
                    }
                }
                DomainEvent::HistorySyncProgress { percent } => {
                    let _ = HistorySyncProgressEvent { percent }.emit(&handle);
                }
                DomainEvent::Activity {
                    chat,
                    sender,
                    activity,
                } => {
                    let _ = ActivityEvent {
                        chat: chat.expose().to_owned(),
                        sender: sender.map(|s| s.expose().to_owned()),
                        activity,
                    }
                    .emit(&handle);
                }
                DomainEvent::PairingCode { .. } | DomainEvent::PairingSucceeded => {}
            }
        }
    });
    Ok(())
}

/// (Re)inicia o laço da fila de saída para o motor atual. O anterior, se houver, é encerrado: dois laços
/// mandariam a mesma mensagem duas vezes (sem duplicar no destinatário, mas à toa).
async fn start_outbox(app: &AppHandle, engine: Arc<dyn WaEngine>) {
    let core = app.state::<Core>();
    let Ok(db) = core.session.read().await.db.clone() else {
        return;
    };
    let h = app.clone();
    let changed: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
        let _ = ChatsChangedEvent.emit(&h);
    });
    let media = core
        .session
        .read()
        .await
        .key
        .clone()
        .map(|k| (media::media_dir(&core), k));
    let task = tauri::async_runtime::spawn(outbox::run(
        db,
        engine,
        core.outbox_wake.clone(),
        changed,
        media,
    ));
    if let Some(old) = core
        .outbox_task
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .replace(task)
    {
        old.abort();
    }
}

/// A05: a conta foi desvinculada (pelo celular ou pelo app). Apaga chave e bancos e começa uma vinculação nova.
async fn wipe_and_restart(app: &AppHandle) {
    let t0 = Instant::now();
    let core = app.state::<Core>();
    let new_engine = {
        let mut s = core.session.write().await;
        if let Some(e) = s.engine.take() {
            let _ = e.stop().await;
        }
        s.db = Err("sessão encerrada".into()); // fecha o pool antes de apagar os arquivos
        match session::wipe(&core.dir) {
            Ok(removed) => tracing::info!(arquivos = removed.len(), "dados da conta apagados"),
            Err(e) => tracing::error!(erro = %e, "falha ao apagar dados da conta"),
        }
        *s = session::open(&core.dir, core.engine_kind);
        s.engine.clone()
    };
    tracing::info!(
        ms = t0.elapsed().as_millis() as u64,
        "sessão recriada após desvinculação"
    );
    let _ = SessionWipedEvent.emit(app);
    if let Some(e) = new_engine
        && let Err(err) = start_engine(app, e).await
    {
        tracing::error!(erro = %err, "motor novo não iniciou");
    }
}

pub(crate) fn open_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
        return;
    }
    if let Err(e) = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("Ponte Messenger")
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
        .on_window_event(|window, event| {
            // Janela fechada para a bandeja: "indisponível".
            if let tauri::WindowEvent::Destroyed = event {
                let app = window.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    let e = app.state::<Core>().session.read().await.engine.clone();
                    if let Some(e) = e {
                        let _ = e.set_presence(false).await;
                    }
                });
            }
        })
        .register_asynchronous_uri_scheme_protocol("media", |ctx, req, responder| {
            media::handle(ctx.app_handle().clone(), req, responder)
        })
        .setup(move |app| {
            specta.mount_events(app);
            app.manage(boot_core(app.handle()));
            tracing::info!(ms = uptime_ms(), "marco: núcleo pronto");

            let show =
                MenuItem::with_id(app, "show", "Mostrar o Ponte Messenger", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            let mut tray = TrayIconBuilder::with_id("ponte")
                .tooltip("Ponte Messenger")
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

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let engine = handle.state::<Core>().session.read().await.engine.clone();
                if let Some(e) = engine
                    && let Err(err) = start_engine(&handle, e).await
                {
                    tracing::error!(erro = %err, "motor não iniciou");
                }
            });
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
