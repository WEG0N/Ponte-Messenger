//! Tipos de domínio do Ponte.
//!
//! Este crate não faz IO e não conhece a biblioteca do WhatsApp: o `wa-adapter` traduz os tipos dela para estes
//! (camada anti-corrupção, ADR 0001). A interface recebe estes tipos via IPC.

pub mod call;
pub mod card;
pub mod channel;
pub mod chat;
pub mod group;
pub mod lang;
pub mod privacy;
pub mod status;

use std::fmt;

use serde::{Deserialize, Serialize};

/// Identificador de conta, contato, grupo ou canal no formato `usuário@servidor`.
///
/// `Display` e `Debug` **não** mostram o valor: identificadores são dados pessoais e não podem vazar em logs.
/// Para logar, use `ponte_telemetry::masked`.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Jid(String);

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum JidError {
    #[error("identificador vazio")]
    Empty,
    #[error("identificador sem '@servidor'")]
    MissingServer,
}

impl Jid {
    pub fn parse(raw: &str) -> Result<Self, JidError> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err(JidError::Empty);
        }
        match raw.split_once('@') {
            Some((user, server)) if !server.is_empty() && !user.is_empty() => {
                Ok(Self(raw.to_owned()))
            }
            _ => Err(JidError::MissingServer),
        }
    }

    /// Valor completo, para uso **interno** (protocolo e banco). Nunca passe isto para logs.
    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn server(&self) -> &str {
        self.0.split_once('@').map(|(_, s)| s).unwrap_or("")
    }
}

impl fmt::Debug for Jid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Jid(<oculto>@{})", self.server())
    }
}

/// Estado da conexão do núcleo com o WhatsApp, como a interface o mostra.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConnectionState {
    /// Nenhuma conta vinculada neste computador.
    NotLinked,
    /// Vinculação em andamento: aguardando leitura do QR ou digitação do código.
    Pairing,
    Connecting,
    Connected,
    /// Sem conexão; o núcleo tenta de novo sozinho.
    Disconnected {
        retry_in_secs: Option<u32>,
    },
    /// Desvinculado (pelo celular ou pelo próprio app): os dados locais são apagados.
    LoggedOut,
    /// A sessão foi aberta em outro lugar com as mesmas credenciais; este app parou de reconectar (A06).
    Replaced,
    /// O WhatsApp recusou esta versão do cliente; é preciso atualizar o Ponte (A07).
    ClientOutdated,
    /// Restrição temporária da conta imposta pelo WhatsApp (A07).
    TemporarilyBanned {
        retry_in_secs: Option<u32>,
    },
}

/// Eventos que o motor emite para o restante do núcleo. Sem dados pessoais em `Debug`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DomainEvent {
    ConnectionChanged(ConnectionState),
    /// Conteúdo do QR de vinculação e validade em segundos.
    PairingQr {
        code: PairingSecret,
        valid_for_secs: u32,
    },
    /// Código de 8 caracteres para vincular por número.
    PairingCode {
        code: PairingSecret,
        valid_for_secs: u32,
    },
    PairingSucceeded,
    /// Os QRs de vinculação se esgotaram sem leitura; a vinculação precisa ser reiniciada.
    PairingQrExhausted,
    /// O pedido de código por número falhou; `retry_in_secs` quando o servidor pediu para esperar.
    PairingCodeFailed {
        retry_in_secs: Option<u32>,
    },
    /// Conversas foram alteradas no banco local (sincronização ou ação). Aviso para a interface recarregar;
    /// os dados em si nunca passam por este canal, que pode perder eventos.
    ChatsChanged,
    /// Progresso da sincronização inicial do histórico (0–100), quando o servidor informa.
    HistorySyncProgress {
        percent: u32,
    },
    /// Mensagens recebidas agora (ao vivo, não do histórico): base dos avisos do Windows (Fase 7).
    NewMessages(Vec<NewMessage>),
    /// Alguém está digitando ou gravando numa conversa (C14). `sender` em grupos.
    Activity {
        chat: Jid,
        sender: Option<Jid>,
        activity: chat::Activity,
    },
    /// Chamada recebida (J01): toca até atender, recusar ou quem ligou desistir.
    IncomingCall {
        call_id: String,
        from: Jid,
        video: bool,
        /// Chamada em grupo: o grupo (J04).
        group: Option<Jid>,
    },
    /// O estado de uma chamada mudou.
    CallState {
        call_id: String,
        phase: call::CallPhase,
    },
    /// Reação numa chamada em grupo (J10); `emoji` vazio tira a reação anterior.
    CallReaction {
        call_id: String,
        participant: Jid,
        emoji: Option<String>,
    },
    /// Quem está falando na chamada em grupo agora (`None`: ninguém).
    CallSpeaker {
        call_id: String,
        participant: Option<Jid>,
    },
    /// A qualidade da conexão da chamada mudou (0.1.14).
    CallQuality {
        call_id: String,
        level: call::CallQuality,
    },
    /// Mão levantada ou abaixada numa chamada em grupo (J10).
    CallHand {
        call_id: String,
        participant: Jid,
        raised: bool,
    },
    /// Alguém começou ou parou de compartilhar a tela (J06).
    CallScreenShare {
        call_id: String,
        participant: Jid,
        sharing: bool,
    },
    /// Preferência da conta mudou em outro aparelho (K07, K08): chave de [`privacy::setting`] e valor.
    AccountSetting {
        key: String,
        value: String,
    },
    /// Sala de espera de uma chamada por link (J07): quem pede para entrar; `admin` = este aparelho aprova.
    CallWaitingRoom {
        call_id: String,
        admin: bool,
        approval: bool,
        waiting: Vec<Jid>,
    },
    /// Quem está na chamada em grupo (J04): participante e estado ("connected", "ringing"…).
    CallParticipants {
        call_id: String,
        participants: Vec<(Jid, String)>,
    },
    /// O vídeo do outro lado mudou (J03): ligado/desligado, ou pedindo para ligar o vídeo numa chamada de voz.
    CallVideo {
        call_id: String,
        peer_video: bool,
        upgrade_request: bool,
    },
}

/// Mensagem recebida ao vivo (conversa e id). `Debug` não mostra a conversa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewMessage {
    pub chat: Jid,
    pub id: String,
}

/// Segredo de vinculação (QR ou código). `Debug` não mostra o valor.
#[derive(Clone, PartialEq, Eq)]
pub struct PairingSecret(String);

impl PairingSecret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for PairingSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairingSecret(<oculto>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jid_parse_and_server() {
        let j = Jid::parse(" 5511999990000@s.whatsapp.net ").unwrap();
        assert_eq!(j.server(), "s.whatsapp.net");
        assert_eq!(j.expose(), "5511999990000@s.whatsapp.net");
        assert_eq!(Jid::parse(""), Err(JidError::Empty));
        assert_eq!(Jid::parse("5511"), Err(JidError::MissingServer));
        assert_eq!(Jid::parse("@g.us"), Err(JidError::MissingServer));
    }

    #[test]
    fn debug_never_shows_personal_data() {
        let j = Jid::parse("5511999990000@s.whatsapp.net").unwrap();
        let s = format!("{j:?}");
        assert!(!s.contains("5511999990000"), "{s}");
        let p = PairingSecret::new("2@abcDEF,xyz");
        assert!(!format!("{p:?}").contains("abcDEF"));
        let e = DomainEvent::PairingQr {
            code: p,
            valid_for_secs: 60,
        };
        assert!(!format!("{e:?}").contains("abcDEF"));
    }

    #[test]
    fn connection_state_serializes_for_ipc() {
        let v = serde_json::to_string(&ConnectionState::Disconnected {
            retry_in_secs: Some(5),
        })
        .unwrap();
        assert_eq!(v, r#"{"kind":"disconnected","retry_in_secs":5}"#);
        assert_eq!(
            serde_json::to_string(&ConnectionState::NotLinked).unwrap(),
            r#"{"kind":"not_linked"}"#
        );
    }
}
