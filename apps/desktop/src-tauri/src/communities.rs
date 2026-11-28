//! Comunidades (Fase 8b, G01–G06): lista, grupos de cada uma (avisos primeiro), entrar num grupo, criar, vincular e
//! desvincular grupos, sair e desativar. A comunidade é um grupo "pai": papel e permissões vêm do retrato dele.

use ponte_core_domain::chat::SyncFact;
use ponte_core_domain::group::GroupAction;
use ponte_wa_adapter::{EngineError, now_ms};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_specta::Event as _;

use crate::Core;
use crate::ipc::{ChatsChangedEvent, engine, with_db};
use crate::limits::{
    GROUP_ADMIN_MINUTE, GROUP_CREATE_DAY, GROUP_FETCH_MINUTE, GROUP_JOIN_DAY, too_fast,
};

fn is_group(jid: &str) -> Result<(), String> {
    if jid.ends_with("@g.us") && ponte_core_domain::Jid::parse(jid).is_ok() {
        Ok(())
    } else {
        Err(EngineError::InvalidChat.to_string())
    }
}

fn offline(e: EngineError) -> String {
    match e {
        EngineError::Offline | EngineError::NotRunning => {
            "sem conexão: as comunidades aparecem quando o WhatsApp reconectar".into()
        }
        other => other.to_string(),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct CommunityView {
    pub jid: String,
    pub name: String,
    pub size: Option<u32>,
}

/// Comunidades de que esta conta participa (G01).
#[tauri::command]
#[specta::specta]
pub(crate) async fn list_communities(core: State<'_, Core>) -> Result<Vec<CommunityView>, String> {
    GROUP_FETCH_MINUTE
        .take(now_ms())
        .map_err(|w| too_fast("Consultas de comunidade", w))?;
    let list = engine(&core).await?.communities().await.map_err(offline)?;
    let now = now_ms();
    let names: Vec<ponte_core_domain::chat::SyncFact> = list
        .iter()
        .filter_map(|c| {
            Some(ponte_core_domain::chat::SyncFact::CommunityName {
                jid: c.jid.clone(),
                name: c.name.clone().filter(|n| !n.trim().is_empty())?,
                at_ms: now,
            })
        })
        .collect();
    let _ = with_db(&core, move |c| ponte_sync::apply(c, &names)).await;
    Ok(list
        .into_iter()
        .map(|c| CommunityView {
            name: c.name.unwrap_or_else(|| "Comunidade sem nome".into()),
            jid: c.jid,
            size: c.size,
        })
        .collect())
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct CommunityGroupView {
    pub jid: String,
    pub name: String,
    pub members: Option<u32>,
    pub announcements: bool,
    /// Esta conta participa (abrir a conversa em vez de entrar).
    pub joined: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct CommunityDetail {
    pub jid: String,
    pub name: String,
    pub description: Option<String>,
    pub i_am_admin: bool,
    /// Esta conta criou a comunidade (só ela pode desativar).
    pub i_am_owner: bool,
    pub groups: Vec<CommunityGroupView>,
    /// Grupos meus (admin) que ainda não estão na comunidade, para vincular (G03).
    pub linkable: Vec<CommunityGroupView>,
}

/// Uma comunidade e os grupos dela (G01, G04).
#[tauri::command]
#[specta::specta]
pub(crate) async fn community_detail(
    core: State<'_, Core>,
    jid: String,
) -> Result<CommunityDetail, String> {
    is_group(&jid)?;
    GROUP_FETCH_MINUTE
        .take(now_ms())
        .map_err(|w| too_fast("Consultas de comunidade", w))?;
    // Retrato do grupo "pai": nome, descrição e papel desta conta.
    crate::groups::refresh(&core, &jid).await?;
    let groups = engine(&core)
        .await?
        .community_groups(&jid)
        .await
        .map_err(offline)?;
    let j = jid.clone();
    with_db(&core, move |c| {
        let (info, _) =
            ponte_sync::group_snapshot(c, &j, 0)?.ok_or_else(|| diesel::result::Error::NotFound)?;
        let mut views = vec![];
        for g in &groups {
            let joined = match ponte_sync::group_snapshot(c, &g.jid, 0)? {
                Some((s, _)) => s.my_role().is_some(),
                None => ponte_sync::chat_summary(c, &g.jid)?.is_some(),
            };
            views.push(CommunityGroupView {
                jid: g.jid.clone(),
                name: g.name.clone(),
                members: g.members,
                announcements: g.announcements,
                joined,
            });
        }
        // A lista de conversas mostra o nome da comunidade nos grupos dela.
        let now = now_ms();
        let mut facts: Vec<ponte_core_domain::chat::SyncFact> = groups
            .iter()
            .map(|g| ponte_core_domain::chat::SyncFact::GroupParent {
                chat: g.jid.clone(),
                parent: Some(j.clone()),
                at_ms: now,
            })
            .collect();
        if let Some(name) = info.subject.clone().filter(|n| !n.trim().is_empty()) {
            facts.push(ponte_core_domain::chat::SyncFact::CommunityName {
                jid: j.clone(),
                name,
                at_ms: now,
            });
        }
        ponte_sync::apply(c, &facts)?;
        let linkable = ponte_sync::admin_groups(c)?
            .into_iter()
            .filter(|(gj, _)| *gj != j && !groups.iter().any(|g| &g.jid == gj))
            .map(|(gj, name)| CommunityGroupView {
                jid: gj,
                name,
                members: None,
                announcements: false,
                joined: true,
            })
            .collect();
        Ok(CommunityDetail {
            i_am_admin: info.i_am_admin(),
            i_am_owner: info.my_role() == Some(ponte_core_domain::group::GroupRole::SuperAdmin),
            name: info.subject.clone().unwrap_or_else(|| "Comunidade".into()),
            description: info.description.clone(),
            jid: j,
            groups: views,
            linkable,
        })
    })
    .await
    .map_err(|e| {
        if e.contains("NotFound") || e.contains("Record not found") {
            "você não participa mais desta comunidade".into()
        } else {
            e
        }
    })
}

/// Entrar num grupo da comunidade (G05). Com aprovação ligada, fica aguardando um admin.
#[tauri::command]
#[specta::specta]
pub(crate) async fn join_community_group(
    app: AppHandle,
    core: State<'_, Core>,
    community: String,
    group: String,
) -> Result<crate::groups::JoinResult, String> {
    is_group(&community)?;
    is_group(&group)?;
    GROUP_JOIN_DAY
        .take(now_ms())
        .map_err(|w| too_fast("Entradas em grupos", w))?;
    let pending = engine(&core)
        .await?
        .join_community_group(&community, &group)
        .await
        .map_err(|e| e.to_string())?;
    if pending {
        return Ok(crate::groups::JoinResult {
            chat: None,
            pending: true,
        });
    }
    if let Err(e) = crate::groups::refresh(&core, &group).await {
        tracing::debug!(erro = %e, "dados do grupo da comunidade não buscados");
    }
    let chat = with_db(&core, move |c| {
        ponte_sync::touch_chat(c, &group, now_ms())?;
        ponte_sync::chat_summary(c, &group)
    })
    .await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(crate::groups::JoinResult {
        chat,
        pending: false,
    })
}

/// Criar comunidade (G02). Devolve o JID dela.
#[tauri::command]
#[specta::specta]
pub(crate) async fn create_community(
    app: AppHandle,
    core: State<'_, Core>,
    name: String,
    description: Option<String>,
) -> Result<String, String> {
    use ponte_core_domain::group::{DESCRIPTION_MAX, SUBJECT_MAX};
    let name = name.trim().to_owned();
    if name.is_empty() {
        return Err("dê um nome à comunidade".into());
    }
    if name.chars().count() > SUBJECT_MAX {
        return Err(format!(
            "nome longo demais (máximo de {SUBJECT_MAX} caracteres)"
        ));
    }
    if description
        .as_deref()
        .is_some_and(|d| d.chars().count() > DESCRIPTION_MAX)
    {
        return Err(format!(
            "descrição longa demais (máximo de {DESCRIPTION_MAX} caracteres)"
        ));
    }
    GROUP_CREATE_DAY
        .take(now_ms())
        .map_err(|w| too_fast("Grupos e comunidades criados", w))?;
    let info = engine(&core)
        .await?
        .create_community(&name, description.as_deref())
        .await
        .map_err(|e| e.to_string())?;
    let jid = info.jid.clone();
    with_db(&core, move |c| {
        ponte_sync::apply(c, &[SyncFact::Group(info)])
    })
    .await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(jid)
}

async fn admin_check(core: &Core, community: &str) -> Result<bool, String> {
    let j = community.to_owned();
    let snap = with_db(core, move |c| ponte_sync::group_snapshot(c, &j, 0)).await?;
    let Some((info, _)) = snap else {
        return Err("abra a comunidade de novo para carregar os dados".into());
    };
    if !info.i_am_admin() {
        return Err("só administradores da comunidade podem fazer isso".into());
    }
    Ok(info.my_role() == Some(ponte_core_domain::group::GroupRole::SuperAdmin))
}

/// Criar um grupo já dentro da comunidade (G03): só admins da comunidade. Devolve o JID do grupo novo.
#[tauri::command]
#[specta::specta]
pub(crate) async fn create_community_group(
    app: AppHandle,
    core: State<'_, Core>,
    community: String,
    name: String,
) -> Result<String, String> {
    use ponte_core_domain::group::SUBJECT_MAX;
    is_group(&community)?;
    let name = name.trim().to_owned();
    if name.is_empty() {
        return Err("dê um nome ao grupo".into());
    }
    if name.chars().count() > SUBJECT_MAX {
        return Err(format!(
            "nome longo demais (máximo de {SUBJECT_MAX} caracteres)"
        ));
    }
    admin_check(&core, &community).await?;
    GROUP_CREATE_DAY
        .take(now_ms())
        .map_err(|w| too_fast("Grupos e comunidades criados", w))?;
    let info = engine(&core)
        .await?
        .create_community_group(&community, &name)
        .await
        .map_err(|e| e.to_string())?;
    let jid = info.jid.clone();
    let parent = SyncFact::GroupParent {
        chat: jid.clone(),
        parent: Some(community),
        at_ms: now_ms(),
    };
    with_db(&core, move |c| {
        ponte_sync::apply(c, &[SyncFact::Group(info), parent])
    })
    .await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(jid)
}

/// Vincular um grupo (de que esta conta é admin) à comunidade (G03).
#[tauri::command]
#[specta::specta]
pub(crate) async fn link_community_group(
    core: State<'_, Core>,
    community: String,
    group: String,
) -> Result<(), String> {
    is_group(&community)?;
    is_group(&group)?;
    admin_check(&core, &community).await?;
    GROUP_ADMIN_MINUTE
        .take(now_ms())
        .map_err(|w| too_fast("Alterações na comunidade", w))?;
    engine(&core)
        .await?
        .link_community_group(&community, &group)
        .await
        .map_err(|e| e.to_string())
}

/// Desvincular um grupo da comunidade (G03). O grupo continua existindo, fora da comunidade.
#[tauri::command]
#[specta::specta]
pub(crate) async fn unlink_community_group(
    core: State<'_, Core>,
    community: String,
    group: String,
) -> Result<(), String> {
    is_group(&community)?;
    is_group(&group)?;
    admin_check(&core, &community).await?;
    GROUP_ADMIN_MINUTE
        .take(now_ms())
        .map_err(|w| too_fast("Alterações na comunidade", w))?;
    engine(&core)
        .await?
        .unlink_community_group(&community, &group)
        .await
        .map_err(|e| e.to_string())
}

/// Desativar a comunidade (G06): só quem criou. Os grupos continuam, sem a comunidade.
#[tauri::command]
#[specta::specta]
pub(crate) async fn deactivate_community(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
) -> Result<(), String> {
    is_group(&jid)?;
    if !admin_check(&core, &jid).await? {
        return Err("só quem criou a comunidade pode desativá-la".into());
    }
    engine(&core)
        .await?
        .deactivate_community(&jid)
        .await
        .map_err(|e| e.to_string())?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(())
}

/// Sair da comunidade (G06): sai do grupo "pai" (e, com ele, do de avisos).
#[tauri::command]
#[specta::specta]
pub(crate) async fn leave_community(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
) -> Result<(), String> {
    is_group(&jid)?;
    engine(&core)
        .await?
        .group_action(&jid, &GroupAction::Leave)
        .await
        .map_err(|e| e.to_string())?;
    let _ = crate::groups::refresh(&core, &jid).await;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(())
}
