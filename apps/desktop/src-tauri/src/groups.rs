//! Grupos (Fase 8): dados do grupo, ações de administrador, link de convite, recibos por participante e
//! sugestões de menção. O núcleo confere as permissões (regras de `ponte_core_domain::group`) antes de pedir ao
//! WhatsApp; a interface só esconde o que não é permitido.

use ponte_core_domain::chat::SyncFact;
use ponte_core_domain::group::{GroupAction, GroupInfo};
use ponte_sync::{GroupView, MemberView, ReceiptView};
use ponte_wa_adapter::{EngineError, MemberRefused, now_ms};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_specta::Event as _;

use crate::Core;
use crate::ipc::{ChatsChangedEvent, engine, with_db};
use crate::limits::{
    GROUP_ADD_HOUR, GROUP_ADMIN_MINUTE, GROUP_CREATE_DAY, GROUP_FETCH_MINUTE, GROUP_JOIN_DAY,
    too_fast,
};

fn is_group(jid: &str) -> Result<(), String> {
    if jid.ends_with("@g.us") && ponte_core_domain::Jid::parse(jid).is_ok() {
        Ok(())
    } else {
        Err(EngineError::InvalidChat.to_string())
    }
}

/// Retrato guardado com esta conta fora do grupo (saiu, foi removida ou o servidor não deixa mais ver).
fn without_me(mut g: GroupInfo, now: i64) -> GroupInfo {
    g.members.retain(|m| !m.me);
    g.fetched_ms = now;
    g
}

/// Busca o retrato no servidor e grava. Fora do grupo: grava o retrato guardado sem esta conta.
pub(crate) async fn refresh(core: &Core, jid: &str) -> Result<(), String> {
    GROUP_FETCH_MINUTE
        .take(now_ms())
        .map_err(|w| too_fast("Consultas de grupo", w))?;
    let fetched = engine(core).await?.group_info(jid).await;
    let fact = match fetched {
        Ok(g) => g,
        Err(EngineError::Forbidden) => {
            let j = jid.to_owned();
            let stored = with_db(core, move |c| ponte_sync::group_snapshot(c, &j, 0)).await?;
            let base = stored.map(|(g, _)| g).unwrap_or_else(|| GroupInfo {
                jid: jid.to_owned(),
                subject: None,
                description: None,
                description_id: None,
                creator: None,
                created_ms: None,
                locked: false,
                announce: false,
                approval: false,
                all_can_add: false,
                members: vec![],
                fetched_ms: 0,
            });
            without_me(base, now_ms())
        }
        Err(e) => return Err(e.to_string()),
    };
    with_db(core, move |c| {
        ponte_sync::apply(c, &[SyncFact::Group(fact)])
    })
    .await
}

/// Dados do grupo (F09). Busca no servidor quando nunca buscou, quando ficou velho (10 min ou aviso de
/// mudança) ou com `refresh`. Sem conexão, devolve o que está guardado (pode ser `None`).
#[tauri::command]
#[specta::specta]
pub(crate) async fn group_info(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    refresh_now: bool,
) -> Result<Option<GroupView>, String> {
    is_group(&jid)?;
    let (j, now) = (jid.clone(), now_ms());
    let stored = with_db(&core, move |c| ponte_sync::group_snapshot(c, &j, now)).await?;
    let need = refresh_now || stored.as_ref().is_none_or(|(_, stale)| *stale);
    if need {
        match refresh(&core, &jid).await {
            Ok(()) => {
                let _ = ChatsChangedEvent.emit(&app);
            }
            // Sem conexão ou limite atingido: fica o guardado.
            Err(e) if stored.is_some() => {
                tracing::debug!(erro = %e, "dados do grupo não atualizados")
            }
            Err(e) => return Err(e),
        }
    }
    with_db(&core, move |c| ponte_sync::group_view(c, &jid)).await
}

/// Pessoa que o WhatsApp recusou, com o motivo em português.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct RefusedMember {
    pub jid: String,
    pub reason: String,
}

fn refused_reason(code: &str) -> String {
    match code {
        "403" => {
            "a privacidade dessa pessoa não permite que você a adicione; envie o link de convite"
                .into()
        }
        "408" => "essa pessoa saiu do grupo há pouco e não pode ser adicionada agora".into(),
        "409" => "essa pessoa já participa do grupo".into(),
        "401" => "essa pessoa bloqueou você ou não pode ser adicionada".into(),
        other => format!("o WhatsApp recusou (código {other})"),
    }
}

/// Ação sobre o grupo (F02–F05, F08): confere a permissão com os dados atuais, pede ao WhatsApp e atualiza o
/// retrato. Devolve as pessoas recusadas (as demais foram aceitas).
#[tauri::command]
#[specta::specta]
pub(crate) async fn group_action(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    action: GroupAction,
) -> Result<Vec<RefusedMember>, String> {
    is_group(&jid)?;
    // Confere com o retrato mais recente possível (busca se estiver velho).
    let (j, now) = (jid.clone(), now_ms());
    let stale = with_db(&core, move |c| ponte_sync::group_snapshot(c, &j, now))
        .await?
        .is_none_or(|(_, s)| s);
    if stale {
        refresh(&core, &jid).await?;
    }
    let j = jid.clone();
    let (info, _) = with_db(&core, move |c| ponte_sync::group_snapshot(c, &j, 0))
        .await?
        .ok_or("dados do grupo indisponíveis")?;
    ponte_core_domain::group::check(&info, &action).map_err(|e| e.to_string())?;
    let now = now_ms();
    if action != GroupAction::Leave {
        GROUP_ADMIN_MINUTE
            .take(now)
            .map_err(|w| too_fast("Alterações no grupo", w))?;
    }
    if let GroupAction::Add { members } = &action {
        for _ in members {
            GROUP_ADD_HOUR
                .take(now)
                .map_err(|w| too_fast("Pessoas adicionadas a grupos", w))?;
        }
    }
    let refused: Vec<MemberRefused> = engine(&core)
        .await?
        .group_action(&jid, &action)
        .await
        .map_err(|e| e.to_string())?;
    if action == GroupAction::Leave {
        let left = without_me(info, now_ms());
        with_db(&core, move |c| {
            ponte_sync::apply(c, &[SyncFact::Group(left)])
        })
        .await?;
    } else if let Err(e) = refresh(&core, &jid).await {
        // A ação foi feita; o retrato fica marcado como velho e é buscado na próxima abertura.
        tracing::debug!(erro = %e, "retrato do grupo não atualizado após a ação");
        let j = jid.clone();
        with_db(&core, move |c| {
            ponte_sync::apply(
                c,
                &[SyncFact::GroupStale {
                    chat: j,
                    at_ms: now_ms(),
                }],
            )
        })
        .await?;
    }
    let _ = ChatsChangedEvent.emit(&app);
    Ok(refused
        .into_iter()
        .map(|r| RefusedMember {
            reason: refused_reason(&r.code),
            jid: r.jid,
        })
        .collect())
}

/// Link de convite do grupo (F06); `reset` revoga o atual e gera outro. Só administradores.
#[tauri::command]
#[specta::specta]
pub(crate) async fn group_invite_link(
    core: State<'_, Core>,
    jid: String,
    reset: bool,
) -> Result<String, String> {
    is_group(&jid)?;
    let j = jid.clone();
    let info = with_db(&core, move |c| ponte_sync::group_snapshot(c, &j, 0)).await?;
    if !info.is_some_and(|(g, _)| g.i_am_admin()) {
        return Err("só administradores podem ver e revogar o link de convite".into());
    }
    GROUP_ADMIN_MINUTE
        .take(now_ms())
        .map_err(|w| too_fast("Alterações no grupo", w))?;
    engine(&core)
        .await?
        .group_invite_link(&jid, reset)
        .await
        .map_err(|e| e.to_string())
}

/// Grupo criado: a conversa nova e quem o WhatsApp não deixou adicionar.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct CreatedGroup {
    pub chat: ponte_sync::ChatSummary,
    pub refused: Vec<RefusedMember>,
}

/// Criar grupo (F01): nome e participantes escolhidos nos contatos.
#[tauri::command]
#[specta::specta]
pub(crate) async fn create_group(
    app: AppHandle,
    core: State<'_, Core>,
    subject: String,
    members: Vec<String>,
) -> Result<CreatedGroup, String> {
    use ponte_core_domain::group::{ADD_MAX, SUBJECT_MAX};
    let subject = subject.trim().to_owned();
    if subject.is_empty() {
        return Err("dê um nome ao grupo".into());
    }
    if subject.chars().count() > SUBJECT_MAX {
        return Err(format!(
            "nome longo demais (máximo de {SUBJECT_MAX} caracteres)"
        ));
    }
    if members.is_empty() {
        return Err("escolha ao menos uma pessoa".into());
    }
    if members.len() > ADD_MAX {
        return Err(format!("adicione no máximo {ADD_MAX} pessoas por vez"));
    }
    if members
        .iter()
        .any(|m| !m.ends_with("@s.whatsapp.net") || ponte_core_domain::Jid::parse(m).is_err())
    {
        return Err(EngineError::InvalidChat.to_string());
    }
    let now = now_ms();
    GROUP_CREATE_DAY
        .take(now)
        .map_err(|w| too_fast("Grupos criados", w))?;
    for _ in &members {
        GROUP_ADD_HOUR
            .take(now)
            .map_err(|w| too_fast("Pessoas adicionadas a grupos", w))?;
    }
    let (info, refused) = engine(&core)
        .await?
        .create_group(&subject, &members)
        .await
        .map_err(|e| e.to_string())?;
    let jid = info.jid.clone();
    let chat = with_db(&core, move |c| {
        ponte_sync::apply(c, &[SyncFact::Group(info)])?;
        ponte_sync::touch_chat(c, &jid, now_ms())?;
        ponte_sync::chat_summary(c, &jid)
    })
    .await?
    .ok_or("conversa do grupo indisponível")?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(CreatedGroup {
        chat,
        refused: refused
            .into_iter()
            .map(|r| RefusedMember {
                reason: refused_reason(&r.code),
                jid: r.jid,
            })
            .collect(),
    })
}

/// Grupo de um convite, antes de entrar (F06).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct InviteView {
    pub jid: String,
    pub subject: Option<String>,
    pub description: Option<String>,
    pub size: u32,
    pub approval: bool,
    /// Esta conta já participa (abrir a conversa em vez de entrar).
    pub already_member: bool,
}

fn code_of(link: &str) -> Result<String, String> {
    ponte_core_domain::group::invite_code(link)
        .ok_or_else(|| "isso não parece um link de convite de grupo".to_owned())
}

/// Mostra o grupo de um link de convite (nome, descrição, tamanho) sem entrar.
#[tauri::command]
#[specta::specta]
pub(crate) async fn invite_preview(
    core: State<'_, Core>,
    link: String,
) -> Result<InviteView, String> {
    let code = code_of(&link)?;
    GROUP_FETCH_MINUTE
        .take(now_ms())
        .map_err(|w| too_fast("Consultas de grupo", w))?;
    let p = engine(&core)
        .await?
        .invite_preview(&code)
        .await
        .map_err(|e| match e {
            EngineError::Forbidden => "convite inválido, revogado ou expirado".to_owned(),
            other => other.to_string(),
        })?;
    let j = p.jid.clone();
    let already_member = with_db(&core, move |c| ponte_sync::group_snapshot(c, &j, 0))
        .await?
        .is_some_and(|(g, _)| g.my_role().is_some());
    Ok(InviteView {
        jid: p.jid,
        subject: p.subject,
        description: p.description,
        size: p.size,
        approval: p.approval,
        already_member,
    })
}

/// Resultado de entrar por convite: a conversa (quando entrou) ou o aviso de que aguarda aprovação.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct JoinResult {
    pub chat: Option<ponte_sync::ChatSummary>,
    pub pending: bool,
}

/// Entrar no grupo pelo link de convite (F06). Com aprovação ligada, fica aguardando um admin (F07).
#[tauri::command]
#[specta::specta]
pub(crate) async fn join_group(
    app: AppHandle,
    core: State<'_, Core>,
    link: String,
) -> Result<JoinResult, String> {
    let code = code_of(&link)?;
    GROUP_JOIN_DAY
        .take(now_ms())
        .map_err(|w| too_fast("Entradas em grupos", w))?;
    let (jid, pending) = engine(&core)
        .await?
        .join_group(&code)
        .await
        .map_err(|e| match e {
            EngineError::Forbidden => "convite inválido, revogado ou expirado".to_owned(),
            other => other.to_string(),
        })?;
    if pending {
        return Ok(JoinResult {
            chat: None,
            pending: true,
        });
    }
    // Busca os dados do grupo já (nome e participantes); sem conexão, ficam para quando abrir.
    if let Err(e) = refresh(&core, &jid).await {
        tracing::debug!(erro = %e, "dados do grupo novo não buscados");
    }
    let chat = with_db(&core, move |c| {
        ponte_sync::touch_chat(c, &jid, now_ms())?;
        ponte_sync::chat_summary(c, &jid)
    })
    .await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(JoinResult {
        chat,
        pending: false,
    })
}

/// Pedido de entrada pendente (F07).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct RequestView {
    pub jid: String,
    pub name: String,
    pub at_ms: Option<f64>,
}

/// Pedidos de entrada do grupo (só administradores).
#[tauri::command]
#[specta::specta]
pub(crate) async fn group_requests(
    core: State<'_, Core>,
    jid: String,
) -> Result<Vec<RequestView>, String> {
    is_group(&jid)?;
    let j = jid.clone();
    let admin = with_db(&core, move |c| ponte_sync::group_snapshot(c, &j, 0))
        .await?
        .is_some_and(|(g, _)| g.i_am_admin());
    if !admin {
        return Err("só administradores veem os pedidos de entrada".into());
    }
    GROUP_FETCH_MINUTE
        .take(now_ms())
        .map_err(|w| too_fast("Consultas de grupo", w))?;
    let reqs = engine(&core)
        .await?
        .group_requests(&jid)
        .await
        .map_err(|e| e.to_string())?;
    with_db(&core, move |c| {
        Ok(reqs
            .into_iter()
            .map(|(j, at)| RequestView {
                name: ponte_sync::person_name(c, &j),
                jid: j,
                at_ms: at.map(|t| t as f64),
            })
            .collect())
    })
    .await
}

/// "Dados da mensagem" (C13): quem recebeu e quem leu uma mensagem sua num grupo.
#[tauri::command]
#[specta::specta]
pub(crate) async fn group_message_receipts(
    core: State<'_, Core>,
    jid: String,
    id: String,
) -> Result<Vec<ReceiptView>, String> {
    is_group(&jid)?;
    with_db(&core, move |c| ponte_sync::group_receipts(c, &jid, &id)).await
}

/// Quem reagiu a uma mensagem, e com o quê (conversa individual ou grupo).
#[tauri::command]
#[specta::specta]
pub(crate) async fn message_reactions(
    core: State<'_, Core>,
    chat: String,
    id: String,
) -> Result<Vec<ponte_sync::ReactorView>, String> {
    with_db(&core, move |c| ponte_sync::reactors(c, &chat, &id)).await
}

/// Participantes para sugerir depois do "@" (C10).
#[tauri::command]
#[specta::specta]
pub(crate) async fn mention_candidates(
    core: State<'_, Core>,
    jid: String,
) -> Result<Vec<MemberView>, String> {
    is_group(&jid)?;
    with_db(&core, move |c| ponte_sync::mention_candidates(c, &jid)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use ponte_core_domain::group::{GroupMember, GroupRole};

    #[test]
    fn leaving_drops_only_me() {
        let g = GroupInfo {
            jid: "1@g.us".into(),
            subject: Some("G".into()),
            description: None,
            description_id: None,
            creator: None,
            created_ms: None,
            locked: false,
            announce: false,
            approval: false,
            all_can_add: false,
            members: vec![
                GroupMember {
                    jid: "1@s.whatsapp.net".into(),
                    role: GroupRole::Admin,
                    me: false,
                },
                GroupMember {
                    jid: "2@s.whatsapp.net".into(),
                    role: GroupRole::Member,
                    me: true,
                },
            ],
            fetched_ms: 5,
        };
        let out = without_me(g, 9);
        assert_eq!(out.members.len(), 1);
        assert!(out.my_role().is_none() && !out.can_send());
        assert_eq!(out.fetched_ms, 9);
    }

    #[test]
    fn refusal_reasons_are_readable() {
        assert!(refused_reason("403").contains("link de convite"));
        assert!(refused_reason("999").contains("999"));
    }
}

/// Troca a foto do grupo (JPEG quadrado, recortado na interface) ou, com `None`, tira a foto (F05). A foto guardada é
/// esquecida, para buscar a nova.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_group_photo(
    core: State<'_, Core>,
    jid: String,
    jpeg: Option<Vec<u8>>,
) -> Result<(), String> {
    if !jid.ends_with("@g.us") || ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err("grupo inválido".into());
    }
    if let Some(j) = &jpeg {
        ponte_wa_adapter::check_profile_photo(j).map_err(|e| e.to_string())?;
    }
    engine(&core)
        .await?
        .set_group_photo(&jid, jpeg)
        .await
        .map_err(|e| e.to_string())?;
    let _ = with_db(&core, move |c| ponte_sync::set_avatar(c, &jid, None, 0)).await;
    Ok(())
}

/// Minha etiqueta no grupo (F11), como está guardada aqui.
#[tauri::command]
#[specta::specta]
pub(crate) async fn my_member_label(core: State<'_, Core>, jid: String) -> Result<String, String> {
    with_db(&core, move |c| ponte_sync::my_member_label(c, &jid)).await
}

/// Põe ou tira a minha etiqueta no grupo (F11): todos do grupo veem ao lado do meu nome.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_member_label(
    core: State<'_, Core>,
    jid: String,
    label: String,
) -> Result<(), String> {
    if !jid.ends_with("@g.us") || ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err("grupo inválido".into());
    }
    let label = label.trim().to_owned();
    if label.chars().count() > 30 {
        return Err("etiqueta longa demais (máximo de 30 caracteres)".into());
    }
    engine(&core)
        .await?
        .set_member_label(&jid, &label)
        .await
        .map_err(|e| e.to_string())?;
    let fact = ponte_core_domain::chat::SyncFact::MemberLabel {
        chat: jid,
        member: "me".into(),
        label,
        at_ms: ponte_wa_adapter::now_ms(),
    };
    with_db(&core, move |c| ponte_sync::apply(c, &[fact])).await
}
