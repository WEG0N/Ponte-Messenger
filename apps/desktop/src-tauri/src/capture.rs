//! Esconder o Ponte de capturas (0.1.14): com a proteção valendo, as janelas do Ponte somem de prints, gravações e
//! compartilhamentos de tela (o Windows as mostra vazias para quem captura). "presenting" só esconde enquanto o modo
//! apresentação está ligado; "always" esconde sempre (inclusive dos seus próprios prints).

use tauri::{AppHandle, Manager as _};

use crate::Core;

/// Opções da preferência `capture_guard`.
pub const GUARDS: [&str; 3] = ["never", "presenting", "always"];

/// A proteção deve valer agora?
pub fn wanted(guard: &str, presenting: bool) -> bool {
    match guard {
        "always" => true,
        "presenting" => presenting,
        _ => false,
    }
}

/// Aplica a proteção a todas as janelas abertas (principal e conversas separadas).
pub fn apply(app: &AppHandle) {
    let core = app.state::<Core>();
    let p = crate::prefs::load(&core.dir);
    let on = wanted(&p.capture_guard, crate::presentation::active(&p));
    let windows: Vec<_> = app.webview_windows().into_values().collect();
    let _ = app.run_on_main_thread(move || {
        for w in windows {
            set(&w, on);
        }
    });
}

#[cfg(windows)]
fn set(w: &tauri::WebviewWindow, on: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_MONITOR, WDA_NONE,
    };
    let Ok(h) = w.hwnd() else { return };
    let hwnd = HWND(h.0);
    // SAFETY: a janela é deste processo e a chamada roda na thread principal, dona das janelas.
    unsafe {
        if on {
            // Windows 10 2004+: a janela some da captura; antes disso, aparece preta.
            if SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE).is_err() {
                let _ = SetWindowDisplayAffinity(hwnd, WDA_MONITOR);
            }
        } else {
            let _ = SetWindowDisplayAffinity(hwnd, WDA_NONE);
        }
    }
}

#[cfg(not(windows))]
fn set(_w: &tauri::WebviewWindow, _on: bool) {}

/// Está na bateria agora? (notebook fora da tomada; desktop e "não sei" contam como tomada)
#[tauri::command]
#[specta::specta]
pub(crate) fn on_battery() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut s = SYSTEM_POWER_STATUS::default();
        // SAFETY: preenche a estrutura local passada por ponteiro.
        if unsafe { GetSystemPowerStatus(&mut s) }.is_ok() {
            // ACLineStatus: 0 = bateria, 1 = tomada, 255 = desconhecido.
            return s.ACLineStatus == 0;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::wanted;

    #[test]
    fn guard_follows_choice_and_presentation() {
        assert!(!wanted("never", true));
        assert!(wanted("presenting", true));
        assert!(!wanted("presenting", false));
        assert!(wanted("always", false));
        assert!(!wanted("lixo", true));
    }
}
