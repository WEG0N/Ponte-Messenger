//! Fila de saída (C01). Sem dependência do Tauri, para ser testável com o motor simulado.
//!
//! - A mensagem é gravada como pendente **antes** do primeiro envio, com o id definitivo (gerado pelo motor).
//!   Se o app cair, ela continua na fila e sai quando o app voltar.
//! - Cada nova tentativa reaproveita o mesmo id. O destinatário descarta ids repetidos, então reenviar nunca
//!   duplica a mensagem.
//! - A linha sai da fila só quando o servidor confirma (`SyncFact::Status` ≥ enviada). Sem confirmação no prazo,
//!   a mensagem é reenviada.
//! - Sem conexão, nada conta como tentativa: a fila espera a reconexão.

use std::sync::Arc;
use std::time::Duration;

use ponte_core_domain::{ConnectionState, DomainEvent};
use ponte_store::AppDb;
use ponte_wa_adapter::{EngineError, WaEngine, now_ms};
use tokio::sync::Notify;

/// Prazo para a confirmação do servidor antes de reenviar.
pub const ACK_WAIT_MS: i64 = 20_000;
/// Tentativas antes de desistir e mostrar "não enviada" (com "Tentar de novo").
pub const MAX_ATTEMPTS: i64 = 10;
/// Intervalo máximo entre verificações da fila.
const IDLE: Duration = Duration::from_secs(30);

/// Espera entre tentativas depois de uma falha: 1 s, 2 s, 4 s… até 60 s.
pub fn backoff_ms(attempts: i64) -> i64 {
    1_000i64
        .saturating_mul(1 << attempts.clamp(0, 6))
        .min(60_000)
}

/// Laço de envio de um motor. Termina quando o motor é desvinculado ou o canal de eventos fecha.
/// `wake` acorda o laço na hora (mensagem nova na fila); `changed` avisa a interface que algo mudou.
/// Onde ficam os arquivos de mídia cifrados e a chave para abri-los (mensagens com mídia).
pub type MediaStore = Option<(std::path::PathBuf, Arc<ponte_security::MasterKey>)>;

pub async fn run(
    db: AppDb,
    engine: Arc<dyn WaEngine>,
    wake: Arc<Notify>,
    changed: Arc<dyn Fn() + Send + Sync>,
    media: MediaStore,
) {
    let mut rx = engine.subscribe();
    loop {
        if engine.state() == ConnectionState::Connected {
            drain(&db, &engine, &changed, &media).await;
            drain_actions(&db, &engine, &changed).await;
        }
        let wait = match blocking(&db, ponte_sync::next_outbox_at).await {
            Ok(Some(at)) => {
                Duration::from_millis(u64::try_from(at - now_ms()).unwrap_or(0)).min(IDLE)
            }
            _ => IDLE,
        };
        tokio::select! {
            () = wake.notified() => {}
            () = tokio::time::sleep(wait) => {}
            // Só a conexão interessa: numa sincronização chegam centenas de outros eventos, e olhar a fila a cada um
            // disputaria o banco com a gravação das mensagens.
            s = connection_change(&mut rx) => match s {
                Some(ConnectionState::LoggedOut) | None => break,
                Some(_) => {}
            },
        }
    }
}

/// Espera a conexão mudar; `None` quando o canal fecha. Se eventos se perderam, devolve o último estado como
/// "conectando", para a fila ser conferida de novo (o estado de verdade é lido do motor).
async fn connection_change(
    rx: &mut tokio::sync::broadcast::Receiver<DomainEvent>,
) -> Option<ConnectionState> {
    use tokio::sync::broadcast::error::RecvError;
    loop {
        match rx.recv().await {
            Ok(DomainEvent::ConnectionChanged(s)) => return Some(s),
            Ok(_) => {}
            Err(RecvError::Lagged(_)) => return Some(ConnectionState::Connecting),
            Err(RecvError::Closed) => return None,
        }
    }
}

/// Envia tudo o que venceu, na ordem em que foi escrito. Para ao perder a conexão.
async fn drain(
    db: &AppDb,
    engine: &Arc<dyn WaEngine>,
    changed: &Arc<dyn Fn() + Send + Sync>,
    media: &MediaStore,
) {
    loop {
        let now = now_ms();
        let items = match blocking(db, move |c| ponte_sync::due_outbox(c, now, 50)).await {
            Ok(items) if !items.is_empty() => items,
            Ok(_) => return,
            Err(e) => {
                tracing::error!(erro = %e, "falha ao ler a fila de saída");
                return;
            }
        };
        for it in items {
            let attempts = it.attempts + 1;
            let (chat, id) = (it.chat.clone(), it.id.clone());
            let r = send_one(db, engine, media, &it).await;
            let now = now_ms();
            let step = match r {
                Ok(()) => Step::Reschedule(now + ACK_WAIT_MS),
                Err(EngineError::Offline | EngineError::NotRunning) => return,
                Err(EngineError::Rejected(why)) => {
                    tracing::warn!(motivo = %why, "envio recusado; desistindo");
                    Step::GiveUp
                }
                Err(e) if attempts >= MAX_ATTEMPTS => {
                    tracing::warn!(erro = %e, tentativas = attempts, "envio falhou; desistindo");
                    Step::GiveUp
                }
                Err(e) => {
                    tracing::debug!(erro = %e, tentativas = attempts, "envio falhou; nova tentativa");
                    Step::Reschedule(now + backoff_ms(attempts))
                }
            };
            let res = match step {
                Step::Reschedule(at) => {
                    blocking(db, move |c| {
                        ponte_sync::outbox_reschedule(c, &chat, &id, attempts, at)
                    })
                    .await
                }
                Step::GiveUp => {
                    let r =
                        blocking(db, move |c| ponte_sync::outbox_give_up(c, &chat, &id, now)).await;
                    changed();
                    r
                }
            };
            if let Err(e) = res {
                tracing::error!(erro = %e, "falha ao atualizar a fila de saída");
                return;
            }
        }
    }
}

/// Ações feitas sem conexão (reagir, editar, apagar, favoritar, fixar), na ordem. Recusada ou falhando 10 vezes, sai
/// da fila (o efeito local fica, como no app oficial sem conexão).
async fn drain_actions(
    db: &AppDb,
    engine: &Arc<dyn WaEngine>,
    changed: &Arc<dyn Fn() + Send + Sync>,
) {
    let items = match blocking(db, |c| ponte_sync::due_actions(c, 50)).await {
        Ok(items) => items,
        Err(e) => {
            tracing::error!(erro = %e, "falha ao ler a fila de ações");
            return;
        }
    };
    for it in items {
        let target = ponte_wa_adapter::MsgRef {
            id: it.id.clone(),
            from_me: it.from_me,
            sender: it.sender.clone(),
            ts_ms: it.ts_ms,
        };
        let r = engine.message_action(&it.chat, &target, &it.action).await;
        let (chat, id, kind) = (it.chat.clone(), it.id.clone(), it.kind.clone());
        let res = match r {
            Err(EngineError::Offline | EngineError::NotRunning) => return,
            Ok(()) => blocking(db, move |c| ponte_sync::finish_action(c, &chat, &id, &kind)).await,
            Err(e) if it.attempts + 1 >= MAX_ATTEMPTS => {
                tracing::warn!(erro = %e, acao = %it.kind, "ação sem conexão não foi aceita; desistindo");
                blocking(db, move |c| ponte_sync::finish_action(c, &chat, &id, &kind)).await
            }
            Err(e) => {
                tracing::debug!(erro = %e, acao = %it.kind, "ação sem conexão falhou; nova tentativa");
                blocking(db, move |c| ponte_sync::bump_action(c, &chat, &id, &kind)).await
            }
        };
        if let Err(e) = res {
            tracing::error!(erro = %e, "falha ao atualizar a fila de ações");
            return;
        }
        changed();
    }
}

/// Envia um item: texto, ou mídia (sobe uma vez só, guarda o resultado e manda a mensagem).
async fn send_one(
    db: &AppDb,
    engine: &Arc<dyn WaEngine>,
    store: &MediaStore,
    it: &ponte_sync::OutboxItem,
) -> Result<(), EngineError> {
    let (c, i) = (it.chat.clone(), it.id.clone());
    let media = blocking(db, move |x| ponte_sync::media_ref(x, &c, &i))
        .await
        .map_err(EngineError::Sink)?;
    let (c2, i2) = (it.chat.clone(), it.id.clone());
    if let Some(score) = blocking(db, move |x| ponte_sync::forward_score(x, &c2, &i2))
        .await
        .map_err(EngineError::Sink)?
    {
        // Encaminhada: mídia já no servidor, rótulo "Encaminhada" (com a contagem de encaminhamentos).
        let text = Some(it.body.as_str()).filter(|b| !b.trim().is_empty());
        return engine
            .send_forward(
                &it.chat,
                &it.id,
                text,
                media.as_ref().map(|(m, _)| m),
                score,
            )
            .await;
    }
    let caption = Some(it.body.as_str()).filter(|b| !b.trim().is_empty());
    let Some((mut m, local)) = media else {
        return engine
            .send_text(&it.chat, &it.id, &it.body, it.quote.as_ref())
            .await;
    };
    if !m.uploaded() {
        let (dir, key) = store
            .clone()
            .ok_or_else(|| EngineError::Storage("mídia indisponível".into()))?;
        let file = local.ok_or_else(|| EngineError::Rejected("o arquivo da mídia sumiu".into()))?;
        let path = dir.join(&file);
        let src = tokio::task::spawn_blocking(move || {
            ponte_security::media_file::EncFile::open(&path, &key, &file)
        })
        .await
        .map_err(|e| EngineError::Storage(e.to_string()))?
        .map_err(|e| EngineError::Rejected(format!("o arquivo da mídia sumiu: {e}")))?;
        let up = engine.upload_media(m.kind, src, &dir).await?;
        let (c, i, u) = (it.chat.clone(), it.id.clone(), up.clone());
        blocking(db, move |x| ponte_sync::set_media_uploaded(x, &c, &i, &u))
            .await
            .map_err(EngineError::Sink)?;
        m.direct_path = up.direct_path;
        m.media_key = up.media_key;
        m.file_enc_sha256 = up.file_enc_sha256;
        m.file_sha256 = up.file_sha256;
        m.file_length = up.file_length;
        m.url = up.url;
        m.sidecar = up.sidecar;
        m.key_timestamp = up.key_timestamp;
    }
    if m.kind == ponte_core_domain::chat::MessageKind::Sticker {
        upload_sticker_audio(engine, db, store, &it.chat, &it.id).await?;
    }
    engine
        .send_media(&it.chat, &it.id, &m, caption, it.quote.as_ref())
        .await
}

/// Figurinha com som (0.1.14): o áudio é a mídia `{id}#audio` e sobe antes da figurinha ser mandada.
async fn upload_sticker_audio(
    engine: &Arc<dyn WaEngine>,
    db: &AppDb,
    store: &MediaStore,
    chat: &str,
    id: &str,
) -> Result<(), EngineError> {
    let audio_id = format!("{id}{}", ponte_wa_adapter::STICKER_AUDIO_SUFFIX);
    let (c, i) = (chat.to_owned(), audio_id.clone());
    let found = blocking(db, move |x| ponte_sync::media_ref(x, &c, &i))
        .await
        .map_err(EngineError::Sink)?;
    let Some((audio, local)) = found else {
        return Ok(());
    };
    if audio.uploaded() {
        return Ok(());
    }
    let (dir, key) = store
        .clone()
        .ok_or_else(|| EngineError::Storage("mídia indisponível".into()))?;
    let file = local.ok_or_else(|| EngineError::Rejected("o som da figurinha sumiu".into()))?;
    let path = dir.join(&file);
    let src = tokio::task::spawn_blocking(move || {
        ponte_security::media_file::EncFile::open(&path, &key, &file)
    })
    .await
    .map_err(|e| EngineError::Storage(e.to_string()))?
    .map_err(|e| EngineError::Rejected(format!("o som da figurinha sumiu: {e}")))?;
    let up = engine
        .upload_media(ponte_core_domain::chat::MessageKind::Audio, src, &dir)
        .await?;
    let (c, i) = (chat.to_owned(), audio_id);
    blocking(db, move |x| ponte_sync::set_media_uploaded(x, &c, &i, &up))
        .await
        .map_err(EngineError::Sink)
}

enum Step {
    Reschedule(i64),
    GiveUp,
}

async fn blocking<T: Send + 'static>(
    db: &AppDb,
    f: impl FnOnce(&mut diesel::SqliteConnection) -> Result<T, ponte_sync::SyncError> + Send + 'static,
) -> Result<T, String> {
    let db = db.clone();
    tokio::task::spawn_blocking(move || {
        let mut c = db.conn().map_err(|e| e.to_string())?;
        f(&mut c).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::DbSink;
    use ponte_core_domain::chat::MessageStatus;
    use ponte_security::MasterKey;
    use ponte_wa_engine_sim::{SimNet, SimulatedEngine, scripts};

    #[test]
    fn backoff_grows_and_caps() {
        assert_eq!(backoff_ms(1), 2_000);
        assert_eq!(backoff_ms(3), 8_000);
        assert_eq!(backoff_ms(40), 60_000);
    }

    fn temp_db() -> (std::path::PathBuf, AppDb) {
        // Contador: dois testes podem começar no mesmo milissegundo.
        static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "ponte-outbox-{}-{}-{n}",
            std::process::id(),
            now_ms()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db = AppDb::open(&dir.join("app.db"), &MasterKey::generate()).unwrap();
        (dir, db)
    }

    /// Critério da Fase 5: 0 duplicatas e 0 perdas em 10 000 mensagens com quedas de rede forçadas.
    /// Envios falham (5 %), ACKs se perdem (5 %) e a conexão cai e volta várias vezes durante o envio.
    /// Volume: `PONTE_OUTBOX_MESSAGES` (padrão 2 000 na suíte normal; o critério da fase roda com 10 000).
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn ten_thousand_messages_with_network_drops_no_loss_no_duplicates() {
        let n: usize = std::env::var("PONTE_OUTBOX_MESSAGES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(2_000);
        let (dir, db) = temp_db();
        let engine = Arc::new(
            SimulatedEngine::new(scripts::linked())
                .with_sink(Arc::new(DbSink(db.clone())))
                .with_net(SimNet {
                    send_failure: 0.05,
                    ack_loss: 0.05,
                    receipts: false,
                    ack_delay: Duration::from_millis(2),
                    seed: 0x5EED,
                }),
        );
        let received = engine.received();
        let mut rx = engine.subscribe();
        engine.start().await.unwrap();
        while !matches!(
            rx.recv().await,
            Ok(DomainEvent::ConnectionChanged(ConnectionState::Connected))
        ) {}

        let chats = [
            "5500900000001@s.whatsapp.net",
            "5500900000002@s.whatsapp.net",
            "120363000000000001@g.us",
        ];
        let mut ids = Vec::with_capacity(n);
        for i in 0..n {
            let id = engine.new_message_id().await.unwrap();
            let chat = chats[i % chats.len()];
            let (db2, id2) = (db.clone(), id.clone());
            blocking(&db2, move |c| {
                ponte_sync::enqueue_text(c, chat, &id2, &format!("mensagem {i}"), None, now_ms())
            })
            .await
            .unwrap();
            ids.push(id);
        }

        let wake = Arc::new(Notify::new());
        let task = tokio::spawn(run(
            db.clone(),
            engine.clone() as Arc<dyn WaEngine>,
            wake.clone(),
            Arc::new(|| {}),
            None,
        ));
        wake.notify_one();

        // Quedas de rede durante o envio.
        for _ in 0..6 {
            tokio::time::sleep(Duration::from_millis(150)).await;
            engine.force_state(ConnectionState::Disconnected {
                retry_in_secs: Some(1),
            });
            tokio::time::sleep(Duration::from_millis(80)).await;
            engine.force_state(ConnectionState::Connected);
        }

        // Espera até tudo confirmado (reenvios por ACK perdido têm prazo de 20 s; o teste encurta acordando a
        // fila e reagendando o que estiver aguardando).
        let deadline = std::time::Instant::now() + Duration::from_secs(240);
        loop {
            let pending = blocking(&db, |c| ponte_sync::due_outbox(c, i64::MAX, 1))
                .await
                .unwrap();
            if pending.is_empty() {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "fila não esvaziou a tempo"
            );
            // Antecipa os reenvios que aguardam ACK (o prazo real é de 20 s).
            blocking(&db, |c| {
                use diesel::RunQueryDsl;
                diesel::sql_query("UPDATE outbox SET next_at = 0").execute(c)?;
                Ok(())
            })
            .await
            .unwrap();
            wake.notify_one();
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        task.abort();

        // 0 perdas: todas chegaram ao destinatário e estão confirmadas no banco.
        let got = received.lock().unwrap().clone();
        let lost: Vec<_> = ids.iter().filter(|id| !got.contains_key(*id)).collect();
        assert!(lost.is_empty(), "{} mensagens perdidas", lost.len());
        let mut total = 0;
        for chat in chats {
            let mut c = db.conn().unwrap();
            let msgs = ponte_sync::messages(&mut c, chat, None, 500).unwrap();
            assert!(
                msgs.iter()
                    .all(|m| m.status >= Some(MessageStatus::Sent) && !m.failed)
            );
            total += count(&mut c, chat);
        }
        // 0 duplicatas: exatamente uma linha por mensagem no banco, e o destinatário só viu ids conhecidos
        // (reenvios usam o mesmo id e são descartados por ele).
        assert_eq!(total, n, "linhas no banco ≠ mensagens enviadas");
        assert_eq!(got.len(), n);
        let resent = got.values().filter(|&&k| k > 1).count();
        eprintln!(
            "{n} mensagens; {resent} reenviadas com o mesmo id (ACK perdido ou queda); 0 perdas; 0 duplicatas"
        );
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn count(c: &mut diesel::SqliteConnection, chat: &str) -> usize {
        use diesel::RunQueryDsl;
        #[derive(diesel::QueryableByName)]
        struct N {
            #[diesel(sql_type = diesel::sql_types::BigInt)]
            n: i64,
        }
        let r: N =
            diesel::sql_query("SELECT COUNT(*) AS n FROM messages WHERE chat = ? AND from_me = 1")
                .bind::<diesel::sql_types::Text, _>(chat)
                .get_result(c)
                .unwrap();
        usize::try_from(r.n).unwrap()
    }

    #[tokio::test]
    async fn offline_does_not_burn_attempts() {
        let (dir, db) = temp_db();
        let engine = Arc::new(SimulatedEngine::new(vec![]).with_sink(Arc::new(DbSink(db.clone()))));
        engine.start().await.unwrap(); // roteiro vazio: nunca conecta
        let id = engine.new_message_id().await.unwrap();
        let chat = "5500900000001@s.whatsapp.net";
        let id2 = id.clone();
        blocking(&db, move |c| {
            ponte_sync::enqueue_text(c, chat, &id2, "oi", None, 1)
        })
        .await
        .unwrap();
        drain(
            &db,
            &(engine.clone() as Arc<dyn WaEngine>),
            &(Arc::new(|| {}) as Arc<dyn Fn() + Send + Sync>),
            &None,
        )
        .await;
        let due = blocking(&db, |c| ponte_sync::due_outbox(c, i64::MAX, 10))
            .await
            .unwrap();
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].attempts, 0, "sem conexão não conta como tentativa");
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ação feita sem conexão: fica na fila enquanto o motor não conecta e sai quando conecta.
    #[tokio::test]
    async fn offline_actions_are_sent_after_connecting() {
        use ponte_core_domain::chat::MessageAction;
        let chat = "5500900000001@s.whatsapp.net";
        let queue = |db: &AppDb| {
            let db = db.clone();
            async move {
                blocking(&db, |c| ponte_sync::due_actions(c, 10))
                    .await
                    .unwrap()
            }
        };
        let changed = Arc::new(|| {}) as Arc<dyn Fn() + Send + Sync>;
        let (dir, db) = temp_db();
        blocking(&db, move |c| {
            ponte_sync::enqueue_action(
                c,
                chat,
                "M1",
                &MessageAction::Star { starred: true },
                false,
                None,
                1,
                2,
            )
        })
        .await
        .unwrap();
        // Sem conexão: continua na fila, sem gastar tentativa.
        let offline =
            Arc::new(SimulatedEngine::new(vec![]).with_sink(Arc::new(DbSink(db.clone()))));
        offline.start().await.unwrap();
        drain_actions(&db, &(offline.clone() as Arc<dyn WaEngine>), &changed).await;
        let q = queue(&db).await;
        assert_eq!((q.len(), q[0].attempts), (1, 0));
        // Conectado: sai da fila.
        let online = Arc::new(
            SimulatedEngine::new(scripts::linked()).with_sink(Arc::new(DbSink(db.clone()))),
        );
        let mut rx = online.subscribe();
        online.start().await.unwrap();
        while !matches!(
            rx.recv().await,
            Ok(DomainEvent::ConnectionChanged(ConnectionState::Connected))
        ) {}
        drain_actions(&db, &(online.clone() as Arc<dyn WaEngine>), &changed).await;
        assert!(queue(&db).await.is_empty());
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Mídia: sobe uma vez, guarda o resultado (reenvio não sobe de novo) e manda a mensagem.
    #[tokio::test]
    async fn media_is_uploaded_once_and_sent() {
        use ponte_core_domain::chat::{MediaRef, MessageKind};
        use std::io::Write;
        let (dir, db) = temp_db();
        let key = Arc::new(MasterKey::generate());
        let engine = Arc::new(
            SimulatedEngine::new(scripts::linked())
                .with_sink(Arc::new(DbSink(db.clone())))
                .with_net(SimNet {
                    receipts: false,
                    ack_delay: Duration::from_millis(5),
                    ..SimNet::default()
                }),
        );
        let mut rx = engine.subscribe();
        engine.start().await.unwrap();
        while !matches!(
            rx.recv().await,
            Ok(DomainEvent::ConnectionChanged(ConnectionState::Connected))
        ) {}
        let media_dir = dir.join("media");
        std::fs::create_dir_all(&media_dir).unwrap();
        {
            let mut f =
                ponte_security::media_file::EncFile::create(&media_dir.join("f00d"), &key, "f00d")
                    .unwrap();
            f.write_all(&vec![42u8; 300_000]).unwrap();
        }
        let chat = "5500900000001@s.whatsapp.net";
        let id = engine.new_message_id().await.unwrap();
        let id2 = id.clone();
        blocking(&db, move |c| {
            ponte_sync::enqueue_media(
                c,
                chat,
                &id2,
                Some("legenda"),
                None,
                MediaRef {
                    kind: MessageKind::Image,
                    direct_path: String::new(),
                    media_key: vec![],
                    file_enc_sha256: vec![],
                    file_sha256: vec![],
                    file_length: 300_000,
                    mimetype: Some("image/jpeg".into()),
                    file_name: None,
                    width: Some(10),
                    height: Some(10),
                    duration_secs: None,
                    thumbnail: None,
                    waveform: None,
                    url: None,
                    sidecar: None,
                    key_timestamp: None,
                },
                "f00d",
                now_ms(),
            )
        })
        .await
        .unwrap();
        let store: MediaStore = Some((media_dir, key));
        drain(
            &db,
            &(engine.clone() as Arc<dyn WaEngine>),
            &(Arc::new(|| {}) as Arc<dyn Fn() + Send + Sync>),
            &store,
        )
        .await;
        let id3 = id.clone();
        let (m, local) = blocking(&db, move |c| ponte_sync::media_ref(c, chat, &id3))
            .await
            .unwrap()
            .unwrap();
        assert!(m.uploaded(), "resultado do upload guardado");
        assert_eq!(
            local.as_deref(),
            Some("f00d"),
            "o original continua para mostrar aqui"
        );
        assert_eq!(engine.received().lock().unwrap().get(&id), Some(&1));
        tokio::time::sleep(Duration::from_millis(100)).await;
        let msgs = blocking(&db, move |c| ponte_sync::messages(c, chat, None, 10))
            .await
            .unwrap();
        assert!(msgs[0].status >= Some(MessageStatus::Sent));
        assert_eq!(msgs[0].body.as_deref(), Some("legenda"));
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
