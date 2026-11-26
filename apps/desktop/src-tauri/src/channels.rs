//! Canais (Fase 8b, H01–H06): seguidos, publicações, seguir pelo link, deixar de seguir, silenciar e reagir.

use ponte_core_domain::channel::{ChannelInfo, channel_code};
use ponte_core_domain::chat::SyncFact;
use ponte_sync::{ChannelPostView, ChannelView};
use ponte_wa_adapter::{EngineError, now_ms};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_specta::Event as _;

use crate::Core;
use crate::ipc::{ChatsChangedEvent, engine, with_db};
use crate::limits::{CHANNEL_FOLLOW_DAY, GROUP_FETCH_MINUTE, too_fast};

fn is_channel(jid: &str) -> Result<(), String> {
    if jid.ends_with("@newsletter") && ponte_core_domain::Jid::parse(jid).is_ok() {
        Ok(())
    } else {
        Err(EngineError::InvalidChat.to_string())
    }
}

/// Canais seguidos (H01). Com `refresh`, busca no servidor antes (o que deixou de ser seguido em outro aparelho
/// sai da lista).
#[tauri::command]
#[specta::specta]
pub(crate) async fn list_channels(
    app: AppHandle,
    core: State<'_, Core>,
    refresh: bool,
) -> Result<Vec<ChannelView>, String> {
    if refresh && GROUP_FETCH_MINUTE.take(now_ms()).is_ok() {
        match engine(&core).await?.channels().await {
            Ok(list) => {
                let now = now_ms();
                with_db(&core, move |c| {
                    let before = ponte_sync::list_channels(c)?;
                    let mut facts: Vec<SyncFact> = before
                        .iter()
                        .filter(|v| !list.iter().any(|x| x.jid == v.jid))
                        .map(|v| SyncFact::ChannelLeft {
                            chat: v.jid.clone(),
                            at_ms: now,
                        })
                        .collect();
                    facts.extend(list.into_iter().map(SyncFact::Channel));
                    ponte_sync::apply(c, &facts)
                })
                .await?;
                let _ = ChatsChangedEvent.emit(&app);
            }
            Err(EngineError::Offline | EngineError::NotRunning) => {}
            Err(e) => tracing::debug!(erro = %e, "lista de canais não atualizada"),
        }
    }
    with_db(&core, ponte_sync::list_channels).await
}

/// Publicações do canal (H01). `older`: busca as anteriores às já guardadas; senão, as mais recentes. Sem conexão,
/// mostra o que está guardado. Abrir marca o canal como lido.
#[tauri::command]
#[specta::specta]
pub(crate) async fn channel_posts(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    older: bool,
) -> Result<Vec<ChannelPostView>, String> {
    is_channel(&jid)?;
    let j = jid.clone();
    let before = if older {
        with_db(&core, move |c| ponte_sync::oldest_server_id(c, &j)).await?
    } else {
        None
    };
    if !older || before.is_some() {
        match engine(&core).await?.channel_posts(&jid, before, 30).await {
            Ok(facts) => {
                with_db(&core, move |c| ponte_sync::apply(c, &facts)).await?;
                let _ = ChatsChangedEvent.emit(&app);
            }
            Err(EngineError::Offline | EngineError::NotRunning) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    let j = jid.clone();
    with_db(&core, move |c| {
        ponte_sync::apply(
            c,
            &[SyncFact::MarkedRead {
                chat: j.clone(),
                read: true,
                at_ms: now_ms(),
            }],
        )?;
        ponte_sync::channel_posts(c, &j, None, 500)
    })
    .await
}

/// Canal de um link, antes de seguir.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct ChannelPreview {
    pub jid: String,
    pub name: String,
    pub description: Option<String>,
    pub followers: f64,
    pub verified: bool,
    pub following: bool,
}

fn preview_of(i: &ChannelInfo) -> ChannelPreview {
    use ponte_core_domain::channel::ChannelRole as R;
    ChannelPreview {
        jid: i.jid.clone(),
        name: i.name.clone(),
        description: i.description.clone(),
        followers: i.followers as f64,
        verified: i.verified,
        following: matches!(i.role, R::Follower | R::Admin | R::Owner),
    }
}

/// Mostra o canal de um link `whatsapp.com/channel/…` (H02).
#[tauri::command]
#[specta::specta]
pub(crate) async fn channel_preview(
    core: State<'_, Core>,
    link: String,
) -> Result<ChannelPreview, String> {
    let code = channel_code(&link).ok_or("isso não parece um link de canal")?;
    GROUP_FETCH_MINUTE
        .take(now_ms())
        .map_err(|w| too_fast("Consultas de canal", w))?;
    let i = engine(&core)
        .await?
        .channel_preview(&code)
        .await
        .map_err(|e| match e {
            EngineError::Forbidden => "canal não encontrado ou link inválido".to_owned(),
            other => other.to_string(),
        })?;
    Ok(preview_of(&i))
}

/// Seguir um canal (H02).
#[tauri::command]
#[specta::specta]
pub(crate) async fn follow_channel(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
) -> Result<(), String> {
    is_channel(&jid)?;
    CHANNEL_FOLLOW_DAY
        .take(now_ms())
        .map_err(|w| too_fast("Canais seguidos", w))?;
    let i = engine(&core)
        .await?
        .follow_channel(&jid)
        .await
        .map_err(|e| e.to_string())?;
    with_db(&core, move |c| {
        ponte_sync::apply(c, &[SyncFact::Channel(i)])
    })
    .await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(())
}

/// Deixar de seguir (H02).
#[tauri::command]
#[specta::specta]
pub(crate) async fn unfollow_channel(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
) -> Result<(), String> {
    is_channel(&jid)?;
    engine(&core)
        .await?
        .unfollow_channel(&jid)
        .await
        .map_err(|e| e.to_string())?;
    with_db(&core, move |c| {
        ponte_sync::apply(
            c,
            &[SyncFact::ChannelLeft {
                chat: jid,
                at_ms: now_ms(),
            }],
        )
    })
    .await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(())
}

/// Silenciar as atualizações do canal (H06).
#[tauri::command]
#[specta::specta]
pub(crate) async fn mute_channel(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    muted: bool,
) -> Result<(), String> {
    is_channel(&jid)?;
    let eng = engine(&core).await?;
    eng.mute_channel(&jid, muted)
        .await
        .map_err(|e| e.to_string())?;
    if let Ok(list) = eng.channels().await {
        with_db(&core, move |c| {
            ponte_sync::apply(
                c,
                &list.into_iter().map(SyncFact::Channel).collect::<Vec<_>>(),
            )
        })
        .await?;
    }
    let _ = ChatsChangedEvent.emit(&app);
    Ok(())
}

/// Reagir a uma publicação (H04); emoji vazio remove.
#[tauri::command]
#[specta::specta]
pub(crate) async fn react_channel(
    core: State<'_, Core>,
    jid: String,
    id: String,
    emoji: String,
) -> Result<(), String> {
    is_channel(&jid)?;
    if emoji.chars().count() > 16 {
        return Err("reação inválida".into());
    }
    let j = jid.clone();
    let sid = with_db(&core, move |c| ponte_sync::channel_server_id(c, &j, &id))
        .await?
        .ok_or("publicação sem número no servidor; abra o canal de novo")?;
    engine(&core)
        .await?
        .react_channel(&jid, sid, &emoji)
        .await
        .map_err(|e| e.to_string())
}
