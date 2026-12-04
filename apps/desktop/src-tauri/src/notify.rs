//! Avisos do Windows (Fase 7), a partir do protótipo S6: o app é registrado no Windows (AUMID em HKCU) e cada
//! conversa tem um aviso próprio, que se atualiza a cada mensagem. Pelo aviso dá para responder, marcar como lida ou
//! abrir a conversa. O clique chega ao processo pelo evento do aviso enquanto o app está aberto ou na bandeja. Um
//! aviso antigo, de uma abertura anterior, chega pelo ativador COM: o app registra a classe em HKCU ao abrir e o
//! Windows o abre (na bandeja) para entregar o clique; o desinstalador apaga o registro.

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

/// Classe COM do ativador dos avisos (a mesma no `installer-hooks.nsh`, que a apaga ao desinstalar).
pub const ACTIVATOR_CLSID: &str = "{F119F91D-974E-47C3-96C2-F15551CCBEF0}";
/// Argumento com que o Windows abre o app pelo ativador: o app começa na bandeja e o clique decide se abre a janela.
pub const ACTIVATED_ARG: &str = "-ToastActivated";

/// O mesmo clique pode chegar pelos dois caminhos (evento do aviso e ativador COM): a repetição da mesma ação em até
/// 2 segundos é descartada, para uma resposta não sair duas vezes.
#[derive(Default)]
pub struct Dedup {
    last: Option<(ToastAction, std::time::Instant)>,
}

impl Dedup {
    pub fn fresh(&mut self, act: &ToastAction, now: std::time::Instant) -> bool {
        let repeated = matches!(&self.last, Some((a, t))
            if a == act && now.saturating_duration_since(*t) < std::time::Duration::from_secs(2));
        self.last = Some((act.clone(), now));
        !repeated
    }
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
    /// Som escolhido (`ms-winsoundevent:…`); `None` = o padrão do Windows.
    pub tone: Option<&'static str>,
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
        r#"<audio silent="true"/>"#.to_owned()
    } else {
        t.tone
            .map_or(String::new(), |src| format!(r#"<audio src="{src}"/>"#))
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
    use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_POINTER};
    use windows::Win32::System::Com::{
        CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoInitializeEx, CoRegisterClassObject,
        IClassFactory, IClassFactory_Impl, REGCLS_MULTIPLEUSE,
    };
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    use windows::Win32::UI::Notifications::{
        INotificationActivationCallback, INotificationActivationCallback_Impl,
        NOTIFICATION_USER_INPUT_DATA,
    };
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    use windows::core::{
        BOOL, GUID, HSTRING, IInspectable, IUnknown, Interface, PCWSTR, Ref, implement,
    };

    type Tx = tokio::sync::mpsc::UnboundedSender<ToastAction>;

    pub(super) const CLSID: GUID = GUID::from_u128(0xf119f91d_974e_47c3_96c2_f15551ccbef0);

    /// Texto vindo do Windows (terminado em zero), ou vazio.
    fn wide(p: &PCWSTR) -> Option<String> {
        if p.is_null() {
            return None;
        }
        // SAFETY: o Windows passa textos válidos, terminados em zero, durante a chamada.
        unsafe { p.to_string() }.ok()
    }

    /// Recebe o clique num aviso de uma abertura anterior.
    #[implement(INotificationActivationCallback)]
    struct Activator(Tx);

    impl INotificationActivationCallback_Impl for Activator_Impl {
        fn Activate(
            &self,
            _aumid: &PCWSTR,
            args: &PCWSTR,
            data: *const NOTIFICATION_USER_INPUT_DATA,
            count: u32,
        ) -> windows::core::Result<()> {
            let inputs = if data.is_null() {
                &[][..]
            } else {
                // SAFETY: `data` aponta para `count` itens válidos durante a chamada.
                unsafe { std::slice::from_raw_parts(data, count as usize) }
            };
            let reply = inputs
                .iter()
                .find(|d| wide(&d.Key).as_deref() == Some("reply"))
                .and_then(|d| wide(&d.Value));
            if let Some(act) = parse_action(&wide(args).unwrap_or_default(), reply) {
                let _ = self.0.send(act);
            }
            Ok(())
        }
    }

    #[implement(IClassFactory)]
    struct Factory(Tx);

    impl IClassFactory_Impl for Factory_Impl {
        fn CreateInstance(
            &self,
            outer: Ref<IUnknown>,
            riid: *const GUID,
            ppv: *mut *mut core::ffi::c_void,
        ) -> windows::core::Result<()> {
            if ppv.is_null() {
                return Err(E_POINTER.into());
            }
            // SAFETY: `ppv` não é nulo (conferido acima).
            unsafe { *ppv = std::ptr::null_mut() };
            if !outer.is_null() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let cb: INotificationActivationCallback = Activator(self.0.clone()).into();
            // SAFETY: `riid` e `ppv` vêm do COM e valem durante a chamada.
            unsafe { cb.query(riid, ppv) }.ok()
        }

        fn LockServer(&self, _lock: BOOL) -> windows::core::Result<()> {
            Ok(())
        }
    }

    /// Registra a classe do ativador no processo (numa thread própria, que fica viva com o registro).
    pub fn serve_activator(tx: Tx) {
        let spawned = std::thread::Builder::new()
            .name("avisos-com".into())
            .spawn(move || {
                // SAFETY: inicializa o COM (MTA) nesta thread, que nunca termina.
                if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
                    tracing::warn!(erro = %e, "ativador dos avisos: COM indisponível");
                    return;
                }
                let factory: IClassFactory = Factory(tx).into();
                // SAFETY: CLSID e fábrica válidos; o registro vale até o processo sair.
                if let Err(e) = unsafe {
                    CoRegisterClassObject(&CLSID, &factory, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE)
                } {
                    tracing::warn!(erro = %e, "ativador dos avisos não registrado");
                    return;
                }
                loop {
                    std::thread::park();
                }
            });
        if let Err(e) = spawned {
            tracing::warn!(erro = %e, "ativador dos avisos: thread não criada");
        }
    }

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
        // Ativador COM: o Windows abre este executável para entregar o clique num aviso antigo.
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        reg_sz(&key, "CustomActivator", ACTIVATOR_CLSID)?;
        reg_sz(
            &format!("Software\\Classes\\CLSID\\{ACTIVATOR_CLSID}\\LocalServer32"),
            "",
            &format!("\"{}\" {ACTIVATED_ARG}", exe.display()),
        )?;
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
pub use win::{register, remove, remove_call, serve_activator, show, show_call};

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn activator_clsid_matches_text() {
        assert_eq!(
            format!("{{{:?}}}", super::win::CLSID),
            ACTIVATOR_CLSID.to_owned()
        );
        let hooks = include_str!("../installer-hooks.nsh");
        assert!(hooks.contains(ACTIVATOR_CLSID));
        assert!(hooks.contains(AUMID));
    }

    #[test]
    fn same_click_from_both_paths_counts_once() {
        let t0 = std::time::Instant::now();
        let reply = ToastAction::Reply {
            chat: "a@s.whatsapp.net".into(),
            text: "oi".into(),
        };
        let mut d = Dedup::default();
        assert!(d.fresh(&reply, t0));
        assert!(!d.fresh(&reply, t0 + std::time::Duration::from_millis(300)));
        assert!(d.fresh(&reply, t0 + std::time::Duration::from_secs(5)));
        let read = ToastAction::Read {
            chat: "a@s.whatsapp.net".into(),
        };
        assert!(d.fresh(&read, t0 + std::time::Duration::from_secs(5)));
    }

    #[test]
    fn xml_is_escaped_and_actions_parse() {
        let t = Toast {
            chat: "5511900000001@s.whatsapp.net".into(),
            title: "Ana <b>&".into(),
            body: "oi\"</text><text>injetado".into(),
            count: 3,
            silent: true,
            tone: None,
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
