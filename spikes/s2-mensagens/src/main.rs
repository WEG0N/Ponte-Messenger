//! Spike S2 — vincular uma conta de HOMOLOGAÇÃO e medir a troca de mensagens no Windows.
//!
//! Nunca usar com conta pessoal ou profissional.
//!
//! Uso:
//!   s2-mensagens                         vincula por QR (na 1ª vez) e fica conectado
//!   s2-mensagens --phone 5511999990000   vincula por código de 8 caracteres (além do QR)
//!   s2-mensagens --peer 5511988880000 --count 20
//!        envia 20 mensagens numeradas ao celular de teste e mede ack do servidor,
//!        entrega (✓✓) e leitura (azul, se a conversa for aberta no celular)
//!
//! Com o celular de teste, enviar "ponte:ping" → o app responde citando, com a latência medida.
//!
//! O banco de protocolo é cifrado (SQLCipher, chave DPAPI — mesma solução do S4).
//! Métricas vão para data/metrics.jsonl SEM conteúdo de mensagens e SEM números (só hash curto).
//! IDs de mensagens recebidas ficam em data/seen-ids.txt para detectar duplicatas entre reinícios.

use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use diesel::connection::SimpleConnection;
use log::{error, info, warn};
use rand::RngCore;
use wacore::types::presence::ReceiptType;
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::*;
use whatsapp_rust_sqlite_storage::{SqliteDatabase, SqliteDatabaseConfig};

mod dpapi {
    use anyhow::{Result, anyhow};
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };
    use windows::core::PCWSTR;

    fn blob(d: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB { cbData: d.len() as u32, pbData: d.as_ptr() as *mut u8 }
    }
    unsafe fn take(o: CRYPT_INTEGER_BLOB) -> Vec<u8> {
        let v = unsafe { std::slice::from_raw_parts(o.pbData, o.cbData as usize) }.to_vec();
        unsafe { LocalFree(Some(HLOCAL(o.pbData as *mut core::ffi::c_void))) };
        v
    }
    pub fn protect(s: &[u8]) -> Result<Vec<u8>> {
        let mut o = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptProtectData(&blob(s), PCWSTR::null(), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o)
                .map_err(|e| anyhow!("CryptProtectData: {e}"))?;
            Ok(take(o))
        }
    }
    pub fn unprotect(s: &[u8]) -> Result<Vec<u8>> {
        let mut o = CRYPT_INTEGER_BLOB::default();
        unsafe {
            CryptUnprotectData(&blob(s), None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o)
                .map_err(|e| anyhow!("CryptUnprotectData: {e}"))?;
            Ok(take(o))
        }
    }
}

fn arg(args: &[String], long: &str) -> Option<String> {
    args.iter().position(|a| a == long).and_then(|i| args.get(i + 1)).cloned()
}

fn short_hash(s: &str) -> String {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    format!("#{:06x}", h.finish() & 0xff_ffff)
}

fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()
}

struct Metrics {
    file: Mutex<std::fs::File>,
}
impl Metrics {
    fn emit(&self, json_fields: &str) {
        let _ = writeln!(self.file.lock().unwrap(), r#"{{"t_ms":{},{json_fields}}}"#, now_ms());
    }
}

#[derive(Default)]
struct Outgoing {
    sent_at: HashMap<String, Instant>,
    acked: HashMap<String, f64>,
    delivered: HashMap<String, f64>,
    read: HashMap<String, f64>,
}

fn load_or_create_key(dir: &PathBuf) -> Result<Vec<u8>> {
    let p = dir.join("master-key.dpapi");
    if p.exists() {
        return dpapi::unprotect(&std::fs::read(&p)?);
    }
    let mut k = vec![0u8; 32];
    rand::rng().fill_bytes(&mut k);
    std::fs::write(&p, dpapi::protect(&k)?)?;
    Ok(k)
}

fn percentile(mut v: Vec<f64>, p: f64) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Some(v[((v.len() as f64 - 1.0) * p).round() as usize])
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,whatsapp_rust=warn,wacore=warn")).init();
    let args: Vec<String> = std::env::args().collect();
    let phone = arg(&args, "--phone");
    let peer = arg(&args, "--peer");
    let count: usize = arg(&args, "--count").and_then(|s| s.parse().ok()).unwrap_or(20);
    let interval = Duration::from_millis(arg(&args, "--interval-ms").and_then(|s| s.parse().ok()).unwrap_or(1500));

    let data = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data");
    std::fs::create_dir_all(&data)?;
    let metrics = Arc::new(Metrics {
        file: Mutex::new(OpenOptions::new().create(true).append(true).open(data.join("metrics.jsonl"))?),
    });
    let t0 = Instant::now();
    metrics.emit(r#""event":"process_start""#);

    // Banco de protocolo cifrado.
    let key = load_or_create_key(&data)?;
    let cfg = SqliteDatabaseConfig::default().with_connection_init(move |conn| {
        conn.batch_execute(&format!("PRAGMA key = \"x'{}'\";", hex::encode(&key)))?;
        conn.batch_execute("SELECT count(*) FROM sqlite_master;")?;
        Ok(())
    });
    let db = SqliteDatabase::open(&data.join("protocol.db").to_string_lossy(), cfg)
        .await
        .context("abrir protocol.db cifrado")?;
    let store = match db.list_devices().await?.first() {
        Some(d) => db.store(d.id),
        None => db.create_device().await?,
    };

    // IDs já vistos (persistidos) → detecção de duplicatas entre reinícios.
    let seen_path = data.join("seen-ids.txt");
    let seen: Arc<Mutex<HashSet<String>>> = Arc::new(Mutex::new(
        std::fs::File::open(&seen_path)
            .map(|f| std::io::BufReader::new(f).lines().map_while(|l| l.ok()).collect())
            .unwrap_or_default(),
    ));
    let seen_file = Arc::new(Mutex::new(OpenOptions::new().create(true).append(true).open(&seen_path)?));
    let dupes = Arc::new(Mutex::new(0usize));
    let outgoing = Arc::new(Mutex::new(Outgoing::default()));
    let (connected_tx, mut connected_rx) = tokio::sync::watch::channel(false);

    let m = metrics.clone();
    let mut builder = Bot::builder()
        .with_backend(store)
        .on_qr_code(|code, timeout| async move {
            match qrcode::QrCode::new(code.as_bytes()) {
                Ok(qr) => {
                    let img = qr.render::<qrcode::render::unicode::Dense1x2>().quiet_zone(true).build();
                    println!("\nEscaneie com o celular de HOMOLOGAÇÃO (válido por {}s):\n{img}\n", timeout.as_secs());
                }
                Err(e) => error!("falha ao gerar QR: {e}"),
            }
        })
        .on_pair_code(|code, timeout| async move {
            println!("\nCÓDIGO DE VINCULAÇÃO (válido por {}s):  >>> {code} <<<\n", timeout.as_secs());
        })
        .on_connected({
            let m = m.clone();
            let tx = connected_tx.clone();
            move |_c| {
                let m = m.clone();
                let tx = tx.clone();
                async move {
                    m.emit(&format!(r#""event":"connected","since_start_ms":{}"#, t0.elapsed().as_millis()));
                    info!("✅ conectado em {} ms", t0.elapsed().as_millis());
                    let _ = tx.send(true);
                }
            }
        })
        .on_logged_out({
            let m = m.clone();
            move |_| {
                let m = m.clone();
                async move {
                    m.emit(r#""event":"logged_out""#);
                    error!("❌ desconectado pelo celular (logout)");
                }
            }
        })
        .on_event({
            let m = m.clone();
            let out = outgoing.clone();
            move |ev, _client| {
                let m = m.clone();
                let out = out.clone();
                async move {
                    match &*ev {
                        Event::Disconnected(_) => m.emit(r#""event":"disconnected""#),
                        Event::ServerAck(a) if a.class.as_deref() == Some("message") => {
                            let mut o = out.lock().unwrap();
                            if let Some(t) = o.sent_at.get(&a.id).copied() {
                                let ms = t.elapsed().as_secs_f64() * 1000.0;
                                o.acked.entry(a.id.clone()).or_insert(ms);
                            }
                        }
                        Event::Receipt(r) => {
                            let mut o = out.lock().unwrap();
                            for id in &r.message_ids {
                                let id = id.to_string();
                                let Some(t) = o.sent_at.get(&id).copied() else { continue };
                                let ms = t.elapsed().as_secs_f64() * 1000.0;
                                match r.r#type {
                                    ReceiptType::Delivered => {
                                        o.delivered.entry(id).or_insert(ms);
                                    }
                                    ReceiptType::Read => {
                                        o.read.entry(id).or_insert(ms);
                                    }
                                    _ => {}
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        })
        .on_message({
            let m = m.clone();
            let seen = seen.clone();
            let seen_file = seen_file.clone();
            let dupes = dupes.clone();
            move |ctx| {
                let m = m.clone();
                let seen = seen.clone();
                let seen_file = seen_file.clone();
                let dupes = dupes.clone();
                async move {
                    let id = ctx.info.id.to_string();
                    let fresh = seen.lock().unwrap().insert(id.clone());
                    if fresh {
                        let _ = writeln!(seen_file.lock().unwrap(), "{id}");
                    } else {
                        *dupes.lock().unwrap() += 1;
                        warn!("DUPLICATA recebida (id já visto)");
                    }
                    let text = ctx.message.text_content().map(|s| s.to_string());
                    m.emit(&format!(
                        r#""event":"message_in","from":"{}","from_me":{},"kind":"{}","chars":{},"duplicate":{}"#,
                        short_hash(&ctx.info.source.sender.to_string()),
                        ctx.info.source.is_from_me,
                        if text.is_some() { "text" } else { "other" },
                        text.as_ref().map(|t| t.chars().count()).unwrap_or(0),
                        !fresh
                    ));
                    if fresh && !ctx.info.source.is_from_me && text.as_deref() == Some("ponte:ping") {
                        let t = Instant::now();
                        match ctx.reply_quoting("pong (protótipo S2 do Ponte)").await {
                            Ok(_) => m.emit(&format!(r#""event":"pong_sent","send_ms":{:.1}"#, t.elapsed().as_secs_f64() * 1000.0)),
                            Err(e) => error!("falha ao responder: {e}"),
                        }
                    }
                }
            }
        });
    if let Some(p) = phone {
        builder = builder.with_pair_code(PairCodeOptions { phone_number: p, ..Default::default() });
    }
    let bot = builder.build().await.context("construir cliente")?;
    let client = bot.client();
    let mut handle = bot.spawn();

    // Teste ativo de envio, se --peer foi informado.
    if let Some(peer) = peer {
        let jid: Jid = format!("{peer}@s.whatsapp.net").parse().context("número do --peer inválido")?;
        let out = outgoing.clone();
        let m = metrics.clone();
        tokio::spawn(async move {
            while !*connected_rx.borrow() {
                if connected_rx.changed().await.is_err() {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
            info!("enviando {count} mensagens de teste ao celular {}", short_hash(&peer));
            for i in 1..=count {
                let t = Instant::now();
                let body = format!("[Ponte S2] mensagem de teste {i}/{count}");
                match client.send_message(jid.clone(), waproto::whatsapp::Message::text(body)).await {
                    Ok(r) => {
                        let id = r.message_id.to_string();
                        out.lock().unwrap().sent_at.insert(id, t);
                        m.emit(&format!(r#""event":"message_out","n":{i},"send_call_ms":{:.1}"#, t.elapsed().as_secs_f64() * 1000.0));
                    }
                    Err(e) => error!("falha no envio {i}: {e}"),
                }
                tokio::time::sleep(interval).await;
            }
            info!("envios concluídos; aguarde os recibos e pressione Ctrl+C para o resumo");
        });
    }

    tokio::select! {
        _ = &mut handle => {}
        _ = tokio::signal::ctrl_c() => {
            info!("encerrando...");
            let _ = handle.shutdown().await;
        }
    }

    let o = outgoing.lock().unwrap();
    let fmt = |v: Option<f64>| v.map(|x| format!("{x:.0} ms")).unwrap_or("—".into());
    let col = |h: &HashMap<String, f64>| h.values().copied().collect::<Vec<_>>();
    println!("\n== Resumo S2 ==");
    println!("enviadas: {}", o.sent_at.len());
    println!("ack do servidor: {} · p50 {} · p95 {}", o.acked.len(), fmt(percentile(col(&o.acked), 0.5)), fmt(percentile(col(&o.acked), 0.95)));
    println!("entregues (✓✓): {} · p50 {} · p95 {}", o.delivered.len(), fmt(percentile(col(&o.delivered), 0.5)), fmt(percentile(col(&o.delivered), 0.95)));
    println!("lidas: {} · p50 {}", o.read.len(), fmt(percentile(col(&o.read), 0.5)));
    println!("mensagens recebidas únicas (histórico desta pasta): {}", seen.lock().unwrap().len());
    println!("duplicatas recebidas nesta execução: {}", dupes.lock().unwrap());
    metrics.emit(&format!(
        r#""event":"summary","sent":{},"acked":{},"delivered":{},"read":{},"duplicates":{}"#,
        o.sent_at.len(), o.acked.len(), o.delivered.len(), o.read.len(), dupes.lock().unwrap()
    ));
    Ok(())
}
