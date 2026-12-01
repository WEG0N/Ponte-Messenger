//! Arrastar da conversa para o Explorador ou a área de trabalho (M05). A mídia fica cifrada no disco, então o
//! arquivo arrastado é uma cópia decifrada em `media/arrastar`, apagada na próxima abertura do app (e ao
//! desconectar, junto com toda a mídia). O arrasto é o do próprio Windows (OLE `DoDragDrop`), com o objeto de dados
//! montado pelo Shell para o arquivo: quem recebe copia como copiaria de uma pasta.

use std::path::PathBuf;

use tauri::{AppHandle, State};

use crate::Core;
use crate::ipc::with_db;

/// Pasta das cópias para arrastar.
pub fn drag_dir(dir: &std::path::Path) -> PathBuf {
    dir.join("media").join("arrastar")
}

/// Começa a arrastar o arquivo da mensagem. Só funciona com o botão do mouse ainda apertado (o arrasto começa no
/// gesto); se ele já foi solto, nada acontece. Devolve `true` se o arquivo foi solto em algum lugar.
#[tauri::command]
#[specta::specta]
pub(crate) async fn drag_media_out(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    id: String,
) -> Result<bool, String> {
    // Só mídia já baixada: baixar agora demoraria mais que o gesto.
    let (j, i) = (jid.clone(), id.clone());
    let (media, file) = with_db(&core, move |c| ponte_sync::media_ref(c, &j, &i))
        .await?
        .ok_or("esta mensagem não tem mídia")?;
    let file = file.ok_or("baixe a mídia antes de arrastar")?;
    let name = media.file_name.clone().unwrap_or_else(|| {
        format!(
            "Ponte Messenger {id}{}",
            crate::media::ext_for(media.mimetype.as_deref())
        )
    });
    let key = core
        .session
        .read()
        .await
        .key
        .clone()
        .ok_or("chave indisponível")?;
    let src = crate::media::media_dir(&core).join(&file);
    let dest = drag_dir(&core.dir);
    let path = tauri::async_runtime::spawn_blocking(move || {
        std::fs::create_dir_all(&dest)?;
        crate::media::export_copy(&src, &key, &file, &dest, &name)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    start_on_ui_thread(&app, path).await
}

#[cfg(windows)]
async fn start_on_ui_thread(app: &AppHandle, path: PathBuf) -> Result<bool, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(win::start(&path));
    })
    .map_err(|e| e.to_string())?;
    rx.await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[cfg(not(windows))]
async fn start_on_ui_thread(_app: &AppHandle, _path: PathBuf) -> Result<bool, String> {
    Err("arrastar para fora só no Windows".into())
}

#[cfg(windows)]
mod win {
    use std::path::Path;

    use windows::Win32::Foundation::{
        DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, S_OK,
    };
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::{
        DROPEFFECT, DROPEFFECT_COPY, DoDragDrop, IDropSource, IDropSource_Impl,
    };
    use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    use windows::Win32::UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName};
    use windows_core::{BOOL, HRESULT, HSTRING, implement};

    /// Origem do arrasto: segue enquanto o botão esquerdo estiver apertado; Esc cancela.
    #[implement(IDropSource)]
    struct Source;

    impl IDropSource_Impl for Source_Impl {
        fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
            next_step(escape.as_bool(), (keys & MK_LBUTTON).0 != 0)
        }

        fn GiveFeedback(&self, _effect: DROPEFFECT) -> HRESULT {
            DRAGDROP_S_USEDEFAULTCURSORS
        }
    }

    /// O que fazer a cada passo do arrasto.
    pub(super) fn next_step(escape: bool, button_down: bool) -> HRESULT {
        if escape {
            DRAGDROP_S_CANCEL
        } else if !button_down {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    /// Arrasta o arquivo (na linha de execução da janela, que já tem o OLE iniciado pelo WebView2).
    pub(super) fn start(path: &Path) -> windows_core::Result<bool> {
        // Botão já solto: começar agora soltaria o arquivo onde o mouse estiver (talvez na própria conversa).
        // SAFETY: consulta de estado de tecla, sem ponteiros.
        if unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON.0)) } as u16 & 0x8000 == 0 {
            return Ok(false);
        }
        // SAFETY: caminho válido em UTF-16 terminado em zero (HSTRING); as interfaces vivem até o fim da função.
        let item: IShellItem =
            unsafe { SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)? };
        let data: IDataObject = unsafe { item.BindToHandler(None, &BHID_DataObject)? };
        let source: IDropSource = Source.into();
        let mut effect = DROPEFFECT::default();
        let hr = unsafe { DoDragDrop(&data, &source, DROPEFFECT_COPY, &mut effect) };
        Ok(hr == DRAGDROP_S_DROP && effect != DROPEFFECT::default())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn escape_cancels_and_releasing_drops() {
        use windows::Win32::Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, S_OK};
        assert_eq!(win::next_step(true, true), DRAGDROP_S_CANCEL);
        assert_eq!(win::next_step(false, false), DRAGDROP_S_DROP);
        assert_eq!(win::next_step(false, true), S_OK);
    }

    #[test]
    fn copies_live_under_media() {
        let d = drag_dir(std::path::Path::new("x"));
        assert!(d.starts_with(std::path::Path::new("x").join("media")));
    }
}
