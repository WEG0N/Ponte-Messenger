//! Spike S5 — orçamento de RAM do Tauri 2 + WebView2.
//!
//! Com `S5_AUTO=1`, o app executa sozinho um roteiro fixo e grava marcos de fase em `S5_PHASES`
//! (JSON Lines). O `measure.ps1` amostra a árvore de processos e cruza as amostras com os marcos.
//!
//! Roteiro: abre janela → 1ª pintura → ocioso → rola as 5 000 conversas → ocioso →
//! destrói o WebView (bandeja) → ocioso → recria a janela → ocioso → sai.
//! O "núcleo" (thread de batimento) continua rodando o tempo todo, com ou sem janela.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};

const TOTAL_CHATS: u32 = 5_000;

#[derive(Serialize, Clone)]
struct Chat {
    id: u32,
    name: String,
    preview: String,
    time: String,
    unread: u32,
}

struct Core {
    chats: Vec<Chat>,
    heartbeat: AtomicU64,
    signals: Mutex<Sender<&'static str>>,
}

fn synthetic_chats() -> Vec<Chat> {
    // Dados sintéticos só para medir custo de renderização (não é dado de produto).
    (0..TOTAL_CHATS)
        .map(|i| Chat {
            id: i,
            name: format!("Conversa de teste {i:04}"),
            preview: format!("Prévia da última mensagem da conversa {i}, com um texto de tamanho típico"),
            time: format!("{:02}:{:02}", (i / 60) % 24, i % 60),
            unread: if i % 7 == 0 { i % 13 } else { 0 },
        })
        .collect()
}

fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis()
}

fn mark(core: &Core, phase: &str) {
    let Ok(path) = std::env::var("S5_PHASES") else { return };
    let hb = core.heartbeat.load(Ordering::Relaxed);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, r#"{{"t_ms":{},"phase":"{}","heartbeat":{}}}"#, now_ms(), phase, hb);
    }
}

fn open_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let core = app.state::<Arc<Core>>().inner().clone();
    let c2 = core.clone();
    let res = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("S5 — orçamento de RAM")
        .inner_size(1100.0, 760.0)
        .on_page_load(move |_w, p| {
            let ev = match p.event() {
                tauri::webview::PageLoadEvent::Started => "pagina_iniciada",
                tauri::webview::PageLoadEvent::Finished => "pagina_carregada",
            };
            mark(&c2, ev);
        })
        .build();
    match res {
        Ok(_) => mark(&core, "janela_construida"),
        Err(e) => mark(&core, &format!("ERRO_janela: {}", e.to_string().replace('"', "'"))),
    }
}

/// Fechar a janela para a bandeja = destruir o WebView (o processo e o núcleo continuam).
fn destroy_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.destroy();
    }
}

#[tauri::command]
fn chats_total(core: State<Arc<Core>>) -> usize {
    core.chats.len()
}

#[tauri::command]
fn chats_page(core: State<Arc<Core>>, offset: usize, limit: usize) -> Vec<Chat> {
    core.chats.iter().skip(offset).take(limit.min(500)).cloned().collect()
}

#[tauri::command]
fn ui_ready(core: State<Arc<Core>>) {
    let _ = core.signals.lock().unwrap().send("ui_ready");
}

#[tauri::command]
fn js_log(core: State<Arc<Core>>, msg: String) {
    let safe: String = msg.chars().filter(|c| *c != '"' && *c != '\\' && !c.is_control()).collect();
    mark(&core, &format!("js: {safe}"));
}

#[tauri::command]
fn scroll_done(core: State<Arc<Core>>) {
    let _ = core.signals.lock().unwrap().send("scroll_done");
}

fn wait_for(rx: &Receiver<&'static str>, what: &str, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(s) if s == what => return true,
            Ok(_) => continue,
            Err(_) => return false,
        }
    }
    false
}

fn run_scenario(app: AppHandle, core: Arc<Core>, rx: Receiver<&'static str>) {
    let idle = |s: u64| std::thread::sleep(Duration::from_secs(s));
    mark(&core, "processo_iniciado");
    if !wait_for(&rx, "ui_ready", Duration::from_secs(30)) {
        mark(&core, "ERRO_sem_ui_ready");
    }
    mark(&core, "ui_pronta");
    idle(15);
    mark(&core, "fim_ocioso_lista_inicial");

    let _ = app.emit("scroll-all", ());
    if !wait_for(&rx, "scroll_done", Duration::from_secs(120)) {
        mark(&core, "ERRO_sem_scroll_done");
    }
    mark(&core, "lista_5000_rolada");
    idle(15);
    mark(&core, "fim_ocioso_lista_5000");

    let h = app.clone();
    let _ = app.run_on_main_thread(move || destroy_window(&h));
    mark(&core, "webview_destruido");
    idle(30);
    mark(&core, "fim_bandeja");

    let h = app.clone();
    let _ = app.run_on_main_thread(move || open_window(&h));
    if !wait_for(&rx, "ui_ready", Duration::from_secs(30)) {
        mark(&core, "ERRO_sem_ui_ready_reaberta");
    }
    mark(&core, "janela_recriada");
    idle(15);
    mark(&core, "fim_ocioso_reaberta");
    app.exit(0);
}

fn main() {
    let (tx, rx) = channel();
    let core = Arc::new(Core {
        chats: synthetic_chats(),
        heartbeat: AtomicU64::new(0),
        signals: Mutex::new(tx),
    });
    let auto = std::env::var("S5_AUTO").is_ok_and(|v| v == "1");

    let app = tauri::Builder::default()
        .manage(core.clone())
        .invoke_handler(tauri::generate_handler![chats_total, chats_page, ui_ready, scroll_done, js_log])
        .setup(move |app| {
            let show = MenuItem::with_id(app, "show", "Mostrar", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            TrayIconBuilder::with_id("tray")
                .icon(app.default_window_icon().unwrap().clone())
                .tooltip("S5")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id.as_ref() {
                    "show" => open_window(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                        open_window(tray.app_handle());
                    }
                })
                .build(app)?;

            // "Núcleo": batimento a cada segundo, independente de haver janela.
            let h = app.handle().clone();
            let c = core.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(Duration::from_secs(1));
                let n = c.heartbeat.fetch_add(1, Ordering::Relaxed) + 1;
                let _ = h.emit("core-heartbeat", n);
            });

            open_window(app.handle());
            if auto {
                let h = app.handle().clone();
                let c = core.clone();
                std::thread::spawn(move || run_scenario(h, c, rx));
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("falha ao iniciar o Tauri");

    app.run(|_app, event| {
        // Fechar a última janela NÃO encerra o app: ele fica na bandeja.
        if let RunEvent::ExitRequested { api, code, .. } = event {
            if code.is_none() {
                api.prevent_exit();
            }
        }
    });
}
