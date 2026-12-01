//! Limites de ritmo contra comportamento de robô (reduz o risco de restrição da conta pelo WhatsApp).
//!
//! Ficam no núcleo, não na interface: nenhuma tela consegue disparar consultas em excesso. Os valores seguem o uso
//! normal de uma pessoa (e o app oficial, quando há referência, como o limite de encaminhamento).

use std::collections::VecDeque;
use std::sync::Mutex;

/// Janela deslizante: no máximo `max` eventos em `window_ms`.
pub struct RateLimit {
    max: usize,
    window_ms: i64,
    hits: Mutex<VecDeque<i64>>,
}

impl RateLimit {
    pub const fn new(max: usize, window_ms: i64) -> Self {
        Self {
            max,
            window_ms,
            hits: Mutex::new(VecDeque::new()),
        }
    }

    /// Registra um evento se couber; `Err(segundos)` = quanto falta para liberar.
    pub fn take(&self, now_ms: i64) -> Result<(), u64> {
        let mut h = self.hits.lock().unwrap_or_else(|p| p.into_inner());
        while h.front().is_some_and(|&t| now_ms - t >= self.window_ms) {
            h.pop_front();
        }
        if h.len() >= self.max {
            let wait = h.front().map_or(0, |&t| self.window_ms - (now_ms - t));
            return Err(u64::try_from(wait.max(0) / 1000 + 1).unwrap_or(1));
        }
        h.push_back(now_ms);
        Ok(())
    }
}

/// "Este número tem WhatsApp?": consultas em sequência são o sinal clássico de varredura de números.
pub static NUMBER_CHECK_MINUTE: RateLimit = RateLimit::new(10, 60_000);
pub static NUMBER_CHECK_DAY: RateLimit = RateLimit::new(60, 24 * 60 * 60 * 1000);
/// Fotos de perfil buscadas no servidor (o cache de 24 h evita a maioria).
pub static AVATAR_MINUTE: RateLimit = RateLimit::new(30, 60_000);

/// Conversas novas abertas (com quem ainda não há conversa) por hora.
pub static NEW_CHATS_HOUR: RateLimit = RateLimit::new(20, 60 * 60 * 1000);

/// Dados de grupo buscados no servidor (o retrato guardado vale 10 minutos).
pub static GROUP_FETCH_MINUTE: RateLimit = RateLimit::new(20, 60_000);
/// Alterações em grupos (nome, descrição, participantes, permissões, link) por minuto.
pub static GROUP_ADMIN_MINUTE: RateLimit = RateLimit::new(10, 60_000);
/// Pessoas adicionadas a grupos por hora: adicionar em massa é um dos sinais mais fortes de spam.
pub static GROUP_ADD_HOUR: RateLimit = RateLimit::new(50, 60 * 60 * 1000);

/// Grupos criados por dia e entradas por link por dia (criar e entrar em massa é sinal de spam).
pub static GROUP_CREATE_DAY: RateLimit = RateLimit::new(10, 24 * 60 * 60 * 1000);
pub static GROUP_JOIN_DAY: RateLimit = RateLimit::new(20, 24 * 60 * 60 * 1000);

/// Canais seguidos por dia.
pub static CHANNEL_FOLLOW_DAY: RateLimit = RateLimit::new(30, 24 * 60 * 60 * 1000);
/// Buscas no diretório de canais por minuto (H03).
pub static CHANNEL_SEARCH_MINUTE: RateLimit = RateLimit::new(10, 60_000);
/// Canais criados por dia (H05): criar em série é padrão de spam.
pub static CHANNEL_CREATE_DAY: RateLimit = RateLimit::new(5, 24 * 60 * 60 * 1000);
/// Publicações em canais por hora (H05).
pub static CHANNEL_POST_HOUR: RateLimit = RateLimit::new(30, 60 * 60 * 1000);

/// Status publicados por dia.
pub static STATUS_POST_DAY: RateLimit = RateLimit::new(30, 24 * 60 * 60 * 1000);

/// Encaminhar para no máximo 5 conversas de uma vez, como no app oficial.
pub const FORWARD_MAX_CHATS: usize = 5;

/// Mensagem para a interface quando um limite é atingido.
pub fn too_fast(what: &str, wait_secs: u64) -> String {
    format!(
        "{what}: muitas em pouco tempo. Tente de novo em {wait_secs} s (proteção da sua conta)."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sliding_window() {
        let l = RateLimit::new(2, 1_000);
        assert!(l.take(0).is_ok());
        assert!(l.take(100).is_ok());
        assert_eq!(l.take(200), Err(1), "terceira dentro da janela");
        assert!(l.take(1_000).is_ok(), "a primeira saiu da janela");
        assert!(l.take(1_050).is_err());
        assert!(l.take(1_100).is_ok());
    }
}
