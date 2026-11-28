//! Bloqueio do app (Fase 11b, K09).
//!
//! - **Como desbloquear:** com o Windows Hello (rosto, digital ou PIN do Windows) ou com uma senha local, guardada só
//!   como hash Argon2id em `app-lock.json`.
//! - **Quando trava:** ao abrir, ao fechar a janela para a bandeja, depois de um tempo sem uso (a interface avisa) e
//!   pelo "Bloquear agora".
//! - **Enquanto travado:** a interface mostra só a tela de desbloqueio, a mídia (`media://`) não é servida e os
//!   avisos do Windows não mostram o texto das mensagens.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use ponte_security::applock::{self, Attempts};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager as _, State};
use tauri_specta::Event as _;

use crate::Core;

pub const FILE: &str = "app-lock.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum LockMode {
    #[default]
    Off,
    /// Windows Hello.
    Hello,
    /// Senha local.
    Password,
}

/// O que fica em disco (sem a senha: só o hash).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct LockFile {
    mode: LockMode,
    hash: Option<String>,
    /// Travar depois de tantos minutos sem uso (0 = só ao fechar a janela).
    idle_minutes: u32,
}

/// Para a interface.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct LockState {
    pub mode: LockMode,
    pub locked: bool,
    pub idle_minutes: u32,
    /// O Windows Hello está configurado neste computador.
    pub hello_available: bool,
    /// Espera depois de tentativas erradas (ms).
    pub wait_ms: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct LockStateEvent(pub LockState);

static LOCKED: AtomicBool = AtomicBool::new(false);
static ATTEMPTS: Mutex<Option<Attempts>> = Mutex::new(None);

/// Opções de tempo sem uso aceitas.
pub const IDLE_OPTIONS: [u32; 5] = [0, 1, 5, 15, 60];

/// Travado agora (a mídia e os avisos consultam).
/// Pasta das conversas trancadas aberta nesta sessão (B10). Fecha quando o app trava.
static LOCKED_CHATS_OPEN: AtomicBool = AtomicBool::new(false);

/// As conversas trancadas podem ser mostradas agora.
pub fn locked_chats_open() -> bool {
    LOCKED_CHATS_OPEN.load(Ordering::Relaxed) && !is_locked()
}

/// Abre a pasta das trancadas (B10): com a senha do app, se o bloqueio é por senha, ou com o Windows Hello.
#[tauri::command]
#[specta::specta]
pub(crate) async fn open_locked_chats(
    app: AppHandle,
    core: State<'_, Core>,
    password: Option<String>,
) -> Result<bool, String> {
    throttled()?;
    let ok = match password {
        Some(pw) => {
            let f = read(&core.dir);
            let Some(hash) = f.hash.filter(|_| f.mode == LockMode::Password) else {
                return Err("o bloqueio do app não é por senha".into());
            };
            tauri::async_runtime::spawn_blocking(move || applock::verify_password(&hash, &pw))
                .await
                .map_err(|e| e.to_string())?
        }
        None => {
            if !hello_available().await {
                return Err(
                    "sem Windows Hello: ligue o bloqueio do app com senha para abrir as conversas trancadas"
                        .into(),
                );
            }
            hello_verify(&app).await?
        }
    };
    if ok {
        LOCKED_CHATS_OPEN.store(true, Ordering::Relaxed);
    } else {
        ATTEMPTS
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_or_insert_with(Attempts::default)
            .failed(now());
    }
    Ok(ok)
}

/// Fecha a pasta das trancadas (B10).
#[tauri::command]
#[specta::specta]
pub(crate) async fn close_locked_chats() -> Result<(), String> {
    LOCKED_CHATS_OPEN.store(false, Ordering::Relaxed);
    Ok(())
}

pub fn is_locked() -> bool {
    LOCKED.load(Ordering::Relaxed)
}

fn read(dir: &Path) -> LockFile {
    let Ok(bytes) = std::fs::read(dir.join(FILE)) else {
        return LockFile::default();
    };
    // Arquivo existe mas está ilegível: continua bloqueado (não vira "sem bloqueio" por um arquivo estragado).
    let parsed = serde_json::from_slice::<LockFile>(&bytes).unwrap_or(LockFile {
        mode: LockMode::Hello,
        ..LockFile::default()
    });
    Some(parsed)
        .map(|mut f| {
            // Senha sem hash (arquivo corrompido) não pode virar "sem bloqueio" silencioso: fica com o Hello.
            if f.mode == LockMode::Password && f.hash.is_none() {
                f.mode = LockMode::Hello;
            }
            if !IDLE_OPTIONS.contains(&f.idle_minutes) {
                f.idle_minutes = 0;
            }
            f
        })
        .unwrap_or_default()
}

fn write(dir: &Path, f: &LockFile) -> std::io::Result<()> {
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec(f).map_err(std::io::Error::other)?)?;
    std::fs::rename(tmp, dir.join(FILE))
}

/// Ao abrir o app: trava se há bloqueio configurado.
pub fn init(dir: &Path) {
    LOCKED.store(read(dir).mode != LockMode::Off, Ordering::Relaxed);
}

/// A janela foi fechada para a bandeja: trava (se há bloqueio).
pub fn on_window_closed(app: &AppHandle) {
    let core = app.state::<Core>();
    if read(&core.dir).mode != LockMode::Off {
        LOCKED.store(true, Ordering::Relaxed);
        LOCKED_CHATS_OPEN.store(false, Ordering::Relaxed);
    }
}

fn now() -> i64 {
    ponte_wa_adapter::now_ms()
}

fn wait_ms() -> i64 {
    ATTEMPTS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .as_ref()
        .map_or(0, |a| a.wait_ms(now()))
}

async fn state(core: &Core) -> LockState {
    let f = read(&core.dir);
    LockState {
        mode: f.mode,
        locked: is_locked(),
        idle_minutes: f.idle_minutes,
        // Perguntar ao Windows custa: só quando há bloqueio (a abertura do app não espera por isso).
        hello_available: f.mode != LockMode::Off && hello_available().await,
        wait_ms: wait_ms() as f64,
    }
}

async fn emit(app: &AppHandle) {
    let core = app.state::<Core>();
    let s = state(&core).await;
    let _ = LockStateEvent(s).emit(app);
}

#[cfg(windows)]
async fn hello_available() -> bool {
    tauri::async_runtime::spawn_blocking(|| {
        use windows::Security::Credentials::UI::{
            UserConsentVerifier, UserConsentVerifierAvailability,
        };
        UserConsentVerifier::CheckAvailabilityAsync()
            .and_then(|op| op.join())
            .is_ok_and(|a| a == UserConsentVerifierAvailability::Available)
    })
    .await
    .unwrap_or(false)
}

#[cfg(not(windows))]
async fn hello_available() -> bool {
    false
}

/// Pede o Windows Hello na frente da janela do app.
#[cfg(windows)]
async fn hello_verify(app: &AppHandle) -> Result<bool, String> {
    let hwnd = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize)
        .ok_or("a janela não está aberta")?;
    tauri::async_runtime::spawn_blocking(move || {
        use windows::Security::Credentials::UI::{
            UserConsentVerificationResult, UserConsentVerifier,
        };
        use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
        use windows::core::HSTRING;
        let interop = windows::core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()
            .map_err(|e| e.to_string())?;
        // SAFETY: `hwnd` é a janela principal do app, viva enquanto o pedido está na tela.
        let op: windows_future::IAsyncOperation<UserConsentVerificationResult> = unsafe {
            interop.RequestVerificationForWindowAsync(
                windows::Win32::Foundation::HWND(hwnd as *mut core::ffi::c_void),
                &HSTRING::from("Desbloquear o Ponte Messenger"),
            )
        }
        .map_err(|e| e.to_string())?;
        let r = op.join().map_err(|e| e.to_string())?;
        Ok(r == UserConsentVerificationResult::Verified)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(not(windows))]
async fn hello_verify(_app: &AppHandle) -> Result<bool, String> {
    Err("Windows Hello indisponível".into())
}

fn unlocked_ok() {
    LOCKED.store(false, Ordering::Relaxed);
    ATTEMPTS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get_or_insert_with(Attempts::default)
        .succeeded();
}

fn throttled() -> Result<(), String> {
    let w = wait_ms();
    if w > 0 {
        return Err(format!("muitas tentativas: espere {} s", (w + 999) / 1000));
    }
    Ok(())
}

/// O Windows Hello está configurado neste computador (para oferecer a opção).
#[tauri::command]
#[specta::specta]
pub(crate) async fn hello_ready() -> Result<bool, String> {
    Ok(hello_available().await)
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn lock_state(core: State<'_, Core>) -> Result<LockState, String> {
    Ok(state(&core).await)
}

/// Desbloquear com a senha. Errar 5 vezes impõe espera crescente.
#[tauri::command]
#[specta::specta]
pub(crate) async fn unlock_with_password(
    app: AppHandle,
    core: State<'_, Core>,
    password: String,
) -> Result<bool, String> {
    throttled()?;
    let f = read(&core.dir);
    let Some(hash) = f.hash.filter(|_| f.mode == LockMode::Password) else {
        return Err("o bloqueio não é por senha".into());
    };
    let ok =
        tauri::async_runtime::spawn_blocking(move || applock::verify_password(&hash, &password))
            .await
            .map_err(|e| e.to_string())?;
    if ok {
        unlocked_ok();
    } else {
        ATTEMPTS
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_or_insert_with(Attempts::default)
            .failed(now());
    }
    emit(&app).await;
    Ok(ok)
}

/// Desbloquear com o Windows Hello (também vale como alternativa quando o bloqueio é por senha).
#[tauri::command]
#[specta::specta]
pub(crate) async fn unlock_with_hello(app: AppHandle) -> Result<bool, String> {
    throttled()?;
    let ok = hello_verify(&app).await?;
    if ok {
        unlocked_ok();
    }
    emit(&app).await;
    Ok(ok)
}

/// Não consegue desbloquear: desvincula (se houver conexão), apaga os dados da conta deste computador e tira o
/// bloqueio. É o mesmo que "Desconectar", sem precisar abrir o app.
#[tauri::command]
#[specta::specta]
pub(crate) async fn forget_lock(app: AppHandle, core: State<'_, Core>) -> Result<(), String> {
    if let Ok(e) = crate::ipc::engine(&core).await {
        // Melhor esforço: sem conexão, os dados locais são apagados do mesmo jeito.
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), e.logout()).await;
    }
    match std::fs::remove_file(core.dir.join(FILE)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }
    LOCKED.store(false, Ordering::Relaxed);
    *ATTEMPTS.lock().unwrap_or_else(|p| p.into_inner()) = None;
    crate::wipe_and_restart(&app).await;
    emit(&app).await;
    Ok(())
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn lock_now(app: AppHandle, core: State<'_, Core>) -> Result<(), String> {
    if read(&core.dir).mode == LockMode::Off {
        return Err("o bloqueio do app está desligado".into());
    }
    LOCKED.store(true, Ordering::Relaxed);
    LOCKED_CHATS_OPEN.store(false, Ordering::Relaxed);
    emit(&app).await;
    Ok(())
}

/// Liga, troca ou desliga o bloqueio. Só com o app desbloqueado; trocar a senha ou sair da senha pede a atual.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_lock(
    app: AppHandle,
    core: State<'_, Core>,
    mode: LockMode,
    password: Option<String>,
    current: Option<String>,
    idle_minutes: u32,
) -> Result<(), String> {
    if is_locked() {
        return Err("desbloqueie o app primeiro".into());
    }
    if !IDLE_OPTIONS.contains(&idle_minutes) {
        return Err("tempo sem uso inválido".into());
    }
    let old = read(&core.dir);
    // Quem tem a senha configurada precisa dela para mudar o bloqueio (exceto só o tempo sem uso).
    let changing = old.mode != mode || password.is_some();
    if changing && old.mode == LockMode::Password {
        throttled()?;
        let (h, c) = (
            old.hash.clone().unwrap_or_default(),
            current.unwrap_or_default(),
        );
        let ok = tauri::async_runtime::spawn_blocking(move || applock::verify_password(&h, &c))
            .await
            .map_err(|e| e.to_string())?;
        if !ok {
            ATTEMPTS
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .get_or_insert_with(Attempts::default)
                .failed(now());
            return Err("a senha atual não confere".into());
        }
    }
    if mode == LockMode::Hello && !hello_available().await {
        return Err("o Windows Hello não está configurado neste computador".into());
    }
    let hash = match (mode, password) {
        (LockMode::Password, Some(p)) => Some(
            tauri::async_runtime::spawn_blocking(move || applock::hash_password(&p))
                .await
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())?,
        ),
        (LockMode::Password, None) if old.mode == LockMode::Password => old.hash,
        (LockMode::Password, None) => return Err("escolha uma senha".into()),
        _ => None,
    };
    write(
        &core.dir,
        &LockFile {
            mode,
            hash,
            idle_minutes,
        },
    )
    .map_err(|e| e.to_string())?;
    emit(&app).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_file_never_silently_disables() {
        let dir = std::env::temp_dir().join(format!("ponte-lock-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(read(&dir).mode, LockMode::Off);
        let f = LockFile {
            mode: LockMode::Password,
            hash: Some(applock::hash_password("4321").unwrap()),
            idle_minutes: 5,
        };
        write(&dir, &f).unwrap();
        assert_eq!(read(&dir), f);
        assert!(
            !std::fs::read_to_string(dir.join(FILE))
                .unwrap()
                .contains("4321"),
            "sem a senha em disco"
        );
        // Arquivo estragado: continua bloqueado.
        std::fs::write(dir.join(FILE), b"lixo").unwrap();
        assert_eq!(read(&dir).mode, LockMode::Hello);
        // Senha sem hash: continua bloqueado (pelo Hello), não desliga.
        std::fs::write(dir.join(FILE), br#"{"mode":"password","idle_minutes":7}"#).unwrap();
        let r = read(&dir);
        assert_eq!((r.mode, r.idle_minutes), (LockMode::Hello, 0));
        init(&dir);
        assert!(is_locked());
        let _ = std::fs::remove_dir_all(&dir);
        LOCKED.store(false, Ordering::Relaxed);
    }
}
