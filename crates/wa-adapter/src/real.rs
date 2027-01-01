//! Motor de produção sobre o whatsapp-rust (ADR 0001): vinculação, sessão persistente cifrada e reconexão.
//!
//! - A sessão fica em `protocol.db`, cifrado com a chave mestra (ADR 0003).
//! - A reconexão automática é da biblioteca; este motor só traduz os eventos.
//! - No celular, este computador aparece como "Ponte Messenger" em "Dispositivos conectados" (identidade própria, ADR 0007).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ponte_core_domain::chat::{
    Activity, ChatAction, MediaRef, MessageAction, MessageKind, MessageStatus, Quote, SyncFact,
};
use ponte_core_domain::{ConnectionState, DomainEvent, Jid as DomainJid, PairingSecret};
use ponte_security::MasterKey;
use ponte_security::media_file::EncFile;
use tokio::sync::broadcast;
use wacore::store::DevicePropsOverride;
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::{Bot, BotHandle, Client, Event, InboundMessage, Jid};
use whatsapp_rust::types::durability_hook::{HistorySyncCaptureHook, InboundDurabilityHook};

use crate::inbox::{self, InboxHandle};
use crate::{
    EngineError, MemberRefused, MsgRef, ReadMark, SyncSink, WaEngine, convert,
    fact_for_message_action, facts_for_action, map, normalize_phone, now_ms, protocol_db,
};
use ponte_core_domain::group::{GroupAction, GroupInfo, GroupMember, GroupRole};

/// Mensagens enviadas por este motor aguardando a confirmação do servidor: id → conversa.
/// O ACK do servidor traz só o id; a conversa vem daqui.
pub(crate) type Inflight = Arc<Mutex<HashMap<String, String>>>;

pub(crate) type SharedState = Arc<Mutex<ConnectionState>>;

/// Nome do dispositivo mostrado no celular.
pub const DEVICE_NAME: &str = "Ponte Messenger";

struct Running {
    handle: BotHandle,
    client: Arc<Client>,
    inbox: InboxHandle,
}

pub struct WhatsAppRustEngine {
    protocol_db: PathBuf,
    key: Arc<MasterKey>,
    sink: Arc<dyn SyncSink>,
    tx: broadcast::Sender<DomainEvent>,
    state: SharedState,
    running: tokio::sync::Mutex<Option<Running>>,
    inflight: Inflight,
    calls: CallsState,
}

/// Chamadas: ofertas tocando, chamadas em andamento e o que se sabe de cada uma (para o histórico).
#[derive(Default)]
pub(crate) struct Calls {
    offers: HashMap<String, Box<whatsapp_rust::wacore::types::call::IncomingCall>>,
    live: HashMap<String, Arc<whatsapp_rust::voip::CallHandle>>,
    meta: HashMap<String, CallMeta>,
    /// Sinal de "precisa de quadro-chave" da câmera de cada chamada com vídeo.
    keyframe: HashMap<String, Arc<std::sync::atomic::AtomicBool>>,
    /// Pedido do outro lado para ligar o vídeo (aceitar usa este token).
    upgrade: HashMap<String, whatsapp_rust::voip::VideoUpgradeToken>,
}

/// Ponte do vídeo: a biblioteca usa `Sender<VideoFrame>`; o app recebe os bytes H.264 com quem mandou (em grupo).
fn video_ports(
    v: crate::VideoIo,
    client: Arc<Client>,
) -> (
    whatsapp_rust::async_channel::Receiver<Vec<u8>>,
    whatsapp_rust::async_channel::Sender<whatsapp_rust::voip_control::VideoFrame>,
    Arc<std::sync::atomic::AtomicBool>,
) {
    let (tx, rx) =
        whatsapp_rust::async_channel::bounded::<whatsapp_rust::voip_control::VideoFrame>(8);
    let sink = v.sink;
    tokio::spawn(async move {
        let mut names: HashMap<Jid, String> = HashMap::new();
        while let Ok(f) = rx.recv().await {
            let from = match &f.sender {
                Some(j) => {
                    if !names.contains_key(j) {
                        let pn = pn_of(&client, j).await;
                        names.insert(j.clone(), pn);
                    }
                    names.get(j).cloned()
                }
                None => None,
            };
            // Tela atrasada: descarta (vídeo velho é pior que um quadro a menos).
            let _ = sink.try_send(crate::VideoUnit {
                from,
                data: f.data,
                orientation: f.orientation & 3,
            });
        }
    });
    (v.source, tx, v.keyframe_needed)
}

#[derive(Clone)]
struct CallMeta {
    peer: String,
    from_me: bool,
    video: bool,
    group: Option<String>,
    started_ms: i64,
    answered_ms: Option<i64>,
    declined: bool,
    failed: bool,
}

pub(crate) type CallsState = Arc<Mutex<Calls>>;

fn lock_calls(c: &CallsState) -> std::sync::MutexGuard<'_, Calls> {
    c.lock().unwrap_or_else(|p| p.into_inner())
}

/// Grava o registro da chamada no histórico (sem esperar).
fn record_call(
    sink: &Arc<dyn SyncSink>,
    tx: &broadcast::Sender<DomainEvent>,
    id: &str,
    m: &CallMeta,
    outcome: ponte_core_domain::call::CallOutcome,
) {
    let duration = m.answered_ms.map_or(0, |a| {
        u32::try_from((now_ms() - a).max(0) / 1000).unwrap_or(u32::MAX)
    });
    let fact = SyncFact::Call(ponte_core_domain::call::CallRecord {
        id: id.to_owned(),
        peer: m.peer.clone(),
        from_me: m.from_me,
        video: m.video,
        group: m.group.clone(),
        started_ms: m.started_ms,
        duration_secs: if outcome == ponte_core_domain::call::CallOutcome::Answered {
            duration
        } else {
            0
        },
        outcome,
        at_ms: now_ms(),
    });
    let (sink, tx) = (sink.clone(), tx.clone());
    tokio::spawn(async move {
        if apply_blocking(sink, vec![fact]).await.is_ok() {
            let _ = tx.send(DomainEvent::ChatsChanged);
        }
    });
}

fn emit_phase(
    tx: &broadcast::Sender<DomainEvent>,
    id: &str,
    phase: ponte_core_domain::call::CallPhase,
) {
    let _ = tx.send(DomainEvent::CallState {
        call_id: id.to_owned(),
        phase,
    });
}

/// Sinalização vinda do servidor: chamada recebida, desistência, recusa, perdida, atendida em outro aparelho.
/// Preferências da conta mudadas em outro aparelho (K07, K08).
fn on_account_event(ev: &Event, client: &Client, tx: &broadcast::Sender<DomainEvent>) {
    use ponte_core_domain::privacy::setting;
    let (key, value) = match ev {
        Event::DisableLinkPreviewsUpdate(u) => (
            setting::LINK_PREVIEWS_OFF,
            if u.previews_disabled { "1" } else { "0" }.to_owned(),
        ),
        Event::DisappearingModeChanged(d) => {
            let own = [client.pn(), client.lid()]
                .into_iter()
                .flatten()
                .any(|j| j.user == d.from.user);
            if !own {
                return;
            }
            (setting::DEFAULT_TIMER, d.duration.to_string())
        }
        _ => return,
    };
    let _ = tx.send(DomainEvent::AccountSetting {
        key: key.to_owned(),
        value,
    });
}

fn privacy_category(k: crate::PrivacyKey) -> whatsapp_rust::wacore::iq::privacy::PrivacyCategory {
    use crate::PrivacyKey as K;
    use whatsapp_rust::wacore::iq::privacy::PrivacyCategory as C;
    match k {
        K::LastSeen => C::Last,
        K::Online => C::Online,
        K::Photo => C::Profile,
        K::About => C::Status,
        K::ReadReceipts => C::ReadReceipts,
        K::GroupAdd => C::GroupAdd,
        K::Calls => C::CallAdd,
    }
}

fn privacy_value(c: crate::PrivacyChoice) -> whatsapp_rust::wacore::iq::privacy::PrivacyValue {
    use crate::PrivacyChoice as P;
    use whatsapp_rust::wacore::iq::privacy::PrivacyValue as V;
    match c {
        P::Everyone => V::All,
        P::Contacts => V::Contacts,
        P::ContactsExcept => V::ContactBlacklist,
        P::Nobody => V::None,
        P::MatchLastSeen => V::MatchLastSeen,
        P::Known => V::Known,
    }
}

fn privacy_choice(
    v: &whatsapp_rust::wacore::iq::privacy::PrivacyValue,
) -> Option<crate::PrivacyChoice> {
    use crate::PrivacyChoice as P;
    use whatsapp_rust::wacore::iq::privacy::PrivacyValue as V;
    Some(match v {
        V::All => P::Everyone,
        V::Contacts => P::Contacts,
        V::ContactBlacklist => P::ContactsExcept,
        V::None => P::Nobody,
        V::MatchLastSeen => P::MatchLastSeen,
        V::Known => P::Known,
        _ => return None,
    })
}

fn on_call_event(
    ev: &Event,
    calls: &CallsState,
    sink: &Arc<dyn SyncSink>,
    tx: &broadcast::Sender<DomainEvent>,
) {
    use ponte_core_domain::call::{CallEndReason, CallOutcome, CallPhase, end_reason, outcome_for};
    use whatsapp_rust::wacore::types::call::CallAction as A;
    match ev {
        Event::IncomingCall(call) => match &call.action {
            A::Offer {
                call_id,
                call_creator,
                caller_pn,
                is_video,
                group_jid,
                ..
            } => {
                let peer = convert::strip_device(
                    &caller_pn
                        .as_ref()
                        .unwrap_or(call_creator)
                        .to_non_ad_string(),
                );
                let meta = CallMeta {
                    peer: peer.clone(),
                    from_me: false,
                    video: *is_video,
                    group: group_jid.as_ref().map(|g| g.to_non_ad_string()),
                    started_ms: now_ms(),
                    answered_ms: None,
                    declined: false,
                    failed: false,
                };
                {
                    let mut c = lock_calls(calls);
                    c.offers.insert(call_id.clone(), call.clone());
                    c.meta.insert(call_id.clone(), meta.clone());
                }
                record_call(sink, tx, call_id, &meta, CallOutcome::Missed);
                if let Ok(from) = DomainJid::parse(&peer) {
                    let _ = tx.send(DomainEvent::IncomingCall {
                        call_id: call_id.clone(),
                        from,
                        video: *is_video,
                        group: group_jid
                            .as_ref()
                            .and_then(|g| DomainJid::parse(&g.to_non_ad_string()).ok()),
                    });
                }
            }
            A::Terminate {
                call_id, reason, ..
            } => {
                let (offer, meta, live) = {
                    let mut c = lock_calls(calls);
                    let offer = c.offers.remove(call_id);
                    (
                        offer,
                        c.meta.get(call_id).cloned(),
                        c.live.contains_key(call_id),
                    )
                };
                // Chamada atendida: o fim vem pelo ouvinte da chamada. Aqui só a que ainda tocava.
                if offer.is_some() && !live {
                    let r = end_reason(reason.as_deref(), false);
                    emit_phase(tx, call_id, CallPhase::Ended { reason: r });
                    if let Some(m) = meta {
                        record_call(sink, tx, call_id, &m, outcome_for(false, false, r));
                    }
                    lock_calls(calls).meta.remove(call_id);
                }
            }
            A::Reject {
                call_id, reason, ..
            } => {
                // Recusa explícita da outra pessoa (sem motivo); "busy"/"enc" são de um aparelho só.
                if reason.is_none()
                    && let Some(m) = lock_calls(calls).meta.get_mut(call_id)
                {
                    m.declined = true;
                }
            }
            _ => {}
        },
        Event::MissedCall(mc) => {
            let peer = convert::strip_device(&mc.from.to_non_ad_string());
            let meta = CallMeta {
                peer,
                from_me: false,
                video: false,
                group: None,
                started_ms: mc.timestamp.as_millis(),
                answered_ms: None,
                declined: false,
                failed: false,
            };
            record_call(sink, tx, &mc.call_id, &meta, CallOutcome::Missed);
        }
        Event::CallEndedElsewhere(e) => {
            let meta = {
                let mut c = lock_calls(calls);
                c.offers.remove(&e.call_id);
                c.meta.remove(&e.call_id)
            };
            emit_phase(
                tx,
                &e.call_id,
                CallPhase::Ended {
                    reason: CallEndReason::Elsewhere,
                },
            );
            if let Some(m) = meta {
                record_call(sink, tx, &e.call_id, &m, CallOutcome::Answered);
            }
        }
        _ => {}
    }
}

/// Acompanha uma chamada em andamento até o fim: áudio conectado, falhas, desligamento.
fn watch_call(
    handle: Arc<whatsapp_rust::voip::CallHandle>,
    calls: CallsState,
    sink: Arc<dyn SyncSink>,
    tx: broadcast::Sender<DomainEvent>,
    client: Arc<Client>,
) {
    use ponte_core_domain::call::{CallEndReason, CallOutcome, CallPhase, outcome_for};
    use whatsapp_rust::voip::CallEvent as E;
    let id = handle.call_id().to_owned();
    let events = handle.take_events();
    tokio::spawn(async move {
        if let Some(mut events) = events {
            // Qualidade (0.1.14): a cada 2 s, quanto do que chegou se perdeu; só avisa quando muda.
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(2));
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut last_stats = handle.media_stats();
            let mut last_quality = None;
            loop {
                tokio::select! {
                    () = handle.wait_ended() => break,
                    _ = tick.tick() => {
                        let now = handle.media_stats();
                        let w = ponte_core_domain::call::QualityWindow {
                            audio_decoded: now.audio_frames_decoded.saturating_sub(last_stats.audio_frames_decoded),
                            audio_concealed: now.audio_frames_concealed.saturating_sub(last_stats.audio_frames_concealed),
                            video_received: now.video_rtp_received.saturating_sub(last_stats.video_rtp_received),
                            video_lost: now.video_rtp_lost.saturating_sub(last_stats.video_rtp_lost),
                        };
                        last_stats = now;
                        if let Some(q) = ponte_core_domain::call::quality_of(w)
                            && last_quality != Some(q)
                        {
                            last_quality = Some(q);
                            let _ = tx.send(DomainEvent::CallQuality { call_id: id.clone(), level: q });
                        }
                    }
                    ev = events.recv() => match ev {
                        Ok(E::MediaConnected) => {
                            let m = {
                                let mut c = lock_calls(&calls);
                                c.meta.get_mut(&id).map(|m| {
                                    m.answered_ms.get_or_insert_with(now_ms);
                                    m.clone()
                                })
                            };
                            emit_phase(&tx, &id, CallPhase::Live);
                            if let Some(m) = m {
                                record_call(&sink, &tx, &id, &m, CallOutcome::Answered);
                            }
                        }
                        Ok(E::GroupUpdated(u)) => {
                            let mut list = vec![];
                            for p in &u.participants {
                                let jid = pn_of(&client, &p.jid).await;
                                if let Ok(j) = DomainJid::parse(&jid) {
                                    list.push((j, p.state.clone().unwrap_or_default()));
                                }
                            }
                            let _ = tx.send(DomainEvent::CallParticipants {
                                call_id: id.clone(),
                                participants: list,
                            });
                        }
                        Ok(E::ActiveSpeaker { participant }) => {
                            let who = match participant {
                                Some(p) => DomainJid::parse(&pn_of(&client, &p).await).ok(),
                                None => None,
                            };
                            let _ = tx.send(DomainEvent::CallSpeaker { call_id: id.clone(), participant: who });
                        }
                        Ok(E::HandRaised { participant, raised }) => {
                            if let Ok(j) = DomainJid::parse(&pn_of(&client, &participant).await) {
                                let _ = tx.send(DomainEvent::CallHand { call_id: id.clone(), participant: j, raised });
                            }
                        }
                        Ok(E::Reaction { participant, emoji, removed, .. }) => {
                            if let Ok(j) = DomainJid::parse(&pn_of(&client, &participant).await) {
                                let emoji = emoji.filter(|e| !removed && !e.is_empty());
                                let _ = tx.send(DomainEvent::CallReaction { call_id: id.clone(), participant: j, emoji });
                            }
                        }
                        Ok(E::ScreenShareChanged { participant, screen_share }) => {
                            use whatsapp_rust::wacore::types::group_call::ScreenShareState as S;
                            if let Ok(j) = DomainJid::parse(&pn_of(&client, &participant).await) {
                                let sharing = matches!(screen_share.state, S::Started);
                                let _ = tx.send(DomainEvent::CallScreenShare { call_id: id.clone(), participant: j, sharing });
                            }
                        }
                        Ok(E::WaitingRoomUpdated(w)) => {
                            let mut waiting = vec![];
                            for u in &w.users {
                                let pn = match &u.pn {
                                    Some(p) => p.to_non_ad_string(),
                                    None => pn_of(&client, &u.jid).await,
                                };
                                if let Ok(j) = DomainJid::parse(&pn) {
                                    waiting.push(j);
                                }
                            }
                            let _ = tx.send(DomainEvent::CallWaitingRoom {
                                call_id: id.clone(),
                                admin: w.is_admin,
                                approval: w.enabled,
                                waiting,
                            });
                        }
                        Ok(E::VideoKeyframeNeeded) => {
                            if let Some(k) = lock_calls(&calls).keyframe.get(&id) {
                                k.store(true, std::sync::atomic::Ordering::Relaxed);
                            }
                        }
                        Ok(E::PeerVideoStateChanged { state, upgrade_token, .. }) => {
                            use whatsapp_rust::wacore::types::call::VideoState as V;
                            let upgrade = matches!(state, V::UpgradeRequest | V::UpgradeRequestV2);
                            if upgrade && let Some(t) = upgrade_token {
                                lock_calls(&calls).upgrade.insert(id.clone(), t);
                            }
                            let _ = tx.send(DomainEvent::CallVideo {
                                call_id: id.clone(),
                                peer_video: matches!(state, V::Enabled | V::UpgradeAccept),
                                upgrade_request: upgrade,
                            });
                        }
                        // Diagnóstico do som (só quantidades e nomes de codec, nada do conteúdo nem de quem fala).
                        Ok(E::AudioSilent { silent_for_ms, rtp_received, frames_produced, dominant_reason }) => {
                            tracing::warn!(ms = ?silent_for_ms, pacotes = rtp_received, quadros = frames_produced, motivo = ?dominant_reason, "chamada: o áudio chega mas não vira som");
                        }
                        Ok(E::AudioReceptionStalled { silent_for_ms }) => {
                            tracing::warn!(ms = ?silent_for_ms, "chamada: o áudio do outro lado parou de chegar");
                        }
                        Ok(E::AudioCodecSwitched { from, to, source, packets_observed }) => {
                            tracing::info!(de = ?from, para = ?to, origem = ?source, pacotes = packets_observed, "chamada: codec de áudio trocado");
                        }
                        Ok(E::AudioCodecSourceIsFixed { sending, peer_expects, .. }) => {
                            tracing::warn!(enviando = ?sending, esperado = ?peer_expects, "chamada: o outro lado espera outro codec");
                        }
                        Ok(E::AudioFormatMismatch { expected_rate, received_rates }) => {
                            tracing::warn!(esperado = expected_rate, recebido = ?received_rates, "chamada: taxa de áudio incompatível");
                        }
                        Ok(E::OutboundMediaDropped { video_access_units, packets }) => {
                            tracing::debug!(video = video_access_units, pacotes = packets, "chamada: envio atrasado descartou mídia");
                        }
                        Ok(ref ev @ (E::RelayAllocateFailed(_) | E::RelayAllocateTimedOut | E::MediaSetupFailed(_) | E::RelayReconnectTimedOut)) => {
                            let motivo = match ev {
                                E::RelayAllocateFailed(code) => format!("relay recusou ({code})"),
                                E::RelayAllocateTimedOut => "relay não respondeu".to_owned(),
                                E::MediaSetupFailed(_) => "mídia não montou".to_owned(),
                                _ => "relay não reconectou".to_owned(),
                            };
                            tracing::warn!(motivo, "chamada: falha na mídia");
                            if let Some(m) = lock_calls(&calls).meta.get_mut(&id) {
                                m.failed = true;
                            }
                            let _ = handle.terminate().await;
                        }
                        Ok(_) => {}
                        Err(_) => {
                            handle.wait_ended().await;
                            break;
                        }
                    },
                }
            }
        } else {
            handle.wait_ended().await;
        }
        // Resumo do recebimento (só contagens e tipos de carga, nada do conteúdo nem de quem fala):
        // é o que diz por que uma chamada ficou muda.
        let st = handle.media_stats();
        tracing::info!(
            rtp = st.rtp_received,
            tipo_inesperado = st.rtp_payload_type_unexpected,
            ultimo_tipo = st.last_unexpected_payload_type,
            srtp_falhou = st.srtp_unprotect_failed,
            decodificados = st.audio_frames_decoded,
            mascarados = st.audio_frames_concealed,
            trocas_codec = st.codec_switches,
            "chamada: recebimento do áudio"
        );
        let m = {
            let mut c = lock_calls(&calls);
            c.live.remove(&id);
            c.keyframe.remove(&id);
            c.upgrade.remove(&id);
            c.meta.remove(&id)
        };
        let Some(m) = m else { return };
        let answered = m.answered_ms.is_some();
        let reason = if m.declined && !answered {
            CallEndReason::Declined
        } else if m.failed {
            CallEndReason::Failed
        } else if answered {
            CallEndReason::Hangup
        } else {
            CallEndReason::NoAnswer
        };
        emit_phase(&tx, &id, CallPhase::Ended { reason });
        record_call(
            &sink,
            &tx,
            &id,
            &m,
            outcome_for(m.from_me, answered, reason),
        );
    });
}

/// Como o Ponte se apresenta ao vincular (o que o celular mostra em "Aparelhos conectados"): o nome do Ponte e o tipo
/// "aplicativo de computador" (DESKTOP), que é o que ele é. Sem tipo (UNKNOWN, o padrão da biblioteca) o celular não
/// mostra nome nem plataforma. Não se passa por navegador nem pelo app oficial do Windows (UWP). Só vale para as
/// vinculações feitas depois: o servidor guarda o que foi informado no pareamento.
fn device_props() -> DevicePropsOverride {
    DevicePropsOverride::new()
        .with_os(DEVICE_NAME)
        .with_platform_type(waproto::whatsapp::device_props::PlatformType::DESKTOP)
}

fn link_media(video: bool) -> whatsapp_rust::wacore::types::group_call::CallLinkMedia {
    use whatsapp_rust::wacore::types::group_call::CallLinkMedia as M;
    if video { M::Video } else { M::Audio }
}

impl WhatsAppRustEngine {
    /// A chamada em andamento com este id.
    fn live_call(
        &self,
        call_id: &str,
    ) -> Result<Arc<whatsapp_rust::voip::CallHandle>, EngineError> {
        lock_calls(&self.calls)
            .live
            .get(call_id)
            .cloned()
            .ok_or_else(|| EngineError::Rejected("nenhuma chamada em andamento".into()))
    }
}

/// Erro de chamada → erro do motor.
fn call_error(e: whatsapp_rust::CallError) -> EngineError {
    EngineError::Engine(e.to_string())
}

impl WhatsAppRustEngine {
    pub fn new(protocol_db: PathBuf, key: Arc<MasterKey>, sink: Arc<dyn SyncSink>) -> Self {
        let (tx, _) = broadcast::channel(1_024);
        Self {
            protocol_db,
            key,
            sink,
            tx,
            state: Arc::new(Mutex::new(ConnectionState::NotLinked)),
            running: tokio::sync::Mutex::new(None),
            inflight: Arc::default(),
            calls: Arc::default(),
        }
    }

    async fn client(&self) -> Result<Arc<Client>, EngineError> {
        self.running
            .lock()
            .await
            .as_ref()
            .map(|r| r.client.clone())
            .ok_or(EngineError::NotRunning)
    }

    /// Cliente pronto para enviar: rodando e conectado.
    async fn online(&self) -> Result<Arc<Client>, EngineError> {
        let client = self.client().await?;
        if self.state() != ConnectionState::Connected {
            return Err(EngineError::Offline);
        }
        Ok(client)
    }

    fn set(
        state: &Mutex<ConnectionState>,
        tx: &broadcast::Sender<DomainEvent>,
        s: ConnectionState,
    ) {
        let mut cur = state.lock().unwrap_or_else(|p| p.into_inner());
        if *cur != s {
            *cur = s.clone();
            let _ = tx.send(DomainEvent::ConnectionChanged(s));
        }
    }
}

#[async_trait]
impl WaEngine for WhatsAppRustEngine {
    async fn start(&self) -> Result<(), EngineError> {
        let mut running = self.running.lock().await;
        if running.is_some() {
            return Err(EngineError::AlreadyRunning);
        }
        let db = protocol_db::open(&self.protocol_db, &self.key).await?;
        let devices = db
            .list_devices()
            .await
            .map_err(|e| EngineError::Storage(e.to_string()))?;
        let linked = devices.iter().any(|d| d.linked);
        let store = match devices.first() {
            Some(d) => db.store(d.id),
            None => db
                .create_device()
                .await
                .map_err(|e| EngineError::Storage(e.to_string()))?,
        };
        Self::set(
            &self.state,
            &self.tx,
            if linked {
                ConnectionState::Connecting
            } else {
                ConnectionState::Pairing
            },
        );

        let durability = Arc::new(Durability {
            sink: self.sink.clone(),
            tx: self.tx.clone(),
        });
        let keeper = Arc::new(HistoryKeeper {
            sink: self.sink.clone(),
        });
        let bot = Bot::builder()
            .with_backend(store)
            .with_device_props(device_props())
            .with_inbound_durability_hook_arc(durability)
            .with_history_sync_capture_hook_arc(keeper)
            .build()
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?;
        let client = bot.client();
        let inbox = inbox::attach(
            &client,
            inbox::Ctx {
                state: self.state.clone(),
                tx: self.tx.clone(),
                sink: self.sink.clone(),
                inflight: self.inflight.clone(),
                calls: self.calls.clone(),
            },
        );
        let handle = bot.spawn();
        *running = Some(Running {
            handle,
            client,
            inbox,
        });
        Ok(())
    }

    async fn stop(&self) -> Result<(), EngineError> {
        let r = self
            .running
            .lock()
            .await
            .take()
            .ok_or(EngineError::NotRunning)?;
        let _report = r.handle.shutdown().await;
        r.inbox.close().await;
        let cur = self.state();
        if !matches!(cur, ConnectionState::LoggedOut | ConnectionState::NotLinked) {
            Self::set(
                &self.state,
                &self.tx,
                ConnectionState::Disconnected {
                    retry_in_secs: None,
                },
            );
        }
        Ok(())
    }

    fn state(&self) -> ConnectionState {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    fn subscribe(&self) -> broadcast::Receiver<DomainEvent> {
        self.tx.subscribe()
    }

    async fn request_pair_code(&self, phone: &str) -> Result<PairingSecret, EngineError> {
        let phone_number = normalize_phone(phone)?;
        if !matches!(
            self.state(),
            ConnectionState::Pairing | ConnectionState::NotLinked
        ) {
            return Err(EngineError::AlreadyLinked);
        }
        let client = self
            .running
            .lock()
            .await
            .as_ref()
            .map(|r| r.client.clone())
            .ok_or(EngineError::NotRunning)?;
        let code = client
            .pair_with_code(PairCodeOptions {
                phone_number,
                show_push_notification: true,
                // O código por número exige um sistema de verdade no nome exibido; sem isso o nome do Ponte vira "Linux".
                display_os: Some("Windows".into()),
                ..Default::default()
            })
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?;
        Ok(PairingSecret::new(code))
    }

    async fn chat_action(&self, chat: &str, action: ChatAction) -> Result<(), EngineError> {
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.client().await?;
        let ca = client.chat_actions();
        let r = match action {
            ChatAction::Pin { pinned: true } => ca.pin_chat(&jid).await,
            ChatAction::Pin { pinned: false } => ca.unpin_chat(&jid).await,
            ChatAction::Archive { archived: true } => ca.archive_chat(&jid, None).await,
            ChatAction::Archive { archived: false } => ca.unarchive_chat(&jid, None).await,
            ChatAction::Mute { until_ms: None } => ca.mute_chat(&jid).await,
            ChatAction::Mute { until_ms: Some(0) } => ca.unmute_chat(&jid).await,
            ChatAction::Mute { until_ms: Some(t) } => ca.mute_chat_until(&jid, t).await,
            ChatAction::MarkRead { read } => ca.mark_chat_as_read(&jid, read, None).await,
            ChatAction::Delete => ca.delete_chat(&jid, false, None).await,
            ChatAction::Clear => {
                ca.clear_chat_with_options(&jid, whatsapp_rust::ClearChatOptions::default(), None)
                    .await
            }
        };
        r.map_err(|e| EngineError::Engine(e.to_string()))?;
        // O WhatsApp não devolve a própria ação como evento: aplica localmente.
        apply_blocking(self.sink.clone(), facts_for_action(chat, action, now_ms())).await?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(())
    }

    async fn request_older(
        &self,
        chat: &str,
        oldest: &MsgRef,
        count: u32,
    ) -> Result<(), EngineError> {
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        client
            .fetch_message_history(
                &jid,
                &oldest.id,
                oldest.from_me,
                oldest.ts_ms,
                i32::try_from(count.clamp(1, 100)).unwrap_or(50),
            )
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?;
        Ok(())
    }

    async fn new_message_id(&self) -> Result<String, EngineError> {
        Ok(self.client().await?.generate_message_id().into_string())
    }

    async fn send_text(
        &self,
        chat: &str,
        id: &str,
        text: &str,
        quote: Option<&Quote>,
    ) -> Result<(), EngineError> {
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let mid =
            whatsapp_rust::MessageId::new(id).map_err(|e| EngineError::Rejected(e.to_string()))?;
        self.inflight
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id.to_owned(), chat.to_owned());
        let (s, c, i) = (self.sink.clone(), chat.to_owned(), id.to_owned());
        let link = tokio::task::spawn_blocking(move || s.link_card(&c, &i))
            .await
            .ok()
            .flatten();
        let req = whatsapp_rust::SendRequest::new(
            &jid,
            text_message(&client, &jid, text, quote, link.as_ref()),
        )
        .with_options(send_options(&self.sink, chat, id, mid).await);
        match client.send(req).await {
            Ok(_) => Ok(()),
            Err(e) => {
                self.inflight
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .remove(id);
                Err(send_error(e))
            }
        }
    }

    async fn message_action(
        &self,
        chat: &str,
        target: &MsgRef,
        action: &MessageAction,
    ) -> Result<(), EngineError> {
        use wacore::proto_helpers::MessageBuilderExt;
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let sender: Option<Jid> = target.sender.as_deref().and_then(|s| s.parse().ok());
        let rejected = |e: whatsapp_rust::MessageRefError| EngineError::Rejected(e.to_string());
        let mid = whatsapp_rust::MessageId::new(&target.id).map_err(rejected)?;
        let mref = whatsapp_rust::MessageRef::new(&jid, mid, sender.as_ref(), target.from_me)
            .map_err(rejected)?;
        let engine = |e: whatsapp_rust::features::AppStateError| EngineError::Engine(e.to_string());
        match action {
            MessageAction::React { emoji } => {
                client
                    .send_reaction(&mref, emoji)
                    .await
                    .map_err(send_error)?;
            }
            MessageAction::Edit { text } => {
                let req = whatsapp_rust::EditRequest::new(
                    mref,
                    waproto::whatsapp::Message::text(text.clone()),
                );
                client.edit_message(req).await.map_err(send_error)?;
            }
            MessageAction::Revoke => {
                client.revoke_message(&mref).await.map_err(send_error)?;
            }
            MessageAction::DeleteForMe => {
                client
                    .chat_actions()
                    .delete_message_for_me(&mref, true, Some(target.ts_ms / 1000))
                    .await
                    .map_err(engine)?;
            }
            MessageAction::Star { starred: true } => {
                client
                    .chat_actions()
                    .star_message(&mref)
                    .await
                    .map_err(engine)?;
            }
            MessageAction::Pin { secs: 0 } => {
                client.unpin_message(&mref).await.map_err(send_error)?;
            }
            MessageAction::Pin { secs } => {
                let d = match secs {
                    86_400 => whatsapp_rust::PinDuration::Hours24,
                    604_800 => whatsapp_rust::PinDuration::Days7,
                    2_592_000 => whatsapp_rust::PinDuration::Days30,
                    _ => return Err(EngineError::Rejected("prazo para fixar inválido".into())),
                };
                client.pin_message(&mref, d).await.map_err(send_error)?;
            }
            MessageAction::Star { starred: false } => {
                client
                    .chat_actions()
                    .unstar_message(&mref)
                    .await
                    .map_err(engine)?;
            }
        }
        apply_blocking(
            self.sink.clone(),
            vec![fact_for_message_action(chat, target, action, now_ms())],
        )
        .await?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(())
    }

    async fn upload_media(
        &self,
        kind: MessageKind,
        mut source: EncFile,
        scratch: &std::path::Path,
    ) -> Result<MediaRef, EngineError> {
        use std::io::{Seek, Write};
        let client = self.online().await?;
        let ty = Dl::media_type(kind);
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp = scratch.join(format!("{}-{}-{n}.up", std::process::id(), now_ms()));
        let t2 = tmp.clone();
        // Cifragem do WhatsApp em fluxo: lê o original decifrando aos poucos e grava o cifrado num temporário.
        let info = tokio::task::spawn_blocking(move || -> Result<_, EngineError> {
            let io = |e: std::io::Error| EngineError::Storage(e.to_string());
            source.seek(std::io::SeekFrom::Start(0)).map_err(io)?;
            let mut w = std::io::BufWriter::new(std::fs::File::create(&t2).map_err(io)?);
            let info = wacore::upload::encrypt_media_streaming(&mut source, &mut w, ty)
                .map_err(|e| EngineError::Engine(e.to_string()))?;
            w.flush().map_err(io)?;
            Ok(info)
        })
        .await
        .map_err(|e| EngineError::Engine(e.to_string()))?;
        let info = match info {
            Ok(i) => i,
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
        };
        let len = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
        let res = client
            .upload_stream(
                FileSource {
                    path: tmp.clone(),
                    len,
                },
                info,
                ty,
            )
            .await;
        let _ = std::fs::remove_file(&tmp);
        let r = res.map_err(|e| EngineError::Engine(e.to_string()))?;
        Ok(MediaRef {
            kind,
            direct_path: r.direct_path,
            media_key: r.media_key.as_bytes().to_vec(),
            file_enc_sha256: r.file_enc_sha256.as_bytes().to_vec(),
            file_sha256: r.file_sha256.as_bytes().to_vec(),
            file_length: r.file_length,
            mimetype: None,
            file_name: None,
            width: None,
            height: None,
            duration_secs: None,
            thumbnail: None,
            waveform: None,
            url: Some(r.url),
            sidecar: r.streaming_sidecar.map(|s| s.into_vec()),
            key_timestamp: Some(r.media_key_timestamp),
        })
    }

    async fn send_media(
        &self,
        chat: &str,
        id: &str,
        media: &MediaRef,
        caption: Option<&str>,
        quote: Option<&Quote>,
    ) -> Result<(), EngineError> {
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let mid =
            whatsapp_rust::MessageId::new(id).map_err(|e| EngineError::Rejected(e.to_string()))?;
        let mut msg = media_message(&client, &jid, media, caption, quote);
        let (s, c, i) = (self.sink.clone(), chat.to_owned(), id.to_owned());
        if media.kind == MessageKind::Video
            && tokio::task::spawn_blocking(move || s.is_gif(&c, &i))
                .await
                .unwrap_or(false)
            && let Some(v) = msg.video_message.as_option_mut()
        {
            // GIF (D04): toca em loop, sem som, no outro lado.
            v.gif_playback = Some(true);
        }
        let (s, c, i) = (self.sink.clone(), chat.to_owned(), id.to_owned());
        if media.kind == MessageKind::Sticker
            && let Ok(Some(audio)) =
                tokio::task::spawn_blocking(move || s.sticker_audio(&c, &i)).await
        {
            msg = audio_sticker_message(msg, &audio);
        }
        let (s, c, i) = (self.sink.clone(), chat.to_owned(), id.to_owned());
        if matches!(media.kind, MessageKind::Image | MessageKind::Video)
            && tokio::task::spawn_blocking(move || s.view_once(&c, &i))
                .await
                .unwrap_or(false)
        {
            msg = view_once_message(msg);
        }
        let (s, c, i) = (self.sink.clone(), chat.to_owned(), id.to_owned());
        if matches!(media.kind, MessageKind::Image | MessageKind::Video)
            && let Ok(Some(album)) = tokio::task::spawn_blocking(move || s.album_of(&c, &i)).await
        {
            // Álbum (D02): a mídia vai embrulhada, apontando para a mensagem "pai".
            let mut key = waproto::whatsapp::MessageKey::default();
            key.remote_jid = Some(chat.to_owned());
            key.from_me = Some(true);
            key.id = Some(album);
            msg = wacore::proto_helpers::wrap_as_album_child(msg, key);
        }
        self.inflight
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id.to_owned(), chat.to_owned());
        let req = whatsapp_rust::SendRequest::new(&jid, msg)
            .with_options(send_options(&self.sink, chat, id, mid).await);
        match client.send(req).await {
            Ok(_) => Ok(()),
            Err(e) => {
                self.inflight
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .remove(id);
                Err(send_error(e))
            }
        }
    }

    async fn recover_media(
        &self,
        chat: &str,
        id: &str,
        from_me: bool,
        sender: Option<&str>,
        media_key: &[u8],
    ) -> Result<Option<String>, EngineError> {
        use whatsapp_rust::features::MediaReuploadRequest;
        let key = whatsapp_rust::MediaKey::try_from(media_key)
            .map_err(|_| EngineError::Rejected("chave da mídia inválida".into()))?;
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let participant: Option<Jid> = sender.and_then(|s| s.parse().ok());
        let client = self.online().await?;
        let mid =
            whatsapp_rust::MessageId::new(id).map_err(|e| EngineError::Rejected(e.to_string()))?;
        let target = whatsapp_rust::MessageRef::new(&jid, mid, participant.as_ref(), from_me)
            .map_err(|e| EngineError::Rejected(e.to_string()))?;
        let r = client
            .media_reupload()
            .request(&MediaReuploadRequest {
                target,
                media_key: &key,
            })
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?;
        Ok(match r {
            wacore::media_retry::MediaRetryResult::Success { direct_path, .. } => Some(direct_path),
            _ => None,
        })
    }

    async fn create_event(
        &self,
        chat: &str,
        draft: &crate::EventDraft,
    ) -> Result<String, EngineError> {
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let params = whatsapp_rust::EventCreationParams::builder()
            .name(draft.name.trim().to_owned())
            .maybe_description(draft.description.clone())
            .start_time(draft.start_ms / 1000)
            .maybe_end_time(draft.end_ms.map(|t| t / 1000))
            .maybe_join_link(draft.join_link.clone())
            .build();
        let created = client
            .events()
            .create(&jid, params)
            .await
            .map_err(send_error)?;
        let id = created.send_result().message_id.as_str().to_owned();
        let creator = created.creator().to_non_ad_string();
        let now = now_ms();
        apply_blocking(
            self.sink.clone(),
            vec![
                SyncFact::Message(ponte_core_domain::chat::MessageRecord {
                    quoted: None,
                    chat: chat.to_owned(),
                    id: id.clone(),
                    sender: None,
                    from_me: true,
                    ts_ms: now,
                    kind: MessageKind::Event,
                    text: Some(draft.name.trim().to_owned()),
                }),
                SyncFact::Status {
                    chat: chat.to_owned(),
                    id: id.clone(),
                    status: MessageStatus::Sent,
                },
                SyncFact::Event(ponte_core_domain::chat::EventRecord {
                    chat: chat.to_owned(),
                    id: id.clone(),
                    creator,
                    name: draft.name.trim().to_owned(),
                    description: draft.description.clone(),
                    start_ms: draft.start_ms,
                    end_ms: draft.end_ms,
                    location: None,
                    join_link: draft.join_link.clone(),
                    canceled: false,
                    secret: created.secret().as_bytes().to_vec(),
                    at_ms: now,
                }),
            ],
        )
        .await?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(id)
    }

    async fn respond_event(&self, chat: &str, id: &str, response: &str) -> Result<(), EngineError> {
        use waproto::whatsapp::message::event_response_message::EventResponseType as T;
        let kind = match response {
            "going" => T::GOING,
            "maybe" => T::MAYBE,
            "not_going" => T::NOT_GOING,
            _ => return Err(EngineError::Rejected("resposta inválida".into())),
        };
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let (s, c, i) = (self.sink.clone(), chat.to_owned(), id.to_owned());
        let (creator, secret) = tokio::task::spawn_blocking(move || s.event_secret(&c, &i))
            .await
            .ok()
            .flatten()
            .ok_or_else(|| EngineError::Rejected("evento não encontrado".into()))?;
        let creator = poll_creator_jid(&client, &creator)?;
        let secret = whatsapp_rust::MessageSecret::try_from(secret)
            .map_err(|_| EngineError::Rejected("evento não encontrado".into()))?;
        client
            .events()
            .respond_raw(jid, id, &creator, &secret, kind, None)
            .await
            .map_err(send_error)?;
        apply_blocking(
            self.sink.clone(),
            vec![SyncFact::EventResponse {
                chat: chat.to_owned(),
                event_id: id.to_owned(),
                responder: "me".to_owned(),
                response: response.to_owned(),
                at_ms: now_ms(),
            }],
        )
        .await?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(())
    }

    async fn report(
        &self,
        chat: &str,
        id: &str,
        ts_ms: i64,
        sender: Option<&str>,
        kind: crate::ReportKind,
        group_subject: Option<&str>,
    ) -> Result<(), EngineError> {
        use whatsapp_rust::{SpamFlow, SpamReportRequest};
        let chat_jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let group = chat.ends_with("@g.us");
        let client = self.online().await?;
        let req = SpamReportRequest {
            message_id: id.to_owned(),
            message_timestamp: u64::try_from(ts_ms / 1000).unwrap_or(0),
            from_jid: Some(chat_jid.clone()),
            participant_jid: if group {
                sender.and_then(|s| s.parse().ok())
            } else {
                None
            },
            group_jid: group.then_some(chat_jid),
            group_subject: group_subject.map(str::to_owned),
            spam_flow: match kind {
                crate::ReportKind::Message => SpamFlow::MessageMenu,
                crate::ReportKind::Contact => SpamFlow::ContactInfo,
                crate::ReportKind::Group => SpamFlow::GroupInfoReport,
            },
            ..Default::default()
        };
        client
            .send_spam_report(req)
            .await
            .map(|_| ())
            .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn save_contact(&self, jid: &str, full_name: &str) -> Result<(), EngineError> {
        let j: Jid = jid.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let first = full_name.split_whitespace().next().map(str::to_owned);
        client
            .chat_actions()
            .save_contact(&j, Some(full_name.to_owned()), first, true)
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn save_chat_list(&self, id: &str, name: &str) -> Result<(), EngineError> {
        use waproto::whatsapp as wa;
        let client = self.online().await?;
        // Lista criada pela pessoa: etiqueta do tipo CUSTOM (as do WhatsApp Business ficam de fora).
        let mut act = wa::sync_action_value::LabelEditAction::default();
        act.name = Some(name.to_owned());
        act.color = Some(0);
        act.deleted = Some(false);
        act.r#type = Some(wa::sync_action_value::label_edit_action::ListType::CUSTOM);
        let mut value = wa::SyncActionValue::default();
        value.label_edit_action = waproto::protobuf::MessageField::some(act);
        value.timestamp = Some(now_ms());
        client
            .send_app_state_action(&wacore::appstate::schemas::LABEL_EDIT, &[id], &value)
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn save_quick_reply(
        &self,
        id: &str,
        shortcut: &str,
        message: &str,
        keywords: Vec<String>,
        count: i32,
    ) -> Result<(), EngineError> {
        let client = self.online().await?;
        client
            .quick_replies()
            .set_quick_reply(id, shortcut, message, keywords, count)
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn delete_quick_reply(&self, id: &str) -> Result<(), EngineError> {
        let client = self.online().await?;
        client
            .quick_replies()
            .delete_quick_reply(id)
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn delete_chat_list(&self, id: &str) -> Result<(), EngineError> {
        let client = self.online().await?;
        client
            .labels()
            .delete_label(id)
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn set_chat_list_member(
        &self,
        list: &str,
        chat: &str,
        member: bool,
    ) -> Result<(), EngineError> {
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let labels = client.labels();
        if member {
            labels.add_chat_label(list, &jid).await
        } else {
            labels.remove_chat_label(list, &jid).await
        }
        .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn set_chat_locked(&self, chat: &str, locked: bool) -> Result<(), EngineError> {
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let a = client.chat_actions();
        if locked {
            a.lock_chat(&jid).await
        } else {
            a.unlock_chat(&jid).await
        }
        .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn set_favorites(&self, chats: &[String]) -> Result<(), EngineError> {
        use waproto::whatsapp as wa;
        let client = self.online().await?;
        let mut act = wa::sync_action_value::FavoritesAction::default();
        act.favorites = chats
            .iter()
            .map(|c| {
                let mut f = wa::sync_action_value::favorites_action::Favorite::default();
                f.id = Some(c.clone());
                f
            })
            .collect();
        let mut value = wa::SyncActionValue::default();
        value.favorites_action = waproto::protobuf::MessageField::some(act);
        value.timestamp = Some(now_ms());
        client
            .send_app_state_action(&wacore::appstate::schemas::FAVORITES, &[], &value)
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn send_album(
        &self,
        chat: &str,
        id: &str,
        images: u32,
        videos: u32,
    ) -> Result<(), EngineError> {
        use waproto::whatsapp as wa;
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let mid =
            whatsapp_rust::MessageId::new(id).map_err(|e| EngineError::Rejected(e.to_string()))?;
        let mut a = wa::message::AlbumMessage::default();
        a.expected_image_count = Some(images);
        a.expected_video_count = Some(videos);
        let mut msg = wa::Message::default();
        msg.album_message = waproto::protobuf::MessageField::some(a);
        let req = whatsapp_rust::SendRequest::new(&jid, msg)
            .with_options(whatsapp_rust::SendOptions::default().with_message_id(mid));
        client.send(req).await.map(|_| ()).map_err(send_error)
    }

    async fn send_forward(
        &self,
        chat: &str,
        id: &str,
        text: Option<&str>,
        media: Option<&MediaRef>,
        score: u32,
    ) -> Result<(), EngineError> {
        use waproto::protobuf::MessageField;
        use waproto::whatsapp as wa;
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let mid =
            whatsapp_rust::MessageId::new(id).map_err(|e| EngineError::Rejected(e.to_string()))?;
        let mut fwd = wa::ContextInfo::default();
        fwd.is_forwarded = Some(true);
        fwd.forwarding_score = Some(score.max(1));
        let msg = match media {
            Some(m) => {
                let mut msg = media_message(&client, &jid, m, text, None);
                for ctx in [
                    msg.image_message
                        .as_option_mut()
                        .map(|x| &mut x.context_info),
                    msg.video_message
                        .as_option_mut()
                        .map(|x| &mut x.context_info),
                    msg.audio_message
                        .as_option_mut()
                        .map(|x| &mut x.context_info),
                    msg.document_message
                        .as_option_mut()
                        .map(|x| &mut x.context_info),
                ]
                .into_iter()
                .flatten()
                {
                    *ctx = MessageField::some(fwd.clone());
                }
                msg
            }
            None => {
                let mut ext = wa::message::ExtendedTextMessage::default();
                ext.text = text.map(str::to_owned);
                ext.context_info = MessageField::some(fwd);
                let mut msg = wa::Message::default();
                msg.extended_text_message = MessageField::some(ext);
                msg
            }
        };
        self.inflight
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id.to_owned(), chat.to_owned());
        let req = whatsapp_rust::SendRequest::new(&jid, msg)
            .with_options(send_options(&self.sink, chat, id, mid).await);
        match client.send(req).await {
            Ok(_) => Ok(()),
            Err(e) => {
                self.inflight
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .remove(id);
                Err(send_error(e))
            }
        }
    }

    async fn download_media(
        &self,
        media: &MediaRef,
        dest: EncFile,
    ) -> Result<EncFile, EngineError> {
        let client = self.online().await?;
        let w = client
            .download_to_writer(
                &Dl(media),
                EncWriter(dest),
                whatsapp_rust::download::DownloadLimits::default(),
            )
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?;
        w.0.sync()
            .map_err(|e| EngineError::Storage(e.to_string()))?;
        Ok(w.0)
    }

    async fn profile_picture(&self, jid: &str) -> Result<Option<Vec<u8>>, EngineError> {
        use whatsapp_rust::features::{ProfilePictureLookup, ProfilePictureType};
        let target: Jid = jid.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let req = if jid.ends_with("@g.us") {
            whatsapp_rust::ProfilePictureRequest::new(
                whatsapp_rust::ProfilePictureTarget::Group(&target),
                ProfilePictureType::Preview,
            )
        } else {
            whatsapp_rust::ProfilePictureRequest::new(
                whatsapp_rust::ProfilePictureTarget::Contact(&target),
                ProfilePictureType::Preview,
            )
        };
        let found = match client.pictures().lookup(req).await {
            Ok(ProfilePictureLookup::Found(p)) => p,
            Ok(_) => return Ok(None),
            Err(e) => return Err(EngineError::Engine(e.to_string())),
        };
        // Só o CDN do WhatsApp, por https: nada de buscar endereços arbitrários.
        let host = found
            .url
            .strip_prefix("https://")
            .and_then(|r| r.split('/').next())
            .unwrap_or("");
        if !(host == "whatsapp.net" || host.ends_with(".whatsapp.net")) {
            return Err(EngineError::Rejected("endereço de foto inesperado".into()));
        }
        let resp = client
            .http_client()
            .execute(wacore::net::HttpRequest::get(found.url))
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?;
        if resp.status_code != 200 || resp.body.is_empty() || resp.body.len() > 2 * 1024 * 1024 {
            return Err(EngineError::Engine(format!(
                "foto indisponível ({})",
                resp.status_code
            )));
        }
        Ok(Some(resp.body))
    }

    async fn set_presence(&self, available: bool) -> Result<(), EngineError> {
        use whatsapp_rust::features::PresenceStatus;
        let client = self.online().await?;
        client
            .presence()
            .set(if available {
                PresenceStatus::Available
            } else {
                PresenceStatus::Unavailable
            })
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn check_number(&self, phone: &str) -> Result<Option<String>, EngineError> {
        let phone = normalize_phone(phone)?;
        let client = self.online().await?;
        let res = client
            .contacts()
            .is_on_whatsapp(&[Jid::pn(phone)])
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?;
        Ok(res
            .into_iter()
            .find(|r| r.is_registered)
            .map(|r| r.pn_jid.unwrap_or(r.jid).to_non_ad_string()))
    }

    async fn mark_read(&self, chat: &str, messages: &[ReadMark]) -> Result<(), EngineError> {
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        // Status com a confirmação de leitura desligada (K04): quem postou não fica sabendo que eu vi, como no
        // app oficial (a biblioteca só faz isso nas conversas individuais).
        if chat == "status@broadcast"
            && client
                .persistence_manager()
                .get_device_snapshot()
                .read_receipts_disabled
        {
            return Ok(());
        }
        // Em grupos, um recibo por autor.
        let mut by_sender: HashMap<Option<&str>, Vec<&str>> = HashMap::new();
        for m in messages {
            by_sender
                .entry(m.sender.as_deref())
                .or_default()
                .push(&m.id);
        }
        for (sender, ids) in by_sender {
            let sender: Option<Jid> = sender.and_then(|s| s.parse().ok());
            client
                .mark_as_read(&jid, sender.as_ref(), &ids)
                .await
                .map_err(|e| EngineError::Engine(e.to_string()))?;
        }
        Ok(())
    }

    async fn mark_played(&self, chat: &str, messages: &[ReadMark]) -> Result<(), EngineError> {
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        // Como na leitura: em grupos, um recibo por autor. Com a confirmação de leitura desligada, a biblioteca
        // manda "played-self" (só os outros aparelhos desta conta ficam sabendo), como o app oficial.
        let mut by_sender: HashMap<Option<&str>, Vec<&str>> = HashMap::new();
        for m in messages {
            by_sender
                .entry(m.sender.as_deref())
                .or_default()
                .push(&m.id);
        }
        for (sender, ids) in by_sender {
            let sender: Option<Jid> = sender.and_then(|s| s.parse().ok());
            client
                .mark_as_played(&jid, sender.as_ref(), &ids)
                .await
                .map_err(|e| EngineError::Engine(e.to_string()))?;
        }
        Ok(())
    }

    async fn group_info(&self, jid: &str) -> Result<GroupInfo, EngineError> {
        let g = group_jid(jid)?;
        let client = self.online().await?;
        let meta = client
            .groups()
            .fetch_metadata(&g)
            .await
            .map_err(group_error)?;
        let timer = meta
            .ephemeral
            .as_ref()
            .and_then(|e| e.expiration)
            .unwrap_or(0);
        let chat = convert::strip_device(&g.to_string());
        let mut facts = vec![SyncFact::ChatTimer {
            chat: chat.clone(),
            secs: timer,
            at_ms: now_ms(),
        }];
        if !meta.is_parent_group {
            // De qual comunidade o grupo faz parte (para a lista de conversas mostrar o nome dela).
            facts.push(SyncFact::GroupParent {
                chat,
                parent: meta
                    .parent_group_jid
                    .as_ref()
                    .map(|p| convert::strip_device(&p.to_string())),
                at_ms: now_ms(),
            });
        }
        let _ = apply_blocking(self.sink.clone(), facts).await;
        info_of(&client, &meta).await
    }

    async fn create_group(
        &self,
        subject: &str,
        members: &[String],
    ) -> Result<(GroupInfo, Vec<MemberRefused>), EngineError> {
        use whatsapp_rust::features::{GroupCreateOptions, GroupParticipantOptions};
        let subject = subject.trim();
        if subject.is_empty() || subject.chars().count() > ponte_core_domain::group::SUBJECT_MAX {
            return Err(EngineError::Rejected("nome de grupo inválido".into()));
        }
        let client = self.online().await?;
        let participants: Vec<GroupParticipantOptions> = members
            .iter()
            .map(|m| m.parse::<Jid>().map(GroupParticipantOptions::new))
            .collect::<Result<_, _>>()
            .map_err(|_| EngineError::InvalidChat)?;
        let opts = GroupCreateOptions::builder()
            .subject(subject)
            .participants(participants)
            .finish();
        let created = client
            .groups()
            .create_group(opts)
            .await
            .map_err(group_error)?;
        let info = info_of(&client, &created.metadata).await?;
        // Quem não entrou na criação (privacidade): o app oficial oferece mandar o convite.
        let refused = members
            .iter()
            .filter(|m| !info.members.iter().any(|x| &x.jid == *m))
            .map(|m| MemberRefused {
                jid: m.clone(),
                code: "403".into(),
            })
            .collect();
        Ok((info, refused))
    }

    async fn invite_preview(&self, code: &str) -> Result<crate::InvitePreview, EngineError> {
        let client = self.online().await?;
        let meta = client
            .groups()
            .get_invite_info(code)
            .await
            .map_err(group_error)?;
        Ok(crate::InvitePreview {
            jid: meta.id.to_non_ad_string(),
            subject: meta.subject.clone(),
            description: meta.description.clone(),
            size: meta
                .participant_count
                .unwrap_or(u32::try_from(meta.participants.len()).unwrap_or(u32::MAX)),
            approval: meta.membership_approval,
        })
    }

    async fn join_group(&self, code: &str) -> Result<(String, bool), EngineError> {
        use whatsapp_rust::features::JoinGroupResult as J;
        let client = self.online().await?;
        let r = client
            .groups()
            .join_with_invite_code(code)
            .await
            .map_err(group_error)?;
        Ok(match r {
            J::Joined(j) => (j.to_non_ad_string(), false),
            J::PendingApproval(j) => (j.to_non_ad_string(), true),
        })
    }

    async fn group_requests(&self, jid: &str) -> Result<Vec<(String, Option<i64>)>, EngineError> {
        let g = group_jid(jid)?;
        let client = self.online().await?;
        let reqs = client
            .groups()
            .get_membership_requests(g)
            .await
            .map_err(group_error)?;
        let mut out = vec![];
        for r in reqs {
            out.push((
                pn_of(&client, &r.jid).await,
                r.request_time
                    .and_then(|t| i64::try_from(t).ok())
                    .map(|t| t * 1000),
            ));
        }
        Ok(out)
    }

    async fn group_action(
        &self,
        jid: &str,
        action: &GroupAction,
    ) -> Result<Vec<MemberRefused>, EngineError> {
        use whatsapp_rust::features::{
            GroupDescription, GroupSubject, MembershipApprovalMode, PreviousDescription,
        };
        let g = group_jid(jid)?;
        let client = self.online().await?;
        let groups = client.groups();
        let refused = |r: Vec<whatsapp_rust::features::ParticipantChangeResponse>| {
            r.into_iter()
                .filter(|x| !x.is_ok())
                .map(|x| MemberRefused {
                    jid: x.phone_number.as_ref().unwrap_or(&x.jid).to_non_ad_string(),
                    code: x.error.unwrap_or_default(),
                })
                .collect::<Vec<_>>()
        };
        // Remover/promover/rebaixar: o servidor espera o endereço do participante no grupo (LID nos grupos
        // endereçados por LID); o núcleo conhece o número.
        let address = |member: &str| {
            let member = member.to_owned();
            let groups = client.groups();
            let g = g.clone();
            async move {
                let meta = groups.fetch_metadata(&g).await.map_err(group_error)?;
                meta.participants
                    .iter()
                    .find(|p| {
                        p.jid.to_non_ad_string() == member
                            || p.phone_number
                                .as_ref()
                                .is_some_and(|n| n.to_non_ad_string() == member)
                    })
                    .map(|p| p.jid.clone())
                    .ok_or_else(|| {
                        EngineError::Rejected("essa pessoa não participa do grupo".into())
                    })
            }
        };
        let none = Ok(vec![]);
        match action {
            GroupAction::SetSubject { subject } => {
                let s = GroupSubject::new(subject.trim())
                    .map_err(|e| EngineError::Rejected(e.to_string()))?;
                groups.set_subject(g, s).await.map_err(group_error)?;
                none
            }
            GroupAction::SetDescription { description } => {
                let d = description
                    .as_deref()
                    .map(str::trim)
                    .filter(|d| !d.is_empty())
                    .map(GroupDescription::new)
                    .transpose()
                    .map_err(|e| EngineError::Rejected(e.to_string()))?;
                groups
                    .set_description(g, d, PreviousDescription::Resolve)
                    .await
                    .map_err(group_error)?;
                none
            }
            GroupAction::Add { members } => {
                let jids: Vec<Jid> = members
                    .iter()
                    .map(|m| m.parse().map_err(|_| EngineError::InvalidChat))
                    .collect::<Result<_, _>>()?;
                Ok(refused(
                    groups
                        .add_participants(g, &jids)
                        .await
                        .map_err(group_error)?,
                ))
            }
            GroupAction::Remove { member } => {
                let a = address(member).await?;
                Ok(refused(
                    groups
                        .remove_participants(g, &[a])
                        .await
                        .map_err(group_error)?,
                ))
            }
            GroupAction::Promote { member } => {
                let a = address(member).await?;
                Ok(refused(
                    groups
                        .promote_participants(g, &[a])
                        .await
                        .map_err(group_error)?,
                ))
            }
            GroupAction::Demote { member } => {
                let a = address(member).await?;
                Ok(refused(
                    groups
                        .demote_participants(g, &[a])
                        .await
                        .map_err(group_error)?,
                ))
            }
            GroupAction::SetLocked { on } => {
                groups.set_locked(g, *on).await.map_err(group_error)?;
                none
            }
            GroupAction::SetAnnounce { on } => {
                groups.set_announce(g, *on).await.map_err(group_error)?;
                none
            }
            GroupAction::SetApproval { on } => {
                let mode = if *on {
                    MembershipApprovalMode::On
                } else {
                    MembershipApprovalMode::Off
                };
                groups
                    .set_membership_approval(g, mode)
                    .await
                    .map_err(group_error)?;
                none
            }
            GroupAction::Leave => {
                groups.leave(g).await.map_err(group_error)?;
                none
            }
            GroupAction::Approve { member } | GroupAction::Reject { member } => {
                // O pedido pode estar por LID; o núcleo conhece o número.
                let reqs = groups
                    .get_membership_requests(g.clone())
                    .await
                    .map_err(group_error)?;
                let mut who = None;
                for r in &reqs {
                    if r.jid.to_non_ad_string() == *member
                        || pn_of(&client, &r.jid).await == *member
                    {
                        who = Some(r.jid.clone());
                        break;
                    }
                }
                let who = who.ok_or_else(|| {
                    EngineError::Rejected("esse pedido de entrada não existe mais".into())
                })?;
                let r = if matches!(action, GroupAction::Approve { .. }) {
                    groups.approve_membership_requests(g, &[who]).await
                } else {
                    groups.reject_membership_requests(g, &[who]).await
                };
                Ok(refused(r.map_err(group_error)?))
            }
        }
    }

    async fn group_invite_link(&self, jid: &str, reset: bool) -> Result<String, EngineError> {
        let g = group_jid(jid)?;
        let client = self.online().await?;
        let code = client
            .groups()
            .get_invite_link(g, reset)
            .await
            .map_err(group_error)?;
        Ok(crate::invite_url(&code))
    }

    async fn status_audience(
        &self,
    ) -> Result<Option<ponte_core_domain::status::StatusAudience>, EngineError> {
        use ponte_core_domain::status::StatusAudience as A;
        use waproto::whatsapp::sync_action_value::status_privacy_action::StatusDistributionMode as M;
        let client = self.client().await?;
        let Some(a) = client.status().audience() else {
            return Ok(None);
        };
        // O celular guarda as pessoas pelo LID; o núcleo e a interface usam o número quando conhecido.
        let mut jids = Vec::new();
        for j in &a.user_jid {
            let j = convert::strip_device(j);
            match j.parse::<Jid>() {
                Ok(jid) => jids.push(pn_of(&client, &jid).await),
                Err(_) => jids.push(j),
            }
        }
        Ok(Some(match a.mode.and_then(|m| m.as_known()) {
            Some(M::CONTACTS) => A::Contacts,
            Some(M::DENY_LIST) => A::Except(jids),
            Some(M::ALLOW_LIST) => A::Only(jids),
            _ => A::Unsupported,
        }))
    }

    async fn set_status_audience(
        &self,
        audience: &ponte_core_domain::status::StatusAudience,
    ) -> Result<(), EngineError> {
        use ponte_core_domain::status::StatusAudience as A;
        use wa::sync_action_value::status_privacy_action::StatusDistributionMode as M;
        use waproto::whatsapp as wa;
        let (mode, jids) = match audience {
            A::Contacts => (M::CONTACTS, &[][..]),
            A::Except(j) => (M::DENY_LIST, j.as_slice()),
            A::Only(j) => (M::ALLOW_LIST, j.as_slice()),
            A::Unsupported => {
                return Err(EngineError::Rejected(
                    "opção de privacidade inválida".into(),
                ));
            }
        };
        let client = self.online().await?;
        // Como o celular: as pessoas vão pelo LID quando ele é conhecido.
        let mut users = Vec::new();
        for j in jids {
            let Ok(jid) = j.parse::<Jid>() else {
                return Err(EngineError::InvalidChat);
            };
            match client.get_lid_pn_entry(&jid).await {
                Ok(Some(e)) => users.push(format!("{}@lid", e.lid)),
                _ => users.push(j.clone()),
            }
        }
        let mut act = wa::sync_action_value::StatusPrivacyAction::default();
        act.mode = Some(mode.into());
        act.user_jid = users;
        let mut value = wa::SyncActionValue::default();
        value.status_privacy = waproto::protobuf::MessageField::some(act.clone());
        value.timestamp = Some(now_ms());
        client
            .send_app_state_action(&wacore::appstate::schemas::STATUS_PRIVACY, &[], &value)
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?;
        // O servidor não devolve a própria mudança: grava aqui, para o próximo status já sair para o público novo.
        client
            .persistence_manager()
            .process_command(wacore::store::commands::DeviceCommand::SetStatusPrivacy(
                act,
            ))
            .await;
        Ok(())
    }

    async fn post_status(
        &self,
        id: &str,
        post: &crate::StatusPost,
        recipients: &[String],
    ) -> Result<(), EngineError> {
        use whatsapp_rust::features::StatusSendOptions;
        let client = self.online().await?;
        let to = status_recipients(recipients)?;
        let mid =
            whatsapp_rust::MessageId::new(id).map_err(|e| EngineError::Rejected(e.to_string()))?;
        let opts = StatusSendOptions::default()
            .with_privacy(whatsapp_rust::features::StatusPrivacySetting::AllowList)
            .with_message_id(mid);
        let status = client.status();
        let r = match post {
            crate::StatusPost::Text {
                text,
                background,
                font,
            } => {
                let font =
                    <waproto::whatsapp::message::extended_text_message::FontType as waproto::protobuf::Enumeration>::from_i32(*font)
                        .unwrap_or(
                            waproto::whatsapp::message::extended_text_message::FontType::SYSTEM,
                        );
                status.send_text(text, *background, font, &to, opts).await
            }
            crate::StatusPost::Media { media, caption } => {
                let msg = media_message(
                    &client,
                    &Jid::status_broadcast(),
                    media,
                    caption.as_deref(),
                    None,
                );
                status.send_raw(msg, &to, opts).await
            }
        };
        r.map(|_| ()).map_err(send_error)
    }

    async fn revoke_status(&self, id: &str, recipients: &[String]) -> Result<(), EngineError> {
        use whatsapp_rust::features::StatusSendOptions;
        let client = self.online().await?;
        let to = status_recipients(recipients)?;
        let mid =
            whatsapp_rust::MessageId::new(id).map_err(|e| EngineError::Rejected(e.to_string()))?;
        client
            .status()
            .revoke(mid, &to, StatusSendOptions::default())
            .await
            .map(|_| ())
            .map_err(send_error)
    }

    async fn react_status(&self, poster: &str, id: &str, emoji: &str) -> Result<(), EngineError> {
        use waproto::whatsapp as wa;
        use whatsapp_rust::features::StatusSendOptions;
        let client = self.online().await?;
        let to = status_recipients(&[poster.to_owned()])?;
        let mut key = wa::MessageKey::default();
        key.remote_jid = Some(convert::STATUS_CHAT.to_owned());
        key.from_me = Some(false);
        key.id = Some(id.to_owned());
        key.participant = Some(poster.to_owned());
        let mut reaction = wa::message::ReactionMessage::default();
        reaction.key = waproto::protobuf::MessageField::some(key);
        reaction.text = Some(emoji.to_owned());
        reaction.sender_timestamp_ms = Some(now_ms());
        let mut msg = wa::Message::default();
        msg.reaction_message = waproto::protobuf::MessageField::some(reaction);
        client
            .status()
            .send_raw(msg, &to, StatusSendOptions::default())
            .await
            .map(|_| ())
            .map_err(send_error)
    }

    async fn mute_status(&self, jid: &str, muted: bool) -> Result<(), EngineError> {
        let target: Jid = jid.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        client
            .chat_actions()
            .set_user_status_mute(&target, muted)
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?;
        let sink = self.sink.clone();
        let fact = SyncFact::StatusMuted {
            jid: jid.to_owned(),
            muted,
            at_ms: now_ms(),
        };
        apply_blocking(sink, vec![fact])
            .await
            .map_err(|e| EngineError::Sink(e.to_string()))?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(())
    }

    async fn channels(&self) -> Result<Vec<ponte_core_domain::channel::ChannelInfo>, EngineError> {
        let client = self.online().await?;
        let list = client
            .newsletter()
            .list_subscribed()
            .await
            .map_err(channel_error)?;
        let now = now_ms();
        Ok(list.iter().map(|m| convert::channel_of(m, now)).collect())
    }

    async fn channel_posts(
        &self,
        jid: &str,
        before: Option<u64>,
        count: u32,
    ) -> Result<Vec<SyncFact>, EngineError> {
        let j = channel_jid(jid)?;
        let client = self.online().await?;
        let posts = client
            .newsletter()
            .get_messages(j, count.clamp(1, 100), before)
            .await
            .map_err(channel_error)?;
        let now = now_ms();
        Ok(posts
            .iter()
            .flat_map(|p| convert::channel_post_facts(jid, p, now))
            .collect())
    }

    async fn channel_preview(
        &self,
        code: &str,
    ) -> Result<ponte_core_domain::channel::ChannelInfo, EngineError> {
        let client = self.online().await?;
        let m = client
            .newsletter()
            .get_metadata_by_invite(code)
            .await
            .map_err(channel_error)?;
        Ok(convert::channel_of(&m, now_ms()))
    }

    async fn follow_channel(
        &self,
        jid: &str,
    ) -> Result<ponte_core_domain::channel::ChannelInfo, EngineError> {
        let j = channel_jid(jid)?;
        let client = self.online().await?;
        let m = client.newsletter().join(&j).await.map_err(channel_error)?;
        Ok(convert::channel_of(&m, now_ms()))
    }

    async fn unfollow_channel(&self, jid: &str) -> Result<(), EngineError> {
        let j = channel_jid(jid)?;
        let client = self.online().await?;
        client.newsletter().leave(&j).await.map_err(channel_error)
    }

    async fn search_channels(
        &self,
        query: &str,
    ) -> Result<Vec<ponte_core_domain::channel::ChannelInfo>, EngineError> {
        use wacore::iq::mex_operations::{
            fetch_newsletter_directory_search_results as search,
            fetch_recommended_newsletters as recommended,
        };
        let client = self.online().await?;
        let q = query.trim();
        let (resp, field) = if q.is_empty() {
            let mut input = recommended::Input::default();
            input.limit = Some(30);
            let mut v = recommended::Variables::default();
            v.input = Some(input);
            v.fetch_status_metadata = Some(false);
            (
                client
                    .mex()
                    .execute(whatsapp_rust::mex_operation!(recommended).request(v))
                    .await,
                "xwa2_newsletters_recommended",
            )
        } else {
            let mut input = search::Input::default();
            input.search_text = Some(q.to_owned());
            input.limit = Some(30);
            let mut v = search::Variables::default();
            v.input = Some(input);
            v.fetch_status_metadata = Some(false);
            (
                client
                    .mex()
                    .execute(whatsapp_rust::mex_operation!(search).request(v))
                    .await,
                "xwa2_newsletters_directory_search",
            )
        };
        let data = resp
            .map_err(|e| EngineError::Engine(e.to_string()))?
            .data
            .unwrap_or_default();
        Ok(convert::directory_channels(
            &data[field]["result"],
            now_ms(),
        ))
    }

    async fn security_code(&self, peer: &str) -> Result<Option<String>, EngineError> {
        use wacore::types::jid::JidExt as _;
        let client = self.client().await?;
        let jid: Jid = convert::strip_device(peer)
            .parse()
            .map_err(|_| EngineError::InvalidChat)?;
        // O número e o LID da pessoa (a sessão cifrada pode estar guardada por qualquer um dos dois).
        let entry = client.get_lid_pn_entry(&jid).await.ok().flatten();
        let pn_user = if peer.ends_with("@s.whatsapp.net") {
            Some(jid.user.to_string())
        } else {
            entry.as_ref().map(|e| e.phone_number.to_string())
        };
        let mut addrs: Vec<Jid> = vec![jid.clone()];
        if let Some(e) = &entry {
            for j in [
                format!("{}@lid", e.lid),
                format!("{}@s.whatsapp.net", e.phone_number),
            ] {
                if let Ok(j) = j.parse::<Jid>()
                    && !addrs.contains(&j)
                {
                    addrs.push(j);
                }
            }
        }
        let backend = client.persistence_manager().backend();
        let mut remote = None;
        for a in &addrs {
            if let Ok(Some(k)) = backend.load_identity(&a.to_protocol_address_string()).await {
                remote = Some(k);
                break;
            }
        }
        let (Some(remote), Some(peer_id)) = (remote, pn_user) else {
            return Ok(None);
        };
        let Some(own) = client.pn().map(|j| j.user.to_string()) else {
            return Ok(None);
        };
        let local = *client
            .persistence_manager()
            .get_device_snapshot()
            .identity_key
            .public_key
            .public_key_bytes();
        use crate::security_code::{security_code, serialized_key};
        Ok(Some(security_code(
            &own,
            &serialized_key(&local),
            &peer_id,
            &serialized_key(remote.as_bytes()),
        )))
    }

    async fn create_channel(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<ponte_core_domain::channel::ChannelInfo, EngineError> {
        let client = self.online().await?;
        let m = client
            .newsletter()
            .create(name, description)
            .await
            .map_err(channel_error)?;
        let mut i = convert::channel_of(&m, now_ms());
        // Quem cria é o dono, mesmo que a resposta não traga o papel.
        i.role = ponte_core_domain::channel::ChannelRole::Owner;
        Ok(i)
    }

    async fn edit_channel(
        &self,
        jid: &str,
        name: Option<&str>,
        description: Option<&str>,
    ) -> Result<ponte_core_domain::channel::ChannelInfo, EngineError> {
        let j = channel_jid(jid)?;
        let client = self.online().await?;
        let m = client
            .newsletter()
            .update(&j, name, description)
            .await
            .map_err(channel_error)?;
        Ok(convert::channel_of(&m, now_ms()))
    }

    async fn set_channel_photo(
        &self,
        jid: &str,
        jpeg: Option<Vec<u8>>,
    ) -> Result<ponte_core_domain::channel::ChannelInfo, EngineError> {
        if let Some(p) = &jpeg {
            crate::check_profile_photo(p)?;
        }
        let j = channel_jid(jid)?;
        let client = self.online().await?;
        let n = client.newsletter();
        let m = match jpeg {
            Some(p) => n.set_picture(&j, &p).await,
            None => n.remove_picture(&j).await,
        }
        .map_err(channel_error)?;
        Ok(convert::channel_of(&m, now_ms()))
    }

    async fn delete_channel(&self, jid: &str) -> Result<(), EngineError> {
        let j = channel_jid(jid)?;
        let client = self.online().await?;
        client.newsletter().delete(&j).await.map_err(channel_error)
    }

    async fn post_channel_text(&self, jid: &str, text: &str) -> Result<(), EngineError> {
        let j = channel_jid(jid)?;
        let client = self.online().await?;
        let mut m = waproto::whatsapp::Message::default();
        m.conversation = Some(text.to_owned());
        client
            .send_message(&j, m)
            .await
            .map(|_| ())
            .map_err(send_error)
    }

    async fn post_channel_poll(
        &self,
        jid: &str,
        question: &str,
        options: &[String],
        selectable: u32,
    ) -> Result<(), EngineError> {
        let j = channel_jid(jid)?;
        let client = self.online().await?;
        client
            .newsletter()
            .send_poll(&j, question, options, selectable)
            .await
            .map(|_| ())
            .map_err(channel_error)
    }

    async fn mute_channel(&self, jid: &str, muted: bool) -> Result<(), EngineError> {
        let j = channel_jid(jid)?;
        let client = self.online().await?;
        client
            .newsletter()
            .set_follower_mute(&j, muted)
            .await
            .map_err(channel_error)
    }

    async fn react_channel(
        &self,
        jid: &str,
        server_id: u64,
        emoji: &str,
    ) -> Result<(), EngineError> {
        let j = channel_jid(jid)?;
        let client = self.online().await?;
        client
            .newsletter()
            .send_reaction_raw(&j, server_id, emoji)
            .await
            .map(|_| ())
            .map_err(channel_error)
    }

    async fn communities(&self) -> Result<Vec<crate::CommunityInfo>, EngineError> {
        let client = self.online().await?;
        let list = client
            .community()
            .list_participating()
            .await
            .map_err(community_error)?;
        Ok(list
            .into_iter()
            .map(|o| crate::CommunityInfo {
                jid: o.id.to_non_ad_string(),
                name: o.subject,
                size: o.participant_count,
            })
            .collect())
    }

    async fn community_groups(&self, jid: &str) -> Result<Vec<crate::CommunityGroup>, EngineError> {
        let j = group_jid(jid)?;
        let client = self.online().await?;
        let mut v: Vec<crate::CommunityGroup> = client
            .community()
            .get_subgroups(&j)
            .await
            .map_err(community_error)?
            .into_iter()
            .map(|s| crate::CommunityGroup {
                jid: s.id.to_non_ad_string(),
                announcements: s.is_default_sub_group(),
                members: s.participant_count,
                name: s.subject,
            })
            .collect();
        v.sort_by_key(|g| !g.announcements);
        Ok(v)
    }

    async fn join_community_group(
        &self,
        community: &str,
        group: &str,
    ) -> Result<bool, EngineError> {
        use whatsapp_rust::features::CommunityError as C;
        let (c, g) = (group_jid(community)?, group_jid(group)?);
        let client = self.online().await?;
        match client.community().join_subgroup(c, g).await {
            Ok(_) => Ok(false),
            Err(C::MembershipApprovalRequired(_)) => Ok(true),
            Err(e) => Err(community_error(e)),
        }
    }

    async fn create_community(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<GroupInfo, EngineError> {
        use whatsapp_rust::features::{CreateCommunityOptions, GroupDescription};
        let client = self.online().await?;
        let mut opts = CreateCommunityOptions::new(name.trim()).map_err(community_error)?;
        if let Some(d) = description.map(str::trim).filter(|d| !d.is_empty()) {
            opts = opts.with_description(
                GroupDescription::new(d).map_err(|e| EngineError::Rejected(e.to_string()))?,
            );
        }
        let r = client
            .community()
            .create(opts)
            .await
            .map_err(community_error)?;
        info_of(&client, &r.metadata).await
    }

    async fn create_community_group(
        &self,
        community: &str,
        name: &str,
    ) -> Result<GroupInfo, EngineError> {
        let c = group_jid(community)?;
        let client = self.online().await?;
        let r = client
            .community()
            .create_subgroup(name.trim(), &[], c)
            .await
            .map_err(community_error)?;
        info_of(&client, &r.metadata).await
    }

    async fn link_community_group(&self, community: &str, group: &str) -> Result<(), EngineError> {
        let (c, g) = (group_jid(community)?, group_jid(group)?);
        let client = self.online().await?;
        let r = client
            .community()
            .link_subgroups(c, &[g])
            .await
            .map_err(community_error)?;
        match r.failed_groups.first() {
            Some(f) => Err(EngineError::Rejected(format!("código {}", f.code))),
            None => Ok(()),
        }
    }

    async fn unlink_community_group(
        &self,
        community: &str,
        group: &str,
    ) -> Result<(), EngineError> {
        let (c, g) = (group_jid(community)?, group_jid(group)?);
        let client = self.online().await?;
        let r = client
            .community()
            .unlink_subgroups(c, &[g], false)
            .await
            .map_err(community_error)?;
        match r.failed_groups.first() {
            Some(f) => Err(EngineError::Rejected(format!("código {}", f.code))),
            None => Ok(()),
        }
    }

    async fn deactivate_community(&self, jid: &str) -> Result<(), EngineError> {
        let j = group_jid(jid)?;
        let client = self.online().await?;
        client
            .community()
            .deactivate(j)
            .await
            .map_err(community_error)
    }

    async fn place_call(&self, peer: &str, io: crate::CallIo) -> Result<String, EngineError> {
        use ponte_core_domain::call::{CallOutcome, CallPhase};
        let jid: Jid = peer.parse().map_err(|_| EngineError::InvalidChat)?;
        if !peer.ends_with("@s.whatsapp.net") && !peer.ends_with("@lid") {
            return Err(EngineError::Rejected(
                "chamadas de voz são entre duas pessoas".into(),
            ));
        }
        let client = self.online().await?;
        let video = io.video.is_some();
        let voip = client.voip();
        // O formato padrão do WhatsApp (MLow, que também carrega Opus e cai para Opus quando o outro
        // lado não fala MLow). Forçar Opus fazia o celular mandar o áudio num tipo de carga que o
        // perfil Opus recusa: os dois lados ficavam mudos (0.1.13).
        let mut builder = voip.call(&jid).audio(io.mic, io.speaker);
        let mut keyframe = None;
        if let Some(v) = io.video {
            let (src, sink, k) = video_ports(v, client.clone());
            builder = builder.video(src, sink);
            keyframe = Some(k);
        }
        let handle = builder.start().await.map_err(call_error)?;
        let id = handle.call_id().to_owned();
        let handle = Arc::new(handle);
        if let Some(k) = keyframe {
            lock_calls(&self.calls).keyframe.insert(id.clone(), k);
        }
        let meta = CallMeta {
            peer: peer.to_owned(),
            from_me: true,
            video,
            group: None,
            started_ms: now_ms(),
            answered_ms: None,
            declined: false,
            failed: false,
        };
        {
            let mut c = lock_calls(&self.calls);
            c.live.insert(id.clone(), handle.clone());
            c.meta.insert(id.clone(), meta.clone());
        }
        record_call(&self.sink, &self.tx, &id, &meta, CallOutcome::NoAnswer);
        emit_phase(&self.tx, &id, CallPhase::Ringing);
        watch_call(
            handle.clone(),
            self.calls.clone(),
            self.sink.clone(),
            self.tx.clone(),
            client.clone(),
        );
        // Ninguém atende em 60 s: desiste, como o app oficial.
        let (calls, h) = (self.calls.clone(), handle);
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            let unanswered = lock_calls(&calls)
                .meta
                .get(h.call_id())
                .is_some_and(|m| m.answered_ms.is_none());
            if unanswered {
                let _ = h.terminate().await;
            }
        });
        Ok(id)
    }

    async fn place_group_call(
        &self,
        group: &str,
        io: crate::CallIo,
    ) -> Result<String, EngineError> {
        use ponte_core_domain::call::{CallOutcome, CallPhase};
        let g = group_jid(group)?;
        let client = self.online().await?;
        let voip = client.voip();
        let mut builder = voip.group_call_by_id(&g).audio(io.mic, io.speaker);
        let mut keyframe = None;
        let video = io.video.is_some();
        if let Some(v) = io.video {
            let (src, sink, k) = video_ports(v, client.clone());
            builder = builder.video(src, sink);
            keyframe = Some(k);
        }
        let handle = builder.start().await.map_err(call_error)?;
        let id = handle.call_id().to_owned();
        let handle = Arc::new(handle);
        if let Some(k) = keyframe {
            lock_calls(&self.calls).keyframe.insert(id.clone(), k);
        }
        let meta = CallMeta {
            peer: group.to_owned(),
            from_me: true,
            video,
            group: Some(group.to_owned()),
            started_ms: now_ms(),
            answered_ms: None,
            declined: false,
            failed: false,
        };
        {
            let mut c = lock_calls(&self.calls);
            c.live.insert(id.clone(), handle.clone());
            c.meta.insert(id.clone(), meta.clone());
        }
        record_call(&self.sink, &self.tx, &id, &meta, CallOutcome::NoAnswer);
        emit_phase(&self.tx, &id, CallPhase::Ringing);
        watch_call(
            handle,
            self.calls.clone(),
            self.sink.clone(),
            self.tx.clone(),
            client.clone(),
        );
        Ok(id)
    }

    async fn accept_call(&self, call_id: &str, io: crate::CallIo) -> Result<(), EngineError> {
        use ponte_core_domain::call::CallPhase;
        let offer = lock_calls(&self.calls)
            .offers
            .remove(call_id)
            .ok_or_else(|| EngineError::Rejected("essa chamada não está mais tocando".into()))?;
        let client = self.online().await?;
        let offered_video = matches!(
            &offer.action,
            whatsapp_rust::wacore::types::call::CallAction::Offer { is_video: true, .. }
        );
        let voip = client.voip();
        // MLow em grupo e em 1:1: a biblioteca troca para Opus sozinha se o outro lado não anunciar
        // MLow (ADR 0006, revisto na 0.1.13).
        let mut builder = voip.accept(&offer).audio(io.mic, io.speaker);
        let mut keyframe = None;
        if let Some(v) = io.video.filter(|_| offered_video) {
            let (src, sink, k) = video_ports(v, client.clone());
            builder = builder.video(src, sink);
            keyframe = Some(k);
        }
        let handle = builder.start().await.map_err(call_error)?;
        let handle = Arc::new(handle);
        if let Some(k) = keyframe {
            lock_calls(&self.calls)
                .keyframe
                .insert(call_id.to_owned(), k);
        }
        lock_calls(&self.calls)
            .live
            .insert(call_id.to_owned(), handle.clone());
        emit_phase(&self.tx, call_id, CallPhase::Connecting);
        watch_call(
            handle,
            self.calls.clone(),
            self.sink.clone(),
            self.tx.clone(),
            client.clone(),
        );
        Ok(())
    }

    async fn reject_call(&self, call_id: &str) -> Result<(), EngineError> {
        use ponte_core_domain::call::{CallEndReason, CallOutcome, CallPhase};
        let (offer, meta) = {
            let mut c = lock_calls(&self.calls);
            (c.offers.remove(call_id), c.meta.remove(call_id))
        };
        let offer = offer
            .ok_or_else(|| EngineError::Rejected("essa chamada não está mais tocando".into()))?;
        let client = self.online().await?;
        client.voip().reject(&offer).await.map_err(call_error)?;
        emit_phase(
            &self.tx,
            call_id,
            CallPhase::Ended {
                reason: CallEndReason::Declined,
            },
        );
        if let Some(m) = meta {
            record_call(&self.sink, &self.tx, call_id, &m, CallOutcome::Declined);
        }
        Ok(())
    }

    async fn end_call(&self, call_id: &str) -> Result<(), EngineError> {
        let (handle, ringing) = {
            let c = lock_calls(&self.calls);
            (c.live.get(call_id).cloned(), c.offers.contains_key(call_id))
        };
        match handle {
            Some(h) => {
                let _ = h.terminate().await;
                Ok(())
            }
            None if ringing => self.reject_call(call_id).await,
            None => Ok(()),
        }
    }

    async fn set_call_video(
        &self,
        call_id: &str,
        video: Option<crate::VideoIo>,
    ) -> Result<(), EngineError> {
        let (h, token) = {
            let mut c = lock_calls(&self.calls);
            (c.live.get(call_id).cloned(), c.upgrade.remove(call_id))
        };
        let h = h.ok_or_else(|| EngineError::Rejected("nenhuma chamada em andamento".into()))?;
        match video {
            Some(v) => {
                let (src, sink, k) = video_ports(v, self.online().await?);
                lock_calls(&self.calls)
                    .keyframe
                    .insert(call_id.to_owned(), k);
                match token {
                    Some(t) => h.accept_video(t, src, sink).await,
                    None => h.start_video(src, sink).await,
                }
                .map_err(call_error)
            }
            None => {
                lock_calls(&self.calls).keyframe.remove(call_id);
                h.stop_video().await.map_err(call_error)
            }
        }
    }

    async fn request_peer_keyframe(&self, call_id: &str) -> Result<(), EngineError> {
        let h = lock_calls(&self.calls)
            .live
            .get(call_id)
            .cloned()
            .ok_or_else(|| EngineError::Rejected("nenhuma chamada em andamento".into()))?;
        h.request_peer_keyframe(whatsapp_rust::voip::KeyframeUrgency::Coalesced);
        Ok(())
    }

    async fn call_reaction(&self, call_id: &str, emoji: &str) -> Result<(), EngineError> {
        if emoji.chars().count() > 8 {
            return Err(EngineError::Rejected("reação inválida".into()));
        }
        self.live_call(call_id)?
            .send_reaction(emoji)
            .map_err(call_error)
    }

    async fn raise_hand(&self, call_id: &str, raised: bool) -> Result<(), EngineError> {
        self.live_call(call_id)?
            .set_hand_raised(raised)
            .await
            .map_err(call_error)
    }

    async fn share_screen(&self, call_id: &str, on: bool) -> Result<(), EngineError> {
        let h = self.live_call(call_id)?;
        if on {
            h.start_screen_share(None).await
        } else {
            h.stop_screen_share().await
        }
        .map_err(call_error)
    }

    async fn create_call_link(&self, video: bool) -> Result<String, EngineError> {
        let client = self.online().await?;
        let link = client
            .voip()
            .create_call_link(link_media(video))
            .await
            .map_err(call_error)?;
        // `link.url()` da biblioteca usa `/audio/` para voz, que o celular não abre.
        Ok(ponte_core_domain::call::call_link_url(video, &link.token))
    }

    async fn preview_call_link(&self, link: &str) -> Result<crate::CallLinkInfo, EngineError> {
        let (video, token) = ponte_core_domain::call::parse_call_link(link)
            .ok_or_else(|| EngineError::Rejected("link de chamada inválido".into()))?;
        let client = self.online().await?;
        let p = client
            .voip()
            .preview_call_link(&token, link_media(video))
            .await
            .map_err(call_error)?;
        let creator = match &p.creator_pn {
            Some(pn) => pn.to_non_ad_string(),
            None => pn_of(&client, &p.creator).await,
        };
        Ok(crate::CallLinkInfo {
            url: ponte_core_domain::call::call_link_url(video, &token),
            video,
            creator,
            waiting_room: p.waiting_room_enabled,
            is_admin: p.is_admin,
        })
    }

    async fn join_call_link(&self, link: &str, io: crate::CallIo) -> Result<String, EngineError> {
        use ponte_core_domain::call::{CallOutcome, CallPhase};
        let (video, token) = ponte_core_domain::call::parse_call_link(link)
            .ok_or_else(|| EngineError::Rejected("link de chamada inválido".into()))?;
        let client = self.online().await?;
        let voip = client.voip();
        let mut builder = voip
            .call_link(&token, link_media(video))
            .audio(io.mic, io.speaker);
        let mut keyframe = None;
        match (video, io.video) {
            (true, Some(v)) => {
                let (src, sink, k) = video_ports(v, client.clone());
                builder = builder.video(src, sink);
                keyframe = Some(k);
            }
            (true, None) => {
                return Err(EngineError::Rejected(
                    "link de vídeo: é preciso entrar com a câmera".into(),
                ));
            }
            _ => {}
        }
        let handle = builder.start().await.map_err(call_error)?;
        let id = handle.call_id().to_owned();
        let handle = Arc::new(handle);
        let meta = CallMeta {
            peer: ponte_core_domain::call::call_link_url(video, &token),
            from_me: true,
            video,
            group: None,
            started_ms: now_ms(),
            answered_ms: None,
            declined: false,
            failed: false,
        };
        {
            let mut c = lock_calls(&self.calls);
            c.live.insert(id.clone(), handle.clone());
            c.meta.insert(id.clone(), meta.clone());
            if let Some(k) = keyframe {
                c.keyframe.insert(id.clone(), k);
            }
        }
        record_call(&self.sink, &self.tx, &id, &meta, CallOutcome::NoAnswer);
        emit_phase(&self.tx, &id, CallPhase::Connecting);
        watch_call(
            handle,
            self.calls.clone(),
            self.sink.clone(),
            self.tx.clone(),
            client.clone(),
        );
        Ok(id)
    }

    async fn answer_waiting(
        &self,
        call_id: &str,
        who: &str,
        admit: bool,
    ) -> Result<(), EngineError> {
        let h = self.live_call(call_id)?;
        let j: Jid = who
            .parse()
            .map_err(|_| EngineError::Rejected("participante inválido".into()))?;
        if admit {
            h.admit_waiting_user(&j).await
        } else {
            h.deny_waiting_user(&j).await
        }
        .map_err(call_error)
    }

    async fn invite_to_call(
        &self,
        call_id: &str,
        who: &str,
        ring_again: bool,
    ) -> Result<(), EngineError> {
        let h = self.live_call(call_id)?;
        let j: Jid = who
            .parse()
            .map_err(|_| EngineError::Rejected("participante inválido".into()))?;
        if ring_again {
            h.ring_participant(&j).await
        } else {
            h.invite_participant(&j).await
        }
        .map_err(call_error)
    }

    async fn privacy(&self) -> Result<Vec<(crate::PrivacyKey, crate::PrivacyChoice)>, EngineError> {
        let client = self.online().await?;
        let r = client
            .fetch_privacy_settings()
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?;
        Ok(crate::PrivacyKey::ALL
            .into_iter()
            .filter_map(|k| {
                let v = r.get_value(&privacy_category(k))?;
                Some((k, privacy_choice(v).filter(|c| k.accepts(*c))?))
            })
            .collect())
    }

    async fn set_privacy(
        &self,
        key: crate::PrivacyKey,
        choice: crate::PrivacyChoice,
    ) -> Result<(), EngineError> {
        if !key.choices().contains(&choice) {
            return Err(EngineError::Rejected(
                "opção de privacidade inválida".into(),
            ));
        }
        let client = self.online().await?;
        client
            .set_privacy_setting(privacy_category(key), privacy_value(choice))
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?;
        Ok(())
    }

    async fn blocked(&self) -> Result<Vec<String>, EngineError> {
        let client = self.online().await?;
        let list = client
            .blocking()
            .get_blocklist()
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?;
        let mut out = vec![];
        for e in list {
            out.push(convert::strip_device(&pn_of(&client, &e.jid).await));
        }
        out.sort();
        out.dedup();
        Ok(out)
    }

    async fn set_blocked(&self, jid: &str, blocked: bool) -> Result<(), EngineError> {
        if !jid.ends_with("@s.whatsapp.net") {
            return Err(EngineError::InvalidChat);
        }
        let j: Jid = jid.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let b = client.blocking();
        if blocked {
            b.block(&j).await
        } else {
            b.unblock(&j).await
        }
        .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn set_default_timer(&self, secs: u32) -> Result<(), EngineError> {
        if !ponte_core_domain::privacy::valid_timer(secs) {
            return Err(EngineError::Rejected("temporizador inválido".into()));
        }
        let client = self.online().await?;
        client
            .set_default_disappearing_mode(secs)
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn set_link_previews_off(&self, off: bool) -> Result<(), EngineError> {
        let client = self.online().await?;
        client
            .app_state_settings()
            .set_link_previews_disabled(off)
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn send_choice(
        &self,
        chat: &str,
        id: &str,
        quote: &Quote,
        style: ponte_core_domain::card::ChoiceStyle,
        option: &ponte_core_domain::card::ChoiceOption,
        index: u32,
    ) -> Result<(), EngineError> {
        use ponte_core_domain::card::ChoiceStyle as S;
        use waproto::whatsapp as wa;
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let mid =
            whatsapp_rust::MessageId::new(id).map_err(|e| EngineError::Rejected(e.to_string()))?;
        let ctx = waproto::protobuf::MessageField::some(quote_context(&client, &jid, quote));
        let mut msg = wa::Message::default();
        match style {
            S::Buttons => {
                let mut r = wa::message::ButtonsResponseMessage::default();
                r.selected_button_id = Some(option.id.clone());
                r.response = Some(
                    wa::message::buttons_response_message::Response::SelectedDisplayText(
                        option.text.clone(),
                    ),
                );
                r.r#type = Some(wa::message::buttons_response_message::Type::DISPLAY_TEXT);
                r.context_info = ctx;
                msg.buttons_response_message = waproto::protobuf::MessageField::some(r);
            }
            S::List => {
                let mut sel = wa::message::list_response_message::SingleSelectReply::default();
                sel.selected_row_id = Some(option.id.clone());
                let mut r = wa::message::ListResponseMessage::default();
                r.title = Some(option.text.clone());
                r.list_type = Some(wa::message::list_response_message::ListType::SINGLE_SELECT);
                r.single_select_reply = waproto::protobuf::MessageField::some(sel);
                r.context_info = ctx;
                msg.list_response_message = waproto::protobuf::MessageField::some(r);
            }
            S::Template => {
                let mut r = wa::message::TemplateButtonReplyMessage::default();
                r.selected_id = Some(option.id.clone());
                r.selected_display_text = Some(option.text.clone());
                r.selected_index = Some(index);
                r.context_info = ctx;
                msg.template_button_reply_message = waproto::protobuf::MessageField::some(r);
            }
        }
        self.inflight
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id.to_owned(), chat.to_owned());
        let req = whatsapp_rust::SendRequest::new(&jid, msg)
            .with_options(send_options(&self.sink, chat, id, mid).await);
        match client.send(req).await {
            Ok(_) => Ok(()),
            Err(e) => {
                self.inflight
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .remove(id);
                Err(send_error(e))
            }
        }
    }

    async fn set_member_label(&self, group: &str, label: &str) -> Result<(), EngineError> {
        let g = group_jid(group)?;
        let client = self.online().await?;
        client
            .groups()
            .update_member_label(g, label.trim())
            .await
            .map_err(group_error)
    }

    async fn find_username(&self, username: &str) -> Result<Option<String>, EngineError> {
        use wacore::iq::usync::UsernameLookup as U;
        let client = self.online().await?;
        match client
            .contacts()
            .find_by_username(username, None)
            .await
            .map_err(|e| EngineError::Rejected(e.to_string()))?
        {
            U::Found(u) => Ok(Some(match u.pn_jid {
                Some(pn) => pn.to_non_ad_string(),
                None => pn_of(&client, &u.jid).await,
            })),
            U::KeyRequired { .. } => Err(EngineError::Rejected(
                "essa conta só aparece com a chave de usuário dela".into(),
            )),
            _ => Ok(None),
        }
    }

    async fn business_profile(
        &self,
        jid: &str,
    ) -> Result<Option<crate::BusinessInfo>, EngineError> {
        let j: Jid = jid.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let Some(p) = client
            .get_business_profile(&j)
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?
        else {
            return Ok(None);
        };
        let clean = |s: Option<String>| s.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
        Ok(Some(crate::BusinessInfo {
            description: clean(Some(p.description)),
            categories: p.categories.into_iter().map(|c| c.name).collect(),
            address: clean(p.address),
            email: clean(p.email),
            websites: p
                .website
                .into_iter()
                .filter_map(|w| ponte_core_domain::card::web_url(&w))
                .collect(),
        }))
    }

    async fn contact_about(&self, jid: &str) -> Result<Option<String>, EngineError> {
        if !jid.ends_with("@s.whatsapp.net") {
            return Err(EngineError::InvalidChat);
        }
        let j: Jid = jid.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let info = client
            .contacts()
            .get_user_info(std::slice::from_ref(&j))
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?;
        Ok(info
            .values()
            .next()
            .and_then(|u| u.status.clone())
            .filter(|s| !s.is_empty()))
    }

    async fn create_poll(
        &self,
        chat: &str,
        question: &str,
        options: &[String],
        selectable: u32,
    ) -> Result<String, EngineError> {
        let options = crate::validate_poll(question, options)?;
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let selectable = if selectable == 1 {
            1
        } else {
            0 // quantas quiser
        };
        let created = client
            .polls()
            .create(&jid, question.trim(), &options, selectable)
            .await
            .map_err(poll_error)?;
        let id = created.send_result().message_id.as_str().to_owned();
        let creator = created.creator().to_non_ad_string();
        let secret = created.secret().as_bytes().to_vec();
        apply_blocking(
            self.sink.clone(),
            crate::facts_for_new_poll(
                chat,
                &id,
                &creator,
                question,
                &options,
                selectable,
                secret,
                now_ms(),
            ),
        )
        .await?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(id)
    }

    async fn send_contacts(
        &self,
        chat: &str,
        contacts: &[ponte_core_domain::card::ContactCard],
    ) -> Result<String, EngineError> {
        use waproto::protobuf::MessageField;
        use waproto::whatsapp as wa;
        crate::check_contacts(contacts)?;
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let id = client.generate_message_id().into_string();
        let mid =
            whatsapp_rust::MessageId::new(&id).map_err(|e| EngineError::Rejected(e.to_string()))?;
        let one = |c: &ponte_core_domain::card::ContactCard| {
            let mut m = wa::message::ContactMessage::default();
            m.display_name = Some(c.name.clone());
            m.vcard = Some(ponte_core_domain::card::build_vcard(c));
            m
        };
        let mut msg = wa::Message::default();
        if let [c] = contacts {
            msg.contact_message = MessageField::some(one(c));
        } else {
            let mut a = wa::message::ContactsArrayMessage::default();
            a.display_name = Some(format!("{} contatos", contacts.len()));
            a.contacts = contacts.iter().map(one).collect();
            msg.contacts_array_message = MessageField::some(a);
        }
        let req = whatsapp_rust::SendRequest::new(&jid, msg)
            .with_options(send_options(&self.sink, chat, &id, mid).await);
        client.send(req).await.map_err(send_error)?;
        apply_blocking(
            self.sink.clone(),
            crate::facts_for_contacts(chat, &id, contacts, now_ms()),
        )
        .await?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(id)
    }

    async fn send_location(
        &self,
        chat: &str,
        location: &ponte_core_domain::card::LocationCard,
    ) -> Result<String, EngineError> {
        use waproto::protobuf::MessageField;
        use waproto::whatsapp as wa;
        crate::check_location(location)?;
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let id = client.generate_message_id().into_string();
        let mid =
            whatsapp_rust::MessageId::new(&id).map_err(|e| EngineError::Rejected(e.to_string()))?;
        let mut l = wa::message::LocationMessage::default();
        l.degrees_latitude = Some(f64::from(location.lat_e6) / 1e6);
        l.degrees_longitude = Some(f64::from(location.lng_e6) / 1e6);
        l.name = location.name.clone();
        l.address = location.address.clone();
        let mut msg = wa::Message::default();
        msg.location_message = MessageField::some(l);
        let req = whatsapp_rust::SendRequest::new(&jid, msg)
            .with_options(send_options(&self.sink, chat, &id, mid).await);
        client.send(req).await.map_err(send_error)?;
        apply_blocking(
            self.sink.clone(),
            crate::facts_for_location(chat, &id, location, now_ms()),
        )
        .await?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(id)
    }

    async fn set_chat_timer(&self, chat: &str, secs: u32) -> Result<(), EngineError> {
        if !ponte_core_domain::privacy::valid_timer(secs) {
            return Err(EngineError::Rejected("temporizador inválido".into()));
        }
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let now = now_ms();
        let facts = if chat.ends_with("@g.us") {
            client
                .groups()
                .set_ephemeral(&jid, secs)
                .await
                .map_err(group_error)?;
            // A linha "Você ativou…" chega pelo aviso do grupo.
            vec![SyncFact::ChatTimer {
                chat: chat.to_owned(),
                secs,
                at_ms: now,
            }]
        } else {
            let r = client
                .set_chat_disappearing_timer(jid, secs)
                .await
                .map_err(send_error)?;
            convert::timer_line(chat, r.message_id.as_str(), "me", secs, now)
        };
        apply_blocking(self.sink.clone(), facts).await?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(())
    }

    async fn vote_poll(
        &self,
        chat: &str,
        poll_id: &str,
        options: &[String],
    ) -> Result<(), EngineError> {
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let p = poll_secret_of(&self.sink, chat, poll_id)
            .await
            .ok_or_else(|| EngineError::Rejected("enquete não encontrada".into()))?;
        if options.iter().any(|o| !p.options.contains(o)) {
            return Err(EngineError::Rejected("opção da enquete inválida".into()));
        }
        let creator = poll_creator_jid(&client, &p.creator)?;
        let secret = whatsapp_rust::MessageSecret::try_from(p.secret.as_slice())
            .map_err(|_| EngineError::Rejected("enquete não encontrada".into()))?;
        client
            .polls()
            .vote_raw(&jid, poll_id, &creator, &secret, options)
            .await
            .map_err(poll_error)?;
        apply_blocking(
            self.sink.clone(),
            vec![SyncFact::PollVote {
                chat: chat.to_owned(),
                poll_id: poll_id.to_owned(),
                voter: "me".to_owned(),
                options: options.to_vec(),
                at_ms: now_ms(),
            }],
        )
        .await?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(())
    }

    async fn lid_numbers(&self, lids: Vec<String>) -> Vec<(String, String)> {
        let Ok(client) = self.client().await else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for lid in lids {
            let Ok(jid) = lid.parse::<Jid>() else {
                continue;
            };
            if let Ok(Some(e)) = client.get_lid_pn_entry(&jid).await {
                out.push((lid, format!("{}@s.whatsapp.net", e.phone_number)));
            }
        }
        out
    }

    async fn own_jid(&self) -> Option<String> {
        self.client()
            .await
            .ok()?
            .pn()
            .map(|j| convert::strip_device(&j.to_non_ad_string()))
    }

    async fn own_profile(&self) -> Result<crate::OwnProfile, EngineError> {
        let client = self.online().await?;
        let me = client.pn().ok_or(EngineError::Offline)?;
        let info = client
            .contacts()
            .get_user_info(std::slice::from_ref(&me))
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?;
        let mine = info.values().next();
        Ok(crate::OwnProfile {
            jid: convert::strip_device(&me.to_non_ad_string()),
            name: client.push_name(),
            about: mine
                .and_then(|u| u.status.clone())
                .filter(|s| !s.is_empty()),
            devices: mine.map_or(0, |u| u32::try_from(u.devices.len()).unwrap_or(0)),
        })
    }

    async fn set_profile_name(&self, name: &str) -> Result<(), EngineError> {
        crate::check_profile_text(Some(name), None)?;
        let client = self.online().await?;
        match client.profile().set_push_name(name.trim()).await {
            Ok(_) => Ok(()),
            Err(e) => Err(EngineError::Engine(e.to_string())),
        }
    }

    async fn set_about(&self, text: &str) -> Result<(), EngineError> {
        crate::check_profile_text(None, Some(text))?;
        let client = self.online().await?;
        let p = client.profile();
        if text.trim().is_empty() {
            p.clear_text_status().await
        } else {
            p.set_text_status(text.trim(), None, whatsapp_rust::TextStatusExpiry::Never)
                .await
        }
        .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn set_profile_photo(&self, jpeg: Option<Vec<u8>>) -> Result<(), EngineError> {
        if let Some(j) = &jpeg {
            crate::check_profile_photo(j)?;
        }
        let client = self.online().await?;
        let p = client.profile();
        match jpeg {
            Some(j) => p.set_profile_picture(j.into()).await.map(|_| ()),
            None => p.remove_profile_picture().await.map(|_| ()),
        }
        .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn set_group_photo(&self, group: &str, jpeg: Option<Vec<u8>>) -> Result<(), EngineError> {
        if let Some(j) = &jpeg {
            crate::check_profile_photo(j)?;
        }
        let g = group_jid(group)?;
        let client = self.online().await?;
        let groups = client.groups();
        match jpeg {
            Some(j) => groups.set_profile_picture(&g, j.into()).await.map(|_| ()),
            None => groups.remove_profile_picture(&g).await.map(|_| ()),
        }
        .map_err(group_error)
    }

    async fn set_call_approval(&self, call_id: &str, on: bool) -> Result<(), EngineError> {
        self.live_call(call_id)?
            .set_approval_required(on)
            .await
            .map_err(call_error)
    }

    async fn mute_call(&self, call_id: &str, muted: bool) -> Result<(), EngineError> {
        let h = lock_calls(&self.calls)
            .live
            .get(call_id)
            .cloned()
            .ok_or_else(|| EngineError::Rejected("nenhuma chamada em andamento".into()))?;
        h.set_muted(muted).await.map_err(call_error)
    }

    async fn set_activity(&self, chat: &str, activity: Activity) -> Result<(), EngineError> {
        use whatsapp_rust::features::ChatActivity;
        let jid: Jid = chat.parse().map_err(|_| EngineError::InvalidChat)?;
        let client = self.online().await?;
        let a = match activity {
            Activity::Typing => ChatActivity::Typing,
            Activity::Recording => ChatActivity::RecordingAudio,
            Activity::Idle => ChatActivity::Idle,
        };
        client
            .chatstate()
            .send(&jid, a)
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))
    }

    async fn logout(&self) -> Result<(), EngineError> {
        let r = self
            .running
            .lock()
            .await
            .take()
            .ok_or(EngineError::NotRunning)?;
        let _report = r.client.logout().await;
        let _ = r.handle.shutdown().await;
        r.inbox.close().await;
        Self::set(&self.state, &self.tx, ConnectionState::LoggedOut);
        Ok(())
    }
}

/// Grava fatos fora do runtime assíncrono.
pub(crate) async fn apply_blocking(
    sink: Arc<dyn SyncSink>,
    facts: Vec<SyncFact>,
) -> Result<(), EngineError> {
    if facts.is_empty() {
        return Ok(());
    }
    tokio::task::spawn_blocking(move || sink.apply(facts))
        .await
        .map_err(|e| EngineError::Sink(e.to_string()))?
        .map_err(EngineError::Sink)
}

/// Descrição de mídia no formato que a biblioteca baixa.
struct Dl<'a>(&'a MediaRef);

impl whatsapp_rust::download::Downloadable for Dl<'_> {
    fn direct_path(&self) -> Option<&str> {
        Some(&self.0.direct_path)
    }
    // Sem chave (publicações de canal): a biblioteca baixa o arquivo sem cifra e confere o resumo.
    fn media_key(&self) -> Option<&[u8]> {
        Some(self.0.media_key.as_slice()).filter(|k| !k.is_empty())
    }
    fn file_enc_sha256(&self) -> Option<&[u8]> {
        Some(self.0.file_enc_sha256.as_slice()).filter(|k| !k.is_empty())
    }
    fn file_sha256(&self) -> Option<&[u8]> {
        Some(&self.0.file_sha256)
    }
    fn file_length(&self) -> Option<u64> {
        Some(self.0.file_length)
    }
    fn app_info(&self) -> wacore::download::MediaType {
        Self::media_type(self.0.kind)
    }
}

impl Dl<'_> {
    fn media_type(kind: MessageKind) -> wacore::download::MediaType {
        use wacore::download::MediaType as T;
        match kind {
            MessageKind::Image => T::Image,
            MessageKind::Video => T::Video,
            MessageKind::Audio | MessageKind::VoiceNote => T::Audio,
            MessageKind::Sticker => T::Sticker,
            _ => T::Document,
        }
    }
}

/// Arquivo temporário (já cifrado pelo WhatsApp) como origem do upload em partes.
struct FileSource {
    path: std::path::PathBuf,
    len: u64,
}

impl wacore::upload::UploadSource for FileSource {
    fn len(&self) -> u64 {
        self.len
    }
    fn reader_from(&self, offset: u64) -> std::io::Result<Box<dyn std::io::Read + Send>> {
        use std::io::Seek;
        let mut f = std::fs::File::open(&self.path)?;
        f.seek(std::io::SeekFrom::Start(offset))?;
        Ok(Box::new(std::io::BufReader::new(f)))
    }
}

/// Citação (resposta) no formato do protocolo.
fn quote_context(client: &Client, chat: &Jid, q: &Quote) -> waproto::whatsapp::ContextInfo {
    use waproto::whatsapp as wa;
    let mut ctx = wa::ContextInfo::default();
    ctx.stanza_id = Some(q.id.clone());
    ctx.participant = q.sender.clone().or_else(|| {
        if q.from_me {
            client.pn().map(|j| j.to_non_ad_string())
        } else {
            Some(chat.to_non_ad_string())
        }
    });
    if q.status {
        // Resposta a um status (I04): o app de quem postou mostra o status citado.
        ctx.remote_jid = Some(convert::STATUS_CHAT.to_owned());
    } else if let Some(r) = &q.remote {
        // Resposta em particular (C04): a citada é do grupo.
        ctx.remote_jid = Some(r.clone());
    }
    let mut quoted = wa::Message::default();
    quoted.conversation = q.preview.clone();
    ctx.quoted_message = waproto::protobuf::MessageField::some(quoted);
    ctx
}

/// Visualização única (C16): a mídia marcada e embrulhada como o WhatsApp manda (`view_once_message_v2`).
fn view_once_message(mut msg: waproto::whatsapp::Message) -> waproto::whatsapp::Message {
    use waproto::protobuf::MessageField;
    use waproto::whatsapp as wa;
    if let Some(x) = msg.image_message.as_option_mut() {
        x.view_once = Some(true);
    }
    if let Some(x) = msg.video_message.as_option_mut() {
        x.view_once = Some(true);
    }
    let mut fp = wa::message::FutureProofMessage::default();
    fp.message = MessageField::some(msg);
    let mut out = wa::Message::default();
    out.view_once_message_v2 = MessageField::some(fp);
    out
}

/// Mensagem de imagem, vídeo, áudio/voz ou documento a partir da descrição do upload.
/// Figurinha com som (0.1.14): o áudio vai dentro da figurinha (`stickerMessage.audioMessage`), e o conjunto vai
/// embrulhado em `audioStickerMessage`, como o app oficial manda.
pub(crate) fn audio_sticker_message(
    mut msg: waproto::whatsapp::Message,
    audio: &MediaRef,
) -> waproto::whatsapp::Message {
    use waproto::protobuf::MessageField;
    use waproto::whatsapp as wa;
    let Some(sticker) = msg.sticker_message.as_option_mut() else {
        return msg;
    };
    let mut a = wa::message::AudioMessage::default();
    a.url = audio.url.clone();
    a.direct_path = Some(audio.direct_path.clone());
    a.media_key = Some(audio.media_key.clone());
    a.file_enc_sha256 = Some(audio.file_enc_sha256.clone());
    a.file_sha256 = Some(audio.file_sha256.clone());
    a.file_length = Some(audio.file_length);
    a.mimetype = audio
        .mimetype
        .clone()
        .or_else(|| Some("audio/ogg; codecs=opus".to_owned()));
    a.seconds = audio.duration_secs;
    a.ptt = Some(false);
    a.media_key_timestamp = audio.key_timestamp;
    sticker.audio = Some(wa::message::sticker_message::Audio::AudioMessage(Box::new(
        a,
    )));
    let mut fp = wa::message::FutureProofMessage::default();
    fp.message = MessageField::some(msg);
    let mut out = wa::Message::default();
    out.audio_sticker_message = MessageField::some(fp);
    out
}

fn media_message(
    client: &Client,
    chat: &Jid,
    m: &MediaRef,
    caption: Option<&str>,
    quote: Option<&Quote>,
) -> waproto::whatsapp::Message {
    use waproto::protobuf::MessageField;
    use waproto::whatsapp as wa;
    let caption = caption.map(str::to_owned).filter(|c| !c.trim().is_empty());
    // Menções na legenda (C10): "@<número>" num grupo vira a lista de pessoas citadas, como no texto.
    let mentions: Vec<String> = match &caption {
        Some(c) if chat.to_string().ends_with("@g.us") => crate::mention_tokens(c)
            .into_iter()
            .map(|t| format!("{t}@s.whatsapp.net"))
            .collect(),
        _ => vec![],
    };
    let all =
        chat.to_string().ends_with("@g.us") && caption.as_deref().is_some_and(crate::mentions_all);
    let ctx = || {
        if quote.is_none() && mentions.is_empty() && !all {
            return MessageField::default();
        }
        let mut c = quote
            .map(|q| quote_context(client, chat, q))
            .unwrap_or_default();
        c.mentioned_jid.clone_from(&mentions);
        if all {
            c.non_jid_mentions = Some(1);
        }
        MessageField::some(c)
    };
    let mut out = wa::Message::default();
    match m.kind {
        MessageKind::Image => {
            let mut x = wa::message::ImageMessage::default();
            x.url = m.url.clone();
            x.direct_path = Some(m.direct_path.clone());
            x.media_key = Some(m.media_key.clone());
            x.file_enc_sha256 = Some(m.file_enc_sha256.clone());
            x.file_sha256 = Some(m.file_sha256.clone());
            x.file_length = Some(m.file_length);
            x.mimetype = m.mimetype.clone();
            x.width = m.width;
            x.height = m.height;
            x.jpeg_thumbnail = m.thumbnail.clone();
            x.media_key_timestamp = m.key_timestamp;
            x.caption = caption;
            x.context_info = ctx();
            out.image_message = MessageField::some(x);
        }
        MessageKind::Video => {
            let mut x = wa::message::VideoMessage::default();
            x.url = m.url.clone();
            x.direct_path = Some(m.direct_path.clone());
            x.media_key = Some(m.media_key.clone());
            x.file_enc_sha256 = Some(m.file_enc_sha256.clone());
            x.file_sha256 = Some(m.file_sha256.clone());
            x.file_length = Some(m.file_length);
            x.mimetype = m.mimetype.clone();
            x.width = m.width;
            x.height = m.height;
            x.seconds = m.duration_secs;
            x.jpeg_thumbnail = m.thumbnail.clone();
            x.streaming_sidecar = m.sidecar.clone();
            x.media_key_timestamp = m.key_timestamp;
            x.caption = caption;
            x.context_info = ctx();
            out.video_message = MessageField::some(x);
        }
        MessageKind::Sticker => {
            // Figurinha (D10): WebP 512×512, sem legenda.
            let mut x = wa::message::StickerMessage::default();
            x.url = m.url.clone();
            x.direct_path = Some(m.direct_path.clone());
            x.media_key = Some(m.media_key.clone());
            x.file_enc_sha256 = Some(m.file_enc_sha256.clone());
            x.file_sha256 = Some(m.file_sha256.clone());
            x.file_length = Some(m.file_length);
            x.mimetype = m.mimetype.clone().or_else(|| Some("image/webp".to_owned()));
            x.width = m.width.or(Some(512));
            x.height = m.height.or(Some(512));
            x.media_key_timestamp = m.key_timestamp;
            x.context_info = ctx();
            out.sticker_message = MessageField::some(x);
        }
        MessageKind::Audio | MessageKind::VoiceNote => {
            let mut x = wa::message::AudioMessage::default();
            x.url = m.url.clone();
            x.direct_path = Some(m.direct_path.clone());
            x.media_key = Some(m.media_key.clone());
            x.file_enc_sha256 = Some(m.file_enc_sha256.clone());
            x.file_sha256 = Some(m.file_sha256.clone());
            x.file_length = Some(m.file_length);
            x.mimetype = m.mimetype.clone();
            x.seconds = m.duration_secs;
            x.ptt = Some(m.kind == MessageKind::VoiceNote);
            x.waveform = m.waveform.clone();
            x.streaming_sidecar = m.sidecar.clone();
            x.media_key_timestamp = m.key_timestamp;
            x.context_info = ctx();
            out.audio_message = MessageField::some(x);
        }
        _ => {
            let mut x = wa::message::DocumentMessage::default();
            x.url = m.url.clone();
            x.direct_path = Some(m.direct_path.clone());
            x.media_key = Some(m.media_key.clone());
            x.file_enc_sha256 = Some(m.file_enc_sha256.clone());
            x.file_sha256 = Some(m.file_sha256.clone());
            x.file_length = Some(m.file_length);
            x.mimetype = m.mimetype.clone();
            x.file_name = m.file_name.clone();
            x.title = m.file_name.clone();
            x.jpeg_thumbnail = m.thumbnail.clone();
            x.media_key_timestamp = m.key_timestamp;
            x.caption = caption;
            x.context_info = ctx();
            out.document_message = MessageField::some(x);
        }
    }
    out
}

/// O arquivo cifrado como destino do download (a biblioteca grava, reposiciona e trunca).
struct EncWriter(EncFile);

impl std::io::Write for EncWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

impl std::io::Seek for EncWriter {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        self.0.seek(pos)
    }
}

impl whatsapp_rust::download::DownloadWriter for EncWriter {
    fn truncate(&mut self, len: u64) -> std::io::Result<()> {
        self.0.set_len(len)
    }
}

/// Texto simples, ou texto com citação quando é uma resposta (C03).
fn text_message(
    client: &Client,
    chat: &Jid,
    text: &str,
    quote: Option<&Quote>,
    link: Option<&ponte_core_domain::card::LinkCard>,
) -> waproto::whatsapp::Message {
    use wacore::proto_helpers::MessageBuilderExt;
    use waproto::whatsapp as wa;
    // Menções (C10): "@<número>" no texto de um grupo vira a lista de pessoas citadas.
    let mentions: Vec<String> = if chat.to_string().ends_with("@g.us") {
        crate::mention_tokens(text)
            .into_iter()
            .map(|t| format!("{t}@s.whatsapp.net"))
            .collect()
    } else {
        vec![]
    };
    // "@all": menção a todos, sem lista de pessoas (`nonJidMentions`).
    let all = chat.to_string().ends_with("@g.us") && crate::mentions_all(text);
    if quote.is_none() && mentions.is_empty() && link.is_none() && !all {
        return wa::Message::text(text);
    }
    let mut ctx = match quote {
        Some(q) => quote_context(client, chat, q),
        None => wa::ContextInfo::default(),
    };
    ctx.mentioned_jid = mentions;
    if all {
        ctx.non_jid_mentions = Some(1);
    }
    let mut ext = wa::message::ExtendedTextMessage::default();
    ext.text = Some(text.to_owned());
    if let Some(l) = link {
        // Prévia de link (C19): o mesmo formato que o app oficial manda.
        ext.matched_text = Some(l.url.clone());
        ext.title = Some(l.title.clone());
        ext.description = l.description.clone();
        ext.preview_type = Some(wa::message::extended_text_message::PreviewType::NONE);
    }
    ext.context_info = waproto::protobuf::MessageField::some(ctx);
    let mut m = wa::Message::default();
    m.extended_text_message = waproto::protobuf::MessageField::some(ext);
    m
}

/// Chamada do histórico do celular (J08) → registro do histórico. Quem é a outra pessoa: quem ligou, se não foi
/// esta conta; senão o primeiro participante.
async fn call_log_fact(
    client: &Client,
    id: &str,
    creator: Option<&Jid>,
    from_me: Option<bool>,
    r: &whatsapp_rust::waproto::whatsapp::CallLogRecord,
) -> Option<SyncFact> {
    let creator = match creator {
        Some(j) => Some(j.clone()),
        None => r
            .call_creator_jid
            .as_deref()
            .and_then(|s| s.parse::<Jid>().ok()),
    };
    let me = client.pn().map(|j| j.to_non_ad_string());
    let creator_pn = match &creator {
        Some(j) => Some(pn_of(client, j).await),
        None => None,
    };
    let from_me = from_me.unwrap_or_else(|| creator_pn.is_some() && creator_pn == me);
    let peer = if from_me {
        let first = r
            .participants
            .iter()
            .filter_map(|p| p.user_jid.as_deref().and_then(|s| s.parse::<Jid>().ok()))
            .next();
        match first {
            Some(j) => pn_of(client, &j).await,
            None => r.group_jid.clone().unwrap_or_default(),
        }
    } else {
        creator_pn.unwrap_or_default()
    };
    let result = r
        .call_result
        .map(|c| format!("{c:?}").to_ascii_uppercase())
        .unwrap_or_default();
    let rec = ponte_core_domain::call::from_phone_log(
        id,
        &convert::strip_device(&peer),
        from_me,
        r.is_video.unwrap_or(false),
        r.group_jid.as_deref(),
        r.start_time.unwrap_or(0),
        r.duration.unwrap_or(0),
        &result,
    )?;
    Some(SyncFact::Call(rec))
}

/// Número de quem está por LID, quando a biblioteca conhece o mapeamento; senão o próprio JID.
async fn pn_of(client: &Client, j: &Jid) -> String {
    let s = j.to_non_ad_string();
    if s.ends_with("@lid")
        && let Ok(Some(e)) = client.get_lid_pn_entry(j).await
    {
        return format!("{}@s.whatsapp.net", e.phone_number);
    }
    s
}

/// Retrato do grupo a partir dos metadados da biblioteca, com os participantes já com o número quando conhecido.
async fn info_of(
    client: &Client,
    meta: &whatsapp_rust::features::GroupMetadata,
) -> Result<GroupInfo, EngineError> {
    let g = &meta.id;
    let own: Vec<String> = [client.pn(), client.lid()]
        .into_iter()
        .flatten()
        .map(|j| j.to_non_ad_string())
        .collect();
    let members = meta
        .participants
        .iter()
        .map(|p| {
            let addr = p.jid.to_non_ad_string();
            let pn = p.phone_number.as_ref().map(|j| j.to_non_ad_string());
            GroupMember {
                me: own.contains(&addr) || pn.as_ref().is_some_and(|n| own.contains(n)),
                jid: pn.unwrap_or(addr),
                role: match p.participant_type {
                    whatsapp_rust::features::ParticipantType::SuperAdmin => GroupRole::SuperAdmin,
                    whatsapp_rust::features::ParticipantType::Admin => GroupRole::Admin,
                    _ => GroupRole::Member,
                },
            }
        })
        .collect();
    let info = GroupInfo {
        jid: g.to_non_ad_string(),
        subject: meta.subject.clone(),
        description: meta.description.clone(),
        description_id: meta.description_id.clone(),
        creator: meta
            .creator_pn
            .as_ref()
            .or(meta.creator.as_ref())
            .map(|j| j.to_non_ad_string()),
        created_ms: meta
            .creation_time
            .and_then(|t| i64::try_from(t).ok())
            .map(|t| t * 1000),
        locked: meta.is_locked,
        announce: meta.is_announcement,
        approval: meta.membership_approval,
        all_can_add: meta.member_add_mode
            == Some(whatsapp_rust::features::MemberAddMode::AllMemberAdd),
        members,
        fetched_ms: now_ms(),
    };
    // Participantes ainda por LID: resolve para o número quando a biblioteca conhece o mapeamento.
    let mut facts = vec![SyncFact::Group(info)];
    canonicalize(client, &mut facts, HashMap::new()).await;
    facts
        .into_iter()
        .find_map(|f| match f {
            SyncFact::Group(g) => Some(g),
            _ => None,
        })
        .ok_or_else(|| EngineError::Engine("retrato de grupo perdido".into()))
}

/// Erro de comunidade → erro do motor.
fn community_error(e: whatsapp_rust::features::CommunityError) -> EngineError {
    use whatsapp_rust::IqError as I;
    use whatsapp_rust::features::CommunityError as C;
    match e {
        C::Iq(I::NotConnected | I::Timeout | I::Socket(_) | I::Disconnected(_)) => {
            EngineError::Offline
        }
        C::Iq(I::ServerError {
            code: 401 | 403 | 404,
            ..
        }) => EngineError::Forbidden,
        C::Group(g) => group_error(g),
        C::InvalidRequest(m) => EngineError::Rejected(m),
        other => EngineError::Engine(other.to_string()),
    }
}

fn channel_jid(jid: &str) -> Result<Jid, EngineError> {
    if !jid.ends_with("@newsletter") {
        return Err(EngineError::InvalidChat);
    }
    jid.parse().map_err(|_| EngineError::InvalidChat)
}

/// Erro de canal → erro do motor.
fn channel_error(e: whatsapp_rust::NewsletterError) -> EngineError {
    use whatsapp_rust::IqError as I;
    use whatsapp_rust::NewsletterError as N;
    match e {
        N::Iq(I::NotConnected | I::Timeout | I::Socket(_) | I::Disconnected(_)) => {
            EngineError::Offline
        }
        N::Iq(I::ServerError {
            code: 401 | 403 | 404,
            ..
        }) => EngineError::Forbidden,
        N::Send(s) => send_error(s),
        other => EngineError::Engine(other.to_string()),
    }
}

/// Destinatários de um status (JIDs de pessoas).
fn status_recipients(recipients: &[String]) -> Result<Vec<Jid>, EngineError> {
    if recipients.is_empty() {
        return Err(EngineError::Rejected("status sem destinatários".into()));
    }
    recipients
        .iter()
        .map(|r| r.parse().map_err(|_| EngineError::InvalidChat))
        .collect()
}

fn group_jid(jid: &str) -> Result<Jid, EngineError> {
    if !jid.ends_with("@g.us") {
        return Err(EngineError::InvalidChat);
    }
    jid.parse().map_err(|_| EngineError::InvalidChat)
}

/// Erro de grupo → erro do motor.
fn group_error(e: whatsapp_rust::features::GroupError) -> EngineError {
    use whatsapp_rust::IqError as I;
    use whatsapp_rust::features::GroupError as G;
    match e {
        G::Iq(I::NotConnected | I::Timeout | I::Socket(_) | I::Disconnected(_)) => {
            EngineError::Offline
        }
        G::Iq(I::ServerError {
            code: 401 | 403 | 404,
            ..
        }) => EngineError::Forbidden,
        G::Iq(I::ServerError { code, .. }) => EngineError::Rejected(format!("código {code}")),
        G::InvalidRequest(m) => EngineError::Rejected(m),
        G::DescriptionConflict => EngineError::Rejected(
            "a descrição mudou em outro aparelho; abra de novo e tente outra vez".into(),
        ),
        other => EngineError::Engine(other.to_string()),
    }
}

/// Erro de envio → erro do motor: o que adianta repetir e o que não adianta.
/// Opções de envio: o id definitivo e, se a conversa tem mensagens temporárias (C15), o prazo — gravado também
/// na mensagem local, para ela sumir daqui no mesmo tempo.
async fn send_options(
    sink: &Arc<dyn SyncSink>,
    chat: &str,
    id: &str,
    mid: whatsapp_rust::MessageId,
) -> whatsapp_rust::SendOptions {
    let opts = whatsapp_rust::SendOptions::default().with_message_id(mid);
    let (s, c) = (sink.clone(), chat.to_owned());
    let secs = tokio::task::spawn_blocking(move || s.chat_timer(&c))
        .await
        .unwrap_or(0);
    if secs == 0 {
        return opts;
    }
    let _ = apply_blocking(
        sink.clone(),
        vec![SyncFact::Expiring {
            chat: chat.to_owned(),
            id: id.to_owned(),
            secs,
        }],
    )
    .await;
    opts.with_ephemeral_expiration(secs)
}

fn poll_error(e: whatsapp_rust::PollError) -> EngineError {
    use whatsapp_rust::PollError as E;
    match e {
        E::Send(s) => send_error(s),
        E::NotLoggedIn => EngineError::Offline,
        E::InvalidPoll(m) => EngineError::Rejected(m),
        other => EngineError::Engine(other.to_string()),
    }
}

/// O segredo da enquete guardada (fora do runtime assíncrono, como toda leitura do banco).
async fn poll_secret_of(
    sink: &Arc<dyn SyncSink>,
    chat: &str,
    id: &str,
) -> Option<crate::PollSecret> {
    let (sink, chat, id) = (sink.clone(), chat.to_owned(), id.to_owned());
    tokio::task::spawn_blocking(move || sink.poll_secret(&chat, &id))
        .await
        .ok()
        .flatten()
}

/// JID do criador da enquete para a cifra dos votos ("me" = esta conta).
fn poll_creator_jid(client: &Client, creator: &str) -> Result<Jid, EngineError> {
    if creator == "me" {
        return client
            .pn()
            .map(|j| j.to_non_ad())
            .ok_or(EngineError::Offline);
    }
    creator
        .parse()
        .map_err(|_| EngineError::Rejected("enquete sem criador".into()))
}

/// Voto recebido (C17): decifra com o segredo da enquete guardada e vira um fato. Sem a enquete (ainda não
/// chegou, ou é de antes de vincular), o voto é ignorado — como no WhatsApp Web.
async fn poll_vote_fact(
    client: &Client,
    sink: &Arc<dyn SyncSink>,
    m: &InboundMessage,
) -> Option<SyncFact> {
    use wacore::proto_helpers::MessageExt;
    let u = m
        .message
        .get_base_message()
        .poll_update_message
        .as_option()?;
    let poll_id = u.poll_creation_message_key.as_option()?.id.clone()?;
    let vote = u.vote.as_option()?;
    let ct = wacore::poll::PollVoteCiphertext {
        enc_payload: vote.enc_payload.as_deref()?,
        enc_iv: vote.enc_iv.as_deref()?,
    };
    let info = &m.info;
    let chat = pn_of(client, &info.source.chat).await;
    let p = poll_secret_of(sink, &chat, &poll_id).await?;
    let creator = poll_creator_jid(client, &p.creator).ok()?;
    let voter = info.source.sender.to_non_ad();
    let secret = whatsapp_rust::MessageSecret::try_from(p.secret.as_slice()).ok()?;
    let hashes = match client
        .polls()
        .decrypt_vote_raw(ct, &secret, &poll_id, &creator, &voter)
        .await
    {
        Ok(h) => h,
        Err(e) => {
            tracing::warn!(erro = %e, "voto de enquete não decifrado");
            return None;
        }
    };
    Some(SyncFact::PollVote {
        chat,
        poll_id,
        voter: if info.source.is_from_me {
            "me".to_owned()
        } else {
            convert::strip_device(&info.source.sender.to_string())
        },
        options: convert::chosen_options(&p.options, &hashes),
        at_ms: u
            .sender_timestamp_ms
            .unwrap_or_else(|| info.timestamp.as_millis()),
    })
}

/// Resposta a um evento (C18): decifra com o segredo do evento guardado. Sem o evento, é ignorada.
async fn event_response_fact(
    client: &Client,
    sink: &Arc<dyn SyncSink>,
    m: &InboundMessage,
) -> Option<SyncFact> {
    use wacore::proto_helpers::MessageExt;
    use waproto::whatsapp::message::event_response_message::EventResponseType as T;
    let enc = m
        .message
        .get_base_message()
        .enc_event_response_message
        .as_option()?;
    let event_id = enc.event_creation_message_key.as_option()?.id.clone()?;
    let info = &m.info;
    let chat = pn_of(client, &info.source.chat).await;
    let (s, c, i) = (sink.clone(), chat.clone(), event_id.clone());
    let (creator, secret) = tokio::task::spawn_blocking(move || s.event_secret(&c, &i))
        .await
        .ok()??;
    let creator = poll_creator_jid(client, &creator).ok()?;
    let responder = info.source.sender.to_non_ad();
    let secret = whatsapp_rust::MessageSecret::try_from(secret).ok()?;
    let r = match wacore::event::decrypt_event_response_with_secret(
        enc.enc_payload.as_deref()?,
        enc.enc_iv.as_deref()?,
        &secret,
        &event_id,
        &creator.to_non_ad_string(),
        &responder.to_string(),
    ) {
        Ok(r) => r,
        Err(e) => {
            tracing::warn!(erro = %e, "resposta de evento não decifrada");
            return None;
        }
    };
    let response = match r.response {
        Some(T::GOING) => "going",
        Some(T::MAYBE) => "maybe",
        Some(T::NOT_GOING) => "not_going",
        _ => "",
    };
    Some(SyncFact::EventResponse {
        chat,
        event_id,
        responder: if info.source.is_from_me {
            "me".to_owned()
        } else {
            convert::strip_device(&info.source.sender.to_string())
        },
        response: response.to_owned(),
        at_ms: r.timestamp_ms.unwrap_or_else(|| info.timestamp.as_millis()),
    })
}

fn send_error(e: whatsapp_rust::SendError) -> EngineError {
    use whatsapp_rust::SendError as E;
    match e {
        E::NotLoggedIn => EngineError::Offline,
        E::InvalidRequest(m) => EngineError::Rejected(m.to_string()),
        E::MessageRef(m) => EngineError::Rejected(m.to_string()),
        other => EngineError::Engine(other.to_string()),
    }
}

/// Erro devolvido aos ganchos de durabilidade da biblioteca (a v0.8.0 tirou o `anyhow`).
type HookError = Box<dyn std::error::Error + Send + Sync>;

/// Guarda cada bloco de histórico no banco cifrado antes do recibo ao celular (que não reenvia blocos já
/// confirmados). O bloco sai da caixa depois de aplicado; se o app cair antes, é aplicado na próxima conexão.
struct HistoryKeeper {
    sink: Arc<dyn SyncSink>,
}

#[async_trait]
impl HistorySyncCaptureHook for HistoryKeeper {
    async fn on_history_sync(
        &self,
        _client: Arc<Client>,
        _message_id: &str,
        _sync_type: Option<waproto::whatsapp::message::HistorySyncType>,
        compressed: &[u8],
    ) -> Result<(), HookError> {
        let key = history_key(compressed);
        let data = compressed.to_vec();
        let sink = self.sink.clone();
        tokio::task::spawn_blocking(move || sink.keep_history(&key, &data))
            .await
            .map_err(|e| HookError::from(e.to_string()))?
            .map_err(HookError::from)
    }
}

/// Chave do bloco guardado: SHA-256 do bloco comprimido, igual no gancho e no evento.
fn history_key(compressed: &[u8]) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(compressed))
}

/// Aplica os blocos de histórico guardados e ainda não aplicados.
async fn replay_kept_history(
    client: &Client,
    sink: Arc<dyn SyncSink>,
    tx: broadcast::Sender<DomainEvent>,
) {
    let s = sink.clone();
    let Ok(kept) = tokio::task::spawn_blocking(move || s.kept_history()).await else {
        return;
    };
    let mut applied = 0usize;
    for (key, data) in kept {
        let decoded = tokio::task::spawn_blocking(move || convert::kept_history(data)).await;
        let Ok(decoded) = decoded else {
            continue;
        };
        if let Some((mut facts, known)) = decoded {
            canonicalize(client, &mut facts, known).await;
            if let Err(e) = apply_blocking(sink.clone(), facts).await {
                tracing::error!(erro = %e, "falha ao aplicar bloco de histórico guardado");
                continue;
            }
            applied += 1;
        } else {
            tracing::warn!("bloco de histórico guardado ilegível descartado");
        }
        let s = sink.clone();
        let _ = tokio::task::spawn_blocking(move || s.drop_history(&key)).await;
    }
    if applied > 0 {
        tracing::info!(blocos = applied, "blocos de histórico guardados aplicados");
        let _ = tx.send(DomainEvent::ChatsChanged);
    }
}

/// Resolve os JIDs `@lid` dos fatos para o número, quando o mapeamento é conhecido (pelo histórico ou pela
/// biblioteca): a mesma pessoa vira uma conversa só. Os mapeamentos também viram fatos, para juntar ao número o
/// que já estava gravado pelo LID.
pub(crate) async fn canonicalize(
    client: &Client,
    facts: &mut Vec<SyncFact>,
    known: HashMap<String, String>,
) {
    let mut map = known;
    for lid in convert::lid_jids(facts) {
        if map.contains_key(&lid) {
            continue;
        }
        let Ok(jid) = lid.parse::<Jid>() else {
            continue;
        };
        if let Ok(Some(e)) = client.get_lid_pn_entry(&jid).await {
            map.insert(lid, format!("{}@s.whatsapp.net", e.phone_number));
        }
    }
    convert::rewrite_jids(facts, &map);
    let own: Vec<String> = [client.pn(), client.lid()]
        .into_iter()
        .flatten()
        .map(|j| j.to_non_ad_string())
        .collect();
    convert::mark_me(facts, &own);
    facts.extend(
        map.into_iter()
            .map(|(lid, pn)| SyncFact::LidMapped { lid, pn }),
    );
}

fn activity_event(u: &whatsapp_rust::types::events::ChatPresenceUpdate) -> Option<DomainEvent> {
    use whatsapp_rust::features::ChatActivity;
    if u.source.is_from_me {
        return None;
    }
    let chat = DomainJid::parse(&convert::strip_device(&u.source.chat.to_string())).ok()?;
    let sender = if u.source.is_group {
        DomainJid::parse(&convert::strip_device(&u.source.sender.to_string())).ok()
    } else {
        None
    };
    let activity = match u.state {
        ChatActivity::Typing => Activity::Typing,
        ChatActivity::RecordingAudio => Activity::Recording,
        _ => Activity::Idle,
    };
    Some(DomainEvent::Activity {
        chat,
        sender,
        activity,
    })
}

/// Estado da conexão, vinculação, chamadas, "digitando…" e preferências. Roda em ordem e nunca espera.
pub(crate) fn on_control_event(ev: &Event, client: &Arc<Client>, ctx: &inbox::Ctx) {
    let m = map::map(ev);
    if let Some(s) = m.state {
        WhatsAppRustEngine::set(&ctx.state, &ctx.tx, s);
    }
    if let Some(e) = m.event {
        let _ = ctx.tx.send(e);
    }
    on_call_event(ev, &ctx.calls, &ctx.sink, &ctx.tx);
    on_account_event(ev, client, &ctx.tx);
    match ev {
        Event::ChatPresence(u) => {
            if let Some(e) = activity_event(u) {
                let _ = ctx.tx.send(e);
            }
        }
        Event::Connected(_) => {
            // Blocos de histórico que ficaram guardados sem aplicar (o app caiu antes).
            let (client, sink, tx) = (client.clone(), ctx.sink.clone(), ctx.tx.clone());
            tokio::spawn(async move { replay_kept_history(&client, sink, tx).await });
        }
        _ => {}
    }
}

/// Decodifica e grava um bloco de histórico.
pub(crate) async fn apply_history(
    h: &whatsapp_rust::types::events::LazyHistorySync,
    client: &Client,
    sink: Arc<dyn SyncSink>,
    tx: &broadcast::Sender<DomainEvent>,
) {
    if let Some(p) = h.progress() {
        let _ = tx.send(DomainEvent::HistorySyncProgress { percent: p });
    }
    let kept = history_key(h.compressed_bytes());
    let h = h.clone();
    let decoded = tokio::task::spawn_blocking(move || {
        h.get()
            .map(|h| (convert::history_facts(h), convert::history_lid_map(h)))
    })
    .await;
    match decoded {
        Ok(Some((mut facts, known))) => {
            if !facts.is_empty() {
                canonicalize(client, &mut facts, known).await;
                let n = facts.len();
                if let Err(e) = apply_blocking(sink.clone(), facts).await {
                    // Continua guardado: aplicado na próxima conexão.
                    tracing::error!(erro = %e, "falha ao aplicar bloco de histórico");
                    return;
                }
                tracing::debug!(fatos = n, "bloco de histórico aplicado");
                let _ = tx.send(DomainEvent::ChatsChanged);
            }
        }
        Ok(None) => tracing::warn!("bloco de histórico ilegível ignorado"),
        Err(e) => {
            tracing::error!(erro = %e, "falha ao decodificar histórico");
            return;
        }
    }
    let _ = tokio::task::spawn_blocking(move || sink.drop_history(&kept)).await;
}

/// O que um evento muda no banco local (recibos, grupos, confirmações do servidor e mudanças da conta).
pub(crate) async fn event_facts(ev: &Event, client: &Client, inflight: &Inflight) -> Vec<SyncFact> {
    match ev {
        Event::Receipt(r) => convert::receipt_facts(r),
        Event::UndecryptableMessage(u) => convert::undecryptable_facts(u),
        Event::GroupUpdate(u) => convert::group_update_facts(u, now_ms()),
        Event::ServerAck(a) if a.class.as_deref() == Some("message") => {
            let chat = inflight
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&a.id);
            match (chat, &a.error) {
                (Some(chat), None) => vec![SyncFact::Status {
                    chat,
                    id: a.id.clone(),
                    status: MessageStatus::Sent,
                }],
                (Some(_), Some(code)) => {
                    // Recusa do servidor: a fila de saída tenta de novo e, se insistir, desiste.
                    tracing::warn!(codigo = %code, "servidor recusou uma mensagem enviada");
                    vec![]
                }
                (None, _) => vec![],
            }
        }
        Event::CallLogSync(c) => call_log_fact(
            client,
            &c.call_id,
            Some(&c.call_creator_jid),
            Some(c.from_me),
            &c.record,
        )
        .await
        .into_iter()
        .collect(),
        Event::CallLogHistory(c) => {
            let id = c.record.call_id.clone().unwrap_or_default();
            call_log_fact(
                client,
                &id,
                c.call_creator_jid.as_ref(),
                c.from_me,
                &c.record,
            )
            .await
            .into_iter()
            .collect()
        }
        other => convert::app_state_facts(other),
    }
}

/// Grava mensagens no `app.db` antes do ACK ao servidor (biblioteca: `InboundDurabilityHook`).
/// Se a gravação falhar, o servidor reenvia — nenhuma mensagem se perde.
struct Durability {
    sink: Arc<dyn SyncSink>,
    tx: broadcast::Sender<DomainEvent>,
}

#[async_trait]
impl InboundDurabilityHook for Durability {
    async fn on_messages(
        &self,
        client: Arc<Client>,
        batch: &[InboundMessage],
    ) -> Result<(), HookError> {
        let own: Vec<String> = [client.pn(), client.lid()]
            .into_iter()
            .flatten()
            .map(|j| j.to_non_ad_string())
            .collect();
        let mut facts: Vec<SyncFact> = batch
            .iter()
            .flat_map(|m| convert::from_inbound(m, &own))
            .collect();
        for m in batch {
            if let Some(f) = poll_vote_fact(&client, &self.sink, m).await {
                facts.push(f);
            }
            if let Some(f) = event_response_fact(&client, &self.sink, m).await {
                facts.push(f);
            }
        }
        canonicalize(&client, &mut facts, HashMap::new()).await;
        let new: Vec<ponte_core_domain::NewMessage> = facts
            .iter()
            .filter_map(|f| match f {
                SyncFact::Message(m) if !m.from_me => {
                    DomainJid::parse(&m.chat)
                        .ok()
                        .map(|chat| ponte_core_domain::NewMessage {
                            chat,
                            id: m.id.clone(),
                        })
                }
                _ => None,
            })
            .collect();
        apply_blocking(self.sink.clone(), facts)
            .await
            .map_err(|e| HookError::from(e.to_string()))?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        if !new.is_empty() {
            let _ = self.tx.send(DomainEvent::NewMessages(new));
        }
        Ok(())
    }
}
