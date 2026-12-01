//! Atualização automática (Fase 14). A versão nova vem das versões publicadas no GitHub (`latest.json`) e só é
//! instalada se a assinatura confere com a chave pública embutida no app (minisign). O instalador roda no modo
//! "passivo": mostra o progresso, não faz perguntas e reabre o app.
//!
//! Procura sozinha uma vez por dia, se o usuário deixar ligado (padrão). Não procura no motor simulado nem no teste de
//! fumaça.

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

/// Procura agora (botão "Procurar atualizações").
#[tauri::command]
#[specta::specta]
pub(crate) async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    Ok(find(&app).await?.as_ref().map(info))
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

/// Ao abrir: espera um pouco (não disputa a abertura) e procura, no máximo uma vez por dia.
pub(crate) fn schedule(app: &AppHandle) {
    let core = app.state::<Core>();
    if !enabled(&core) || !crate::prefs::load(&core.dir).auto_update {
        return;
    }
    let stamp = core.dir.join("update-check.txt");
    let now = ponte_wa_adapter::now_ms();
    let last: i64 = std::fs::read_to_string(&stamp)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0);
    if now - last < 24 * 3_600_000 {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        let _ = std::fs::write(&stamp, now.to_string());
        match find(&app).await {
            Ok(Some(u)) => {
                tracing::info!(versao = %u.version, "atualização disponível");
                let _ = UpdateAvailableEvent(info(&u)).emit(&app);
            }
            Ok(None) => tracing::debug!("app atualizado"),
            Err(e) => tracing::debug!(erro = %e, "não foi possível procurar atualização"),
        }
    });
}
