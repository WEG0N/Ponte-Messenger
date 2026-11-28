//! "Enviar para" do Windows (Fase 14b, M06): um atalho do Ponte na pasta "Enviar para" do usuário. Os arquivos
//! escolhidos chegam como argumentos (`--share arquivo…`), também com o app já aberto (instância única); a interface
//! pergunta para qual conversa e eles vão para a prévia de envio.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager, State};
use tauri_specta::Event as _;

use crate::Core;

/// Argumento que marca os arquivos vindos do "Enviar para".
pub const SHARE_ARG: &str = "--share";
/// Arquivos de uma vez (como anexar pelo app).
const MAX_FILES: usize = 30;

/// Arquivos chegaram pelo "Enviar para": a interface pega com `take_shared_files`.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, specta::Type, tauri_specta::Event)]
pub struct SharedFilesEvent;

/// Os arquivos depois de `--share` que existem (no máximo 30).
pub fn shared_files(args: &[String]) -> Vec<String> {
    let Some(i) = args.iter().position(|a| a == SHARE_ARG) else {
        return vec![];
    };
    args[i + 1..]
        .iter()
        .filter(|a| Path::new(a).is_file())
        .take(MAX_FILES)
        .cloned()
        .collect()
}

/// Guarda os arquivos e avisa a interface.
pub fn receive(app: &AppHandle, files: Vec<String>) {
    if files.is_empty() {
        return;
    }
    tracing::info!(
        arquivos = files.len(),
        "arquivos recebidos pelo Enviar para"
    );
    *app.state::<Core>()
        .pending_share
        .lock()
        .unwrap_or_else(|p| p.into_inner()) = files;
    let _ = SharedFilesEvent.emit(app);
}

/// Arquivos esperando a escolha da conversa (e esquece).
#[tauri::command]
#[specta::specta]
pub(crate) async fn take_shared_files(core: State<'_, Core>) -> Result<Vec<String>, String> {
    Ok(std::mem::take(
        &mut *core.pending_share.lock().map_err(|e| e.to_string())?,
    ))
}

fn shortcut_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(
        PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("SendTo")
            .join("Ponte Messenger.lnk"),
    )
}

/// O Ponte aparece no "Enviar para".
#[tauri::command]
#[specta::specta]
pub(crate) async fn send_to_enabled() -> Result<bool, String> {
    Ok(shortcut_path().is_some_and(|p| p.exists()))
}

/// Põe ou tira o Ponte do "Enviar para" (só para este usuário).
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_send_to(on: bool) -> Result<(), String> {
    let path = shortcut_path().ok_or("pasta Enviar para não encontrada")?;
    if !on {
        return match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || create_shortcut(&path, &exe))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(windows)]
fn create_shortcut(path: &Path, exe: &Path) -> Result<(), String> {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        IPersistFile,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{HSTRING, Interface};
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // SAFETY: COM nesta thread (apartamento próprio do spawn_blocking); textos HSTRING válidos durante as chamadas.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        link.SetPath(&HSTRING::from(exe.as_os_str()))
            .map_err(|e| e.to_string())?;
        link.SetArguments(&HSTRING::from(SHARE_ARG))
            .map_err(|e| e.to_string())?;
        link.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0)
            .map_err(|e| e.to_string())?;
        link.SetDescription(&HSTRING::from("Enviar pelo Ponte Messenger"))
            .map_err(|e| e.to_string())?;
        let file: IPersistFile = link.cast().map_err(|e| e.to_string())?;
        file.Save(&HSTRING::from(path.as_os_str()), true)
            .map_err(|e| e.to_string())
    }
}

#[cfg(not(windows))]
fn create_shortcut(_path: &Path, _exe: &Path) -> Result<(), String> {
    Err("disponível só no Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_existing_files_after_the_flag() {
        let real = std::env::current_exe()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let args = vec![
            "ponte.exe".to_owned(),
            real.clone(),
            SHARE_ARG.to_owned(),
            real.clone(),
            "C:\\nao\\existe.txt".to_owned(),
        ];
        assert_eq!(shared_files(&args), vec![real]);
        assert!(shared_files(&["ponte.exe".to_owned()]).is_empty());
    }
}
