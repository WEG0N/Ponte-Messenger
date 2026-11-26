//! Bloqueio do app (K09): senha local guardada só como hash Argon2id (formato PHC, com sal aleatório) e limite de
//! tentativas. A senha nunca é guardada nem registrada em log.

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use zeroize::Zeroizing;

/// Tamanho mínimo da senha (o app oficial pede 4 dígitos no bloqueio do celular).
pub const MIN_LEN: usize = 4;
pub const MAX_LEN: usize = 128;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum LockError {
    #[error("a senha precisa ter de {MIN_LEN} a {MAX_LEN} caracteres")]
    BadLength,
    #[error("falha ao proteger a senha: {0}")]
    Hash(String),
}

/// Argon2id com os parâmetros recomendados pela OWASP (19 MiB, 2 passagens).
fn argon() -> Argon2<'static> {
    let params = Params::new(19 * 1024, 2, 1, None).unwrap_or_default();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

/// Hash da senha para guardar.
pub fn hash_password(password: &str) -> Result<String, LockError> {
    let n = password.chars().count();
    if !(MIN_LEN..=MAX_LEN).contains(&n) {
        return Err(LockError::BadLength);
    }
    let pw = Zeroizing::new(password.as_bytes().to_vec());
    let salt_bytes: [u8; 16] = rand::random();
    let salt = SaltString::encode_b64(&salt_bytes).map_err(|e| LockError::Hash(e.to_string()))?;
    argon()
        .hash_password(&pw, &salt)
        .map(|h| h.to_string())
        .map_err(|e| LockError::Hash(e.to_string()))
}

/// A senha confere com o hash guardado (hash ilegível = não confere).
pub fn verify_password(hash: &str, password: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    let pw = Zeroizing::new(password.as_bytes().to_vec());
    argon().verify_password(&pw, &parsed).is_ok()
}

/// Tentativas erradas: depois de 5, espera crescente (30 s, 60 s, 120 s… até 15 min).
#[derive(Debug, Default, Clone)]
pub struct Attempts {
    failures: u32,
    blocked_until_ms: i64,
}

impl Attempts {
    pub const FREE: u32 = 5;

    /// Quanto falta esperar (ms) antes de poder tentar de novo.
    pub fn wait_ms(&self, now_ms: i64) -> i64 {
        (self.blocked_until_ms - now_ms).max(0)
    }

    pub fn failed(&mut self, now_ms: i64) {
        self.failures += 1;
        if self.failures >= Self::FREE {
            let step = (self.failures - Self::FREE).min(5);
            let wait = (30_000i64 << step).min(15 * 60_000);
            self.blocked_until_ms = now_ms + wait;
        }
    }

    pub fn succeeded(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_verifies() {
        let h = hash_password("1234").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(!h.contains("1234"));
        assert!(verify_password(&h, "1234"));
        assert!(!verify_password(&h, "1235"));
        assert!(!verify_password("lixo", "1234"));
        // Sal aleatório: o mesmo texto dá hashes diferentes.
        assert_ne!(h, hash_password("1234").unwrap());
        assert_eq!(hash_password("123"), Err(LockError::BadLength));
        assert_eq!(hash_password(&"x".repeat(129)), Err(LockError::BadLength));
        assert!(verify_password(&hash_password("çãõé").unwrap(), "çãõé"));
    }

    #[test]
    fn throttles_after_five_failures() {
        let mut a = Attempts::default();
        for _ in 0..4 {
            a.failed(1_000);
        }
        assert_eq!(a.wait_ms(1_000), 0);
        a.failed(1_000);
        assert_eq!(a.wait_ms(1_000), 30_000);
        a.failed(31_000);
        assert_eq!(a.wait_ms(31_000), 60_000);
        for _ in 0..20 {
            a.failed(0);
        }
        assert_eq!(a.wait_ms(0), 15 * 60_000, "teto");
        a.succeeded();
        assert_eq!(a.wait_ms(0), 0);
    }
}
