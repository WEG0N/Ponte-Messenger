//! Avisos do Windows (Fase 7), a partir do protótipo S6: o app é registrado no Windows (AUMID em HKCU) e cada
//! conversa tem um aviso próprio, que se atualiza a cada mensagem. Pelo aviso dá para responder, marcar como lida ou
//! abrir a conversa. O clique chega ao processo enquanto o app está aberto ou na bandeja; abrir o app fechado por um
//! aviso antigo depende do ativador COM, que o instalador registra (Fase 14).

/// Identidade do app no Windows (avisos e barra de tarefas).
pub const AUMID: &str = "PonteMessenger.App";

/// O que o usuário fez no aviso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToastAction {
    Open { chat: String },
    Reply { chat: String, text: String },
    Read { chat: String },
}

/// Conteúdo de um aviso.
pub struct Toast {
    pub chat: String,
    pub title: String,
    pub body: String,
    /// Mensagens novas nesta conversa desde a última leitura.
    pub count: u32,
}

/// Texto seguro dentro do XML do aviso (nada vindo de mensagens vira marcação).
pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if c.is_control() && c != '\n' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// Prévia curta (avisos não mostram mensagens inteiras).
pub fn clip(s: &str, max: usize) -> String {
    let t: String = s.chars().take(max).collect();
    if s.chars().count() > max {
        format!("{t}…")
    } else {
        t
    }
}

pub fn toast_xml(t: &Toast) -> String {
    let chat = xml_escape(&t.chat);
    let more = if t.count > 1 {
        format!("<text>{} mensagens novas</text>", t.count)
    } else {
        String::new()
    };
    format!(
        r#"<toast launch="action=open&amp;chat={chat}" displayTimestamp="" >
  <visual><binding template="ToastGeneric">
    <text>{title}</text>
    <text>{body}</text>
    {more}
  </binding></visual>
  <actions>
    <input id="reply" type="text" placeHolderContent="Responder"/>
    <action content="Enviar" arguments="action=reply&amp;chat={chat}" activationType="foreground" hint-inputId="reply"/>
    <action content="Marcar como lida" arguments="action=read&amp;chat={chat}" activationType="foreground"/>
  </actions>
</toast>"#,
        title = xml_escape(&clip(&t.title, 80)),
        body = xml_escape(&clip(&t.body, 200)),
    )
    .replace(r#" displayTimestamp="" "#, "")
}

/// "action=reply&chat=…" (+ texto digitado) → ação.
pub fn parse_action(args: &str, reply: Option<String>) -> Option<ToastAction> {
    let mut action = "open";
    let mut chat = None;
    for kv in args.split('&') {
        match kv.split_once('=') {
            Some(("action", v)) => {
                action = if v == "reply" {
                    "reply"
                } else if v == "read" {
                    "read"
                } else {
                    "open"
                }
            }
            Some(("chat", v)) if v.contains('@') => chat = Some(v.to_owned()),
            _ => {}
        }
    }
    let chat = chat?;
    Some(match action {
        "reply" => ToastAction::Reply {
            chat,
            text: reply.filter(|t| !t.trim().is_empty())?,
        },
        "read" => ToastAction::Read { chat },
        _ => ToastAction::Open { chat },
    })
}

/// Marca da conversa no histórico de avisos (até 64 caracteres).
fn tag_for(chat: &str) -> String {
    chat.chars().take(64).collect()
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::Data::Xml::Dom::XmlDocument;
    use windows::Foundation::{IPropertyValue, TypedEventHandler};
    use windows::UI::Notifications::{
        ToastActivatedEventArgs, ToastNotification, ToastNotificationManager,
    };
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    use windows::core::{HSTRING, IInspectable, Interface, PCWSTR};

    fn reg_sz(key: &str, name: &str, value: &str) -> Result<(), String> {
        let k = HSTRING::from(key);
        let n = HSTRING::from(name);
        let wide: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
        // SAFETY: ponteiros válidos durante a chamada; tamanho em bytes, com o terminador.
        let err = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(k.as_ptr()),
                PCWSTR(n.as_ptr()),
                REG_SZ.0,
                Some(wide.as_ptr().cast()),
                (wide.len() * 2) as u32,
            )
        };
        if err.is_err() {
            Err(format!("registro falhou: {err:?}"))
        } else {
            Ok(())
        }
    }

    /// Registra o app para avisos (nome e ícone) e identifica o processo. Idempotente.
    pub fn register(icon: &std::path::Path) -> Result<(), String> {
        let key = format!("Software\\Classes\\AppUserModelId\\{AUMID}");
        reg_sz(&key, "DisplayName", "Ponte Messenger")?;
        reg_sz(&key, "IconUri", &icon.to_string_lossy())?;
        // SAFETY: chamada simples com HSTRING válido.
        unsafe { SetCurrentProcessExplicitAppUserModelID(&HSTRING::from(AUMID)) }
            .map_err(|e| e.to_string())
    }

    pub fn show(
        t: &Toast,
        tx: tokio::sync::mpsc::UnboundedSender<ToastAction>,
    ) -> Result<(), String> {
        let s = |e: windows::core::Error| e.to_string();
        let doc = XmlDocument::new().map_err(s)?;
        doc.LoadXml(&HSTRING::from(toast_xml(t))).map_err(s)?;
        let toast = ToastNotification::CreateToastNotification(&doc).map_err(s)?;
        toast.SetTag(&HSTRING::from(tag_for(&t.chat))).map_err(s)?;
        toast
            .Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
                move |_, args| {
                    if let Some(a) = args
                        .as_ref()
                        .and_then(|a| a.cast::<ToastActivatedEventArgs>().ok())
                    {
                        let arguments = a.Arguments()?.to_string();
                        let reply = a
                            .UserInput()
                            .ok()
                            .and_then(|set| set.Lookup(&HSTRING::from("reply")).ok())
                            .and_then(|v| v.cast::<IPropertyValue>().ok())
                            .and_then(|v| v.GetString().ok())
                            .map(|s| s.to_string());
                        if let Some(act) = parse_action(&arguments, reply) {
                            let _ = tx.send(act);
                        }
                    }
                    Ok(())
                },
            ))
            .map_err(s)?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(AUMID))
            .map_err(s)?
            .Show(&toast)
            .map_err(s)
    }

    /// Tira da central de avisos os avisos da conversa (quando ela é lida).
    pub fn remove(chat: &str) {
        if let Ok(h) = ToastNotificationManager::History() {
            let _ = h.RemoveGroupedTagWithId(
                &HSTRING::from(tag_for(chat)),
                &HSTRING::new(),
                &HSTRING::from(AUMID),
            );
            let _ = h.Remove(&HSTRING::from(tag_for(chat)));
        }
    }
}

#[cfg(windows)]
pub use win::{register, remove, show};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xml_is_escaped_and_actions_parse() {
        let t = Toast {
            chat: "5511900000001@s.whatsapp.net".into(),
            title: "Ana <b>&".into(),
            body: "oi\"</text><text>injetado".into(),
            count: 3,
        };
        let x = toast_xml(&t);
        assert!(x.contains("Ana &lt;b&gt;&amp;"));
        assert!(
            !x.contains("</text><text>injetado"),
            "texto da mensagem não vira marcação"
        );
        assert!(x.contains("3 mensagens novas"));
        assert_eq!(
            parse_action(
                "action=reply&chat=5511900000001@s.whatsapp.net",
                Some("tudo bem".into())
            ),
            Some(ToastAction::Reply {
                chat: "5511900000001@s.whatsapp.net".into(),
                text: "tudo bem".into()
            })
        );
        assert_eq!(
            parse_action("action=reply&chat=a@b", Some("  ".into())),
            None,
            "resposta vazia não envia"
        );
        assert_eq!(
            parse_action("action=read&chat=a@b", None),
            Some(ToastAction::Read { chat: "a@b".into() })
        );
        assert_eq!(
            parse_action("action=open&chat=a@b", None),
            Some(ToastAction::Open { chat: "a@b".into() })
        );
        assert_eq!(parse_action("action=open&chat=semarroba", None), None);
        assert_eq!(clip("abcdef", 3), "abc…");
    }
}
