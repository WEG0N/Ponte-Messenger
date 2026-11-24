//! Camada anti-corrupção do Ponte sobre o motor do WhatsApp (ADR 0001).
//!
//! O restante do núcleo conversa só com [`WaEngine`] e com os tipos de `ponte-core-domain`.
//! Implementações: [`real::WhatsAppRustEngine`] (produção) e `ponte-wa-engine-sim` (testes, ADR 0009).

mod map;
pub mod protocol_db;
pub mod real;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

use async_trait::async_trait;
use ponte_core_domain::{ConnectionState, DomainEvent, PairingSecret};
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
    #[error("número de telefone inválido: use só dígitos, com DDI (ex.: 5511999990000)")]
    InvalidPhone,
    #[error("já existe uma conta vinculada")]
    AlreadyLinked,
    #[error("falha do motor: {0}")]
    Engine(String),
}

/// Contrato do motor do WhatsApp. Cresce fase a fase (mensagens na Fase 5, mídia na Fase 6, …); cada método
/// novo ganha teste de contrato em [`testing`] e implementação no motor real e no simulado.
#[async_trait]
pub trait WaEngine: Send + Sync + 'static {
    /// Inicia o motor sem bloquear: conecta e, se não houver conta vinculada, inicia a vinculação por QR.
    async fn start(&self) -> Result<(), EngineError>;
    /// Para o motor de forma ordenada (descarrega o que estiver pendente).
    async fn stop(&self) -> Result<(), EngineError>;
    /// Estado atual da conexão.
    fn state(&self) -> ConnectionState;
    /// Assina os eventos do motor. Assinantes lentos perdem eventos antigos (`Lagged`), nunca travam o motor.
    fn subscribe(&self) -> broadcast::Receiver<DomainEvent>;
    /// Vinculação por número (A02): pede o código de 8 caracteres que o usuário digita no celular.
    /// `phone` só com dígitos, com DDI. Só é válido durante a vinculação.
    async fn request_pair_code(&self, phone: &str) -> Result<PairingSecret, EngineError>;
    /// Desvincula este computador da conta (remove o dispositivo no servidor) e para o motor.
    /// Depois disso o motor emite `ConnectionChanged(LoggedOut)`; apagar os dados locais é tarefa de quem o usa.
    async fn logout(&self) -> Result<(), EngineError>;
}

/// Normaliza e valida o número para vinculação por código: só dígitos, 10 a 15 (E.164 sem "+").
pub fn normalize_phone(raw: &str) -> Result<String, EngineError> {
    let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
    let only_allowed = raw
        .chars()
        .all(|c| c.is_ascii_digit() || " +-().".contains(c));
    if only_allowed && (10..=15).contains(&digits.len()) {
        Ok(digits)
    } else {
        Err(EngineError::InvalidPhone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phone_normalization() {
        assert_eq!(
            normalize_phone("+55 (11) 99999-0000").unwrap(),
            "5511999990000"
        );
        assert!(matches!(
            normalize_phone("123"),
            Err(EngineError::InvalidPhone)
        ));
        assert!(matches!(
            normalize_phone("55119999abc0000"),
            Err(EngineError::InvalidPhone)
        ));
        assert!(matches!(
            normalize_phone("1234567890123456"),
            Err(EngineError::InvalidPhone)
        ));
    }
}
