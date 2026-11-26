//! Chamadas de voz 1:1 (Fase 10, J01, J02, J05, J08): ligar, atender, recusar, desligar e mudo, com o áudio do
//! `ponte-audio` (microfone e alto-falante do Windows, cancelamento de eco). Uma chamada de cada vez, como no app
//! oficial. A interface acompanha pelo `CallStateEvent`; a chamada recebida também chega como aviso do Windows.

use std::sync::Mutex;

use ponte_core_domain::call::CallPhase;
use ponte_sync::CallView;
use ponte_wa_adapter::{CallIo, EngineError};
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
}

/// O estado da chamada mudou (ou chegou uma chamada).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct CallStateEvent(pub Option<ActiveCall>);

struct Current {
    view: ActiveCall,
    /// Áudio da chamada: existe só depois de atender/ligar; parar = descartar.
    audio: Option<ponte_audio::CallAudio>,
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
    group: bool,
) {
    let busy = current().is_some();
    if busy {
        // Já em chamada: a nova não toca aqui (o celular continua tocando).
        return;
    }
    let name = name_of(core, &from).await;
    *current() = Some(Current {
        view: ActiveCall {
            call_id: call_id.clone(),
            peer: from,
            name: name.clone(),
            from_me: false,
            video,
            phase: CallPhase::Ringing,
            muted: false,
            live_since: None,
            echo_delay_ms: 0,
        },
        audio: None,
    });
    emit(app);
    #[cfg(windows)]
    {
        let tx = core
            .notify_tx
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        if let Some(tx) = tx {
            let kind = if group {
                "Chamada de voz em grupo"
            } else if video {
                "Chamada de vídeo"
            } else {
                "Chamada de voz"
            };
            if let Err(e) = crate::notify::show_call(&call_id, &name, kind, !group && !video, tx) {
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
            c.audio = None;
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

fn open_audio() -> Result<(ponte_audio::CallAudio, CallIo), String> {
    let audio = ponte_audio::CallAudio::start().map_err(|e| e.to_string())?;
    let io = CallIo {
        mic: audio.mic.clone(),
        speaker: audio.speaker.clone(),
    };
    Ok((audio, io))
}

/// Chamada atual (para a interface ao abrir).
#[tauri::command]
#[specta::specta]
pub(crate) async fn current_call() -> Result<Option<ActiveCall>, String> {
    Ok(snapshot())
}

/// Ligar para uma pessoa (J02).
#[tauri::command]
#[specta::specta]
pub(crate) async fn start_call(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
) -> Result<(), String> {
    if !jid.ends_with("@s.whatsapp.net") || ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err("chamadas de voz são entre duas pessoas".into());
    }
    if current().is_some() {
        return Err("já existe uma chamada em andamento".into());
    }
    let (audio, io) = open_audio()?;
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
                call_id: id,
                peer: jid,
                name,
                from_me: true,
                video: false,
                phase: CallPhase::Ringing,
                muted: false,
                live_since: None,
                echo_delay_ms: 0,
            },
            audio: Some(audio),
        });
    }
    emit(&app);
    Ok(())
}

/// Atender a chamada que está tocando (J01).
#[tauri::command]
#[specta::specta]
pub(crate) async fn accept_call(
    app: AppHandle,
    core: State<'_, Core>,
    call_id: String,
) -> Result<(), String> {
    let ok = current().as_ref().is_some_and(|c| {
        c.view.call_id == call_id && c.view.phase == CallPhase::Ringing && !c.view.from_me
    });
    if !ok {
        return Err("essa chamada não está mais tocando".into());
    }
    #[cfg(windows)]
    crate::notify::remove_call(&call_id);
    let (audio, io) = open_audio()?;
    engine(&core)
        .await?
        .accept_call(&call_id, io)
        .await
        .map_err(|e| e.to_string())?;
    if let Some(c) = current().as_mut().filter(|c| c.view.call_id == call_id) {
        c.audio = Some(audio);
        if c.view.phase == CallPhase::Ringing {
            c.view.phase = CallPhase::Connecting;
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
        c.audio = None;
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
