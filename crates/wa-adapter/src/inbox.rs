//! Recebimento dos eventos da biblioteca sem perder nenhum.
//!
//! Os tratadores comuns da biblioteca (`Bot::on_event`) recebem por uma caixa de 256 eventos que **descarta** os que
//! não cabem. Ao conectar com muita coisa acumulada, os recibos enchiam essa caixa e o que viesse depois sumia,
//! inclusive o "conectado" (o app ficava em "Conectando" até ser reaberto) e blocos de histórico. Aqui o Ponte assina
//! os eventos direto: o tratador só enfileira, e três trabalhos processam em ordem:
//!
//! - controle: estado da conexão, vinculação, chamadas e preferências. Nunca espera o banco nem a rede;
//! - fatos: recibos, avisos de grupo e mudanças da conta, gravados em lotes;
//! - histórico: blocos grandes, um de cada vez.

use std::collections::HashMap;
use std::sync::{Arc, Weak};
use std::time::Duration;

use ponte_core_domain::DomainEvent;
use ponte_core_domain::chat::SyncFact;
use tokio::sync::{broadcast, mpsc};
use tokio::task::JoinHandle;
use wacore::types::events::{EventHandler, Subscription};
use whatsapp_rust::prelude::{Client, Event};

use crate::SyncSink;
use crate::real::{self, CallsState, Inflight, SharedState};

/// Eventos por lote gravado: uma rajada de recibos vira poucas transações.
const BATCH: usize = 512;
/// Quanto a parada espera o que já chegou ser gravado.
const CLOSE_WAIT: Duration = Duration::from_secs(2);

/// O que os trabalhos precisam do motor.
#[derive(Clone)]
pub(crate) struct Ctx {
    pub state: SharedState,
    pub tx: broadcast::Sender<DomainEvent>,
    pub sink: Arc<dyn SyncSink>,
    pub inflight: Inflight,
    pub calls: CallsState,
}

/// O tratador registrado na biblioteca: roda no caminho do protocolo, então só enfileira.
struct Inbox {
    control: mpsc::UnboundedSender<Arc<Event>>,
    history: mpsc::UnboundedSender<Arc<Event>>,
}

impl EventHandler for Inbox {
    fn handle_event(&self, ev: Arc<Event>) {
        match &*ev {
            // As mensagens entram pelo gancho de durabilidade, antes do ACK.
            Event::Messages(_) => {}
            Event::HistorySync(_) => {
                let _ = self.history.send(ev);
            }
            _ => {
                let _ = self.control.send(ev);
            }
        }
    }
}

/// Assinatura ativa e os trabalhos dela.
pub(crate) struct InboxHandle {
    subscription: Subscription,
    workers: Vec<JoinHandle<()>>,
}

impl InboxHandle {
    /// Para de receber, espera um pouco o que já chegou ser gravado e encerra.
    pub async fn close(self) {
        self.subscription.unsubscribe();
        let end = tokio::time::Instant::now() + CLOSE_WAIT;
        for mut w in self.workers {
            if tokio::time::timeout_at(end, &mut w).await.is_err() {
                w.abort();
            }
        }
    }
}

/// Assina os eventos do cliente. Chamar antes de iniciá-lo.
pub(crate) fn attach(client: &Arc<Client>, ctx: Ctx) -> InboxHandle {
    let (inbox, workers) = spawn(client, ctx);
    InboxHandle {
        subscription: client.subscribe_handler(Arc::new(inbox)),
        workers,
    }
}

fn spawn(client: &Arc<Client>, ctx: Ctx) -> (Inbox, Vec<JoinHandle<()>>) {
    let (control, control_rx) = mpsc::unbounded_channel();
    let (facts, facts_rx) = mpsc::unbounded_channel();
    let (history, history_rx) = mpsc::unbounded_channel();
    let weak = Arc::downgrade(client);
    let workers = vec![
        tokio::spawn(control_loop(control_rx, facts, weak.clone(), ctx.clone())),
        tokio::spawn(facts_loop(facts_rx, weak.clone(), ctx.clone())),
        tokio::spawn(history_loop(history_rx, weak, ctx)),
    ];
    (Inbox { control, history }, workers)
}

async fn control_loop(
    mut rx: mpsc::UnboundedReceiver<Arc<Event>>,
    facts: mpsc::UnboundedSender<Arc<Event>>,
    client: Weak<Client>,
    ctx: Ctx,
) {
    while let Some(ev) = rx.recv().await {
        let Some(client) = client.upgrade() else {
            return;
        };
        real::on_control_event(&ev, &client, &ctx);
        if !matches!(*ev, Event::ChatPresence(_)) {
            let _ = facts.send(ev);
        }
    }
}

async fn facts_loop(mut rx: mpsc::UnboundedReceiver<Arc<Event>>, client: Weak<Client>, ctx: Ctx) {
    let mut batch = Vec::new();
    while rx.recv_many(&mut batch, BATCH).await > 0 {
        let Some(client) = client.upgrade() else {
            return;
        };
        let mut facts = Vec::new();
        for ev in batch.drain(..) {
            facts.extend(real::event_facts(&ev, &client, &ctx.inflight).await);
        }
        if facts.is_empty() {
            continue;
        }
        real::canonicalize(&client, &mut facts, HashMap::new()).await;
        drop(client);
        save(&ctx, facts).await;
    }
}

/// Grava o lote. Se falhar, tenta de novo e depois fato por fato: um só com defeito não leva os outros junto.
async fn save(ctx: &Ctx, facts: Vec<SyncFact>) {
    let n = facts.len();
    if let Err(e) = real::apply_blocking(ctx.sink.clone(), facts.clone()).await {
        tracing::warn!(erro = %e, fatos = n, "lote da sincronização não gravado; tentando de novo");
        tokio::time::sleep(Duration::from_millis(500)).await;
        if real::apply_blocking(ctx.sink.clone(), facts.clone())
            .await
            .is_err()
        {
            let mut failed = 0;
            for f in facts {
                if let Err(e) = real::apply_blocking(ctx.sink.clone(), vec![f]).await {
                    tracing::error!(erro = %e, "falha ao aplicar sincronização");
                    failed += 1;
                    // O banco todo está indisponível: insistir seguraria a fila à toa.
                    if failed >= 5 {
                        break;
                    }
                }
            }
        }
    }
    tracing::debug!(fatos = n, "sincronização aplicada");
    let _ = ctx.tx.send(DomainEvent::ChatsChanged);
}

async fn history_loop(mut rx: mpsc::UnboundedReceiver<Arc<Event>>, client: Weak<Client>, ctx: Ctx) {
    while let Some(ev) = rx.recv().await {
        let Some(client) = client.upgrade() else {
            return;
        };
        if let Event::HistorySync(h) = &*ev {
            real::apply_history(h, &client, ctx.sink.clone(), &ctx.tx).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ponte_core_domain::ConnectionState;
    use std::sync::Mutex;
    use whatsapp_rust::prelude::Bot;
    use whatsapp_rust::types::events as ev;

    /// Banco lento, como numa rajada de verdade.
    #[derive(Default)]
    struct SlowSink {
        ids: Mutex<Vec<String>>,
        applies: Mutex<usize>,
    }

    impl SyncSink for SlowSink {
        fn apply(&self, facts: Vec<SyncFact>) -> Result<(), String> {
            std::thread::sleep(Duration::from_millis(20));
            *self.applies.lock().unwrap() += 1;
            for f in facts {
                if let SyncFact::Status { id, .. } = f {
                    self.ids.lock().unwrap().push(id);
                }
            }
            Ok(())
        }
    }

    async fn client() -> (tempfile_dir::Dir, Arc<Client>) {
        let dir = tempfile_dir::Dir::new();
        let key = ponte_security::MasterKey::generate();
        let db = crate::protocol_db::open(&dir.0.join("protocol.db"), &key)
            .await
            .unwrap();
        let store = db.create_device().await.unwrap();
        // Só monta o cliente; sem `spawn` nada vai à rede.
        let bot = Bot::builder().with_backend(store).build().await.unwrap();
        (dir, bot.client())
    }

    mod tempfile_dir {
        pub struct Dir(pub std::path::PathBuf);
        impl Dir {
            pub fn new() -> Self {
                let d = std::env::temp_dir().join(format!("ponte-inbox-{}", rand::random::<u64>()));
                std::fs::create_dir_all(&d).unwrap();
                Self(d)
            }
        }
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }

    fn receipt(i: usize) -> Arc<Event> {
        let chat: whatsapp_rust::prelude::Jid = "5511900000001@s.whatsapp.net".parse().unwrap();
        Arc::new(Event::Receipt(
            ev::Receipt::builder()
                .source(wacore::types::message::MessageSource {
                    chat: chat.clone(),
                    sender: chat,
                    ..Default::default()
                })
                .message_ids(vec![format!("M{i}").into()])
                .timestamp(wacore::time::from_millis_or_now(1_700_000_000_000))
                .r#type(wacore::types::presence::ReceiptType::Read)
                .offline(true)
                .build(),
        ))
    }

    fn connected() -> Arc<Event> {
        Arc::new(Event::Connected(ev::Connected::builder().build()))
    }

    const FLOOD: usize = 3_000;

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_flood_of_receipts_never_loses_connected_or_receipts() {
        let (_dir, client) = client().await;
        let sink = Arc::new(SlowSink::default());
        let (tx, _rx) = broadcast::channel(16);
        let state: SharedState = Arc::new(Mutex::new(ConnectionState::Connecting));
        let (inbox, workers) = spawn(
            &client,
            Ctx {
                state: state.clone(),
                tx,
                sink: sink.clone(),
                inflight: Default::default(),
                calls: Default::default(),
            },
        );
        for i in 0..FLOOD {
            inbox.handle_event(receipt(i));
        }
        inbox.handle_event(connected());

        // O estado muda sem esperar a gravação dos recibos.
        let t0 = std::time::Instant::now();
        while *state.lock().unwrap() != ConnectionState::Connected {
            assert!(
                t0.elapsed() < Duration::from_secs(5),
                "o \"conectado\" se perdeu"
            );
            tokio::time::sleep(Duration::from_millis(2)).await;
        }

        drop(inbox);
        for w in workers {
            w.await.unwrap();
        }
        let ids = sink.ids.lock().unwrap().clone();
        let want: Vec<String> = (0..FLOOD).map(|i| format!("M{i}")).collect();
        assert_eq!(ids, want, "todos os recibos, em ordem");
        let applies = *sink.applies.lock().unwrap();
        assert!(applies <= 40, "gravados em lotes, não um a um: {applies}");
    }

    /// Reproduz a causa: com o recebimento padrão da biblioteca (o que o Ponte usava) o "conectado" some. Se um dia
    /// este teste falhar, a biblioteca deixou de descartar.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_library_default_delivery_drops_connected_in_a_flood() {
        use whatsapp_rust::{CallbackEventHandler, EventDelivery};
        let (_dir, client) = client().await;
        let sink: Arc<dyn SyncSink> = Arc::new(SlowSink::default());
        let seen = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (s2, seen2) = (sink.clone(), seen.clone());
        let h = CallbackEventHandler::from_callback(
            &client,
            wacore::types::events::EventInterest::ALL,
            EventDelivery::default(),
            move |ev, _| {
                let (sink, seen) = (s2.clone(), seen2.clone());
                async move {
                    if matches!(*ev, Event::Connected(_)) {
                        seen.store(true, std::sync::atomic::Ordering::SeqCst);
                    }
                    if let Event::Receipt(r) = &*ev {
                        let _ = real::apply_blocking(sink, crate::convert::receipt_facts(r)).await;
                    }
                }
            },
        );
        for i in 0..FLOOD {
            h.handle_event(receipt(i));
        }
        h.handle_event(connected());
        while h.stats().callbacks_completed < h.stats().accepted {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(h.stats().dropped_full > 0);
        assert!(!seen.load(std::sync::atomic::Ordering::SeqCst));
    }
}
