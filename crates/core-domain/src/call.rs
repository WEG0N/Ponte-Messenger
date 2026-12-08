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

/// Uma chamada do histórico do celular (J08), sincronizado pelo app-state. `result` é o nome do resultado no
/// registro (`CONNECTED`, `MISSED`…); `start` vem em segundos ou milissegundos, conforme quem escreveu. Chamadas
/// futuras, em andamento ou inválidas não entram.
#[allow(clippy::too_many_arguments)]
pub fn from_phone_log(
    id: &str,
    peer: &str,
    from_me: bool,
    video: bool,
    group: Option<&str>,
    start: i64,
    duration_secs: i64,
    result: &str,
) -> Option<CallRecord> {
    if id.is_empty() || peer.is_empty() || start <= 0 {
        return None;
    }
    let outcome = match result {
        "CONNECTED" | "ACCEPTEDELSEWHERE" => CallOutcome::Answered,
        "REJECTED" => CallOutcome::Declined,
        "MISSED" | "CANCELLED" if from_me => CallOutcome::NoAnswer,
        "MISSED" | "CANCELLED" => CallOutcome::Missed,
        "FAILED" | "UNAVAILABLE" | "ABANDONED" => CallOutcome::Failed,
        _ => return None,
    };
    // Abaixo de ~1973 em milissegundos: são segundos.
    let started_ms = if start < 100_000_000_000 {
        start * 1000
    } else {
        start
    };
    let duration_secs = u32::try_from(duration_secs.max(0)).unwrap_or(u32::MAX);
    Some(CallRecord {
        id: id.to_owned(),
        peer: peer.to_owned(),
        from_me,
        video,
        group: group.map(str::to_owned),
        started_ms,
        duration_secs: if outcome == CallOutcome::Answered {
            duration_secs
        } else {
            0
        },
        outcome,
        // O fim da chamada: um registro local mais recente (desta mesma chamada) continua valendo.
        at_ms: started_ms + i64::from(duration_secs) * 1000,
    })
}

/// Link de chamada (J07): `https://call.whatsapp.com/<audio|video>/<token>` ou só o token (de áudio).
/// Devolve (é vídeo, token). Tokens só com letras, números, `-` e `_`, até 64 caracteres.
pub fn parse_call_link(s: &str) -> Option<(bool, String)> {
    let s = s.trim();
    let ok = |t: &str| {
        !t.is_empty()
            && t.len() <= 64
            && t.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    if let Some(rest) = s.strip_prefix("https://call.whatsapp.com/") {
        let path = rest.split(['?', '#']).next().unwrap_or("");
        let (media, token) = path.trim_end_matches('/').split_once('/')?;
        let video = match media {
            "video" => true,
            "voice" | "audio" => false,
            _ => return None,
        };
        return ok(token).then(|| (video, token.to_owned()));
    }
    ok(s).then(|| (false, s.to_owned()))
}

/// O endereço do link de chamada, no formato que o app do celular abre (`/voice/` ou `/video/`). O protocolo
/// chama a mídia de voz de "audio", mas um endereço com `/audio/` não abre a chamada no celular.
pub fn call_link_url(video: bool, token: &str) -> String {
    format!(
        "https://call.whatsapp.com/{}/{token}",
        if video { "video" } else { "voice" }
    )
}

/// Reações que a interface oferece numa chamada em grupo (J10).
pub const CALL_REACTIONS: [&str; 6] = ["👍", "❤️", "😂", "😮", "👏", "🙏"];

#[cfg(test)]
mod tests {
    #[test]
    fn maps_phone_call_log() {
        use super::{CallOutcome, from_phone_log};
        let r = from_phone_log(
            "C1",
            "5511900000001@s.whatsapp.net",
            false,
            true,
            None,
            1_700_000_000,
            65,
            "CONNECTED",
        )
        .unwrap();
        assert_eq!(
            (r.outcome, r.duration_secs, r.started_ms),
            (CallOutcome::Answered, 65, 1_700_000_000_000)
        );
        assert!(r.video);
        let r = from_phone_log(
            "C2",
            "x@s.whatsapp.net",
            false,
            false,
            None,
            1_700_000_000_123,
            9,
            "MISSED",
        )
        .unwrap();
        assert_eq!(
            (r.outcome, r.duration_secs, r.started_ms),
            (CallOutcome::Missed, 0, 1_700_000_000_123)
        );
        let mine = |res| {
            from_phone_log(
                "C3",
                "x@s.whatsapp.net",
                true,
                false,
                Some("1-2@g.us"),
                1,
                0,
                res,
            )
            .map(|r| r.outcome)
        };
        assert_eq!(mine("MISSED"), Some(CallOutcome::NoAnswer));
        assert_eq!(mine("CANCELLED"), Some(CallOutcome::NoAnswer));
        assert_eq!(mine("REJECTED"), Some(CallOutcome::Declined));
        assert_eq!(mine("ABANDONED"), Some(CallOutcome::Failed));
        assert_eq!(mine("ACCEPTEDELSEWHERE"), Some(CallOutcome::Answered));
        for skip in ["UPCOMING", "ONGOING", "INVALID", "?"] {
            assert_eq!(mine(skip), None, "{skip}");
        }
        assert!(from_phone_log("", "x", false, false, None, 1, 0, "MISSED").is_none());
        assert!(from_phone_log("C", "x", false, false, None, 0, 0, "MISSED").is_none());
        assert_eq!(
            from_phone_log("C", "x", false, false, None, 1, -5, "CONNECTED")
                .unwrap()
                .duration_secs,
            0
        );
    }

    #[test]
    fn parses_call_links() {
        use super::{call_link_url, parse_call_link};
        assert_eq!(
            parse_call_link("https://call.whatsapp.com/video/AbC-12_x"),
            Some((true, "AbC-12_x".into()))
        );
        assert_eq!(
            parse_call_link(" https://call.whatsapp.com/audio/tok?x=1 "),
            Some((false, "tok".into()))
        );
        assert_eq!(parse_call_link("tok123"), Some((false, "tok123".into())));
        assert_eq!(parse_call_link("https://call.whatsapp.com/foo/tok"), None);
        assert_eq!(parse_call_link("https://evil.example/video/tok"), None);
        assert_eq!(parse_call_link("https://call.whatsapp.com/video/"), None);
        assert_eq!(parse_call_link("tok/../x"), None);
        assert_eq!(parse_call_link(""), None);
        assert_eq!(parse_call_link(&"a".repeat(65)), None);
        let url = call_link_url(true, "AbC");
        assert_eq!(parse_call_link(&url), Some((true, "AbC".into())));
        let url = call_link_url(false, "AbC");
        assert_eq!(url, "https://call.whatsapp.com/voice/AbC");
        assert_eq!(parse_call_link(&url), Some((false, "AbC".into())));
    }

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

/// Qualidade da conexão de uma chamada (0.1.14), medida pelo que se perdeu do que chegou.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum CallQuality {
    Good,
    Unstable,
    Poor,
}

/// O que chegou numa janela de medição (diferença entre duas leituras dos contadores).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QualityWindow {
    /// Quadros de áudio decodificados normalmente.
    pub audio_decoded: u32,
    /// Quadros de áudio perdidos e reconstruídos ("mascarados").
    pub audio_concealed: u32,
    pub video_received: u32,
    pub video_lost: u32,
}

/// Classifica a janela; `None` quando chegou pouco para dizer (início, ou sem áudio nem vídeo).
pub fn quality_of(w: QualityWindow) -> Option<CallQuality> {
    let ratio = |bad: u32, good: u32| -> Option<f64> {
        let total = u64::from(bad) + u64::from(good);
        (total >= 10).then(|| bad as f64 / total as f64)
    };
    let audio = ratio(w.audio_concealed, w.audio_decoded);
    let video =
        ratio(w.video_lost, w.video_received).filter(|_| w.video_received + w.video_lost >= 20);
    let worst = match (audio, video) {
        (None, None) => return None,
        (a, v) => a.unwrap_or(0.0).max(v.unwrap_or(0.0)),
    };
    Some(if worst >= 0.10 {
        CallQuality::Poor
    } else if worst >= 0.03 {
        CallQuality::Unstable
    } else {
        CallQuality::Good
    })
}

#[cfg(test)]
mod quality_tests {
    use super::*;

    #[test]
    fn quality_follows_what_was_lost() {
        let w = |audio_decoded, audio_concealed, video_received, video_lost| QualityWindow {
            audio_decoded,
            audio_concealed,
            video_received,
            video_lost,
        };
        assert_eq!(quality_of(w(0, 0, 0, 0)), None);
        assert_eq!(quality_of(w(5, 1, 0, 0)), None);
        assert_eq!(quality_of(w(33, 0, 0, 0)), Some(CallQuality::Good));
        assert_eq!(quality_of(w(32, 2, 0, 0)), Some(CallQuality::Unstable));
        assert_eq!(quality_of(w(28, 6, 0, 0)), Some(CallQuality::Poor));
        // O vídeo perdendo muito piora a nota mesmo com o áudio bom.
        assert_eq!(quality_of(w(33, 0, 80, 20)), Some(CallQuality::Poor));
        // Pouco vídeo não conta.
        assert_eq!(quality_of(w(33, 0, 5, 5)), Some(CallQuality::Good));
    }
}
