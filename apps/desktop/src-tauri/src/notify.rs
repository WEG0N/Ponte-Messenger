//! Avisos do Windows (Fase 7), a partir do protótipo S6: o app é registrado no Windows (AUMID em HKCU) e cada
//! conversa tem um aviso próprio, que se atualiza a cada mensagem. Pelo aviso dá para responder, marcar como lida ou
//! abrir a conversa. O clique chega ao processo enquanto o app está aberto ou na bandeja; abrir o app fechado por um
//! aviso antigo depende do ativador COM, que o instalador registra (Fase 14).

/// Identidade do app no Windows (avisos e barra de tarefas).
pub const AUMID: &str = "PonteMessenger.App";

/// O que o usuário fez no aviso.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToastAction {
    Open {
        chat: String,
    },
    Reply {
        chat: String,
        text: String,
    },
    Read {
        chat: String,
    },
    /// Chamada recebida (J01): atender ou recusar pelo aviso.
    AcceptCall {
        call: String,
    },
    DeclineCall {
        call: String,
    },
}

/// "Conversa" dos avisos de conversas trancadas (B10): o clique só abre o app.
pub const LOCKED_CHAT: &str = "trancada@ponte";

/// Conteúdo de um aviso.
pub struct Toast {
    pub chat: String,
    pub title: String,
    pub body: String,
    /// Mensagens novas nesta conversa desde a última leitura.
    pub count: u32,
    /// Sem som (L02).
    pub silent: bool,
    /// Foto da conversa (arquivo local já decifrado), mostrada redonda no aviso.
    pub image: Option<std::path::PathBuf>,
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
        format!("<text>{}</text>", crate::ui_lang::new_messages(t.count))
    } else {
        String::new()
    };
    let audio = if t.silent {
        r#"<audio silent="true"/>"#
    } else {
        ""
    };
    let image = t.image.as_ref().map_or(String::new(), |p| {
        let url = format!(
            "file:///{}",
            p.to_string_lossy()
                .replace('\\', "/")
                .trim_start_matches('/')
        );
        format!(
            r#"<image placement="appLogoOverride" hint-crop="circle" src="{}"/>"#,
            xml_escape(&url)
        )
    });
    format!(
        r#"<toast launch="action=open&amp;chat={chat}" displayTimestamp="" >
  <visual><binding template="ToastGeneric">
    {image}
    <text>{title}</text>
    <text>{body}</text>
    {more}
  </binding></visual>
  <actions>
    <input id="reply" type="text" placeHolderContent="{reply}"/>
    <action content="{send}" arguments="action=reply&amp;chat={chat}" activationType="foreground" hint-inputId="reply"/>
    <action content="{read}" arguments="action=read&amp;chat={chat}" activationType="foreground"/>
  </actions>
  {audio}
</toast>"#,
        title = xml_escape(&clip(&t.title, 80)),
        body = xml_escape(&clip(&t.body, 200)),
        reply = crate::ui_lang::tr("Responder"),
        send = crate::ui_lang::tr("Enviar"),
        read = crate::ui_lang::tr("Marcar como lida"),
    )
    .replace(r#" displayTimestamp="" "#, "")
}

/// Aviso de chamada recebida (J01): toque de chamada em repetição, fica na tela até atender ou recusar.
/// `can_accept`: só chamadas de voz 1:1 são atendidas aqui (vídeo e grupo, no celular, por enquanto).
pub fn call_toast_xml(call_id: &str, name: &str, kind: &str, can_accept: bool) -> String {
    let id = xml_escape(call_id);
    let accept = if can_accept {
        format!(
            r#"<action content="{answer}" arguments="action=call_accept&amp;call={id}" activationType="foreground"/>"#,
            answer = crate::ui_lang::tr("Atender")
        )
    } else {
        String::new()
    };
    let hint = if can_accept {
        String::new()
    } else {
        format!("<text>{}</text>", crate::ui_lang::tr("Atenda pelo celular"))
    };
    format!(
        r#"<toast scenario="incomingCall" launch="action=call_open&amp;call={id}">
  <visual><binding template="ToastGeneric">
    <text>{name}</text>
    <text>{kind}</text>
    {hint}
  </binding></visual>
  <audio src="ms-winsoundevent:Notification.Looping.Call" loop="true"/>
  <actions>
    {accept}
    <action content="{decline}" arguments="action=call_decline&amp;call={id}" activationType="foreground"/>
  </actions>
</toast>"#,
        name = xml_escape(&clip(name, 80)),
        kind = xml_escape(kind),
        decline = crate::ui_lang::tr("Recusar"),
    )
}

/// "action=reply&chat=…" (+ texto digitado) → ação.
pub fn parse_action(args: &str, reply: Option<String>) -> Option<ToastAction> {
    let mut action = "open";
    let mut chat = None;
    let mut call = None;
    for kv in args.split('&') {
        if let Some(("call", v)) = kv.split_once('=')
            && !v.is_empty()
            && v.len() <= 128
            && v.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            call = Some(v.to_owned());
        }
        if let Some(("action", v @ ("call_accept" | "call_decline" | "call_open"))) =
            kv.split_once('=')
        {
            action = v;
            continue;
        }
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
    match (action, call) {
        ("call_accept", Some(call)) => return Some(ToastAction::AcceptCall { call }),
        ("call_decline", Some(call)) => return Some(ToastAction::DeclineCall { call }),
        ("call_open" | "call_accept" | "call_decline", _) => return None,
        _ => {}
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
        show_xml(&toast_xml(t), &tag_for(&t.chat), tx)
    }

    /// Aviso de chamada recebida (J01).
    pub fn show_call(
        call_id: &str,
        name: &str,
        kind: &str,
        can_accept: bool,
        tx: tokio::sync::mpsc::UnboundedSender<ToastAction>,
    ) -> Result<(), String> {
        show_xml(
            &call_toast_xml(call_id, name, kind, can_accept),
            &call_tag(call_id),
            tx,
        )
    }

    /// Tira o aviso da chamada (atendida, recusada ou encerrada).
    pub fn remove_call(call_id: &str) {
        if let Ok(h) = ToastNotificationManager::History() {
            let _ = h.RemoveGroupedTagWithId(
                &HSTRING::from(call_tag(call_id)),
                &HSTRING::new(),
                &HSTRING::from(AUMID),
            );
            let _ = h.Remove(&HSTRING::from(call_tag(call_id)));
        }
    }

    fn call_tag(call_id: &str) -> String {
        format!("call-{}", call_id.chars().take(58).collect::<String>())
    }

    fn show_xml(
        xml: &str,
        tag: &str,
        tx: tokio::sync::mpsc::UnboundedSender<ToastAction>,
    ) -> Result<(), String> {
        let s = |e: windows::core::Error| e.to_string();
        let doc = XmlDocument::new().map_err(s)?;
        doc.LoadXml(&HSTRING::from(xml)).map_err(s)?;
        let toast = ToastNotification::CreateToastNotification(&doc).map_err(s)?;
        toast.SetTag(&HSTRING::from(tag)).map_err(s)?;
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
pub use win::{register, remove, remove_call, show, show_call};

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
            silent: true,
            image: Some(std::path::PathBuf::from(r"C:\Dados\media\avisos\ab12.jpg")),
        };
        let x = toast_xml(&t);
        assert!(x.contains(
            r#"<image placement="appLogoOverride" hint-crop="circle" src="file:///C:/Dados/media/avisos/ab12.jpg"/>"#
        ));
        assert!(x.contains("Ana &lt;b&gt;&amp;"));
        assert!(x.contains(r#"<audio silent="true"/>"#), "sem som");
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
        // Chamadas: atender/recusar pelo aviso, com id de chamada válido.
        assert_eq!(
            parse_action("action=call_accept&call=ABC123", None),
            Some(ToastAction::AcceptCall {
                call: "ABC123".into()
            })
        );
        assert_eq!(
            parse_action("action=call_decline&call=ABC123", None),
            Some(ToastAction::DeclineCall {
                call: "ABC123".into()
            })
        );
        assert_eq!(parse_action("action=call_accept&call=a<b", None), None);
        let x = call_toast_xml("ID1", "Ana <script>", "Chamada de voz", true);
        assert!(
            x.contains(r#"scenario="incomingCall""#)
                && x.contains("Atender")
                && x.contains("Ana &lt;script&gt;")
        );
        assert!(!call_toast_xml("ID1", "Ana", "Chamada de vídeo", false).contains("Atender"));
        assert_eq!(clip("abcdef", 3), "abc…");
    }
}
