//! Motor simulado: reproduz um roteiro de eventos sem tocar no WhatsApp (ADR 0009).
//!
//! Serve para testes automatizados e para desenvolver a interface sem conta real. A interface sempre informa
//! quando o motor ativo é o simulado; ele nunca é usado em build de produção sem essa indicação.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use ponte_core_domain::chat::{
    Activity, ChatAction, MessageAction, MessageStatus, Quote, SyncFact,
};
use ponte_core_domain::{ConnectionState, DomainEvent, PairingSecret};
use ponte_wa_adapter::{
    EngineError, MsgRef, ReadMark, SyncSink, WaEngine, fact_for_message_action, facts_for_action,
    now_ms,
};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

#[derive(Clone, Debug)]
pub enum Step {
    Emit(DomainEvent),
    Wait(Duration),
    /// Grava fatos no banco (pelo `SyncSink`) e avisa `ChatsChanged`, como o motor real faz com o histórico.
    Sync(Vec<SyncFact>),
    /// Mensagem fictícia recebida "ao vivo" (grava e emite `NewMessages`, para testar os avisos).
    Incoming {
        chat: String,
        text: String,
    },
}

/// Roteiros prontos.
pub mod scripts {
    use super::*;

    /// Conta já vinculada: conecta.
    pub fn linked() -> Vec<Step> {
        vec![
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::Connecting)),
            Step::Wait(Duration::from_millis(300)),
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::Connected)),
        ]
    }

    /// Sem conta: emite um QR, a vinculação é concluída e conecta.
    pub fn pairing_then_connected() -> Vec<Step> {
        vec![
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::Pairing)),
            Step::Emit(DomainEvent::PairingQr {
                code: PairingSecret::new("SIMULADO-NAO-E-UM-QR-REAL"),
                valid_for_secs: 20,
            }),
            Step::Wait(Duration::from_millis(500)),
            Step::Emit(DomainEvent::PairingSucceeded),
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::Connecting)),
            Step::Wait(Duration::from_millis(200)),
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::Connected)),
        ]
    }

    /// Conectado; depois o celular remove este dispositivo (A05).
    pub fn logged_out_by_phone() -> Vec<Step> {
        let mut s = linked();
        s.extend([
            Step::Wait(Duration::from_millis(500)),
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::LoggedOut)),
        ]);
        s
    }

    /// Conectado e com conversas sintéticas sincronizadas (para desenvolver a interface sem conta real).
    /// Todos os nomes e números são fictícios e o motor simulado é sinalizado na interface.
    pub fn linked_with_chats() -> Vec<Step> {
        let mut s = linked();
        s.push(Step::Sync(synthetic::chats(40)));
        s
    }

    /// Conectado, com conversas sintéticas; depois de 4 s chega uma mensagem fictícia (avisos do Windows).
    pub fn with_incoming() -> Vec<Step> {
        let mut s = linked_with_chats();
        s.extend([
            Step::Wait(Duration::from_secs(4)),
            Step::Incoming {
                chat: "5500900000002@s.whatsapp.net".into(),
                text: "Mensagem de teste chegando agora (motor simulado)".into(),
            },
        ]);
        s
    }

    /// Conecta, cai e reconecta.
    pub fn flaky_network() -> Vec<Step> {
        let mut s = linked();
        s.extend([
            Step::Wait(Duration::from_millis(300)),
            Step::Emit(DomainEvent::ConnectionChanged(
                ConnectionState::Disconnected {
                    retry_in_secs: Some(1),
                },
            )),
            Step::Wait(Duration::from_millis(300)),
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::Connecting)),
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::Connected)),
        ]);
        s
    }
}

/// Dados sintéticos de desenvolvimento (fictícios; números da faixa reservada 5500900000xxx).
pub mod synthetic {
    use ponte_core_domain::chat::{MessageKind, MessageRecord, Mute, SyncFact};

    const NAMES: [&str; 10] = [
        "Ana Teste",
        "Bruno Exemplo",
        "Carla Fictícia",
        "Davi Demo",
        "Elisa Amostra",
        "Fábio Simulado",
        "Gabi Protótipo",
        "Heitor Ensaio",
        "Íris Modelo",
        "João Fictício",
    ];

    pub fn chats(n: usize) -> Vec<SyncFact> {
        let base = 1_764_000_000_000i64;
        let mut out = vec![];
        for i in 0..n {
            let group = i % 7 == 3;
            let chat = if group {
                format!("1203630000000{i:05}@g.us")
            } else {
                format!("5500900000{i:03}@s.whatsapp.net")
            };
            let name = if group {
                Some(format!("Grupo de teste {i}"))
            } else {
                None
            };
            out.push(SyncFact::ChatSeen {
                chat: chat.clone(),
                name,
                at_ms: base + i as i64 * 60_000,
            });
            if !group {
                out.push(SyncFact::ContactName {
                    jid: chat.clone(),
                    full_name: Some(format!("{} {i}", NAMES[i % NAMES.len()])),
                    first_name: None,
                    at_ms: 1,
                });
            }
            for k in 0..4i64 {
                out.push(SyncFact::Message(MessageRecord {
                    quoted: None,
                    chat: chat.clone(),
                    id: format!("SIM{i}-{k}"),
                    sender: None,
                    from_me: k % 2 == 1,
                    ts_ms: base + i as i64 * 60_000 + k * 1_000,
                    kind: if k == 2 && i % 3 == 0 {
                        MessageKind::Image
                    } else {
                        MessageKind::Text
                    },
                    text: Some(format!("Mensagem de teste {k} da conversa {i}")),
                }));
            }
            if i % 5 == 0 {
                out.push(SyncFact::UnreadHint {
                    chat: chat.clone(),
                    count: (i % 4) as u32 + 1,
                    at_ms: base + i as i64 * 60_000 + 10_000,
                });
            }
            if i == 1 || i == 8 {
                out.push(SyncFact::Pinned {
                    chat: chat.clone(),
                    pinned: true,
                    at_ms: base + i as i64,
                });
            }
            if i % 11 == 10 {
                out.push(SyncFact::Archived {
                    chat: chat.clone(),
                    archived: true,
                    at_ms: base + i as i64 * 60_000 + 20_000,
                });
            }
            if i % 9 == 4 {
                out.push(SyncFact::Muted {
                    chat,
                    mute: Mute::Forever,
                    at_ms: base,
                });
            }
        }
        out
    }
}

/// Rede simulada para o envio: falhas de envio e confirmações perdidas, com sorteio determinístico.
#[derive(Clone, Copy, Debug)]
pub struct SimNet {
    /// Fração (0–1) dos envios que falham como queda de rede.
    pub send_failure: f64,
    /// Fração (0–1) das mensagens entregues cujo ACK do servidor se perde.
    pub ack_loss: f64,
    /// Simula os recibos do destinatário (entregue, depois lida).
    pub receipts: bool,
    /// Atraso do ACK.
    pub ack_delay: Duration,
    pub seed: u64,
}

impl Default for SimNet {
    fn default() -> Self {
        Self {
            send_failure: 0.0,
            ack_loss: 0.0,
            receipts: true,
            ack_delay: Duration::from_millis(150),
            seed: 7,
        }
    }
}

/// O que o "destinatário" simulado recebeu: id → quantas vezes chegou. O destinatário real descarta ids
/// repetidos; aqui eles são contados para os testes provarem que não há perdas.
pub type Received = Arc<Mutex<HashMap<String, u32>>>;

pub struct SimulatedEngine {
    script: Vec<Step>,
    sink: Option<Arc<dyn SyncSink>>,
    tx: broadcast::Sender<DomainEvent>,
    state: Arc<Mutex<ConnectionState>>,
    task: Mutex<Option<JoinHandle<()>>>,
    net: SimNet,
    rng: AtomicU64,
    ids: AtomicU64,
    received: Received,
}

impl SimulatedEngine {
    pub fn new(script: Vec<Step>) -> Self {
        let (tx, _) = broadcast::channel(256);
        Self {
            script,
            sink: None,
            tx,
            state: Arc::new(Mutex::new(ConnectionState::NotLinked)),
            task: Mutex::new(None),
            net: SimNet::default(),
            rng: AtomicU64::new(SimNet::default().seed),
            ids: AtomicU64::new(0),
            received: Received::default(),
        }
    }

    /// Configura a rede simulada do envio.
    pub fn with_net(mut self, net: SimNet) -> Self {
        self.rng = AtomicU64::new(net.seed.max(1));
        self.net = net;
        self
    }

    /// Mensagens que chegaram ao destinatário simulado.
    pub fn received(&self) -> Received {
        self.received.clone()
    }

    /// Força o estado da conexão (testes de queda de rede).
    pub fn force_state(&self, s: ConnectionState) {
        Self::set_state(&self.state, s.clone());
        let _ = self.tx.send(DomainEvent::ConnectionChanged(s));
    }

    /// Sorteio uniforme em [0, 1) (xorshift; determinístico pela semente).
    fn roll(&self) -> f64 {
        let mut x = self.rng.load(Ordering::Relaxed);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng.store(x, Ordering::Relaxed);
        (x >> 11) as f64 / (1u64 << 53) as f64
    }

    fn connected(&self) -> Result<(), EngineError> {
        if self.state() == ConnectionState::Connected {
            Ok(())
        } else {
            Err(EngineError::Offline)
        }
    }

    /// Liga o motor ao banco local (para roteiros com `Step::Sync` e para ações de conversa).
    pub fn with_sink(mut self, sink: Arc<dyn SyncSink>) -> Self {
        self.sink = Some(sink);
        self
    }

    fn set_state(state: &Mutex<ConnectionState>, s: ConnectionState) {
        *state.lock().unwrap_or_else(|p| p.into_inner()) = s;
    }
}

#[async_trait]
impl WaEngine for SimulatedEngine {
    async fn start(&self) -> Result<(), EngineError> {
        let mut task = self.task.lock().unwrap_or_else(|p| p.into_inner());
        if task.as_ref().is_some_and(|t| !t.is_finished()) {
            return Err(EngineError::AlreadyRunning);
        }
        let (script, tx, state, sink) = (
            self.script.clone(),
            self.tx.clone(),
            self.state.clone(),
            self.sink.clone(),
        );
        *task = Some(tokio::spawn(async move {
            for step in script {
                match step {
                    Step::Wait(d) => tokio::time::sleep(d).await,
                    Step::Sync(facts) => {
                        if let Some(sink) = sink.clone() {
                            let ok = tokio::task::spawn_blocking(move || sink.apply(facts)).await;
                            if matches!(ok, Ok(Ok(()))) {
                                let _ = tx.send(DomainEvent::ChatsChanged);
                            }
                        }
                    }
                    Step::Incoming { chat, text } => {
                        let id = format!("SIMIN{}", now_ms());
                        let fact = SyncFact::Message(ponte_core_domain::chat::MessageRecord {
                            chat: chat.clone(),
                            id: id.clone(),
                            sender: None,
                            from_me: false,
                            ts_ms: now_ms(),
                            kind: ponte_core_domain::chat::MessageKind::Text,
                            text: Some(text),
                            quoted: None,
                        });
                        if let Some(sink) = sink.clone() {
                            let ok =
                                tokio::task::spawn_blocking(move || sink.apply(vec![fact])).await;
                            if matches!(ok, Ok(Ok(()))) {
                                let _ = tx.send(DomainEvent::ChatsChanged);
                                if let Ok(chat) = ponte_core_domain::Jid::parse(&chat) {
                                    let _ = tx.send(DomainEvent::NewMessages(vec![
                                        ponte_core_domain::NewMessage { chat, id },
                                    ]));
                                }
                            }
                        }
                    }
                    Step::Emit(ev) => {
                        if let DomainEvent::ConnectionChanged(s) = &ev {
                            Self::set_state(&state, s.clone());
                        }
                        let _ = tx.send(ev);
                    }
                }
            }
            // Roteiro terminou: o motor continua "vivo" até stop(), como o real.
            std::future::pending::<()>().await;
        }));
        Ok(())
    }

    async fn stop(&self) -> Result<(), EngineError> {
        let handle = self.task.lock().unwrap_or_else(|p| p.into_inner()).take();
        match handle {
            Some(h) if !h.is_finished() => {
                h.abort();
                let s = ConnectionState::Disconnected {
                    retry_in_secs: None,
                };
                Self::set_state(&self.state, s.clone());
                let _ = self.tx.send(DomainEvent::ConnectionChanged(s));
                Ok(())
            }
            _ => Err(EngineError::NotRunning),
        }
    }

    fn state(&self) -> ConnectionState {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    fn subscribe(&self) -> broadcast::Receiver<DomainEvent> {
        self.tx.subscribe()
    }

    async fn request_pair_code(&self, phone: &str) -> Result<PairingSecret, EngineError> {
        ponte_wa_adapter::normalize_phone(phone)?;
        if !matches!(
            self.state(),
            ConnectionState::Pairing | ConnectionState::NotLinked
        ) {
            return Err(EngineError::AlreadyLinked);
        }
        let code = PairingSecret::new("SIMU-LADO");
        let _ = self.tx.send(DomainEvent::PairingCode {
            code: code.clone(),
            valid_for_secs: 180,
        });
        Ok(code)
    }

    async fn chat_action(&self, chat: &str, action: ChatAction) -> Result<(), EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        if self.state() != ConnectionState::Connected {
            return Err(EngineError::NotRunning);
        }
        let sink = self
            .sink
            .clone()
            .ok_or_else(|| EngineError::Sink("sem banco local".into()))?;
        let facts = facts_for_action(chat, action, now_ms());
        tokio::task::spawn_blocking(move || sink.apply(facts))
            .await
            .map_err(|e| EngineError::Sink(e.to_string()))?
            .map_err(EngineError::Sink)?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(())
    }

    async fn new_message_id(&self) -> Result<String, EngineError> {
        let n = self.ids.fetch_add(1, Ordering::Relaxed);
        Ok(format!("SIM{:012X}{n:06X}", now_ms()))
    }

    async fn send_text(
        &self,
        chat: &str,
        id: &str,
        _text: &str,
        _quote: Option<&Quote>,
    ) -> Result<(), EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        self.connected()?;
        if self.roll() < self.net.send_failure {
            return Err(EngineError::Engine("queda de rede simulada".into()));
        }
        *self
            .received
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry(id.to_owned())
            .or_default() += 1;
        if self.roll() < self.net.ack_loss {
            return Ok(()); // chegou, mas o ACK se perdeu: a fila reenvia com o mesmo id
        }
        let Some(sink) = self.sink.clone() else {
            return Ok(());
        };
        let (tx, net, chat, id) = (self.tx.clone(), self.net, chat.to_owned(), id.to_owned());
        tokio::spawn(async move {
            let mut steps = vec![MessageStatus::Sent];
            if net.receipts {
                steps.extend([MessageStatus::Delivered, MessageStatus::Read]);
            }
            for status in steps {
                tokio::time::sleep(net.ack_delay).await;
                let fact = SyncFact::Status {
                    chat: chat.clone(),
                    id: id.clone(),
                    status,
                };
                let sink = sink.clone();
                if matches!(
                    tokio::task::spawn_blocking(move || sink.apply(vec![fact])).await,
                    Ok(Ok(()))
                ) {
                    let _ = tx.send(DomainEvent::ChatsChanged);
                }
            }
        });
        Ok(())
    }

    async fn message_action(
        &self,
        chat: &str,
        target: &MsgRef,
        action: &MessageAction,
    ) -> Result<(), EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        self.connected()?;
        let sink = self
            .sink
            .clone()
            .ok_or_else(|| EngineError::Sink("sem banco local".into()))?;
        let fact = fact_for_message_action(chat, target, action, now_ms());
        tokio::task::spawn_blocking(move || sink.apply(vec![fact]))
            .await
            .map_err(|e| EngineError::Sink(e.to_string()))?
            .map_err(EngineError::Sink)?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(())
    }

    /// Simulado: não sobe nada; devolve uma descrição fictícia com o tamanho do arquivo.
    async fn upload_media(
        &self,
        kind: ponte_core_domain::chat::MessageKind,
        source: ponte_security::media_file::EncFile,
        _scratch: &std::path::Path,
    ) -> Result<ponte_core_domain::chat::MediaRef, EngineError> {
        self.connected()?;
        let len = source
            .len()
            .map_err(|e| EngineError::Storage(e.to_string()))?;
        Ok(ponte_core_domain::chat::MediaRef {
            kind,
            direct_path: format!("/simulado/{}", now_ms()),
            media_key: vec![7; 32],
            file_enc_sha256: vec![8; 32],
            file_sha256: vec![9; 32],
            file_length: len,
            mimetype: None,
            file_name: None,
            width: None,
            height: None,
            duration_secs: None,
            thumbnail: None,
            waveform: None,
            url: None,
            sidecar: None,
            key_timestamp: None,
        })
    }

    /// Simulado: segue o mesmo caminho do texto (ACK e recibos simulados).
    async fn send_media(
        &self,
        chat: &str,
        id: &str,
        _media: &ponte_core_domain::chat::MediaRef,
        caption: Option<&str>,
        quote: Option<&Quote>,
    ) -> Result<(), EngineError> {
        self.send_text(chat, id, caption.unwrap_or(""), quote).await
    }

    async fn send_forward(
        &self,
        chat: &str,
        id: &str,
        text: Option<&str>,
        _media: Option<&ponte_core_domain::chat::MediaRef>,
    ) -> Result<(), EngineError> {
        self.send_text(chat, id, text.unwrap_or(""), None).await
    }

    async fn download_media(
        &self,
        _media: &ponte_core_domain::chat::MediaRef,
        _dest: ponte_security::media_file::EncFile,
    ) -> Result<ponte_security::media_file::EncFile, EngineError> {
        Err(EngineError::Rejected(
            "o motor simulado não tem arquivos de mídia".into(),
        ))
    }

    async fn set_presence(&self, _available: bool) -> Result<(), EngineError> {
        self.connected()
    }

    /// Simulado: ninguém tem foto (as iniciais aparecem no lugar).
    async fn profile_picture(&self, _jid: &str) -> Result<Option<Vec<u8>>, EngineError> {
        self.connected()?;
        Ok(None)
    }

    /// Simulado: números terminados em 0000 "não têm WhatsApp"; os demais têm.
    async fn check_number(&self, phone: &str) -> Result<Option<String>, EngineError> {
        let phone = ponte_wa_adapter::normalize_phone(phone)?;
        self.connected()?;
        Ok((!phone.ends_with("0000")).then(|| format!("{phone}@s.whatsapp.net")))
    }

    async fn mark_read(&self, chat: &str, _messages: &[ReadMark]) -> Result<(), EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        self.connected()
    }

    async fn set_activity(&self, chat: &str, _activity: Activity) -> Result<(), EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        self.connected()
    }

    async fn logout(&self) -> Result<(), EngineError> {
        let handle = self.task.lock().unwrap_or_else(|p| p.into_inner()).take();
        match handle {
            Some(h) if !h.is_finished() => {
                h.abort();
                Self::set_state(&self.state, ConnectionState::LoggedOut);
                let _ = self
                    .tx
                    .send(DomainEvent::ConnectionChanged(ConnectionState::LoggedOut));
                Ok(())
            }
            _ => Err(EngineError::NotRunning),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ponte_wa_adapter::testing::{
        lifecycle_contract, logout_contract, pair_code_contract, wait_for,
    };

    #[tokio::test]
    async fn passes_lifecycle_contract() {
        lifecycle_contract(&SimulatedEngine::new(scripts::linked())).await;
    }

    #[tokio::test]
    async fn passes_pair_code_contract() {
        let mut script = scripts::pairing_then_connected();
        script.truncate(2); // fica em vinculação: QR emitido, ninguém lê
        pair_code_contract(&SimulatedEngine::new(script)).await;
    }

    struct MemSink(Mutex<Vec<SyncFact>>);
    impl SyncSink for MemSink {
        fn apply(&self, facts: Vec<SyncFact>) -> Result<(), String> {
            self.0.lock().unwrap().extend(facts);
            Ok(())
        }
    }

    #[tokio::test]
    async fn chat_action_is_applied_locally_and_announced() {
        let sink = Arc::new(MemSink(Mutex::new(vec![])));
        let e = SimulatedEngine::new(scripts::linked_with_chats()).with_sink(sink.clone());
        let mut rx = e.subscribe();
        e.start().await.unwrap();
        wait_for(&e, &mut rx, Duration::from_secs(5), |ev| {
            *ev == DomainEvent::ChatsChanged
        })
        .await
        .expect("sync inicial");
        assert!(
            sink.0.lock().unwrap().len() > 100,
            "roteiro sintético não gravou conversas"
        );
        let chat = "5500900000001@s.whatsapp.net";
        e.chat_action(chat, ChatAction::Pin { pinned: true })
            .await
            .unwrap();
        assert!(
            sink.0
                .lock()
                .unwrap()
                .iter()
                .any(|f| matches!(f, SyncFact::Pinned { chat: c, pinned: true, .. } if c == chat))
        );
        assert!(matches!(
            e.chat_action("sem-arroba", ChatAction::Delete).await,
            Err(EngineError::InvalidChat)
        ));
        e.stop().await.unwrap();
    }

    #[tokio::test]
    async fn passes_logout_contract() {
        logout_contract(&SimulatedEngine::new(scripts::linked())).await;
    }

    #[tokio::test]
    async fn pairing_script_reaches_connected() {
        let e = SimulatedEngine::new(scripts::pairing_then_connected());
        let mut rx = e.subscribe();
        e.start().await.unwrap();
        let qr = wait_for(&e, &mut rx, Duration::from_secs(5), |ev| {
            matches!(ev, DomainEvent::PairingQr { .. })
        })
        .await;
        assert!(qr.is_some());
        let ok = wait_for(&e, &mut rx, Duration::from_secs(5), |ev| {
            *ev == DomainEvent::ConnectionChanged(ConnectionState::Connected)
        })
        .await;
        assert!(ok.is_some());
        assert_eq!(e.state(), ConnectionState::Connected);
        e.stop().await.unwrap();
    }

    #[tokio::test]
    async fn flaky_script_reconnects() {
        let e = SimulatedEngine::new(scripts::flaky_network());
        let mut rx = e.subscribe();
        e.start().await.unwrap();
        let mut seen = vec![];
        while let Some(DomainEvent::ConnectionChanged(s)) =
            wait_for(&e, &mut rx, Duration::from_secs(3), |ev| {
                matches!(ev, DomainEvent::ConnectionChanged(_))
            })
            .await
        {
            seen.push(s);
            if seen.len() == 5 {
                break;
            }
        }
        assert_eq!(seen.last(), Some(&ConnectionState::Connected), "{seen:?}");
        assert!(
            seen.iter()
                .any(|s| matches!(s, ConnectionState::Disconnected { .. })),
            "{seen:?}"
        );
        e.stop().await.unwrap();
    }
}
