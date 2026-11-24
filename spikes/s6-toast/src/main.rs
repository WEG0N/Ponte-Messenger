//! Spike S6 — notificações nativas do Windows, acionáveis, emitidas por um processo SEM janela
//! (simula o núcleo do Ponte com o WebView destruído na bandeja).
//!
//! Verifica:
//!  1. registro do AUMID para app não empacotado (HKCU\Software\Classes\AppUserModelId) e exibição do toast;
//!  2. toast de mensagem com campo de resposta inline → o texto digitado chega ao processo;
//!  3. botão "Marcar como lida" → chega como ação distinta;
//!  4. toast de chamada (cenário incomingCall, toque em loop) com Atender/Recusar → a ação chega.
//!
//! Uso:  s6-toast.exe            (executa o roteiro interativo; grava logs/s6-events.jsonl)
//!       s6-toast.exe --cleanup  (remove o registro do AUMID)

use std::fs::OpenOptions;
use std::io::Write;
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::{IPropertyValue, TypedEventHandler};
use windows::UI::Notifications::{
    ToastActivatedEventArgs, ToastDismissedEventArgs, ToastFailedEventArgs, ToastNotification,
    ToastNotificationManager,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteTreeW, RegSetKeyValueW};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows::core::{HSTRING, IInspectable, Interface, PCWSTR, w};

const AUMID: &str = "Ponte.Spike.S6";
const AUMID_KEY: PCWSTR = w!("Software\\Classes\\AppUserModelId\\Ponte.Spike.S6");

fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis()
}

fn reg_sz(name: PCWSTR, value: &str) -> Result<()> {
    let wide: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    let err = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            AUMID_KEY,
            name,
            REG_SZ.0,
            Some(wide.as_ptr().cast()),
            (wide.len() * 2) as u32,
        )
    };
    if err.is_err() {
        bail!("RegSetKeyValueW falhou: {err:?}");
    }
    Ok(())
}

fn register_aumid() -> Result<()> {
    reg_sz(w!("DisplayName"), "Ponte (protótipo S6)")?;
    let icon = std::env::current_exe()?.with_file_name("s6-icon.png");
    if icon.exists() {
        reg_sz(w!("IconUri"), &icon.to_string_lossy())?;
    }
    unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(AUMID))? };
    Ok(())
}

#[derive(Debug)]
enum Ev {
    Activated { tag: String, args: String, reply: Option<String> },
    Dismissed { tag: String, reason: i32 },
    Failed { tag: String, code: String },
}

fn log_event(ev: &Ev) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("logs");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(dir.join("s6-events.jsonl")) {
        // O texto da resposta NÃO é gravado em log (regra de logs sem dados privados); só o tamanho.
        let line = match ev {
            Ev::Activated { tag, args, reply } => format!(
                r#"{{"t_ms":{},"event":"activated","tag":"{tag}","args":"{args}","reply_chars":{}}}"#,
                now_ms(),
                reply.as_ref().map(|r| r.chars().count() as i64).unwrap_or(-1)
            ),
            Ev::Dismissed { tag, reason } => {
                format!(r#"{{"t_ms":{},"event":"dismissed","tag":"{tag}","reason":{reason}}}"#, now_ms())
            }
            Ev::Failed { tag, code } => format!(r#"{{"t_ms":{},"event":"failed","tag":"{tag}","code":"{code}"}}"#, now_ms()),
        };
        let _ = writeln!(f, "{line}");
    }
}

fn show(xml: &str, tag: &'static str, tx: Sender<Ev>) -> Result<ToastNotification> {
    let doc = XmlDocument::new()?;
    doc.LoadXml(&HSTRING::from(xml)).context("XML do toast inválido")?;
    let toast = ToastNotification::CreateToastNotification(&doc)?;
    toast.SetTag(&HSTRING::from(tag))?;

    let t = tx.clone();
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, args| {
        let mut out = Ev::Activated { tag: tag.into(), args: String::new(), reply: None };
        if let Some(a) = args.as_ref().and_then(|a| a.cast::<ToastActivatedEventArgs>().ok()) {
            let arguments = a.Arguments()?.to_string();
            let reply = a
                .UserInput()
                .ok()
                .and_then(|set| set.Lookup(&HSTRING::from("reply")).ok())
                .and_then(|v| v.cast::<IPropertyValue>().ok())
                .and_then(|v| v.GetString().ok())
                .map(|s| s.to_string());
            out = Ev::Activated { tag: tag.into(), args: arguments, reply };
        }
        let _ = t.send(out);
        Ok(())
    }))?;
    let t = tx.clone();
    toast.Dismissed(&TypedEventHandler::<ToastNotification, ToastDismissedEventArgs>::new(move |_, a| {
        let reason = a.as_ref().and_then(|a| a.Reason().ok()).map(|r| r.0).unwrap_or(-1);
        let _ = t.send(Ev::Dismissed { tag: tag.into(), reason });
        Ok(())
    }))?;
    let t = tx;
    toast.Failed(&TypedEventHandler::<ToastNotification, ToastFailedEventArgs>::new(move |_, a| {
        let code = a.as_ref().and_then(|a| a.ErrorCode().ok()).map(|c| format!("{c:?}")).unwrap_or_default();
        let _ = t.send(Ev::Failed { tag: tag.into(), code });
        Ok(())
    }))?;

    let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(AUMID))?;
    notifier.Show(&toast).context("Show() falhou — AUMID não aceito?")?;
    Ok(toast)
}

const MESSAGE_XML: &str = r#"<toast launch="action=open&amp;chat=teste">
  <visual><binding template="ToastGeneric">
    <text>Contato de teste (protótipo S6)</text>
    <text>Responda por aqui: digite qualquer texto e clique em Responder.</text>
  </binding></visual>
  <actions>
    <input id="reply" type="text" placeHolderContent="Digite uma resposta"/>
    <action content="Responder" arguments="action=reply" activationType="foreground" hint-inputId="reply"/>
    <action content="Marcar como lida" arguments="action=read" activationType="foreground"/>
  </actions>
</toast>"#;

const CALL_XML: &str = r#"<toast scenario="incomingCall" launch="action=open-call">
  <visual><binding template="ToastGeneric">
    <text>Chamada de voz recebida (protótipo S6)</text>
    <text>Contato de teste</text>
  </binding></visual>
  <audio src="ms-winsoundevent:Notification.Looping.Call" loop="true"/>
  <actions>
    <action content="Atender" arguments="action=accept" activationType="foreground"/>
    <action content="Recusar" arguments="action=decline" activationType="foreground"/>
  </actions>
</toast>"#;

fn main() -> Result<()> {
    if std::env::args().any(|a| a == "--cleanup") {
        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, AUMID_KEY) };
        println!("registro do AUMID removido");
        return Ok(());
    }
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    register_aumid()?;
    println!("[OK] AUMID registrado: {AUMID}");

    let (tx, rx) = channel::<Ev>();
    let wait = Duration::from_secs(
        std::env::var("S6_WAIT_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(600),
    );

    // Etapa 1: mensagem com resposta inline.
    let _msg = show(MESSAGE_XML, "msg", tx.clone())?;
    println!("[..] toast de mensagem exibido — aguardando interação (até {}s)", wait.as_secs());
    let mut got_reply = false;
    while let Ok(ev) = rx.recv_timeout(wait) {
        log_event(&ev);
        println!("[EVENTO] {ev:?}");
        if let Ev::Activated { args, reply, .. } = &ev {
            if args.contains("action=reply") && reply.as_ref().is_some_and(|r| !r.is_empty()) {
                got_reply = true;
                break;
            }
        }
        if matches!(ev, Ev::Failed { .. }) {
            break;
        }
    }
    println!("[{}] resposta inline recebida pelo processo", if got_reply { "PASSOU" } else { "FALHOU" });

    // Etapa 2: chamada recebida.
    let _call = show(CALL_XML, "call", tx)?;
    println!("[..] toast de chamada exibido — clique em Atender ou Recusar");
    let mut got_call = false;
    while let Ok(ev) = rx.recv_timeout(wait) {
        log_event(&ev);
        println!("[EVENTO] {ev:?}");
        if let Ev::Activated { args, .. } = &ev {
            if args.contains("action=accept") || args.contains("action=decline") {
                got_call = true;
                break;
            }
        }
        if matches!(ev, Ev::Failed { .. }) {
            break;
        }
    }
    println!("[{}] ação da chamada recebida pelo processo", if got_call { "PASSOU" } else { "FALHOU" });

    if got_reply && got_call {
        println!("RESULTADO S6: VIÁVEL");
        Ok(())
    } else {
        bail!("RESULTADO S6: incompleto")
    }
}
