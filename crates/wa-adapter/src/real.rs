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
use whatsapp_rust::types::durability_hook::InboundDurabilityHook;

use crate::{
    EngineError, MsgRef, ReadMark, SyncSink, WaEngine, convert, fact_for_message_action,
    facts_for_action, map, normalize_phone, now_ms, protocol_db,
};

/// Mensagens enviadas por este motor aguardando a confirmação do servidor: id → conversa.
/// O ACK do servidor traz só o id; a conversa vem daqui.
type Inflight = Arc<Mutex<HashMap<String, String>>>;

/// Nome do dispositivo mostrado no celular.
pub const DEVICE_NAME: &str = "Ponte Messenger";

struct Running {
    handle: BotHandle,
    client: Arc<Client>,
}

pub struct WhatsAppRustEngine {
    protocol_db: PathBuf,
    key: Arc<MasterKey>,
    sink: Arc<dyn SyncSink>,
    tx: broadcast::Sender<DomainEvent>,
    state: Arc<Mutex<ConnectionState>>,
    running: tokio::sync::Mutex<Option<Running>>,
    inflight: Inflight,
}

impl WhatsAppRustEngine {
    pub fn new(protocol_db: PathBuf, key: Arc<MasterKey>, sink: Arc<dyn SyncSink>) -> Self {
        let (tx, _) = broadcast::channel(256);
        Self {
            protocol_db,
            key,
            sink,
            tx,
            state: Arc::new(Mutex::new(ConnectionState::NotLinked)),
            running: tokio::sync::Mutex::new(None),
            inflight: Arc::default(),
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

        let (state, tx) = (self.state.clone(), self.tx.clone());
        let sink = self.sink.clone();
        let inflight = self.inflight.clone();
        let durability = Arc::new(Durability {
            sink: self.sink.clone(),
            tx: self.tx.clone(),
        });
        let bot = Bot::builder()
            .with_backend(store)
            .with_device_props(DevicePropsOverride::new().with_os(DEVICE_NAME))
            .with_inbound_durability_hook_arc(durability)
            .on_event(move |ev, client| {
                let m = map::map(&ev);
                if let Some(s) = m.state {
                    Self::set(&state, &tx, s);
                }
                if let Some(e) = m.event {
                    let _ = tx.send(e);
                }
                let (sink, tx, inflight) = (sink.clone(), tx.clone(), inflight.clone());
                async move { on_sync_event(&ev, &client, sink, tx, &inflight).await }
            })
            .build()
            .await
            .map_err(|e| EngineError::Engine(e.to_string()))?;
        let client = bot.client();
        let handle = bot.spawn();
        *running = Some(Running { handle, client });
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
        let req = whatsapp_rust::SendRequest::new(&jid, text_message(&client, &jid, text, quote))
            .with_options(whatsapp_rust::SendOptions::default().with_message_id(mid));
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
        Self::set(&self.state, &self.tx, ConnectionState::LoggedOut);
        Ok(())
    }
}

/// Grava fatos fora do runtime assíncrono.
async fn apply_blocking(sink: Arc<dyn SyncSink>, facts: Vec<SyncFact>) -> Result<(), EngineError> {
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
    fn media_key(&self) -> Option<&[u8]> {
        Some(&self.0.media_key)
    }
    fn file_enc_sha256(&self) -> Option<&[u8]> {
        Some(&self.0.file_enc_sha256)
    }
    fn file_sha256(&self) -> Option<&[u8]> {
        Some(&self.0.file_sha256)
    }
    fn file_length(&self) -> Option<u64> {
        Some(self.0.file_length)
    }
    fn app_info(&self) -> wacore::download::MediaType {
        use wacore::download::MediaType as T;
        match self.0.kind {
            MessageKind::Image => T::Image,
            MessageKind::Video => T::Video,
            MessageKind::Audio | MessageKind::VoiceNote => T::Audio,
            MessageKind::Sticker => T::Sticker,
            _ => T::Document,
        }
    }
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
) -> waproto::whatsapp::Message {
    use wacore::proto_helpers::MessageBuilderExt;
    use waproto::whatsapp as wa;
    let Some(q) = quote else {
        return wa::Message::text(text);
    };
    let mut ctx = wa::ContextInfo::default();
    ctx.stanza_id = Some(q.id.clone());
    // Autor da citada: em grupos vem gravado; em conversa direta é esta conta ou a outra pessoa.
    ctx.participant = q.sender.clone().or_else(|| {
        if q.from_me {
            client.pn().map(|j| j.to_non_ad_string())
        } else {
            Some(chat.to_non_ad_string())
        }
    });
    let mut quoted = wa::Message::default();
    quoted.conversation = q.preview.clone();
    ctx.quoted_message = buffa::MessageField::some(quoted);
    let mut ext = wa::message::ExtendedTextMessage::default();
    ext.text = Some(text.to_owned());
    ext.context_info = buffa::MessageField::some(ctx);
    let mut m = wa::Message::default();
    m.extended_text_message = buffa::MessageField::some(ext);
    m
}

/// Erro de envio → erro do motor: o que adianta repetir e o que não adianta.
fn send_error(e: whatsapp_rust::SendError) -> EngineError {
    use whatsapp_rust::SendError as E;
    match e {
        E::NotLoggedIn => EngineError::Offline,
        E::InvalidRequest(m) => EngineError::Rejected(m),
        E::MessageRef(m) => EngineError::Rejected(m.to_string()),
        other => EngineError::Engine(other.to_string()),
    }
}

/// Resolve os JIDs `@lid` dos fatos para o número, quando o mapeamento é conhecido (pelo histórico ou pela
/// biblioteca): a mesma pessoa vira uma conversa só.
async fn canonicalize(client: &Client, facts: &mut [SyncFact], known: HashMap<String, String>) {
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

/// Histórico, app-state, recibos e confirmações do servidor: aplicados assim que chegam; a interface é avisada
/// com `ChatsChanged`.
async fn on_sync_event(
    ev: &Event,
    client: &Client,
    sink: Arc<dyn SyncSink>,
    tx: broadcast::Sender<DomainEvent>,
    inflight: &Inflight,
) {
    let mut known = HashMap::new();
    let mut facts = match ev {
        Event::HistorySync(h) => {
            if let Some(p) = h.progress() {
                let _ = tx.send(DomainEvent::HistorySyncProgress { percent: p });
            }
            let h = (**h).clone();
            let decoded = tokio::task::spawn_blocking(move || {
                h.get()
                    .map(|h| (convert::history_facts(h), convert::history_lid_map(h)))
            })
            .await;
            match decoded {
                Ok(Some((f, m))) => {
                    known = m;
                    f
                }
                Ok(None) => {
                    tracing::warn!("bloco de histórico ilegível ignorado");
                    return;
                }
                Err(e) => {
                    tracing::error!(erro = %e, "falha ao decodificar histórico");
                    return;
                }
            }
        }
        Event::Receipt(r) => convert::receipt_facts(r),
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
        Event::ChatPresence(u) => {
            if let Some(e) = activity_event(u) {
                let _ = tx.send(e);
            }
            return;
        }
        other => convert::app_state_facts(other),
    };
    if facts.is_empty() {
        return;
    }
    canonicalize(client, &mut facts, known).await;
    let n = facts.len();
    match apply_blocking(sink, facts).await {
        Ok(()) => {
            tracing::debug!(fatos = n, "sincronização aplicada");
            let _ = tx.send(DomainEvent::ChatsChanged);
        }
        Err(e) => tracing::error!(erro = %e, "falha ao aplicar sincronização"),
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
    ) -> anyhow::Result<()> {
        let own: Vec<String> = [client.pn(), client.lid()]
            .into_iter()
            .flatten()
            .map(|j| j.to_non_ad_string())
            .collect();
        let mut facts: Vec<SyncFact> = batch
            .iter()
            .flat_map(|m| convert::from_inbound(m, &own))
            .collect();
        canonicalize(&client, &mut facts, HashMap::new()).await;
        apply_blocking(self.sink.clone(), facts)
            .await
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(())
    }
}
