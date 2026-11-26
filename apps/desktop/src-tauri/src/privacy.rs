//! Privacidade (Fase 11, K01–K08, J14):
//!
//! - **No servidor:** quem vê o visto por último, o online, a foto e o recado; a confirmação de leitura; quem pode
//!   adicionar a grupos e quem pode ligar. Lidos e gravados na hora; não ficam guardados aqui.
//! - **Contatos bloqueados:** listar, bloquear e desbloquear.
//! - **Na conta, sincronizados entre aparelhos:** o temporizador padrão das mensagens temporárias e as prévias de link.
//!   O último valor conhecido fica no banco local, e mudanças feitas no celular chegam por `AccountSetting`.

use ponte_core_domain::privacy::{PrivacyChoice, PrivacyKey, setting};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_specta::Event as _;

use crate::Core;
use crate::ipc::{engine, with_db};

/// Uma linha da tela de privacidade.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct PrivacyEntry {
    pub key: PrivacyKey,
    pub value: PrivacyChoice,
    /// O que se pode escolher aqui.
    pub choices: Vec<PrivacyChoice>,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct PrivacyView {
    pub entries: Vec<PrivacyEntry>,
    /// Temporizador padrão (segundos; 0 = desligado), se conhecido.
    pub default_timer: Option<u32>,
    pub link_previews_off: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct BlockedView {
    pub jid: String,
    pub name: String,
}

/// Uma preferência da conta mudou (aqui ou em outro aparelho).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct AccountSettingsEvent;

async fn read_settings(core: &Core) -> Result<(Option<u32>, bool), String> {
    with_db(core, |c| {
        let t =
            ponte_sync::account_setting(c, setting::DEFAULT_TIMER)?.and_then(|v| v.parse().ok());
        let off =
            ponte_sync::account_setting(c, setting::LINK_PREVIEWS_OFF)?.as_deref() == Some("1");
        Ok((t, off))
    })
    .await
}

async fn save_setting(core: &Core, key: &'static str, value: String) -> Result<(), String> {
    with_db(core, move |c| {
        ponte_sync::set_account_setting(c, key, &value)
    })
    .await
}

/// Preferência que chegou do motor (mudada em outro aparelho).
pub(crate) async fn on_account_setting(app: &AppHandle, core: &Core, key: String, value: String) {
    let key = match key.as_str() {
        setting::DEFAULT_TIMER if value.parse::<u32>().is_ok() => setting::DEFAULT_TIMER,
        setting::LINK_PREVIEWS_OFF if value == "0" || value == "1" => setting::LINK_PREVIEWS_OFF,
        _ => return,
    };
    if let Err(e) = save_setting(core, key, value).await {
        tracing::warn!(erro = %e, "preferência da conta não foi guardada");
    }
    let _ = AccountSettingsEvent.emit(app);
}

/// Privacidade atual (vem do servidor; precisa de conexão).
#[tauri::command]
#[specta::specta]
pub(crate) async fn privacy_state(core: State<'_, Core>) -> Result<PrivacyView, String> {
    let list = engine(&core)
        .await?
        .privacy()
        .await
        .map_err(|e| e.to_string())?;
    let entries = PrivacyKey::ALL
        .into_iter()
        .filter_map(|k| {
            let v = list.iter().find(|(kk, _)| *kk == k)?.1;
            Some(PrivacyEntry {
                key: k,
                value: v,
                choices: k.choices().to_vec(),
            })
        })
        .collect();
    let (default_timer, link_previews_off) = read_settings(&core).await?;
    Ok(PrivacyView {
        entries,
        default_timer,
        link_previews_off,
    })
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn set_privacy(
    core: State<'_, Core>,
    key: PrivacyKey,
    value: PrivacyChoice,
) -> Result<(), String> {
    if !key.choices().contains(&value) {
        return Err("opção de privacidade inválida".into());
    }
    engine(&core)
        .await?
        .set_privacy(key, value)
        .await
        .map_err(|e| e.to_string())
}

/// Temporizador padrão das mensagens temporárias (K07): 0, 24 h, 7 dias ou 90 dias.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_default_timer(
    app: AppHandle,
    core: State<'_, Core>,
    secs: u32,
) -> Result<(), String> {
    if !ponte_core_domain::privacy::valid_timer(secs) {
        return Err("temporizador inválido".into());
    }
    engine(&core)
        .await?
        .set_default_timer(secs)
        .await
        .map_err(|e| e.to_string())?;
    save_setting(&core, setting::DEFAULT_TIMER, secs.to_string()).await?;
    let _ = AccountSettingsEvent.emit(&app);
    Ok(())
}

/// Desativar as prévias de link (K08).
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_link_previews_off(
    app: AppHandle,
    core: State<'_, Core>,
    off: bool,
) -> Result<(), String> {
    engine(&core)
        .await?
        .set_link_previews_off(off)
        .await
        .map_err(|e| e.to_string())?;
    save_setting(
        &core,
        setting::LINK_PREVIEWS_OFF,
        if off { "1" } else { "0" }.to_owned(),
    )
    .await?;
    let _ = AccountSettingsEvent.emit(&app);
    Ok(())
}

/// Contatos bloqueados (K06), com o nome.
#[tauri::command]
#[specta::specta]
pub(crate) async fn list_blocked(core: State<'_, Core>) -> Result<Vec<BlockedView>, String> {
    let list = engine(&core)
        .await?
        .blocked()
        .await
        .map_err(|e| e.to_string())?;
    with_db(&core, move |c| {
        Ok(list
            .into_iter()
            .map(|jid| BlockedView {
                name: ponte_sync::person_name(c, &jid),
                jid,
            })
            .collect())
    })
    .await
}

/// Bloquear ou desbloquear um contato (K06, E05).
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_blocked(
    core: State<'_, Core>,
    jid: String,
    blocked: bool,
) -> Result<(), String> {
    if !jid.ends_with("@s.whatsapp.net") || ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err("só contatos podem ser bloqueados".into());
    }
    engine(&core)
        .await?
        .set_blocked(&jid, blocked)
        .await
        .map_err(|e| e.to_string())
}
