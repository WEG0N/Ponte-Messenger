//! Motor de produção sobre o whatsapp-rust (ADR 0001): vinculação, sessão persistente cifrada e reconexão.
//!
//! - A sessão fica em `protocol.db`, cifrado com a chave mestra (ADR 0003).
//! - A reconexão automática é da biblioteca; este motor só traduz os eventos.
//! - No celular, este computador aparece como "Ponte" em "Dispositivos conectados" (identidade própria, ADR 0007).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ponte_core_domain::{ConnectionState, DomainEvent, PairingSecret};
use ponte_security::MasterKey;
use tokio::sync::broadcast;
use wacore::store::DevicePropsOverride;
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::{Bot, BotHandle, Client};

use crate::{EngineError, WaEngine, map, normalize_phone, protocol_db};

/// Nome do dispositivo mostrado no celular.
pub const DEVICE_NAME: &str = "Ponte";

struct Running {
    handle: BotHandle,
    client: Arc<Client>,
}

pub struct WhatsAppRustEngine {
    protocol_db: PathBuf,
    key: Arc<MasterKey>,
    tx: broadcast::Sender<DomainEvent>,
    state: Arc<Mutex<ConnectionState>>,
    running: tokio::sync::Mutex<Option<Running>>,
}

impl WhatsAppRustEngine {
    pub fn new(protocol_db: PathBuf, key: Arc<MasterKey>) -> Self {
        let (tx, _) = broadcast::channel(256);
        Self {
            protocol_db,
            key,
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
        let bot = Bot::builder()
            .with_backend(store)
            .with_device_props(DevicePropsOverride::new().with_os(DEVICE_NAME))
            .on_event(move |ev, _client| {
                let m = map::map(&ev);
                if let Some(s) = m.state {
                    Self::set(&state, &tx, s);
                }
                if let Some(e) = m.event {
                    let _ = tx.send(e);
                }
                async {}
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
