//! Várias contas no mesmo computador (A10). Cada conta tem a sua pasta, com chave, banco, mídia, configurações e
//! registros, e o app usa uma por vez. A primeira conta é a pasta de sempre; as outras ficam em `contas/<n>`.
//! Trocar de conta reabre o app na outra pasta. Nada de uma conta é lido enquanto outra está aberta.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

/// Até cinco contas neste computador.
pub const MAX: u32 = 5;
const DIR: &str = "contas";
const ACTIVE: &str = "ativa";
/// O app reaberto espera o anterior terminar (o segundo processo não pode encontrar o primeiro ainda aberto).
pub const AFTER_ARG: &str = "--depois-de";

/// Pasta raiz dos dados (a da primeira conta).
pub fn root(app: &AppHandle) -> PathBuf {
    std::env::var_os("PONTE_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| app.path().app_local_data_dir().ok())
        .unwrap_or_else(|| std::env::temp_dir().join("ponte"))
}

/// Pasta da conta `id`.
pub fn dir_of(root: &Path, id: u32) -> PathBuf {
    if id == 0 {
        root.to_path_buf()
    } else {
        root.join(DIR).join(id.to_string())
    }
}

/// Contas deste computador, em ordem (a primeira sempre existe).
pub fn list(root: &Path) -> Vec<u32> {
    let mut v = vec![0];
    if let Ok(rd) = std::fs::read_dir(root.join(DIR)) {
        for e in rd.flatten() {
            let name = e.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if let Ok(n) = name.parse::<u32>()
                && n > 0
                && n.to_string() == name
                && e.file_type().is_ok_and(|t| t.is_dir())
            {
                v.push(n);
            }
        }
    }
    v.sort_unstable();
    v.dedup();
    v
}

/// Conta em uso (a primeira, se a escolhida não existir mais).
pub fn active(root: &Path) -> u32 {
    std::fs::read_to_string(root.join(DIR).join(ACTIVE))
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .filter(|id| list(root).contains(id))
        .unwrap_or(0)
}

pub fn set_active(root: &Path, id: u32) -> std::io::Result<()> {
    if !list(root).contains(&id) {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    std::fs::create_dir_all(root.join(DIR))?;
    std::fs::write(root.join(DIR).join(ACTIVE), id.to_string())
}

/// Cria a pasta de uma conta nova e devolve o número dela.
pub fn create(root: &Path) -> std::io::Result<u32> {
    let l = list(root);
    if l.len() >= MAX as usize {
        return Err(std::io::Error::other("limite de contas"));
    }
    let id = l.last().copied().unwrap_or(0) + 1;
    std::fs::create_dir_all(dir_of(root, id))?;
    Ok(id)
}

/// Apaga a pasta de uma conta que não está em uso (a primeira não sai: a pasta dela é a raiz).
pub fn remove(root: &Path, id: u32) -> std::io::Result<()> {
    if id == 0 || id == active(root) || !list(root).contains(&id) {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    std::fs::remove_dir_all(dir_of(root, id))
}

/// Reabre o app (na conta marcada como em uso).
fn relaunch(app: &AppHandle) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::process::Command::new(exe)
        .arg(AFTER_ARG)
        .arg(std::process::id().to_string())
        .spawn()
        .map_err(|e| e.to_string())?;
    app.exit(0);
    Ok(())
}

/// No começo do processo: se este app foi reaberto pela troca de conta, espera o anterior terminar (até 15 s).
pub fn wait_previous() {
    let args: Vec<String> = std::env::args().collect();
    let Some(pid) = args
        .windows(2)
        .find(|w| w[0] == AFTER_ARG)
        .and_then(|w| w[1].parse::<u32>().ok())
    else {
        return;
    };
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{
            OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
        };
        // SAFETY: só espera o processo anterior; o handle é fechado em seguida.
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                let _ = WaitForSingleObject(h, 15_000);
                let _ = CloseHandle(h);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = pid;
}

/// Contas deste computador e a que está em uso.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct AccountsView {
    pub active: u32,
    pub items: Vec<u32>,
    pub max: u32,
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn accounts(app: AppHandle) -> Result<AccountsView, String> {
    let r = root(&app);
    Ok(AccountsView {
        active: active(&r),
        items: list(&r),
        max: MAX,
    })
}

/// Cria uma conta e reabre o app nela, na tela de vinculação.
#[tauri::command]
#[specta::specta]
pub(crate) async fn add_account(app: AppHandle) -> Result<(), String> {
    let r = root(&app);
    let id = create(&r).map_err(|_| "dá para ter até 5 contas neste computador".to_owned())?;
    set_active(&r, id).map_err(|e| e.to_string())?;
    tracing::info!("conta nova; reabrindo");
    relaunch(&app)
}

/// Passa a usar outra conta deste computador (o app reabre nela).
#[tauri::command]
#[specta::specta]
pub(crate) async fn switch_account(app: AppHandle, id: u32) -> Result<(), String> {
    let r = root(&app);
    if id == active(&r) {
        return Ok(());
    }
    set_active(&r, id).map_err(|_| "conta não encontrada".to_owned())?;
    tracing::info!("troca de conta; reabrindo");
    relaunch(&app)
}

/// Apaga deste computador os dados de uma conta que não está em uso.
#[tauri::command]
#[specta::specta]
pub(crate) async fn remove_account(app: AppHandle, id: u32) -> Result<(), String> {
    let r = root(&app);
    tauri::async_runtime::spawn_blocking(move || remove(&r, id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|_| "só dá para remover uma conta que não está em uso".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp() -> PathBuf {
        let d = std::env::temp_dir().join(format!(
            "ponte-contas-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn accounts_live_in_their_own_folders() {
        let r = tmp();
        assert_eq!(list(&r), vec![0]);
        assert_eq!(active(&r), 0);
        assert_eq!(dir_of(&r, 0), r);

        let a = create(&r).unwrap();
        assert_eq!(a, 1);
        assert!(dir_of(&r, 1).is_dir());
        assert_eq!(list(&r), vec![0, 1]);
        set_active(&r, 1).unwrap();
        assert_eq!(active(&r), 1);
        // A conta em uso e a primeira não saem.
        assert!(remove(&r, 1).is_err());
        assert!(remove(&r, 0).is_err());
        assert!(set_active(&r, 7).is_err());

        set_active(&r, 0).unwrap();
        remove(&r, 1).unwrap();
        assert_eq!(list(&r), vec![0]);

        // Pastas estranhas não viram conta; uma conta apagada por fora volta para a primeira.
        std::fs::create_dir_all(r.join(DIR).join("01")).unwrap();
        std::fs::create_dir_all(r.join(DIR).join("x")).unwrap();
        std::fs::write(r.join(DIR).join("9"), "arquivo").unwrap();
        assert_eq!(list(&r), vec![0]);
        std::fs::write(r.join(DIR).join(ACTIVE), "3").unwrap();
        assert_eq!(active(&r), 0);

        for _ in 1..MAX {
            create(&r).unwrap();
        }
        assert_eq!(list(&r).len(), MAX as usize);
        assert!(create(&r).is_err());
        let _ = std::fs::remove_dir_all(&r);
    }
}
