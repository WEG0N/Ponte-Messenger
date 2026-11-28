//! Atalho global (Fase 14b, M04): Ctrl+Alt+P traz o Ponte para a frente mesmo com o app em segundo plano ou só
//! na bandeja. Desligado por padrão (pode brigar com atalhos de outros programas); liga nas configurações.
//! Usa o `RegisterHotKey` do Windows numa thread própria, com a fila de mensagens dela.

use std::sync::Mutex;

use tauri::AppHandle;

/// Thread do atalho ativo (para desligar).
static THREAD: Mutex<Option<u32>> = Mutex::new(None);

/// Liga ou desliga o atalho. Ligar de novo com ele ativo não faz nada.
#[cfg(windows)]
pub fn apply(app: &AppHandle, on: bool) {
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, MSG, PostThreadMessageW, WM_HOTKEY, WM_QUIT,
    };
    let mut t = THREAD.lock().unwrap_or_else(|p| p.into_inner());
    if !on {
        if let Some(id) = t.take() {
            // SAFETY: mensagem para a thread do atalho, que sai do laço e desregistra.
            let _ = unsafe {
                PostThreadMessageW(
                    id,
                    WM_QUIT,
                    windows::Win32::Foundation::WPARAM(0),
                    windows::Win32::Foundation::LPARAM(0),
                )
            };
        }
        return;
    }
    if t.is_some() {
        return;
    }
    let app = app.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        // SAFETY: atalho registrado e desregistrado nesta thread, com a fila de mensagens dela.
        unsafe {
            let ok = RegisterHotKey(
                None,
                1,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                u32::from(b'P'),
            )
            .is_ok();
            let _ = tx.send(ok.then(|| GetCurrentThreadId()));
            if !ok {
                tracing::warn!("atalho global Ctrl+Alt+P já está em uso por outro programa");
                return;
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_HOTKEY {
                    let a = app.clone();
                    let _ = app.run_on_main_thread(move || crate::open_window(&a));
                }
            }
            let _ = UnregisterHotKey(None, 1);
        }
    });
    *t = rx.recv().ok().flatten();
}

#[cfg(not(windows))]
pub fn apply(_app: &AppHandle, _on: bool) {}
