//! Atualização automática (Fase 14). A versão nova vem das versões publicadas no GitHub (`latest.json`) e só é
//! instalada se a assinatura confere com a chave pública embutida no app (minisign). O instalador roda no modo
//! "passivo": mostra o progresso, não faz perguntas e reabre o app.
//!
//! Procura sozinha ao abrir e a cada 6 horas com o app aberto, se o usuário deixar ligado (padrão). Não procura no
//! motor simulado nem no teste de fumaça.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager as _};
use tauri_plugin_updater::UpdaterExt as _;
use tauri_specta::Event as _;

use crate::Core;

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct UpdateInfo {
    pub version: String,
    pub current: String,
    pub notes: Option<String>,
    pub date: Option<String>,
}

/// Há versão nova (a interface mostra o aviso).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct UpdateAvailableEvent(pub UpdateInfo);

/// Andamento do download (bytes baixados e total, se o servidor informou).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct UpdateProgressEvent {
    pub downloaded: f64,
    pub total: Option<f64>,
}

fn enabled(core: &Core) -> bool {
    core.smoke_out.is_none() && core.engine_kind == crate::ipc::EngineKind::Real
}

async fn find(app: &AppHandle) -> Result<Option<tauri_plugin_updater::Update>, String> {
    app.updater()
        .map_err(explain)?
        .check()
        .await
        .map_err(explain)
}

/// O erro do atualizador em palavras do Ponte (o plugin só fala inglês técnico). O original vai para o log.
fn explain(e: tauri_plugin_updater::Error) -> String {
    use tauri_plugin_updater::Error as E;
    tracing::debug!(erro = %e, "atualizador");
    match e {
        // Resposta que não é o arquivo de versões esperado (o `json()` do reqwest também falha como erro de rede).
        E::Serialization(_) => {
            "O arquivo de versões publicado veio num formato inesperado. Tente de novo mais tarde."
                .into()
        } // texto da interface
        E::Reqwest(ref r) if r.is_decode() => {
            "O arquivo de versões publicado veio num formato inesperado. Tente de novo mais tarde."
                .into() // texto da interface
        }
        E::ReleaseNotFound | E::TargetNotFound(_) | E::TargetsNotFound(_) => {
            "Nenhuma versão publicada foi encontrada. Tente de novo mais tarde.".into() // texto da interface
        }
        E::Reqwest(_) | E::Network(_) => {
            "Sem conexão com o servidor de atualizações. Confira a internet e tente de novo.".into() // texto da interface
        }
        E::Minisign(_) | E::Base64(_) | E::SignatureUtf8(_) => {
            "A atualização não passou na conferência da assinatura e não foi instalada.".into() // texto da interface
        }
        _ => "Não foi possível atualizar agora. Tente de novo mais tarde.".into(), // texto da interface
    }
}

fn info(u: &tauri_plugin_updater::Update) -> UpdateInfo {
    UpdateInfo {
        version: u.version.clone(),
        current: u.current_version.clone(),
        notes: u.body.clone(),
        date: u.date.map(|d| d.to_string()),
    }
}

/// A última versão nova achada (pela busca sozinha ou pelo botão). A faixa pergunta por ela ao aparecer: o aviso é um
/// evento solto, e com o app travado na abertura a faixa ainda não existia quando ele chegava, e a versão se perdia.
static PENDING: std::sync::Mutex<Option<UpdateInfo>> = std::sync::Mutex::new(None);

fn remember(u: Option<UpdateInfo>) {
    *PENDING.lock().unwrap_or_else(|p| p.into_inner()) = u;
}

/// Versão nova já achada e ainda não instalada, se houver.
#[tauri::command]
#[specta::specta]
pub(crate) fn pending_update() -> Option<UpdateInfo> {
    PENDING.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

/// Procura agora (botão "Procurar atualizações").
#[tauri::command]
#[specta::specta]
pub(crate) async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let found = find(&app).await?.as_ref().map(info);
    remember(found.clone());
    Ok(found)
}

/// Baixa, confere a assinatura e instala. O app fecha para o instalador e reabre na versão nova.
#[tauri::command]
#[specta::specta]
pub(crate) async fn install_update(app: AppHandle) -> Result<(), String> {
    let u = find(&app).await?.ok_or("nenhuma atualização disponível")?;
    let mut done: u64 = 0;
    let a2 = app.clone();
    u.download_and_install(
        move |chunk, total| {
            done += chunk as u64;
            let _ = UpdateProgressEvent {
                downloaded: done as f64,
                total: total.map(|t| t as f64),
            }
            .emit(&a2);
        },
        || tracing::info!("atualização baixada e conferida; instalando"),
    )
    .await
    .map_err(explain)?;
    app.restart();
}

/// Espera depois de abrir, para não disputar a abertura.
const FIRST_WAIT: Duration = Duration::from_secs(30);
/// Entre uma busca que deu certo e a próxima, com o app aberto (ele fica dias na bandeja).
const EVERY: Duration = Duration::from_secs(6 * 3600);
/// Depois de uma busca que falhou (sem internet, servidor fora): tenta de novo antes.
const RETRY: Duration = Duration::from_secs(30 * 60);

/// Quanto esperar até a próxima busca. Uma busca que falhou não conta como feita (antes, a busca anotava a hora
/// antes do resultado e uma falha travava as buscas por 24 h).
fn next_wait(found: &Result<Option<String>, String>) -> Duration {
    if found.is_ok() { EVERY } else { RETRY }
}

/// Avisa a interface só quando a versão disponível muda (a faixa não volta a cada busca).
fn should_announce(found: &Result<Option<String>, String>, announced: &Option<String>) -> bool {
    matches!(found, Ok(Some(v)) if announced.as_deref() != Some(v.as_str()))
}

/// Procura sozinho: 30 s depois de abrir e a cada 6 h enquanto o app estiver aberto (30 min depois de uma falha),
/// se a opção estiver ligada (ela é lida a cada vez, então ligar ou desligar vale sem reiniciar).
pub(crate) fn schedule(app: &AppHandle) {
    if !enabled(&app.state::<Core>()) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut wait = FIRST_WAIT;
        let mut announced: Option<String> = None;
        loop {
            tokio::time::sleep(wait).await;
            let on = crate::prefs::load(&app.state::<Core>().dir).auto_update;
            if !on {
                wait = EVERY;
                continue;
            }
            let result = find(&app).await;
            if let Ok(u) = &result {
                remember(u.as_ref().map(info));
            }
            let found = result
                .as_ref()
                .map(|u| u.as_ref().map(|u| u.version.clone()))
                .map_err(Clone::clone);
            match &result {
                Ok(Some(u)) if should_announce(&found, &announced) => {
                    tracing::info!(versao = %u.version, "atualização disponível");
                    let _ = UpdateAvailableEvent(info(u)).emit(&app);
                    announced = Some(u.version.clone());
                }
                Ok(Some(_)) => {}
                Ok(None) => tracing::debug!("app atualizado"),
                Err(e) => tracing::debug!(erro = %e, "não foi possível procurar atualização"),
            }
            wait = next_wait(&found);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_check_retries_sooner_and_success_waits() {
        assert_eq!(next_wait(&Err("rede".into())), RETRY);
        assert_eq!(next_wait(&Ok(None)), EVERY);
        assert_eq!(next_wait(&Ok(Some("0.1.2".into()))), EVERY);
        assert!(RETRY < EVERY);
    }

    #[test]
    fn announces_each_new_version_once() {
        let v = |s: &str| Ok(Some(s.to_owned()));
        assert!(should_announce(&v("0.1.2"), &None));
        assert!(!should_announce(&v("0.1.2"), &Some("0.1.2".into())));
        assert!(should_announce(&v("0.1.3"), &Some("0.1.2".into())));
        assert!(!should_announce(&Ok(None), &None));
        assert!(!should_announce(&Err("x".into()), &None));
    }
}
