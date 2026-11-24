//! Camada anti-corrupção do Ponte sobre o motor do WhatsApp (ADR 0001).
//!
//! O restante do núcleo conversa só com [`WaEngine`] e com os tipos de `ponte-core-domain`. A implementação de
//! produção (sobre o whatsapp-rust) entra na Fase 3; nesta fase existem o contrato, o motor simulado
//! (`ponte-wa-engine-sim`, para testes) e o banco de protocolo cifrado que a implementação real vai usar.

pub mod protocol_db;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

use async_trait::async_trait;
use ponte_core_domain::{ConnectionState, DomainEvent};
use tokio::sync::broadcast;

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("o motor já está em execução")]
    AlreadyRunning,
    #[error("o motor não está em execução")]
    NotRunning,
    #[error("falha no armazenamento do protocolo: {0}")]
    Storage(String),
    #[error("chave do banco de protocolo incorreta")]
    WrongKey,
    #[error("falha do motor: {0}")]
    Engine(String),
}

/// Contrato do motor do WhatsApp. Cresce fase a fase (mensagens na Fase 5, mídia na Fase 6, …); cada método
/// novo ganha teste de contrato em [`testing`] e implementação no motor real e no simulado.
#[async_trait]
pub trait WaEngine: Send + Sync + 'static {
    /// Inicia o motor sem bloquear: conecta e, se não houver conta vinculada, inicia a vinculação.
    async fn start(&self) -> Result<(), EngineError>;
    /// Para o motor de forma ordenada (descarrega o que estiver pendente).
    async fn stop(&self) -> Result<(), EngineError>;
    /// Estado atual da conexão.
    fn state(&self) -> ConnectionState;
    /// Assina os eventos do motor. Assinantes lentos perdem eventos antigos (`Lagged`), nunca travam o motor.
    fn subscribe(&self) -> broadcast::Receiver<DomainEvent>;
}
