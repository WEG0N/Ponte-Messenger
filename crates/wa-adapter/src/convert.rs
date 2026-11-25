//! Conversão de mensagens, histórico e app-state do whatsapp-rust para [`SyncFact`]s (camada anti-corrupção).
//! Funções puras: testáveis com protos montados à mão, sem rede.

use std::collections::{HashMap, HashSet};

use ponte_core_domain::chat::{
    MediaRef, MessageKind, MessageRecord, MessageStatus, Mute, Quote, SyncFact,
};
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
        // Enquete, ou um tipo que esta versão ainda não classifica (sem fato).
        let p = b
            .poll_creation_message
            .as_option()
            .or(b.poll_creation_message_v3.as_option())?;
        (MessageKind::Poll, text(p.name.as_deref()))
    };
    Some(r)
}

/// Mensagem ao vivo (via gancho de durabilidade) → fatos: a mensagem e o nome do autor.
pub(crate) fn from_inbound(m: &InboundMessage, own: &[String]) -> Vec<SyncFact> {
    let info = &m.info;
    let chat = strip_device(&info.source.chat.to_string());
    let sender = strip_device(&info.source.sender.to_string());
    let ts_ms = info.timestamp.as_millis();
    if let Some(f) = control_fact(&m.message, &chat, &sender, info.source.is_from_me, ts_ms) {
        return vec![f];
    }
    let Some((kind, text)) = classify(&m.message) else {
        return vec![];
    };
    let quoted = quote_of(&m.message, &chat, own);
    let media = media_of(&m.message);
    let forwarded = m
        .message
        .context_info()
        .is_some_and(|c| c.is_forwarded == Some(true));
    let mut out = vec![SyncFact::Message(MessageRecord {
        sender: info.source.is_group.then(|| sender.clone()),
        id: info.id.to_string(),
        from_me: info.source.is_from_me,
        ts_ms,
        kind,
        text,
        chat: chat.clone(),
        quoted,
    })];
    if forwarded {
        out.push(SyncFact::Forwarded {
            chat: chat.clone(),
            id: info.id.to_string(),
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

/// Mídia da mensagem (imagem, vídeo, áudio, voz, documento, figurinha). Visualização única nunca é guardada (C16).
pub(crate) fn media_of(msg: &wa::Message) -> Option<MediaRef> {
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
            media_key: key.clone().filter(|k| !k.is_empty())?,
            file_enc_sha256: enc.clone()?,
            file_sha256: sha.clone()?,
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
    if let Some(m) = b.video_message.as_option() {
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
                .and_then(|w| from_history_message(w, &chat))
            {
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
        return vec![];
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

/// JIDs `@lid` citados nos fatos (conversa, autor, contato), para resolver o número antes de gravar.
pub(crate) fn lid_jids(facts: &[SyncFact]) -> HashSet<String> {
    let mut out = HashSet::new();
    for f in facts {
        for_each_jid(f, |j| {
            if j.ends_with("@lid") {
                out.insert(j.to_owned());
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
    let sub = |j: &mut String| {
        if let Some(pn) = map.get(j.as_str()) {
            j.clone_from(pn);
        }
    };
    for f in facts {
        match f {
            SyncFact::Message(m) => {
                sub(&mut m.chat);
                if let Some(s) = m.sender.as_mut() {
                    sub(s);
                }
            }
            SyncFact::ChatSeen { chat, .. }
            | SyncFact::UnreadHint { chat, .. }
            | SyncFact::Status { chat, .. }
            | SyncFact::SendFailed { chat, .. }
            | SyncFact::Pinned { chat, .. }
            | SyncFact::Archived { chat, .. }
            | SyncFact::Muted { chat, .. }
            | SyncFact::MarkedRead { chat, .. }
            | SyncFact::ChatDeleted { chat, .. }
            | SyncFact::ChatCleared { chat, .. } => sub(chat),
            SyncFact::ContactName { jid, .. }
            | SyncFact::PushName { jid, .. }
            | SyncFact::AvatarChanged { jid } => sub(jid),
            SyncFact::Reaction { chat, reactor, .. } => {
                sub(chat);
                sub(reactor);
            }
            SyncFact::Edited { chat, .. }
            | SyncFact::Media { chat, .. }
            | SyncFact::Forwarded { chat, .. }
            | SyncFact::Revoked { chat, .. }
            | SyncFact::DeletedForMe { chat, .. }
            | SyncFact::Starred { chat, .. } => sub(chat),
        }
    }
}

fn for_each_jid(f: &SyncFact, mut visit: impl FnMut(&str)) {
    match f {
        SyncFact::Message(m) => {
            visit(&m.chat);
            if let Some(s) = &m.sender {
                visit(s);
            }
        }
        SyncFact::ChatSeen { chat, .. }
        | SyncFact::UnreadHint { chat, .. }
        | SyncFact::Status { chat, .. }
        | SyncFact::SendFailed { chat, .. }
        | SyncFact::Pinned { chat, .. }
        | SyncFact::Archived { chat, .. }
        | SyncFact::Muted { chat, .. }
        | SyncFact::MarkedRead { chat, .. }
        | SyncFact::ChatDeleted { chat, .. }
        | SyncFact::ChatCleared { chat, .. } => visit(chat),
        SyncFact::ContactName { jid, .. }
        | SyncFact::PushName { jid, .. }
        | SyncFact::AvatarChanged { jid } => visit(jid),
        SyncFact::Reaction { chat, reactor, .. } => {
            visit(chat);
            visit(reactor);
        }
        SyncFact::Edited { chat, .. }
        | SyncFact::Media { chat, .. }
        | SyncFact::Forwarded { chat, .. }
        | SyncFact::Revoked { chat, .. }
        | SyncFact::DeletedForMe { chat, .. }
        | SyncFact::Starred { chat, .. } => visit(chat),
    }
}

/// Eventos de app-state (ações feitas no celular ou em outro dispositivo) → fatos.
pub(crate) fn app_state_facts(ev: &Event) -> Vec<SyncFact> {
    fn at(ts: &whatsapp_rust::Timestamp, action: &Option<whatsapp_rust::Timestamp>) -> i64 {
        action.unwrap_or(*ts).as_millis()
    }
    let f = match ev {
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

    fn text_msg(t: &str) -> wa::Message {
        let mut m = wa::Message::default();
        m.conversation = Some(t.into());
        m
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
        img.image_message = buffa::MessageField::some(im);
        assert_eq!(
            classify(&img),
            Some((MessageKind::Image, Some("praia".into())))
        );

        let mut voice = wa::Message::default();
        let mut au = wa::message::AudioMessage::default();
        au.ptt = Some(true);
        voice.audio_message = buffa::MessageField::some(au);
        assert_eq!(classify(&voice), Some((MessageKind::VoiceNote, None)));

        let mut reaction = wa::Message::default();
        reaction.reaction_message =
            buffa::MessageField::some(wa::message::ReactionMessage::default());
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
        w.key = buffa::MessageField::some(key);
        w.message = buffa::MessageField::some(text_msg("olá"));
        w.message_timestamp = Some(1_700_000_050);
        hm.message = buffa::MessageField::some(w);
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
        w.key = buffa::MessageField::some(key);
        w.message = buffa::MessageField::some(text_msg("enviada"));
        w.message_timestamp = Some(1_700_000_010);
        w.status = Some(wa::web_message_info::Status::READ);
        hm.message = buffa::MessageField::some(w);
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
                .all(|f| !format!("{:?}", lid_jids(std::slice::from_ref(f))).contains("@lid")),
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
        assert_eq!(lid_jids(&facts), HashSet::from([lid.clone()]));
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
        assert!(
            receipt("120363000000000001@g.us", true, T::Read).is_empty(),
            "grupo: agregado depende dos participantes (Fase 8)"
        );
        assert!(receipt(chat, false, T::Retry).is_empty());
    }
}
