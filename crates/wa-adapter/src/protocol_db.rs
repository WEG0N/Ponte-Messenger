//! `protocol.db`: o store do whatsapp-rust (chaves Signal, app-state, dispositivo) sobre SQLCipher (ADR 0003, S4).

use std::path::Path;

use diesel::connection::SimpleConnection;
use diesel::{Connection, SqliteConnection};
use ponte_security::MasterKey;
use whatsapp_rust_sqlite_storage::{SqliteDatabase, SqliteDatabaseConfig};

use crate::EngineError;

const QUIET: &str = "PRAGMA cipher_log_level = NONE;";

/// Abre (ou cria) o banco de protocolo cifrado com `key`.
///
/// Valida a chave numa conexão avulsa antes de entregar o caminho ao pool da biblioteca: com o r2d2,
/// uma chave errada levaria ~25 s para falhar (S4).
pub async fn open(path: &Path, key: &MasterKey) -> Result<SqliteDatabase, EngineError> {
    let url = path.to_string_lossy().into_owned();
    let pragma = key.sqlcipher_key_pragma();
    {
        let mut c =
            SqliteConnection::establish(&url).map_err(|e| EngineError::Storage(e.to_string()))?;
        c.batch_execute(QUIET)
            .map_err(|e| EngineError::Storage(e.to_string()))?;
        c.batch_execute(&pragma)
            .map_err(|e| EngineError::Storage(e.to_string()))?;
        if c.batch_execute("SELECT count(*) FROM sqlite_master;")
            .is_err()
        {
            return Err(EngineError::WrongKey);
        }
    }
    let cfg = SqliteDatabaseConfig::default().with_connection_init(move |conn| {
        // A biblioteca só configura a espera depois deste gancho, e a leitura abaixo já pode achar o banco ocupado
        // ("database is locked" quando o pool renova uma conexão no meio de uma gravação).
        conn.batch_execute("PRAGMA busy_timeout = 15000;")?;
        conn.batch_execute(QUIET)?;
        conn.batch_execute(&pragma)?;
        conn.batch_execute("SELECT count(*) FROM sqlite_master;")?;
        Ok(())
    });
    SqliteDatabase::open(&url, cfg)
        .await
        .map_err(|e| EngineError::Storage(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn tmp() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("ponte-proto-{}", rand::random::<u64>()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[tokio::test]
    async fn opens_provisions_and_reopens_encrypted() {
        let d = tmp();
        let path = d.join("protocol.db");
        let key = MasterKey::generate();
        let db = open(&path, &key).await.unwrap();
        let id = db.create_device().await.unwrap().device_id();
        drop(db);
        let db = open(&path, &key).await.unwrap();
        assert!(db.list_devices().await.unwrap().iter().any(|d| d.id == id));
        drop(db);
        let head = std::fs::read(&path).unwrap();
        assert!(!head.starts_with(b"SQLite format 3"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[tokio::test]
    async fn wrong_key_fails_fast() {
        let d = tmp();
        let path = d.join("protocol.db");
        drop(open(&path, &MasterKey::generate()).await.unwrap());
        let t = Instant::now();
        let r = open(&path, &MasterKey::generate()).await;
        assert!(matches!(r, Err(EngineError::WrongKey)), "{:?}", r.err());
        assert!(
            t.elapsed() < Duration::from_secs(2),
            "demorou {:?}",
            t.elapsed()
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
