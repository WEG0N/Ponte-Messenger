//! Spike S4 — SQLCipher com o store do whatsapp-rust.
//!
//! Verifica, sem precisar de conta do WhatsApp:
//!  1. o SQLite linkado é SQLCipher (`PRAGMA cipher_version`);
//!  2. o `SqliteDatabase` da biblioteca abre, migra e provisiona um dispositivo num banco cifrado;
//!  3. a chave mestra sobrevive a um "reinício" protegida por DPAPI (usuário atual do Windows);
//!  4. reabrir com a chave certa funciona; com chave errada ou sem chave, falha;
//!  5. nenhum texto em claro aparece em nenhum arquivo do banco (principal, -wal, -shm);
//!  6. o custo de desempenho do SQLCipher em relação ao SQLite puro.
//!
//! Saída: relatório legível em stdout; código de saída 0 só se todas as verificações passarem.

use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use diesel::connection::SimpleConnection;
use diesel::prelude::*;
use diesel::sql_types::Text;
use rand::RngCore;
use whatsapp_rust_sqlite_storage::{SqliteDatabase, SqliteDatabaseConfig};

const MARKER: &str = "PONTE-MARCADOR-TEXTO-EM-CLARO-7f3a";

#[derive(QueryableByName)]
struct CipherVersion {
    #[diesel(sql_type = Text)]
    cipher_version: String,
}

// ---------------------------------------------------------------- DPAPI

mod dpapi {
    use anyhow::{Result, anyhow};
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };
    use windows::core::PCWSTR;

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 }
    }

    unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let v = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
        unsafe { LocalFree(Some(HLOCAL(out.pbData as *mut core::ffi::c_void))) };
        v
    }

    /// Cifra `secret` para o usuário atual do Windows.
    pub fn protect(secret: &[u8]) -> Result<Vec<u8>> {
        let input = blob(secret);
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptProtectData(&input, PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
                .map_err(|e| anyhow!("CryptProtectData: {e}"))?;
            Ok(take(out))
        }
    }

    pub fn unprotect(sealed: &[u8]) -> Result<Vec<u8>> {
        let input = blob(sealed);
        let mut out = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
                .map_err(|e| anyhow!("CryptUnprotectData: {e}"))?;
            Ok(take(out))
        }
    }
}

// ---------------------------------------------------------------- helpers

fn key_pragma(key: &[u8]) -> String {
    // Chave bruta de 256 bits: o SQLCipher pula o PBKDF2, o que acelera a abertura.
    format!("PRAGMA key = \"x'{}'\";", hex::encode(key))
}

fn keyed_config(key: Vec<u8>) -> SqliteDatabaseConfig {
    SqliteDatabaseConfig::default().with_connection_init(move |conn| {
        conn.batch_execute(&key_pragma(&key))?;
        // Falha aqui se a chave estiver errada.
        conn.batch_execute("SELECT count(*) FROM sqlite_master;")?;
        Ok(())
    })
}

fn files_of(db: &Path) -> Vec<PathBuf> {
    ["", "-wal", "-shm", "-journal"]
        .iter()
        .map(|s| PathBuf::from(format!("{}{}", db.display(), s)))
        .filter(|p| p.exists())
        .collect()
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn scan_for_marker(db: &Path) -> Result<Vec<(PathBuf, bool)>> {
    files_of(db)
        .into_iter()
        .map(|p| {
            let bytes = std::fs::read(&p)?;
            Ok((p, contains(&bytes, MARKER.as_bytes())))
        })
        .collect()
}

fn write_marker(conn: &mut SqliteConnection) -> Result<()> {
    conn.batch_execute("CREATE TABLE IF NOT EXISTS ponte_probe (k INTEGER PRIMARY KEY, v TEXT);")?;
    conn.batch_execute(&format!("INSERT INTO ponte_probe (v) VALUES ('{MARKER}');"))?;
    Ok(())
}

fn bench_inserts(conn: &mut SqliteConnection, n: usize) -> Result<f64> {
    conn.batch_execute("PRAGMA journal_mode = WAL; CREATE TABLE IF NOT EXISTS bench (k INTEGER PRIMARY KEY, v TEXT);")?;
    let t = Instant::now();
    conn.transaction::<_, diesel::result::Error, _>(|c| {
        for i in 0..n {
            diesel::sql_query("INSERT INTO bench (v) VALUES (?)")
                .bind::<Text, _>(format!("mensagem de teste número {i} com algum texto típico de conversa"))
                .execute(c)?;
        }
        Ok(())
    })?;
    Ok(t.elapsed().as_secs_f64() * 1000.0)
}

struct Report {
    ok: bool,
}

impl Report {
    fn check(&mut self, name: &str, pass: bool, detail: impl std::fmt::Display) {
        println!("[{}] {name} — {detail}", if pass { "PASSOU" } else { "FALHOU" });
        self.ok &= pass;
    }
}

// ---------------------------------------------------------------- main

#[tokio::main]
async fn main() -> Result<()> {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("out");
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out)?;
    let db_path = out.join("protocol.db");
    let key_path = out.join("master-key.dpapi");
    let db_url = db_path.to_string_lossy().into_owned();
    let mut r = Report { ok: true };

    println!("== S4: SQLCipher + whatsapp-rust SqliteStore ==");
    println!("pasta de teste: {}", out.display());

    // 1. SQLCipher está linkado?
    {
        let mut c = SqliteConnection::establish(":memory:")?;
        let v: Vec<CipherVersion> = diesel::sql_query("PRAGMA cipher_version;").load(&mut c)?;
        let ver = v.first().map(|x| x.cipher_version.clone()).unwrap_or_default();
        r.check("SQLite linkado é SQLCipher", !ver.is_empty(), format!("cipher_version = {ver:?}"));
    }

    // 2. Chave mestra aleatória, selada com DPAPI e gravada em disco.
    let mut key = vec![0u8; 32];
    rand::rng().fill_bytes(&mut key);
    let sealed = dpapi::protect(&key)?;
    std::fs::write(&key_path, &sealed)?;
    r.check(
        "Chave mestra selada com DPAPI",
        !contains(&sealed, &key),
        format!("{} bytes no arquivo; a chave em claro não aparece no blob", sealed.len()),
    );

    // 3. Primeira abertura: migrações + provisionamento de dispositivo no banco cifrado.
    let t = Instant::now();
    let db = SqliteDatabase::open(&db_url, keyed_config(key.clone()))
        .await
        .context("abrir banco cifrado")?;
    let open_ms = t.elapsed().as_secs_f64() * 1000.0;
    let dev = db.create_device().await.context("create_device")?;
    let dev_id = dev.device_id();
    r.check("Abrir, migrar e provisionar dispositivo", true, format!("device_id = {dev_id}, abertura inicial {open_ms:.1} ms"));
    drop(dev);
    drop(db);

    // Marcador em claro, gravado por uma conexão própria (com chave) no mesmo arquivo.
    {
        let mut c = SqliteConnection::establish(&db_url)?;
        c.batch_execute(&key_pragma(&key))?;
        write_marker(&mut c)?;
    }

    // 4. "Reinício": recupera a chave só a partir do blob DPAPI e reabre.
    let restored = dpapi::unprotect(&std::fs::read(&key_path)?)?;
    r.check("Chave recuperada do DPAPI após reinício", restored == key, "bytes idênticos");
    let t = Instant::now();
    let db = SqliteDatabase::open(&db_url, keyed_config(restored)).await.context("reabrir")?;
    let reopen_ms = t.elapsed().as_secs_f64() * 1000.0;
    let devices = db.list_devices().await?;
    r.check(
        "Reabrir com a chave certa",
        devices.iter().any(|d| d.id == dev_id),
        format!("{} dispositivo(s) encontrado(s), reabertura {reopen_ms:.1} ms", devices.len()),
    );
    drop(db);

    // 5. Chave errada e ausência de chave precisam falhar.
    let mut wrong = vec![0u8; 32];
    rand::rng().fill_bytes(&mut wrong);
    let wrong_res = SqliteDatabase::open(&db_url, keyed_config(wrong)).await;
    r.check("Chave errada é recusada", wrong_res.is_err(), match &wrong_res {
        Err(e) => format!("erro: {e}"),
        Ok(_) => "abriu (não deveria)".into(),
    });
    let plain_res = SqliteDatabase::open(&db_url, SqliteDatabaseConfig::default()).await;
    r.check("Sem chave é recusado", plain_res.is_err(), match &plain_res {
        Err(e) => format!("erro: {e}"),
        Ok(_) => "abriu (não deveria)".into(),
    });

    // 6. Nenhum arquivo em disco tem cabeçalho SQLite nem o marcador em claro.
    let header = std::fs::read(&db_path)?.into_iter().take(16).collect::<Vec<_>>();
    r.check("Cabeçalho do arquivo não é 'SQLite format 3'", !header.starts_with(b"SQLite format 3"), format!("{:02x?}", &header[..8]));
    for (p, found) in scan_for_marker(&db_path)? {
        r.check(
            "Marcador em claro ausente do arquivo",
            !found,
            p.file_name().unwrap().to_string_lossy(),
        );
    }

    // Controle: no SQLite sem cifra, o mesmo marcador TEM de ser encontrado (prova que a varredura funciona).
    let ctl_path = out.join("controle-sem-cifra.db");
    {
        let mut c = SqliteConnection::establish(&ctl_path.to_string_lossy())?;
        write_marker(&mut c)?;
    }
    let ctl_found = scan_for_marker(&ctl_path)?.iter().any(|(_, f)| *f);
    r.check("Controle: varredura acha o marcador sem cifra", ctl_found, "banco de controle sem chave");

    // 7. Custo de desempenho: 5 000 inserts numa transação, cifrado × puro.
    let n = 5_000;
    let mut cipher_conn = SqliteConnection::establish(&out.join("bench-cifrado.db").to_string_lossy())?;
    cipher_conn.batch_execute(&key_pragma(&key))?;
    let mut plain_conn = SqliteConnection::establish(&out.join("bench-puro.db").to_string_lossy())?;
    let _ = bench_inserts(&mut plain_conn, 200)?; // aquecimento
    let _ = bench_inserts(&mut cipher_conn, 200)?;
    let plain_ms = bench_inserts(&mut plain_conn, n)?;
    let cipher_ms = bench_inserts(&mut cipher_conn, n)?;
    println!(
        "[INFO] {n} inserts: puro {plain_ms:.1} ms · SQLCipher {cipher_ms:.1} ms · sobrecarga {:+.0}%",
        (cipher_ms / plain_ms - 1.0) * 100.0
    );

    println!();
    if r.ok {
        println!("RESULTADO S4: VIÁVEL — todas as verificações passaram.");
        Ok(())
    } else {
        bail!("RESULTADO S4: alguma verificação falhou")
    }
}
