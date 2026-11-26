//! Segurança local do Ponte (ADR 0003).
//!
//! A chave mestra tem 32 bytes aleatórios e fica no disco **selada com DPAPI** (usuário atual do Windows).
//! Ela cifra os bancos (SQLCipher, chave bruta) e, nas próximas fases, a mídia em disco.

pub mod applock;
pub mod media_file;

use std::path::Path;

use zeroize::{Zeroize, Zeroizing};

#[derive(Debug, thiserror::Error)]
pub enum SecurityError {
    #[error("falha de E/S no arquivo da chave: {0}")]
    Io(#[from] std::io::Error),
    #[error("DPAPI recusou a operação: {0}")]
    Dpapi(String),
    #[error("arquivo da chave corrompido ou de outro usuário do Windows")]
    InvalidKey,
}

/// Chave mestra em memória. Zerada ao ser descartada; `Debug` não mostra o valor.
pub struct MasterKey(Zeroizing<[u8; 32]>);

impl std::fmt::Debug for MasterKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MasterKey(<oculta>)")
    }
}

impl MasterKey {
    pub fn generate() -> Self {
        Self(Zeroizing::new(rand::random()))
    }

    /// Lê a chave selada em `path`; se o arquivo não existir, gera uma nova e a grava selada.
    pub fn load_or_create(path: &Path) -> Result<Self, SecurityError> {
        match std::fs::read(path) {
            Ok(sealed) => Self::unseal(&sealed),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let key = Self::generate();
                if let Some(dir) = path.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                let tmp = path.with_extension("tmp");
                std::fs::write(&tmp, key.seal()?)?;
                std::fs::rename(&tmp, path)?;
                Ok(key)
            }
            Err(e) => Err(e.into()),
        }
    }

    pub fn seal(&self) -> Result<Vec<u8>, SecurityError> {
        dpapi::protect(&self.0[..])
    }

    pub fn unseal(sealed: &[u8]) -> Result<Self, SecurityError> {
        let mut raw = Zeroizing::new(dpapi::unprotect(sealed)?);
        if raw.len() != 32 {
            raw.zeroize();
            return Err(SecurityError::InvalidKey);
        }
        let mut k = [0u8; 32];
        k.copy_from_slice(&raw);
        let key = Self(Zeroizing::new(k));
        k.zeroize();
        Ok(key)
    }

    /// `PRAGMA key` do SQLCipher com chave bruta de 256 bits (sem PBKDF2). O texto é zerado ao ser descartado.
    pub fn sqlcipher_key_pragma(&self) -> Zeroizing<String> {
        Zeroizing::new(format!("PRAGMA key = \"x'{}'\";", hex::encode(&self.0[..])))
    }

    /// Deriva uma subchave para um propósito (ex.: "media", "app-db") com HKDF-SHA256 (RFC 5869, RustCrypto),
    /// para não reusar a mesma chave em contextos diferentes.
    pub fn derive(&self, purpose: &str) -> Zeroizing<[u8; 32]> {
        let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(b"ponte/v1"), &self.0[..]);
        let mut out = Zeroizing::new([0u8; 32]);
        hk.expand(purpose.as_bytes(), &mut out[..])
            .expect("32 bytes cabem no HKDF-SHA256");
        out
    }

    #[cfg(test)]
    fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

mod dpapi {
    use super::SecurityError;
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };
    use windows::core::PCWSTR;

    fn blob(d: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: d.len() as u32,
            pbData: d.as_ptr() as *mut u8,
        }
    }

    /// Copia o resultado do DPAPI e libera o buffer com `LocalFree`.
    ///
    /// # Safety
    /// `o` precisa ter vindo de `CryptProtectData`/`CryptUnprotectData` bem-sucedido.
    unsafe fn take(o: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let v = unsafe { std::slice::from_raw_parts(o.pbData, o.cbData as usize) }.to_vec();
        // SAFETY: o buffer foi alocado pelo DPAPI com LocalAlloc.
        unsafe { LocalFree(Some(HLOCAL(o.pbData.cast()))) };
        v
    }

    pub fn protect(secret: &[u8]) -> Result<Vec<u8>, SecurityError> {
        let mut o = CRYPT_INTEGER_BLOB::default();
        // SAFETY: entradas válidas durante a chamada; saída liberada em `take`.
        unsafe {
            CryptProtectData(
                &blob(secret),
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut o,
            )
            .map_err(|e| SecurityError::Dpapi(e.message()))?;
            Ok(take(o))
        }
    }

    pub fn unprotect(sealed: &[u8]) -> Result<Vec<u8>, SecurityError> {
        let mut o = CRYPT_INTEGER_BLOB::default();
        // SAFETY: idem.
        unsafe {
            CryptUnprotectData(
                &blob(sealed),
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut o,
            )
            .map_err(|_| SecurityError::InvalidKey)?;
            Ok(take(o))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_roundtrip_and_blob_hides_key() {
        let k = MasterKey::generate();
        let sealed = k.seal().unwrap();
        assert!(
            !sealed.windows(32).any(|w| w == k.bytes()),
            "chave em claro dentro do blob"
        );
        let back = MasterKey::unseal(&sealed).unwrap();
        assert_eq!(back.bytes(), k.bytes());
    }

    #[test]
    fn tampered_blob_is_rejected() {
        let mut sealed = MasterKey::generate().seal().unwrap();
        let mid = sealed.len() / 2;
        sealed[mid] ^= 0xff;
        assert!(matches!(
            MasterKey::unseal(&sealed),
            Err(SecurityError::InvalidKey)
        ));
    }

    #[test]
    fn load_or_create_persists_the_same_key() {
        let dir = std::env::temp_dir().join(format!("ponte-sec-{}", rand::random::<u64>()));
        let path = dir.join("master-key.dpapi");
        let a = MasterKey::load_or_create(&path).unwrap();
        let b = MasterKey::load_or_create(&path).unwrap();
        assert_eq!(a.bytes(), b.bytes());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn debug_and_pragma() {
        let k = MasterKey::generate();
        assert_eq!(format!("{k:?}"), "MasterKey(<oculta>)");
        let p = k.sqlcipher_key_pragma();
        assert!(p.starts_with("PRAGMA key = \"x'") && p.len() == 16 + 64 + 3);
    }

    #[test]
    fn derive_separates_purposes() {
        let k = MasterKey::generate();
        assert_ne!(*k.derive("media"), *k.derive("app-db"));
        assert_eq!(*k.derive("media"), *k.derive("media"));
    }
}
