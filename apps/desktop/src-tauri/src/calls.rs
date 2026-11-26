//! Chamadas 1:1 (Fase 10, J01–J03, J05, J08): ligar, atender, recusar, desligar, mudo e câmera, com o áudio do
//! `ponte-audio` (microfone e alto-falante do Windows, cancelamento de eco) e o vídeo do `ponte-video` (câmera e
//! H.264 do Windows). Uma chamada de cada vez, como no app oficial. A interface acompanha pelo `CallStateEvent` e
//! busca os quadros de vídeo em `media://video/remote` e `media://video/local`; a chamada recebida também chega
//! como aviso do Windows.

use std::sync::Mutex;

use ponte_core_domain::call::CallPhase;
use ponte_sync::CallView;
use ponte_wa_adapter::{CallIo, EngineError, VideoIo};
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
    /// Quem está na chamada em grupo.
    pub participants: Vec<CallParticipant>,
}

/// Participante de uma chamada em grupo.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct CallParticipant {
    pub jid: String,
    pub name: String,
    /// "connected", "ringing"… (como o servidor informa).
    pub state: String,
}

/// O estado da chamada mudou (ou chegou uma chamada).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct CallStateEvent(pub Option<ActiveCall>);

struct Current {
    view: ActiveCall,
    /// Áudio da chamada: existe só depois de atender/ligar; parar = descartar.
    audio: Option<ponte_audio::CallAudio>,
    /// Câmera (vídeo enviado) e vídeo recebido.
    camera: Option<ponte_video::Sender>,
    viewer: Option<ponte_video::Viewer>,
}

impl Current {
    fn ringing(view: ActiveCall) -> Self {
        Self {
            view,
            audio: None,
            camera: None,
            viewer: None,
        }
    }
    /// Para áudio e vídeo (a luz da câmera apaga).
    fn stop_media(&mut self) {
        self.audio = None;
        self.camera = None;
        self.viewer = None;
        self.view.camera_on = false;
    }
}

/// Quadro mais recente (JPEG) do vídeo recebido ou da prévia da câmera, para o protocolo `media://`.
pub(crate) fn latest_frame(local: bool) -> Option<(u64, Vec<u8>)> {
    let g = current();
    let c = g.as_ref()?;
    if local {
        c.camera.as_ref()?.preview.get()
    } else {
        c.viewer.as_ref()?.latest.get()
    }
}

static CURRENT: Mutex<Option<Current>> = Mutex::new(None);

fn current() -> std::sync::MutexGuard<'static, Option<Current>> {
    CURRENT.lock().unwrap_or_else(|p| p.into_inner())
}

fn snapshot() -> Option<ActiveCall> {
    current().as_ref().map(|c| {
        let mut v = c.view.clone();
        if let Some(a) = &c.audio {
            v.muted = a.is_muted();
            v.echo_delay_ms = a.echo_delay_ms();
        }
        v
    })
}

fn emit(app: &AppHandle) {
    let _ = CallStateEvent(snapshot()).emit(app);
}

async fn name_of(core: &Core, jid: &str) -> String {
    let j = jid.to_owned();
    with_db(core, move |c| Ok(ponte_sync::person_name(c, &j)))
        .await
        .unwrap_or_else(|_| jid.to_owned())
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
        Some(g) => {
            let (who, g2) = (name_of(core, &from).await, g.clone());
            let title = with_db(core, move |c| {
                Ok(ponte_sync::chat_summary(c, &g2)?.map(|s| s.title))
            })
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| "Grupo".into());
            format!("{title} ({who})")
        }
        None => name_of(core, &from).await,
    };
    *current() = Some(Current::ringing(ActiveCall {
        call_id: call_id.clone(),
        peer: from.clone(),
        name: name.clone(),
        from_me: false,
        video,
        phase: CallPhase::Ringing,
        muted: false,
        live_since: None,
        echo_delay_ms: 0,
        camera_on: false,
        peer_video: video,
        peer_wants_video: false,
        group,
        participants: vec![],
    }));
    emit(app);
    #[cfg(windows)]
    {
        let tx = core
            .notify_tx
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if let Some(tx) = tx {
            let kind = if is_group {
                "Chamada de voz em grupo"
            } else if video {
                "Chamada de vídeo"
            } else {
                "Chamada de voz"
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
        let Some(c) = g.as_mut().filter(|c| c.view.call_id == call_id) else {
            return;
        };
        c.view.phase = phase;
        if phase == CallPhase::Live && c.view.live_since.is_none() {
            c.view.live_since = Some(ponte_wa_adapter::now_ms() as f64);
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

/// Quem está na chamada em grupo mudou (J04).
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
        });
    }
    {
        let mut g = current();
        let Some(c) = g.as_mut().filter(|c| c.view.call_id == call_id) else {
            return;
        };
        c.view.participants = people;
    }
    emit(app);
}

/// O vídeo do outro lado mudou (J03).
pub(crate) fn on_video(app: &AppHandle, call_id: &str, peer_video: bool, upgrade_request: bool) {
    {
        let mut g = current();
        let Some(c) = g.as_mut().filter(|c| c.view.call_id == call_id) else {
            return;
        };
        c.view.peer_video = peer_video;
        c.view.peer_wants_video = upgrade_request && !c.view.camera_on;
        if peer_video {
            c.view.video = true;
        }
    }
    emit(app);
}

struct Media {
    audio: ponte_audio::CallAudio,
    camera: Option<ponte_video::Sender>,
    viewer: Option<ponte_video::Viewer>,
    io: CallIo,
}

fn video_io(camera: &ponte_video::Sender, viewer: &ponte_video::Viewer) -> VideoIo {
    VideoIo {
        source: camera.frames.clone(),
        sink: viewer.input.clone(),
        keyframe_needed: camera.keyframe_flag(),
    }
}

/// Abre microfone e alto-falante e, com `video`, a câmera e o decodificador.
/// Abre o áudio (e a câmera, com `video`) nos dispositivos escolhidos em Configurações (J05).
fn open_media(dir: &std::path::Path, video: bool) -> Result<Media, String> {
    let prefs = crate::devices::load(dir);
    let audio = ponte_audio::CallAudio::start_with(&crate::devices::audio_choice(&prefs))
        .map_err(|e| e.to_string())?;
    let (camera, viewer) = if video {
        let cam = ponte_video::Sender::start(prefs.camera).map_err(|e| e.to_string())?;
        let view = ponte_video::Viewer::start().map_err(|e| e.to_string())?;
        (Some(cam), Some(view))
    } else {
        (None, None)
    };
    let io = CallIo {
        mic: audio.mic.clone(),
        speaker: audio.speaker.clone(),
        video: match (&camera, &viewer) {
            (Some(c), Some(v)) => Some(video_io(c, v)),
            _ => None,
        },
    };
    Ok(Media {
        audio,
        camera,
        viewer,
        io,
    })
}

/// Enquanto houver vídeo recebido: se ele quebrar (perda de pacotes), pede um quadro-chave ao outro lado.
fn watch_keyframes(app: AppHandle, call_id: String) {
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            let broken = {
                let g = current();
                match g.as_ref().filter(|c| c.view.call_id == call_id) {
                    None => return,
                    Some(c) => c.viewer.as_ref().is_some_and(|v| {
                        v.broken.swap(false, std::sync::atomic::Ordering::Relaxed)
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
    let Media {
        audio,
        camera,
        viewer,
        io,
    } = open_media(&core.dir, video)?;
    let name = name_of(&core, &jid).await;
    let id = engine(&core)
        .await?
        .place_call(&jid, io)
        .await
        .map_err(|e| match e {
            EngineError::Offline => "sem conexão com o WhatsApp".to_owned(),
            other => other.to_string(),
        })?;
    {
        let mut g = current();
        // O motor pode ter mandado "tocando" antes; o estado mais recente fica.
        *g = Some(Current {
            view: ActiveCall {
                call_id: id.clone(),
                peer: jid,
                name,
                from_me: true,
                video,
                phase: CallPhase::Ringing,
                muted: false,
                live_since: None,
                echo_delay_ms: 0,
                camera_on: camera.is_some(),
                peer_video: false,
                peer_wants_video: false,
                group: None,
                participants: vec![],
            },
            audio: Some(audio),
            camera,
            viewer,
        });
    }
    emit(&app);
    if video {
        watch_keyframes(app, id);
    }
    Ok(())
}

/// Chamada de voz em grupo (J04): toca para os participantes atuais do grupo.
#[tauri::command]
#[specta::specta]
pub(crate) async fn start_group_call(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
) -> Result<(), String> {
    if !jid.ends_with("@g.us") || ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err(EngineError::InvalidChat.to_string());
    }
    if current().is_some() {
        return Err("já existe uma chamada em andamento".into());
    }
    let Media { audio, io, .. } = open_media(&core.dir, false)?;
    let j = jid.clone();
    let name = with_db(&core, move |c| {
        Ok(ponte_sync::chat_summary(c, &j)?.map(|s| s.title))
    })
    .await?
    .unwrap_or_else(|| "Grupo".into());
    let id = engine(&core)
        .await?
        .place_group_call(&jid, io)
        .await
        .map_err(|e| e.to_string())?;
    *current() = Some(Current {
        view: ActiveCall {
            call_id: id,
            peer: jid.clone(),
            name,
            from_me: true,
            video: false,
            phase: CallPhase::Ringing,
            muted: false,
            live_since: None,
            echo_delay_ms: 0,
            camera_on: false,
            peer_video: false,
            peer_wants_video: false,
            group: Some(jid),
            participants: vec![],
        },
        audio: Some(audio),
        camera: None,
        viewer: None,
    });
    emit(&app);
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
    let ok = current().as_ref().is_some_and(|c| {
        c.view.call_id == call_id && c.view.phase == CallPhase::Ringing && !c.view.from_me
    });
    if !ok {
        return Err("essa chamada não está mais tocando".into());
    }
    #[cfg(windows)]
    crate::notify::remove_call(&call_id);
    // Vídeo em grupo ainda não: a chamada de vídeo em grupo é atendida só com áudio.
    let offered_video = current()
        .as_ref()
        .is_some_and(|c| c.view.video && c.view.group.is_none());
    let video = video && offered_video;
    let Media {
        audio,
        camera,
        viewer,
        io,
    } = open_media(&core.dir, video)?;
    engine(&core)
        .await?
        .accept_call(&call_id, io)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(c) = current().as_mut().filter(|c| c.view.call_id == call_id) {
        c.audio = Some(audio);
        c.view.camera_on = camera.is_some();
        c.camera = camera;
        c.viewer = viewer;
        if c.view.phase == CallPhase::Ringing {
            c.view.phase = CallPhase::Connecting;
        }
    }
    emit(&app);
    if video {
        watch_keyframes(app, call_id);
    }
    Ok(())
}

/// Liga ou desliga a câmera durante a chamada (J03). Ligar também aceita o pedido de vídeo do outro lado.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_camera(
    app: AppHandle,
    core: State<'_, Core>,
    on: bool,
) -> Result<(), String> {
    let id = current()
        .as_ref()
        .filter(|c| matches!(c.view.phase, CallPhase::Live | CallPhase::Connecting))
        .map(|c| c.view.call_id.clone())
        .ok_or("nenhuma chamada em andamento")?;
    if on {
        let cam = ponte_video::Sender::start(crate::devices::load(&core.dir).camera)
            .map_err(|e| e.to_string())?;
        let had_viewer = current().as_ref().is_some_and(|c| c.viewer.is_some());
        let viewer = if had_viewer {
            None
        } else {
            Some(ponte_video::Viewer::start().map_err(|e| e.to_string())?)
        };
        let io = {
            let g = current();
            let v = viewer
                .as_ref()
                .or_else(|| g.as_ref().and_then(|c| c.viewer.as_ref()))
                .ok_or("vídeo indisponível")?;
            video_io(&cam, v)
        };
        engine(&core)
            .await?
            .set_call_video(&id, Some(io))
            .await
            .map_err(|e| e.to_string())?;
        if let Some(c) = current().as_mut().filter(|c| c.view.call_id == id) {
            c.camera = Some(cam);
            if let Some(v) = viewer {
                c.viewer = Some(v);
            }
            c.view.camera_on = true;
            c.view.video = true;
            c.view.peer_wants_video = false;
        }
        if !had_viewer {
            watch_keyframes(app.clone(), id);
        }
    } else {
        engine(&core)
            .await?
            .set_call_video(&id, None)
            .await
            .map_err(|e| e.to_string())?;
        if let Some(c) = current().as_mut().filter(|c| c.view.call_id == id) {
            c.camera = None;
            c.view.camera_on = false;
        }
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
