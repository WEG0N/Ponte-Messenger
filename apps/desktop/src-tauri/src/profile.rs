//! Perfil desta conta (Fase 11, L01, L06): nome, recado e foto, e quantos aparelhos estão conectados (só para
//! informar: gerenciar aparelhos é no celular).

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::Core;
use crate::ipc::{engine, with_db};

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct ProfileView {
    pub jid: String,
    pub name: String,
    pub about: Option<String>,
    /// Aparelhos conectados, contando o celular (0 = o servidor não informou).
    pub devices: u32,
    pub name_max: u32,
    pub about_max: u32,
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn own_profile(core: State<'_, Core>) -> Result<ProfileView, String> {
    let p = engine(&core)
        .await?
        .own_profile()
        .await
        .map_err(|e| e.to_string())?;
    Ok(ProfileView {
        jid: p.jid,
        name: p.name,
        about: p.about,
        devices: p.devices,
        name_max: ponte_wa_adapter::PROFILE_NAME_MAX as u32,
        about_max: ponte_wa_adapter::ABOUT_MAX as u32,
    })
}

/// A conversa consigo mesmo (B12): o número desta conta, guardado para a lista mostrar "Você (mensagem para você)".
#[tauri::command]
#[specta::specta]
pub(crate) async fn self_chat(core: State<'_, Core>) -> Result<Option<String>, String> {
    let Some(jid) = engine(&core).await?.own_jid().await else {
        return Ok(None);
    };
    remember_own_jid(&core, jid.clone()).await;
    Ok(Some(jid))
}

/// Guarda o número desta conta (ao conectar e ao abrir a conversa consigo mesmo).
pub(crate) async fn remember_own_jid(core: &Core, jid: String) {
    let _ = crate::ipc::with_db(core, move |c| {
        ponte_sync::set_account_setting(c, "own_jid", &jid)
    })
    .await;
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn set_profile_name(core: State<'_, Core>, name: String) -> Result<(), String> {
    ponte_wa_adapter::check_profile_text(Some(&name), None).map_err(|e| e.to_string())?;
    engine(&core)
        .await?
        .set_profile_name(&name)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn set_about(core: State<'_, Core>, text: String) -> Result<(), String> {
    ponte_wa_adapter::check_profile_text(None, Some(&text)).map_err(|e| e.to_string())?;
    engine(&core)
        .await?
        .set_about(&text)
        .await
        .map_err(|e| e.to_string())
}

/// Troca a foto (JPEG quadrado, já recortado na interface) ou, com `None`, tira a foto. A foto guardada desta conta
/// é esquecida, para buscar a nova.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_profile_photo(
    core: State<'_, Core>,
    jpeg: Option<Vec<u8>>,
) -> Result<(), String> {
    if let Some(j) = &jpeg {
        ponte_wa_adapter::check_profile_photo(j).map_err(|e| e.to_string())?;
    }
    let e = engine(&core).await?;
    e.set_profile_photo(jpeg).await.map_err(|e| e.to_string())?;
    if let Ok(p) = e.own_profile().await {
        // Marca a foto guardada como vencida (busca de novo na próxima vez que aparecer).
        let _ = with_db(&core, move |c| ponte_sync::set_avatar(c, &p.jid, None, 0)).await;
    }
    Ok(())
}
