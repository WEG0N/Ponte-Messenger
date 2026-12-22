//! Ponte: aplicativo desktop.
//!
//! O núcleo (chave mestra, banco cifrado, motor, logs) sobe antes de qualquer janela e continua vivo com o WebView
//! destruído na bandeja (ADR 0002). A interface só lê estado e pede ações via IPC tipado (tauri-specta).

mod appearance;
mod applock;
mod calendar;
mod calls;
mod capture;
mod channels;
mod communities;
mod contact;
mod devices;
mod docpreview;
mod dragout;
mod external;
#[cfg(test)]
mod fuzz_tests;
mod groups;
mod hotkey;
mod ipc;
mod jumplist;
mod limits;
mod link_preview;
mod location;
mod media;
mod notify;
mod outbox;
mod pins;
mod polls;
mod popout;
mod prefs;
mod presentation;
mod privacy;
mod profile;
mod profiles;
mod reports;
mod scheduled;
mod session;
mod share;
mod snapshots;
mod status;
mod stickers;
mod storage;
mod timers;
mod transcribe;
mod translate;
mod tray;
mod ui_lang;
mod updater;
mod voice;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

use ponte_core_domain::{ConnectionState, DomainEvent};
use ponte_wa_adapter::{EngineError, WaEngine};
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
    /// Os QR desta vinculação acabaram e a biblioteca encerrou a conexão; volta a `false` com o próximo QR.
    pub qr_exhausted: std::sync::atomic::AtomicBool,
    /// Mudanças em conversas ainda não avisadas à interface; acima de zero, há um aviso marcado.
    pub chats_dirty: std::sync::atomic::AtomicU32,
    /// Espera atual (ms) antes de avisar a interface; cresce só em rajadas ([`group_delay`]).
    pub chats_delay: std::sync::atomic::AtomicU32,
    /// Acorda a fila de saída na hora (mensagem nova).
    pub outbox_wake: Arc<tokio::sync::Notify>,
    /// Laço da fila de saída do motor atual (um só por vez).
    pub outbox_task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    /// Conversa aberta na tela (sem aviso para ela com a janela em foco).
    pub active_chat: Mutex<Option<String>>,
    /// Mensagens novas por conversa desde a última leitura (contagem no aviso).
    pub unread_toasts: Mutex<std::collections::HashMap<String, u32>>,
    /// Ações vindas dos avisos.
    pub notify_tx: Mutex<Option<tokio::sync::mpsc::UnboundedSender<notify::ToastAction>>>,
    /// Conversa a abrir quando a janela terminar de carregar (clique num aviso com a janela fechada).
    pub pending_open: Mutex<Option<String>>,
    /// Arquivos vindos do "Enviar para" do Windows (M06), esperando a escolha da conversa.
    pub pending_share: Mutex<Vec<String>>,
    /// Mensagem de voz sendo gravada (uma por vez).
    pub voice: Mutex<Option<voice::VoiceRecorder>>,
    pub smoke_out: Option<PathBuf>,
    _telemetry: Mutex<Option<ponte_telemetry::TelemetryGuard>>,
}

/// Pasta da conta em uso (A10: cada conta deste computador tem a sua).
fn data_dir(app: &AppHandle) -> PathBuf {
    let root = profiles::root(app);
    profiles::dir_of(&root, profiles::active(&root))
}

fn boot_core(app: &AppHandle) -> Core {
    // Um provedor de criptografia do rustls para o processo todo, antes de qualquer conexão: na 0.1.17 a conexão
    // com o WhatsApp falhou por ~30 s com "No rustls crypto provider configured" até outra parte instalar um.
    link_preview::install_tls_provider();
    let dir = data_dir(app);
    let _ = std::fs::create_dir_all(&dir);
    applock::init(&dir);
    let telemetry = ponte_telemetry::init(Some(&dir.join("logs")));
    reports::install_crash_hook(&dir);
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
        qr_exhausted: std::sync::atomic::AtomicBool::new(false),
        chats_dirty: std::sync::atomic::AtomicU32::new(0),
        chats_delay: std::sync::atomic::AtomicU32::new(GROUP_MIN_MS),
        outbox_wake: Arc::new(tokio::sync::Notify::new()),
        outbox_task: Mutex::new(None),
        voice: Mutex::new(None),
        active_chat: Mutex::new(None),
        unread_toasts: Mutex::new(std::collections::HashMap::new()),
        notify_tx: Mutex::new(None),
        pending_open: Mutex::new(None),
        pending_share: Mutex::new(Vec::new()),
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
    // Avisos do Windows num trabalho à parte: cada um consulta o banco e o sistema, e numa rajada isso atrasava o
    // estado da conexão e as chamadas. O que chega enquanto um lote é mostrado vira um aviso só por conversa.
    let (news, mut news_rx) =
        tokio::sync::mpsc::unbounded_channel::<Vec<ponte_core_domain::NewMessage>>();
    let h = handle.clone();
    tauri::async_runtime::spawn(async move {
        let mut lists = Vec::new();
        while news_rx.recv_many(&mut lists, 1_024).await > 0 {
            notify_new(&h, lists.drain(..).flatten().collect()).await;
        }
    });
    // Fraca: o encaminhador termina quando o motor deixa de existir.
    let current = Arc::downgrade(&engine);
    drop(engine);
    tauri::async_runtime::spawn(async move {
        let mut shown: Option<ConnectionState> = None;
        loop {
            let ev = match rx.recv().await {
                Ok(ev) => ev,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    tracing::warn!(perdidos = n, "eventos atrasados");
                    // O que se perdeu pode ser a mudança de estado: confere com o motor e recarrega as conversas.
                    chats_changed(&handle);
                    match current.upgrade().map(|e| e.state()) {
                        Some(s) if shown.as_ref() != Some(&s) => DomainEvent::ConnectionChanged(s),
                        _ => continue,
                    }
                }
                Err(_) => break,
            };
            match ev {
                DomainEvent::ConnectionChanged(s) => {
                    // Já mostrado ao conferir o estado depois de um atraso.
                    if shown.as_ref() == Some(&s) {
                        continue;
                    }
                    shown = Some(s.clone());
                    tracing::info!(estado = ?s, "conexão mudou");
                    let core = handle.state::<Core>();
                    if !matches!(s, ConnectionState::Pairing | ConnectionState::NotLinked) {
                        *core.last_qr.lock().unwrap_or_else(|p| p.into_inner()) = None;
                    }
                    let _ = ConnectionChangedEvent(s.clone()).emit(&handle);
                    tray::set_connection(&handle, &s);
                    if s == ConnectionState::Connected {
                        let h = handle.clone();
                        tauri::async_runtime::spawn(async move {
                            let core = h.state::<Core>();
                            let engine = core.session.read().await.engine.clone();
                            if let Some(e) = engine {
                                if let Some(jid) = e.own_jid().await {
                                    profile::remember_own_jid(&core, jid).await;
                                }
                                ipc::merge_known_lids(&h, &core, e.as_ref()).await;
                            }
                        });
                        // Conectou: "online" só se a janela está em uso (como o WhatsApp Web).
                        let focused = handle
                            .get_webview_window("main")
                            .and_then(|w| w.is_focused().ok())
                            .unwrap_or(false);
                        let h = handle.clone();
                        tauri::async_runtime::spawn(async move {
                            let e = h.state::<Core>().session.read().await.engine.clone();
                            if let Some(e) = e {
                                let _ = e.set_presence(focused).await;
                            }
                        });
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
                    handle
                        .state::<Core>()
                        .qr_exhausted
                        .store(false, std::sync::atomic::Ordering::Release);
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
                    tracing::info!("QR de vinculação esgotado; espera \"Gerar novo QR\"");
                    handle
                        .state::<Core>()
                        .qr_exhausted
                        .store(true, std::sync::atomic::Ordering::Release);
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
                DomainEvent::ChatsChanged => chats_changed(&handle),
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
                DomainEvent::NewMessages(list) => {
                    let _ = news.send(list);
                }
                DomainEvent::IncomingCall {
                    call_id,
                    from,
                    video,
                    group,
                } => {
                    let core = handle.state::<Core>();
                    calls::on_incoming(
                        &handle,
                        &core,
                        call_id,
                        from.expose().to_owned(),
                        video,
                        group.map(|g| g.expose().to_owned()),
                    )
                    .await;
                }
                DomainEvent::CallState { call_id, phase } => {
                    calls::on_state(&handle, &call_id, phase)
                }
                DomainEvent::CallParticipants {
                    call_id,
                    participants,
                } => {
                    let core = handle.state::<Core>();
                    let list = participants
                        .into_iter()
                        .map(|(j, s)| (j.expose().to_owned(), s))
                        .collect();
                    calls::on_participants(&handle, &core, &call_id, list).await;
                }
                DomainEvent::CallVideo {
                    call_id,
                    peer_video,
                    upgrade_request,
                } => calls::on_video(&handle, &call_id, peer_video, upgrade_request),
                DomainEvent::CallReaction {
                    call_id,
                    participant,
                    emoji,
                } => {
                    let core = handle.state::<Core>();
                    let j = participant.expose().to_owned();
                    calls::on_participant_flag(
                        &handle,
                        &core,
                        &call_id,
                        j,
                        calls::Flag::Reaction(emoji),
                    )
                    .await;
                }
                DomainEvent::CallSpeaker {
                    call_id,
                    participant,
                } => {
                    calls::on_speaker(
                        &handle,
                        &call_id,
                        participant.map(|j| j.expose().to_owned()),
                    );
                }
                DomainEvent::CallQuality { call_id, level } => {
                    calls::on_quality(&handle, &call_id, level);
                }
                DomainEvent::CallHand {
                    call_id,
                    participant,
                    raised,
                } => {
                    let core = handle.state::<Core>();
                    let j = participant.expose().to_owned();
                    calls::on_participant_flag(
                        &handle,
                        &core,
                        &call_id,
                        j,
                        calls::Flag::Hand(raised),
                    )
                    .await;
                }
                DomainEvent::CallScreenShare {
                    call_id,
                    participant,
                    sharing,
                } => {
                    let core = handle.state::<Core>();
                    let j = participant.expose().to_owned();
                    calls::on_participant_flag(
                        &handle,
                        &core,
                        &call_id,
                        j,
                        calls::Flag::Sharing(sharing),
                    )
                    .await;
                }
                DomainEvent::AccountSetting { key, value } => {
                    let core = handle.state::<Core>();
                    privacy::on_account_setting(&handle, &core, key, value).await;
                }
                DomainEvent::CallWaitingRoom {
                    call_id,
                    admin,
                    approval,
                    waiting,
                } => {
                    let core = handle.state::<Core>();
                    let list = waiting.into_iter().map(|j| j.expose().to_owned()).collect();
                    calls::on_waiting(&handle, &core, &call_id, admin, approval, list).await;
                }
                DomainEvent::PairingCode { .. } | DomainEvent::PairingSucceeded => {}
            }
        }
    });
    Ok(())
}

/// Menor e maior espera (ms) entre dois avisos de "conversas mudaram" à interface.
const GROUP_MIN_MS: u32 = 150;
const GROUP_MAX_MS: u32 = 1_000;

/// Espera do próximo aviso, dado o anterior e quantas mudanças ele juntou. No uso normal fica em 150 ms; numa rajada
/// (a sincronização ao conectar) cresce até 1 s, para a interface não reler as conversas sete vezes por segundo.
fn group_delay(prev_ms: u32, changes: u32) -> u32 {
    if changes >= 5 {
        (prev_ms * 2).min(GROUP_MAX_MS)
    } else {
        GROUP_MIN_MS
    }
}

/// Avisa a interface que conversas mudaram, juntando as mudanças próximas.
fn chats_changed(app: &AppHandle) {
    use std::sync::atomic::Ordering::AcqRel;
    let core = app.state::<Core>();
    if core.chats_dirty.fetch_add(1, AcqRel) > 0 {
        return; // já há um aviso marcado
    }
    let delay = core.chats_delay.load(std::sync::atomic::Ordering::Acquire);
    let h = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(delay.into())).await;
        let core = h.state::<Core>();
        let changes = core.chats_dirty.swap(0, AcqRel);
        core.chats_delay.store(
            group_delay(delay, changes),
            std::sync::atomic::Ordering::Release,
        );
        let _ = ChatsChangedEvent.emit(&h);
        update_badge(&h).await;
        // Mídias apagadas na conversa saem do disco.
        media::sweep_trash(&core).await;
    });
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

/// Avisos de mensagens novas (Fase 7). Sem aviso para: a conversa aberta com a janela em foco, conversas
/// silenciadas ou arquivadas, e mensagens desta conta. Um aviso por conversa, com a contagem.
async fn notify_new(app: &AppHandle, list: Vec<ponte_core_domain::NewMessage>) {
    let core = app.state::<Core>();
    let focused = app
        .get_webview_window("main")
        .and_then(|w| w.is_focused().ok())
        .unwrap_or(false);
    let active = core
        .active_chat
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    let mut per_chat: std::collections::BTreeMap<String, u32> = Default::default();
    for m in list {
        *per_chat.entry(m.chat.expose().to_owned()).or_default() += 1;
    }
    let now = ponte_wa_adapter::now_ms() as f64;
    for (chat, n) in per_chat {
        if focused && active.as_deref() == Some(chat.as_str()) {
            continue;
        }
        let c2 = chat.clone();
        let info = ipc::with_db(&core, move |c| {
            Ok((
                ponte_sync::chat_summary(c, &c2)?,
                ponte_sync::messages(c, &c2, None, 1)?.pop(),
                ponte_sync::dnd_exception(c, &c2)?,
            ))
        })
        .await;
        let Ok((Some(s), Some(last), always)) = info else {
            continue;
        };
        let mut prefs = prefs::load(&core.dir);
        // App travado: o aviso não mostra o texto (K09).
        if applock::is_locked() {
            prefs.notify_preview = false;
        }
        if !prefs::notifies(&prefs, s.kind == ponte_core_domain::chat::ChatKind::Group)
            || (!always
                && prefs::dnd_now(&prefs, ponte_wa_adapter::now_ms(), prefs::local_minute()))
        {
            continue;
        }
        let muted = s.muted_until_ms == -1.0 || s.muted_until_ms > now;
        // Menção a esta conta avisa mesmo com o grupo silenciado, como no app oficial (C10). "@todos" também, a
        // menos que a pessoa tenha desligado isso neste grupo.
        let quiet_all = prefs.quiet_everyone.contains(&chat);
        let mentions_me = last
            .mentions
            .iter()
            .any(|m| m.me && !(quiet_all && m.token == ponte_core_domain::chat::MENTION_ALL));
        if s.archived || (muted && !mentions_me) || last.from_me {
            continue;
        }
        let count = {
            let mut m = core.unread_toasts.lock().unwrap_or_else(|p| p.into_inner());
            let e = m.entry(chat.clone()).or_default();
            *e += n;
            *e
        };
        let mut preview = last
            .body
            .clone()
            .or(last.placeholder.clone())
            .unwrap_or_else(|| ui_lang::tr("Mensagem").into());
        // "@5511…" no texto vira "@Nome" no aviso.
        for m in &last.mentions {
            preview = preview.replace(&format!("@{}", m.token), &format!("@{}", m.name));
        }
        // Trancada (B10): o aviso não diz de quem nem o quê, e não abre a conversa.
        if s.locked {
            preview = ui_lang::tr("Nova mensagem").into();
        }
        let body = if s.locked {
            preview
        } else if s.kind == ponte_core_domain::chat::ChatKind::Group {
            format!(
                "{}: {preview}",
                last.sender_name.as_deref().unwrap_or(ui_lang::tr("Alguém"))
            )
        } else {
            preview
        };
        // Foto da conversa no aviso; nunca na trancada nem com o app travado.
        let image = if s.locked || applock::is_locked() {
            None
        } else {
            toast_image(&core, &chat).await
        };
        let tx = core
            .notify_tx
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        #[cfg(windows)]
        if let Some(tx) = tx {
            let toast = notify::Toast {
                chat: if s.locked {
                    notify::LOCKED_CHAT.into()
                } else {
                    chat
                },
                title: if s.locked {
                    "Ponte Messenger".into()
                } else {
                    s.title
                },
                body: prefs::toast_body(&prefs, body),
                count,
                silent: !prefs.notify_sound,
                tone: prefs::tone_src(&prefs.notify_tone),
                image,
            };
            let r = tauri::async_runtime::spawn_blocking(move || notify::show(&toast, tx)).await;
            if let Ok(Err(e)) = r {
                tracing::warn!(erro = %e, "aviso não exibido");
            }
        }
    }
}

/// Pasta das fotos decifradas para os avisos: fica dentro da pasta de mídia, que é apagada ao desconectar, e é
/// esvaziada a cada abertura do app.
fn toast_image_dir(dir: &std::path::Path) -> PathBuf {
    dir.join("media").join("avisos")
}

/// Foto da conversa para o aviso: a já guardada (sem buscar na rede), decifrada uma vez por abertura do app.
async fn toast_image(core: &Core, chat: &str) -> Option<PathBuf> {
    let j = chat.to_owned();
    let file = ipc::with_db(core, move |c| ponte_sync::avatar_file(c, &j))
        .await
        .ok()??;
    if !media::valid_file_name(&file) {
        return None;
    }
    let key = core.session.read().await.key.clone()?;
    let src = media::media_dir(core).join(&file);
    let dest = toast_image_dir(&core.dir).join(format!("{file}.jpg"));
    tauri::async_runtime::spawn_blocking(move || -> Option<PathBuf> {
        use std::io::Read as _;
        if dest.exists() {
            return Some(dest);
        }
        let mut f = ponte_security::media_file::EncFile::open(&src, &key, &file).ok()?;
        let mut bytes = vec![];
        f.read_to_end(&mut bytes).ok()?;
        std::fs::create_dir_all(dest.parent()?).ok()?;
        std::fs::write(&dest, bytes).ok()?;
        Some(dest)
    })
    .await
    .ok()?
}

/// Abrir uma conversa a pedido de fora da janela (aviso, lista da barra de tarefas): a interface abre quando estiver
/// pronta (`pending_open`) ou na hora, pelo evento.
fn open_chat_request(app: &AppHandle, chat: String) {
    *app.state::<Core>()
        .pending_open
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = Some(chat.clone());
    open_window(app);
    let _ = ipc::OpenChatEvent { jid: chat }.emit(app);
}

/// O que o usuário fez num aviso.
async fn on_toast(app: AppHandle, act: notify::ToastAction) {
    use notify::ToastAction as A;
    match act {
        A::Open { chat } if chat == notify::LOCKED_CHAT => open_window(&app),
        A::Open { chat } => open_chat_request(&app, chat),
        A::Reply { chat, .. } | A::Read { chat } if chat == notify::LOCKED_CHAT => {
            open_window(&app)
        }
        // App travado (K09): responder ou marcar como lida pelo aviso só abre a janela para destravar.
        A::Reply { .. } | A::Read { .. } if applock::is_locked() => open_window(&app),
        A::Reply { chat, text } => {
            if let Err(e) = ipc::send_text(
                app.clone(),
                app.state::<Core>(),
                chat.clone(),
                text,
                None,
                None,
                None,
            )
            .await
            {
                tracing::warn!(erro = %e, "resposta pelo aviso falhou");
            }
            let _ = ipc::mark_chat_read(app.clone(), app.state::<Core>(), chat).await;
        }
        A::Read { chat } => {
            let _ = ipc::mark_chat_read(app.clone(), app.state::<Core>(), chat).await;
        }
        A::AcceptCall { call } => {
            open_window(&app);
            if let Err(e) = calls::accept_call(app.clone(), app.state::<Core>(), call, true).await {
                tracing::warn!(erro = %e, "atender pelo aviso falhou");
            }
        }
        A::DeclineCall { call } => {
            let _ = calls::reject_call(app.clone(), app.state::<Core>(), call).await;
        }
    }
}

/// Ponto no ícone da barra de tarefas quando há não lidas.
fn badge_dot() -> tauri::image::Image<'static> {
    let n = 16u32;
    let mut rgba = vec![0u8; (n * n * 4) as usize];
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (x as f32 - 7.5, y as f32 - 7.5);
            let d = (dx * dx + dy * dy).sqrt();
            let i = ((y * n + x) * 4) as usize;
            let px: [u8; 4] = if d <= 6.0 {
                [0x4a, 0x73, 0x47, 255]
            } else if d <= 7.5 {
                [255, 255, 255, 255]
            } else {
                [0, 0, 0, 0]
            };
            rgba[i..i + 4].copy_from_slice(&px);
        }
    }
    tauri::image::Image::new_owned(rgba, n, n)
}

/// Contador de conversas não lidas: título da janela, bandeja e barra de tarefas.
pub(crate) async fn update_badge(app: &AppHandle) {
    let core = app.state::<Core>();
    let n = ipc::with_db(&core, |c| {
        ponte_sync::list_chats(c, ponte_sync::ChatFilter::All, None)
    })
    .await
    .map(|l| l.unread_chats)
    .unwrap_or(0);
    let label = if n > 0 {
        format!("({n}) Ponte Messenger")
    } else {
        "Ponte Messenger".to_owned()
    };
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_title(&label);
        let _ = w.set_overlay_icon(if n > 0 { Some(badge_dot()) } else { None });
    }
    if let Some(t) = app.tray_by_id("ponte") {
        let tip = if n > 0 {
            format!(
                "Ponte Messenger — {n} conversa{} não lida{}",
                if n > 1 { "s" } else { "" },
                if n > 1 { "s" } else { "" }
            )
        } else {
            "Ponte Messenger".to_owned()
        };
        let _ = t.set_tooltip(Some(tip));
    }
}

/// A05: a conta foi desvinculada (pelo celular ou pelo app). Apaga chave e bancos e começa uma vinculação nova.
pub(crate) async fn wipe_and_restart(app: &AppHandle) {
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
        // Barra de título própria, na cor do tema (a interface desenha arrastar e os botões); a sombra e o
        // redimensionamento pelas bordas continuam do Windows.
        .decorations(false)
        .shadow(true)
        // Segurança: a janela só carrega o próprio app; links externos vão para o navegador (`open_external`).
        .on_navigation(|url| {
            let ok = external::internal(url);
            if !ok {
                tracing::warn!("navegação para fora do app bloqueada");
            }
            ok
        })
        .on_page_load(|w, p| {
            let fase = match p.event() {
                tauri::webview::PageLoadEvent::Started => "página iniciada",
                tauri::webview::PageLoadEvent::Finished => {
                    // Janela nova (principal ou conversa separada): segue a proteção contra capturas.
                    crate::capture::apply(w.app_handle());
                    "página carregada"
                }
            };
            tracing::info!(ms = uptime_ms(), "marco: {fase}");
        })
        .build()
    {
        tracing::error!(erro = %e, "falha ao criar a janela");
    }
}

/// Abertura de teste do pipeline (fumaça ou revisão visual), sempre com uma pasta de dados própria: roda ao lado do
/// Ponte do usuário sem a instância única e sem mexer no que é dele no Windows.
fn test_run() -> bool {
    std::env::var_os("PONTE_SMOKE_OUT").is_some()
        || std::env::var_os("PONTE_SNAPSHOT_DIR").is_some()
}

pub fn run() {
    PROCESS_START.get_or_init(Instant::now);
    // Reaberto pela troca de conta (A10): o app anterior precisa ter saído antes do teste de instância única.
    profiles::wait_previous();
    let specta = ipc::specta_builder();
    #[cfg(debug_assertions)]
    if let Err(e) = ipc::export_bindings(&specta) {
        eprintln!("falha ao exportar bindings TypeScript: {e}");
    }

    let builder = tauri::Builder::default().plugin(tauri_plugin_updater::Builder::new().build());
    // Com o Ponte do usuário aberto, as aberturas de teste só traziam a janela dele para a frente e falhavam.
    let builder = if test_run() {
        builder
    } else {
        builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            open_window(app);
            // "Enviar para" com o app já aberto (M06).
            share::receive(app, share::shared_files(&args));
            // Conversa da lista na barra de tarefas (jump list).
            if let Some(jid) = jumplist::chat_from_args(&args) {
                open_chat_request(app, jid);
            }
        }))
    };
    let app = builder
        .invoke_handler(specta.invoke_handler())
        .on_window_event(|window, event| {
            // Janela principal fechada para a bandeja: "indisponível". As janelas de conversa separadas não contam.
            if let tauri::WindowEvent::Destroyed = event
                && !popout::is_chat_window(window.label())
            {
                let app = window.app_handle().clone();
                applock::on_window_closed(&app);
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
            // Avisos do Windows: registro do app (nome e ícone) e canal das ações.
            #[cfg(windows)]
            {
                let core = app.state::<Core>();
                // Fotos dos avisos da abertura anterior: apagadas sem atrasar a janela.
                let old = toast_image_dir(&core.dir);
                // Cópias decifradas que foram arrastadas para fora (M05) na abertura anterior.
                let dragged = dragout::drag_dir(&core.dir);
                tauri::async_runtime::spawn_blocking(move || {
                    let _ = std::fs::remove_dir_all(old);
                    let _ = std::fs::remove_dir_all(dragged);
                });
                let icon = core.dir.join("notify-icon.png");
                let _ = std::fs::write(&icon, include_bytes!("../icons/128x128.png"));
                // O ativador fica registrado no exe instalado do usuário, não no binário de um teste.
                if !test_run()
                    && let Err(e) = notify::register(&icon)
                {
                    tracing::warn!(erro = %e, "registro de avisos falhou");
                }
                let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
                // Cliques em avisos de aberturas anteriores (e com o app fechado) chegam pelo ativador COM.
                if !test_run() {
                    notify::serve_activator(tx.clone());
                }
                *core.notify_tx.lock().unwrap_or_else(|p| p.into_inner()) = Some(tx);
                let h = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let mut dedup = notify::Dedup::default();
                    while let Some(act) = rx.recv().await {
                        if dedup.fresh(&act, Instant::now()) {
                            on_toast(h.clone(), act).await;
                        }
                    }
                });
            }
            tracing::info!(ms = uptime_ms(), "marco: núcleo pronto");

            let menu = tray::menu(app.handle())?;
            let mut tray = TrayIconBuilder::with_id("ponte")
                .tooltip("Ponte Messenger")
                .menu(&menu)
                .show_menu_on_left_click(false);
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.on_menu_event(|app, ev| tray::on_event(app, ev.id.as_ref()))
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
            updater::schedule(app.handle());
            scheduled::spawn(app.handle().clone());
            timers::schedule(app.handle());

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let engine = handle.state::<Core>().session.read().await.engine.clone();
                if let Some(e) = engine
                    && let Err(err) = start_engine(&handle, e).await
                {
                    tracing::error!(erro = %err, "motor não iniciou");
                }
            });
            let args: Vec<String> = std::env::args().collect();
            let shared = share::shared_files(&args);
            // Aberto pelo ativador de avisos: começa na bandeja; o clique decide se abre a janela.
            if !args
                .iter()
                .any(|a| a == "--minimized" || a == notify::ACTIVATED_ARG)
                || !shared.is_empty()
            {
                open_window(app.handle());
            }
            share::receive(app.handle(), shared);
            if let Some(jid) = jumplist::chat_from_args(&args) {
                open_chat_request(app.handle(), jid);
            }
            // Atalho global (M04), se ligado nas configurações.
            hotkey::apply(
                app.handle(),
                prefs::load(&app.state::<Core>().dir).global_shortcut,
            );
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

#[cfg(test)]
mod group_tests {
    #[test]
    fn chat_reloads_slow_down_only_in_bursts() {
        assert_eq!(super::group_delay(150, 1), 150);
        assert_eq!(super::group_delay(150, 30), 300);
        assert_eq!(super::group_delay(600, 30), 1_000);
        assert_eq!(super::group_delay(1_000, 30), 1_000);
        // Acabou a rajada: volta na hora.
        assert_eq!(super::group_delay(1_000, 2), 150);
    }
}
