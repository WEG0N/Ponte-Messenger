//! Motor simulado: reproduz um roteiro de eventos sem tocar no WhatsApp (ADR 0009).
//!
//! Serve para testes automatizados e para desenvolver a interface sem conta real. A interface sempre informa
//! quando o motor ativo é o simulado; ele nunca é usado em build de produção sem essa indicação.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use ponte_core_domain::{ConnectionState, DomainEvent, PairingSecret};
use ponte_wa_adapter::{EngineError, WaEngine};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

#[derive(Clone, Debug)]
pub enum Step {
    Emit(DomainEvent),
    Wait(Duration),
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

pub struct SimulatedEngine {
    script: Vec<Step>,
    tx: broadcast::Sender<DomainEvent>,
    state: Arc<Mutex<ConnectionState>>,
    task: Mutex<Option<JoinHandle<()>>>,
}

impl SimulatedEngine {
    pub fn new(script: Vec<Step>) -> Self {
        let (tx, _) = broadcast::channel(256);
        Self {
            script,
            tx,
            state: Arc::new(Mutex::new(ConnectionState::NotLinked)),
            task: Mutex::new(None),
        }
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
        let (script, tx, state) = (self.script.clone(), self.tx.clone(), self.state.clone());
        *task = Some(tokio::spawn(async move {
            for step in script {
                match step {
                    Step::Wait(d) => tokio::time::sleep(d).await,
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
