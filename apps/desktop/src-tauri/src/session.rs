//! Sessão local: chave mestra, `app.db` e motor. Na desvinculação, a sessão inteira é apagada e recriada
//! (A05: "remover no celular → app limpo"). Sem dependência do Tauri, para ser testável.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ponte_core_domain::chat::SyncFact;
use ponte_security::MasterKey;
use ponte_store::AppDb;
use ponte_wa_adapter::real::WhatsAppRustEngine;
use ponte_wa_adapter::{SyncSink, WaEngine};
use ponte_wa_engine_sim::{SimulatedEngine, scripts};

use crate::ipc::EngineKind;

pub const KEY_FILE: &str = "master-key.dpapi";
pub const APP_DB: &str = "app.db";
pub const PROTOCOL_DB: &str = "protocol.db";

pub struct Session {
    pub db: Result<AppDb, String>,
    pub engine: Option<Arc<dyn WaEngine>>,
    /// Chave mestra (para os arquivos de mídia cifrados).
    pub key: Option<Arc<MasterKey>>,
}

/// Qual motor usar: real (padrão), simulado (`PONTE_ENGINE=sim`, desenvolvimento e testes) ou nenhum.
pub fn engine_kind_from_env() -> EngineKind {
    match std::env::var("PONTE_ENGINE").as_deref() {
        Ok("sim") => EngineKind::Simulated,
        Ok("none") => EngineKind::None,
        _ => EngineKind::Real,
    }
}

fn sim_script() -> Vec<ponte_wa_engine_sim::Step> {
    match std::env::var("PONTE_SIM_SCRIPT").as_deref() {
        Ok("pairing") => scripts::pairing_then_connected(),
        Ok("flaky") => scripts::flaky_network(),
        Ok("logout") => scripts::logged_out_by_phone(),
        Ok("empty") => scripts::linked(),
        Ok("incoming") => scripts::with_incoming(),
        Ok("incoming_call") => scripts::with_incoming_call(),
        Ok("business") => scripts::business(),
        // Longa duração: PONTE_SOAK_MS entre mensagens (padrão 500 ms).
        Ok("soak") => scripts::soak(
            std::env::var("PONTE_SOAK_MS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(500),
        ),
        _ => scripts::linked_with_chats(),
    }
}

/// Grava os fatos de sincronização no `app.db` (materializador `ponte-sync`): uma transação por lote, e os lotes
/// grandes (blocos de histórico) em pedaços, para não prender o banco.
pub struct DbSink(pub AppDb);

impl SyncSink for DbSink {
    fn apply(&self, facts: Vec<SyncFact>) -> Result<(), String> {
        let mut conn = self.0.conn().map_err(|e| e.to_string())?;
        ponte_sync::apply_chunked(&mut conn, &facts).map_err(|e| e.to_string())
    }

    fn link_card(&self, chat: &str, id: &str) -> Option<ponte_core_domain::card::LinkCard> {
        let mut conn = self.0.conn().ok()?;
        match ponte_sync::message_card(&mut conn, chat, id).ok()?? {
            ponte_core_domain::card::Card::Link(l) => Some(l),
            _ => None,
        }
    }

    fn event_secret(&self, chat: &str, id: &str) -> Option<(String, Vec<u8>)> {
        let mut conn = self.0.conn().ok()?;
        ponte_sync::event_secret(&mut conn, chat, id).ok()?
    }

    fn album_of(&self, chat: &str, id: &str) -> Option<String> {
        let mut conn = self.0.conn().ok()?;
        ponte_sync::album_of(&mut conn, chat, id).ok()?
    }

    fn sticker_audio(&self, chat: &str, id: &str) -> Option<ponte_core_domain::chat::MediaRef> {
        let mut conn = self.0.conn().ok()?;
        let audio = format!("{id}{}", ponte_wa_adapter::STICKER_AUDIO_SUFFIX);
        ponte_sync::media_ref(&mut conn, chat, &audio)
            .ok()?
            .map(|(m, _)| m)
            .filter(ponte_core_domain::chat::MediaRef::uploaded)
    }

    fn is_gif(&self, chat: &str, id: &str) -> bool {
        let Ok(mut conn) = self.0.conn() else {
            return false;
        };
        ponte_sync::is_gif(&mut conn, chat, id).unwrap_or(false)
    }

    fn view_once(&self, chat: &str, id: &str) -> bool {
        let Ok(mut conn) = self.0.conn() else {
            return false;
        };
        ponte_sync::is_view_once(&mut conn, chat, id).unwrap_or(false)
    }

    fn chat_timer(&self, chat: &str) -> u32 {
        let Ok(mut conn) = self.0.conn() else {
            return 0;
        };
        ponte_sync::chat_timer(&mut conn, chat).unwrap_or(0)
    }

    fn keep_history(&self, key: &str, data: &[u8]) -> Result<(), String> {
        let mut conn = self.0.conn().map_err(|e| e.to_string())?;
        ponte_sync::keep_history_chunk(&mut conn, key, data, ponte_wa_adapter::now_ms())
            .map_err(|e| e.to_string())
    }

    fn drop_history(&self, key: &str) {
        if let Ok(mut conn) = self.0.conn()
            && let Err(e) = ponte_sync::drop_history_chunk(&mut conn, key)
        {
            tracing::warn!(erro = %e, "bloco de histórico aplicado não saiu da caixa");
        }
    }

    fn kept_history(&self) -> Vec<(String, Vec<u8>)> {
        let Ok(mut conn) = self.0.conn() else {
            return Vec::new();
        };
        ponte_sync::kept_history_chunks(&mut conn, 50).unwrap_or_default()
    }

    fn poll_secret(&self, chat: &str, id: &str) -> Option<ponte_wa_adapter::PollSecret> {
        let mut conn = self.0.conn().ok()?;
        let (creator, options, secret) = ponte_sync::poll_secret(&mut conn, chat, id).ok()??;
        Some(ponte_wa_adapter::PollSecret {
            creator,
            options,
            secret,
        })
    }
}

/// Abre (ou cria) a sessão em `dir`.
pub fn open(dir: &Path, kind: EngineKind) -> Session {
    let _ = std::fs::create_dir_all(dir);
    let key = match MasterKey::load_or_create(&dir.join(KEY_FILE)) {
        Ok(k) => Arc::new(k),
        Err(e) => {
            tracing::error!(erro = %e, "chave mestra indisponível");
            return Session {
                db: Err(e.to_string()),
                engine: None,
                key: None,
            };
        }
    };
    let db = AppDb::open(&dir.join(APP_DB), &key).map_err(|e| e.to_string());
    if let Err(e) = &db {
        tracing::error!(erro = %e, "falha ao abrir o banco local");
    }
    // Sem banco, sem motor: não há onde gravar mensagens com segurança.
    let sink: Option<Arc<dyn SyncSink>> = db
        .as_ref()
        .ok()
        .map(|d| Arc::new(DbSink(d.clone())) as Arc<dyn SyncSink>);
    let engine: Option<Arc<dyn WaEngine>> = match (kind, sink) {
        (EngineKind::None, _) | (_, None) => None,
        (EngineKind::Simulated, Some(sink)) => {
            Some(Arc::new(SimulatedEngine::new(sim_script()).with_sink(sink)))
        }
        (EngineKind::Real, Some(sink)) => Some(Arc::new(WhatsAppRustEngine::new(
            dir.join(PROTOCOL_DB),
            key.clone(),
            sink,
        ))),
    };
    Session {
        db,
        engine,
        key: Some(key),
    }
}

/// Apaga com segurança os dados da conta: chave mestra, bancos (com `-wal`/`-shm`) e arquivos temporários.
/// Os logs ficam (já são redigidos). Devolve o que foi apagado.
///
/// No Windows um arquivo aberto não pode ser apagado, e os pools de conexão (r2d2) fecham as conexões em
/// segundo plano alguns instantes depois de descartados. Por isso cada arquivo é tentado de novo, com espera
/// crescente, até um prazo total de 5 s (meta do A05); se ainda falhar, o erro é devolvido.
pub fn wipe(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut removed = vec![];
    for base in [KEY_FILE, APP_DB, PROTOCOL_DB] {
        for suffix in ["", "-wal", "-shm", "-journal", ".tmp"] {
            let p = dir.join(format!("{base}{suffix}"));
            let mut wait = std::time::Duration::from_millis(20);
            loop {
                match std::fs::remove_file(&p) {
                    Ok(()) => {
                        removed.push(p);
                        break;
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                    // 32 = ERROR_SHARING_VIOLATION, 5 = ERROR_ACCESS_DENIED (arquivo ainda aberto por um pool).
                    Err(e)
                        if matches!(e.raw_os_error(), Some(32 | 5))
                            && std::time::Instant::now() < deadline =>
                    {
                        std::thread::sleep(wait);
                        wait = (wait * 2).min(std::time::Duration::from_millis(400));
                    }
                    Err(e) => return Err(e),
                }
            }
        }
    }
    // Mídia baixada (cifrada com chave derivada da chave mestra, que acabou de ser apagada).
    match std::fs::remove_dir_all(dir.join("media")) {
        Ok(()) => removed.push(dir.join("media")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wipe_removes_key_and_databases_but_keeps_logs() {
        let dir = std::env::temp_dir().join(format!("ponte-wipe-{}", rand_suffix()));
        let s = open(&dir, EngineKind::None);
        assert!(s.db.is_ok(), "{:?}", s.db.err());
        drop(s);
        std::fs::create_dir_all(dir.join("logs")).unwrap();
        std::fs::write(dir.join("logs").join("ponte.log"), "x").unwrap();

        let removed = wipe(&dir).unwrap();
        assert!(removed.iter().any(|p| p.ends_with(KEY_FILE)));
        assert!(removed.iter().any(|p| p.ends_with(APP_DB)));
        assert!(!dir.join(KEY_FILE).exists() && !dir.join(APP_DB).exists());
        assert!(dir.join("logs").join("ponte.log").exists());

        // A sessão seguinte nasce com chave nova e banco novo.
        let s2 = open(&dir, EngineKind::None);
        assert!(s2.db.is_ok());
        drop(s2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn rand_suffix() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as u64
    }
}
