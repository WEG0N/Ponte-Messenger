//! Motor de produção sobre o whatsapp-rust (ADR 0001): vinculação, sessão persistente cifrada e reconexão.
//!
//! - A sessão fica em `protocol.db`, cifrado com a chave mestra (ADR 0003).
//! - A reconexão automática é da biblioteca; este motor só traduz os eventos.
//! - No celular, este computador aparece como "Ponte" em "Dispositivos conectados" (identidade própria, ADR 0007).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ponte_core_domain::chat::{ChatAction, SyncFact};
use ponte_core_domain::{ConnectionState, DomainEvent, PairingSecret};
use ponte_security::MasterKey;
use tokio::sync::broadcast;
use wacore::store::DevicePropsOverride;
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::{Bot, BotHandle, Client, Event, InboundMessage, Jid};
use whatsapp_rust::types::durability_hook::InboundDurabilityHook;

use crate::{
    EngineError, SyncSink, WaEngine, convert, facts_for_action, map, normalize_phone, now_ms,
    protocol_db,
};

/// Nome do dispositivo mostrado no celular.
pub const DEVICE_NAME: &str = "Ponte";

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
        }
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
        let durability = Arc::new(Durability {
            sink: self.sink.clone(),
            tx: self.tx.clone(),
        });
        let bot = Bot::builder()
            .with_backend(store)
            .with_device_props(DevicePropsOverride::new().with_os(DEVICE_NAME))
            .with_inbound_durability_hook_arc(durability)
            .on_event(move |ev, _client| {
                let m = map::map(&ev);
                if let Some(s) = m.state {
                    Self::set(&state, &tx, s);
                }
                if let Some(e) = m.event {
                    let _ = tx.send(e);
                }
                let (sink, tx) = (sink.clone(), tx.clone());
                async move { on_sync_event(&ev, sink, tx).await }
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
        let client = self
            .running
            .lock()
            .await
            .as_ref()
            .map(|r| r.client.clone())
            .ok_or(EngineError::NotRunning)?;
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

/// Histórico e app-state: aplicados assim que chegam; a interface é avisada com `ChatsChanged`.
async fn on_sync_event(ev: &Event, sink: Arc<dyn SyncSink>, tx: broadcast::Sender<DomainEvent>) {
    let facts = match ev {
        Event::HistorySync(h) => {
            if let Some(p) = h.progress() {
                let _ = tx.send(DomainEvent::HistorySyncProgress { percent: p });
            }
            let h = (**h).clone();
            match tokio::task::spawn_blocking(move || h.get().map(convert::history_facts)).await {
                Ok(Some(f)) => f,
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
        other => convert::app_state_facts(other),
    };
    if facts.is_empty() {
        return;
    }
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
        _client: Arc<Client>,
        batch: &[InboundMessage],
    ) -> anyhow::Result<()> {
        let facts: Vec<SyncFact> = batch.iter().flat_map(convert::from_inbound).collect();
        apply_blocking(self.sink.clone(), facts)
            .await
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(())
    }
}
