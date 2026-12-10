//! Motor simulado: reproduz um roteiro de eventos sem tocar no WhatsApp (ADR 0009).
//!
//! Serve para testes automatizados e para desenvolver a interface sem conta real. A interface sempre informa
//! quando o motor ativo é o simulado; ele nunca é usado em build de produção sem essa indicação.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use ponte_core_domain::chat::{
    Activity, ChatAction, MessageAction, MessageStatus, Quote, SyncFact,
};
use ponte_core_domain::group::{GroupAction, GroupInfo, GroupMember, GroupRole};
use ponte_core_domain::{ConnectionState, DomainEvent, PairingSecret};
use ponte_wa_adapter::{
    EngineError, MemberRefused, MsgRef, ReadMark, SyncSink, WaEngine, fact_for_message_action,
    facts_for_action, now_ms,
};
use tokio::sync::broadcast;
use tokio::task::JoinHandle;

#[derive(Clone, Debug)]
pub enum Step {
    Emit(DomainEvent),
    Wait(Duration),
    /// Grava fatos no banco (pelo `SyncSink`) e avisa `ChatsChanged`, como o motor real faz com o histórico.
    Sync(Vec<SyncFact>),
    /// Mensagem fictícia recebida "ao vivo" (grava e emite `NewMessages`, para testar os avisos).
    Incoming {
        chat: String,
        text: String,
    },
    /// Longa duração (Fase 13): mensagens fictícias sem parar, uma a cada `interval_ms`, em 40 conversas, e uma queda
    /// com reconexão a cada `reconnect_every` mensagens. Só termina quando o motor para.
    Soak {
        interval_ms: u64,
        reconnect_every: u32,
    },
    /// Chamada de voz fictícia recebida (toca até atender, recusar ou o tempo acabar).
    IncomingCall {
        from: String,
    },
}

/// Chamada simulada: com quem, quem ligou e quando foi atendida.
#[derive(Clone)]
struct SimCall {
    peer: String,
    from_me: bool,
    started_ms: i64,
    answered_ms: Option<i64>,
    ringing: bool,
    /// Em grupo: quem está na chamada (o vídeo devolvido sai em nome do primeiro).
    people: Vec<String>,
}

type SimCalls = Arc<Mutex<HashMap<String, SimCall>>>;

/// Canais criados no simulado (H05): o canal e os textos publicados nele.
type OwnedChannels =
    Arc<Mutex<HashMap<String, (ponte_core_domain::channel::ChannelInfo, Vec<String>)>>>;

fn call_record(id: &str, c: &SimCall, outcome: ponte_core_domain::call::CallOutcome) -> SyncFact {
    SyncFact::Call(ponte_core_domain::call::CallRecord {
        id: id.to_owned(),
        peer: c.peer.clone(),
        from_me: c.from_me,
        video: false,
        group: None,
        started_ms: c.started_ms,
        duration_secs: c.answered_ms.map_or(0, |a| {
            u32::try_from((now_ms() - a).max(0) / 1000).unwrap_or(0)
        }),
        outcome,
        at_ms: now_ms(),
    })
}

/// Roteiros prontos.
pub mod scripts {
    use super::*;

    /// Conta já vinculada: conecta.
    pub fn linked() -> Vec<Step> {
        vec![
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::Connecting)),
            Step::Wait(Duration::from_millis(300)),
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::Connected)),
        ]
    }

    /// Sem conta: emite um QR, a vinculação é concluída e conecta.
    pub fn pairing_then_connected() -> Vec<Step> {
        vec![
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::Pairing)),
            Step::Emit(DomainEvent::PairingQr {
                code: PairingSecret::new("SIMULADO-NAO-E-UM-QR-REAL"),
                valid_for_secs: 20,
            }),
            Step::Wait(Duration::from_millis(500)),
            Step::Emit(DomainEvent::PairingSucceeded),
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::Connecting)),
            Step::Wait(Duration::from_millis(200)),
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::Connected)),
        ]
    }

    /// Conectado; depois o celular remove este dispositivo (A05).
    pub fn logged_out_by_phone() -> Vec<Step> {
        let mut s = linked();
        s.extend([
            Step::Wait(Duration::from_millis(500)),
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::LoggedOut)),
        ]);
        s
    }

    /// Conectado e com conversas sintéticas sincronizadas (para desenvolver a interface sem conta real).
    /// Todos os nomes e números são fictícios e o motor simulado é sinalizado na interface.
    pub fn linked_with_chats() -> Vec<Step> {
        let mut s = linked();
        s.push(Step::Sync(synthetic::chats(40)));
        s.push(Step::Sync(synthetic::statuses(now_ms())));
        s
    }

    /// Conectado, com conversas sintéticas; depois de 3 s chega uma chamada fictícia de voz.
    pub fn with_incoming_call() -> Vec<Step> {
        let mut s = linked_with_chats();
        s.extend([
            Step::Wait(Duration::from_secs(3)),
            Step::IncomingCall {
                from: "5500900000002@s.whatsapp.net".into(),
            },
        ]);
        s
    }

    /// Conectado, com conversas sintéticas; depois de 4 s chega uma mensagem fictícia (avisos do Windows).
    pub fn with_incoming() -> Vec<Step> {
        let mut s = linked_with_chats();
        s.extend([
            Step::Wait(Duration::from_secs(4)),
            Step::Incoming {
                chat: "5500900000002@s.whatsapp.net".into(),
                text: "Mensagem de teste chegando agora (motor simulado)".into(),
            },
        ]);
        s
    }

    /// Conta comercial fictícia (C26, C32): conversas sintéticas, etiquetas coloridas, respostas rápidas e
    /// mensagens de empresa com botões e lista. Para revisar a interface comercial sem conta Business real.
    pub fn business() -> Vec<Step> {
        let mut s = linked_with_chats();
        s.push(Step::Sync(synthetic::business(now_ms())));
        s
    }

    /// Longa duração (Fase 13): conversas fictícias e tráfego sem parar, com quedas periódicas.
    pub fn soak(interval_ms: u64) -> Vec<Step> {
        let mut s = linked_with_chats();
        s.push(Step::Soak {
            interval_ms,
            reconnect_every: 200,
        });
        s
    }

    /// Conecta, cai e reconecta.
    pub fn flaky_network() -> Vec<Step> {
        let mut s = linked();
        s.extend([
            Step::Wait(Duration::from_millis(300)),
            Step::Emit(DomainEvent::ConnectionChanged(
                ConnectionState::Disconnected {
                    retry_in_secs: Some(1),
                },
            )),
            Step::Wait(Duration::from_millis(300)),
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::Connecting)),
            Step::Emit(DomainEvent::ConnectionChanged(ConnectionState::Connected)),
        ]);
        s
    }
}

/// Dados sintéticos de desenvolvimento (fictícios; números da faixa reservada 5500900000xxx).
pub mod synthetic {
    use ponte_core_domain::chat::{MessageKind, MessageRecord, Mute, SyncFact};
    use ponte_core_domain::group::{GroupInfo, GroupMember, GroupRole};

    /// Esta conta no motor simulado.
    pub const ME: &str = "5500900000999@s.whatsapp.net";

    /// Canal fictício.
    pub fn channel(jid: &str, following: bool) -> ponte_core_domain::channel::ChannelInfo {
        let n = jid.as_bytes().get(17).map_or(0, |b| b.wrapping_sub(b'0'));
        ponte_core_domain::channel::ChannelInfo {
            jid: jid.to_owned(),
            name: format!("Canal de teste {n}"),
            description: Some("Canal fictício do motor simulado.".into()),
            followers: 1_250 * u64::from(n.max(1)),
            verified: n == 1,
            role: if following {
                ponte_core_domain::channel::ChannelRole::Follower
            } else {
                ponte_core_domain::channel::ChannelRole::Guest
            },
            muted: false,
            invite: Some(format!("SIMULADOCANAL{n:04}")),
            fetched_ms: super::now_ms(),
        }
    }

    /// Dados comerciais fictícios (C26, C32): quatro etiquetas com cor e duas conversas em cada, três respostas
    /// rápidas, e na conversa 39 uma mensagem de empresa com botões e outra com lista.
    pub fn business(now_ms: i64) -> Vec<SyncFact> {
        use ponte_core_domain::card::{Card, ChoiceCard, ChoiceOption, ChoiceStyle};
        let jid = |i: u32| format!("5500900000{i:03}@s.whatsapp.net");
        let mut out = vec![];
        let labels = [
            ("Novo cliente", 1, [39, 37]),
            ("Pedido novo", 3, [36, 35]),
            ("Pagamento pendente", 5, [34, 33]),
            ("Pago", 7, [32, 30]),
        ];
        for (i, (name, color, chats)) in labels.into_iter().enumerate() {
            let id = (i + 1).to_string();
            out.push(SyncFact::ListEdit {
                id: id.clone(),
                name: name.into(),
                deleted: false,
                custom: false,
                business: true,
                color: Some(color),
                order: i32::try_from(i).unwrap_or(0),
                at_ms: now_ms,
            });
            for c in chats {
                out.push(SyncFact::ListMember {
                    list: id.clone(),
                    chat: jid(c),
                    member: true,
                    at_ms: now_ms,
                });
            }
        }
        let replies = [
            (
                "ola",
                "Olá! Obrigado pelo contato. Em que posso ajudar?",
                "oi",
            ),
            (
                "horario",
                "Atendemos de segunda a sexta, das 9h às 18h.",
                "hora",
            ),
            (
                "pix",
                "A chave Pix é o e-mail da loja (exemplo fictício).",
                "pagamento",
            ),
        ];
        for (i, (shortcut, message, kw)) in replies.into_iter().enumerate() {
            out.push(SyncFact::QuickReply {
                id: (i + 1).to_string(),
                shortcut: shortcut.into(),
                message: message.into(),
                keywords: vec![kw.into()],
                count: 0,
                deleted: false,
                at_ms: now_ms,
            });
        }
        let chat = jid(39);
        let opt = |id: &str, text: &str| ChoiceOption {
            id: id.into(),
            text: text.into(),
            url: None,
        };
        let cards = [
            (
                "SIMBIZ1",
                "Olá! Escolha uma opção para continuar (loja fictícia).",
                ChoiceCard {
                    style: ChoiceStyle::Buttons,
                    options: vec![
                        opt("pedido", "Fazer um pedido"),
                        opt("status", "Ver meu pedido"),
                        opt("atendente", "Falar com atendente"),
                    ],
                    button: None,
                },
            ),
            (
                "SIMBIZ2",
                "Qual horário de entrega fica melhor?",
                ChoiceCard {
                    style: ChoiceStyle::List,
                    options: vec![
                        opt("manha", "Manhã"),
                        opt("tarde", "Tarde"),
                        opt("noite", "Noite"),
                    ],
                    button: Some("Ver horários".into()),
                },
            ),
        ];
        for (k, (id, text, card)) in cards.into_iter().enumerate() {
            out.push(SyncFact::Message(MessageRecord {
                quoted: None,
                chat: chat.clone(),
                id: id.into(),
                // Conversa individual: o remetente fica vazio, como nas mensagens reais.
                sender: None,
                from_me: false,
                ts_ms: now_ms - 60_000 + i64::try_from(k).unwrap_or(0) * 1_000,
                kind: MessageKind::Text,
                text: Some(text.into()),
            }));
            out.push(SyncFact::Card {
                chat: chat.clone(),
                id: id.into(),
                card: Card::Choices(card),
            });
        }
        out
    }

    /// Status fictícios das últimas horas (texto com cor de fundo), de cinco contatos sintéticos.
    pub fn statuses(now_ms: i64) -> Vec<SyncFact> {
        const COLORS: [u32; 4] = [0xFF2F7D4F, 0xFF4A7347, 0xFF0E8461, 0xFF5B4B8A];
        let mut out = vec![];
        for p in 0..5i64 {
            let who = format!("5500900000{:03}@s.whatsapp.net", p * 2);
            for k in 0..(p % 3 + 1) {
                let id = format!("SIMST{p}-{k}");
                out.push(SyncFact::Message(MessageRecord {
                    quoted: None,
                    chat: "status@broadcast".into(),
                    id: id.clone(),
                    sender: Some(who.clone()),
                    from_me: false,
                    ts_ms: now_ms - (p * 50 + k * 7 + 5) * 60_000,
                    kind: MessageKind::Text,
                    text: Some(format!(
                        "Status de teste {k} ({})",
                        NAMES[p as usize % NAMES.len()]
                    )),
                }));
                out.push(SyncFact::StatusStyle {
                    id,
                    background: COLORS[(p + k) as usize % COLORS.len()],
                    font: 0,
                });
            }
        }
        out
    }

    /// Grupo fictício para um JID `@g.us`: cinco participantes da faixa reservada e esta conta, que é
    /// administradora nos grupos de número par (para a interface mostrar os dois casos).
    pub fn group(jid: &str) -> GroupInfo {
        let n: u64 = jid
            .split('@')
            .next()
            .and_then(|u| u.get(u.len().saturating_sub(5)..))
            .and_then(|t| t.parse().ok())
            .unwrap_or(0);
        let mut members: Vec<GroupMember> = (0..5u64)
            .map(|k| GroupMember {
                jid: format!("5500900000{:03}@s.whatsapp.net", (n + k * 7) % 900),
                role: if k == 0 {
                    GroupRole::SuperAdmin
                } else if k == 1 {
                    GroupRole::Admin
                } else {
                    GroupRole::Member
                },
                me: false,
            })
            .collect();
        members.push(GroupMember {
            jid: ME.into(),
            role: if n.is_multiple_of(2) {
                GroupRole::Admin
            } else {
                GroupRole::Member
            },
            me: true,
        });
        GroupInfo {
            jid: jid.to_owned(),
            subject: Some(format!("Grupo de teste {n}")),
            description: Some("Grupo fictício do motor simulado.".into()),
            description_id: Some("SIMDESC".into()),
            creator: Some(members[0].jid.clone()),
            created_ms: Some(1_760_000_000_000),
            locked: false,
            announce: false,
            approval: false,
            all_can_add: false,
            members,
            fetched_ms: 0,
        }
    }

    const NAMES: [&str; 10] = [
        "Ana Teste",
        "Bruno Exemplo",
        "Carla Fictícia",
        "Davi Demo",
        "Elisa Amostra",
        "Fábio Simulado",
        "Gabi Protótipo",
        "Heitor Ensaio",
        "Íris Modelo",
        "João Fictício",
    ];

    pub fn chats(n: usize) -> Vec<SyncFact> {
        let base = 1_764_000_000_000i64;
        let mut out = vec![];
        for i in 0..n {
            let group = i % 7 == 3;
            let chat = if group {
                format!("1203630000000{i:05}@g.us")
            } else {
                format!("5500900000{i:03}@s.whatsapp.net")
            };
            let name = if group {
                Some(format!("Grupo de teste {i}"))
            } else {
                None
            };
            out.push(SyncFact::ChatSeen {
                chat: chat.clone(),
                name,
                at_ms: base + i as i64 * 60_000,
            });
            if !group {
                out.push(SyncFact::ContactName {
                    jid: chat.clone(),
                    full_name: Some(format!("{} {i}", NAMES[i % NAMES.len()])),
                    first_name: None,
                    at_ms: 1,
                });
            }
            for k in 0..4i64 {
                out.push(SyncFact::Message(MessageRecord {
                    quoted: None,
                    chat: chat.clone(),
                    id: format!("SIM{i}-{k}"),
                    sender: None,
                    from_me: k % 2 == 1,
                    ts_ms: base + i as i64 * 60_000 + k * 1_000,
                    kind: if k == 2 && i % 3 == 0 {
                        MessageKind::Image
                    } else {
                        MessageKind::Text
                    },
                    text: Some(format!("Mensagem de teste {k} da conversa {i}")),
                }));
            }
            if i % 5 == 0 {
                out.push(SyncFact::UnreadHint {
                    chat: chat.clone(),
                    count: (i % 4) as u32 + 1,
                    at_ms: base + i as i64 * 60_000 + 10_000,
                });
            }
            if i == 1 || i == 8 {
                out.push(SyncFact::Pinned {
                    chat: chat.clone(),
                    pinned: true,
                    at_ms: base + i as i64,
                });
            }
            if i % 11 == 10 {
                out.push(SyncFact::Archived {
                    chat: chat.clone(),
                    archived: true,
                    at_ms: base + i as i64 * 60_000 + 20_000,
                });
            }
            if i % 9 == 4 {
                out.push(SyncFact::Muted {
                    chat,
                    mute: Mute::Forever,
                    at_ms: base,
                });
            }
        }
        out
    }
}

/// Vídeo da chamada simulada: o "outro lado" devolve o vídeo da câmera (espelho), até a chamada acabar.
fn sim_video(v: ponte_wa_adapter::VideoIo, calls: SimCalls, id: String) {
    let from = calls
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(&id)
        .and_then(|c| c.people.first().cloned());
    tokio::spawn(async move {
        loop {
            if !calls
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .contains_key(&id)
            {
                break;
            }
            match tokio::time::timeout(Duration::from_millis(200), v.source.recv()).await {
                Ok(Ok(au)) => {
                    let _ = v.sink.try_send(ponte_wa_adapter::VideoUnit {
                        from: from.clone(),
                        data: au,
                        orientation: 0,
                    });
                }
                Ok(Err(_)) => break,
                Err(_) => {}
            }
        }
    });
}

/// Áudio da chamada simulada: consome o microfone e manda silêncio para o alto-falante até a chamada acabar.
fn sim_audio(
    mic: async_channel::Receiver<Vec<i16>>,
    speaker: async_channel::Sender<Vec<i16>>,
    calls: SimCalls,
    id: String,
) {
    tokio::spawn(async move {
        loop {
            let live = calls
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .contains_key(&id);
            if !live {
                break;
            }
            match tokio::time::timeout(Duration::from_millis(120), mic.recv()).await {
                Ok(Ok(_frame)) => {
                    let _ = speaker.try_send(vec![0i16; 960]);
                }
                Ok(Err(_)) => break,
                Err(_) => {}
            }
        }
    });
}

/// Quem pede para entrar nos grupos simulados com aprovação ligada (número fictício da faixa reservada).
const SIM_REQUESTER: &str = "5500900000777@s.whatsapp.net";
/// Comunidade simulada.
const SIM_COMMUNITY: &str = "120363444000000001@g.us";
/// Grupo dos convites simulados.
const SIM_INVITE_GROUP: &str = "120363888000000001@g.us";

/// Rede simulada para o envio: falhas de envio e confirmações perdidas, com sorteio determinístico.
#[derive(Clone, Copy, Debug)]
pub struct SimNet {
    /// Fração (0–1) dos envios que falham como queda de rede.
    pub send_failure: f64,
    /// Fração (0–1) das mensagens entregues cujo ACK do servidor se perde.
    pub ack_loss: f64,
    /// Simula os recibos do destinatário (entregue, depois lida).
    pub receipts: bool,
    /// Atraso do ACK.
    pub ack_delay: Duration,
    pub seed: u64,
}

impl Default for SimNet {
    fn default() -> Self {
        Self {
            send_failure: 0.0,
            ack_loss: 0.0,
            receipts: true,
            ack_delay: Duration::from_millis(150),
            seed: 7,
        }
    }
}

/// O que o "destinatário" simulado recebeu: id → quantas vezes chegou. O destinatário real descarta ids
/// repetidos; aqui eles são contados para os testes provarem que não há perdas.
pub type Received = Arc<Mutex<HashMap<String, u32>>>;

pub struct SimulatedEngine {
    script: Vec<Step>,
    sink: Option<Arc<dyn SyncSink>>,
    tx: broadcast::Sender<DomainEvent>,
    state: Arc<Mutex<ConnectionState>>,
    task: Mutex<Option<JoinHandle<()>>>,
    net: SimNet,
    rng: AtomicU64,
    ids: AtomicU64,
    received: Received,
    /// Grupos fictícios (criados sob demanda a partir do JID; as ações de grupo os alteram).
    groups: Arc<Mutex<HashMap<String, GroupInfo>>>,
    /// Pedidos de entrada pendentes por grupo (aparecem ao ligar a aprovação de novos participantes).
    requests: Arc<Mutex<HashMap<String, Vec<String>>>>,
    /// Canais seguidos.
    follows: Arc<Mutex<Vec<String>>>,
    /// Canais criados aqui (H05) e as publicações feitas neles.
    owned: OwnedChannels,
    /// Comunidades criadas aqui (JID, nome).
    communities: Arc<Mutex<Vec<(String, String)>>>,
    /// Privacidade do status escolhida (I06).
    audience: Arc<Mutex<ponte_core_domain::status::StatusAudience>>,
    calls: SimCalls,
    /// Privacidade e bloqueados do simulado (começam com os padrões do app oficial).
    privacy: Mutex<
        Vec<(
            ponte_wa_adapter::PrivacyKey,
            ponte_wa_adapter::PrivacyChoice,
        )>,
    >,
    blocked: Mutex<std::collections::BTreeSet<String>>,
    /// Nome e recado desta conta no simulado.
    profile: Mutex<(String, Option<String>)>,
}

impl SimulatedEngine {
    pub fn new(script: Vec<Step>) -> Self {
        let (tx, _) = broadcast::channel(256);
        Self {
            script,
            sink: None,
            tx,
            state: Arc::new(Mutex::new(ConnectionState::NotLinked)),
            task: Mutex::new(None),
            net: SimNet::default(),
            rng: AtomicU64::new(SimNet::default().seed),
            ids: AtomicU64::new(0),
            received: Received::default(),
            groups: Arc::default(),
            requests: Arc::default(),
            follows: Arc::new(Mutex::new(vec![
                "120363777000000001@newsletter".into(),
                "120363777000000002@newsletter".into(),
            ])),
            communities: Arc::default(),
            owned: Arc::default(),
            audience: Arc::new(Mutex::new(
                ponte_core_domain::status::StatusAudience::Contacts,
            )),
            calls: Arc::default(),
            privacy: Mutex::new({
                use ponte_wa_adapter::{PrivacyChoice as C, PrivacyKey as K};
                vec![
                    (K::LastSeen, C::Everyone),
                    (K::Online, C::Everyone),
                    (K::Photo, C::Everyone),
                    (K::About, C::Everyone),
                    (K::ReadReceipts, C::Everyone),
                    (K::GroupAdd, C::Everyone),
                    (K::Calls, C::Everyone),
                ]
            }),
            blocked: Mutex::default(),
            profile: Mutex::new(("Conta de teste".to_owned(), None)),
        }
    }

    /// Grava fatos no banco local e avisa a interface.
    async fn apply_now(&self, facts: Vec<SyncFact>) -> Result<(), EngineError> {
        let sink = self
            .sink
            .clone()
            .ok_or_else(|| EngineError::Sink("sem banco local".into()))?;
        tokio::task::spawn_blocking(move || sink.apply(facts))
            .await
            .map_err(|e| EngineError::Sink(e.to_string()))?
            .map_err(EngineError::Sink)?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(())
    }

    /// Participantes do grupo simulado, sem esta conta.
    fn others(&self, chat: &str) -> Vec<String> {
        let mut groups = self.groups.lock().unwrap_or_else(|p| p.into_inner());
        groups
            .entry(chat.to_owned())
            .or_insert_with(|| synthetic::group(chat))
            .members
            .iter()
            .filter(|m| !m.me)
            .map(|m| m.jid.clone())
            .collect()
    }

    /// Configura a rede simulada do envio.
    pub fn with_net(mut self, net: SimNet) -> Self {
        self.rng = AtomicU64::new(net.seed.max(1));
        self.net = net;
        self
    }

    /// Mensagens que chegaram ao destinatário simulado.
    pub fn received(&self) -> Received {
        self.received.clone()
    }

    /// Força o estado da conexão (testes de queda de rede).
    pub fn force_state(&self, s: ConnectionState) {
        Self::set_state(&self.state, s.clone());
        let _ = self.tx.send(DomainEvent::ConnectionChanged(s));
    }

    /// Sorteio uniforme em [0, 1) (xorshift; determinístico pela semente).
    fn roll(&self) -> f64 {
        let mut x = self.rng.load(Ordering::Relaxed);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng.store(x, Ordering::Relaxed);
        (x >> 11) as f64 / (1u64 << 53) as f64
    }

    fn sim_call_exists(&self, call_id: &str) -> Result<(), EngineError> {
        if self
            .calls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains_key(call_id)
        {
            Ok(())
        } else {
            Err(EngineError::Rejected("nenhuma chamada em andamento".into()))
        }
    }

    /// Quem está na chamada em grupo `call_id` (erro se não é uma chamada em grupo em andamento).
    fn sim_group_call(&self, call_id: &str) -> Result<Vec<String>, EngineError> {
        let calls = self.calls.lock().unwrap_or_else(|p| p.into_inner());
        let c = calls
            .get(call_id)
            .ok_or_else(|| EngineError::Rejected("nenhuma chamada em andamento".into()))?;
        if c.people.is_empty() {
            return Err(EngineError::Rejected("só em chamadas em grupo".into()));
        }
        Ok(c.people.clone())
    }

    fn connected(&self) -> Result<(), EngineError> {
        if self.state() == ConnectionState::Connected {
            Ok(())
        } else {
            Err(EngineError::Offline)
        }
    }

    /// Liga o motor ao banco local (para roteiros com `Step::Sync` e para ações de conversa).
    /// Aplica fatos de uma ação desta conta no banco local e avisa a interface.
    async fn apply_local(&self, facts: Vec<SyncFact>) -> Result<(), EngineError> {
        let sink = self
            .sink
            .clone()
            .ok_or_else(|| EngineError::Sink("sem banco local".into()))?;
        tokio::task::spawn_blocking(move || sink.apply(facts))
            .await
            .map_err(|e| EngineError::Sink(e.to_string()))?
            .map_err(EngineError::Sink)?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(())
    }

    pub fn with_sink(mut self, sink: Arc<dyn SyncSink>) -> Self {
        self.sink = Some(sink);
        self
    }

    fn set_state(state: &Mutex<ConnectionState>, s: ConnectionState) {
        *state.lock().unwrap_or_else(|p| p.into_inner()) = s;
    }
}

#[async_trait]
impl WaEngine for SimulatedEngine {
    async fn start(&self) -> Result<(), EngineError> {
        let mut task = self.task.lock().unwrap_or_else(|p| p.into_inner());
        if task.as_ref().is_some_and(|t| !t.is_finished()) {
            return Err(EngineError::AlreadyRunning);
        }
        let (script, tx, state, sink) = (
            self.script.clone(),
            self.tx.clone(),
            self.state.clone(),
            self.sink.clone(),
        );
        let calls = self.calls.clone();
        *task = Some(tokio::spawn(async move {
            for step in script {
                match step {
                    Step::Wait(d) => tokio::time::sleep(d).await,
                    Step::Sync(facts) => {
                        if let Some(sink) = sink.clone() {
                            let ok = tokio::task::spawn_blocking(move || sink.apply(facts)).await;
                            if matches!(ok, Ok(Ok(()))) {
                                let _ = tx.send(DomainEvent::ChatsChanged);
                            }
                        }
                    }
                    Step::Soak {
                        interval_ms,
                        reconnect_every,
                    } => {
                        let mut n: u64 = 0;
                        loop {
                            tokio::time::sleep(Duration::from_millis(interval_ms.max(1))).await;
                            n += 1;
                            let chat = format!("55009000000{:02}@s.whatsapp.net", n % 40);
                            let fact = SyncFact::Message(ponte_core_domain::chat::MessageRecord {
                                chat: chat.clone(),
                                id: format!("SIMSOAK{n}"),
                                sender: None,
                                from_me: false,
                                ts_ms: now_ms(),
                                kind: ponte_core_domain::chat::MessageKind::Text,
                                text: Some(format!(
                                    "Mensagem de longa duração {n} (motor simulado)"
                                )),
                                quoted: None,
                            });
                            if let Some(sink) = sink.clone() {
                                let ok =
                                    tokio::task::spawn_blocking(move || sink.apply(vec![fact]))
                                        .await;
                                if matches!(ok, Ok(Ok(()))) {
                                    let _ = tx.send(DomainEvent::ChatsChanged);
                                    if let Ok(c) = ponte_core_domain::Jid::parse(&chat) {
                                        let _ = tx.send(DomainEvent::NewMessages(vec![
                                            ponte_core_domain::NewMessage {
                                                chat: c,
                                                id: format!("SIMSOAK{n}"),
                                            },
                                        ]));
                                    }
                                }
                            }
                            if reconnect_every > 0 && n.is_multiple_of(u64::from(reconnect_every)) {
                                let _ = tx.send(DomainEvent::ConnectionChanged(
                                    ConnectionState::Disconnected {
                                        retry_in_secs: Some(1),
                                    },
                                ));
                                tokio::time::sleep(Duration::from_millis(300)).await;
                                let _ = tx.send(DomainEvent::ConnectionChanged(
                                    ConnectionState::Connecting,
                                ));
                                let _ = tx.send(DomainEvent::ConnectionChanged(
                                    ConnectionState::Connected,
                                ));
                            }
                        }
                    }
                    Step::Incoming { chat, text } => {
                        let id = format!("SIMIN{}", now_ms());
                        let fact = SyncFact::Message(ponte_core_domain::chat::MessageRecord {
                            chat: chat.clone(),
                            id: id.clone(),
                            sender: None,
                            from_me: false,
                            ts_ms: now_ms(),
                            kind: ponte_core_domain::chat::MessageKind::Text,
                            text: Some(text),
                            quoted: None,
                        });
                        if let Some(sink) = sink.clone() {
                            let ok =
                                tokio::task::spawn_blocking(move || sink.apply(vec![fact])).await;
                            if matches!(ok, Ok(Ok(()))) {
                                let _ = tx.send(DomainEvent::ChatsChanged);
                                if let Ok(chat) = ponte_core_domain::Jid::parse(&chat) {
                                    let _ = tx.send(DomainEvent::NewMessages(vec![
                                        ponte_core_domain::NewMessage { chat, id },
                                    ]));
                                }
                            }
                        }
                    }
                    Step::IncomingCall { from } => {
                        let id = format!("SIMCALL{}", now_ms());
                        let c = SimCall {
                            peer: from.clone(),
                            from_me: false,
                            started_ms: now_ms(),
                            answered_ms: None,
                            ringing: true,
                            people: vec![],
                        };
                        calls
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .insert(id.clone(), c.clone());
                        if let Some(sink) = sink.clone() {
                            let f =
                                call_record(&id, &c, ponte_core_domain::call::CallOutcome::Missed);
                            let _ = tokio::task::spawn_blocking(move || sink.apply(vec![f])).await;
                        }
                        if let Ok(j) = ponte_core_domain::Jid::parse(&from) {
                            let _ = tx.send(DomainEvent::IncomingCall {
                                call_id: id,
                                from: j,
                                video: false,
                                group: None,
                            });
                        }
                    }
                    Step::Emit(ev) => {
                        if let DomainEvent::ConnectionChanged(s) = &ev {
                            Self::set_state(&state, s.clone());
                        }
                        let _ = tx.send(ev);
                    }
                }
            }
            // Roteiro terminou: o motor continua "vivo" até stop(), como o real.
            std::future::pending::<()>().await;
        }));
        Ok(())
    }

    async fn stop(&self) -> Result<(), EngineError> {
        let handle = self.task.lock().unwrap_or_else(|p| p.into_inner()).take();
        match handle {
            Some(h) if !h.is_finished() => {
                h.abort();
                let s = ConnectionState::Disconnected {
                    retry_in_secs: None,
                };
                Self::set_state(&self.state, s.clone());
                let _ = self.tx.send(DomainEvent::ConnectionChanged(s));
                Ok(())
            }
            _ => Err(EngineError::NotRunning),
        }
    }

    fn state(&self) -> ConnectionState {
        self.state.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    fn subscribe(&self) -> broadcast::Receiver<DomainEvent> {
        self.tx.subscribe()
    }

    async fn request_pair_code(&self, phone: &str) -> Result<PairingSecret, EngineError> {
        ponte_wa_adapter::normalize_phone(phone)?;
        if !matches!(
            self.state(),
            ConnectionState::Pairing | ConnectionState::NotLinked
        ) {
            return Err(EngineError::AlreadyLinked);
        }
        let code = PairingSecret::new("SIMU-LADO");
        let _ = self.tx.send(DomainEvent::PairingCode {
            code: code.clone(),
            valid_for_secs: 180,
        });
        Ok(code)
    }

    async fn chat_action(&self, chat: &str, action: ChatAction) -> Result<(), EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        if self.state() != ConnectionState::Connected {
            return Err(EngineError::NotRunning);
        }
        let sink = self
            .sink
            .clone()
            .ok_or_else(|| EngineError::Sink("sem banco local".into()))?;
        let facts = facts_for_action(chat, action, now_ms());
        tokio::task::spawn_blocking(move || sink.apply(facts))
            .await
            .map_err(|e| EngineError::Sink(e.to_string()))?
            .map_err(EngineError::Sink)?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(())
    }

    /// Simulado: o roteiro sintético já entrega todo o histórico; o pedido só confere a conexão.
    async fn request_older(
        &self,
        chat: &str,
        _oldest: &MsgRef,
        _count: u32,
    ) -> Result<(), EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        self.connected()
    }

    async fn new_message_id(&self) -> Result<String, EngineError> {
        let n = self.ids.fetch_add(1, Ordering::Relaxed);
        Ok(format!("SIM{:012X}{n:06X}", now_ms()))
    }

    async fn send_text(
        &self,
        chat: &str,
        id: &str,
        _text: &str,
        _quote: Option<&Quote>,
    ) -> Result<(), EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        self.connected()?;
        if self.roll() < self.net.send_failure {
            return Err(EngineError::Engine("queda de rede simulada".into()));
        }
        *self
            .received
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry(id.to_owned())
            .or_default() += 1;
        if self.roll() < self.net.ack_loss {
            return Ok(()); // chegou, mas o ACK se perdeu: a fila reenvia com o mesmo id
        }
        let Some(sink) = self.sink.clone() else {
            return Ok(());
        };
        let (tx, net, chat, id) = (self.tx.clone(), self.net, chat.to_owned(), id.to_owned());
        // Em grupos, cada participante manda o próprio recibo (C13).
        let members = if chat.ends_with("@g.us") {
            Some(self.others(&chat))
        } else {
            None
        };
        tokio::spawn(async move {
            let mut steps = vec![MessageStatus::Sent];
            if net.receipts {
                steps.extend([MessageStatus::Delivered, MessageStatus::Read]);
            }
            for status in steps {
                tokio::time::sleep(net.ack_delay).await;
                let facts = match (&members, status) {
                    (Some(ms), MessageStatus::Delivered | MessageStatus::Read) => ms
                        .iter()
                        .map(|p| SyncFact::GroupReceipt {
                            chat: chat.clone(),
                            id: id.clone(),
                            participant: p.clone(),
                            status,
                        })
                        .collect(),
                    _ => vec![SyncFact::Status {
                        chat: chat.clone(),
                        id: id.clone(),
                        status,
                    }],
                };
                let sink = sink.clone();
                if matches!(
                    tokio::task::spawn_blocking(move || sink.apply(facts)).await,
                    Ok(Ok(()))
                ) {
                    let _ = tx.send(DomainEvent::ChatsChanged);
                }
            }
        });
        Ok(())
    }

    async fn message_action(
        &self,
        chat: &str,
        target: &MsgRef,
        action: &MessageAction,
    ) -> Result<(), EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        self.connected()?;
        let sink = self
            .sink
            .clone()
            .ok_or_else(|| EngineError::Sink("sem banco local".into()))?;
        let fact = fact_for_message_action(chat, target, action, now_ms());
        tokio::task::spawn_blocking(move || sink.apply(vec![fact]))
            .await
            .map_err(|e| EngineError::Sink(e.to_string()))?
            .map_err(EngineError::Sink)?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        Ok(())
    }

    /// Simulado: não sobe nada; devolve uma descrição fictícia com o tamanho do arquivo.
    async fn upload_media(
        &self,
        kind: ponte_core_domain::chat::MessageKind,
        source: ponte_security::media_file::EncFile,
        _scratch: &std::path::Path,
    ) -> Result<ponte_core_domain::chat::MediaRef, EngineError> {
        self.connected()?;
        let len = source
            .len()
            .map_err(|e| EngineError::Storage(e.to_string()))?;
        Ok(ponte_core_domain::chat::MediaRef {
            kind,
            direct_path: format!("/simulado/{}", now_ms()),
            media_key: vec![7; 32],
            file_enc_sha256: vec![8; 32],
            file_sha256: vec![9; 32],
            file_length: len,
            mimetype: None,
            file_name: None,
            width: None,
            height: None,
            duration_secs: None,
            thumbnail: None,
            waveform: None,
            url: None,
            sidecar: None,
            key_timestamp: None,
        })
    }

    /// Simulado: segue o mesmo caminho do texto (ACK e recibos simulados).
    async fn recover_media(
        &self,
        _chat: &str,
        _id: &str,
        _from_me: bool,
        _sender: Option<&str>,
        _media_key: &[u8],
    ) -> Result<Option<String>, EngineError> {
        self.connected()?;
        Ok(None)
    }

    async fn create_event(
        &self,
        _chat: &str,
        _draft: &ponte_wa_adapter::EventDraft,
    ) -> Result<String, EngineError> {
        self.connected()?;
        Err(EngineError::Rejected(
            "eventos não existem no motor simulado".into(),
        ))
    }

    async fn respond_event(
        &self,
        _chat: &str,
        _id: &str,
        _response: &str,
    ) -> Result<(), EngineError> {
        self.connected()?;
        Err(EngineError::Rejected(
            "eventos não existem no motor simulado".into(),
        ))
    }

    async fn report(
        &self,
        _chat: &str,
        _id: &str,
        _ts_ms: i64,
        _sender: Option<&str>,
        _kind: ponte_wa_adapter::ReportKind,
        _group_subject: Option<&str>,
    ) -> Result<(), EngineError> {
        self.connected()
    }

    async fn save_contact(&self, _jid: &str, _full_name: &str) -> Result<(), EngineError> {
        self.connected()
    }

    async fn save_chat_list(&self, _id: &str, _name: &str) -> Result<(), EngineError> {
        self.connected()
    }

    async fn delete_chat_list(&self, _id: &str) -> Result<(), EngineError> {
        self.connected()
    }

    async fn set_chat_list_member(
        &self,
        _list: &str,
        _chat: &str,
        _member: bool,
    ) -> Result<(), EngineError> {
        self.connected()
    }

    async fn set_chat_locked(&self, _chat: &str, _locked: bool) -> Result<(), EngineError> {
        self.connected()
    }

    async fn set_favorites(&self, _chats: &[String]) -> Result<(), EngineError> {
        self.connected()
    }

    async fn send_album(
        &self,
        _chat: &str,
        _id: &str,
        _images: u32,
        _videos: u32,
    ) -> Result<(), EngineError> {
        self.connected()
    }

    async fn send_media(
        &self,
        chat: &str,
        id: &str,
        _media: &ponte_core_domain::chat::MediaRef,
        caption: Option<&str>,
        quote: Option<&Quote>,
    ) -> Result<(), EngineError> {
        self.send_text(chat, id, caption.unwrap_or(""), quote).await
    }

    async fn send_forward(
        &self,
        chat: &str,
        id: &str,
        text: Option<&str>,
        _media: Option<&ponte_core_domain::chat::MediaRef>,
        _score: u32,
    ) -> Result<(), EngineError> {
        self.send_text(chat, id, text.unwrap_or(""), None).await
    }

    async fn download_media(
        &self,
        _media: &ponte_core_domain::chat::MediaRef,
        _dest: ponte_security::media_file::EncFile,
    ) -> Result<ponte_security::media_file::EncFile, EngineError> {
        Err(EngineError::Rejected(
            "o motor simulado não tem arquivos de mídia".into(),
        ))
    }

    async fn set_presence(&self, _available: bool) -> Result<(), EngineError> {
        self.connected()
    }

    /// Simulado: ninguém tem foto (as iniciais aparecem no lugar).
    async fn profile_picture(&self, _jid: &str) -> Result<Option<Vec<u8>>, EngineError> {
        self.connected()?;
        Ok(None)
    }

    /// Simulado: números terminados em 0000 "não têm WhatsApp"; os demais têm.
    async fn check_number(&self, phone: &str) -> Result<Option<String>, EngineError> {
        let phone = ponte_wa_adapter::normalize_phone(phone)?;
        self.connected()?;
        Ok((!phone.ends_with("0000")).then(|| format!("{phone}@s.whatsapp.net")))
    }

    async fn mark_read(&self, chat: &str, _messages: &[ReadMark]) -> Result<(), EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        self.connected()
    }

    async fn set_activity(&self, chat: &str, _activity: Activity) -> Result<(), EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        self.connected()
    }

    async fn group_info(&self, jid: &str) -> Result<GroupInfo, EngineError> {
        if !jid.ends_with("@g.us") {
            return Err(EngineError::InvalidChat);
        }
        self.connected()?;
        let mut groups = self.groups.lock().unwrap_or_else(|p| p.into_inner());
        let g = groups
            .entry(jid.to_owned())
            .or_insert_with(|| synthetic::group(jid));
        if g.my_role().is_none() {
            return Err(EngineError::Forbidden);
        }
        let mut out = g.clone();
        out.fetched_ms = now_ms();
        Ok(out)
    }

    /// Simulado: aplica a ação no grupo fictício com as mesmas regras do WhatsApp. Números terminados em 0000
    /// "não permitem ser adicionados" (recusa 403, como a privacidade real).
    async fn group_action(
        &self,
        jid: &str,
        action: &GroupAction,
    ) -> Result<Vec<MemberRefused>, EngineError> {
        if !jid.ends_with("@g.us") {
            return Err(EngineError::InvalidChat);
        }
        self.connected()?;
        let mut groups = self.groups.lock().unwrap_or_else(|p| p.into_inner());
        let g = groups
            .entry(jid.to_owned())
            .or_insert_with(|| synthetic::group(jid));
        ponte_core_domain::group::check(g, action).map_err(|e| match e {
            ponte_core_domain::group::GroupDenied::NotMember => EngineError::Forbidden,
            other => EngineError::Rejected(other.to_string()),
        })?;
        let mut refused = vec![];
        let set_role = |g: &mut GroupInfo, member: &str, role: GroupRole| {
            if let Some(m) = g.members.iter_mut().find(|m| m.jid == member) {
                m.role = role;
            }
        };
        match action {
            GroupAction::SetSubject { subject } => g.subject = Some(subject.trim().to_owned()),
            GroupAction::SetDescription { description } => {
                g.description = description
                    .as_deref()
                    .map(str::trim)
                    .filter(|d| !d.is_empty())
                    .map(str::to_owned);
            }
            GroupAction::Add { members } => {
                for m in members {
                    if m.split('@').next().is_some_and(|u| u.ends_with("0000")) {
                        refused.push(MemberRefused {
                            jid: m.clone(),
                            code: "403".into(),
                        });
                    } else {
                        g.members.push(GroupMember {
                            jid: m.clone(),
                            role: GroupRole::Member,
                            me: false,
                        });
                    }
                }
            }
            GroupAction::Remove { member } => g.members.retain(|m| &m.jid != member),
            GroupAction::Promote { member } => set_role(g, member, GroupRole::Admin),
            GroupAction::Demote { member } => set_role(g, member, GroupRole::Member),
            GroupAction::SetLocked { on } => g.locked = *on,
            GroupAction::SetAnnounce { on } => g.announce = *on,
            GroupAction::SetApproval { on } => {
                g.approval = *on;
                let mut reqs = self.requests.lock().unwrap_or_else(|p| p.into_inner());
                if *on {
                    reqs.insert(jid.to_owned(), vec![SIM_REQUESTER.into()]);
                } else {
                    reqs.remove(jid);
                }
            }
            GroupAction::Leave => g.members.retain(|m| !m.me),
            GroupAction::Approve { member } | GroupAction::Reject { member } => {
                let mut reqs = self.requests.lock().unwrap_or_else(|p| p.into_inner());
                let list = reqs.entry(jid.to_owned()).or_default();
                if !list.contains(member) {
                    return Err(EngineError::Rejected(
                        "esse pedido de entrada não existe mais".into(),
                    ));
                }
                list.retain(|m| m != member);
                if matches!(action, GroupAction::Approve { .. }) {
                    g.members.push(GroupMember {
                        jid: member.clone(),
                        role: GroupRole::Member,
                        me: false,
                    });
                }
            }
        }
        Ok(refused)
    }

    async fn create_group(
        &self,
        subject: &str,
        members: &[String],
    ) -> Result<(GroupInfo, Vec<MemberRefused>), EngineError> {
        self.connected()?;
        let subject = subject.trim();
        if subject.is_empty() || subject.chars().count() > ponte_core_domain::group::SUBJECT_MAX {
            return Err(EngineError::Rejected("nome de grupo inválido".into()));
        }
        let n = self.ids.fetch_add(1, Ordering::Relaxed);
        let jid = format!("120363999{n:09}@g.us");
        let (refused, ok): (Vec<&String>, Vec<&String>) = members
            .iter()
            .partition(|m| m.split('@').next().is_some_and(|u| u.ends_with("0000")));
        let mut ms: Vec<GroupMember> = ok
            .into_iter()
            .map(|m| GroupMember {
                jid: m.clone(),
                role: GroupRole::Member,
                me: false,
            })
            .collect();
        ms.push(GroupMember {
            jid: synthetic::ME.into(),
            role: GroupRole::SuperAdmin,
            me: true,
        });
        let info = GroupInfo {
            jid: jid.clone(),
            subject: Some(subject.to_owned()),
            description: None,
            description_id: None,
            creator: Some(synthetic::ME.into()),
            created_ms: Some(now_ms()),
            locked: false,
            announce: false,
            approval: false,
            all_can_add: false,
            members: ms,
            fetched_ms: now_ms(),
        };
        self.groups
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(jid, info.clone());
        Ok((
            info,
            refused
                .into_iter()
                .map(|m| MemberRefused {
                    jid: m.clone(),
                    code: "403".into(),
                })
                .collect(),
        ))
    }

    /// Simulado: códigos "SIMULADO…" são convites válidos para um grupo fictício; "SIMULADOAPROVA…" pede aprovação.
    async fn invite_preview(
        &self,
        code: &str,
    ) -> Result<ponte_wa_adapter::InvitePreview, EngineError> {
        self.connected()?;
        if !code.starts_with("SIMULADO") {
            return Err(EngineError::Forbidden);
        }
        let g = synthetic::group(SIM_INVITE_GROUP);
        Ok(ponte_wa_adapter::InvitePreview {
            jid: SIM_INVITE_GROUP.into(),
            subject: Some("Grupo do convite (simulado)".into()),
            description: g.description,
            size: u32::try_from(g.members.len()).unwrap_or(0),
            approval: code.starts_with("SIMULADOAPROVA"),
        })
    }

    async fn join_group(&self, code: &str) -> Result<(String, bool), EngineError> {
        let preview = self.invite_preview(code).await?;
        if preview.approval {
            return Ok((preview.jid, true));
        }
        let mut groups = self.groups.lock().unwrap_or_else(|p| p.into_inner());
        let g = groups
            .entry(preview.jid.clone())
            .or_insert_with(|| synthetic::group(&preview.jid));
        g.subject = preview.subject;
        g.members.retain(|m| !m.me);
        g.members.push(GroupMember {
            jid: synthetic::ME.into(),
            role: GroupRole::Member,
            me: true,
        });
        Ok((preview.jid, false))
    }

    async fn group_requests(&self, jid: &str) -> Result<Vec<(String, Option<i64>)>, EngineError> {
        let g = self.group_info(jid).await?;
        if !g.i_am_admin() {
            return Err(EngineError::Forbidden);
        }
        Ok(self
            .requests
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(jid)
            .map(|v| {
                v.iter()
                    .map(|m| (m.clone(), Some(1_764_000_000_000)))
                    .collect()
            })
            .unwrap_or_default())
    }

    async fn group_invite_link(&self, jid: &str, reset: bool) -> Result<String, EngineError> {
        let g = self.group_info(jid).await?;
        if !g.i_am_admin() {
            return Err(EngineError::Forbidden);
        }
        let n = if reset {
            self.ids.fetch_add(1, Ordering::Relaxed) + 1
        } else {
            0
        };
        Ok(ponte_wa_adapter::invite_url(&format!("SIMULADO{n:04}")))
    }

    /// Simulado: privacidade "Meus contatos".
    async fn status_audience(
        &self,
    ) -> Result<Option<ponte_core_domain::status::StatusAudience>, EngineError> {
        Ok(Some(
            self.audience
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone(),
        ))
    }

    async fn set_status_audience(
        &self,
        audience: &ponte_core_domain::status::StatusAudience,
    ) -> Result<(), EngineError> {
        self.connected()?;
        if *audience == ponte_core_domain::status::StatusAudience::Unsupported {
            return Err(EngineError::Rejected(
                "opção de privacidade inválida".into(),
            ));
        }
        *self.audience.lock().unwrap_or_else(|p| p.into_inner()) = audience.clone();
        Ok(())
    }

    /// Simulado: grava o status como meu e, pouco depois, metade dos destinatários "vê".
    async fn post_status(
        &self,
        id: &str,
        post: &ponte_wa_adapter::StatusPost,
        recipients: &[String],
    ) -> Result<(), EngineError> {
        use ponte_core_domain::chat::{MessageKind, MessageRecord};
        self.connected()?;
        if recipients.is_empty() {
            return Err(EngineError::Rejected("status sem destinatários".into()));
        }
        let sink = self
            .sink
            .clone()
            .ok_or_else(|| EngineError::Sink("sem banco local".into()))?;
        let (kind, text, extra) = match post {
            ponte_wa_adapter::StatusPost::Text {
                text,
                background,
                font,
            } => (
                MessageKind::Text,
                Some(text.clone()),
                vec![SyncFact::StatusStyle {
                    id: id.to_owned(),
                    background: *background,
                    font: *font,
                }],
            ),
            ponte_wa_adapter::StatusPost::Media { media, caption } => (
                media.kind,
                caption.clone(),
                vec![SyncFact::Media {
                    chat: "status@broadcast".into(),
                    id: id.to_owned(),
                    media: (**media).clone(),
                }],
            ),
        };
        let mut facts = vec![SyncFact::Message(MessageRecord {
            quoted: None,
            chat: "status@broadcast".into(),
            id: id.to_owned(),
            sender: None,
            from_me: true,
            ts_ms: now_ms(),
            kind,
            text,
        })];
        facts.extend(extra);
        let s2 = sink.clone();
        tokio::task::spawn_blocking(move || s2.apply(facts))
            .await
            .map_err(|e| EngineError::Sink(e.to_string()))?
            .map_err(EngineError::Sink)?;
        let _ = self.tx.send(DomainEvent::ChatsChanged);
        let (tx, id, viewers, delay) = (
            self.tx.clone(),
            id.to_owned(),
            recipients.iter().step_by(2).cloned().collect::<Vec<_>>(),
            self.net.ack_delay,
        );
        tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            let facts: Vec<SyncFact> = viewers
                .into_iter()
                .map(|p| SyncFact::GroupReceipt {
                    chat: "status@broadcast".into(),
                    id: id.clone(),
                    participant: p,
                    status: MessageStatus::Read,
                })
                .collect();
            if matches!(
                tokio::task::spawn_blocking(move || sink.apply(facts)).await,
                Ok(Ok(()))
            ) {
                let _ = tx.send(DomainEvent::ChatsChanged);
            }
        });
        Ok(())
    }

    async fn revoke_status(&self, id: &str, recipients: &[String]) -> Result<(), EngineError> {
        self.connected()?;
        if recipients.is_empty() {
            return Err(EngineError::Rejected("status sem destinatários".into()));
        }
        self.apply_now(vec![SyncFact::Revoked {
            chat: "status@broadcast".into(),
            id: id.to_owned(),
            at_ms: now_ms(),
        }])
        .await
    }

    async fn react_status(&self, poster: &str, _id: &str, _emoji: &str) -> Result<(), EngineError> {
        if !poster.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        self.connected()
    }

    async fn mute_status(&self, jid: &str, muted: bool) -> Result<(), EngineError> {
        if !jid.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        self.connected()?;
        self.apply_now(vec![SyncFact::StatusMuted {
            jid: jid.to_owned(),
            muted,
            at_ms: now_ms(),
        }])
        .await
    }

    /// Simulado: dois canais fictícios seguidos.
    async fn channels(&self) -> Result<Vec<ponte_core_domain::channel::ChannelInfo>, EngineError> {
        self.connected()?;
        let follows = self
            .follows
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let mut out: Vec<_> = follows
            .into_iter()
            .map(|j| synthetic::channel(&j, true))
            .collect();
        out.extend(
            self.owned
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .values()
                .map(|(i, _)| i.clone()),
        );
        Ok(out)
    }

    /// Simulado: 30 publicações fictícias por canal, de hora em hora, com reações.
    async fn channel_posts(
        &self,
        jid: &str,
        before: Option<u64>,
        count: u32,
    ) -> Result<Vec<SyncFact>, EngineError> {
        use ponte_core_domain::chat::{MessageKind, MessageRecord};
        if !jid.ends_with("@newsletter") {
            return Err(EngineError::InvalidChat);
        }
        self.connected()?;
        let now = now_ms();
        let mut out = vec![];
        // Canal criado aqui: só as publicações feitas aqui.
        if let Some((_, posts)) = self
            .owned
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(jid)
        {
            for (k, text) in posts.iter().enumerate() {
                let sid = k as u64 + 1;
                if before.is_some_and(|b| sid >= b) {
                    continue;
                }
                let id = format!("SIMMEU{sid}");
                out.push(SyncFact::Message(MessageRecord {
                    quoted: None,
                    chat: jid.to_owned(),
                    id: id.clone(),
                    sender: None,
                    from_me: true,
                    ts_ms: now - (posts.len() - k) as i64 * 1_000,
                    kind: MessageKind::Text,
                    text: Some(text.clone()),
                }));
                out.push(SyncFact::ChannelPost {
                    chat: jid.to_owned(),
                    id,
                    server_id: sid,
                    reactions: vec![],
                    at_ms: now,
                });
            }
            return Ok(out);
        }
        let top = before.unwrap_or(31).min(31);
        for sid in (1..top).rev().take(count as usize) {
            let id = format!("SIMCH{sid}");
            out.push(SyncFact::Message(MessageRecord {
                quoted: None,
                chat: jid.to_owned(),
                id: id.clone(),
                sender: None,
                from_me: false,
                ts_ms: now - (31 - sid as i64) * 3_600_000,
                kind: MessageKind::Text,
                text: Some(format!("Publicação de teste {sid} (canal simulado)")),
            }));
            out.push(SyncFact::ChannelPost {
                chat: jid.to_owned(),
                id,
                server_id: sid,
                reactions: vec![("👍".into(), sid * 3), ("❤️".into(), sid)],
                at_ms: now,
            });
        }
        Ok(out)
    }

    /// Simulado: códigos "SIMULADO…" abrem um canal fictício.
    async fn channel_preview(
        &self,
        code: &str,
    ) -> Result<ponte_core_domain::channel::ChannelInfo, EngineError> {
        self.connected()?;
        if !code.starts_with("SIMULADO") {
            return Err(EngineError::Forbidden);
        }
        let jid = "120363777000000003@newsletter";
        let following = self
            .follows
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(&jid.to_owned());
        Ok(synthetic::channel(jid, following))
    }

    async fn follow_channel(
        &self,
        jid: &str,
    ) -> Result<ponte_core_domain::channel::ChannelInfo, EngineError> {
        if !jid.ends_with("@newsletter") {
            return Err(EngineError::InvalidChat);
        }
        self.connected()?;
        let mut f = self.follows.lock().unwrap_or_else(|p| p.into_inner());
        if !f.contains(&jid.to_owned()) {
            f.push(jid.to_owned());
        }
        Ok(synthetic::channel(jid, true))
    }

    /// Simulado: três canais fictícios no diretório, filtrados pelo nome.
    async fn search_channels(
        &self,
        query: &str,
    ) -> Result<Vec<ponte_core_domain::channel::ChannelInfo>, EngineError> {
        self.connected()?;
        let q = query.trim().to_lowercase();
        Ok((1..=3)
            .map(|n| synthetic::channel(&format!("12036377700000000{n}@newsletter"), false))
            .filter(|c| q.is_empty() || c.name.to_lowercase().contains(&q))
            .collect())
    }

    /// Simulado: código calculado com chaves fictícias fixas (só para revisar a tela).
    async fn security_code(&self, peer: &str) -> Result<Option<String>, EngineError> {
        use ponte_wa_adapter::security_code::{security_code, serialized_key};
        let user = peer.split('@').next().unwrap_or_default();
        if user.is_empty() || !peer.ends_with("@s.whatsapp.net") {
            return Ok(None);
        }
        let mine = synthetic::ME.split('@').next().unwrap_or_default();
        let theirs = user.bytes().fold([3u8; 32], |mut k, b| {
            k[usize::from(b) % 32] ^= b;
            k
        });
        Ok(Some(security_code(
            mine,
            &serialized_key(&[1; 32]),
            user,
            &serialized_key(&theirs),
        )))
    }

    /// Simulado: o canal criado fica só neste motor, com esta conta como dona.
    async fn create_channel(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<ponte_core_domain::channel::ChannelInfo, EngineError> {
        self.connected()?;
        let mut owned = self.owned.lock().unwrap_or_else(|p| p.into_inner());
        let n = owned.len() + 1;
        let info = ponte_core_domain::channel::ChannelInfo {
            jid: format!("120363777000100{n:03}@newsletter"),
            name: name.to_owned(),
            description: description.map(str::to_owned),
            followers: 0,
            verified: false,
            role: ponte_core_domain::channel::ChannelRole::Owner,
            muted: false,
            invite: Some(format!("SIMULADOMEU{n:04}")),
            fetched_ms: now_ms(),
        };
        owned.insert(info.jid.clone(), (info.clone(), vec![]));
        Ok(info)
    }

    async fn edit_channel(
        &self,
        jid: &str,
        name: Option<&str>,
        description: Option<&str>,
    ) -> Result<ponte_core_domain::channel::ChannelInfo, EngineError> {
        self.connected()?;
        let mut owned = self.owned.lock().unwrap_or_else(|p| p.into_inner());
        let (i, _) = owned.get_mut(jid).ok_or(EngineError::Forbidden)?;
        if let Some(n) = name {
            i.name = n.to_owned();
        }
        if let Some(d) = description {
            i.description = Some(d.to_owned()).filter(|d| !d.is_empty());
        }
        Ok(i.clone())
    }

    async fn set_channel_photo(
        &self,
        jid: &str,
        jpeg: Option<Vec<u8>>,
    ) -> Result<ponte_core_domain::channel::ChannelInfo, EngineError> {
        self.connected()?;
        if let Some(p) = &jpeg {
            ponte_wa_adapter::check_profile_photo(p)?;
        }
        let owned = self.owned.lock().unwrap_or_else(|p| p.into_inner());
        owned
            .get(jid)
            .map(|(i, _)| i.clone())
            .ok_or(EngineError::Forbidden)
    }

    async fn delete_channel(&self, jid: &str) -> Result<(), EngineError> {
        self.connected()?;
        self.owned
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(jid)
            .map(|_| ())
            .ok_or(EngineError::Forbidden)
    }

    async fn post_channel_text(&self, jid: &str, text: &str) -> Result<(), EngineError> {
        self.connected()?;
        let mut owned = self.owned.lock().unwrap_or_else(|p| p.into_inner());
        let (_, posts) = owned.get_mut(jid).ok_or(EngineError::Forbidden)?;
        posts.push(text.to_owned());
        Ok(())
    }

    async fn post_channel_poll(
        &self,
        jid: &str,
        question: &str,
        options: &[String],
        _selectable: u32,
    ) -> Result<(), EngineError> {
        ponte_wa_adapter::validate_poll(question, options)?;
        self.post_channel_text(jid, &format!("📊 {question}")).await
    }

    async fn unfollow_channel(&self, jid: &str) -> Result<(), EngineError> {
        self.connected()?;
        self.follows
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .retain(|j| j != jid);
        Ok(())
    }

    async fn mute_channel(&self, jid: &str, _muted: bool) -> Result<(), EngineError> {
        if !jid.ends_with("@newsletter") {
            return Err(EngineError::InvalidChat);
        }
        self.connected()
    }

    async fn react_channel(
        &self,
        jid: &str,
        _server_id: u64,
        _emoji: &str,
    ) -> Result<(), EngineError> {
        if !jid.ends_with("@newsletter") {
            return Err(EngineError::InvalidChat);
        }
        self.connected()
    }

    /// Simulado: uma comunidade fictícia, com o grupo de avisos e dois grupos.
    async fn communities(&self) -> Result<Vec<ponte_wa_adapter::CommunityInfo>, EngineError> {
        self.connected()?;
        let mut v = vec![ponte_wa_adapter::CommunityInfo {
            jid: SIM_COMMUNITY.into(),
            name: Some("Comunidade de teste".into()),
            size: Some(42),
        }];
        v.extend(
            self.communities
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .iter()
                .map(|(j, n)| ponte_wa_adapter::CommunityInfo {
                    jid: j.clone(),
                    name: Some(n.clone()),
                    size: Some(1),
                }),
        );
        Ok(v)
    }

    async fn community_groups(
        &self,
        jid: &str,
    ) -> Result<Vec<ponte_wa_adapter::CommunityGroup>, EngineError> {
        self.connected()?;
        if jid != SIM_COMMUNITY {
            return Ok(vec![]);
        }
        let g = |j: &str, n: &str, m: u32, a: bool| ponte_wa_adapter::CommunityGroup {
            jid: j.into(),
            name: n.into(),
            members: Some(m),
            announcements: a,
        };
        Ok(vec![
            g("120363000000000024@g.us", "Avisos", 42, true),
            g("120363000000000010@g.us", "Grupo de teste 10", 6, false),
            g(
                "120363555000000001@g.us",
                "Grupo aberto da comunidade",
                12,
                false,
            ),
        ])
    }

    async fn join_community_group(
        &self,
        community: &str,
        group: &str,
    ) -> Result<bool, EngineError> {
        self.connected()?;
        if community != SIM_COMMUNITY {
            return Err(EngineError::Forbidden);
        }
        let mut groups = self.groups.lock().unwrap_or_else(|p| p.into_inner());
        let g = groups
            .entry(group.to_owned())
            .or_insert_with(|| synthetic::group(group));
        if !g.members.iter().any(|m| m.me) {
            g.members.push(GroupMember {
                jid: synthetic::ME.into(),
                role: GroupRole::Member,
                me: true,
            });
        }
        Ok(false)
    }

    async fn create_community(
        &self,
        name: &str,
        _description: Option<&str>,
    ) -> Result<GroupInfo, EngineError> {
        let (info, _) = self.create_group(name, &[]).await?;
        self.communities
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push((info.jid.clone(), name.trim().to_owned()));
        Ok(info)
    }

    async fn create_community_group(
        &self,
        _community: &str,
        name: &str,
    ) -> Result<GroupInfo, EngineError> {
        Ok(self.create_group(name, &[]).await?.0)
    }

    async fn link_community_group(&self, _community: &str, group: &str) -> Result<(), EngineError> {
        self.connected()?;
        let g = self.group_info(group).await?;
        if !g.i_am_admin() {
            return Err(EngineError::Forbidden);
        }
        Ok(())
    }

    async fn unlink_community_group(
        &self,
        _community: &str,
        _group: &str,
    ) -> Result<(), EngineError> {
        self.connected()
    }

    async fn deactivate_community(&self, jid: &str) -> Result<(), EngineError> {
        self.connected()?;
        self.communities
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .retain(|(j, _)| j != jid);
        Ok(())
    }

    /// Simulado: a outra pessoa "atende" em 1,5 s; o áudio é consumido e o alto-falante recebe silêncio.
    async fn place_call(
        &self,
        peer: &str,
        io: ponte_wa_adapter::CallIo,
    ) -> Result<String, EngineError> {
        use ponte_core_domain::call::{CallOutcome, CallPhase};
        if !peer.ends_with("@s.whatsapp.net") {
            return Err(EngineError::Rejected(
                "chamadas de voz são entre duas pessoas".into(),
            ));
        }
        self.connected()?;
        let id = format!("SIMOUT{}", self.ids.fetch_add(1, Ordering::Relaxed));
        let c = SimCall {
            peer: peer.to_owned(),
            from_me: true,
            started_ms: now_ms(),
            answered_ms: None,
            ringing: false,
            people: vec![],
        };
        self.calls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id.clone(), c.clone());
        self.apply_now(vec![call_record(&id, &c, CallOutcome::NoAnswer)])
            .await?;
        let _ = self.tx.send(DomainEvent::CallState {
            call_id: id.clone(),
            phase: CallPhase::Ringing,
        });
        let (tx, calls, sink, i) = (
            self.tx.clone(),
            self.calls.clone(),
            self.sink.clone(),
            id.clone(),
        );
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1_500)).await;
            let answered = {
                let mut g = calls.lock().unwrap_or_else(|p| p.into_inner());
                g.get_mut(&i).map(|c| {
                    c.answered_ms = Some(now_ms());
                    c.clone()
                })
            };
            if let Some(c) = answered {
                let _ = tx.send(DomainEvent::CallState {
                    call_id: i.clone(),
                    phase: CallPhase::Live,
                });
                if let Some(sink) = sink {
                    let f = call_record(&i, &c, CallOutcome::Answered);
                    let _ = tokio::task::spawn_blocking(move || sink.apply(vec![f])).await;
                }
            }
        });
        if let Some(v) = io.video {
            sim_video(v, self.calls.clone(), id.clone());
        }
        sim_audio(io.mic, io.speaker, self.calls.clone(), id.clone());
        Ok(id)
    }

    /// Simulado: três participantes fictícios entram na chamada em grupo.
    async fn place_group_call(
        &self,
        group: &str,
        io: ponte_wa_adapter::CallIo,
    ) -> Result<String, EngineError> {
        use ponte_core_domain::call::{CallOutcome, CallPhase};
        if !group.ends_with("@g.us") {
            return Err(EngineError::InvalidChat);
        }
        self.connected()?;
        let id = format!("SIMGRP{}", self.ids.fetch_add(1, Ordering::Relaxed));
        let c = SimCall {
            peer: group.to_owned(),
            from_me: true,
            started_ms: now_ms(),
            answered_ms: Some(now_ms()),
            ringing: false,
            people: vec![],
        };
        self.calls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id.clone(), c.clone());
        self.apply_now(vec![call_record(&id, &c, CallOutcome::Answered)])
            .await?;
        let _ = self.tx.send(DomainEvent::CallState {
            call_id: id.clone(),
            phase: CallPhase::Live,
        });
        let others: Vec<String> = self.others(group).into_iter().take(3).collect();
        if let Some(c) = self
            .calls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_mut(&id)
        {
            c.people = others.clone();
        }
        let people: Vec<(ponte_core_domain::Jid, String)> = others
            .iter()
            .filter_map(|j| {
                ponte_core_domain::Jid::parse(j)
                    .ok()
                    .map(|j| (j, "connected".to_owned()))
            })
            .collect();
        let _ = self.tx.send(DomainEvent::CallParticipants {
            call_id: id.clone(),
            participants: people,
        });
        sim_audio(io.mic, io.speaker, self.calls.clone(), id.clone());
        if let Some(v) = io.video {
            sim_video(v, self.calls.clone(), id.clone());
            if !others.is_empty() {
                let _ = self.tx.send(DomainEvent::CallVideo {
                    call_id: id.clone(),
                    peer_video: true,
                    upgrade_request: false,
                });
            }
        }
        Ok(id)
    }

    async fn accept_call(
        &self,
        call_id: &str,
        io: ponte_wa_adapter::CallIo,
    ) -> Result<(), EngineError> {
        use ponte_core_domain::call::{CallOutcome, CallPhase};
        self.connected()?;
        let c = {
            let mut g = self.calls.lock().unwrap_or_else(|p| p.into_inner());
            let c = g.get_mut(call_id).filter(|c| c.ringing).ok_or_else(|| {
                EngineError::Rejected("essa chamada não está mais tocando".into())
            })?;
            c.ringing = false;
            c.answered_ms = Some(now_ms());
            c.clone()
        };
        let _ = self.tx.send(DomainEvent::CallState {
            call_id: call_id.to_owned(),
            phase: CallPhase::Live,
        });
        self.apply_now(vec![call_record(call_id, &c, CallOutcome::Answered)])
            .await?;
        if let Some(v) = io.video {
            sim_video(v, self.calls.clone(), call_id.to_owned());
        }
        sim_audio(io.mic, io.speaker, self.calls.clone(), call_id.to_owned());
        Ok(())
    }

    async fn reject_call(&self, call_id: &str) -> Result<(), EngineError> {
        use ponte_core_domain::call::{CallEndReason, CallOutcome, CallPhase};
        let c = self
            .calls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(call_id)
            .filter(|c| c.ringing)
            .ok_or_else(|| EngineError::Rejected("essa chamada não está mais tocando".into()))?;
        let _ = self.tx.send(DomainEvent::CallState {
            call_id: call_id.to_owned(),
            phase: CallPhase::Ended {
                reason: CallEndReason::Declined,
            },
        });
        self.apply_now(vec![call_record(call_id, &c, CallOutcome::Declined)])
            .await
    }

    async fn end_call(&self, call_id: &str) -> Result<(), EngineError> {
        use ponte_core_domain::call::{CallEndReason, CallOutcome, CallPhase, outcome_for};
        let Some(c) = self
            .calls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(call_id)
        else {
            return Ok(());
        };
        let answered = c.answered_ms.is_some();
        let reason = if answered {
            CallEndReason::Hangup
        } else {
            CallEndReason::NoAnswer
        };
        let _ = self.tx.send(DomainEvent::CallState {
            call_id: call_id.to_owned(),
            phase: CallPhase::Ended { reason },
        });
        let outcome = if c.ringing {
            CallOutcome::Declined
        } else {
            outcome_for(c.from_me, answered, reason)
        };
        self.apply_now(vec![call_record(call_id, &c, outcome)])
            .await
    }

    /// Simulado: o vídeo da câmera é consumido e o "outro lado" devolve o mesmo vídeo (como um espelho).
    async fn set_call_video(
        &self,
        call_id: &str,
        video: Option<ponte_wa_adapter::VideoIo>,
    ) -> Result<(), EngineError> {
        if !self
            .calls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains_key(call_id)
        {
            return Err(EngineError::Rejected("nenhuma chamada em andamento".into()));
        }
        let on = video.is_some();
        if let Some(v) = video {
            sim_video(v, self.calls.clone(), call_id.to_owned());
        }
        let _ = self.tx.send(DomainEvent::CallVideo {
            call_id: call_id.to_owned(),
            peer_video: on,
            upgrade_request: false,
        });
        Ok(())
    }

    /// Simulado: o primeiro participante "responde" com a mesma reação.
    async fn call_reaction(&self, call_id: &str, emoji: &str) -> Result<(), EngineError> {
        let who = self.sim_group_call(call_id)?;
        if emoji.chars().count() > 8 {
            return Err(EngineError::Rejected("reação inválida".into()));
        }
        if let Some(j) = who
            .first()
            .and_then(|j| ponte_core_domain::Jid::parse(j).ok())
        {
            let _ = self.tx.send(DomainEvent::CallReaction {
                call_id: call_id.to_owned(),
                participant: j,
                emoji: (!emoji.is_empty()).then(|| emoji.to_owned()),
            });
        }
        Ok(())
    }

    /// Simulado: o segundo participante acompanha (levanta ou abaixa a mão junto).
    async fn raise_hand(&self, call_id: &str, raised: bool) -> Result<(), EngineError> {
        let who = self.sim_group_call(call_id)?;
        if let Some(j) = who
            .get(1)
            .and_then(|j| ponte_core_domain::Jid::parse(j).ok())
        {
            let _ = self.tx.send(DomainEvent::CallHand {
                call_id: call_id.to_owned(),
                participant: j,
                raised,
            });
        }
        Ok(())
    }

    async fn share_screen(&self, call_id: &str, _on: bool) -> Result<(), EngineError> {
        self.sim_group_call(call_id).map(|_| ())
    }

    async fn create_call_link(&self, video: bool) -> Result<String, EngineError> {
        self.connected()?;
        let n = self.ids.fetch_add(1, Ordering::Relaxed);
        Ok(ponte_core_domain::call::call_link_url(
            video,
            &format!("SIMLINK{n}"),
        ))
    }

    /// Simulado: links `SIMLINK…` são deste aparelho (administra); outros são de um contato, com sala de espera.
    async fn preview_call_link(
        &self,
        link: &str,
    ) -> Result<ponte_wa_adapter::CallLinkInfo, EngineError> {
        self.connected()?;
        let (video, token) = ponte_core_domain::call::parse_call_link(link)
            .ok_or_else(|| EngineError::Rejected("link de chamada inválido".into()))?;
        let mine = token.starts_with("SIMLINK");
        Ok(ponte_wa_adapter::CallLinkInfo {
            url: ponte_core_domain::call::call_link_url(video, &token),
            video,
            creator: if mine {
                synthetic::ME.to_owned()
            } else {
                "5500900000002@s.whatsapp.net".to_owned()
            },
            waiting_room: !mine,
            is_admin: mine,
        })
    }

    /// Simulado: no link próprio, um contato fictício pede para entrar (sala de espera); nos outros, entra depois
    /// de 1 s "aguardando aprovação".
    async fn join_call_link(
        &self,
        link: &str,
        io: ponte_wa_adapter::CallIo,
    ) -> Result<String, EngineError> {
        use ponte_core_domain::call::{CallOutcome, CallPhase};
        let info = self.preview_call_link(link).await?;
        if info.video && io.video.is_none() {
            return Err(EngineError::Rejected(
                "link de vídeo: é preciso entrar com a câmera".into(),
            ));
        }
        if !info.is_admin {
            tokio::time::sleep(Duration::from_millis(1000)).await;
        }
        let id = format!("SIMLNK{}", self.ids.fetch_add(1, Ordering::Relaxed));
        let c = SimCall {
            peer: info.url.clone(),
            from_me: true,
            started_ms: now_ms(),
            answered_ms: Some(now_ms()),
            ringing: false,
            people: vec![info.creator.clone()],
        };
        self.calls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(id.clone(), c.clone());
        self.apply_now(vec![call_record(&id, &c, CallOutcome::Answered)])
            .await?;
        let _ = self.tx.send(DomainEvent::CallState {
            call_id: id.clone(),
            phase: CallPhase::Live,
        });
        if info.is_admin {
            if let Ok(j) = ponte_core_domain::Jid::parse("5500900000004@s.whatsapp.net") {
                let _ = self.tx.send(DomainEvent::CallWaitingRoom {
                    call_id: id.clone(),
                    admin: true,
                    approval: true,
                    waiting: vec![j],
                });
            }
        } else if let Ok(j) = ponte_core_domain::Jid::parse(&info.creator) {
            let _ = self.tx.send(DomainEvent::CallParticipants {
                call_id: id.clone(),
                participants: vec![(j, "connected".to_owned())],
            });
        }
        sim_audio(io.mic, io.speaker, self.calls.clone(), id.clone());
        if let Some(v) = io.video {
            sim_video(v, self.calls.clone(), id.clone());
        }
        Ok(id)
    }

    async fn answer_waiting(
        &self,
        call_id: &str,
        who: &str,
        admit: bool,
    ) -> Result<(), EngineError> {
        self.sim_call_exists(call_id)?;
        ponte_core_domain::Jid::parse(who)
            .map_err(|_| EngineError::Rejected("participante inválido".into()))?;
        let people = {
            let mut calls = self.calls.lock().unwrap_or_else(|p| p.into_inner());
            let c = calls
                .get_mut(call_id)
                .ok_or_else(|| EngineError::Rejected("nenhuma chamada em andamento".into()))?;
            if admit && !c.people.iter().any(|p| p == who) {
                c.people.push(who.to_owned());
            }
            c.people.clone()
        };
        let _ = self.tx.send(DomainEvent::CallWaitingRoom {
            call_id: call_id.to_owned(),
            admin: true,
            approval: true,
            waiting: vec![],
        });
        let list = people
            .iter()
            .filter(|p| p.as_str() != synthetic::ME)
            .filter_map(|p| {
                ponte_core_domain::Jid::parse(p)
                    .ok()
                    .map(|j| (j, "connected".to_owned()))
            })
            .collect();
        let _ = self.tx.send(DomainEvent::CallParticipants {
            call_id: call_id.to_owned(),
            participants: list,
        });
        Ok(())
    }

    /// Simulado: começa com os padrões do app oficial e guarda as mudanças.
    async fn privacy(
        &self,
    ) -> Result<
        Vec<(
            ponte_wa_adapter::PrivacyKey,
            ponte_wa_adapter::PrivacyChoice,
        )>,
        EngineError,
    > {
        self.connected()?;
        Ok(self
            .privacy
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone())
    }

    async fn set_privacy(
        &self,
        key: ponte_wa_adapter::PrivacyKey,
        choice: ponte_wa_adapter::PrivacyChoice,
    ) -> Result<(), EngineError> {
        self.connected()?;
        if !key.choices().contains(&choice) {
            return Err(EngineError::Rejected(
                "opção de privacidade inválida".into(),
            ));
        }
        let mut p = self.privacy.lock().unwrap_or_else(|p| p.into_inner());
        match p.iter_mut().find(|(k, _)| *k == key) {
            Some(e) => e.1 = choice,
            None => p.push((key, choice)),
        }
        Ok(())
    }

    async fn blocked(&self) -> Result<Vec<String>, EngineError> {
        self.connected()?;
        let mut v: Vec<String> = self
            .blocked
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .cloned()
            .collect();
        v.sort();
        Ok(v)
    }

    async fn set_blocked(&self, jid: &str, blocked: bool) -> Result<(), EngineError> {
        self.connected()?;
        if !jid.ends_with("@s.whatsapp.net") || ponte_core_domain::Jid::parse(jid).is_err() {
            return Err(EngineError::InvalidChat);
        }
        let mut b = self.blocked.lock().unwrap_or_else(|p| p.into_inner());
        if blocked {
            b.insert(jid.to_owned());
        } else {
            b.remove(jid);
        }
        Ok(())
    }

    /// Simulado: o "celular" confirma a mudança como faria o servidor.
    async fn set_default_timer(&self, secs: u32) -> Result<(), EngineError> {
        self.connected()?;
        if !ponte_core_domain::privacy::valid_timer(secs) {
            return Err(EngineError::Rejected("temporizador inválido".into()));
        }
        let _ = self.tx.send(DomainEvent::AccountSetting {
            key: ponte_core_domain::privacy::setting::DEFAULT_TIMER.to_owned(),
            value: secs.to_string(),
        });
        Ok(())
    }

    async fn set_link_previews_off(&self, off: bool) -> Result<(), EngineError> {
        self.connected()?;
        let _ = self.tx.send(DomainEvent::AccountSetting {
            key: ponte_core_domain::privacy::setting::LINK_PREVIEWS_OFF.to_owned(),
            value: if off { "1" } else { "0" }.to_owned(),
        });
        Ok(())
    }

    /// Simulado: grava a enquete localmente, sem segredo (não há votos cifrados no motor simulado).
    async fn create_poll(
        &self,
        chat: &str,
        question: &str,
        options: &[String],
        selectable: u32,
    ) -> Result<String, EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        let options = ponte_wa_adapter::validate_poll(question, options)?;
        self.connected()?;
        let id = self.new_message_id().await?;
        let facts = ponte_wa_adapter::facts_for_new_poll(
            chat,
            &id,
            "me",
            question,
            &options,
            u32::from(selectable == 1),
            vec![],
            now_ms(),
        );
        self.apply_local(facts).await?;
        Ok(id)
    }

    async fn send_contacts(
        &self,
        chat: &str,
        contacts: &[ponte_core_domain::card::ContactCard],
    ) -> Result<String, EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        ponte_wa_adapter::check_contacts(contacts)?;
        self.connected()?;
        let id = self.new_message_id().await?;
        self.apply_local(ponte_wa_adapter::facts_for_contacts(
            chat,
            &id,
            contacts,
            now_ms(),
        ))
        .await?;
        Ok(id)
    }

    async fn send_location(
        &self,
        chat: &str,
        location: &ponte_core_domain::card::LocationCard,
    ) -> Result<String, EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        ponte_wa_adapter::check_location(location)?;
        self.connected()?;
        let id = self.new_message_id().await?;
        self.apply_local(ponte_wa_adapter::facts_for_location(
            chat,
            &id,
            location,
            now_ms(),
        ))
        .await?;
        Ok(id)
    }

    async fn set_chat_timer(&self, chat: &str, secs: u32) -> Result<(), EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        if !ponte_core_domain::privacy::valid_timer(secs) {
            return Err(EngineError::Rejected("temporizador inválido".into()));
        }
        self.connected()?;
        let id = self.new_message_id().await?;
        self.apply_local(ponte_wa_adapter::facts_for_timer(chat, &id, secs, now_ms()))
            .await
    }

    async fn vote_poll(
        &self,
        chat: &str,
        poll_id: &str,
        options: &[String],
    ) -> Result<(), EngineError> {
        if !chat.contains('@') {
            return Err(EngineError::InvalidChat);
        }
        self.connected()?;
        self.apply_local(vec![SyncFact::PollVote {
            chat: chat.to_owned(),
            poll_id: poll_id.to_owned(),
            voter: "me".to_owned(),
            options: options.to_vec(),
            at_ms: now_ms(),
        }])
        .await
    }

    /// Simulado: um recado fictício para qualquer contato.
    async fn contact_about(&self, jid: &str) -> Result<Option<String>, EngineError> {
        self.connected()?;
        if !jid.ends_with("@s.whatsapp.net") {
            return Err(EngineError::InvalidChat);
        }
        Ok(Some("Disponível (motor simulado)".to_owned()))
    }

    async fn own_jid(&self) -> Option<String> {
        Some(synthetic::ME.to_owned())
    }

    async fn own_profile(&self) -> Result<ponte_wa_adapter::OwnProfile, EngineError> {
        self.connected()?;
        let p = self.profile.lock().unwrap_or_else(|p| p.into_inner());
        Ok(ponte_wa_adapter::OwnProfile {
            jid: synthetic::ME.to_owned(),
            name: p.0.clone(),
            about: p.1.clone(),
            devices: 2,
        })
    }

    async fn set_profile_name(&self, name: &str) -> Result<(), EngineError> {
        self.connected()?;
        ponte_wa_adapter::check_profile_text(Some(name), None)?;
        self.profile.lock().unwrap_or_else(|p| p.into_inner()).0 = name.trim().to_owned();
        Ok(())
    }

    async fn set_about(&self, text: &str) -> Result<(), EngineError> {
        self.connected()?;
        ponte_wa_adapter::check_profile_text(None, Some(text))?;
        let t = text.trim();
        self.profile.lock().unwrap_or_else(|p| p.into_inner()).1 =
            (!t.is_empty()).then(|| t.to_owned());
        Ok(())
    }

    async fn set_profile_photo(&self, jpeg: Option<Vec<u8>>) -> Result<(), EngineError> {
        self.connected()?;
        if let Some(j) = &jpeg {
            ponte_wa_adapter::check_profile_photo(j)?;
        }
        Ok(())
    }

    async fn set_group_photo(&self, group: &str, jpeg: Option<Vec<u8>>) -> Result<(), EngineError> {
        self.connected()?;
        if !group.ends_with("@g.us") {
            return Err(EngineError::InvalidChat);
        }
        if let Some(j) = &jpeg {
            ponte_wa_adapter::check_profile_photo(j)?;
        }
        Ok(())
    }

    /// Simulado: quem é chamado aparece "tocando" e entra logo depois.
    async fn invite_to_call(
        &self,
        call_id: &str,
        who: &str,
        ring_again: bool,
    ) -> Result<(), EngineError> {
        let mut people = self.sim_group_call(call_id)?;
        let j = ponte_core_domain::Jid::parse(who)
            .map_err(|_| EngineError::Rejected("participante inválido".into()))?;
        if ring_again != people.iter().any(|p| p == who) {
            return Err(EngineError::Rejected(if ring_again {
                "essa pessoa não está na chamada".into()
            } else {
                "essa pessoa já está na chamada".into()
            }));
        }
        if !ring_again {
            people.push(who.to_owned());
            if let Some(c) = self
                .calls
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get_mut(call_id)
            {
                c.people = people.clone();
            }
        }
        let list = people
            .iter()
            .filter_map(|p| ponte_core_domain::Jid::parse(p).ok())
            .map(|p| {
                let state = if p == j { "ringing" } else { "connected" };
                (p, state.to_owned())
            })
            .collect();
        let _ = self.tx.send(DomainEvent::CallParticipants {
            call_id: call_id.to_owned(),
            participants: list,
        });
        Ok(())
    }

    async fn set_call_approval(&self, call_id: &str, on: bool) -> Result<(), EngineError> {
        self.sim_call_exists(call_id)?;
        let _ = self.tx.send(DomainEvent::CallWaitingRoom {
            call_id: call_id.to_owned(),
            admin: true,
            approval: on,
            waiting: vec![],
        });
        Ok(())
    }

    async fn request_peer_keyframe(&self, call_id: &str) -> Result<(), EngineError> {
        if self
            .calls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains_key(call_id)
        {
            Ok(())
        } else {
            Err(EngineError::Rejected("nenhuma chamada em andamento".into()))
        }
    }

    async fn mute_call(&self, call_id: &str, _muted: bool) -> Result<(), EngineError> {
        if self
            .calls
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains_key(call_id)
        {
            Ok(())
        } else {
            Err(EngineError::Rejected("nenhuma chamada em andamento".into()))
        }
    }

    async fn logout(&self) -> Result<(), EngineError> {
        let handle = self.task.lock().unwrap_or_else(|p| p.into_inner()).take();
        match handle {
            Some(h) if !h.is_finished() => {
                h.abort();
                Self::set_state(&self.state, ConnectionState::LoggedOut);
                let _ = self
                    .tx
                    .send(DomainEvent::ConnectionChanged(ConnectionState::LoggedOut));
                Ok(())
            }
            _ => Err(EngineError::NotRunning),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ponte_wa_adapter::testing::{
        lifecycle_contract, logout_contract, pair_code_contract, wait_for,
    };

    #[tokio::test]
    async fn passes_lifecycle_contract() {
        lifecycle_contract(&SimulatedEngine::new(scripts::linked())).await;
    }

    #[tokio::test]
    async fn passes_pair_code_contract() {
        let mut script = scripts::pairing_then_connected();
        script.truncate(2); // fica em vinculação: QR emitido, ninguém lê
        pair_code_contract(&SimulatedEngine::new(script)).await;
    }

    struct MemSink(Mutex<Vec<SyncFact>>);
    impl SyncSink for MemSink {
        fn apply(&self, facts: Vec<SyncFact>) -> Result<(), String> {
            self.0.lock().unwrap().extend(facts);
            Ok(())
        }
    }

    #[tokio::test]
    async fn created_channel_is_owned_listed_and_posts_show_up() {
        let e = SimulatedEngine::new(scripts::linked());
        let mut rx = e.subscribe();
        e.start().await.unwrap();
        wait_for(&e, &mut rx, Duration::from_secs(5), |ev| {
            *ev == DomainEvent::ConnectionChanged(ConnectionState::Connected)
        })
        .await
        .expect("conectado");
        let i = e.create_channel("Meu canal", Some("teste")).await.unwrap();
        assert_eq!(i.role, ponte_core_domain::channel::ChannelRole::Owner);
        assert!(e.channels().await.unwrap().iter().any(|c| c.jid == i.jid));
        e.post_channel_text(&i.jid, "primeira").await.unwrap();
        let posts = e.channel_posts(&i.jid, None, 10).await.unwrap();
        assert!(posts.iter().any(|f| matches!(f, SyncFact::Message(m) if m.text.as_deref() == Some("primeira") && m.from_me)));
        assert_eq!(
            e.edit_channel(&i.jid, Some("Outro"), None)
                .await
                .unwrap()
                .name,
            "Outro"
        );
        e.delete_channel(&i.jid).await.unwrap();
        assert!(e.post_channel_text(&i.jid, "x").await.is_err());
        assert!(!e.channels().await.unwrap().iter().any(|c| c.jid == i.jid));
    }

    #[test]
    fn business_script_has_labels_replies_and_choices() {
        let facts = synthetic::business(1);
        let labels = facts
            .iter()
            .filter(|f| {
                matches!(
                    f,
                    SyncFact::ListEdit {
                        business: true,
                        color: Some(_),
                        ..
                    }
                )
            })
            .count();
        let replies = facts
            .iter()
            .filter(|f| matches!(f, SyncFact::QuickReply { .. }))
            .count();
        let cards = facts
            .iter()
            .filter(|f| {
                matches!(
                    f,
                    SyncFact::Card {
                        card: ponte_core_domain::card::Card::Choices(_),
                        ..
                    }
                )
            })
            .count();
        assert_eq!((labels, replies, cards), (4, 3, 2));
        // Só conversas individuais da faixa fictícia (as de número 3, 10, 17... são grupos).
        assert!(facts.iter().all(|f| match f {
            SyncFact::ListMember { chat, .. } =>
                chat.starts_with("5500900000") && chat.ends_with("@s.whatsapp.net"),
            _ => true,
        }));
    }

    #[tokio::test]
    async fn poll_is_created_and_voted_locally() {
        let sink = Arc::new(MemSink(Mutex::new(vec![])));
        let e = SimulatedEngine::new(scripts::linked_with_chats()).with_sink(sink.clone());
        let mut rx = e.subscribe();
        e.start().await.unwrap();
        wait_for(&e, &mut rx, Duration::from_secs(5), |ev| {
            *ev == DomainEvent::ChatsChanged
        })
        .await
        .expect("sync inicial");
        let chat = "5500900000001@s.whatsapp.net";
        let opts = vec!["Sim".to_owned(), "Não".to_owned()];
        assert!(e.create_poll(chat, "Pizza?", &opts[..1], 1).await.is_err());
        let id = e.create_poll(chat, "Pizza?", &opts, 1).await.unwrap();
        e.vote_poll(chat, &id, &opts[..1]).await.unwrap();
        let facts = sink.0.lock().unwrap();
        assert!(facts.iter().any(|f| matches!(f,
            SyncFact::Poll { id: i, selectable: 1, options, .. } if *i == id && options.len() == 2)));
        assert!(facts.iter().any(|f| matches!(f,
            SyncFact::PollVote { poll_id, voter, options, .. } if *poll_id == id && voter == "me" && options == &["Sim"])));
    }

    #[tokio::test]
    async fn chat_action_is_applied_locally_and_announced() {
        let sink = Arc::new(MemSink(Mutex::new(vec![])));
        let e = SimulatedEngine::new(scripts::linked_with_chats()).with_sink(sink.clone());
        let mut rx = e.subscribe();
        e.start().await.unwrap();
        wait_for(&e, &mut rx, Duration::from_secs(5), |ev| {
            *ev == DomainEvent::ChatsChanged
        })
        .await
        .expect("sync inicial");
        assert!(
            sink.0.lock().unwrap().len() > 100,
            "roteiro sintético não gravou conversas"
        );
        let chat = "5500900000001@s.whatsapp.net";
        e.chat_action(chat, ChatAction::Pin { pinned: true })
            .await
            .unwrap();
        assert!(
            sink.0
                .lock()
                .unwrap()
                .iter()
                .any(|f| matches!(f, SyncFact::Pinned { chat: c, pinned: true, .. } if c == chat))
        );
        assert!(matches!(
            e.chat_action("sem-arroba", ChatAction::Delete).await,
            Err(EngineError::InvalidChat)
        ));
        e.stop().await.unwrap();
    }

    #[tokio::test]
    async fn groups_follow_whatsapp_rules() {
        use ponte_core_domain::group::GroupAction as A;
        let e = SimulatedEngine::new(scripts::linked());
        let mut rx = e.subscribe();
        e.start().await.unwrap();
        wait_for(&e, &mut rx, Duration::from_secs(5), |ev| {
            *ev == DomainEvent::ConnectionChanged(ConnectionState::Connected)
        })
        .await
        .expect("conectado");
        // Grupo par: esta conta é admin; ímpar: membro comum.
        let admin = "120363000000000010@g.us";
        let member = "120363000000000003@g.us";
        let g = e.group_info(admin).await.unwrap();
        assert!(g.i_am_admin() && g.fetched_ms > 0);
        assert!(!e.group_info(member).await.unwrap().i_am_admin());
        assert!(matches!(
            e.group_action(member, &A::SetAnnounce { on: true }).await,
            Err(EngineError::Rejected(_))
        ));
        // Adicionar: número terminado em 0000 é recusado pela "privacidade".
        let refused = e
            .group_action(
                admin,
                &A::Add {
                    members: vec![
                        "5500900000123@s.whatsapp.net".into(),
                        "5500900010000@s.whatsapp.net".into(),
                    ],
                },
            )
            .await
            .unwrap();
        assert_eq!(refused.len(), 1);
        assert_eq!(refused[0].code, "403");
        let g = e.group_info(admin).await.unwrap();
        assert!(
            g.members
                .iter()
                .any(|m| m.jid == "5500900000123@s.whatsapp.net")
        );
        // Pedidos de entrada aparecem com a aprovação ligada; aprovar adiciona.
        e.group_action(admin, &A::SetApproval { on: true })
            .await
            .unwrap();
        let reqs = e.group_requests(admin).await.unwrap();
        assert_eq!(reqs.len(), 1);
        e.group_action(
            admin,
            &A::Approve {
                member: reqs[0].0.clone(),
            },
        )
        .await
        .unwrap();
        assert!(e.group_requests(admin).await.unwrap().is_empty());
        assert!(
            e.group_info(admin)
                .await
                .unwrap()
                .members
                .iter()
                .any(|m| m.jid == reqs[0].0)
        );
        // Link de convite só para admin; sair deixa o grupo inacessível.
        assert!(
            e.group_invite_link(admin, false)
                .await
                .unwrap()
                .starts_with("https://")
        );
        assert!(matches!(
            e.group_invite_link(member, false).await,
            Err(EngineError::Forbidden)
        ));
        e.group_action(member, &A::Leave).await.unwrap();
        assert!(matches!(
            e.group_info(member).await,
            Err(EngineError::Forbidden)
        ));
        // Criar e entrar por convite.
        let (created, refused) = e
            .create_group(
                "Novo",
                &[
                    "5500900000124@s.whatsapp.net".into(),
                    "5500900020000@s.whatsapp.net".into(),
                ],
            )
            .await
            .unwrap();
        assert_eq!(created.my_role(), Some(GroupRole::SuperAdmin));
        assert_eq!((created.members.len(), refused.len()), (2, 1));
        assert!(e.invite_preview("INVALIDO123").await.is_err());
        let (j, pending) = e.join_group("SIMULADO0001").await.unwrap();
        assert!(!pending && e.group_info(&j).await.is_ok());
        assert!(e.join_group("SIMULADOAPROVA1").await.unwrap().1);
        e.stop().await.unwrap();
    }

    #[tokio::test]
    async fn status_post_is_recorded_and_viewed() {
        let sink = Arc::new(MemSink(Mutex::new(vec![])));
        let e = SimulatedEngine::new(scripts::linked()).with_sink(sink.clone());
        let mut rx = e.subscribe();
        e.start().await.unwrap();
        wait_for(&e, &mut rx, Duration::from_secs(5), |ev| {
            *ev == DomainEvent::ConnectionChanged(ConnectionState::Connected)
        })
        .await
        .expect("conectado");
        assert!(e.status_audience().await.unwrap().is_some());
        let post = ponte_wa_adapter::StatusPost::Text {
            text: "oi".into(),
            background: 0xFF2F7D4F,
            font: 0,
        };
        assert!(
            e.post_status("ST1", &post, &[]).await.is_err(),
            "sem destinatários"
        );
        let to = vec![
            "5500900000001@s.whatsapp.net".to_owned(),
            "5500900000002@s.whatsapp.net".to_owned(),
        ];
        e.post_status("ST1", &post, &to).await.unwrap();
        tokio::time::sleep(Duration::from_millis(400)).await;
        let facts = sink.0.lock().unwrap().clone();
        assert!(facts.iter().any(|f| matches!(f, SyncFact::Message(m) if m.id == "ST1" && m.from_me && m.chat == "status@broadcast")));
        assert!(
            facts
                .iter()
                .any(|f| matches!(f, SyncFact::GroupReceipt { id, .. } if id == "ST1"))
        );
        e.mute_status("5500900000001@s.whatsapp.net", true)
            .await
            .unwrap();
        e.revoke_status("ST1", &to).await.unwrap();
        let facts = sink.0.lock().unwrap().clone();
        assert!(
            facts
                .iter()
                .any(|f| matches!(f, SyncFact::StatusMuted { muted: true, .. }))
        );
        assert!(
            facts
                .iter()
                .any(|f| matches!(f, SyncFact::Revoked { id, .. } if id == "ST1"))
        );
        e.stop().await.unwrap();
    }

    #[tokio::test]
    async fn channels_and_communities() {
        let e = SimulatedEngine::new(scripts::linked());
        let mut rx = e.subscribe();
        e.start().await.unwrap();
        wait_for(&e, &mut rx, Duration::from_secs(5), |ev| {
            *ev == DomainEvent::ConnectionChanged(ConnectionState::Connected)
        })
        .await
        .expect("conectado");
        // Canais: seguidos, publicações paginadas pelo número no servidor, seguir e deixar.
        let chs = e.channels().await.unwrap();
        assert_eq!(chs.len(), 2);
        let jid = chs[0].jid.clone();
        let first = e.channel_posts(&jid, None, 10).await.unwrap();
        let sids: Vec<u64> = first
            .iter()
            .filter_map(|f| match f {
                SyncFact::ChannelPost { server_id, .. } => Some(*server_id),
                _ => None,
            })
            .collect();
        assert_eq!(sids.len(), 10);
        let older = e
            .channel_posts(&jid, sids.iter().min().copied(), 10)
            .await
            .unwrap();
        assert!(older.iter().all(
            |f| !matches!(f, SyncFact::ChannelPost { server_id, .. } if sids.contains(server_id))
        ));
        let p = e.channel_preview("SIMULADO-X").await.unwrap();
        e.follow_channel(&p.jid).await.unwrap();
        assert_eq!(e.channels().await.unwrap().len(), 3);
        e.unfollow_channel(&p.jid).await.unwrap();
        assert_eq!(e.channels().await.unwrap().len(), 2);
        assert!(e.channel_preview("INVALIDO").await.is_err());
        assert!(matches!(
            e.channel_posts("x@g.us", None, 5).await,
            Err(EngineError::InvalidChat)
        ));
        // Comunidades: avisos primeiro, entrar num grupo, criar.
        let cs = e.communities().await.unwrap();
        let groups = e.community_groups(&cs[0].jid).await.unwrap();
        assert!(groups[0].announcements);
        let open = groups
            .iter()
            .find(|g| g.jid.starts_with("120363555"))
            .unwrap();
        assert!(!e.join_community_group(&cs[0].jid, &open.jid).await.unwrap());
        assert!(e.group_info(&open.jid).await.unwrap().my_role().is_some());
        let new = e
            .create_community("Minha comunidade", Some("teste"))
            .await
            .unwrap();
        assert!(
            e.communities()
                .await
                .unwrap()
                .iter()
                .any(|c| c.jid == new.jid)
        );
        e.deactivate_community(&new.jid).await.unwrap();
        assert!(
            !e.communities()
                .await
                .unwrap()
                .iter()
                .any(|c| c.jid == new.jid)
        );
        e.stop().await.unwrap();
    }

    #[tokio::test]
    async fn calls_ring_answer_and_end() {
        use ponte_core_domain::call::{CallEndReason, CallOutcome, CallPhase};
        let sink = Arc::new(MemSink(Mutex::new(vec![])));
        let mut script = scripts::linked();
        script.push(Step::IncomingCall {
            from: "5500900000002@s.whatsapp.net".into(),
        });
        let e = SimulatedEngine::new(script).with_sink(sink.clone());
        let mut rx = e.subscribe();
        e.start().await.unwrap();
        let Some(DomainEvent::IncomingCall { call_id, video, .. }) =
            wait_for(&e, &mut rx, Duration::from_secs(5), |ev| {
                matches!(ev, DomainEvent::IncomingCall { .. })
            })
            .await
        else {
            panic!("chamada recebida");
        };
        assert!(!video);
        let io = || {
            let (_mtx, mic) = async_channel::bounded::<Vec<i16>>(4);
            let (speaker, _srx) = async_channel::bounded::<Vec<i16>>(4);
            ponte_wa_adapter::CallIo {
                mic,
                speaker,
                video: None,
            }
        };
        // Atender e desligar: histórico com "atendida".
        e.accept_call(&call_id, io()).await.unwrap();
        assert!(e.accept_call(&call_id, io()).await.is_err(), "já atendida");
        e.end_call(&call_id).await.unwrap();
        let ended = wait_for(&e, &mut rx, Duration::from_secs(2), |ev| {
            matches!(
                ev,
                DomainEvent::CallState {
                    phase: CallPhase::Ended { .. },
                    ..
                }
            )
        })
        .await;
        assert!(matches!(
            ended,
            Some(DomainEvent::CallState {
                phase: CallPhase::Ended {
                    reason: CallEndReason::Hangup
                },
                ..
            })
        ));
        // Ligar: toca, "atende" em 1,5 s, desligar.
        assert!(e.place_call("1-2@g.us", io()).await.is_err(), "voz 1:1");
        let out = e
            .place_call("5500900000003@s.whatsapp.net", io())
            .await
            .unwrap();
        let live = wait_for(&e, &mut rx, Duration::from_secs(3), |ev| {
            matches!(
                ev,
                DomainEvent::CallState {
                    phase: CallPhase::Live,
                    ..
                }
            )
        })
        .await;
        assert!(live.is_some());
        e.mute_call(&out, true).await.unwrap();
        e.end_call(&out).await.unwrap();
        let facts = sink.0.lock().unwrap().clone();
        let last = |id: &str| {
            facts.iter().rev().find_map(|f| match f {
                SyncFact::Call(r) if r.id == id => Some(r.outcome),
                _ => None,
            })
        };
        assert_eq!(last(&call_id), Some(CallOutcome::Answered));
        assert_eq!(last(&out), Some(CallOutcome::Answered));
        e.stop().await.unwrap();
    }

    #[tokio::test]
    async fn video_and_group_calls() {
        use ponte_core_domain::call::CallPhase;
        let sink = Arc::new(MemSink(Mutex::new(vec![])));
        let e = SimulatedEngine::new(scripts::linked()).with_sink(sink);
        let mut rx = e.subscribe();
        e.start().await.unwrap();
        wait_for(&e, &mut rx, Duration::from_secs(5), |ev| {
            *ev == DomainEvent::ConnectionChanged(ConnectionState::Connected)
        })
        .await
        .expect("conectado");
        let audio = || {
            let (_mtx, mic) = async_channel::bounded::<Vec<i16>>(4);
            let (speaker, _srx) = async_channel::bounded::<Vec<i16>>(4);
            (mic, speaker)
        };
        let (mic, speaker) = audio();
        let id = e
            .place_call(
                "5500900000003@s.whatsapp.net",
                ponte_wa_adapter::CallIo {
                    mic,
                    speaker,
                    video: None,
                },
            )
            .await
            .unwrap();
        let (src_tx, source) = async_channel::bounded::<Vec<u8>>(4);
        let (sink, sink_rx) = async_channel::bounded::<ponte_wa_adapter::VideoUnit>(4);
        let vio = |source, sink| ponte_wa_adapter::VideoIo {
            source,
            sink,
            keyframe_needed: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        // Câmera ligada no meio da chamada: o outro lado passa a ter vídeo e o simulado devolve os quadros.
        assert!(
            e.set_call_video("nao-existe", Some(vio(source.clone(), sink.clone())))
                .await
                .is_err()
        );
        e.set_call_video(&id, Some(vio(source, sink)))
            .await
            .unwrap();
        let ev = wait_for(&e, &mut rx, Duration::from_secs(2), |ev| {
            matches!(ev, DomainEvent::CallVideo { .. })
        })
        .await;
        assert!(matches!(
            ev,
            Some(DomainEvent::CallVideo {
                peer_video: true,
                ..
            })
        ));
        let au = vec![0, 0, 0, 1, 0x65, 1, 2, 3];
        src_tx.send(au.clone()).await.unwrap();
        let back = tokio::time::timeout(Duration::from_secs(2), sink_rx.recv()).await;
        let back = back.unwrap().unwrap();
        assert_eq!((back.data, back.from), (au, None));
        e.request_peer_keyframe(&id).await.unwrap();
        e.set_call_video(&id, None).await.unwrap();
        let ev = wait_for(&e, &mut rx, Duration::from_secs(2), |ev| {
            matches!(ev, DomainEvent::CallVideo { .. })
        })
        .await;
        assert!(matches!(
            ev,
            Some(DomainEvent::CallVideo {
                peer_video: false,
                ..
            })
        ));
        e.end_call(&id).await.unwrap();
        assert!(e.request_peer_keyframe(&id).await.is_err(), "acabou");

        // Em grupo: só para grupos; entra direto e lista quem está na chamada.
        let (mic, speaker) = audio();
        let bad = ponte_wa_adapter::CallIo {
            mic,
            speaker,
            video: None,
        };
        assert!(
            e.place_group_call("5500900000003@s.whatsapp.net", bad)
                .await
                .is_err()
        );
        let (mic, speaker) = audio();
        let g = e
            .place_group_call(
                "120363000000000024@g.us",
                ponte_wa_adapter::CallIo {
                    mic,
                    speaker,
                    video: None,
                },
            )
            .await
            .unwrap();
        let ev = wait_for(&e, &mut rx, Duration::from_secs(2), |ev| {
            matches!(ev, DomainEvent::CallParticipants { .. })
        })
        .await;
        let Some(DomainEvent::CallParticipants {
            call_id,
            participants,
        }) = ev
        else {
            panic!("participantes");
        };
        assert_eq!(call_id, g);
        assert!(!participants.is_empty() && participants.len() <= 3);
        assert!(participants.iter().all(|(_, s)| s == "connected"));
        e.end_call(&g).await.unwrap();
        let ended = wait_for(&e, &mut rx, Duration::from_secs(2), |ev| {
            matches!(
                ev,
                DomainEvent::CallState {
                    phase: CallPhase::Ended { .. },
                    ..
                }
            )
        })
        .await;
        assert!(ended.is_some());
        e.stop().await.unwrap();
    }

    #[tokio::test]
    async fn group_extras_and_call_links() {
        let sink = Arc::new(MemSink(Mutex::new(vec![])));
        let e = SimulatedEngine::new(scripts::linked()).with_sink(sink);
        let mut rx = e.subscribe();
        e.start().await.unwrap();
        wait_for(&e, &mut rx, Duration::from_secs(5), |ev| {
            *ev == DomainEvent::ConnectionChanged(ConnectionState::Connected)
        })
        .await
        .expect("conectado");
        let io = |video: bool| {
            let (_mtx, mic) = async_channel::bounded::<Vec<i16>>(4);
            let (speaker, _srx) = async_channel::bounded::<Vec<i16>>(4);
            let video = video.then(|| {
                let (_t, source) = async_channel::bounded::<Vec<u8>>(4);
                let (sink, _r) = async_channel::bounded::<ponte_wa_adapter::VideoUnit>(4);
                ponte_wa_adapter::VideoIo {
                    source,
                    sink,
                    keyframe_needed: Arc::new(std::sync::atomic::AtomicBool::new(false)),
                }
            });
            ponte_wa_adapter::CallIo {
                mic,
                speaker,
                video,
            }
        };
        // 1:1 não tem reações nem mão.
        let one = e
            .place_call("5500900000003@s.whatsapp.net", io(false))
            .await
            .unwrap();
        assert!(e.call_reaction(&one, "👍").await.is_err());
        assert!(e.raise_hand(&one, true).await.is_err());
        e.end_call(&one).await.unwrap();

        // Grupo com vídeo: o vídeo do outro lado liga; reação, mão e tela.
        let g = e
            .place_group_call("120363000000000024@g.us", io(true))
            .await
            .unwrap();
        let ev = wait_for(&e, &mut rx, Duration::from_secs(2), |ev| {
            matches!(ev, DomainEvent::CallVideo { .. })
        })
        .await;
        assert!(matches!(
            ev,
            Some(DomainEvent::CallVideo {
                peer_video: true,
                ..
            })
        ));
        assert!(e.call_reaction(&g, "x".repeat(9).as_str()).await.is_err());
        e.call_reaction(&g, "👍").await.unwrap();
        let ev = wait_for(&e, &mut rx, Duration::from_secs(2), |ev| {
            matches!(ev, DomainEvent::CallReaction { .. })
        })
        .await;
        assert!(
            matches!(ev, Some(DomainEvent::CallReaction { emoji: Some(ref x), .. }) if x == "👍")
        );
        e.raise_hand(&g, true).await.unwrap();
        let ev = wait_for(&e, &mut rx, Duration::from_secs(2), |ev| {
            matches!(ev, DomainEvent::CallHand { .. })
        })
        .await;
        assert!(matches!(
            ev,
            Some(DomainEvent::CallHand { raised: true, .. })
        ));
        e.share_screen(&g, true).await.unwrap();
        // Chamar mais alguém: aparece tocando; tocar de novo só para quem já está na lista.
        let new = "5500900000077@s.whatsapp.net";
        assert!(e.invite_to_call(&g, new, true).await.is_err());
        e.invite_to_call(&g, new, false).await.unwrap();
        let ev = wait_for(&e, &mut rx, Duration::from_secs(2), |ev| {
            matches!(ev, DomainEvent::CallParticipants { .. })
        })
        .await;
        let Some(DomainEvent::CallParticipants { participants, .. }) = ev else {
            panic!("participantes");
        };
        assert!(
            participants
                .iter()
                .any(|(j, s)| j.expose() == new && s == "ringing")
        );
        assert!(
            e.invite_to_call(&g, new, false).await.is_err(),
            "já chamada"
        );
        e.invite_to_call(&g, new, true).await.unwrap();
        e.end_call(&g).await.unwrap();
        assert!(e.share_screen(&g, false).await.is_err(), "acabou");

        // Link próprio: administra e aprova quem espera.
        let url = e.create_call_link(false).await.unwrap();
        assert!(url.starts_with("https://call.whatsapp.com/voice/"));
        let info = e.preview_call_link(&url).await.unwrap();
        assert!(info.is_admin && !info.video);
        assert!(e.preview_call_link("https://evil.example/x").await.is_err());
        let id = e.join_call_link(&url, io(false)).await.unwrap();
        let ev = wait_for(&e, &mut rx, Duration::from_secs(2), |ev| {
            matches!(ev, DomainEvent::CallWaitingRoom { .. })
        })
        .await;
        let Some(DomainEvent::CallWaitingRoom { admin, waiting, .. }) = ev else {
            panic!("sala de espera");
        };
        assert!(admin);
        assert_eq!(waiting.len(), 1);
        e.answer_waiting(&id, waiting[0].expose(), true)
            .await
            .unwrap();
        let ev = wait_for(&e, &mut rx, Duration::from_secs(2), |ev| {
            matches!(ev, DomainEvent::CallParticipants { .. })
        })
        .await;
        let Some(DomainEvent::CallParticipants { participants, .. }) = ev else {
            panic!("participantes");
        };
        assert!(participants.iter().any(|(j, _)| j == &waiting[0]));
        e.set_call_approval(&id, false).await.unwrap();
        e.end_call(&id).await.unwrap();

        // Link de vídeo de outra pessoa: precisa da câmera.
        let other = "https://call.whatsapp.com/video/OUTRO1";
        let info = e.preview_call_link(other).await.unwrap();
        assert!(info.video && info.waiting_room && !info.is_admin);
        assert!(e.join_call_link(other, io(false)).await.is_err());
        let id = e.join_call_link(other, io(true)).await.unwrap();
        e.end_call(&id).await.unwrap();
        e.stop().await.unwrap();
    }

    #[tokio::test]
    async fn privacy_blocking_and_account_settings() {
        use ponte_wa_adapter::{PrivacyChoice as C, PrivacyKey as K};
        let e = SimulatedEngine::new(scripts::linked());
        let mut rx = e.subscribe();
        assert!(e.privacy().await.is_err(), "sem conexão");
        e.start().await.unwrap();
        wait_for(&e, &mut rx, Duration::from_secs(5), |ev| {
            *ev == DomainEvent::ConnectionChanged(ConnectionState::Connected)
        })
        .await
        .expect("conectado");
        assert_eq!(e.privacy().await.unwrap().len(), K::ALL.len());
        e.set_privacy(K::LastSeen, C::Nobody).await.unwrap();
        assert!(e.set_privacy(K::Online, C::Nobody).await.is_err());
        assert!(
            e.set_privacy(K::Photo, C::ContactsExcept).await.is_err(),
            "exceções só no celular"
        );
        assert!(
            e.privacy()
                .await
                .unwrap()
                .contains(&(K::LastSeen, C::Nobody))
        );

        let j = "5500900000005@s.whatsapp.net";
        e.set_blocked(j, true).await.unwrap();
        assert!(e.set_blocked("1-2@g.us", true).await.is_err());
        assert_eq!(e.blocked().await.unwrap(), vec![j.to_owned()]);
        e.set_blocked(j, false).await.unwrap();
        assert!(e.blocked().await.unwrap().is_empty());

        assert!(e.set_default_timer(3600).await.is_err());
        e.set_default_timer(604_800).await.unwrap();
        let ev = wait_for(&e, &mut rx, Duration::from_secs(2), |ev| {
            matches!(ev, DomainEvent::AccountSetting { .. })
        })
        .await;
        assert!(
            matches!(ev, Some(DomainEvent::AccountSetting { ref key, ref value }) if key == "default_timer" && value == "604800")
        );
        e.set_link_previews_off(true).await.unwrap();

        // Perfil: limites do app oficial; recado vazio apaga.
        assert!(e.set_profile_name("  ").await.is_err());
        assert!(e.set_profile_name(&"n".repeat(26)).await.is_err());
        e.set_profile_name(" Bia ").await.unwrap();
        e.set_about("Disponível").await.unwrap();
        assert!(e.set_about(&"a".repeat(140)).await.is_err());
        let p = e.own_profile().await.unwrap();
        assert_eq!(
            (p.name.as_str(), p.about.as_deref()),
            ("Bia", Some("Disponível"))
        );
        e.set_about("").await.unwrap();
        assert_eq!(e.own_profile().await.unwrap().about, None);
        assert!(
            e.set_profile_photo(Some(vec![1, 2, 3, 4])).await.is_err(),
            "não é JPEG"
        );
        e.set_profile_photo(Some(vec![0xFF, 0xD8, 0xFF, 0xE0, 0]))
            .await
            .unwrap();
        e.set_profile_photo(None).await.unwrap();
        e.stop().await.unwrap();
    }

    #[tokio::test]
    async fn soak_delivers_messages_and_reconnects() {
        let sink = Arc::new(MemSink(Mutex::new(vec![])));
        let e = SimulatedEngine::new(scripts::soak(5)).with_sink(sink.clone());
        let mut rx = e.subscribe();
        e.start().await.unwrap();
        let mut news = 0;
        let mut drops = 0;
        // Folga para a máquina carregada (o build de release roda junto no pipeline): o laço sai assim que
        // chegam as 210 mensagens e a queda, então o prazo só pesa quando algo está errado.
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        while (news < 210 || drops == 0) && tokio::time::Instant::now() < deadline {
            match tokio::time::timeout(Duration::from_secs(1), rx.recv()).await {
                Ok(Ok(DomainEvent::NewMessages(_))) => news += 1,
                Ok(Ok(DomainEvent::ConnectionChanged(ConnectionState::Disconnected {
                    ..
                }))) => drops += 1,
                _ => {}
            }
        }
        e.stop().await.unwrap();
        assert!(news >= 210, "mensagens: {news}");
        assert!(drops >= 1, "quedas: {drops}");
        // Sem duplicar: cada mensagem com id próprio.
        let ids: Vec<String> = sink
            .0
            .lock()
            .unwrap()
            .iter()
            .filter_map(|f| match f {
                SyncFact::Message(m) if m.id.starts_with("SIMSOAK") => Some(m.id.clone()),
                _ => None,
            })
            .collect();
        let mut uniq = ids.clone();
        uniq.sort();
        uniq.dedup();
        assert_eq!(uniq.len(), ids.len());
    }

    #[tokio::test]
    async fn passes_logout_contract() {
        logout_contract(&SimulatedEngine::new(scripts::linked())).await;
    }

    #[tokio::test]
    async fn pairing_script_reaches_connected() {
        let e = SimulatedEngine::new(scripts::pairing_then_connected());
        let mut rx = e.subscribe();
        e.start().await.unwrap();
        let qr = wait_for(&e, &mut rx, Duration::from_secs(5), |ev| {
            matches!(ev, DomainEvent::PairingQr { .. })
        })
        .await;
        assert!(qr.is_some());
        let ok = wait_for(&e, &mut rx, Duration::from_secs(5), |ev| {
            *ev == DomainEvent::ConnectionChanged(ConnectionState::Connected)
        })
        .await;
        assert!(ok.is_some());
        assert_eq!(e.state(), ConnectionState::Connected);
        e.stop().await.unwrap();
    }

    #[tokio::test]
    async fn flaky_script_reconnects() {
        let e = SimulatedEngine::new(scripts::flaky_network());
        let mut rx = e.subscribe();
        e.start().await.unwrap();
        let mut seen = vec![];
        while let Some(DomainEvent::ConnectionChanged(s)) =
            wait_for(&e, &mut rx, Duration::from_secs(3), |ev| {
                matches!(ev, DomainEvent::ConnectionChanged(_))
            })
            .await
        {
            seen.push(s);
            if seen.len() == 5 {
                break;
            }
        }
        assert_eq!(seen.last(), Some(&ConnectionState::Connected), "{seen:?}");
        assert!(
            seen.iter()
                .any(|s| matches!(s, ConnectionState::Disconnected { .. })),
            "{seen:?}"
        );
        e.stop().await.unwrap();
    }
}
