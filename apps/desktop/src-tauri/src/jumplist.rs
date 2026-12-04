//! Lista de atalhos na barra de tarefas (jump list): botão direito no ícone do Ponte mostra as conversas recentes.
//! Cada item abre o Ponte com `--abrir <conversa>`; com o app já aberto, a instância única leva o pedido para ele.
//! Conversas trancadas nunca entram (a interface já não as manda).

use serde::Deserialize;

/// Argumento de linha de comando que abre uma conversa.
pub const OPEN_ARG: &str = "--abrir";

/// Itens que cabem na lista (o Windows mostra até uns 10; o oficial mostra poucos).
const MAX: usize = 6;

#[derive(Clone, Debug, Deserialize, specta::Type)]
pub struct JumpChat {
    pub jid: String,
    pub title: String,
}

/// A conversa pedida nos argumentos (`--abrir <jid>`), se houver e parecer um endereço do WhatsApp.
pub fn chat_from_args(args: &[String]) -> Option<String> {
    let i = args.iter().position(|a| a == OPEN_ARG)?;
    let jid = args.get(i + 1)?;
    let ok = jid.len() <= 128
        && jid.contains('@')
        && jid
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '.' | '-' | '_' | ':'));
    ok.then(|| jid.clone())
}

/// Troca as conversas recentes da lista. Chamado pela interface quando a lista de conversas muda.
#[tauri::command]
#[specta::specta]
pub(crate) async fn update_jump_list(chats: Vec<JumpChat>) -> Result<(), String> {
    let chats: Vec<JumpChat> = chats
        .into_iter()
        .filter(|c| chat_from_args(&[OPEN_ARG.into(), c.jid.clone()]).is_some())
        .take(MAX)
        .collect();
    tauri::async_runtime::spawn_blocking(move || set(&chats))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(windows)]
fn set(chats: &[JumpChat]) -> Result<(), String> {
    use windows::Win32::Storage::EnhancedStorage::PKEY_Title;
    use windows::Win32::System::Com::StructuredStorage::{
        PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
    };
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize,
    };
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::Common::{IObjectArray, IObjectCollection};
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{
        DestinationList, EnumerableObjectCollection, ICustomDestinationList, IShellLinkW,
        SHStrDupW, ShellLink,
    };
    use windows::core::{HSTRING, Interface, PCWSTR};
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let s = |e: windows::core::Error| e.to_string();
    // SAFETY: COM numa thread própria (STA aqui, finalizada no fim). O texto do título é alocado com SHStrDupW e
    // liberado pelo Drop do PROPVARIANT (PropVariantClear).
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let r = (|| {
            let list: ICustomDestinationList =
                CoCreateInstance(&DestinationList, None, CLSCTX_INPROC_SERVER).map_err(s)?;
            list.SetAppID(&HSTRING::from(crate::notify::AUMID))
                .map_err(s)?;
            let mut slots = 0u32;
            let _removed: IObjectArray = list.BeginList(&mut slots).map_err(s)?;
            let items: IObjectCollection =
                CoCreateInstance(&EnumerableObjectCollection, None, CLSCTX_INPROC_SERVER)
                    .map_err(s)?;
            for c in chats {
                let link: IShellLinkW =
                    CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(s)?;
                link.SetPath(&HSTRING::from(exe.as_os_str())).map_err(s)?;
                link.SetArguments(&HSTRING::from(format!("{OPEN_ARG} {}", c.jid)))
                    .map_err(s)?;
                link.SetIconLocation(&HSTRING::from(exe.as_os_str()), 0)
                    .map_err(s)?;
                let title: String = c
                    .title
                    .chars()
                    .filter(|ch| !ch.is_control())
                    .take(60)
                    .collect();
                let wide = HSTRING::from(if title.trim().is_empty() {
                    c.jid.clone()
                } else {
                    title
                });
                let text = SHStrDupW(PCWSTR(wide.as_ptr())).map_err(s)?;
                let mut pv = PROPVARIANT::default();
                pv.Anonymous = PROPVARIANT_0 {
                    Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 {
                        vt: VT_LPWSTR,
                        wReserved1: 0,
                        wReserved2: 0,
                        wReserved3: 0,
                        Anonymous: PROPVARIANT_0_0_0 { pwszVal: text },
                    }),
                };
                let props: IPropertyStore = link.cast().map_err(s)?;
                props.SetValue(&PKEY_Title, &pv).map_err(s)?;
                props.Commit().map_err(s)?;
                items.AddObject(&link).map_err(s)?;
            }
            let array: IObjectArray = items.cast().map_err(s)?;
            if !chats.is_empty() {
                let category = HSTRING::from(crate::ui_lang::tr("Conversas recentes"));
                list.AppendCategory(&category, &array).map_err(s)?;
            }
            list.CommitList().map_err(s)
        })();
        CoUninitialize();
        r
    }
}

#[cfg(not(windows))]
fn set(_chats: &[JumpChat]) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_well_formed_chats() {
        let a = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            chat_from_args(&a(&[
                "ponte.exe",
                "--abrir",
                "5511900000001@s.whatsapp.net"
            ]))
            .as_deref(),
            Some("5511900000001@s.whatsapp.net")
        );
        assert_eq!(chat_from_args(&a(&["ponte.exe", "--abrir"])), None);
        assert_eq!(
            chat_from_args(&a(&["ponte.exe", "--abrir", "x\" --outro"])),
            None
        );
        assert_eq!(
            chat_from_args(&a(&["ponte.exe", "--abrir", "sem-arroba"])),
            None
        );
        assert_eq!(chat_from_args(&a(&["ponte.exe"])), None);
    }
}
