//! Camada anti-corrupção do Ponte sobre o motor do WhatsApp (ADR 0001).
//!
//! O restante do núcleo conversa só com [`WaEngine`] e com os tipos de `ponte-core-domain`.
//! Implementações: [`real::WhatsAppRustEngine`] (produção) e `ponte-wa-engine-sim` (testes, ADR 0009).

mod convert;
mod map;
pub mod protocol_db;
pub mod real;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

use async_trait::async_trait;
use ponte_core_domain::chat::{Activity, ChatAction, SyncFact};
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
    #[error("identificador de conversa inválido")]
    InvalidChat,
    #[error("falha ao gravar no banco local: {0}")]
    Sink(String),
    /// Sem conexão agora; tentar de novo depois não conta como tentativa.
    #[error("sem conexão com o WhatsApp")]
    Offline,
    /// O WhatsApp recusou de forma definitiva (repetir não adianta).
    #[error("o WhatsApp recusou: {0}")]
    Rejected(String),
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
    /// Ação sobre uma conversa (fixar, arquivar, silenciar, marcar como lida, apagar, limpar), enviada ao WhatsApp
    /// para sincronizar com o celular e aplicada no banco local pelo [`SyncSink`].
    async fn chat_action(&self, chat: &str, action: ChatAction) -> Result<(), EngineError>;
    /// Gera o id definitivo de uma mensagem nova. Ele é gravado antes do primeiro envio e reaproveitado em cada
    /// nova tentativa, então reenviar nunca duplica (o destinatário descarta ids repetidos).
    async fn new_message_id(&self) -> Result<String, EngineError>;
    /// Envia um texto com o id dado (C01). `Ok` significa que a mensagem saiu para o servidor; a confirmação
    /// chega depois como `SyncFact::Status` pelo [`SyncSink`]. Sem conexão: [`EngineError::Offline`].
    async fn send_text(&self, chat: &str, id: &str, text: &str) -> Result<(), EngineError>;
    /// Confirma a leitura das mensagens recebidas (C13, B05). `sender` é o autor, em grupos.
    async fn mark_read(&self, chat: &str, messages: &[ReadMark]) -> Result<(), EngineError>;
    /// Avisa que esta conta está digitando, gravando ou parou (C14).
    async fn set_activity(&self, chat: &str, activity: Activity) -> Result<(), EngineError>;
}

/// Mensagem recebida a confirmar como lida.
#[derive(Clone, PartialEq, Eq)]
pub struct ReadMark {
    pub id: String,
    pub sender: Option<String>,
}

impl std::fmt::Debug for ReadMark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReadMark(<oculto>)")
    }
}

/// Destino dos fatos de sincronização: grava no `app.db` (implementado pelo app sobre `ponte-sync`).
///
/// Chamado fora do runtime assíncrono (`spawn_blocking`). Para mensagens ao vivo, o motor só confirma o
/// recebimento ao servidor depois que `apply` retorna `Ok` — nenhuma mensagem se perde se o app cair.
pub trait SyncSink: Send + Sync + 'static {
    fn apply(&self, facts: Vec<SyncFact>) -> Result<(), String>;
}

/// Fatos locais correspondentes a uma ação do usuário, com carimbo `at_ms` (agora).
pub fn facts_for_action(chat: &str, action: ChatAction, at_ms: i64) -> Vec<SyncFact> {
    use ponte_core_domain::chat::Mute;
    let chat = chat.to_owned();
    vec![match action {
        ChatAction::Pin { pinned } => SyncFact::Pinned {
            chat,
            pinned,
            at_ms,
        },
        ChatAction::Archive { archived } => SyncFact::Archived {
            chat,
            archived,
            at_ms,
        },
        ChatAction::Mute { until_ms: None } => SyncFact::Muted {
            chat,
            mute: Mute::Forever,
            at_ms,
        },
        ChatAction::Mute { until_ms: Some(0) } => SyncFact::Muted {
            chat,
            mute: Mute::Off,
            at_ms,
        },
        ChatAction::Mute { until_ms: Some(t) } => SyncFact::Muted {
            chat,
            mute: Mute::Until(t),
            at_ms,
        },
        ChatAction::MarkRead { read } => SyncFact::MarkedRead { chat, read, at_ms },
        ChatAction::Delete => SyncFact::ChatDeleted { chat, at_ms },
        ChatAction::Clear => SyncFact::ChatCleared { chat, at_ms },
    }]
}

/// Milissegundos desde a época Unix, agora.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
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
