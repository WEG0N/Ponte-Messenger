//! Canais (Fase 8b, H01–H06): seguidos, publicações, seguir pelo link, deixar de seguir, silenciar e reagir.
//! Fase 14b (H05): criar, editar nome, descrição e foto, apagar e publicar texto ou enquete.

use ponte_core_domain::channel::{ChannelInfo, channel_code};
use ponte_core_domain::chat::SyncFact;
use ponte_sync::{ChannelPostView, ChannelView};
use ponte_wa_adapter::{EngineError, now_ms};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_specta::Event as _;

use crate::Core;
use crate::ipc::{ChatsChangedEvent, engine, with_db};
use crate::limits::{
    CHANNEL_CREATE_DAY, CHANNEL_FOLLOW_DAY, CHANNEL_POST_HOUR, CHANNEL_SEARCH_MINUTE,
    GROUP_FETCH_MINUTE, too_fast,
};

/// Maior nome de canal aceito (o app oficial corta em 100 caracteres).
const NAME_MAX: usize = 100;
/// Maior descrição de canal.
const DESCRIPTION_MAX: usize = 2048;
/// Maior publicação de texto.
const POST_MAX: usize = 65_536;

/// Nome do canal limpo, ou o motivo da recusa.
fn channel_name(name: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() {
        return Err("o canal precisa de um nome".into());
    }
    if n.chars().count() > NAME_MAX {
        return Err("nome longo demais (máximo de 100 caracteres)".into());
    }
    Ok(n.to_owned())
}

/// Descrição limpa (vazia vale: tira a descrição), ou o motivo da recusa.
fn channel_description(d: &str) -> Result<String, String> {
    let d = d.trim();
    if d.chars().count() > DESCRIPTION_MAX {
        return Err("descrição longa demais (máximo de 2048 caracteres)".into());
    }
    Ok(d.to_owned())
}

/// Grava o canal devolvido pelo servidor e avisa a interface.
async fn store_channel(
    app: &AppHandle,
    core: &State<'_, Core>,
    i: ChannelInfo,
) -> Result<(), String> {
    with_db(core, move |c| ponte_sync::apply(c, &[SyncFact::Channel(i)])).await?;
    let _ = ChatsChangedEvent.emit(app);
    Ok(())
}

/// Pesquisar canais no diretório (H03); com a busca vazia, os recomendados. Os que já sigo vêm marcados.
#[tauri::command]
#[specta::specta]
pub(crate) async fn search_channels(
    core: State<'_, Core>,
    query: String,
) -> Result<Vec<ChannelPreview>, String> {
    let query = query.trim().chars().take(100).collect::<String>();
    CHANNEL_SEARCH_MINUTE
        .take(now_ms())
        .map_err(|w| too_fast("Buscas de canais", w))?;
    let found = engine(&core)
        .await?
        .search_channels(&query)
        .await
        .map_err(|e| e.to_string())?;
    let mine: std::collections::HashSet<String> = with_db(&core, ponte_sync::list_channels)
        .await?
        .into_iter()
        .map(|c| c.jid)
        .collect();
    Ok(found
        .iter()
        .map(|i| {
            let mut p = preview_of(i);
            p.following |= mine.contains(&i.jid);
            p
        })
        .collect())
}

/// Criar canal (H05). Devolve o JID do canal novo, que já aparece na lista.
#[tauri::command]
#[specta::specta]
pub(crate) async fn create_channel(
    app: AppHandle,
    core: State<'_, Core>,
    name: String,
    description: String,
) -> Result<String, String> {
    let name = channel_name(&name)?;
    let description = channel_description(&description)?;
    CHANNEL_CREATE_DAY
        .take(now_ms())
        .map_err(|w| too_fast("Canais criados", w))?;
    let i = engine(&core)
        .await?
        .create_channel(&name, Some(description.as_str()).filter(|d| !d.is_empty()))
        .await
        .map_err(|e| e.to_string())?;
    let jid = i.jid.clone();
    store_channel(&app, &core, i).await?;
    Ok(jid)
}

/// Mudar nome e descrição do canal (H05, dono ou administrador). Descrição vazia tira a descrição.
#[tauri::command]
#[specta::specta]
pub(crate) async fn edit_channel(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    name: String,
    description: String,
) -> Result<(), String> {
    is_channel(&jid)?;
    let name = channel_name(&name)?;
    let description = channel_description(&description)?;
    let i = engine(&core)
        .await?
        .edit_channel(&jid, Some(&name), Some(&description))
        .await
        .map_err(|e| e.to_string())?;
    store_channel(&app, &core, i).await
}

/// Trocar (JPEG quadrado, recortado na interface) ou tirar a foto do canal (H05). A foto guardada é esquecida.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_channel_photo(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    jpeg: Option<Vec<u8>>,
) -> Result<(), String> {
    is_channel(&jid)?;
    if let Some(j) = &jpeg {
        ponte_wa_adapter::check_profile_photo(j).map_err(|e| e.to_string())?;
    }
    let i = engine(&core)
        .await?
        .set_channel_photo(&jid, jpeg)
        .await
        .map_err(|e| e.to_string())?;
    let j = jid.clone();
    let _ = with_db(&core, move |c| ponte_sync::set_avatar(c, &j, None, 0)).await;
    store_channel(&app, &core, i).await
}

/// Apagar o canal (H05, só o dono): some para todos os seguidores e sai da lista.
#[tauri::command]
#[specta::specta]
pub(crate) async fn delete_channel(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
) -> Result<(), String> {
    is_channel(&jid)?;
    engine(&core)
        .await?
        .delete_channel(&jid)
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

/// Publicar um texto no canal (H05, dono ou administrador). A publicação aparece ao recarregar as publicações.
#[tauri::command]
#[specta::specta]
pub(crate) async fn post_channel(
    core: State<'_, Core>,
    jid: String,
    text: String,
) -> Result<(), String> {
    is_channel(&jid)?;
    let text = text.trim().to_owned();
    if text.is_empty() {
        return Err("publicação vazia".into());
    }
    if text.chars().count() > POST_MAX {
        return Err("publicação longa demais".into());
    }
    CHANNEL_POST_HOUR
        .take(now_ms())
        .map_err(|w| too_fast("Publicações em canais", w))?;
    engine(&core)
        .await?
        .post_channel_text(&jid, &text)
        .await
        .map_err(|e| e.to_string())
}

/// Publicar uma enquete no canal (H05).
#[tauri::command]
#[specta::specta]
pub(crate) async fn post_channel_poll(
    core: State<'_, Core>,
    jid: String,
    question: String,
    options: Vec<String>,
    multiple: bool,
) -> Result<(), String> {
    is_channel(&jid)?;
    let options =
        ponte_wa_adapter::validate_poll(&question, &options).map_err(|e| e.to_string())?;
    CHANNEL_POST_HOUR
        .take(now_ms())
        .map_err(|w| too_fast("Publicações em canais", w))?;
    let selectable = if multiple {
        u32::try_from(options.len()).unwrap_or(1)
    } else {
        1
    };
    engine(&core)
        .await?
        .post_channel_poll(&jid, question.trim(), &options, selectable)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_names_and_descriptions_are_checked() {
        assert_eq!(channel_name("  Novidades  ").unwrap(), "Novidades");
        assert!(channel_name("   ").is_err());
        assert!(channel_name(&"a".repeat(101)).is_err());
        assert!(channel_name(&"á".repeat(100)).is_ok());
        assert_eq!(channel_description("  ").unwrap(), "");
        assert!(channel_description(&"x".repeat(2049)).is_err());
    }
}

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
