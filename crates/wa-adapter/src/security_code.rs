//! Código de segurança (E07): o "fingerprint numérico" do Signal, o mesmo esquema do libsignal (versão 0 do hash,
//! 5200 rodadas de SHA-512 sobre a chave de identidade e o identificador de cada lado). Cada lado vira 30 dígitos; os
//! dois são juntados em ordem, para as duas pessoas verem o mesmo código. Não é criptografia nova: só a forma de
//! mostrar as chaves que a biblioteca já usa, para comparar com o celular.

use sha2::{Digest, Sha512};

/// Rodadas de SHA-512 (as do Signal e do WhatsApp).
pub const ITERATIONS: u32 = 5200;

/// Chave pública de identidade no formato serializado do Signal (0x05 + 32 bytes).
pub fn serialized_key(raw: &[u8; 32]) -> [u8; 33] {
    let mut k = [0u8; 33];
    k[0] = 0x05;
    k[1..].copy_from_slice(raw);
    k
}

/// 30 dígitos de um lado.
fn half(id: &[u8], key: &[u8; 33]) -> String {
    let mut h = Sha512::new();
    h.update([0u8, 0u8]);
    h.update(key);
    h.update(id);
    h.update(key);
    let mut buf = h.finalize();
    for _ in 1..ITERATIONS {
        let mut h = Sha512::new();
        h.update(buf);
        h.update(key);
        buf = h.finalize();
    }
    buf.chunks(5)
        .take(6)
        .map(|c| c.iter().fold(0u64, |a, &b| (a << 8) | u64::from(b)) % 100_000)
        .map(|n| format!("{n:05}"))
        .collect()
}

/// Os 60 dígitos do código, iguais dos dois lados da conversa.
pub fn security_code(
    local_id: &str,
    local_key: &[u8; 33],
    remote_id: &str,
    remote_key: &[u8; 33],
) -> String {
    let a = half(local_id.as_bytes(), local_key);
    let b = half(remote_id.as_bytes(), remote_key);
    if a < b { a + &b } else { b + &a }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex33(s: &str) -> [u8; 33] {
        let mut k = [0u8; 33];
        for (i, b) in k.iter_mut().enumerate() {
            *b = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap_or(0);
        }
        k
    }

    /// Vetor de teste do próprio libsignal (`rust/protocol/src/fingerprint.rs`, versão 1 do código mostrado).
    #[test]
    fn matches_libsignal_test_vector() {
        let alice = hex33("0506863bc66d02b40d27b8d49ca7c09e9239236f9d7d25d6fcca5ce13c7064d868");
        let bob = hex33("05f781b6fb32fed9ba1cf2de978d4d5da28dc34046ae814402b5c0dbd96fda907b");
        let expected = "300354477692869396892869876765458257569162576843440918079131";
        assert_eq!(
            security_code("+14152222222", &alice, "+14153333333", &bob),
            expected
        );
        assert_eq!(
            security_code("+14153333333", &bob, "+14152222222", &alice),
            expected
        );
    }

    #[test]
    fn serialized_key_has_the_type_byte() {
        let k = serialized_key(&[7; 32]);
        assert_eq!((k[0], k[1], k[32]), (0x05, 7, 7));
    }
}
