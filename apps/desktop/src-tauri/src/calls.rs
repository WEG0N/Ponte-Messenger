//! Chamadas (Fase 10, J01–J08, J10): ligar, atender, recusar, desligar, mudo, câmera e tela, em 1:1, em grupo e
//! por link de chamada.
//!
//! - **Áudio:** do `ponte-audio` (microfone e alto-falante do Windows, cancelamento de eco).
//! - **Vídeo:** do `ponte-video` (câmera ou tela, e H.264 do Windows). O vídeo recebido passa por um decodificador por
//!   participante, e cada um é servido em `media://video/f/<n>`; a prévia local fica em `media://video/local`.
//! - **Uma chamada de cada vez,** como no app oficial. A interface acompanha pelo `CallStateEvent`, e a chamada
//!   recebida também chega como aviso do Windows.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ponte_core_domain::call::CallPhase;
use ponte_sync::CallView;
use ponte_wa_adapter::{CallIo, EngineError, VideoIo, VideoUnit};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_specta::Event as _;

use crate::Core;
use crate::ipc::{engine, with_db};

/// Chamada em andamento (ou tocando), para a interface.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct ActiveCall {
    pub call_id: String,
    pub peer: String,
    pub name: String,
    pub from_me: bool,
    pub video: bool,
    pub phase: CallPhase,
    pub muted: bool,
    /// Quando o áudio conectou (ms), para o cronômetro.
    pub live_since: Option<f64>,
    /// Atraso de eco medido (ms), para diagnóstico.
    pub echo_delay_ms: u32,
    /// A câmera desta conta está ligada.
    pub camera_on: bool,
    /// O outro lado está mandando vídeo.
    pub peer_video: bool,
    /// O outro lado pediu para ligar o vídeo (numa chamada de voz).
    pub peer_wants_video: bool,
    /// Chamada em grupo: o grupo (J04).
    pub group: Option<String>,
    /// Quem está na chamada em grupo (ou por link).
    pub participants: Vec<CallParticipant>,
    /// Vídeos recebidos (um por participante com vídeo), na ordem em que chegaram.
    pub feeds: Vec<VideoFeedInfo>,
    /// Esta conta está compartilhando a tela (J06).
    pub screen_on: bool,
    /// Esta conta levantou a mão (J10).
    pub hand_raised: bool,
    /// Chamada por link (J07): o endereço.
    pub link: Option<String>,
    /// Este aparelho administra a chamada por link (aprova quem espera).
    pub admin: bool,
    /// A sala de espera está ligada.
    pub approval: bool,
    /// Quem pede para entrar.
    pub waiting: Vec<CallParticipant>,
    /// Entrando por link: aguardando a aprovação de quem administra.
    pub awaiting_admission: bool,
    /// Qualidade da conexão (0.1.14); `None` até haver medida.
    pub quality: Option<ponte_core_domain::call::CallQuality>,
}

/// Participante de uma chamada em grupo.
#[derive(Clone, Debug, Default, Serialize, Deserialize, specta::Type)]
pub struct CallParticipant {
    pub jid: String,
    pub name: String,
    /// "connected", "ringing"… (como o servidor informa).
    pub state: String,
    pub hand: bool,
    /// Falando agora (o mais alto da chamada, medido no áudio recebido).
    pub speaking: bool,
    /// Compartilhando a tela.
    pub sharing: bool,
    /// Última reação e quando chegou (ms); a interface mostra por alguns segundos.
    pub reaction: Option<String>,
    pub reaction_at: Option<f64>,
}

/// Um vídeo recebido: `id` é o endereço (`media://video/f/<id>`); `jid` é de quem é (em grupo).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct VideoFeedInfo {
    pub id: u32,
    pub jid: Option<String>,
}

/// O estado da chamada mudou (ou chegou uma chamada).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct CallStateEvent(pub Option<ActiveCall>);

/// Prévia de um link de chamada, para a interface.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct CallLinkPreview {
    pub url: String,
    pub video: bool,
    pub creator: String,
    pub creator_name: String,
    pub waiting_room: bool,
    pub is_admin: bool,
}

/// Até quantos vídeos recebidos ao mesmo tempo (o resto fica só com o áudio).
const MAX_FEEDS: usize = 8;

/// Decodificadores do vídeo recebido, um por quem manda.
#[derive(Default)]
struct Feeds {
    by_key: HashMap<String, (u32, Arc<ponte_video::Viewer>)>,
    next: u32,
}

type SharedFeeds = Arc<Mutex<Feeds>>;

fn lock_feeds(f: &SharedFeeds) -> std::sync::MutexGuard<'_, Feeds> {
    f.lock().unwrap_or_else(|p| p.into_inner())
}

/// Recebe as unidades H.264 da chamada e entrega ao decodificador de quem mandou (criado na primeira vez).
fn video_router(
    app: AppHandle,
    call_id: String,
    feeds: SharedFeeds,
) -> async_channel::Sender<VideoUnit> {
    let (tx, rx) = async_channel::bounded::<VideoUnit>(16);
    tauri::async_runtime::spawn(async move {
        while let Ok(u) = rx.recv().await {
            let key = u.from.unwrap_or_default();
            let (viewer, created) = {
                let mut f = lock_feeds(&feeds);
                match f.by_key.get(&key) {
                    Some((_, v)) => (Some(v.clone()), false),
                    None if f.by_key.len() < MAX_FEEDS => match ponte_video::Viewer::start() {
                        Ok(v) => {
                            let v = Arc::new(v);
                            let id = f.next;
                            f.next += 1;
                            f.by_key.insert(key.clone(), (id, v.clone()));
                            (Some(v), true)
                        }
                        Err(e) => {
                            tracing::warn!(erro = %e, "decodificador de vídeo não abriu");
                            (None, false)
                        }
                    },
                    None => (None, false),
                }
            };
            if let Some(v) = viewer {
                v.orientation
                    .store(u.orientation, std::sync::atomic::Ordering::Relaxed);
                let _ = v.input.try_send(u.data);
            }
            if created {
                if let Some(c) = current()
                    .as_mut()
                    .filter(|c| call_id.is_empty() || c.view.call_id == call_id)
                {
                    c.view.peer_video = true;
                    c.view.video = true;
                }
                emit(&app);
            }
        }
    });
    tx
}

struct Current {
    view: ActiveCall,
    /// Áudio da chamada: existe só depois de atender/ligar; parar = descartar.
    audio: Option<ponte_audio::CallAudio>,
    /// Vídeo enviado (câmera ou tela).
    sender: Option<ponte_video::Sender>,
    /// Vídeo recebido, por participante.
    feeds: SharedFeeds,
}

impl Current {
    fn new(view: ActiveCall) -> Self {
        Self {
            view,
            audio: None,
            sender: None,
            feeds: SharedFeeds::default(),
        }
    }
    /// Para áudio e vídeo (a luz da câmera apaga).
    fn stop_media(&mut self) {
        self.audio = None;
        self.sender = None;
        lock_feeds(&self.feeds).by_key.clear();
        self.view.camera_on = false;
        self.view.screen_on = false;
    }
}

fn blank(call_id: String, peer: String, name: String, from_me: bool, video: bool) -> ActiveCall {
    ActiveCall {
        call_id,
        peer,
        name,
        from_me,
        video,
        phase: CallPhase::Ringing,
        muted: false,
        live_since: None,
        echo_delay_ms: 0,
        camera_on: false,
        peer_video: false,
        peer_wants_video: false,
        group: None,
        participants: vec![],
        feeds: vec![],
        screen_on: false,
        hand_raised: false,
        link: None,
        admin: false,
        approval: false,
        waiting: vec![],
        awaiting_admission: false,
        quality: None,
    }
}

/// Quadro mais recente (JPEG) para o protocolo `media://`: `local` = a prévia do que se envia; `remote` = o
/// primeiro vídeo recebido; `f/<n>` = o vídeo recebido `n`.
pub(crate) fn latest_frame(which: &str) -> Option<(u64, Vec<u8>)> {
    let g = current();
    let c = g.as_ref()?;
    if which == "local" {
        return c.sender.as_ref()?.preview.get();
    }
    let f = lock_feeds(&c.feeds);
    let viewer = match which.strip_prefix("f/") {
        Some(n) => {
            let n: u32 = n.parse().ok()?;
            f.by_key
                .values()
                .find(|(id, _)| *id == n)
                .map(|(_, v)| v.clone())
        }
        None if which == "remote" => f
            .by_key
            .values()
            .min_by_key(|(id, _)| *id)
            .map(|(_, v)| v.clone()),
        None => None,
    }?;
    drop(f);
    viewer.latest.get()
}

static CURRENT: Mutex<Option<Current>> = Mutex::new(None);

fn current() -> std::sync::MutexGuard<'static, Option<Current>> {
    CURRENT.lock().unwrap_or_else(|p| p.into_inner())
}

/// A chamada atual se é a `call_id`. Entrando por link, o id só chega no fim: a primeira notícia de uma chamada
/// adota o id.
fn this_call<'a>(g: &'a mut Option<Current>, call_id: &str) -> Option<&'a mut Current> {
    let c = g.as_mut()?;
    if c.view.call_id.is_empty() {
        c.view.call_id = call_id.to_owned();
    }
    (c.view.call_id == call_id).then_some(c)
}

/// Há uma chamada em andamento (os testes de som esperam ela acabar).
pub(crate) fn in_call() -> bool {
    current().is_some()
}

fn snapshot() -> Option<ActiveCall> {
    current().as_ref().map(|c| {
        let mut v = c.view.clone();
        if let Some(a) = &c.audio {
            v.muted = a.is_muted();
            v.echo_delay_ms = a.echo_delay_ms();
        }
        let f = lock_feeds(&c.feeds);
        let mut feeds: Vec<VideoFeedInfo> = f
            .by_key
            .iter()
            .map(|(k, (id, _))| VideoFeedInfo {
                id: *id,
                jid: (!k.is_empty()).then(|| k.clone()),
            })
            .collect();
        feeds.sort_by_key(|x| x.id);
        v.feeds = feeds;
        v
    })
}

fn emit(app: &AppHandle) {
    let snap = snapshot();
    // Modo apresentação (0.1.14) enquanto esta conta compartilha a tela.
    crate::presentation::set_sharing(
        app,
        snap.as_ref()
            .is_some_and(|c| c.screen_on && !matches!(c.phase, CallPhase::Ended { .. })),
    );
    let _ = CallStateEvent(snap).emit(app);
}

async fn name_of(core: &Core, jid: &str) -> String {
    let j = jid.to_owned();
    with_db(core, move |c| Ok(ponte_sync::person_name(c, &j)))
        .await
        .unwrap_or_else(|_| jid.to_owned())
}

async fn group_title(core: &Core, jid: &str) -> String {
    let j = jid.to_owned();
    with_db(core, move |c| {
        Ok(ponte_sync::chat_summary(c, &j)?.map(|s| s.title))
    })
    .await
    .ok()
    .flatten()
    .unwrap_or_else(|| crate::ui_lang::tr("Grupo").into())
}

/// Chamada recebida (do motor): guarda, avisa a interface e mostra o aviso do Windows com Atender/Recusar.
pub(crate) async fn on_incoming(
    app: &AppHandle,
    core: &Core,
    call_id: String,
    from: String,
    video: bool,
    group: Option<String>,
) {
    let busy = current().is_some();
    if busy {
        // Já em chamada: a nova não toca aqui (o celular continua tocando).
        return;
    }
    let is_group = group.is_some();
    let name = match &group {
        Some(g) => format!(
            "{} ({})",
            group_title(core, g).await,
            name_of(core, &from).await
        ),
        None => name_of(core, &from).await,
    };
    // Conversa da chamada, para a exceção do Não perturbe.
    #[cfg(windows)]
    let dnd_chat = group.clone().unwrap_or_else(|| from.clone());
    let mut view = blank(call_id.clone(), from, name.clone(), false, video);
    view.peer_video = video && !is_group;
    view.group = group;
    *current() = Some(Current::new(view));
    emit(app);
    #[cfg(windows)]
    {
        let tx = core
            .notify_tx
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        // Não perturbe (M08): sem aviso, a menos que a conversa seja exceção; a janela da chamada aparece de
        // qualquer jeito.
        let p = crate::prefs::load(&core.dir);
        let quiet =
            crate::prefs::dnd_now(&p, ponte_wa_adapter::now_ms(), crate::prefs::local_minute())
                && {
                    !with_db(core, move |c| ponte_sync::dnd_exception(c, &dnd_chat))
                        .await
                        .unwrap_or(false)
                };
        if let Some(tx) = tx.filter(|_| p.notify_calls && !quiet) {
            let kind = match (is_group, video) {
                (true, true) => crate::ui_lang::tr("Chamada de vídeo em grupo"),
                (true, false) => crate::ui_lang::tr("Chamada de voz em grupo"),
                (false, true) => crate::ui_lang::tr("Chamada de vídeo"),
                (false, false) => crate::ui_lang::tr("Chamada de voz"),
            };
            if let Err(e) = crate::notify::show_call(&call_id, &name, kind, true, tx) {
                tracing::warn!(erro = %e, "aviso de chamada falhou");
            }
        }
    }
}

/// Mudança de estado vinda do motor.
pub(crate) fn on_state(app: &AppHandle, call_id: &str, phase: CallPhase) {
    {
        let mut g = current();
        let Some(c) = this_call(&mut g, call_id) else {
            return;
        };
        c.view.phase = phase;
        if phase == CallPhase::Live {
            c.view.awaiting_admission = false;
            if c.view.live_since.is_none() {
                c.view.live_since = Some(ponte_wa_adapter::now_ms() as f64);
            }
        }
    }
    if let CallPhase::Ended { .. } = phase {
        #[cfg(windows)]
        crate::notify::remove_call(call_id);
        // A interface mostra o motivo por um instante; o áudio para já.
        let ended = snapshot();
        if let Some(c) = current().as_mut() {
            c.stop_media();
        }
        let _ = CallStateEvent(ended).emit(app);
        let app = app.clone();
        let id = call_id.to_owned();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            let mut g = current();
            if g.as_ref().is_some_and(|c| c.view.call_id == id) {
                *g = None;
                drop(g);
                emit(&app);
            }
        });
        return;
    }
    emit(app);
}

/// Quem está na chamada em grupo mudou (J04). Mão, tela e reação de quem continua ficam.
pub(crate) async fn on_participants(
    app: &AppHandle,
    core: &Core,
    call_id: &str,
    list: Vec<(String, String)>,
) {
    let mut people = vec![];
    for (jid, state) in list {
        people.push(CallParticipant {
            name: name_of(core, &jid).await,
            jid,
            state,
            ..Default::default()
        });
    }
    {
        let mut g = current();
        let Some(c) = this_call(&mut g, call_id) else {
            return;
        };
        for p in &mut people {
            if let Some(old) = c.view.participants.iter().find(|o| o.jid == p.jid) {
                p.hand = old.hand;
                p.sharing = old.sharing;
                p.reaction.clone_from(&old.reaction);
                p.reaction_at = old.reaction_at;
            }
        }
        c.view.participants = people;
    }
    emit(app);
}

/// O que mudou num participante (J06, J10).
pub(crate) enum Flag {
    Hand(bool),
    Sharing(bool),
    Reaction(Option<String>),
}

/// Mão, tela ou reação de um participante; quem ainda não estava na lista entra nela.
pub(crate) async fn on_participant_flag(
    app: &AppHandle,
    core: &Core,
    call_id: &str,
    jid: String,
    flag: Flag,
) {
    let known = current()
        .as_ref()
        .is_some_and(|c| c.view.participants.iter().any(|p| p.jid == jid));
    let name = if known {
        String::new()
    } else {
        name_of(core, &jid).await
    };
    {
        let mut g = current();
        let Some(c) = this_call(&mut g, call_id) else {
            return;
        };
        let i = match c.view.participants.iter().position(|p| p.jid == jid) {
            Some(i) => i,
            None => {
                c.view.participants.push(CallParticipant {
                    jid: jid.clone(),
                    name,
                    state: "connected".into(),
                    ..Default::default()
                });
                c.view.participants.len() - 1
            }
        };
        let p = &mut c.view.participants[i];
        match flag {
            Flag::Hand(h) => p.hand = h,
            Flag::Sharing(s) => p.sharing = s,
            Flag::Reaction(r) => {
                p.reaction_at = r.as_ref().map(|_| ponte_wa_adapter::now_ms() as f64);
                p.reaction = r;
            }
        }
    }
    emit(app);
}

/// Quem está falando agora (indicador de quem fala): marca só essa pessoa; `None` desmarca todos.
pub(crate) fn on_speaker(app: &AppHandle, call_id: &str, jid: Option<String>) {
    let changed = {
        let mut g = current();
        let Some(c) = this_call(&mut g, call_id) else {
            return;
        };
        let mut changed = false;
        for p in &mut c.view.participants {
            let now = jid.as_deref() == Some(p.jid.as_str());
            changed |= p.speaking != now;
            p.speaking = now;
        }
        changed
    };
    if changed {
        emit(app);
    }
}

/// A qualidade da conexão mudou (0.1.14).
pub(crate) fn on_quality(
    app: &AppHandle,
    call_id: &str,
    level: ponte_core_domain::call::CallQuality,
) {
    let changed = {
        let mut g = current();
        let Some(c) = this_call(&mut g, call_id) else {
            return;
        };
        let changed = c.view.quality != Some(level);
        c.view.quality = Some(level);
        changed
    };
    if changed {
        emit(app);
    }
}

/// Sala de espera (J07): quem pede para entrar.
pub(crate) async fn on_waiting(
    app: &AppHandle,
    core: &Core,
    call_id: &str,
    admin: bool,
    approval: bool,
    waiting: Vec<String>,
) {
    let mut people = vec![];
    for jid in waiting {
        people.push(CallParticipant {
            name: name_of(core, &jid).await,
            jid,
            state: "waiting".into(),
            ..Default::default()
        });
    }
    {
        let mut g = current();
        let Some(c) = this_call(&mut g, call_id) else {
            return;
        };
        c.view.admin = admin;
        c.view.approval = approval;
        c.view.waiting = if admin { people } else { vec![] };
    }
    emit(app);
}

/// O vídeo do outro lado mudou (J03).
pub(crate) fn on_video(app: &AppHandle, call_id: &str, peer_video: bool, upgrade_request: bool) {
    {
        let mut g = current();
        let Some(c) = this_call(&mut g, call_id) else {
            return;
        };
        c.view.peer_video = peer_video;
        c.view.peer_wants_video = upgrade_request && !c.view.camera_on;
        if peer_video {
            c.view.video = true;
        } else if c.view.group.is_none() && c.view.link.is_none() {
            // 1:1: o vídeo do outro lado desligou; o decodificador recomeça quando voltar.
            lock_feeds(&c.feeds).by_key.clear();
        }
    }
    emit(app);
}

struct Media {
    audio: ponte_audio::CallAudio,
    sender: Option<ponte_video::Sender>,
    io: CallIo,
}

fn video_io(sender: &ponte_video::Sender, sink: async_channel::Sender<VideoUnit>) -> VideoIo {
    VideoIo {
        source: sender.frames.clone(),
        sink,
        keyframe_needed: sender.keyframe_flag(),
    }
}

/// Abre o áudio nos dispositivos escolhidos em Configurações (J05) e, com `video`, a câmera. O vídeo recebido vai
/// para `feeds`.
fn open_media(
    app: &AppHandle,
    dir: &std::path::Path,
    video: bool,
    call_key: &str,
    feeds: &SharedFeeds,
) -> Result<Media, String> {
    let prefs = crate::devices::load(dir);
    let audio = ponte_audio::CallAudio::start_with(&crate::devices::audio_choice(&prefs))
        .map_err(|e| e.to_string())?;
    let general = crate::prefs::load(dir);
    audio.set_noise_suppression(general.noise_suppression);
    let sender = if video {
        Some(
            ponte_video::Sender::start_blurred(
                ponte_video::Source::Camera(prefs.camera),
                general.background_blur,
            )
            .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    let io = CallIo {
        mic: audio.mic.clone(),
        speaker: audio.speaker.clone(),
        video: sender.as_ref().map(|s| {
            video_io(
                s,
                video_router(app.clone(), call_key.to_owned(), feeds.clone()),
            )
        }),
    };
    Ok(Media { audio, sender, io })
}

/// Enquanto a chamada durar: se algum vídeo recebido quebrar (perda de pacotes), pede um quadro-chave.
fn watch_keyframes(app: AppHandle, call_id: String) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            let broken = {
                let g = current();
                match g
                    .as_ref()
                    .filter(|c| c.view.call_id == call_id || c.view.call_id.is_empty())
                {
                    None => return,
                    Some(c) => lock_feeds(&c.feeds)
                        .by_key
                        .values()
                        .fold(false, |acc, (_, v)| {
                            v.broken.swap(false, std::sync::atomic::Ordering::Relaxed) || acc
                        }),
                }
            };
            if broken {
                use tauri::Manager as _;
                let core = app.state::<Core>();
                if let Ok(e) = engine(&core).await {
                    let _ = e.request_peer_keyframe(&call_id).await;
                }
            }
        }
    });
}

fn offline(e: EngineError) -> String {
    match e {
        EngineError::Offline => "sem conexão com o WhatsApp".to_owned(),
        other => other.to_string(),
    }
}

/// Chamada atual (para a interface ao abrir).
#[tauri::command]
#[specta::specta]
pub(crate) async fn current_call() -> Result<Option<ActiveCall>, String> {
    Ok(snapshot())
}

/// Ligar para uma pessoa (J02); `video` liga com a câmera (J03).
#[tauri::command]
#[specta::specta]
pub(crate) async fn start_call(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    video: bool,
) -> Result<(), String> {
    if !jid.ends_with("@s.whatsapp.net") || ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err("chamadas de voz são entre duas pessoas".into());
    }
    if current().is_some() {
        return Err("já existe uma chamada em andamento".into());
    }
    let feeds = SharedFeeds::default();
    let Media { audio, sender, io } = open_media(&app, &core.dir, video, "", &feeds)?;
    let name = name_of(&core, &jid).await;
    let id = engine(&core)
        .await?
        .place_call(&jid, io)
        .await
        .map_err(offline)?;
    {
        let mut view = blank(id.clone(), jid, name, true, video);
        view.camera_on = sender.is_some();
        // O motor pode ter mandado "tocando" antes; o estado mais recente fica.
        *current() = Some(Current {
            view,
            audio: Some(audio),
            sender,
            feeds,
        });
    }
    emit(&app);
    watch_keyframes(app, id);
    Ok(())
}

/// Chamada em grupo (J04): toca para os participantes atuais do grupo; `video` liga com a câmera.
#[tauri::command]
#[specta::specta]
pub(crate) async fn start_group_call(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    video: bool,
) -> Result<(), String> {
    if !jid.ends_with("@g.us") || ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err(EngineError::InvalidChat.to_string());
    }
    if current().is_some() {
        return Err("já existe uma chamada em andamento".into());
    }
    let feeds = SharedFeeds::default();
    // O id só chega depois: o roteador de vídeo adota a chamada atual.
    let Media { audio, sender, io } = open_media(&app, &core.dir, video, "", &feeds)?;
    let name = group_title(&core, &jid).await;
    let id = engine(&core)
        .await?
        .place_group_call(&jid, io)
        .await
        .map_err(offline)?;
    let mut view = blank(id.clone(), jid.clone(), name, true, video);
    view.group = Some(jid);
    view.camera_on = sender.is_some();
    *current() = Some(Current {
        view,
        audio: Some(audio),
        sender,
        feeds,
    });
    emit(&app);
    watch_keyframes(app, id);
    Ok(())
}

/// Atender a chamada que está tocando (J01); `video`: atender uma chamada de vídeo com a câmera ligada.
#[tauri::command]
#[specta::specta]
pub(crate) async fn accept_call(
    app: AppHandle,
    core: State<'_, Core>,
    call_id: String,
    video: bool,
) -> Result<(), String> {
    let (ok, offered_video, feeds) = match current().as_ref() {
        Some(c) => (
            c.view.call_id == call_id && c.view.phase == CallPhase::Ringing && !c.view.from_me,
            c.view.video,
            c.feeds.clone(),
        ),
        None => (false, false, SharedFeeds::default()),
    };
    if !ok {
        return Err("essa chamada não está mais tocando".into());
    }
    #[cfg(windows)]
    crate::notify::remove_call(&call_id);
    let video = video && offered_video;
    let Media { audio, sender, io } = open_media(&app, &core.dir, video, &call_id, &feeds)?;
    engine(&core)
        .await?
        .accept_call(&call_id, io)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(c) = current().as_mut().filter(|c| c.view.call_id == call_id) {
        c.audio = Some(audio);
        c.view.camera_on = sender.is_some();
        c.sender = sender;
        if c.view.phase == CallPhase::Ringing {
            c.view.phase = CallPhase::Connecting;
        }
    }
    emit(&app);
    watch_keyframes(app, call_id);
    Ok(())
}

/// Liga o envio de vídeo com `source` no meio da chamada (ou troca a fonte, se já envia).
async fn send_video(
    app: &AppHandle,
    core: &Core,
    id: &str,
    source: ponte_video::Source,
) -> Result<(), String> {
    // Trocar a fonte: o mesmo canal continua com a biblioteca.
    let switched = {
        let mut g = current();
        g.as_mut()
            .and_then(|c| c.sender.as_mut())
            .map(|s| s.switch(source.clone()).map_err(|e| e.to_string()))
    };
    if let Some(r) = switched {
        return r;
    }
    let sender =
        ponte_video::Sender::start_blurred(source, crate::prefs::load(&core.dir).background_blur)
            .map_err(|e| e.to_string())?;
    let feeds = current()
        .as_ref()
        .map(|c| c.feeds.clone())
        .ok_or("nenhuma chamada em andamento")?;
    let io = video_io(&sender, video_router(app.clone(), id.to_owned(), feeds));
    engine(core)
        .await?
        .set_call_video(id, Some(io))
        .await
        .map_err(|e| e.to_string())?;
    if let Some(c) = current().as_mut().filter(|c| c.view.call_id == id) {
        c.sender = Some(sender);
        c.view.video = true;
        c.view.peer_wants_video = false;
    }
    Ok(())
}

/// Para de enviar vídeo.
async fn stop_video(core: &Core, id: &str) -> Result<(), String> {
    engine(core)
        .await?
        .set_call_video(id, None)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(c) = current().as_mut().filter(|c| c.view.call_id == id) {
        c.sender = None;
    }
    Ok(())
}

fn live_call_id() -> Result<String, String> {
    current()
        .as_ref()
        .filter(|c| {
            matches!(c.view.phase, CallPhase::Live | CallPhase::Connecting)
                && !c.view.call_id.is_empty()
        })
        .map(|c| c.view.call_id.clone())
        .ok_or_else(|| "nenhuma chamada em andamento".to_owned())
}

/// Monitor que dá para compartilhar (J06).
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct MonitorOption {
    pub id: String,
    pub label: String,
}

/// Monitores do computador, o principal primeiro, e depois as janelas abertas de outros programas (J06).
#[tauri::command]
#[specta::specta]
pub(crate) async fn list_monitors() -> Result<Vec<MonitorOption>, String> {
    #[cfg(windows)]
    {
        Ok(ponte_video::screen::monitors()
            .into_iter()
            .enumerate()
            .map(|(i, m)| MonitorOption {
                label: format!(
                    "{} {} ({}×{}){}",
                    crate::ui_lang::tr("Monitor"),
                    i + 1,
                    m.width,
                    m.height,
                    if m.primary {
                        format!(" · {}", crate::ui_lang::tr("principal"))
                    } else {
                        String::new()
                    }
                ),
                id: m.id,
            })
            .chain(ponte_video::screen::windows().into_iter().map(|w| {
                let title: String = w.title.chars().take(60).collect();
                MonitorOption {
                    label: format!("{}: {title}", crate::ui_lang::tr("Janela")),
                    id: w.id,
                }
            }))
            .collect())
    }
    #[cfg(not(windows))]
    Ok(vec![])
}

/// Desfoque de fundo da câmera ligado ou desligado (configurações ou janela da chamada): vale no próximo quadro.
pub(crate) fn set_background_blur(on: bool) {
    if let Some(s) = current().as_ref().and_then(|c| c.sender.as_ref()) {
        s.set_background_blur(on);
    }
}

/// Supressão de ruído do microfone ligada ou desligada nas configurações: vale na chamada em andamento.
pub(crate) fn set_noise_suppression(on: bool) {
    if let Some(a) = current().as_ref().and_then(|c| c.audio.as_ref()) {
        a.set_noise_suppression(on);
    }
}

/// Dispositivos trocados nas configurações ou na janela da chamada (J05): valem na chamada em andamento.
pub(crate) async fn switch_devices(
    app: &AppHandle,
    core: &Core,
    prefs: &crate::devices::DevicePrefs,
) {
    let camera = {
        let g = current();
        let Some(c) = g.as_ref() else {
            return;
        };
        if let Some(a) = c.audio.as_ref() {
            a.switch_devices(crate::devices::audio_choice(prefs));
        }
        (c.view.camera_on && !c.view.screen_on && !c.view.call_id.is_empty())
            .then(|| c.view.call_id.clone())
    };
    if let Some(id) = camera
        && let Err(e) = send_video(
            app,
            core,
            &id,
            ponte_video::Source::Camera(prefs.camera.clone()),
        )
        .await
    {
        tracing::warn!(erro = %e, "câmera nova não abriu");
    }
}

/// Liga ou desliga a câmera durante a chamada (J03). Ligar também aceita o pedido de vídeo do outro lado.
/// Com a tela compartilhada, a câmera volta quando o compartilhamento para.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_camera(
    app: AppHandle,
    core: State<'_, Core>,
    on: bool,
) -> Result<(), String> {
    let id = live_call_id()?;
    let sharing = current().as_ref().is_some_and(|c| c.view.screen_on);
    if on {
        if !sharing {
            let cam = crate::devices::load(&core.dir).camera;
            send_video(&app, &core, &id, ponte_video::Source::Camera(cam)).await?;
        }
    } else if !sharing {
        stop_video(&core, &id).await?;
    }
    if let Some(c) = current().as_mut().filter(|c| c.view.call_id == id) {
        c.view.camera_on = on;
    }
    emit(&app);
    Ok(())
}

/// Compartilhar a tela (J06), em chamadas em grupo e por link. O vídeo enviado passa a ser a tela; ao parar, volta
/// a câmera (se estava ligada) ou o vídeo para.
#[tauri::command]
#[specta::specta]
pub(crate) async fn share_screen(
    app: AppHandle,
    core: State<'_, Core>,
    on: bool,
    monitor: Option<String>,
) -> Result<(), String> {
    let id = live_call_id()?;
    let (group, camera_on) = current()
        .as_ref()
        .map(|c| {
            (
                c.view.group.is_some() || c.view.link.is_some(),
                c.view.camera_on,
            )
        })
        .unwrap_or_default();
    if !group {
        return Err("compartilhar a tela é em chamadas em grupo".into());
    }
    if on {
        send_video(&app, &core, &id, ponte_video::Source::Screen(monitor)).await?;
    } else if camera_on {
        let cam = crate::devices::load(&core.dir).camera;
        send_video(&app, &core, &id, ponte_video::Source::Camera(cam)).await?;
    } else {
        stop_video(&core, &id).await?;
    }
    let r = engine(&core).await?.share_screen(&id, on).await;
    if let Some(c) = current().as_mut().filter(|c| c.view.call_id == id) {
        c.view.screen_on = on;
    }
    emit(&app);
    r.map_err(|e| e.to_string())
}

/// Reação numa chamada em grupo (J10).
#[tauri::command]
#[specta::specta]
pub(crate) async fn call_reaction(core: State<'_, Core>, emoji: String) -> Result<(), String> {
    if !ponte_core_domain::call::CALL_REACTIONS.contains(&emoji.as_str()) {
        return Err("reação inválida".into());
    }
    let id = live_call_id()?;
    engine(&core)
        .await?
        .call_reaction(&id, &emoji)
        .await
        .map_err(|e| e.to_string())
}

/// Levantar ou abaixar a mão numa chamada em grupo (J10).
#[tauri::command]
#[specta::specta]
pub(crate) async fn raise_hand(
    app: AppHandle,
    core: State<'_, Core>,
    raised: bool,
) -> Result<(), String> {
    let id = live_call_id()?;
    engine(&core)
        .await?
        .raise_hand(&id, raised)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(c) = current().as_mut().filter(|c| c.view.call_id == id) {
        c.view.hand_raised = raised;
    }
    emit(&app);
    Ok(())
}

/// Cria um link de chamada (J07).
#[tauri::command]
#[specta::specta]
pub(crate) async fn create_call_link(core: State<'_, Core>, video: bool) -> Result<String, String> {
    engine(&core)
        .await?
        .create_call_link(video)
        .await
        .map_err(offline)
}

/// Quem criou o link e se há sala de espera, antes de entrar.
#[tauri::command]
#[specta::specta]
pub(crate) async fn preview_call_link(
    core: State<'_, Core>,
    link: String,
) -> Result<CallLinkPreview, String> {
    if ponte_core_domain::call::parse_call_link(&link).is_none() {
        return Err("link de chamada inválido".into());
    }
    let p = engine(&core)
        .await?
        .preview_call_link(&link)
        .await
        .map_err(offline)?;
    Ok(CallLinkPreview {
        creator_name: name_of(&core, &p.creator).await,
        url: p.url,
        video: p.video,
        creator: p.creator,
        waiting_room: p.waiting_room,
        is_admin: p.is_admin,
    })
}

/// Entra na chamada do link (J07). Com sala de espera, a janela mostra "Aguardando aprovação" até entrar.
#[tauri::command]
#[specta::specta]
pub(crate) async fn join_call_link(
    app: AppHandle,
    core: State<'_, Core>,
    link: String,
) -> Result<(), String> {
    let Some((video, token)) = ponte_core_domain::call::parse_call_link(&link) else {
        return Err("link de chamada inválido".into());
    };
    if current().is_some() {
        return Err("já existe uma chamada em andamento".into());
    }
    let url = ponte_core_domain::call::call_link_url(video, &token);
    let p = engine(&core)
        .await?
        .preview_call_link(&url)
        .await
        .map_err(offline)?;
    let creator = name_of(&core, &p.creator).await;
    let feeds = SharedFeeds::default();
    let Media { audio, sender, io } = open_media(&app, &core.dir, video, "", &feeds)?;
    let mut view = blank(
        String::new(),
        url.clone(),
        crate::ui_lang::call_from(&creator),
        true,
        video,
    );
    view.phase = CallPhase::Connecting;
    view.link = Some(url.clone());
    view.admin = p.is_admin;
    view.approval = p.waiting_room;
    view.awaiting_admission = p.waiting_room && !p.is_admin;
    view.camera_on = sender.is_some();
    *current() = Some(Current {
        view,
        audio: Some(audio),
        sender,
        feeds,
    });
    emit(&app);
    // Na sala de espera, "Desligar" cancela a entrada (`cancel_call_join`).
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    *JOIN_CANCEL.lock().unwrap_or_else(|p| p.into_inner()) = Some(tx);
    let eng = engine(&core).await?;
    let r = tokio::select! {
        r = eng.join_call_link(&url, io) => r,
        _ = rx => Err(EngineError::Rejected("entrada na chamada cancelada".into())),
    };
    JOIN_CANCEL.lock().unwrap_or_else(|p| p.into_inner()).take();
    match r {
        Ok(id) => {
            if let Some(c) = current().as_mut() {
                if c.view.call_id.is_empty() {
                    c.view.call_id.clone_from(&id);
                }
                c.view.awaiting_admission = false;
            }
            emit(&app);
            watch_keyframes(app, id);
            Ok(())
        }
        Err(e) => {
            // Não entrou (recusado, link inválido, sem conexão): a janela some.
            let mut g = current();
            if g.as_ref().is_some_and(|c| c.view.call_id.is_empty()) {
                *g = None;
            }
            drop(g);
            emit(&app);
            Err(offline(e))
        }
    }
}

/// Entrada por link em andamento (J07), para cancelar a espera de aprovação.
static JOIN_CANCEL: std::sync::Mutex<Option<tokio::sync::oneshot::Sender<()>>> =
    std::sync::Mutex::new(None);

/// Cancela a entrada por link que ainda espera aprovação (J07): a janela some.
#[tauri::command]
#[specta::specta]
pub(crate) async fn cancel_call_join() -> Result<(), String> {
    if let Some(tx) = JOIN_CANCEL.lock().map_err(|e| e.to_string())?.take() {
        let _ = tx.send(());
    }
    Ok(())
}

/// Aprova ou recusa quem está na sala de espera (J07).
#[tauri::command]
#[specta::specta]
pub(crate) async fn answer_waiting(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    admit: bool,
) -> Result<(), String> {
    let id = live_call_id()?;
    engine(&core)
        .await?
        .answer_waiting(&id, &jid, admit)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(c) = current().as_mut().filter(|c| c.view.call_id == id) {
        c.view.waiting.retain(|w| w.jid != jid);
    }
    emit(&app);
    Ok(())
}

/// Chama mais alguém para a chamada em grupo (J11), ou toca de novo para quem não entrou.
#[tauri::command]
#[specta::specta]
pub(crate) async fn invite_to_call(
    core: State<'_, Core>,
    jid: String,
    ring_again: bool,
) -> Result<(), String> {
    if !jid.ends_with("@s.whatsapp.net") || ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err("contato inválido".into());
    }
    let group = current()
        .as_ref()
        .is_some_and(|c| c.view.group.is_some() || c.view.link.is_some());
    if !group {
        return Err("adicionar pessoas é em chamadas em grupo".into());
    }
    let id = live_call_id()?;
    engine(&core)
        .await?
        .invite_to_call(&id, &jid, ring_again)
        .await
        .map_err(|e| e.to_string())
}

/// Liga ou desliga a sala de espera da chamada por link (J07).
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_call_approval(
    app: AppHandle,
    core: State<'_, Core>,
    on: bool,
) -> Result<(), String> {
    let id = live_call_id()?;
    engine(&core)
        .await?
        .set_call_approval(&id, on)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(c) = current().as_mut().filter(|c| c.view.call_id == id) {
        c.view.approval = on;
    }
    emit(&app);
    Ok(())
}

/// Recusar a chamada que está tocando (J01).
#[tauri::command]
#[specta::specta]
pub(crate) async fn reject_call(
    app: AppHandle,
    core: State<'_, Core>,
    call_id: String,
) -> Result<(), String> {
    #[cfg(windows)]
    crate::notify::remove_call(&call_id);
    let r = engine(&core).await?.reject_call(&call_id).await;
    if r.is_err() {
        // Já não tocava: some da tela de qualquer jeito.
        let mut g = current();
        if g.as_ref().is_some_and(|c| c.view.call_id == call_id) {
            *g = None;
        }
    }
    emit(&app);
    r.map_err(|e| e.to_string())
}

/// Desligar (ou cancelar a chamada feita que ainda toca).
#[tauri::command]
#[specta::specta]
pub(crate) async fn end_call(
    app: AppHandle,
    core: State<'_, Core>,
    call_id: String,
) -> Result<(), String> {
    let r = engine(&core).await?.end_call(&call_id).await;
    if let Some(c) = current().as_mut().filter(|c| c.view.call_id == call_id) {
        c.stop_media();
    }
    emit(&app);
    r.map_err(|e| e.to_string())
}

/// Mudo (J05).
#[tauri::command]
#[specta::specta]
pub(crate) async fn mute_call(
    app: AppHandle,
    core: State<'_, Core>,
    muted: bool,
) -> Result<(), String> {
    let id = {
        let g = current();
        let c = g.as_ref().ok_or("nenhuma chamada em andamento")?;
        if let Some(a) = &c.audio {
            a.set_muted(muted);
        }
        c.view.call_id.clone()
    };
    let r = engine(&core).await?.mute_call(&id, muted).await;
    emit(&app);
    // O microfone já está mudo aqui; avisar o outro lado é melhor esforço.
    if let Err(e) = r {
        tracing::debug!(erro = %e, "aviso de mudo não chegou");
    }
    Ok(())
}

/// Histórico de chamadas (J08).
#[tauri::command]
#[specta::specta]
pub(crate) async fn list_calls(core: State<'_, Core>) -> Result<Vec<CallView>, String> {
    with_db(&core, |c| ponte_sync::list_calls(c, 300)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adopts_call_id_while_joining_by_link() {
        let mut g = Some(Current::new(blank(
            String::new(),
            "x".into(),
            "n".into(),
            true,
            false,
        )));
        assert!(this_call(&mut g, "C1").is_some(), "adota o primeiro id");
        assert!(this_call(&mut g, "C2").is_none(), "outra chamada não");
        assert!(this_call(&mut g, "C1").is_some());
        let mut none: Option<Current> = None;
        assert!(this_call(&mut none, "C1").is_none());
    }
}
