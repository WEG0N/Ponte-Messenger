//! Conversão de mensagens, histórico e app-state do whatsapp-rust para [`SyncFact`]s (camada anti-corrupção).
//! Funções puras: testáveis com protos montados à mão, sem rede.

use std::collections::{HashMap, HashSet};

use ponte_core_domain::chat::{
    MediaRef, Mention, MessageKind, MessageRecord, MessageStatus, Mute, Quote, SyncFact,
};
use ponte_core_domain::group::{SystemEvent, SystemOp};
use wacore::proto_helpers::MessageExt;
use waproto::whatsapp as wa;
use whatsapp_rust::prelude::{Event, InboundMessage};

/// "5511…:12@s.whatsapp.net" → "5511…@s.whatsapp.net" (sem o número do dispositivo).
pub(crate) fn strip_device(jid: &str) -> String {
    match jid.split_once('@') {
        Some((user, server)) => format!("{}@{server}", user.split(':').next().unwrap_or(user)),
        None => jid.to_owned(),
    }
}

/// Tipo e texto de uma mensagem. `None` para mensagens de controle (reações, revogações, edições, chaves…),
/// tratadas em fases próprias. Conteúdo de visualização única nunca é guardado (C16).
pub(crate) fn classify(msg: &wa::Message) -> Option<(MessageKind, Option<String>)> {
    let view_once = msg.is_view_once();
    let b = msg.get_base_message();
    let text = |s: Option<&str>| {
        if view_once {
            None
        } else {
            s.filter(|t| !t.trim().is_empty()).map(str::to_owned)
        }
    };
    if b.protocol_message.is_set() || b.reaction_message.is_set() {
        return None;
    }
    if let Some(t) = b.text_content() {
        return Some((MessageKind::Text, text(Some(t))));
    }
    let caption = b.get_caption();
    let r = if b.image_message.is_set() {
        (MessageKind::Image, text(caption))
    } else if b.ptv_message.is_set() {
        (MessageKind::Video, None)
    } else if b.video_message.is_set() {
        (MessageKind::Video, text(caption))
    } else if let Some(a) = b.audio_message.as_option() {
        (
            if a.ptt == Some(true) {
                MessageKind::VoiceNote
            } else {
                MessageKind::Audio
            },
            None,
        )
    } else if b.document_message.is_set() || b.document_with_caption_message.is_set() {
        (MessageKind::Document, text(caption))
    } else if b.sticker_message.is_set() {
        (MessageKind::Sticker, None)
    } else if b.location_message.is_set() || b.live_location_message.is_set() {
        (MessageKind::Location, None)
    } else if b.contact_message.is_set() || b.contacts_array_message.is_set() {
        (MessageKind::Contact, None)
    } else {
        // Evento (C18), enquete, ou um tipo que esta versão ainda não classifica (sem fato).
        if let Some(e) = b.event_message.as_option() {
            return Some((MessageKind::Event, text(e.name.as_deref())));
        }
        // Mensagens de empresas (C26): botões, listas, modelos e respostas viram texto com as opções embaixo
        // (os botões ainda não são clicáveis aqui).
        if let Some(t) = business_text(b) {
            return Some((MessageKind::Text, text(Some(&t))));
        }
        let p = b
            .poll_creation_message
            .as_option()
            .or(b.poll_creation_message_v3.as_option())?;
        (MessageKind::Poll, text(p.name.as_deref()))
    };
    Some(r)
}

/// Texto de uma mensagem de empresa (C26): o conteúdo e as opções, uma por linha ("• Opção").
fn business_text(b: &wa::Message) -> Option<String> {
    let join = |head: Vec<Option<&str>>, opts: Vec<String>| -> Option<String> {
        let mut out: Vec<String> = head
            .into_iter()
            .flatten()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        out.extend(
            opts.into_iter()
                .filter(|o| !o.trim().is_empty())
                .map(|o| format!("• {}", o.trim())),
        );
        (!out.is_empty()).then(|| {
            out.join(
                "
",
            )
        })
    };
    // As opções tocáveis vão no cartão (`choice_card`); no texto, só quando não há mais nada para mostrar.
    if let Some(m) = b.buttons_message.as_option() {
        let opts = m
            .buttons
            .iter()
            .filter_map(|x| x.button_text.as_option()?.display_text.clone())
            .collect();
        return join(
            vec![m.content_text.as_deref(), m.footer_text.as_deref()],
            vec![],
        )
        .or_else(|| join(vec![], opts));
    }
    if let Some(m) = b.list_message.as_option() {
        let opts = m
            .sections
            .iter()
            .flat_map(|sec| sec.rows.iter().filter_map(|r| r.title.clone()))
            .collect();
        return join(
            vec![
                m.title.as_deref(),
                m.description.as_deref(),
                m.footer_text.as_deref(),
            ],
            vec![],
        )
        .or_else(|| join(vec![], opts));
    }
    if let Some(m) = b.template_message.as_option()
        && let Some(h) = m.hydrated_template.as_option()
    {
        return join(
            vec![
                h.hydrated_content_text.as_deref(),
                h.hydrated_footer_text.as_deref(),
            ],
            vec![],
        );
    }
    if let Some(m) = b.interactive_message.as_option() {
        return join(
            vec![
                m.body.as_option().and_then(|x| x.text.as_deref()),
                m.footer.as_option().and_then(|x| x.text.as_deref()),
            ],
            vec![],
        );
    }
    if let Some(m) = b.list_response_message.as_option() {
        return join(vec![m.title.as_deref()], vec![]);
    }
    if let Some(m) = b.template_button_reply_message.as_option() {
        return join(vec![m.selected_display_text.as_deref()], vec![]);
    }
    if let Some(m) = b.buttons_response_message.as_option() {
        use wa::message::buttons_response_message::Response;
        let t = match &m.response {
            Some(Response::SelectedDisplayText(t)) => Some(t.as_str()),
            _ => None,
        };
        return join(vec![t], vec![]);
    }
    None
}

/// Opções tocáveis de uma mensagem de empresa (C26): botões, itens de lista ou respostas rápidas e links de um
/// modelo.
fn choice_card(b: &wa::Message) -> Option<ponte_core_domain::card::ChoiceCard> {
    use ponte_core_domain::card::{self, ChoiceCard, ChoiceOption, ChoiceStyle, MAX_CHOICES};
    let clean = |s: Option<&str>| {
        s.map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| s.chars().take(100).collect::<String>())
    };
    let (style, options, button): (ChoiceStyle, Vec<ChoiceOption>, Option<String>) =
        if let Some(m) = b.buttons_message.as_option() {
            let o = m
                .buttons
                .iter()
                .filter_map(|x| {
                    Some(ChoiceOption {
                        id: x.button_id.clone().unwrap_or_default(),
                        text: clean(x.button_text.as_option()?.display_text.as_deref())?,
                        url: None,
                    })
                })
                .collect();
            (ChoiceStyle::Buttons, o, None)
        } else if let Some(m) = b.list_message.as_option() {
            let o = m
                .sections
                .iter()
                .flat_map(|s| s.rows.iter())
                .filter_map(|r| {
                    Some(ChoiceOption {
                        id: r.row_id.clone().unwrap_or_default(),
                        text: clean(r.title.as_deref())?,
                        url: None,
                    })
                })
                .collect();
            (ChoiceStyle::List, o, clean(m.button_text.as_deref()))
        } else {
            use wa::hydrated_template_button::HydratedButton as H;
            let h = b
                .template_message
                .as_option()?
                .hydrated_template
                .as_option()?;
            let o = h
                .hydrated_buttons
                .iter()
                .filter_map(|x| match x.hydrated_button.as_ref()? {
                    H::QuickReplyButton(q) => Some(ChoiceOption {
                        id: q.id.clone().unwrap_or_default(),
                        text: clean(q.display_text.as_deref())?,
                        url: None,
                    }),
                    H::UrlButton(u) => Some(ChoiceOption {
                        id: String::new(),
                        text: clean(u.display_text.as_deref())?,
                        url: Some(card::web_url(u.url.as_deref()?)?),
                    }),
                    _ => None,
                })
                .collect();
            (ChoiceStyle::Template, o, None)
        };
    let options: Vec<ChoiceOption> = options.into_iter().take(MAX_CHOICES).collect();
    (!options.is_empty()).then_some(ChoiceCard {
        style,
        options,
        button,
    })
}

/// Evento (C18): o convite e o segredo que decifra as respostas (em `message_context_info`). `creator` = quem
/// criou ("me" para esta conta). `at_ms`: quando esta versão foi vista.
pub(crate) fn event_fact(
    msg: &wa::Message,
    chat: &str,
    id: &str,
    creator: &str,
    at_ms: i64,
) -> Option<SyncFact> {
    let b = msg.get_base_message();
    let e = b.event_message.as_option()?;
    let secret = msg
        .message_context_info
        .as_option()
        .and_then(|c| c.message_secret.clone())
        .or_else(|| {
            b.message_context_info
                .as_option()
                .and_then(|c| c.message_secret.clone())
        })
        .unwrap_or_default();
    let loc = e.location.as_option().and_then(|l| {
        l.name
            .clone()
            .or_else(|| l.address.clone())
            .filter(|s| !s.trim().is_empty())
    });
    Some(SyncFact::Event(ponte_core_domain::chat::EventRecord {
        chat: chat.to_owned(),
        id: id.to_owned(),
        creator: creator.to_owned(),
        name: e.name.clone().unwrap_or_default(),
        description: e.description.clone().filter(|d| !d.trim().is_empty()),
        start_ms: e.start_time.unwrap_or(0).saturating_mul(1000),
        end_ms: e
            .end_time
            .filter(|t| *t > 0)
            .map(|t| t.saturating_mul(1000)),
        location: loc,
        join_link: e.join_link.clone().filter(|l| !l.trim().is_empty()),
        canceled: e.is_canceled.unwrap_or(false),
        secret,
        at_ms,
    }))
}

/// Enquete (C17): pergunta, opções, quantas se pode marcar e o segredo que decifra os votos (vem em
/// `message_context_info`). `creator` = quem criou ("me" para esta conta).
pub(crate) fn poll_fact(
    msg: &wa::Message,
    chat: &str,
    id: &str,
    creator: &str,
) -> Option<SyncFact> {
    let b = msg.get_base_message();
    let p = b
        .poll_creation_message
        .as_option()
        .or(b.poll_creation_message_v3.as_option())?;
    let options: Vec<String> = p
        .options
        .iter()
        .filter_map(|o| o.option_name.clone())
        .filter(|o| !o.trim().is_empty())
        .collect();
    if options.is_empty() {
        return None;
    }
    let secret = msg
        .message_context_info
        .as_option()
        .and_then(|c| c.message_secret.clone())
        .or_else(|| {
            b.message_context_info
                .as_option()
                .and_then(|c| c.message_secret.clone())
        })
        .unwrap_or_default();
    Some(SyncFact::Poll {
        chat: chat.to_owned(),
        id: id.to_owned(),
        creator: creator.to_owned(),
        question: p.name.clone().unwrap_or_default(),
        options,
        selectable: p.selectable_options_count.unwrap_or(1),
        secret,
    })
}

/// Mensagens temporárias ligadas ou desligadas na conversa (C15, aviso `EPHEMERAL_SETTING`): o temporizador e a
/// linha "Ana ativou as mensagens temporárias".
pub(crate) fn timer_facts(
    msg: &wa::Message,
    chat: &str,
    id: &str,
    actor: &str,
    ts_ms: i64,
) -> Option<Vec<SyncFact>> {
    use wa::message::protocol_message::Type;
    let p = msg.get_base_message().protocol_message.as_option()?;
    if p.r#type? != Type::EPHEMERAL_SETTING {
        return None;
    }
    let secs = p.ephemeral_expiration.unwrap_or(0);
    let at_ms = p
        .ephemeral_setting_timestamp
        .filter(|t| *t > 0)
        .map_or(ts_ms, |t| t.saturating_mul(1000));
    Some(timer_line(chat, id, actor, secs, at_ms))
}

/// O temporizador novo e a linha de sistema que o anuncia.
pub(crate) fn timer_line(
    chat: &str,
    id: &str,
    actor: &str,
    secs: u32,
    at_ms: i64,
) -> Vec<SyncFact> {
    let ev = SystemEvent {
        op: SystemOp::Timer,
        actor: Some(actor.to_owned()),
        targets: vec![],
        value: Some(secs.to_string()),
    };
    vec![
        SyncFact::ChatTimer {
            chat: chat.to_owned(),
            secs,
            at_ms,
        },
        SyncFact::Message(MessageRecord {
            quoted: None,
            chat: chat.to_owned(),
            id: id.to_owned(),
            from_me: false,
            sender: Some(actor.to_owned()),
            ts_ms: at_ms,
            kind: MessageKind::System,
            text: Some(ev.encode()),
        }),
    ]
}

/// Prazo da mensagem temporária (C15), em segundos, se houver.
pub(crate) fn expiring_fact(msg: &wa::Message, chat: &str, id: &str) -> Option<SyncFact> {
    let secs = msg
        .get_base_message()
        .get_ephemeral_expiration()
        .filter(|s| *s > 0)?;
    Some(SyncFact::Expiring {
        chat: chat.to_owned(),
        id: id.to_owned(),
        secs,
    })
}

/// A mensagem faz parte de um álbum (D02): o app oficial embrulha cada foto ou vídeo do álbum e aponta para a
/// mensagem "pai" na associação. `msg` é a mensagem como veio (antes de desembrulhar).
pub(crate) fn album_fact(msg: &wa::Message, chat: &str, id: &str) -> Option<SyncFact> {
    use wa::message_association::AssociationType;
    let a = msg
        .message_context_info
        .as_option()?
        .message_association
        .as_option()?;
    if a.association_type != Some(AssociationType::MEDIA_ALBUM) {
        return None;
    }
    let album = a.parent_message_key.as_option()?.id.clone()?;
    Some(SyncFact::AlbumItem {
        chat: chat.to_owned(),
        id: id.to_owned(),
        album,
    })
}

/// A mensagem é uma vídeo-mensagem circular (D09).
pub(crate) fn round_fact(msg: &wa::Message, chat: &str, id: &str) -> Option<SyncFact> {
    (!msg.is_view_once() && msg.get_base_message().ptv_message.is_set()).then(|| {
        SyncFact::RoundVideo {
            chat: chat.to_owned(),
            id: id.to_owned(),
        }
    })
}

/// O vídeo da mensagem é um GIF (D04): o app oficial manda GIF como vídeo com `gif_playback`.
pub(crate) fn gif_fact(msg: &wa::Message, chat: &str, id: &str) -> Option<SyncFact> {
    if msg.is_view_once() {
        return None;
    }
    let v = msg.get_base_message().video_message.as_option()?;
    (v.gif_playback == Some(true)).then(|| SyncFact::Gif {
        chat: chat.to_owned(),
        id: id.to_owned(),
    })
}

/// Cartão da mensagem (C24, C25): contato(s) compartilhado(s) ou localização (fixa ou em tempo real).
pub(crate) fn card_fact(msg: &wa::Message, chat: &str, id: &str) -> Option<SyncFact> {
    use ponte_core_domain::card::{self, Card, LocationCard};
    if msg.is_view_once() {
        return None;
    }
    let b = msg.get_base_message();
    let card = if let Some(c) = b.contact_message.as_option() {
        Card::Contacts {
            contacts: vec![card::parse_vcard(
                c.vcard.as_deref().unwrap_or(""),
                c.display_name.as_deref(),
            )],
        }
    } else if let Some(a) = b.contacts_array_message.as_option() {
        let contacts: Vec<_> = a
            .contacts
            .iter()
            .take(card::MAX_CONTACTS)
            .map(|c| card::parse_vcard(c.vcard.as_deref().unwrap_or(""), c.display_name.as_deref()))
            .collect();
        if contacts.is_empty() {
            return None;
        }
        Card::Contacts { contacts }
    } else if let Some(l) = b.location_message.as_option() {
        let (lat_e6, lng_e6) = card::degrees_e6(l.degrees_latitude?, l.degrees_longitude?)?;
        Card::Location(LocationCard {
            lat_e6,
            lng_e6,
            name: l.name.clone().filter(|s| !s.trim().is_empty()),
            address: l.address.clone().filter(|s| !s.trim().is_empty()),
            live: l.is_live == Some(true),
        })
    } else if let Some(c) = choice_card(b) {
        Card::Choices(c)
    } else if let Some(x) = b
        .extended_text_message
        .as_option()
        .filter(|x| x.title.as_deref().is_some_and(|t| !t.trim().is_empty()))
    {
        use base64::Engine as _;
        let url = x
            .matched_text
            .as_deref()
            .and_then(card::web_url)
            .or_else(|| x.text.as_deref().and_then(first_url))?;
        Card::Link(card::LinkCard {
            url,
            title: x
                .title
                .clone()
                .unwrap_or_default()
                .chars()
                .take(200)
                .collect(),
            description: x
                .description
                .clone()
                .filter(|d| !d.trim().is_empty())
                .map(|d| d.chars().take(300).collect()),
            thumb: x
                .jpeg_thumbnail
                .as_deref()
                .filter(|t| !t.is_empty() && t.len() <= card::MAX_LINK_THUMB)
                .map(|t| {
                    format!(
                        "data:image/jpeg;base64,{}",
                        base64::engine::general_purpose::STANDARD.encode(t)
                    )
                }),
        })
    } else {
        let l = b.live_location_message.as_option()?;
        let (lat_e6, lng_e6) = card::degrees_e6(l.degrees_latitude?, l.degrees_longitude?)?;
        Card::Location(LocationCard {
            lat_e6,
            lng_e6,
            name: l.caption.clone().filter(|s| !s.trim().is_empty()),
            address: None,
            live: true,
        })
    };
    Some(SyncFact::Card {
        chat: chat.to_owned(),
        id: id.to_owned(),
        card,
    })
}

/// Primeiro endereço web do texto (para a prévia quando o link não veio marcado).
fn first_url(text: &str) -> Option<String> {
    text.split_whitespace()
        .find(|w| w.starts_with("https://") || w.starts_with("http://"))
        .and_then(ponte_core_domain::card::web_url)
}

/// O que o histórico traz junto da mensagem: reações, favorita e fixação.
///
/// A favorita entra com carimbo 1, para nunca passar por cima de uma ação mais nova vinda do app-state.
pub(crate) fn history_extras(w: &wa::WebMessageInfo, m: &MessageRecord) -> Vec<SyncFact> {
    let mut out = Vec::new();
    for r in w.reactions.iter().take(100) {
        let Some(k) = r.key.as_option() else {
            continue;
        };
        let reactor = if k.from_me == Some(true) {
            "me".to_owned()
        } else if let Some(p) = k.participant.as_deref() {
            strip_device(p)
        } else if !m.chat.ends_with("@g.us") {
            m.chat.clone()
        } else {
            continue;
        };
        out.push(SyncFact::Reaction {
            chat: m.chat.clone(),
            target_id: m.id.clone(),
            reactor,
            emoji: r.text.clone().filter(|t| !t.is_empty()),
            at_ms: r.sender_timestamp_ms.unwrap_or(m.ts_ms),
        });
    }
    if w.starred == Some(true) {
        out.push(SyncFact::Starred {
            chat: m.chat.clone(),
            id: m.id.clone(),
            starred: true,
            at_ms: 1,
        });
    }
    if let Some(p) = w.pin_in_chat.as_option()
        && p.r#type == Some(wa::pin_in_chat::Type::PIN_FOR_ALL)
    {
        let at_ms = p
            .sender_timestamp_ms
            .or(p.server_timestamp_ms)
            .unwrap_or(m.ts_ms);
        let secs = p
            .message_add_on_context_info
            .as_option()
            .and_then(|c| c.message_add_on_duration_in_secs)
            .unwrap_or(604_800);
        out.push(SyncFact::MessagePin {
            chat: m.chat.clone(),
            id: m.id.clone(),
            until_ms: at_ms.saturating_add(i64::from(secs) * 1000),
            at_ms,
        });
    }
    out
}

/// Apagar para todos a mensagem de outra pessoa num grupo só pode ser de um admin (C08): quem apagou não é o autor.
pub(crate) fn admin_revoke(
    msg: &wa::Message,
    chat: &str,
    sender: &str,
    from_me: bool,
) -> Option<SyncFact> {
    use wa::message::protocol_message::Type;
    if !chat.ends_with("@g.us") {
        return None;
    }
    let p = msg.get_base_message().protocol_message.as_option()?;
    if p.r#type? != Type::REVOKE {
        return None;
    }
    let key = p.key.as_option()?;
    let id = key.id.clone()?;
    // A apagada é desta conta (from_me na chave) ou de outra pessoa (participant): só conta se não for de quem apagou.
    let author_is_revoker = if from_me {
        key.from_me == Some(true)
    } else {
        key.participant.as_deref().map(strip_device).as_deref() == Some(sender)
    };
    if author_is_revoker || (key.from_me != Some(true) && key.participant.is_none()) {
        return None;
    }
    Some(SyncFact::RevokedByAdmin {
        chat: chat.to_owned(),
        id,
        admin: if from_me {
            "me".to_owned()
        } else {
            sender.to_owned()
        },
    })
}

/// Opções escolhidas num voto decifrado: os hashes (SHA-256 do nome) que batem com as opções da enquete.
pub(crate) fn chosen_options(options: &[String], hashes: &[Vec<u8>]) -> Vec<String> {
    options
        .iter()
        .filter(|o| {
            let h = wacore::poll::compute_option_hash(o);
            hashes.iter().any(|x| x.as_slice() == h.as_slice())
        })
        .cloned()
        .collect()
}

/// Mensagem que não deu para decifrar (C20): a biblioteca já pede o reenvio ao remetente; aqui ela vira
/// "Aguardando esta mensagem" até a de verdade chegar com o mesmo id e tomar o lugar. Status e conversas de
/// sistema ficam de fora (não há onde mostrar o aviso).
pub(crate) fn undecryptable_facts(
    u: &whatsapp_rust::types::events::UndecryptableMessage,
) -> Vec<SyncFact> {
    let info = &u.info;
    pending_record(
        &strip_device(&info.source.chat.to_string()),
        &strip_device(&info.source.sender.to_string()),
        info.source.is_group,
        info.source.is_from_me,
        info.id.as_str(),
        info.timestamp.as_millis(),
    )
    .map(SyncFact::Message)
    .into_iter()
    .collect()
}

/// O registro "aguardando" (C20), separado do tipo da biblioteca para dar para testar.
pub(crate) fn pending_record(
    chat: &str,
    sender: &str,
    group: bool,
    from_me: bool,
    id: &str,
    ts_ms: i64,
) -> Option<MessageRecord> {
    if chat == STATUS_CHAT
        || id.is_empty()
        || !(chat.ends_with("@s.whatsapp.net") || chat.ends_with("@lid") || chat.ends_with("@g.us"))
    {
        return None;
    }
    Some(MessageRecord {
        chat: chat.to_owned(),
        id: id.to_owned(),
        sender: (group && !from_me).then(|| sender.to_owned()),
        from_me,
        ts_ms,
        kind: MessageKind::Pending,
        text: None,
        quoted: None,
    })
}

/// Mensagem ao vivo (via gancho de durabilidade) → fatos: a mensagem e o nome do autor.
pub(crate) fn from_inbound(m: &InboundMessage, own: &[String]) -> Vec<SyncFact> {
    let info = &m.info;
    let chat = strip_device(&info.source.chat.to_string());
    let sender = strip_device(&info.source.sender.to_string());
    let ts_ms = info.timestamp.as_millis();
    let actor = if info.source.is_from_me {
        "me"
    } else {
        sender.as_str()
    };
    if let Some(fs) = timer_facts(&m.message, &chat, &info.id, actor, ts_ms) {
        return fs;
    }
    // Etiqueta de membro (F11): a pessoa mudou a própria etiqueta no grupo.
    if chat.ends_with("@g.us")
        && let Some(l) = m
            .message
            .get_base_message()
            .protocol_message
            .as_option()
            .and_then(|p| p.member_label.as_option())
    {
        return vec![SyncFact::MemberLabel {
            chat,
            member: actor.to_owned(),
            label: l.label.clone().unwrap_or_default(),
            at_ms: l.label_timestamp.map_or(ts_ms, |t| t.saturating_mul(1000)),
        }];
    }
    if let Some(f) = control_fact(&m.message, &chat, &sender, info.source.is_from_me, ts_ms) {
        let mut out = vec![f];
        if let Some(a) = admin_revoke(&m.message, &chat, &sender, info.source.is_from_me) {
            out.push(a);
        }
        return out;
    }
    let Some((kind, text)) = classify(&m.message) else {
        return vec![];
    };
    let quoted = quote_of(&m.message, &chat, own);
    let media = media_of(&m.message);
    let forwarded = m
        .message
        .context_info()
        .filter(|c| c.is_forwarded == Some(true))
        .map(|c| c.forwarding_score.unwrap_or(1).max(1));
    let mentions = mentions_of(&m.message);
    let is_status = chat == STATUS_CHAT;
    let mut out = vec![SyncFact::Message(MessageRecord {
        // Em grupos e status, o autor; em conversa direta, a própria conversa.
        sender: (info.source.is_group || (is_status && !info.source.is_from_me))
            .then(|| sender.clone()),
        id: info.id.to_string(),
        from_me: info.source.is_from_me,
        ts_ms,
        kind,
        text,
        chat: chat.clone(),
        quoted,
    })];
    if let Some(score) = forwarded {
        out.push(SyncFact::Forwarded {
            chat: chat.clone(),
            id: info.id.to_string(),
            score,
        });
    }
    if let Some(f) = card_fact(&m.message, &chat, &info.id) {
        out.push(f);
    }
    if let Some(f) = round_fact(&m.message, &chat, &info.id) {
        out.push(f);
    }
    if let Some(f) = gif_fact(&m.message, &chat, &info.id) {
        out.push(f);
    }
    if let Some(audio) = sticker_audio_of(&m.message) {
        out.push(SyncFact::Media {
            chat: chat.clone(),
            id: format!("{}{STICKER_AUDIO_SUFFIX}", info.id),
            media: audio,
        });
    }
    if let Some(f) = album_fact(&m.message, &chat, &info.id) {
        out.push(f);
    }
    if m.message.is_view_once() {
        out.push(SyncFact::ViewOnce {
            chat: chat.clone(),
            id: info.id.to_string(),
        });
    }
    if !mentions.is_empty() {
        out.push(SyncFact::Mentions {
            chat: chat.clone(),
            id: info.id.to_string(),
            mentions,
        });
    }
    if is_status && let Some(f) = status_style(&m.message, &info.id) {
        out.push(f);
    }
    let creator = if info.source.is_from_me {
        "me".to_owned()
    } else {
        sender.clone()
    };
    if let Some(f) = event_fact(&m.message, &chat, &info.id, &creator, ts_ms) {
        out.push(f);
    }
    if let Some(f) = poll_fact(&m.message, &chat, &info.id, &creator) {
        out.push(f);
    }
    let secs = m
        .ephemeral_expiration
        .filter(|s| *s > 0)
        .or_else(|| m.message.get_base_message().get_ephemeral_expiration());
    if let Some(secs) = secs.filter(|s| *s > 0) {
        out.push(SyncFact::Expiring {
            chat: chat.clone(),
            id: info.id.to_string(),
            secs,
        });
    }
    if let Some(media) = media {
        out.push(SyncFact::Media {
            chat: chat.clone(),
            id: info.id.to_string(),
            media,
        });
    }
    if info.source.is_from_me {
        // Enviada por outro aparelho desta conta: o servidor já a aceitou.
        out.push(SyncFact::Status {
            chat,
            id: info.id.to_string(),
            status: MessageStatus::Sent,
        });
    }
    if !info.source.is_from_me && !info.push_name.is_empty() {
        out.push(SyncFact::PushName {
            jid: sender,
            name: info.push_name.to_string(),
            at_ms: ts_ms,
        });
    }
    out
}

/// Sufixo do id da mídia de áudio de uma figurinha com som: fica na tabela de mídia como uma segunda mídia da
/// mesma mensagem, sem mudar o esquema.
pub const STICKER_AUDIO_SUFFIX: &str = "#audio";

/// O áudio embutido numa figurinha com som (`audioStickerMessage` → `stickerMessage.audioMessage`).
pub(crate) fn sticker_audio_of(msg: &wa::Message) -> Option<MediaRef> {
    use wa::message::sticker_message::Audio;
    let s = msg.get_base_message().sticker_message.as_option()?;
    let Audio::AudioMessage(a) = s.audio.as_ref()? else {
        return None;
    };
    Some(MediaRef {
        kind: MessageKind::Audio,
        direct_path: a.direct_path.clone().filter(|p| !p.is_empty())?,
        media_key: a.media_key.clone().unwrap_or_default(),
        file_enc_sha256: a.file_enc_sha256.clone().unwrap_or_default(),
        file_sha256: a.file_sha256.clone().unwrap_or_default(),
        file_length: a.file_length.unwrap_or(0),
        mimetype: a.mimetype.clone(),
        file_name: None,
        width: None,
        height: None,
        duration_secs: a.seconds,
        thumbnail: None,
        waveform: None,
        url: a.url.clone(),
        sidecar: None,
        key_timestamp: a.media_key_timestamp,
    })
}

/// Mídia da mensagem (imagem, vídeo, áudio, voz, documento, figurinha). Visualização única nunca é guardada (C16).
pub(crate) fn media_of(msg: &wa::Message) -> Option<MediaRef> {
    media_parts(msg).filter(|m| !m.media_key.is_empty() && !m.file_enc_sha256.is_empty())
}

/// Mídia de uma publicação de canal: vai sem cifra (sem chave), conferida pelo resumo do arquivo.
pub(crate) fn channel_media_of(msg: &wa::Message) -> Option<MediaRef> {
    media_parts(msg).filter(|m| m.media_key.is_empty() && !m.file_sha256.is_empty())
}

fn media_parts(msg: &wa::Message) -> Option<MediaRef> {
    if msg.is_view_once() {
        return None;
    }
    let b = msg.get_base_message();
    #[allow(clippy::too_many_arguments)]
    fn mk(
        kind: MessageKind,
        path: &Option<String>,
        key: &Option<Vec<u8>>,
        enc: &Option<Vec<u8>>,
        sha: &Option<Vec<u8>>,
        len: Option<u64>,
        mime: &Option<String>,
        name: Option<String>,
        dims: (Option<u32>, Option<u32>),
        dur: Option<u32>,
        thumb: &Option<Vec<u8>>,
        wave: Option<Vec<u8>>,
    ) -> Option<MediaRef> {
        Some(MediaRef {
            kind,
            direct_path: path.clone().filter(|p| !p.is_empty())?,
            media_key: key.clone().unwrap_or_default(),
            file_enc_sha256: enc.clone().unwrap_or_default(),
            file_sha256: sha.clone().unwrap_or_default(),
            file_length: len.unwrap_or(0),
            mimetype: mime.clone(),
            file_name: name,
            width: dims.0,
            height: dims.1,
            duration_secs: dur,
            thumbnail: thumb
                .clone()
                .filter(|t| !t.is_empty() && t.len() <= 64 * 1024),
            waveform: wave,
            url: None,
            sidecar: None,
            key_timestamp: None,
        })
    }
    if let Some(m) = b.image_message.as_option() {
        return mk(
            MessageKind::Image,
            &m.direct_path,
            &m.media_key,
            &m.file_enc_sha256,
            &m.file_sha256,
            m.file_length,
            &m.mimetype,
            None,
            (m.width, m.height),
            None,
            &m.jpeg_thumbnail,
            None,
        );
    }
    // Vídeo-mensagem circular (D09): é um vídeo comum, só mostrado em círculo.
    if let Some(m) = b
        .video_message
        .as_option()
        .or_else(|| b.ptv_message.as_option())
    {
        return mk(
            MessageKind::Video,
            &m.direct_path,
            &m.media_key,
            &m.file_enc_sha256,
            &m.file_sha256,
            m.file_length,
            &m.mimetype,
            None,
            (m.width, m.height),
            m.seconds,
            &m.jpeg_thumbnail,
            None,
        );
    }
    if let Some(m) = b.audio_message.as_option() {
        let kind = if m.ptt == Some(true) {
            MessageKind::VoiceNote
        } else {
            MessageKind::Audio
        };
        return mk(
            kind,
            &m.direct_path,
            &m.media_key,
            &m.file_enc_sha256,
            &m.file_sha256,
            m.file_length,
            &m.mimetype,
            None,
            (None, None),
            m.seconds,
            &None,
            m.waveform.clone(),
        );
    }
    if let Some(m) = b.sticker_message.as_option() {
        return mk(
            MessageKind::Sticker,
            &m.direct_path,
            &m.media_key,
            &m.file_enc_sha256,
            &m.file_sha256,
            m.file_length,
            &m.mimetype,
            None,
            (m.width, m.height),
            None,
            &None,
            None,
        );
    }
    let doc = b.document_message.as_option().or_else(|| {
        b.document_with_caption_message
            .as_option()
            .and_then(|f| f.message.as_option())
            .and_then(|m| m.document_message.as_option())
    });
    if let Some(m) = doc {
        return mk(
            MessageKind::Document,
            &m.direct_path,
            &m.media_key,
            &m.file_enc_sha256,
            &m.file_sha256,
            m.file_length,
            &m.mimetype,
            m.file_name.clone(),
            (None, None),
            None,
            &m.jpeg_thumbnail,
            None,
        );
    }
    None
}

/// Reação, edição ou apagar-para-todos que chega como mensagem de controle.
fn control_fact(
    msg: &wa::Message,
    chat: &str,
    sender: &str,
    from_me: bool,
    ts_ms: i64,
) -> Option<SyncFact> {
    use wa::message::protocol_message::Type;
    let b = msg.get_base_message();
    if let Some(p) = b.pin_in_chat_message.as_option() {
        use wa::message::pin_in_chat_message::Type as P;
        let id = p.key.as_option()?.id.clone()?;
        let at_ms = p.sender_timestamp_ms.unwrap_or(ts_ms);
        let secs = msg
            .message_context_info
            .as_option()
            .and_then(|c| c.message_add_on_duration_in_secs)
            .unwrap_or(604_800);
        return Some(SyncFact::MessagePin {
            chat: chat.to_owned(),
            id,
            until_ms: match p.r#type? {
                P::PIN_FOR_ALL => at_ms.saturating_add(i64::from(secs) * 1000),
                P::UNPIN_FOR_ALL => 0,
                _ => return None,
            },
            at_ms,
        });
    }
    if let Some(r) = b.reaction_message.as_option() {
        let target = r.key.as_option()?.id.clone()?;
        return Some(SyncFact::Reaction {
            chat: chat.to_owned(),
            target_id: target,
            reactor: if from_me {
                "me".into()
            } else {
                sender.to_owned()
            },
            emoji: r.text.clone().filter(|t| !t.is_empty()),
            at_ms: r.sender_timestamp_ms.unwrap_or(ts_ms),
        });
    }
    let p = b.protocol_message.as_option()?;
    let id = p.key.as_option()?.id.clone()?;
    match p.r#type? {
        Type::REVOKE => Some(SyncFact::Revoked {
            chat: chat.to_owned(),
            id,
            at_ms: ts_ms,
        }),
        Type::MESSAGE_EDIT => {
            let text = p
                .edited_message
                .as_option()
                .and_then(classify)
                .and_then(|(_, t)| t)?;
            Some(SyncFact::Edited {
                chat: chat.to_owned(),
                id,
                text,
                at_ms: p.timestamp_ms.unwrap_or(ts_ms),
            })
        }
        _ => None,
    }
}

/// Mensagem citada numa resposta: id, autor e prévia. `own`: JIDs desta conta (para saber se a citada é minha).
pub(crate) fn quote_of(msg: &wa::Message, chat: &str, own: &[String]) -> Option<Quote> {
    let ctx = msg.context_info()?;
    let id = ctx.stanza_id.clone().filter(|s| !s.is_empty())?;
    let author = ctx.participant.as_deref().map(strip_device);
    let from_me = author.as_ref().is_some_and(|a| own.iter().any(|o| o == a));
    // Mídia sem legenda fica sem prévia; a interface mostra o tipo pela mensagem original, se estiver aqui.
    let preview = ctx
        .quoted_message
        .as_option()
        .and_then(classify)
        .and_then(|(_, t)| t);
    Some(Quote {
        id,
        // Em conversa direta o autor é a própria conversa ou esta conta; só guarda em grupos.
        sender: author.filter(|a| a != chat && !from_me),
        from_me,
        preview,
        status: ctx.remote_jid.as_deref() == Some("status@broadcast"),
        // Resposta em particular (C04): a citada é de um grupo.
        remote: ctx
            .remote_jid
            .as_deref()
            .map(strip_device)
            .filter(|r| r != chat && r.ends_with("@g.us")),
    })
}

fn secs_to_ms(s: u64) -> i64 {
    i64::try_from(s)
        .unwrap_or(i64::MAX / 1000)
        .saturating_mul(1000)
}

/// Mensagem de histórico (WebMessageInfo) da conversa `chat`.
pub(crate) fn from_history_message(w: &wa::WebMessageInfo, chat: &str) -> Option<MessageRecord> {
    let key = w.key.as_option()?;
    let (kind, text) = classify(w.message.as_option()?)?;
    Some(MessageRecord {
        quoted: None,
        chat: chat.to_owned(),
        id: key.id.clone()?,
        from_me: key.from_me.unwrap_or(false),
        sender: key
            .participant
            .as_deref()
            .or(w.participant.as_deref())
            .map(strip_device),
        ts_ms: secs_to_ms(w.message_timestamp.unwrap_or(0)),
        kind,
        text,
    })
}

/// Retrato de canal a partir dos metadados da biblioteca.
pub(crate) fn channel_of(
    m: &whatsapp_rust::features::NewsletterMetadata,
    now_ms: i64,
) -> ponte_core_domain::channel::ChannelInfo {
    use ponte_core_domain::channel::{ChannelInfo, ChannelRole};
    use whatsapp_rust::features::{NewsletterRole as R, NewsletterVerification as V};
    ChannelInfo {
        jid: strip_device(&m.jid.to_string()),
        name: m.name.clone(),
        description: m.description.clone().filter(|d| !d.trim().is_empty()),
        followers: m.subscriber_count,
        verified: matches!(m.verification, V::Verified),
        role: match m.role {
            Some(R::Owner) => ChannelRole::Owner,
            Some(R::Admin) => ChannelRole::Admin,
            Some(R::Subscriber) => ChannelRole::Follower,
            _ => ChannelRole::Guest,
        },
        muted: m.muted.unwrap_or(false),
        invite: m.invite_code.clone().filter(|c| !c.is_empty()),
        fetched_ms: now_ms,
    }
}

/// Canais de uma resposta do diretório (H03, busca ou recomendados): `result[]` com `id` e `thread_metadata`.
/// Itens sem id de canal ou sem nome são descartados.
pub(crate) fn directory_channels(
    result: &serde_json::Value,
    now_ms: i64,
) -> Vec<ponte_core_domain::channel::ChannelInfo> {
    use ponte_core_domain::channel::{ChannelInfo, ChannelRole};
    let Some(items) = result.as_array() else {
        return vec![];
    };
    items
        .iter()
        .filter_map(|it| {
            let jid = it.get("id")?.as_str()?.trim();
            if !jid.ends_with("@newsletter") || ponte_core_domain::Jid::parse(jid).is_err() {
                return None;
            }
            let t = it.get("thread_metadata")?;
            let text = |k: &str| {
                t.get(k)
                    .and_then(|v| v.get("text"))
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
            };
            let name = text("name")?;
            let followers = t
                .get("subscribers_count")
                .and_then(|v| {
                    v.as_u64()
                        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                })
                .unwrap_or(0);
            Some(ChannelInfo {
                jid: jid.to_owned(),
                name,
                description: text("description"),
                followers,
                verified: t.get("verification").and_then(|v| v.as_str()) == Some("VERIFIED"),
                role: ChannelRole::Guest,
                muted: false,
                invite: t
                    .get("invite")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned),
                fetched_ms: now_ms,
            })
        })
        .collect()
}

/// Publicação de canal → fatos: a mensagem (texto ou legenda), o número no servidor com as reações e, se apagada,
/// a marca de apagada.
pub(crate) fn channel_post_facts(
    chat: &str,
    p: &whatsapp_rust::features::NewsletterMessage,
    now_ms: i64,
) -> Vec<SyncFact> {
    use wacore::types::message::EditAttribute as E;
    let id = p
        .message_id
        .as_ref()
        .map_or_else(|| format!("S{}", p.server_id), |m| m.to_string());
    let ts_ms = secs_to_ms(p.original_timestamp.unwrap_or(p.timestamp));
    let (kind, text) = match p.message.as_ref().and_then(classify) {
        Some(k) => k,
        None if p.message.is_none() => (MessageKind::Text, None),
        None => return vec![],
    };
    let mut out = vec![SyncFact::Message(MessageRecord {
        quoted: None,
        chat: chat.to_owned(),
        id: id.clone(),
        sender: None,
        from_me: p.is_sender,
        ts_ms,
        kind,
        text,
    })];
    if let Some(media) = p.message.as_ref().and_then(channel_media_of) {
        out.push(SyncFact::Media {
            chat: chat.to_owned(),
            id: id.clone(),
            media,
        });
    }
    out.push(SyncFact::ChannelPost {
        chat: chat.to_owned(),
        id: id.clone(),
        server_id: p.server_id,
        reactions: p
            .reactions
            .iter()
            .map(|r| (r.code.clone(), r.count))
            .collect(),
        at_ms: now_ms,
    });
    if p.message.is_none() || matches!(p.edit, E::AdminRevoke) {
        out.push(SyncFact::Revoked {
            chat: chat.to_owned(),
            id,
            at_ms: now_ms,
        });
    }
    out
}

/// Conversa em que o WhatsApp entrega os status.
pub(crate) const STATUS_CHAT: &str = "status@broadcast";

/// Cor de fundo e fonte de um status de texto (I02).
pub(crate) fn status_style(msg: &wa::Message, id: &str) -> Option<SyncFact> {
    let ext = msg.extended_text_message.as_option()?;
    let background = ext.background_argb?;
    Some(SyncFact::StatusStyle {
        id: id.to_owned(),
        background,
        font: ext.font.map_or(0, |f| f as i32),
    })
}

/// Pessoas citadas com "@" (C10): o texto traz "@<número ou LID>" e a mensagem, a lista de JIDs.
pub(crate) fn mentions_of(msg: &wa::Message) -> Vec<Mention> {
    let Some(ctx) = msg.context_info() else {
        return vec![];
    };
    let mut out: Vec<Mention> = ctx
        .mentioned_jid
        .iter()
        .map(|j| strip_device(j))
        .filter_map(|jid| {
            let token = jid.split('@').next()?.to_owned();
            (!token.is_empty()).then_some(Mention { token, jid })
        })
        .take(256)
        .collect();
    // Menção a todos (`nonJidMentions`): não lista ninguém; o texto traz "@all".
    if ctx.non_jid_mentions.unwrap_or(0) > 0 {
        use ponte_core_domain::chat::MENTION_ALL;
        out.push(Mention {
            token: MENTION_ALL.into(),
            jid: MENTION_ALL.into(),
        });
    }
    out
}

/// Linha de sistema de um grupo vinda do histórico (C21, F10): criação, entradas, saídas, mudanças de nome…
pub(crate) fn system_from_history(w: &wa::WebMessageInfo, chat: &str) -> Option<MessageRecord> {
    use wa::web_message_info::StubType as S;
    if !chat.ends_with("@g.us") {
        return None;
    }
    let key = w.key.as_option()?;
    let stub = w.message_stub_type?;
    let params: Vec<String> = w.message_stub_parameters.clone();
    let first = params.first().cloned();
    let on = first.as_deref() == Some("on");
    let jids = || params.iter().map(|p| strip_device(p)).collect::<Vec<_>>();
    let (op, targets, value) = match stub {
        S::GROUP_CREATE => (SystemOp::Create, vec![], first),
        S::GROUP_CHANGE_SUBJECT => (SystemOp::Subject, vec![], first),
        S::GROUP_CHANGE_DESCRIPTION => (SystemOp::Description, vec![], None),
        S::GROUP_CHANGE_ICON => (SystemOp::Icon, vec![], None),
        S::GROUP_CHANGE_INVITE_LINK => (SystemOp::InviteReset, vec![], None),
        S::GROUP_CHANGE_RESTRICT if on => (SystemOp::Locked, vec![], None),
        S::GROUP_CHANGE_RESTRICT => (SystemOp::Unlocked, vec![], None),
        S::GROUP_CHANGE_ANNOUNCE if on => (SystemOp::Announce, vec![], None),
        S::GROUP_CHANGE_ANNOUNCE => (SystemOp::NotAnnounce, vec![], None),
        S::GROUP_MEMBERSHIP_JOIN_APPROVAL_MODE if on => (SystemOp::ApprovalOn, vec![], None),
        S::GROUP_MEMBERSHIP_JOIN_APPROVAL_MODE => (SystemOp::ApprovalOff, vec![], None),
        S::GROUP_PARTICIPANT_ADD => (SystemOp::Add, jids(), None),
        S::GROUP_PARTICIPANT_REMOVE => (SystemOp::Remove, jids(), None),
        S::GROUP_PARTICIPANT_LEAVE => (SystemOp::Leave, jids(), None),
        S::GROUP_PARTICIPANT_PROMOTE => (SystemOp::Promote, jids(), None),
        S::GROUP_PARTICIPANT_DEMOTE => (SystemOp::Demote, jids(), None),
        S::GROUP_PARTICIPANT_INVITE => (SystemOp::Join, jids(), None),
        _ => return None,
    };
    let actor = key
        .participant
        .as_deref()
        .or(w.participant.as_deref())
        .map(strip_device)
        .or_else(|| {
            (op == SystemOp::Leave || op == SystemOp::Join)
                .then(|| targets.first().cloned())
                .flatten()
        });
    let ev = SystemEvent {
        op,
        actor: actor.clone(),
        targets,
        value,
    };
    Some(MessageRecord {
        quoted: None,
        chat: chat.to_owned(),
        id: key.id.clone()?,
        from_me: false,
        sender: actor,
        ts_ms: secs_to_ms(w.message_timestamp.unwrap_or(0)),
        kind: MessageKind::System,
        text: Some(ev.encode()),
    })
}

/// Um bloco de histórico → fatos. Carimbos do histórico são o horário da conversa: perdem para ações de
/// app-state mais recentes, como deve ser.
pub(crate) fn history_facts(h: &wa::HistorySync) -> Vec<SyncFact> {
    let mut out = Vec::new();
    for c in &h.conversations {
        // Conversa endereçada pelo LID: usa o número quando o histórico o informa (uma conversa só por pessoa).
        let chat = match (&c.pn_jid, c.id.ends_with("@lid")) {
            (Some(pn), true) => strip_device(pn),
            _ => strip_device(&c.id),
        };
        let at = secs_to_ms(
            c.conversation_timestamp
                .or(c.last_msg_timestamp)
                .unwrap_or(0),
        );
        out.push(SyncFact::ChatSeen {
            chat: chat.clone(),
            name: c.name.clone(),
            at_ms: at,
        });
        if let Some(secs) = c.ephemeral_expiration {
            out.push(SyncFact::ChatTimer {
                chat: chat.clone(),
                secs,
                at_ms: c
                    .ephemeral_setting_timestamp
                    .filter(|t| *t > 0)
                    .map_or(1, |t| t.saturating_mul(1000)),
            });
        }
        if let Some(n) = c.unread_count {
            out.push(SyncFact::UnreadHint {
                chat: chat.clone(),
                count: n,
                at_ms: at,
            });
        }
        if let Some(p) = c.pinned {
            out.push(SyncFact::Pinned {
                chat: chat.clone(),
                pinned: p > 0,
                at_ms: if p > 0 { secs_to_ms(u64::from(p)) } else { at },
            });
        }
        if let Some(a) = c.archived {
            out.push(SyncFact::Archived {
                chat: chat.clone(),
                archived: a,
                at_ms: at,
            });
        }
        if let Some(m) = c.mute_end_time {
            // O histórico traz segundos em versões antigas e milissegundos nas novas.
            let until = i64::try_from(m).unwrap_or(i64::MAX);
            let until = if until > 0 && until < 100_000_000_000 {
                until * 1000
            } else {
                until
            };
            let mute = if m == 0 {
                Mute::Off
            } else {
                Mute::Until(until)
            };
            out.push(SyncFact::Muted {
                chat: chat.clone(),
                mute,
                at_ms: at,
            });
        }
        if c.marked_as_unread == Some(true) {
            out.push(SyncFact::MarkedRead {
                chat: chat.clone(),
                read: false,
                at_ms: at,
            });
        }
        for hm in &c.messages {
            if let Some(m) = hm
                .message
                .as_option()
                .and_then(|w| system_from_history(w, &chat))
            {
                out.push(SyncFact::Message(m));
                continue;
            }
            if let Some(m) = hm
                .message
                .as_option()
                .and_then(|w| from_history_message(w, &chat))
            {
                if let Some(w) = hm.message.as_option() {
                    out.extend(history_extras(w, &m));
                }
                let mentions = hm
                    .message
                    .as_option()
                    .and_then(|w| w.message.as_option())
                    .map(mentions_of)
                    .unwrap_or_default();
                if !mentions.is_empty() {
                    out.push(SyncFact::Mentions {
                        chat: m.chat.clone(),
                        id: m.id.clone(),
                        mentions,
                    });
                }
                if m.from_me
                    && let Some(st) = hm
                        .message
                        .as_option()
                        .and_then(|w| w.status)
                        .and_then(history_status)
                {
                    out.push(SyncFact::Status {
                        chat: m.chat.clone(),
                        id: m.id.clone(),
                        status: st,
                    });
                }
                if let Some(f) = hm.message.as_option().and_then(|w| {
                    let creator = if m.from_me {
                        "me".to_owned()
                    } else {
                        m.sender.clone().unwrap_or_else(|| m.chat.clone())
                    };
                    poll_fact(w.message.as_option()?, &m.chat, &m.id, &creator)
                }) {
                    out.push(f);
                }
                if let Some(f) = hm.message.as_option().and_then(|w| {
                    let creator = if m.from_me {
                        "me".to_owned()
                    } else {
                        m.sender.clone().unwrap_or_else(|| m.chat.clone())
                    };
                    event_fact(w.message.as_option()?, &m.chat, &m.id, &creator, m.ts_ms)
                }) {
                    out.push(f);
                }
                if let Some(f) = hm
                    .message
                    .as_option()
                    .and_then(|w| w.message.as_option())
                    .and_then(|msg| expiring_fact(msg, &m.chat, &m.id))
                {
                    out.push(f);
                }
                if let Some(f) = hm
                    .message
                    .as_option()
                    .and_then(|w| w.message.as_option())
                    .and_then(|msg| card_fact(msg, &m.chat, &m.id))
                {
                    out.push(f);
                }
                if let Some(f) = hm
                    .message
                    .as_option()
                    .and_then(|w| w.message.as_option())
                    .and_then(|msg| gif_fact(msg, &m.chat, &m.id))
                {
                    out.push(f);
                }
                if let Some(f) = hm
                    .message
                    .as_option()
                    .and_then(|w| w.message.as_option())
                    .and_then(|msg| round_fact(msg, &m.chat, &m.id))
                {
                    out.push(f);
                }
                if let Some(f) = hm
                    .message
                    .as_option()
                    .and_then(|w| w.message.as_option())
                    .and_then(|msg| album_fact(msg, &m.chat, &m.id))
                {
                    out.push(f);
                }
                if hm
                    .message
                    .as_option()
                    .and_then(|w| w.message.as_option())
                    .is_some_and(|msg| msg.is_view_once())
                {
                    out.push(SyncFact::ViewOnce {
                        chat: m.chat.clone(),
                        id: m.id.clone(),
                    });
                }
                if let Some(media) = hm
                    .message
                    .as_option()
                    .and_then(|w| w.message.as_option())
                    .and_then(media_of)
                {
                    out.push(SyncFact::Media {
                        chat: m.chat.clone(),
                        id: m.id.clone(),
                        media,
                    });
                }
                out.push(SyncFact::Message(m));
            }
        }
    }
    for p in &h.pushnames {
        if let (Some(id), Some(name)) = (&p.id, &p.pushname) {
            out.push(SyncFact::PushName {
                jid: strip_device(id),
                name: name.clone(),
                at_ms: 1,
            });
        }
    }
    out
}

/// Estado de entrega gravado no histórico. `ERROR` fica sem estado (mostrado como enviada).
fn history_status(s: wa::web_message_info::Status) -> Option<MessageStatus> {
    use wa::web_message_info::Status as S;
    Some(match s {
        S::PENDING => MessageStatus::Pending,
        S::SERVER_ACK => MessageStatus::Sent,
        S::DELIVERY_ACK => MessageStatus::Delivered,
        S::READ => MessageStatus::Read,
        S::PLAYED => MessageStatus::Played,
        _ => return None,
    })
}

/// Teto ao descomprimir um bloco de histórico guardado (o tamanho exato só vem no evento original).
const KEPT_HISTORY_MAX: usize = 512 * 1024 * 1024;

/// Bloco de histórico guardado (comprimido, como veio do celular) → fatos e mapeamentos LID → número.
/// `None` se ilegível.
pub(crate) fn kept_history(
    compressed: Vec<u8>,
) -> Option<(Vec<SyncFact>, HashMap<String, String>)> {
    let lazy = wacore::types::events::LazyHistorySync::new(
        whatsapp_rust::bytes::Bytes::from(compressed),
        KEPT_HISTORY_MAX,
        0,
        None,
        None,
    );
    lazy.get().map(|h| (history_facts(h), history_lid_map(h)))
}

/// Mapeamentos LID → número que o próprio histórico traz.
pub(crate) fn history_lid_map(h: &wa::HistorySync) -> HashMap<String, String> {
    h.phone_number_to_lid_mappings
        .iter()
        .filter_map(|m| {
            Some((
                strip_device(m.lid_jid.as_deref()?),
                strip_device(m.pn_jid.as_deref()?),
            ))
        })
        .collect()
}

/// Recibo de uma mensagem enviada por esta conta → estado de entrega; `ReadSelf` (lida em outro aparelho desta
/// conta) → conversa lida. Em grupos, o estado agregado depende da lista de participantes (Fase 8): por ora a
/// mensagem de grupo fica em "enviada".
pub(crate) fn receipt_facts(r: &whatsapp_rust::types::events::Receipt) -> Vec<SyncFact> {
    use wacore::types::presence::ReceiptType as T;
    let chat = strip_device(&r.source.chat.to_string());
    if chat == STATUS_CHAT {
        // Status: "visto" em outro aparelho desta conta (I03), ou quem viu um status meu (I07).
        return match r.r#type {
            T::ReadSelf | T::PlayedSelf => r
                .message_ids
                .iter()
                .map(|id| SyncFact::StatusViewed { id: id.to_string() })
                .collect(),
            T::Read | T::Played => {
                let viewer = strip_device(&r.source.sender.to_string());
                r.message_ids
                    .iter()
                    .map(|id| SyncFact::GroupReceipt {
                        chat: chat.clone(),
                        id: id.to_string(),
                        participant: viewer.clone(),
                        status: MessageStatus::Read,
                    })
                    .collect()
            }
            _ => vec![],
        };
    }
    let status = match r.r#type {
        T::Delivered => MessageStatus::Delivered,
        T::Read => MessageStatus::Read,
        T::Played => MessageStatus::Played,
        T::ReadSelf | T::PlayedSelf => {
            return vec![SyncFact::MarkedRead {
                chat,
                read: true,
                at_ms: r.timestamp.as_millis(),
            }];
        }
        _ => return vec![],
    };
    if r.source.is_group {
        // Recibo de um participante (C13): o estado da mensagem é o agregado de todos.
        let participant = strip_device(&r.source.sender.to_string());
        return r
            .message_ids
            .iter()
            .map(|id| SyncFact::GroupReceipt {
                chat: chat.clone(),
                id: id.to_string(),
                participant: participant.clone(),
                status,
            })
            .collect();
    }
    r.message_ids
        .iter()
        .map(|id| SyncFact::Status {
            chat: chat.clone(),
            id: id.to_string(),
            status,
        })
        .collect()
}

/// Aviso de mudança num grupo → o retrato guardado fica velho (é buscado de novo ao abrir) e, se for o nome,
/// a conversa já muda de nome. `now_ms`: hora local do aviso (o relógio que o retrato usa).
pub(crate) fn group_update_facts(
    u: &whatsapp_rust::types::events::GroupUpdate,
    now_ms: i64,
) -> Vec<SyncFact> {
    use wacore::stanza::groups::GroupNotificationAction as A;
    let chat = strip_device(&u.group_jid.to_string());
    let mut out = vec![SyncFact::GroupStale {
        chat: chat.clone(),
        at_ms: now_ms,
    }];
    if let A::Subject { subject, .. } = &*u.action {
        out.push(SyncFact::ChatSeen {
            chat: chat.clone(),
            name: Some(subject.clone()),
            at_ms: u.timestamp.as_millis(),
        });
    }
    let actor = u
        .participant_pn
        .as_ref()
        .or(u.participant.as_ref())
        .map(|j| strip_device(&j.to_string()));
    let people = |ps: &[wacore::stanza::groups::GroupParticipantInfo]| -> Vec<String> {
        ps.iter()
            .map(|p| strip_device(&p.phone_number.as_ref().unwrap_or(&p.jid).to_string()))
            .collect()
    };
    let (op, targets, value) = match &*u.action {
        A::Add { participants, .. } => (SystemOp::Add, people(participants), None),
        A::Remove { participants, .. } => {
            let t = people(participants);
            if t.len() == 1 && actor.as_deref() == t.first().map(String::as_str) {
                (SystemOp::Leave, t, None)
            } else {
                (SystemOp::Remove, t, None)
            }
        }
        A::Promote { participants, .. } => (SystemOp::Promote, people(participants), None),
        A::Demote { participants, .. } => (SystemOp::Demote, people(participants), None),
        A::Subject { subject, .. } => (SystemOp::Subject, vec![], Some(subject.clone())),
        A::Description {
            description: Some(_),
            ..
        } => (SystemOp::Description, vec![], None),
        A::Description {
            description: None, ..
        } => (SystemOp::DescriptionRemoved, vec![], None),
        A::Locked { .. } => (SystemOp::Locked, vec![], None),
        A::Unlocked => (SystemOp::Unlocked, vec![], None),
        A::Announce => (SystemOp::Announce, vec![], None),
        A::NotAnnounce => (SystemOp::NotAnnounce, vec![], None),
        A::MembershipApprovalMode { enabled: true, .. } => (SystemOp::ApprovalOn, vec![], None),
        A::MembershipApprovalMode { enabled: false, .. } => (SystemOp::ApprovalOff, vec![], None),
        A::Invite { .. } => (SystemOp::Join, vec![], None),
        A::RevokeInvite => (SystemOp::InviteReset, vec![], None),
        A::Ephemeral { expiration, .. } => {
            out.push(SyncFact::ChatTimer {
                chat: chat.clone(),
                secs: *expiration,
                at_ms: u.timestamp.as_millis(),
            });
            (SystemOp::Timer, vec![], Some(expiration.to_string()))
        }
        _ => return out,
    };
    // Id estável: o mesmo aviso reenviado pelo servidor não vira duas linhas.
    let id = format!(
        "PONTE-GRP-{}-{}",
        u.notification_id
            .clone()
            .unwrap_or_else(|| u.timestamp.as_millis().to_string()),
        u.action_index
    );
    let ev = SystemEvent {
        op,
        actor: actor.clone(),
        targets,
        value,
    };
    out.push(SyncFact::Message(MessageRecord {
        quoted: None,
        chat,
        id,
        from_me: false,
        sender: actor,
        ts_ms: u.timestamp.as_millis(),
        kind: MessageKind::System,
        text: Some(ev.encode()),
    }));
    out
}

/// Linhas de sistema citam esta conta como `"me"` (o texto mostra "Você"/"você").
pub(crate) fn mark_me(facts: &mut [SyncFact], own: &[String]) {
    if own.is_empty() {
        return;
    }
    for f in facts {
        if let SyncFact::Message(m) = f
            && m.kind == MessageKind::System
            && let Some(mut ev) = m.text.as_deref().and_then(SystemEvent::decode)
        {
            for j in ev.jids_mut() {
                if own.contains(j) {
                    *j = SystemEvent::ME.to_owned();
                }
            }
            if ev.actor.as_deref() == Some(SystemEvent::ME) {
                m.sender = None;
            }
            m.text = Some(ev.encode());
        }
    }
}

/// JIDs `@lid` citados nos fatos (conversa, autor, contato), para resolver o número antes de gravar.
pub(crate) fn lid_jids(facts: &mut [SyncFact]) -> HashSet<String> {
    let mut out = HashSet::new();
    for f in facts {
        f.for_each_jid_mut(|j| {
            if j.ends_with("@lid") {
                out.insert(j.clone());
            }
        });
    }
    out
}

/// Troca os JIDs `@lid` pelo número, quando conhecido: a mesma pessoa vira uma conversa só.
pub(crate) fn rewrite_jids(facts: &mut [SyncFact], map: &HashMap<String, String>) {
    if map.is_empty() {
        return;
    }
    for f in facts {
        f.for_each_jid_mut(|j| {
            if let Some(pn) = map.get(j.as_str()) {
                j.clone_from(pn);
            }
        });
    }
}

/// Eventos de app-state (ações feitas no celular ou em outro dispositivo) → fatos.
pub(crate) fn app_state_facts(ev: &Event) -> Vec<SyncFact> {
    fn at(ts: &whatsapp_rust::Timestamp, action: &Option<whatsapp_rust::Timestamp>) -> i64 {
        action.unwrap_or(*ts).as_millis()
    }
    let f = match ev {
        Event::LabelEditUpdate(u) => SyncFact::ListEdit {
            id: u.label_id.clone(),
            name: u.action.name.clone().unwrap_or_default(),
            deleted: u.action.deleted.unwrap_or(false),
            custom: u.action.r#type
                == Some(wa::sync_action_value::label_edit_action::ListType::CUSTOM),
            // Etiqueta comercial (C32): sem tipo de lista (as de lista têm "personalizada", "não lidas" etc.).
            business: matches!(
                u.action.r#type,
                None | Some(wa::sync_action_value::label_edit_action::ListType::NONE)
            ),
            color: u.action.color.filter(|c| *c >= 0),
            order: u.action.order_index.unwrap_or(0),
            at_ms: at(&u.timestamp, &u.action_timestamp),
        },
        Event::LabelAssociationUpdate(u) => SyncFact::ListMember {
            list: u.label_id.clone(),
            chat: strip_device(&u.chat_jid.to_string()),
            member: u.action.labeled.unwrap_or(false),
            at_ms: at(&u.timestamp, &u.action_timestamp),
        },
        Event::QuickReplyUpdate(u) => SyncFact::QuickReply {
            id: u.id.clone(),
            shortcut: u.action.shortcut.clone().unwrap_or_default(),
            message: u.action.message.clone().unwrap_or_default(),
            keywords: u.action.keywords.clone(),
            count: u.action.count.unwrap_or(0).max(0),
            deleted: u.action.deleted.unwrap_or(false),
            at_ms: u.timestamp.as_millis(),
        },
        Event::LockChatUpdate(u) => SyncFact::ChatLocked {
            chat: strip_device(&u.jid.to_string()),
            locked: u.action.locked.unwrap_or(false),
            at_ms: at(&u.timestamp, &u.action_timestamp),
        },
        Event::FavoritesUpdate(u) => SyncFact::Favorites {
            chats: u
                .action
                .favorites
                .iter()
                .filter_map(|f| f.id.as_deref())
                .map(strip_device)
                .collect(),
            at_ms: u.timestamp.as_millis(),
        },
        Event::PinUpdate(u) => SyncFact::Pinned {
            chat: strip_device(&u.jid.to_string()),
            pinned: u.action.pinned.unwrap_or(false),
            at_ms: at(&u.timestamp, &u.action_timestamp),
        },
        Event::ArchiveUpdate(u) => SyncFact::Archived {
            chat: strip_device(&u.jid.to_string()),
            archived: u.action.archived.unwrap_or(false),
            at_ms: at(&u.timestamp, &u.action_timestamp),
        },
        Event::MuteUpdate(u) => {
            let mute = match (u.action.muted, u.action.mute_end_timestamp) {
                (Some(true), Some(end)) if end > 0 => Mute::Until(end),
                (Some(true), _) => Mute::Forever,
                _ => Mute::Off,
            };
            SyncFact::Muted {
                chat: strip_device(&u.jid.to_string()),
                mute,
                at_ms: at(&u.timestamp, &u.action_timestamp),
            }
        }
        Event::MarkChatAsReadUpdate(u) => SyncFact::MarkedRead {
            chat: strip_device(&u.jid.to_string()),
            read: u.action.read.unwrap_or(true),
            at_ms: at(&u.timestamp, &u.action_timestamp),
        },
        Event::PictureUpdate(u) => SyncFact::AvatarChanged {
            jid: strip_device(&u.jid.to_string()),
        },
        Event::UserStatusMuteUpdate(u) => SyncFact::StatusMuted {
            jid: strip_device(&u.jid.to_string()),
            muted: u.muted,
            at_ms: at(&u.timestamp, &u.action_timestamp),
        },
        Event::StarUpdate(u) => SyncFact::Starred {
            chat: strip_device(&u.chat_jid.to_string()),
            id: u.message_id.clone(),
            starred: u.action.starred.unwrap_or(false),
            at_ms: at(&u.timestamp, &u.action_timestamp),
        },
        Event::DeleteMessageForMeUpdate(u) => SyncFact::DeletedForMe {
            chat: strip_device(&u.chat_jid.to_string()),
            id: u.message_id.clone(),
            at_ms: at(&u.timestamp, &u.action_timestamp),
        },
        Event::DeleteChatUpdate(u) => SyncFact::ChatDeleted {
            chat: strip_device(&u.jid.to_string()),
            at_ms: at(&u.timestamp, &u.action_timestamp),
        },
        Event::ClearChatUpdate(u) => SyncFact::ChatCleared {
            chat: strip_device(&u.jid.to_string()),
            at_ms: at(&u.timestamp, &u.action_timestamp),
        },
        Event::ContactUpdate(u) => SyncFact::ContactName {
            jid: strip_device(&u.jid.to_string()),
            full_name: u.action.full_name.clone().filter(|s| !s.is_empty()),
            first_name: u.action.first_name.clone().filter(|s| !s.is_empty()),
            at_ms: at(&u.timestamp, &u.action_timestamp),
        },
        _ => return vec![],
    };
    vec![f]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undecryptable_becomes_pending_placeholder() {
        let d = pending_record(
            "5511900000001@s.whatsapp.net",
            "5511900000001@s.whatsapp.net",
            false,
            false,
            "X1",
            7,
        )
        .unwrap();
        assert_eq!(
            (d.kind, d.sender, d.text),
            (MessageKind::Pending, None, None)
        );
        let g = pending_record(
            "120363000000000001@g.us",
            "5511900000002@s.whatsapp.net",
            true,
            false,
            "X2",
            7,
        )
        .unwrap();
        assert_eq!(g.sender.as_deref(), Some("5511900000002@s.whatsapp.net"));
        assert!(
            pending_record(
                STATUS_CHAT,
                "5511900000002@s.whatsapp.net",
                false,
                false,
                "X3",
                7
            )
            .is_none()
        );
        assert!(pending_record("0@s.whatsapp.net", "x", false, false, "", 7).is_none());
    }

    fn text_msg(t: &str) -> wa::Message {
        let mut m = wa::Message::default();
        m.conversation = Some(t.into());
        m
    }

    #[test]
    fn business_buttons_and_lists_become_text() {
        let mut bt = wa::message::buttons_message::button::ButtonText::default();
        bt.display_text = Some("Falar com atendente".into());
        let mut btn = wa::message::buttons_message::Button::default();
        btn.button_text = waproto::protobuf::MessageField::some(bt);
        let mut bm = wa::message::ButtonsMessage::default();
        bm.content_text = Some("Como podemos ajudar?".into());
        bm.buttons.push(btn);
        let mut m = wa::Message::default();
        m.buttons_message = waproto::protobuf::MessageField::some(bm);
        let (k, t) = classify(&m).unwrap();
        assert_eq!(k, MessageKind::Text);
        assert_eq!(t.as_deref(), Some("Como podemos ajudar?"));
        // O botão vira opção tocável no cartão (C26).
        let Some(SyncFact::Card {
            card: ponte_core_domain::card::Card::Choices(c),
            ..
        }) = card_fact(&m, "c", "i")
        else {
            panic!("cartão de opções esperado");
        };
        assert_eq!(c.options.len(), 1);
        assert_eq!(c.options[0].text, "Falar com atendente");
        let mut lr = wa::message::ListResponseMessage::default();
        lr.title = Some("Segunda via".into());
        let mut m = wa::Message::default();
        m.list_response_message = waproto::protobuf::MessageField::some(lr);
        assert_eq!(classify(&m).unwrap().1.as_deref(), Some("Segunda via"));
    }

    #[test]
    fn events_keep_the_secret_and_times_in_ms() {
        let mut e = wa::message::EventMessage::default();
        e.name = Some("Festa".into());
        e.start_time = Some(1_800_000_000);
        e.end_time = Some(0);
        let mut m = wa::Message::default();
        m.event_message = waproto::protobuf::MessageField::some(e);
        let mut ctx = wa::MessageContextInfo::default();
        ctx.message_secret = Some(vec![9; 32]);
        m.message_context_info = waproto::protobuf::MessageField::some(ctx);
        assert_eq!(classify(&m).map(|k| k.0), Some(MessageKind::Event));
        let Some(SyncFact::Event(r)) = event_fact(&m, "c", "E1", "me", 5) else {
            panic!("evento esperado");
        };
        assert_eq!(r.start_ms, 1_800_000_000_000);
        assert_eq!(r.end_ms, None, "fim 0 = sem fim");
        assert_eq!(r.secret, vec![9; 32]);
    }

    #[test]
    fn album_children_point_to_the_parent() {
        let mut key = wa::MessageKey::default();
        key.id = Some("PAI".into());
        key.from_me = Some(false);
        let mut img = wa::Message::default();
        img.image_message =
            waproto::protobuf::MessageField::some(wa::message::ImageMessage::default());
        let child = wacore::proto_helpers::wrap_as_album_child(img.clone(), key);
        assert!(matches!(
            album_fact(&child, "c", "F1"),
            Some(SyncFact::AlbumItem { album, .. }) if album == "PAI"
        ));
        assert!(album_fact(&img, "c", "F1").is_none());
    }

    #[test]
    fn directory_results_become_channels() {
        let v = serde_json::json!([
            {"id": "120363000000000001@newsletter", "thread_metadata": {
                "name": {"text": "Notícias"}, "description": {"text": " Tudo "},
                "subscribers_count": "1500", "verification": "VERIFIED", "invite": "ABC"}},
            {"id": "120363000000000002@newsletter", "thread_metadata": {"name": {"text": "  "}}},
            {"id": "5511900000001@s.whatsapp.net", "thread_metadata": {"name": {"text": "x"}}},
            {"thread_metadata": {"name": {"text": "sem id"}}}
        ]);
        let l = directory_channels(&v, 7);
        assert_eq!(l.len(), 1);
        assert_eq!(
            (l[0].name.as_str(), l[0].description.as_deref()),
            ("Notícias", Some("Tudo"))
        );
        assert_eq!(
            (l[0].followers, l[0].verified, l[0].invite.as_deref()),
            (1500, true, Some("ABC"))
        );
        assert!(directory_channels(&serde_json::json!({}), 7).is_empty());
    }

    #[test]
    fn audio_stickers_keep_their_sound() {
        // Ida: a figurinha com som que o Ponte monta, embrulhada como o app oficial manda.
        let mut st = wa::message::StickerMessage::default();
        st.direct_path = Some("/v/t62/s".into());
        st.media_key = Some(vec![1; 32]);
        st.file_enc_sha256 = Some(vec![2; 32]);
        let mut plain = wa::Message::default();
        plain.sticker_message = waproto::protobuf::MessageField::some(st);
        assert!(sticker_audio_of(&plain).is_none());
        let audio = MediaRef {
            kind: MessageKind::Audio,
            direct_path: "/v/t62/a".into(),
            media_key: vec![3; 32],
            file_enc_sha256: vec![4; 32],
            file_sha256: vec![5; 32],
            file_length: 999,
            mimetype: Some("audio/ogg; codecs=opus".into()),
            file_name: None,
            width: None,
            height: None,
            duration_secs: Some(4),
            thumbnail: None,
            waveform: None,
            url: Some("https://mmg.whatsapp.net/a".into()),
            sidecar: None,
            key_timestamp: Some(7),
        };
        let wrapped = crate::real::audio_sticker_message(plain, &audio);
        assert!(wrapped.audio_sticker_message.is_set());
        assert!(!wrapped.sticker_message.is_set());
        // Volta: a figurinha continua sendo figurinha, e o som sai como uma segunda mídia.
        assert_eq!(
            classify(&wrapped).map(|(k, _)| k),
            Some(MessageKind::Sticker)
        );
        assert_eq!(
            media_of(&wrapped).map(|m| m.kind),
            Some(MessageKind::Sticker)
        );
        let got = sticker_audio_of(&wrapped).unwrap();
        assert_eq!(
            (
                got.kind,
                got.direct_path.as_str(),
                got.duration_secs,
                got.file_length
            ),
            (MessageKind::Audio, "/v/t62/a", Some(4), 999)
        );
        assert_eq!(got.media_key, audio.media_key);
        // Sem figurinha dentro, nada muda.
        assert!(
            !crate::real::audio_sticker_message(wa::Message::default(), &audio)
                .audio_sticker_message
                .is_set()
        );
    }

    #[test]
    fn round_videos_are_marked_and_downloadable() {
        let mut m = wa::Message::default();
        let mut v = wa::message::VideoMessage::default();
        v.direct_path = Some("/v/t62/x".into());
        v.media_key = Some(vec![1; 32]);
        v.file_enc_sha256 = Some(vec![2; 32]);
        v.seconds = Some(12);
        m.ptv_message = waproto::protobuf::MessageField::some(v);
        assert!(matches!(
            round_fact(&m, "c", "i"),
            Some(SyncFact::RoundVideo { .. })
        ));
        let media = media_of(&m).unwrap();
        assert_eq!(
            (media.kind, media.duration_secs),
            (MessageKind::Video, Some(12))
        );
        assert!(round_fact(&wa::Message::default(), "c", "i").is_none());
    }

    #[test]
    fn gif_videos_are_marked() {
        let mut v = wa::message::VideoMessage::default();
        v.gif_playback = Some(true);
        let mut m = wa::Message::default();
        m.video_message = waproto::protobuf::MessageField::some(v.clone());
        assert!(matches!(gif_fact(&m, "c", "i"), Some(SyncFact::Gif { .. })));
        v.gif_playback = Some(false);
        m.video_message = waproto::protobuf::MessageField::some(v);
        assert!(gif_fact(&m, "c", "i").is_none());
        assert!(gif_fact(&text_msg("oi"), "c", "i").is_none());
    }

    #[test]
    fn channel_media_goes_without_key_and_chat_media_needs_one() {
        let mut img = wa::message::ImageMessage::default();
        img.direct_path = Some("/m1/v/t24/abc".into());
        img.file_sha256 = Some(vec![1; 32]);
        img.file_length = Some(1234);
        img.caption = Some("foto do canal".into());
        let mut m = wa::Message::default();
        m.image_message = waproto::protobuf::MessageField::some(img.clone());
        let ch = channel_media_of(&m).unwrap();
        assert_eq!(ch.kind, MessageKind::Image);
        assert!(ch.media_key.is_empty());
        assert!(
            media_of(&m).is_none(),
            "conversa comum sem chave não vira mídia"
        );
        img.media_key = Some(vec![2; 32]);
        img.file_enc_sha256 = Some(vec![3; 32]);
        m.image_message = waproto::protobuf::MessageField::some(img);
        assert!(media_of(&m).is_some());
        assert!(channel_media_of(&m).is_none());
    }

    #[test]
    fn admin_revoke_only_for_someone_elses_message() {
        let revoke = |from_me: Option<bool>, participant: Option<&str>| {
            let mut key = wa::MessageKey::default();
            key.id = Some("M1".into());
            key.from_me = from_me;
            key.participant = participant.map(str::to_owned);
            let mut p = wa::message::ProtocolMessage::default();
            p.r#type = Some(wa::message::protocol_message::Type::REVOKE);
            p.key = waproto::protobuf::MessageField::some(key);
            let mut m = wa::Message::default();
            m.protocol_message = waproto::protobuf::MessageField::some(p);
            m
        };
        let g = "1-1@g.us";
        let (ana, bia) = (
            "5511900000001@s.whatsapp.net",
            "5511900000002@s.whatsapp.net",
        );
        // Ana apagou a mensagem da Bia: admin.
        assert_eq!(
            admin_revoke(&revoke(Some(false), Some(bia)), g, ana, false),
            Some(SyncFact::RevokedByAdmin {
                chat: g.into(),
                id: "M1".into(),
                admin: ana.into()
            })
        );
        // Ana apagou a própria; esta conta apagou a própria; conversa 1:1: não.
        assert_eq!(
            admin_revoke(&revoke(Some(false), Some(ana)), g, ana, false),
            None
        );
        assert_eq!(admin_revoke(&revoke(Some(true), None), g, "me", true), None);
        assert_eq!(
            admin_revoke(&revoke(Some(false), Some(bia)), ana, ana, false),
            None
        );
        // Esta conta (admin) apagou a da Bia.
        assert!(matches!(
            admin_revoke(&revoke(Some(false), Some(bia)), g, "eu", true),
            Some(SyncFact::RevokedByAdmin { admin, .. }) if admin == "me"
        ));
    }

    #[test]
    fn cards_from_messages() {
        use ponte_core_domain::card::Card;
        // Prévia de link (C19).
        let mut m = wa::Message::default();
        let mut x = wa::message::ExtendedTextMessage::default();
        x.text = Some("olha https://exemplo.com.br/a".into());
        x.matched_text = Some("https://exemplo.com.br/a".into());
        x.title = Some("Exemplo".into());
        x.description = Some("Uma página".into());
        x.jpeg_thumbnail = Some(vec![1, 2, 3]);
        m.extended_text_message = waproto::protobuf::MessageField::some(x);
        let Some(SyncFact::Card {
            card: Card::Link(l),
            ..
        }) = card_fact(&m, "c", "i")
        else {
            panic!("esperava prévia de link");
        };
        assert_eq!(l.url, "https://exemplo.com.br/a");
        assert_eq!(l.title, "Exemplo");
        assert_eq!(l.thumb.as_deref(), Some("data:image/jpeg;base64,AQID"));
        // Sem título, sem prévia; link que não é web, também não.
        let mut m = wa::Message::default();
        let mut x = wa::message::ExtendedTextMessage::default();
        x.text = Some("https://exemplo.com.br".into());
        m.extended_text_message = waproto::protobuf::MessageField::some(x.clone());
        assert!(card_fact(&m, "c", "i").is_none());
        x.title = Some("T".into());
        x.text = Some("javascript:alert(1)".into());
        x.matched_text = Some("javascript:alert(1)".into());
        m.extended_text_message = waproto::protobuf::MessageField::some(x);
        assert!(card_fact(&m, "c", "i").is_none());
        // Localização.
        let mut m = wa::Message::default();
        let mut l = wa::message::LocationMessage::default();
        l.degrees_latitude = Some(-23.5505);
        l.degrees_longitude = Some(-46.6333);
        l.name = Some("Sé".into());
        m.location_message = waproto::protobuf::MessageField::some(l);
        let Some(SyncFact::Card {
            card: Card::Location(p),
            ..
        }) = card_fact(&m, "c", "i")
        else {
            panic!("esperava localização");
        };
        assert_eq!((p.lat_e6, p.lng_e6), (-23_550_500, -46_633_300));
    }

    #[test]
    fn classify_text_media_and_control() {
        assert_eq!(
            classify(&text_msg("oi")),
            Some((MessageKind::Text, Some("oi".into())))
        );

        let mut img = wa::Message::default();
        let mut im = wa::message::ImageMessage::default();
        im.caption = Some("praia".into());
        img.image_message = waproto::protobuf::MessageField::some(im);
        assert_eq!(
            classify(&img),
            Some((MessageKind::Image, Some("praia".into())))
        );

        let mut voice = wa::Message::default();
        let mut au = wa::message::AudioMessage::default();
        au.ptt = Some(true);
        voice.audio_message = waproto::protobuf::MessageField::some(au);
        assert_eq!(classify(&voice), Some((MessageKind::VoiceNote, None)));

        let mut reaction = wa::Message::default();
        reaction.reaction_message =
            waproto::protobuf::MessageField::some(wa::message::ReactionMessage::default());
        assert_eq!(
            classify(&reaction),
            None,
            "reação não vira mensagem na lista"
        );
        assert_eq!(classify(&wa::Message::default()), None);
    }

    #[test]
    fn history_conversation_becomes_facts() {
        let mut h = wa::HistorySync::default();
        let mut c = wa::Conversation::default();
        c.id = "5511900000001:3@s.whatsapp.net".into();
        c.conversation_timestamp = Some(1_700_000_000);
        c.unread_count = Some(2);
        c.pinned = Some(1_700_000_100);
        c.archived = Some(false);
        let mut hm = wa::HistorySyncMsg::default();
        let mut w = wa::WebMessageInfo::default();
        let mut key = wa::MessageKey::default();
        key.id = Some("ABC".into());
        key.from_me = Some(false);
        w.key = waproto::protobuf::MessageField::some(key);
        w.message = waproto::protobuf::MessageField::some(text_msg("olá"));
        w.message_timestamp = Some(1_700_000_050);
        // Reação desta conta e favorita, que o histórico traz junto (Fase 14b).
        let mut r = wa::Reaction::default();
        let mut rk = wa::MessageKey::default();
        rk.from_me = Some(true);
        r.key = waproto::protobuf::MessageField::some(rk);
        r.text = Some("👍".into());
        r.sender_timestamp_ms = Some(1_700_000_060_000);
        w.reactions.push(r);
        w.starred = Some(true);
        hm.message = waproto::protobuf::MessageField::some(w);
        c.messages.push(hm);
        h.conversations.push(c);
        let mut p = wa::Pushname::default();
        p.id = Some("5511900000001@s.whatsapp.net".into());
        p.pushname = Some("Ana".into());
        h.pushnames.push(p);

        let facts = history_facts(&h);
        let chat = "5511900000001@s.whatsapp.net";
        assert!(facts.contains(&SyncFact::UnreadHint {
            chat: chat.into(),
            count: 2,
            at_ms: 1_700_000_000_000
        }));
        assert!(facts.contains(&SyncFact::Pinned {
            chat: chat.into(),
            pinned: true,
            at_ms: 1_700_000_100_000
        }));
        assert!(facts.iter().any(|f| matches!(f, SyncFact::Message(m) if m.id == "ABC" && m.ts_ms == 1_700_000_050_000 && m.chat == chat)));
        assert!(facts.contains(&SyncFact::Reaction {
            chat: chat.into(),
            target_id: "ABC".into(),
            reactor: "me".into(),
            emoji: Some("👍".into()),
            at_ms: 1_700_000_060_000
        }));
        assert!(facts.contains(&SyncFact::Starred {
            chat: chat.into(),
            id: "ABC".into(),
            starred: true,
            at_ms: 1
        }));
        assert!(
            facts
                .iter()
                .any(|f| matches!(f, SyncFact::PushName { name, .. } if name == "Ana"))
        );
    }

    #[test]
    fn strip_device_keeps_user_and_server() {
        assert_eq!(
            strip_device("5511:12@s.whatsapp.net"),
            "5511@s.whatsapp.net"
        );
        assert_eq!(strip_device("120363@g.us"), "120363@g.us");
    }

    /// zlib sem compressão (blocos "stored"), suficiente para montar um bloco de histórico no teste.
    fn zlib_stored(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0x78, 0x01];
        let chunks: Vec<&[u8]> = if data.is_empty() {
            vec![&[][..]]
        } else {
            data.chunks(65_535).collect()
        };
        for (i, c) in chunks.iter().enumerate() {
            out.push(u8::from(i + 1 == chunks.len()));
            let n = u16::try_from(c.len()).unwrap();
            out.extend_from_slice(&n.to_le_bytes());
            out.extend_from_slice(&(!n).to_le_bytes());
            out.extend_from_slice(c);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for &x in data {
            a = (a + u32::from(x)) % 65_521;
            b = (b + a) % 65_521;
        }
        out.extend_from_slice(&((b << 16) | a).to_be_bytes());
        out
    }

    #[test]
    fn kept_history_chunk_is_readable_again() {
        use waproto::protobuf::Message as _;
        let mut h = wa::HistorySync::default();
        let mut c = wa::Conversation::default();
        c.id = "5511900000001@s.whatsapp.net".into();
        c.name = Some("Ana".into());
        c.conversation_timestamp = Some(1_700_000_000);
        h.conversations.push(c);
        let mut m = wa::PhoneNumberToLIDMapping::default();
        m.pn_jid = Some("5511900000002@s.whatsapp.net".into());
        m.lid_jid = Some("100000099999999@lid".into());
        h.phone_number_to_lid_mappings.push(m);
        let (facts, map) = kept_history(zlib_stored(&h.encode_to_vec())).unwrap();
        assert!(
            facts
                .iter()
                .any(|f| matches!(f, SyncFact::ChatSeen { name: Some(n), .. } if n == "Ana"))
        );
        assert_eq!(
            map.get("100000099999999@lid").map(String::as_str),
            Some("5511900000002@s.whatsapp.net")
        );
        assert!(kept_history(b"lixo".to_vec()).is_none());
    }

    #[test]
    fn history_lid_conversation_uses_phone_and_keeps_sent_status() {
        let mut h = wa::HistorySync::default();
        let mut c = wa::Conversation::default();
        c.id = "100000012345678@lid".into();
        c.pn_jid = Some("5511900000001@s.whatsapp.net".into());
        c.conversation_timestamp = Some(1_700_000_000);
        let mut hm = wa::HistorySyncMsg::default();
        let mut w = wa::WebMessageInfo::default();
        let mut key = wa::MessageKey::default();
        key.id = Some("MINHA".into());
        key.from_me = Some(true);
        w.key = waproto::protobuf::MessageField::some(key);
        w.message = waproto::protobuf::MessageField::some(text_msg("enviada"));
        w.message_timestamp = Some(1_700_000_010);
        w.status = Some(wa::web_message_info::Status::READ);
        hm.message = waproto::protobuf::MessageField::some(w);
        c.messages.push(hm);
        h.conversations.push(c);
        let mut m = wa::PhoneNumberToLIDMapping::default();
        m.lid_jid = Some("100000099999999@lid".into());
        m.pn_jid = Some("5511900000002@s.whatsapp.net".into());
        h.phone_number_to_lid_mappings.push(m);

        let facts = history_facts(&h);
        let chat = "5511900000001@s.whatsapp.net";
        assert!(
            facts
                .iter()
                .all(|f| !format!("{:?}", lid_jids(&mut [f.clone()])).contains("@lid")),
            "nenhuma conversa fica no LID quando o número é conhecido"
        );
        assert!(facts.contains(&SyncFact::Status {
            chat: chat.into(),
            id: "MINHA".into(),
            status: MessageStatus::Read,
        }));
        let map = history_lid_map(&h);
        assert_eq!(
            map.get("100000099999999@lid").map(String::as_str),
            Some("5511900000002@s.whatsapp.net")
        );
    }

    #[test]
    fn lid_jids_are_rewritten_to_phone() {
        let lid = "100000099999999@lid".to_owned();
        let pn = "5511900000002@s.whatsapp.net".to_owned();
        let mut facts = vec![
            SyncFact::Message(MessageRecord {
                quoted: None,
                chat: "120363000000000001@g.us".into(),
                id: "G1".into(),
                sender: Some(lid.clone()),
                from_me: false,
                ts_ms: 1,
                kind: MessageKind::Text,
                text: None,
            }),
            SyncFact::PushName {
                jid: lid.clone(),
                name: "Bia".into(),
                at_ms: 1,
            },
        ];
        assert_eq!(lid_jids(&mut facts), HashSet::from([lid.clone()]));
        rewrite_jids(&mut facts, &HashMap::from([(lid, pn.clone())]));
        assert!(
            matches!(&facts[0], SyncFact::Message(m) if m.sender.as_deref() == Some(pn.as_str()))
        );
        assert!(matches!(&facts[1], SyncFact::PushName { jid, .. } if *jid == pn));
    }

    fn receipt(chat: &str, group: bool, t: wacore::types::presence::ReceiptType) -> Vec<SyncFact> {
        let chat: whatsapp_rust::prelude::Jid = chat.parse().unwrap();
        let r = whatsapp_rust::types::events::Receipt::builder()
            .source(wacore::types::message::MessageSource {
                chat: chat.clone(),
                sender: chat,
                is_group: group,
                ..Default::default()
            })
            .message_ids(vec!["A1".into(), "A2".into()])
            .timestamp(wacore::time::from_millis_or_now(1_700_000_000_000))
            .r#type(t)
            .offline(false)
            .build();
        receipt_facts(&r)
    }

    #[test]
    fn receipts_become_delivery_status() {
        use wacore::types::presence::ReceiptType as T;
        let chat = "5511900000001@s.whatsapp.net";
        assert_eq!(
            receipt(chat, false, T::Read),
            vec![
                SyncFact::Status {
                    chat: chat.into(),
                    id: "A1".into(),
                    status: MessageStatus::Read
                },
                SyncFact::Status {
                    chat: chat.into(),
                    id: "A2".into(),
                    status: MessageStatus::Read
                },
            ]
        );
        assert_eq!(
            receipt(chat, false, T::ReadSelf),
            vec![SyncFact::MarkedRead {
                chat: chat.into(),
                read: true,
                at_ms: 1_700_000_000_000
            }],
            "lida em outro aparelho desta conta"
        );
        // Grupo: um recibo por participante; o estado da mensagem é o agregado (C13).
        let g = receipt("120363000000000001@g.us", true, T::Read);
        assert_eq!(g.len(), 2);
        assert!(g.iter().all(|f| matches!(f, SyncFact::GroupReceipt { status: MessageStatus::Read, participant, .. } if participant == "120363000000000001@g.us")));
        assert!(receipt(chat, false, T::Retry).is_empty());
    }

    fn stub(
        id: &str,
        t: wa::web_message_info::StubType,
        participant: Option<&str>,
        params: &[&str],
    ) -> wa::WebMessageInfo {
        let mut w = wa::WebMessageInfo::default();
        let mut key = wa::MessageKey::default();
        key.id = Some(id.into());
        key.from_me = Some(false);
        key.participant = participant.map(str::to_owned);
        w.key = waproto::protobuf::MessageField::some(key);
        w.message_stub_type = Some(t);
        w.message_stub_parameters = params.iter().map(|p| (*p).to_owned()).collect();
        w.message_timestamp = Some(1_700_000_000);
        w
    }

    #[test]
    fn group_history_stubs_become_system_lines() {
        use wa::web_message_info::StubType as S;
        let g = "120363000000000001@g.us";
        let ana = "5511900000001@s.whatsapp.net";
        let me = "5511999999999@s.whatsapp.net";
        let add = system_from_history(
            &stub(
                "S1",
                S::GROUP_PARTICIPANT_ADD,
                Some("5511900000001:2@s.whatsapp.net"),
                &[me],
            ),
            g,
        )
        .unwrap();
        assert_eq!(add.kind, MessageKind::System);
        assert_eq!(add.ts_ms, 1_700_000_000_000);
        let mut facts = vec![SyncFact::Message(add)];
        mark_me(&mut facts, &[me.to_owned()]);
        let SyncFact::Message(m) = &facts[0] else {
            unreachable!()
        };
        let ev = SystemEvent::decode(m.text.as_deref().unwrap()).unwrap();
        assert_eq!(ev.op, SystemOp::Add);
        assert_eq!(ev.actor.as_deref(), Some(ana));
        assert_eq!(ev.targets, ["me"]);
        assert_eq!(ev.render(|_| "Ana".into()), "Ana adicionou você");

        let subj = system_from_history(
            &stub("S2", S::GROUP_CHANGE_SUBJECT, Some(ana), &["Família"]),
            g,
        )
        .unwrap();
        let ev = SystemEvent::decode(subj.text.as_deref().unwrap()).unwrap();
        assert_eq!(
            (ev.op, ev.value.as_deref()),
            (SystemOp::Subject, Some("Família"))
        );
        let ann = system_from_history(&stub("S3", S::GROUP_CHANGE_ANNOUNCE, Some(ana), &["on"]), g)
            .unwrap();
        assert_eq!(
            SystemEvent::decode(ann.text.as_deref().unwrap())
                .unwrap()
                .op,
            SystemOp::Announce
        );
        // Fora de grupo, ou tipo não tratado: nada.
        assert!(
            system_from_history(&stub("S4", S::GROUP_PARTICIPANT_ADD, Some(ana), &[me]), ana)
                .is_none()
        );
        assert!(system_from_history(&stub("S5", S::GROUP_BOUNCED, Some(ana), &[]), g).is_none());
    }

    #[test]
    fn system_lines_get_phone_numbers_for_lids() {
        let g = "120363000000000001@g.us";
        let ev = SystemEvent {
            op: SystemOp::Remove,
            actor: Some("111@lid".into()),
            targets: vec!["222@lid".into()],
            value: None,
        };
        let mut facts = vec![SyncFact::Message(MessageRecord {
            quoted: None,
            chat: g.into(),
            id: "X".into(),
            from_me: false,
            sender: Some("111@lid".into()),
            ts_ms: 1,
            kind: MessageKind::System,
            text: Some(ev.encode()),
        })];
        let lids = lid_jids(&mut facts);
        assert!(lids.contains("111@lid") && lids.contains("222@lid"));
        let map: HashMap<String, String> = [
            (
                "111@lid".to_owned(),
                "5511900000001@s.whatsapp.net".to_owned(),
            ),
            (
                "222@lid".to_owned(),
                "5511900000002@s.whatsapp.net".to_owned(),
            ),
        ]
        .into();
        rewrite_jids(&mut facts, &map);
        let SyncFact::Message(m) = &facts[0] else {
            unreachable!()
        };
        let back = SystemEvent::decode(m.text.as_deref().unwrap()).unwrap();
        assert_eq!(back.actor.as_deref(), Some("5511900000001@s.whatsapp.net"));
        assert_eq!(back.targets, ["5511900000002@s.whatsapp.net"]);
    }

    #[test]
    fn mentions_come_from_context_info() {
        let mut ctx = wa::ContextInfo::default();
        ctx.mentioned_jid = vec![
            "5511900000001:4@s.whatsapp.net".into(),
            "123456@lid".into(),
            "".into(),
        ];
        let mut ext = wa::message::ExtendedTextMessage::default();
        ext.text = Some("oi @5511900000001 e @123456".into());
        ext.context_info = waproto::protobuf::MessageField::some(ctx);
        let mut msg = wa::Message::default();
        msg.extended_text_message = waproto::protobuf::MessageField::some(ext);
        let ms = mentions_of(&msg);
        assert_eq!(ms.len(), 2);
        assert_eq!(
            (ms[0].token.as_str(), ms[0].jid.as_str()),
            ("5511900000001", "5511900000001@s.whatsapp.net")
        );
        assert_eq!(
            (ms[1].token.as_str(), ms[1].jid.as_str()),
            ("123456", "123456@lid")
        );
        assert!(mentions_of(&text_msg("sem menção")).is_empty());
        // Menção a todos: o campo `nonJidMentions` vira a menção "all".
        let mut all = text_msg("@all reunião");
        let mut ctx = waproto::whatsapp::ContextInfo::default();
        ctx.non_jid_mentions = Some(1);
        all.extended_text_message = waproto::protobuf::MessageField::some({
            let mut e = waproto::whatsapp::message::ExtendedTextMessage::default();
            e.text = Some("@all reunião".into());
            e.context_info = waproto::protobuf::MessageField::some(ctx);
            e
        });
        all.conversation = None;
        let ms = mentions_of(&all);
        assert_eq!(
            (ms.len(), ms[0].token.as_str(), ms[0].jid.as_str()),
            (1, "all", "all")
        );
    }

    #[test]
    fn status_receipts_and_style() {
        use wacore::types::presence::ReceiptType as T;
        // "Visto" em outro aparelho desta conta e quem viu um status meu.
        let seen = receipt(STATUS_CHAT, false, T::ReadSelf);
        assert_eq!(
            seen,
            vec![
                SyncFact::StatusViewed { id: "A1".into() },
                SyncFact::StatusViewed { id: "A2".into() }
            ]
        );
        let viewers = receipt(STATUS_CHAT, false, T::Read);
        assert!(viewers.iter().all(|f| matches!(f, SyncFact::GroupReceipt { chat, status: MessageStatus::Read, .. } if chat == STATUS_CHAT)));
        assert!(receipt(STATUS_CHAT, false, T::Delivered).is_empty());
        // Cor de fundo e fonte do status de texto.
        let mut ext = wa::message::ExtendedTextMessage::default();
        ext.text = Some("oi".into());
        ext.background_argb = Some(0xFF2F7D4F);
        let mut msg = wa::Message::default();
        msg.extended_text_message = waproto::protobuf::MessageField::some(ext);
        assert_eq!(
            status_style(&msg, "S1"),
            Some(SyncFact::StatusStyle {
                id: "S1".into(),
                background: 0xFF2F7D4F,
                font: 0
            })
        );
        assert!(status_style(&text_msg("sem cor"), "S2").is_none());
    }
}
