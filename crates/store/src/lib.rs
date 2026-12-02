//! `app.db`: banco do app cifrado com SQLCipher (ADR 0003).
//!
//! Abertura em três passos:
//! 1. **valida a chave numa conexão avulsa** (falha na hora: com o pool r2d2, uma chave errada levaria ~25 s, ver S4);
//! 2. cria o pool, aplicando a chave e os pragmas em cada conexão;
//! 3. roda as migrações embutidas.

use std::path::Path;
use std::time::Duration;

use diesel::connection::SimpleConnection;
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, CustomizeConnection, Pool, PooledConnection};
use diesel::sql_types::Text;
use diesel_migrations::{EmbeddedMigrations, MigrationHarness, embed_migrations};
use ponte_security::MasterKey;

const MIGRATIONS: EmbeddedMigrations = embed_migrations!("migrations");

// Silencia o log do SQLCipher (por padrão ele escreve erros direto no stderr) antes de qualquer outra coisa.
const QUIET: &str = "PRAGMA cipher_log_level = NONE;";
// Por conexão. `busy_timeout` vem primeiro, antes de qualquer acesso que precise de trava.
const BUSY: &str = "PRAGMA busy_timeout = 30000;";
const PER_CONNECTION: &str = "PRAGMA foreign_keys = ON;";
// O modo WAL fica gravado no arquivo: é aplicado uma vez, na conexão de validação. Aplicá-lo em cada conexão
// do pool fazia as conexões disputarem a trava exclusiva e o pool esperar (~470 ms na Fase 2).
const ONCE: &str = "PRAGMA journal_mode = WAL;";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("chave incorreta ou banco corrompido")]
    WrongKey,
    #[error("o SQLite linkado não é SQLCipher: o banco ficaria sem cifra")]
    NotSqlCipher,
    #[error("erro do banco: {0}")]
    Db(#[from] diesel::result::Error),
    #[error("erro de conexão: {0}")]
    Connection(#[from] diesel::ConnectionError),
    #[error("erro no pool de conexões: {0}")]
    Pool(String),
    #[error("falha nas migrações: {0}")]
    Migration(String),
}

/// Texto do `PRAGMA key` guardado para o customizador do pool. Zera a memória ao ser descartado.
struct KeyPragma(zeroize::Zeroizing<String>);

#[derive(Debug)]
struct Keyed(std::sync::Arc<KeyPragma>);

impl std::fmt::Debug for KeyPragma {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("KeyPragma(<oculto>)")
    }
}

impl CustomizeConnection<SqliteConnection, diesel::r2d2::Error> for Keyed {
    fn on_acquire(&self, conn: &mut SqliteConnection) -> Result<(), diesel::r2d2::Error> {
        let run = |c: &mut SqliteConnection| -> QueryResult<()> {
            c.batch_execute(QUIET)?;
            c.batch_execute(BUSY)?;
            c.batch_execute(&self.0.0)?;
            c.batch_execute("SELECT count(*) FROM sqlite_master;")?;
            c.batch_execute(PER_CONNECTION)
        };
        run(conn).map_err(diesel::r2d2::Error::QueryError)
    }
}

#[derive(QueryableByName)]
struct Row {
    #[diesel(sql_type = Text)]
    value: String,
}

/// Aplica as migrações numa conexão qualquer (usado em testes com bancos em memória).
pub fn run_migrations(conn: &mut SqliteConnection) -> Result<(), StoreError> {
    conn.run_pending_migrations(MIGRATIONS)
        .map(|_| ())
        .map_err(|e| StoreError::Migration(e.to_string()))
}

/// Barato de clonar: compartilha o mesmo pool de conexões.
#[derive(Clone)]
pub struct AppDb {
    pool: Pool<ConnectionManager<SqliteConnection>>,
}

impl AppDb {
    /// Abre (ou cria) o banco em `path`, cifrado com `key`.
    pub fn open(path: &Path, key: &MasterKey) -> Result<Self, StoreError> {
        let t0 = std::time::Instant::now();
        let url = path.to_string_lossy().into_owned();
        let pragma = std::sync::Arc::new(KeyPragma(key.sqlcipher_key_pragma()));

        // 1. Validação rápida numa conexão avulsa.
        {
            let mut c = SqliteConnection::establish(&url)?;
            c.batch_execute(QUIET)?;
            if cipher_version(&mut c).is_none() {
                return Err(StoreError::NotSqlCipher);
            }
            c.batch_execute(BUSY)?;
            c.batch_execute(&pragma.0)?;
            if c.batch_execute("SELECT count(*) FROM sqlite_master;")
                .is_err()
            {
                return Err(StoreError::WrongKey);
            }
            c.batch_execute(ONCE)?;
        }

        // 2. Pool com a chave em cada conexão.
        // Conexões abertas sob demanda: o arranque espera só por uma. Com o WAL, quem só lê não espera quem grava;
        // folga de conexões para a interface não ficar sem nenhuma enquanto o histórico grava, e espera maior que a
        // do `busy_timeout` (antes eram 4 conexões e 5 s, e a sincronização de uma conta grande esgotava as duas).
        // Nenhuma conexão "de reserva" (`min_idle` 0): ela era aberta em segundo plano, e derivar a chave do SQLCipher
        // leva dezenas de ms; se o processo terminava nesse meio-tempo, a criptografia era descarregada debaixo dela e
        // o processo caía ao sair (2 vezes em 10 nos testes do banco). A primeira consulta abre a primeira conexão.
        let pool = Pool::builder()
            .max_size(8)
            .min_idle(Some(0))
            .connection_timeout(Duration::from_secs(40))
            .connection_customizer(Box::new(Keyed(pragma)))
            .build(ConnectionManager::<SqliteConnection>::new(url))
            .map_err(|e| StoreError::Pool(e.to_string()))?;
        let db = Self { pool };

        // 3. Migrações.
        db.conn()?
            .run_pending_migrations(MIGRATIONS)
            .map_err(|e| StoreError::Migration(e.to_string()))?;
        tracing::info!(
            ms = t0.elapsed().as_millis() as u64,
            "app.db aberto e migrado"
        );
        Ok(db)
    }

    pub fn conn(
        &self,
    ) -> Result<PooledConnection<ConnectionManager<SqliteConnection>>, StoreError> {
        self.pool.get().map_err(|e| StoreError::Pool(e.to_string()))
    }

    /// Versão do SQLCipher em uso (para a tela "Sobre" e diagnóstico).
    pub fn cipher_version(&self) -> Result<String, StoreError> {
        let mut conn = self.conn()?;
        cipher_version(&mut conn).ok_or(StoreError::NotSqlCipher)
    }

    pub fn meta(&self, key: &str) -> Result<Option<String>, StoreError> {
        let rows: Vec<Row> = diesel::sql_query("SELECT value FROM meta WHERE key = ?")
            .bind::<Text, _>(key)
            .load(&mut self.conn()?)?;
        Ok(rows.into_iter().next().map(|r| r.value))
    }
}

fn cipher_version(c: &mut SqliteConnection) -> Option<String> {
    #[derive(QueryableByName)]
    struct V {
        #[diesel(sql_type = Text)]
        cipher_version: String,
    }
    diesel::sql_query("PRAGMA cipher_version;")
        .load::<V>(c)
        .ok()
        .and_then(|v| v.into_iter().next())
        .map(|v| v.cipher_version)
        .filter(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn tmp() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("ponte-store-{}", rand::random::<u64>()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn creates_migrates_and_reopens() {
        let d = tmp();
        let key = MasterKey::generate();
        let path = d.join("app.db");
        let db = AppDb::open(&path, &key).unwrap();
        assert!(
            db.cipher_version().unwrap().starts_with('4'),
            "{:?}",
            db.cipher_version()
        );
        let created = db.meta("created_at").unwrap().expect("created_at");
        drop(db);
        let db = AppDb::open(&path, &key).unwrap();
        assert_eq!(
            db.meta("created_at").unwrap().as_deref(),
            Some(created.as_str())
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn opens_fast_and_uses_wal() {
        let d = tmp();
        let key = MasterKey::generate();
        let path = d.join("app.db");
        drop(AppDb::open(&path, &key).unwrap());
        let t = Instant::now();
        let db = AppDb::open(&path, &key).unwrap();
        let took = t.elapsed();
        #[derive(QueryableByName)]
        struct J {
            #[diesel(sql_type = Text)]
            journal_mode: String,
        }
        let j: Vec<J> = diesel::sql_query("PRAGMA journal_mode;")
            .load(&mut db.conn().unwrap())
            .unwrap();
        assert_eq!(j[0].journal_mode.to_lowercase(), "wal");
        assert!(took < Duration::from_millis(250), "reabrir levou {took:?}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn wrong_key_fails_fast() {
        let d = tmp();
        let path = d.join("app.db");
        drop(AppDb::open(&path, &MasterKey::generate()).unwrap());
        let t = Instant::now();
        let r = AppDb::open(&path, &MasterKey::generate());
        assert!(matches!(r, Err(StoreError::WrongKey)), "{:?}", r.err());
        assert!(
            t.elapsed() < Duration::from_secs(2),
            "demorou {:?}",
            t.elapsed()
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn file_on_disk_is_not_plain_sqlite() {
        let d = tmp();
        let path = d.join("app.db");
        let db = AppDb::open(&path, &MasterKey::generate()).unwrap();
        db.conn().unwrap().batch_execute("INSERT INTO meta VALUES ('marcador', 'PONTE-TEXTO-EM-CLARO-91c2'); PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
        drop(db);
        for suffix in ["", "-wal"] {
            let p = std::path::PathBuf::from(format!("{}{suffix}", path.display()));
            if let Ok(bytes) = std::fs::read(&p) {
                assert!(
                    !bytes.starts_with(b"SQLite format 3"),
                    "{p:?} tem cabeçalho de SQLite comum"
                );
                assert!(
                    !bytes.windows(25).any(|w| w == b"PONTE-TEXTO-EM-CLARO-91c2"),
                    "{p:?} tem texto em claro"
                );
            }
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
