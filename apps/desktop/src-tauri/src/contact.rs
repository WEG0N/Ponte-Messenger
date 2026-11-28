//! Dados do contato e galeria da conversa (Fase 14b, E04 e D15): recado (do servidor), número, grupos em comum e a
//! mídia, os documentos e os links trocados.

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::Core;
use crate::ipc::{engine, with_db};

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct CommonGroupView {
    pub jid: String,
    pub title: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct ContactInfo {
    pub jid: String,
    pub name: String,
    /// Número para mostrar: "+55 11 99999-0000".
    pub phone: String,
    /// Recado; `None` se a pessoa não tem ou não deixa ver, ou sem conexão.
    pub about: Option<String>,
    pub groups: Vec<CommonGroupView>,
    /// Conta comercial (E09): descrição, categorias, endereço, e-mail e sites.
    pub business: Option<BusinessView>,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct BusinessView {
    pub description: Option<String>,
    pub categories: Vec<String>,
    pub address: Option<String>,
    pub email: Option<String>,
    pub websites: Vec<String>,
}

/// Procura a conta de um nome de usuário (E08) e devolve o JID para abrir a conversa.
#[tauri::command]
#[specta::specta]
pub(crate) async fn find_username(
    core: State<'_, Core>,
    username: String,
) -> Result<String, String> {
    let u = username.trim().trim_start_matches('@').to_owned();
    if u.chars().count() < 3
        || u.chars().count() > 35
        || !u
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
    {
        return Err("nome de usuário inválido".into());
    }
    engine(&core)
        .await?
        .find_username(&u)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "nenhuma conta com esse nome de usuário".to_owned())
}

/// Denunciar (E10): `kind` "message" (a mensagem `id`), "contact" ou "group" (a conversa; vai junto a mensagem
/// recebida mais recente, como o app oficial). `block`: também bloqueia o contato (só "contact"/"message" fora de
/// grupo).
#[tauri::command]
#[specta::specta]
pub(crate) async fn report(
    core: State<'_, Core>,
    chat: String,
    id: Option<String>,
    kind: String,
    block: bool,
) -> Result<(), String> {
    use ponte_wa_adapter::ReportKind;
    if ponte_core_domain::Jid::parse(&chat).is_err() {
        return Err("conversa inválida".into());
    }
    let group = chat.ends_with("@g.us");
    let kind = match kind.as_str() {
        "message" if id.is_some() => ReportKind::Message,
        "contact" if !group => ReportKind::Contact,
        "group" if group => ReportKind::Group,
        _ => return Err("denúncia inválida".into()),
    };
    let c2 = chat.clone();
    let (target, subject) = with_db(&core, move |c| {
        let t = ponte_sync::report_target(c, &c2, id.as_deref(), None)?;
        let subject = if c2.ends_with("@g.us") {
            ponte_sync::group_view(c, &c2)?.and_then(|g| g.subject)
        } else {
            None
        };
        Ok((t, subject))
    })
    .await?;
    let Some((mid, ts, sender)) = target else {
        return Err("não há mensagem recebida para acompanhar a denúncia".into());
    };
    let eng = engine(&core).await?;
    eng.report(&chat, &mid, ts, sender.as_deref(), kind, subject.as_deref())
        .await
        .map_err(|e| e.to_string())?;
    if block && !group {
        eng.set_blocked(&chat, true)
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Salva ou renomeia o contato (E06): o nome vai para o celular (e para a agenda dele) e já aparece aqui.
#[tauri::command]
#[specta::specta]
pub(crate) async fn save_contact(
    app: tauri::AppHandle,
    core: State<'_, Core>,
    jid: String,
    name: String,
) -> Result<(), String> {
    use tauri_specta::Event as _;
    if !jid.ends_with("@s.whatsapp.net") || ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err("contato inválido".into());
    }
    let name = name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 100 {
        return Err("dê um nome de até 100 caracteres ao contato".into());
    }
    engine(&core)
        .await?
        .save_contact(&jid, &name)
        .await
        .map_err(|e| e.to_string())?;
    let fact = ponte_core_domain::chat::SyncFact::ContactName {
        jid,
        first_name: name.split_whitespace().next().map(str::to_owned),
        full_name: Some(name),
        at_ms: ponte_wa_adapter::now_ms(),
    };
    with_db(&core, move |c| ponte_sync::apply(c, &[fact])).await?;
    let _ = crate::ipc::ChatsChangedEvent.emit(&app);
    Ok(())
}

/// Formata o número do JID para leitura ("+55 11 99999-0000" no Brasil; senão, "+" e os dígitos).
pub fn display_phone(jid: &str) -> String {
    let d: String = jid
        .split('@')
        .next()
        .unwrap_or("")
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    if d.len() == 13 && d.starts_with("55") {
        return format!("+55 {} {}-{}", &d[2..4], &d[4..9], &d[9..]);
    }
    if d.len() == 12 && d.starts_with("55") {
        return format!("+55 {} {}-{}", &d[2..4], &d[4..8], &d[8..]);
    }
    format!("+{d}")
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn contact_info(
    core: State<'_, Core>,
    jid: String,
) -> Result<ContactInfo, String> {
    if !jid.ends_with("@s.whatsapp.net") || ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err("contato inválido".into());
    }
    // Recado e perfil comercial: melhor esforço (sem conexão ou privado, ficam vazios).
    let (about, business) = match engine(&core).await {
        Ok(e) => (
            e.contact_about(&jid).await.ok().flatten(),
            e.business_profile(&jid).await.ok().flatten(),
        ),
        Err(_) => (None, None),
    };
    let j = jid.clone();
    let (name, groups) = with_db(&core, move |c| {
        Ok((
            ponte_sync::person_name(c, &j),
            ponte_sync::common_groups(c, &j)?,
        ))
    })
    .await?;
    Ok(ContactInfo {
        phone: display_phone(&jid),
        jid,
        name,
        about,
        business: business.map(|b| BusinessView {
            description: b.description,
            categories: b.categories,
            address: b.address,
            email: b.email,
            websites: b.websites,
        }),
        groups: groups
            .into_iter()
            .map(|g| CommonGroupView {
                jid: g.jid,
                title: g.title,
            })
            .collect(),
    })
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum GalleryTab {
    Media,
    Docs,
    Links,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct GalleryEntry {
    pub id: String,
    pub ts_ms: f64,
    pub kind: String,
    /// Endereço `media://` se já baixado.
    pub url: Option<String>,
    /// Miniatura em data URL (JPEG), se veio com a mídia.
    pub thumb: Option<String>,
    pub name: Option<String>,
    pub size: f64,
    pub body: Option<String>,
}

/// Galeria da conversa (contato ou grupo): 60 por página, mais novos primeiro.
#[tauri::command]
#[specta::specta]
pub(crate) async fn chat_gallery(
    core: State<'_, Core>,
    chat: String,
    tab: GalleryTab,
    before_ms: Option<f64>,
) -> Result<Vec<GalleryEntry>, String> {
    use base64::Engine as _;
    let kind = match tab {
        GalleryTab::Media => ponte_sync::GalleryKind::Media,
        GalleryTab::Docs => ponte_sync::GalleryKind::Docs,
        GalleryTab::Links => ponte_sync::GalleryKind::Links,
    };
    let before = before_ms.map(|b| b as i64);
    let list = with_db(&core, move |c| {
        ponte_sync::gallery(c, &chat, kind, before, 60)
    })
    .await?;
    Ok(list
        .into_iter()
        .map(|g| GalleryEntry {
            url: g
                .file
                .as_deref()
                .filter(|f| crate::media::valid_file_name(f))
                .map(crate::media::url_for),
            thumb: g
                .thumb
                .filter(|t| !t.is_empty() && t.len() <= 64 * 1024)
                .map(|t| {
                    format!(
                        "data:image/jpeg;base64,{}",
                        base64::engine::general_purpose::STANDARD.encode(t)
                    )
                }),
            id: g.id,
            ts_ms: g.ts_ms as f64,
            kind: g.kind,
            name: g.name,
            size: g.size as f64,
            body: g.body,
        })
        .collect())
}

/// Compartilha contatos (C24): cada JID vira um cartão com o nome que aparece aqui e o número.
#[tauri::command]
#[specta::specta]
pub(crate) async fn send_contacts(
    core: State<'_, Core>,
    chat: String,
    jids: Vec<String>,
) -> Result<String, String> {
    ponte_core_domain::Jid::parse(&chat).map_err(|_| "conversa inválida".to_owned())?;
    if jids.is_empty() || jids.len() > ponte_core_domain::card::MAX_CONTACTS {
        return Err("escolha de 1 a 50 contatos".into());
    }
    if jids
        .iter()
        .any(|j| !j.ends_with("@s.whatsapp.net") || ponte_core_domain::Jid::parse(j).is_err())
    {
        return Err("contato inválido".into());
    }
    let cards = with_db(&core, move |c| {
        Ok(jids
            .iter()
            .map(|j| ponte_core_domain::card::ContactCard {
                name: ponte_sync::person_name(c, j),
                phones: vec![ponte_core_domain::card::CardPhone {
                    number: display_phone(j),
                    wa: Some(j.clone()),
                }],
            })
            .collect::<Vec<_>>())
    })
    .await?;
    engine(&core)
        .await?
        .send_contacts(&chat, &cards)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::display_phone;

    #[test]
    fn formats_phone_numbers() {
        assert_eq!(
            display_phone("5511999990000@s.whatsapp.net"),
            "+55 11 99999-0000"
        );
        assert_eq!(
            display_phone("551133334444@s.whatsapp.net"),
            "+55 11 3333-4444"
        );
        assert_eq!(display_phone("14155550172@s.whatsapp.net"), "+14155550172");
    }
}
