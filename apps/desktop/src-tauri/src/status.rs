//! Status (Fase 9, I01–I09): ver, marcar como visto, responder, reagir, silenciar, publicar, apagar e quem viu.
//!
//! Quem recebe um status publicado aqui é calculado no núcleo a partir da privacidade sincronizada do celular
//! (`ponte_core_domain::status::recipients`); sem a privacidade conhecida, nada é publicado.

use ponte_core_domain::chat::{MessageKind, MessageRecord, Quote, SyncFact};
use ponte_core_domain::status::{STATUS_TEXT_MAX, StatusAudience, recipients};
use ponte_sync::{STATUS_CHAT, StatusOverview};
use ponte_wa_adapter::{EngineError, ReadMark, StatusPost, now_ms};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_specta::Event as _;

use crate::Core;
use crate::ipc::{ChatsChangedEvent, engine, with_db};
use crate::limits::{STATUS_POST_DAY, too_fast};

/// Status das últimas 24 horas (I01).
#[tauri::command]
#[specta::specta]
pub(crate) async fn status_overview(core: State<'_, Core>) -> Result<StatusOverview, String> {
    with_db(&core, |c| ponte_sync::status_overview(c, now_ms())).await
}

/// Privacidade do status para a interface (I06): o texto, o modo e as pessoas da lista.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct StatusPrivacyView {
    pub label: String,
    /// "contacts", "except", "only" ou "other" (modo do celular que o Ponte não muda).
    pub mode: String,
    pub jids: Vec<String>,
}

impl From<&StatusAudience> for StatusPrivacyView {
    fn from(a: &StatusAudience) -> Self {
        let (mode, jids) = match a {
            StatusAudience::Contacts => ("contacts", vec![]),
            StatusAudience::Except(j) => ("except", j.clone()),
            StatusAudience::Only(j) => ("only", j.clone()),
            StatusAudience::Unsupported => ("other", vec![]),
        };
        Self {
            label: a.label(),
            mode: mode.into(),
            jids,
        }
    }
}

/// Quem vê meus status, como o celular sincronizou (I06). `None`: ainda não veio do celular.
#[tauri::command]
#[specta::specta]
pub(crate) async fn status_privacy(
    core: State<'_, Core>,
) -> Result<Option<StatusPrivacyView>, String> {
    Ok(engine(&core)
        .await?
        .status_audience()
        .await
        .map_err(|e| e.to_string())?
        .as_ref()
        .map(StatusPrivacyView::from))
}

/// Muda quem vê meus status (I06): "contacts", "except" (todos os contatos menos `jids`) ou "only" (só `jids`).
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_status_privacy(
    core: State<'_, Core>,
    mode: String,
    jids: Vec<String>,
) -> Result<StatusPrivacyView, String> {
    if jids.len() > 5_000
        || jids
            .iter()
            .any(|j| !j.ends_with("@s.whatsapp.net") || ponte_core_domain::Jid::parse(j).is_err())
    {
        return Err("contato inválido".into());
    }
    let audience = match mode.as_str() {
        "contacts" => StatusAudience::Contacts,
        "except" => StatusAudience::Except(jids),
        "only" if !jids.is_empty() => StatusAudience::Only(jids),
        "only" => return Err("escolha pelo menos um contato".into()),
        _ => return Err("opção de privacidade inválida".into()),
    };
    engine(&core)
        .await?
        .set_status_audience(&audience)
        .await
        .map_err(|e| e.to_string())?;
    Ok(StatusPrivacyView::from(&audience))
}

/// Status aberto na tela (I03): marca como visto aqui e manda o "visto" para quem postou.
#[tauri::command]
#[specta::specta]
pub(crate) async fn view_status(
    app: AppHandle,
    core: State<'_, Core>,
    id: String,
) -> Result<(), String> {
    let i = id.clone();
    let author = with_db(&core, move |c| {
        let a = ponte_sync::status_author(c, &i)?;
        ponte_sync::apply(c, &[SyncFact::StatusViewed { id: i.clone() }])?;
        Ok(a)
    })
    .await?;
    let _ = ChatsChangedEvent.emit(&app);
    if let Some((poster, _)) = author {
        let mark = [ReadMark {
            id,
            sender: Some(poster),
        }];
        // Sem conexão: fica visto só aqui (como as conversas).
        match engine(&core).await?.mark_read(STATUS_CHAT, &mark).await {
            Ok(()) | Err(EngineError::Offline | EngineError::NotRunning) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}

/// Responder a um status (I04): a resposta vai para a conversa com quem postou, citando o status.
#[tauri::command]
#[specta::specta]
pub(crate) async fn reply_status(
    app: AppHandle,
    core: State<'_, Core>,
    id: String,
    text: String,
) -> Result<String, String> {
    let body = text.trim_end().to_owned();
    if body.trim().is_empty() {
        return Err("mensagem vazia".into());
    }
    if body.chars().count() > crate::ipc::MAX_TEXT_CHARS {
        return Err("mensagem longa demais".into());
    }
    let i = id.clone();
    let (target, author) = with_db(&core, move |c| {
        Ok((
            ponte_sync::message_target(c, STATUS_CHAT, &i)?,
            ponte_sync::status_author(c, &i)?,
        ))
    })
    .await?;
    let (Some(t), Some((poster, _))) = (target, author) else {
        return Err("status não encontrado".into());
    };
    let mid = engine(&core)
        .await?
        .new_message_id()
        .await
        .map_err(|e| e.to_string())?;
    let (chat, m2) = (poster.clone(), mid.clone());
    with_db(&core, move |c| {
        let preview = t.body.clone().or_else(|| match t.kind {
            MessageKind::Image => Some("Foto".into()),
            MessageKind::Video => Some("Vídeo".into()),
            _ => None,
        });
        let quote = Quote {
            remote: None,
            id: t.id,
            sender: Some(poster),
            from_me: false,
            preview: preview.map(|p| p.chars().take(200).collect()),
            status: true,
        };
        ponte_sync::enqueue_text(c, &chat, &m2, &body, Some(quote), now_ms())
    })
    .await?;
    core.outbox_wake.notify_one();
    let _ = ChatsChangedEvent.emit(&app);
    Ok(mid)
}

/// Reagir a um status (I04).
#[tauri::command]
#[specta::specta]
pub(crate) async fn react_status(
    core: State<'_, Core>,
    id: String,
    emoji: String,
) -> Result<(), String> {
    if emoji.chars().count() > 16 {
        return Err("reação inválida".into());
    }
    let i = id.clone();
    let (poster, _) = with_db(&core, move |c| ponte_sync::status_author(c, &i))
        .await?
        .ok_or("status não encontrado")?;
    engine(&core)
        .await?
        .react_status(&poster, &id, &emoji)
        .await
        .map_err(|e| e.to_string())
}

/// Silenciar ou não os status de uma pessoa (I08).
#[tauri::command]
#[specta::specta]
pub(crate) async fn mute_status(
    core: State<'_, Core>,
    jid: String,
    muted: bool,
) -> Result<(), String> {
    if ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err(EngineError::InvalidChat.to_string());
    }
    engine(&core)
        .await?
        .mute_status(&jid, muted)
        .await
        .map_err(|e| e.to_string())
}

/// Destinatários de um status novo, pela privacidade do celular e pela agenda.
async fn audience(core: &Core) -> Result<Vec<String>, String> {
    let aud = engine(core)
        .await?
        .status_audience()
        .await
        .map_err(|e| e.to_string())?;
    let contacts = with_db(core, ponte_sync::address_book).await?;
    recipients(aud.as_ref(), &contacts).map_err(str::to_owned)
}

/// Publica um status de texto (I05) sobre a cor de fundo escolhida.
#[tauri::command]
#[specta::specta]
pub(crate) async fn post_text_status(
    app: AppHandle,
    core: State<'_, Core>,
    text: String,
    background: u32,
    font: i32,
) -> Result<(), String> {
    let text = text.trim().to_owned();
    if text.is_empty() {
        return Err("escreva alguma coisa".into());
    }
    if text.chars().count() > STATUS_TEXT_MAX {
        return Err(format!(
            "texto longo demais (máximo de {STATUS_TEXT_MAX} caracteres)"
        ));
    }
    let to = audience(&core).await?;
    STATUS_POST_DAY
        .take(now_ms())
        .map_err(|w| too_fast("Status publicados", w))?;
    let eng = engine(&core).await?;
    let id = eng.new_message_id().await.map_err(|e| e.to_string())?;
    let post = StatusPost::Text {
        text: text.clone(),
        background: background | 0xFF00_0000,
        font: font.clamp(0, 9),
    };
    eng.post_status(&id, &post, &to)
        .await
        .map_err(|e| e.to_string())?;
    with_db(&core, move |c| {
        ponte_sync::apply(
            c,
            &[
                SyncFact::Message(MessageRecord {
                    quoted: None,
                    chat: STATUS_CHAT.into(),
                    id: id.clone(),
                    sender: None,
                    from_me: true,
                    ts_ms: now_ms(),
                    kind: MessageKind::Text,
                    text: Some(text),
                }),
                SyncFact::StatusStyle {
                    id: id.clone(),
                    background: background | 0xFF00_0000,
                    font: font.clamp(0, 9),
                },
            ],
        )?;
        ponte_sync::record_status_sent(c, &id, &to)
    })
    .await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(())
}

/// Publica uma foto ou vídeo como status (I05), a partir de um arquivo já preparado.
#[tauri::command]
#[specta::specta]
pub(crate) async fn post_media_status(
    app: AppHandle,
    core: State<'_, Core>,
    prepared: crate::media::PreparedMedia,
    caption: Option<String>,
    thumbnail: Option<String>,
) -> Result<(), String> {
    use base64::Engine as _;
    if !matches!(prepared.kind, MessageKind::Image | MessageKind::Video) {
        return Err("status aceita só foto ou vídeo".into());
    }
    let dir = crate::media::media_dir(&core);
    if !crate::media::valid_file_name(&prepared.file) || !dir.join(&prepared.file).exists() {
        return Err("o arquivo preparado não existe mais".into());
    }
    let to = audience(&core).await?;
    STATUS_POST_DAY
        .take(now_ms())
        .map_err(|w| too_fast("Status publicados", w))?;
    let key = core
        .session
        .read()
        .await
        .key
        .clone()
        .ok_or("chave do banco indisponível")?;
    let (path, f) = (dir.join(&prepared.file), prepared.file.clone());
    let src = tauri::async_runtime::spawn_blocking(move || {
        ponte_security::media_file::EncFile::open(&path, &key, &f)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("o arquivo preparado não abriu: {e}"))?;
    let eng = engine(&core).await?;
    let mut media = eng
        .upload_media(prepared.kind, src, &dir)
        .await
        .map_err(|e| e.to_string())?;
    media.mimetype = Some(prepared.mimetype);
    media.thumbnail = thumbnail
        .as_deref()
        .map(|t| t.trim_start_matches("data:image/jpeg;base64,"))
        .and_then(|t| base64::engine::general_purpose::STANDARD.decode(t).ok())
        .filter(|t| t.len() <= 64 * 1024);
    let caption = caption
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty());
    publish_uploaded(&app, &core, to, media, caption, prepared.file).await
}

/// Publica a mídia já enviada ao servidor como status meu e guarda aqui (foto, vídeo ou voz).
async fn publish_uploaded(
    app: &AppHandle,
    core: &Core,
    to: Vec<String>,
    media: ponte_core_domain::chat::MediaRef,
    caption: Option<String>,
    file: String,
) -> Result<(), String> {
    let eng = engine(core).await?;
    let id = eng.new_message_id().await.map_err(|e| e.to_string())?;
    let post = StatusPost::Media {
        media: Box::new(media.clone()),
        caption: caption.clone(),
    };
    eng.post_status(&id, &post, &to)
        .await
        .map_err(|e| e.to_string())?;
    with_db(core, move |c| {
        ponte_sync::apply(
            c,
            &[
                SyncFact::Message(MessageRecord {
                    quoted: None,
                    chat: STATUS_CHAT.into(),
                    id: id.clone(),
                    sender: None,
                    from_me: true,
                    ts_ms: now_ms(),
                    kind: media.kind,
                    text: caption,
                }),
                SyncFact::Media {
                    chat: STATUS_CHAT.into(),
                    id: id.clone(),
                    media,
                },
            ],
        )?;
        ponte_sync::set_media_file(c, STATUS_CHAT, &id, &file)?;
        ponte_sync::record_status_sent(c, &id, &to)
    })
    .await?;
    let _ = ChatsChangedEvent.emit(app);
    Ok(())
}

/// Status de voz (I05): termina a gravação em andamento (a mesma das mensagens de voz) e publica.
#[tauri::command]
#[specta::specta]
pub(crate) async fn post_voice_status(app: AppHandle, core: State<'_, Core>) -> Result<(), String> {
    let rec = core
        .voice
        .lock()
        .map_err(|e| e.to_string())?
        .take()
        .ok_or("nenhuma gravação em andamento")?;
    if rec.seconds() < 1 {
        rec.discard();
        return Err("mensagem de voz curta demais".into());
    }
    let to = match audience(&core).await {
        Ok(to) => to,
        Err(e) => {
            rec.discard();
            return Err(e);
        }
    };
    if let Err(w) = STATUS_POST_DAY.take(now_ms()) {
        rec.discard();
        return Err(too_fast("Status publicados", w));
    }
    let done = tauri::async_runtime::spawn_blocking(move || rec.finish())
        .await
        .map_err(|e| e.to_string())??;
    let key = core
        .session
        .read()
        .await
        .key
        .clone()
        .ok_or("chave do banco indisponível")?;
    let dir = crate::media::media_dir(&core);
    let (path, f) = (dir.join(&done.file), done.file.clone());
    let src = tauri::async_runtime::spawn_blocking(move || {
        ponte_security::media_file::EncFile::open(&path, &key, &f)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("a gravação não abriu: {e}"))?;
    let mut media = engine(&core)
        .await?
        .upload_media(MessageKind::VoiceNote, src, &dir)
        .await
        .map_err(|e| e.to_string())?;
    media.mimetype = Some("audio/ogg; codecs=opus".into());
    media.duration_secs = Some(done.duration_secs);
    media.waveform = Some(done.waveform);
    publish_uploaded(&app, &core, to, media, None, done.file).await
}

/// Apaga um status meu para todos que o receberam.
#[tauri::command]
#[specta::specta]
pub(crate) async fn delete_status(
    app: AppHandle,
    core: State<'_, Core>,
    id: String,
) -> Result<(), String> {
    let i = id.clone();
    let (mine, sent) = with_db(&core, move |c| {
        let t = ponte_sync::message_target(c, STATUS_CHAT, &i)?;
        Ok((
            t.is_some_and(|t| t.from_me),
            ponte_sync::status_sent_to(c, &i)?,
        ))
    })
    .await?;
    if !mine {
        return Err("só dá para apagar status seus".into());
    }
    // Publicado em outro aparelho: a mesma privacidade de agora é a melhor aproximação da lista do envio.
    let to = match sent {
        Some(v) => v,
        None => audience(&core).await?,
    };
    engine(&core)
        .await?
        .revoke_status(&id, &to)
        .await
        .map_err(|e| e.to_string())?;
    with_db(&core, move |c| {
        ponte_sync::apply(
            c,
            &[SyncFact::Revoked {
                chat: STATUS_CHAT.into(),
                id,
                at_ms: now_ms(),
            }],
        )
    })
    .await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(())
}

/// Quem viu um status meu (I07).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct StatusViewers {
    pub names: Vec<String>,
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn status_viewers(
    core: State<'_, Core>,
    id: String,
) -> Result<StatusViewers, String> {
    let names = with_db(&core, move |c| ponte_sync::status_viewers(c, &id)).await?;
    Ok(StatusViewers { names })
}
