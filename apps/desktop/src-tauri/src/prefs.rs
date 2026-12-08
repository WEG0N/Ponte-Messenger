//! Preferências deste computador (Fase 11b, L02, L03, L04, L10): notificações por tipo, prévia e som; Enter envia
//! e corretor; zoom; iniciar com o Windows. Ficam num arquivo próprio, fora do `app.db`, como a aparência: são do
//! computador, não da conta, e não contêm dados pessoais.

use std::path::Path;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_specta::Event as _;

use crate::Core;

pub const FILE: &str = "preferences.json";

/// Zoom da interface aceito, em porcentagem.
pub const ZOOM_MIN: u32 = 80;
pub const ZOOM_MAX: u32 = 150;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(default)]
pub struct Preferences {
    /// Avisos de conversas individuais.
    pub notify_messages: bool,
    /// Avisos de grupos.
    pub notify_groups: bool,
    /// Aviso de chamada recebida (a janela de chamada aparece de qualquer jeito).
    pub notify_calls: bool,
    /// Mostrar o texto da mensagem no aviso.
    pub notify_preview: bool,
    /// Som do aviso.
    pub notify_sound: bool,
    /// Enter envia (senão, Ctrl+Enter envia e Enter quebra a linha).
    pub enter_sends: bool,
    /// Corretor ortográfico ao escrever.
    pub spellcheck: bool,
    /// Tamanho da interface, em porcentagem.
    pub zoom: u32,
    /// Abrir com o Windows.
    pub start_with_windows: bool,
    /// Ao abrir com o Windows, ficar só na bandeja.
    pub start_minimized: bool,
    /// Procurar atualizações sozinho (uma vez por dia).
    pub auto_update: bool,
    /// Não perturbe (M08): sem avisos até este instante (ms); 0 = desligado, -1 = até desligar. O modo Foco do
    /// Windows já segura os avisos do sistema sozinho.
    pub dnd_until_ms: f64,
    /// Não perturbe todo dia num horário (M08), de `dnd_from` a `dnd_to`, em minutos desde a meia-noite (hora
    /// deste computador). Se `dnd_from` > `dnd_to`, o horário atravessa a meia-noite (ex.: 22h às 7h).
    pub dnd_schedule: bool,
    pub dnd_from: u32,
    pub dnd_to: u32,
    /// Atalho global Ctrl+Alt+P para trazer o Ponte para a frente (M04).
    pub global_shortcut: bool,
    /// Trocar texto por emoji ao digitar (":)" vira 🙂).
    pub emoji_replace: bool,
    /// Papel de parede da conversa: "default" (os desenhos do Ponte), "plain" (só a cor do tema), "custom" (foto
    /// escolhida, guardada pela interface) ou um dos tons de `WALLPAPERS`.
    pub wallpaper: String,
    /// Baixar sozinho (D16), quando aparece na tela: fotos, áudios, vídeos e documentos (até 8 MB, 16 MB nos
    /// vídeos).
    pub auto_photos: bool,
    pub auto_audio: bool,
    pub auto_video: bool,
    pub auto_documents: bool,
    /// Som do aviso, entre os do Windows (`TONES`): "default" é o som padrão de avisos.
    pub notify_tone: String,
    /// Grupos em que "@todos" não avisa quando o grupo está silenciado (o padrão é avisar, como menção a você).
    pub quiet_everyone: Vec<String>,
    /// Modo discreto: lista, prévias e mensagens borradas até passar o mouse.
    pub discreet: bool,
    /// Redução de ruído no microfone das chamadas.
    pub noise_suppression: bool,
    /// Desfoque do fundo da câmera nas chamadas de vídeo.
    pub background_blur: bool,
    /// Tamanho do texto das mensagens, em porcentagem, separado do tamanho da interface.
    pub text_size: u32,
    /// Modo apresentação automático (0.1.14): ao compartilhar a tela, avisos sem prévia e modo discreto.
    pub presentation_auto: bool,
    /// Esconder o Ponte de capturas e compartilhamentos de tela (0.1.14): "never", "presenting" ou "always".
    pub capture_guard: String,
    /// Modo bateria (0.1.14): na bateria, não baixa vídeos e documentos sozinho e corta as animações.
    pub battery_saver: bool,
}

/// Faixa do tamanho do texto das mensagens (%).
pub const TEXT_MIN: u32 = 80;
pub const TEXT_MAX: u32 = 160;

/// Sons de aviso aceitos. Apps instalados fora da Microsoft Store só podem usar os sons do Windows.
pub const TONES: [&str; 5] = ["default", "im", "mail", "reminder", "sms"];

/// O som escolhido no formato do XML do aviso (`ms-winsoundevent:…`); `None` = o padrão do Windows.
pub fn tone_src(tone: &str) -> Option<&'static str> {
    match tone {
        "im" => Some("ms-winsoundevent:Notification.IM"),
        "mail" => Some("ms-winsoundevent:Notification.Mail"),
        "reminder" => Some("ms-winsoundevent:Notification.Reminder"),
        "sms" => Some("ms-winsoundevent:Notification.SMS"),
        _ => None,
    }
}

/// Papéis de parede aceitos (a interface tem as cores de cada tema).
pub const WALLPAPERS: [&str; 8] = [
    "default", "plain", "sage", "sand", "sky", "rose", "slate", "custom",
];

impl Default for Preferences {
    fn default() -> Self {
        Self {
            notify_messages: true,
            notify_groups: true,
            notify_calls: true,
            notify_preview: true,
            notify_sound: true,
            enter_sends: true,
            spellcheck: true,
            zoom: 100,
            start_with_windows: false,
            start_minimized: true,
            auto_update: true,
            dnd_until_ms: 0.0,
            dnd_schedule: false,
            dnd_from: 22 * 60,
            dnd_to: 7 * 60,
            global_shortcut: false,
            emoji_replace: true,
            wallpaper: "default".into(),
            auto_photos: true,
            auto_audio: false,
            auto_video: false,
            auto_documents: false,
            notify_tone: "default".into(),
            quiet_everyone: vec![],
            discreet: false,
            noise_suppression: true,
            background_blur: false,
            text_size: 100,
            presentation_auto: true,
            capture_guard: "presenting".into(),
            battery_saver: true,
        }
    }
}

impl Preferences {
    /// Corrige valores fora da faixa (arquivo editado à mão, versão antiga).
    pub fn sanitized(mut self) -> Self {
        self.zoom = self.zoom.clamp(ZOOM_MIN, ZOOM_MAX);
        self.text_size = self.text_size.clamp(TEXT_MIN, TEXT_MAX);
        self.dnd_from = self.dnd_from.min(DAY_MINUTES - 1);
        self.dnd_to = self.dnd_to.min(DAY_MINUTES - 1);
        // "doodles" era a opção dos desenhos antes de eles virarem o padrão.
        if self.wallpaper == "doodles" || !WALLPAPERS.contains(&self.wallpaper.as_str()) {
            "default".clone_into(&mut self.wallpaper);
        }
        if !TONES.contains(&self.notify_tone.as_str()) {
            "default".clone_into(&mut self.notify_tone);
        }
        if !crate::capture::GUARDS.contains(&self.capture_guard.as_str()) {
            "presenting".clone_into(&mut self.capture_guard);
        }
        self.quiet_everyone.retain(|j| j.ends_with("@g.us"));
        self.quiet_everyone.sort();
        self.quiet_everyone.dedup();
        self
    }
}

/// Mudaram (a interface aplica zoom, Enter e corretor na hora).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct PreferencesEvent(pub Preferences);

static CACHE: Mutex<Option<Preferences>> = Mutex::new(None);

/// Preferências salvas (ou as padrão, se o arquivo não existe ou está ilegível). Lidas do disco uma vez.
pub fn load(dir: &Path) -> Preferences {
    let mut c = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    c.get_or_insert_with(|| read(dir)).clone()
}

fn read(dir: &Path) -> Preferences {
    std::fs::read(dir.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<Preferences>(&b).ok())
        .unwrap_or_default()
        .sanitized()
}

pub fn save(dir: &Path, p: &Preferences) -> std::io::Result<()> {
    let tmp = dir.join(format!("{FILE}.tmp"));
    std::fs::write(&tmp, serde_json::to_vec(p).map_err(std::io::Error::other)?)?;
    std::fs::rename(tmp, dir.join(FILE))?;
    *CACHE.lock().unwrap_or_else(|p| p.into_inner()) = Some(p.clone());
    Ok(())
}

/// O texto do aviso de mensagem conforme as preferências: sem prévia, só "Nova mensagem".
pub fn toast_body(p: &Preferences, body: String) -> String {
    if p.notify_preview && !crate::presentation::active(p) {
        body
    } else {
        crate::ui_lang::tr("Nova mensagem").to_owned()
    }
}

/// Não perturbe ligado agora à mão (M08).
pub fn dnd_active(p: &Preferences, now_ms: i64) -> bool {
    p.dnd_until_ms < 0.0 || p.dnd_until_ms > now_ms as f64
}

pub const DAY_MINUTES: u32 = 24 * 60;

/// `minute` (desde a meia-noite) está no horário de `from` (incluso) a `to` (excluso); atravessa a meia-noite
/// quando `from` > `to`. Início igual ao fim = horário vazio.
pub fn in_window(from: u32, to: u32, minute: u32) -> bool {
    if from <= to {
        (from..to).contains(&minute)
    } else {
        minute >= from || minute < to
    }
}

/// Não perturbe valendo agora: ligado à mão ou dentro do horário diário. `minute` = hora local em minutos.
pub fn dnd_now(p: &Preferences, now_ms: i64, minute: u32) -> bool {
    dnd_active(p, now_ms) || (p.dnd_schedule && in_window(p.dnd_from, p.dnd_to, minute))
}

/// Hora local deste computador, em minutos desde a meia-noite.
#[cfg(windows)]
pub fn local_minute() -> u32 {
    // SAFETY: GetLocalTime só preenche e devolve uma estrutura, sem ponteiros nossos.
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    u32::from(t.wHour) * 60 + u32::from(t.wMinute)
}

#[cfg(not(windows))]
pub fn local_minute() -> u32 {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    u32::try_from((secs / 60) % u64::from(DAY_MINUTES)).unwrap_or(0)
}

/// Se a conversa deve avisar, pelo tipo.
pub fn notifies(p: &Preferences, group: bool) -> bool {
    if group {
        p.notify_groups
    } else {
        p.notify_messages
    }
}

/// Iniciar com o Windows: o valor na chave `Run` do usuário (nenhuma permissão de administrador).
#[cfg(windows)]
pub mod autostart {
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
        RegCreateKeyExW, RegDeleteValueW, RegSetValueExW,
    };
    use windows::core::HSTRING;

    pub const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    pub const NAME: &str = "Ponte Messenger";

    fn ok(e: WIN32_ERROR) -> Result<(), String> {
        if e.is_ok() {
            Ok(())
        } else {
            Err(windows::core::Error::from(e.to_hresult()).to_string())
        }
    }

    /// Grava (`Some`) ou apaga (`None`) o valor `name` em `HKCU\subkey`.
    pub fn set(subkey: &str, name: &str, command: Option<&str>) -> Result<(), String> {
        // SAFETY: chamadas documentadas do registro; a chave aberta é fechada no fim.
        unsafe {
            let mut key = HKEY::default();
            ok(RegCreateKeyExW(
                HKEY_CURRENT_USER,
                &HSTRING::from(subkey),
                None,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut key,
                None,
            ))?;
            let r = match command {
                Some(cmd) => {
                    let wide: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
                    let bytes =
                        std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2);
                    ok(RegSetValueExW(
                        key,
                        &HSTRING::from(name),
                        None,
                        REG_SZ,
                        Some(bytes),
                    ))
                }
                None => {
                    let e = RegDeleteValueW(key, &HSTRING::from(name));
                    if e == ERROR_FILE_NOT_FOUND {
                        Ok(())
                    } else {
                        ok(e)
                    }
                }
            };
            let _ = RegCloseKey(key);
            r
        }
    }

    /// O comando que o Windows roda ao entrar: este executável, só na bandeja se pedido.
    pub fn command(minimized: bool) -> Result<String, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let exe = exe.to_string_lossy();
        Ok(if minimized {
            format!("\"{exe}\" --minimized")
        } else {
            format!("\"{exe}\"")
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Usa uma chave de teste própria (não a `Run`), criada e apagada aqui.
        #[test]
        fn writes_and_removes_value() {
            let sub = format!(r"Software\PonteMessengerTeste\{}", std::process::id());
            set(&sub, NAME, Some(r#""C:\x\ponte.exe" --minimized"#)).unwrap();
            set(&sub, NAME, None).unwrap();
            set(&sub, NAME, None).unwrap(); // apagar o que não existe não é erro
            // SAFETY: apaga a chave de teste criada acima.
            unsafe {
                let _ = windows::Win32::System::Registry::RegDeleteTreeW(
                    HKEY_CURRENT_USER,
                    &HSTRING::from(r"Software\PonteMessengerTeste"),
                );
            }
            assert!(command(true).unwrap().ends_with("--minimized"));
        }
    }
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn get_preferences(core: State<'_, Core>) -> Result<Preferences, String> {
    Ok(load(&core.dir))
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn set_preferences(
    app: AppHandle,
    core: State<'_, Core>,
    prefs: Preferences,
) -> Result<(), String> {
    let prefs = prefs.sanitized();
    let old = load(&core.dir);
    #[cfg(windows)]
    if old.start_with_windows != prefs.start_with_windows
        || old.start_minimized != prefs.start_minimized
    {
        let cmd = if prefs.start_with_windows {
            Some(autostart::command(prefs.start_minimized)?)
        } else {
            None
        };
        autostart::set(autostart::RUN, autostart::NAME, cmd.as_deref())?;
    }
    save(&core.dir, &prefs).map_err(|e| e.to_string())?;
    if old.global_shortcut != prefs.global_shortcut {
        crate::hotkey::apply(&app, prefs.global_shortcut);
    }
    if old.noise_suppression != prefs.noise_suppression {
        crate::calls::set_noise_suppression(prefs.noise_suppression);
    }
    if old.background_blur != prefs.background_blur {
        crate::calls::set_background_blur(prefs.background_blur);
    }
    let guard_changed = old.capture_guard != prefs.capture_guard;
    let _ = PreferencesEvent(prefs).emit(&app);
    crate::tray::refresh(&app);
    if guard_changed {
        crate::capture::apply(&app);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_loads_and_tolerates_garbage() {
        let dir = std::env::temp_dir().join(format!("ponte-prefs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(read(&dir), Preferences::default());
        let p = Preferences {
            notify_groups: false,
            zoom: 125,
            ..Default::default()
        };
        save(&dir, &p).unwrap();
        assert_eq!(read(&dir), p);
        // Campo que falta: o padrão; zoom fora da faixa: corrigido.
        std::fs::write(dir.join(FILE), br#"{"zoom": 400, "enter_sends": false}"#).unwrap();
        let r = read(&dir);
        assert_eq!(
            (r.zoom, r.enter_sends, r.notify_messages),
            (ZOOM_MAX, false, true)
        );
        std::fs::write(dir.join(FILE), b"lixo").unwrap();
        assert_eq!(read(&dir), Preferences::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn notification_rules() {
        let mut p = Preferences::default();
        assert!(notifies(&p, true) && notifies(&p, false));
        p.notify_groups = false;
        assert!(!notifies(&p, true) && notifies(&p, false));
        assert_eq!(toast_body(&p, "oi".into()), "oi");
        p.notify_preview = false;
        assert_eq!(toast_body(&p, "segredo".into()), "Nova mensagem");
    }
}

#[cfg(test)]
mod dnd_tests {
    use super::*;

    #[test]
    fn do_not_disturb_window() {
        let mut p = Preferences::default();
        assert!(!dnd_active(&p, 1_000));
        p.dnd_until_ms = 2_000.0;
        assert!(dnd_active(&p, 1_000));
        assert!(!dnd_active(&p, 2_000), "termina no horário marcado");
        p.dnd_until_ms = -1.0;
        assert!(dnd_active(&p, i64::MAX / 2), "até desligar");
    }

    #[test]
    fn daily_schedule() {
        // 22h às 7h: atravessa a meia-noite.
        assert!(in_window(1320, 420, 1320) && in_window(1320, 420, 0) && in_window(1320, 420, 419));
        assert!(
            !in_window(1320, 420, 420) && !in_window(1320, 420, 720) && !in_window(1320, 420, 1319)
        );
        // 13h às 14h, no mesmo dia.
        assert!(in_window(780, 840, 780) && !in_window(780, 840, 840) && !in_window(780, 840, 0));
        // Início igual ao fim: nunca.
        assert!(!in_window(600, 600, 600));
        let mut p = Preferences::default();
        assert!(!dnd_now(&p, 0, 1380), "horário desligado");
        p.dnd_schedule = true;
        assert!(dnd_now(&p, 0, 1380) && !dnd_now(&p, 0, 600));
        p.dnd_until_ms = -1.0;
        assert!(dnd_now(&p, 0, 600), "ligado à mão vale fora do horário");
        let s = Preferences {
            dnd_from: 99_999,
            dnd_to: 5_000,
            ..Preferences::default()
        }
        .sanitized();
        assert_eq!((s.dnd_from, s.dnd_to), (1439, 1439));
    }
}
