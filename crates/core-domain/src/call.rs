//! Chamadas (Fase 10, J01–J14): estados de uma chamada em andamento e o registro do histórico (J08).

use serde::{Deserialize, Serialize};

/// Em que pé está uma chamada.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CallPhase {
    /// Recebida, tocando aqui; ou feita, tocando do outro lado.
    Ringing,
    /// Atendida; conectando o áudio.
    Connecting,
    /// Áudio fluindo.
    Live,
    Ended {
        reason: CallEndReason,
    },
}

/// Por que a chamada terminou.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum CallEndReason {
    /// Alguém desligou depois de atender.
    Hangup,
    /// Recusada (por esta conta ou pela outra pessoa).
    Declined,
    /// Ninguém atendeu.
    NoAnswer,
    /// Atendida ou recusada em outro aparelho desta conta.
    Elsewhere,
    /// Falha de rede ou de áudio.
    Failed,
}

impl CallEndReason {
    /// Texto para a interface.
    pub fn label(self) -> &'static str {
        match self {
            Self::Hangup => "Chamada encerrada",
            Self::Declined => "Chamada recusada",
            Self::NoAnswer => "Sem resposta",
            Self::Elsewhere => "Atendida em outro aparelho",
            Self::Failed => "A chamada caiu",
        }
    }
}

/// Resultado da chamada no histórico.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum CallOutcome {
    /// Recebida e não atendida.
    Missed,
    /// Recusada.
    Declined,
    /// Atendida (aqui ou em outro aparelho).
    Answered,
    /// Feita e não atendida.
    NoAnswer,
    /// Não completou (rede, áudio).
    Failed,
}

impl CallOutcome {
    /// Ordem para desempate entre dois registros do mesmo instante: o mais "final" vence.
    pub fn rank(self) -> i32 {
        match self {
            Self::Missed | Self::NoAnswer => 0,
            Self::Failed => 1,
            Self::Declined => 2,
            Self::Answered => 3,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Missed => "missed",
            Self::Declined => "declined",
            Self::Answered => "answered",
            Self::NoAnswer => "no_answer",
            Self::Failed => "failed",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "declined" => Self::Declined,
            "answered" => Self::Answered,
            "no_answer" => Self::NoAnswer,
            "failed" => Self::Failed,
            _ => Self::Missed,
        }
    }
}

/// Registro de uma chamada no histórico. Atualizado ao longo da chamada; o de `at_ms` maior vence.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct CallRecord {
    pub id: String,
    /// A outra pessoa (ou quem ligou, em grupo).
    pub peer: String,
    pub from_me: bool,
    pub video: bool,
    /// Grupo, quando é chamada em grupo.
    pub group: Option<String>,
    pub started_ms: i64,
    /// Duração da conversa (depois de atender), em segundos.
    pub duration_secs: u32,
    pub outcome: CallOutcome,
    pub at_ms: i64,
}

impl std::fmt::Debug for CallRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "CallRecord({:?}, {} s)",
            self.outcome, self.duration_secs
        )
    }
}

/// Resultado no histórico a partir do motivo do fim.
pub fn outcome_for(from_me: bool, answered: bool, reason: CallEndReason) -> CallOutcome {
    match (answered, reason) {
        (true, _) | (_, CallEndReason::Elsewhere) => CallOutcome::Answered,
        (false, CallEndReason::Declined) => CallOutcome::Declined,
        (false, CallEndReason::Failed) => CallOutcome::Failed,
        (false, _) if from_me => CallOutcome::NoAnswer,
        (false, _) => CallOutcome::Missed,
    }
}

/// Motivo do fim informado pelo servidor no `<terminate>` (WA Web: `accepted_elsewhere`/`rejected_elsewhere`
/// = outro aparelho desta conta; `timeout`/ausente = não atendida).
pub fn end_reason(terminate_reason: Option<&str>, answered: bool) -> CallEndReason {
    match terminate_reason {
        Some("accepted_elsewhere" | "rejected_elsewhere") => CallEndReason::Elsewhere,
        _ if answered => CallEndReason::Hangup,
        _ => CallEndReason::NoAnswer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcomes_follow_how_the_call_ended() {
        assert_eq!(
            outcome_for(false, false, CallEndReason::NoAnswer),
            CallOutcome::Missed
        );
        assert_eq!(
            outcome_for(true, false, CallEndReason::NoAnswer),
            CallOutcome::NoAnswer
        );
        assert_eq!(
            outcome_for(false, false, CallEndReason::Declined),
            CallOutcome::Declined
        );
        assert_eq!(
            outcome_for(false, true, CallEndReason::Hangup),
            CallOutcome::Answered
        );
        assert_eq!(
            outcome_for(false, false, CallEndReason::Elsewhere),
            CallOutcome::Answered
        );
        assert_eq!(
            end_reason(Some("accepted_elsewhere"), false),
            CallEndReason::Elsewhere
        );
        assert_eq!(end_reason(Some("timeout"), false), CallEndReason::NoAnswer);
        assert_eq!(end_reason(None, true), CallEndReason::Hangup);
        for o in [
            CallOutcome::Missed,
            CallOutcome::Declined,
            CallOutcome::Answered,
            CallOutcome::NoAnswer,
            CallOutcome::Failed,
        ] {
            assert_eq!(CallOutcome::parse(o.as_str()), o);
        }
    }
}
