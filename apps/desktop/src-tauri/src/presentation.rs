//! Modo apresentação (0.1.14): ao compartilhar a tela numa chamada (ou ligado à mão, pela bandeja ou Ctrl+Shift+A,
//! para apresentar noutro programa), os avisos do Windows saem sem o texto das mensagens e a interface fica no modo
//! discreto. Não é gravado: dura até desligar, terminar o compartilhamento ou fechar o app.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager as _, State};
use tauri_specta::Event as _;

use crate::Core;

static MANUAL: AtomicBool = AtomicBool::new(false);
static SHARING: AtomicBool = AtomicBool::new(false);

/// Ligado à mão, ou compartilhando a tela com o automático ligado nas preferências.
pub fn decide(manual: bool, sharing: bool, auto: bool) -> bool {
    manual || (sharing && auto)
}

/// O modo apresentação está valendo agora?
pub fn active(p: &crate::prefs::Preferences) -> bool {
    decide(
        MANUAL.load(Ordering::Relaxed),
        SHARING.load(Ordering::Relaxed),
        p.presentation_auto,
    )
}

/// O modo apresentação ligou ou desligou.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct PresentationEvent(pub bool);

fn emit(app: &AppHandle) {
    let core = app.state::<Core>();
    let on = active(&crate::prefs::load(&core.dir));
    let _ = PresentationEvent(on).emit(app);
    crate::tray::refresh(app);
    crate::capture::apply(app);
}

/// A chamada começou ou parou de compartilhar a tela.
pub fn set_sharing(app: &AppHandle, on: bool) {
    if SHARING.swap(on, Ordering::Relaxed) != on {
        emit(app);
    }
}

/// Liga ou desliga à mão.
pub fn set_manual(app: &AppHandle, on: bool) {
    MANUAL.store(on, Ordering::Relaxed);
    emit(app);
}

/// Ligado à mão agora (para o menu da bandeja).
pub fn manual() -> bool {
    MANUAL.load(Ordering::Relaxed)
}

#[tauri::command]
#[specta::specta]
pub(crate) fn presentation_state(core: State<'_, Core>) -> bool {
    active(&crate::prefs::load(&core.dir))
}

/// Liga ou desliga o modo apresentação à mão.
#[tauri::command]
#[specta::specta]
pub(crate) fn set_presentation(app: AppHandle, on: bool) {
    set_manual(&app, on);
}

#[cfg(test)]
mod tests {
    use super::decide;

    #[test]
    fn presentation_follows_screen_sharing_and_manual_switch() {
        assert!(!decide(false, false, true));
        assert!(decide(false, true, true));
        assert!(!decide(false, true, false));
        assert!(decide(true, false, false));
    }
}
