//! Figurinhas (Fase 14b, D10): listar as baixadas e as favoritas, marcar favorita e enviar. Enviar decifra a figurinha
//! guardada e a cifra de novo num arquivo próprio (a cifra local depende do nome do arquivo), depois segue o mesmo
//! caminho de qualquer mídia: fila de saída, upload e mensagem de figurinha.

use std::io::Read as _;

use ponte_security::media_file::EncFile;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::Core;
use crate::ipc::with_db;

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct StickerView {
    pub sha: String,
    pub chat: String,
    pub id: String,
    /// Endereço `media://` da figurinha (para a interface mostrar).
    pub url: String,
    pub favorite: bool,
}

/// Limite de figurinhas listadas no seletor.
const LIST: i64 = 120;
/// Figurinha estática do WhatsApp: até 100 KB; animada, até 500 KB (com folga).
const MAX_STICKER: usize = 1024 * 1024;

#[tauri::command]
#[specta::specta]
pub(crate) async fn list_stickers(core: State<'_, Core>) -> Result<Vec<StickerView>, String> {
    let list = with_db(&core, |c| ponte_sync::stickers(c, LIST)).await?;
    Ok(list
        .into_iter()
        .filter(|s| crate::media::valid_file_name(&s.file))
        .map(|s| StickerView {
            url: crate::media::url_for(&s.file),
            sha: s.sha,
            chat: s.chat,
            id: s.id,
            favorite: s.favorite,
        })
        .collect())
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn favorite_sticker(
    core: State<'_, Core>,
    sha: String,
    chat: String,
    id: String,
    on: bool,
) -> Result<(), String> {
    if sha.len() != 64 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("figurinha inválida".into());
    }
    let now = ponte_wa_adapter::now_ms();
    with_db(&core, move |c| {
        ponte_sync::set_sticker_favorite(c, &sha, &chat, &id, on, now)
    })
    .await
}

/// Envia a figurinha da mensagem `chat`/`id` para a conversa `jid`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn send_sticker(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    chat: String,
    id: String,
    reply_to: Option<String>,
    reply_chat: Option<String>,
) -> Result<String, String> {
    let (c2, i2) = (chat.clone(), id.clone());
    let file = with_db(&core, move |c| ponte_sync::stickers(c, i64::MAX))
        .await?
        .into_iter()
        .find(|s| s.chat == c2 && s.id == i2)
        .map(|s| s.file)
        .filter(|f| crate::media::valid_file_name(f))
        .ok_or("figurinha indisponível")?;
    let key = core
        .session
        .read()
        .await
        .key
        .clone()
        .ok_or("chave indisponível")?;
    let dir = crate::media::media_dir(&core);
    let k = key.clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || -> Result<Vec<u8>, String> {
        let mut bytes = Vec::new();
        EncFile::open(&dir.join(&file), &k, &file)
            .map_err(|e| e.to_string())?
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        Ok(bytes)
    })
    .await
    .map_err(|e| e.to_string())??;
    send_sticker_bytes(app, core, jid, bytes, reply_to, reply_chat).await
}

/// Figurinha nova feita no Ponte (D11): WebP 512×512 gerado pela interface.
#[tauri::command]
#[specta::specta]
pub(crate) async fn send_new_sticker(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    bytes: Vec<u8>,
    reply_to: Option<String>,
    reply_chat: Option<String>,
) -> Result<String, String> {
    send_sticker_bytes(app, core, jid, bytes, reply_to, reply_chat).await
}

/// Prepara os bytes WebP como figurinha e manda pela fila de saída.
/// Máscara de recorte de pessoa (figurinha com o fundo recortado, D11): foto 256 × 256 RGB → máscara 256 × 256.
/// Tudo no computador, com o mesmo modelo do desfoque de fundo das chamadas.
#[tauri::command]
#[specta::specta]
pub(crate) async fn person_mask(rgb: Vec<u8>) -> Result<Vec<u8>, String> {
    tauri::async_runtime::spawn_blocking(move || ponte_video::blur::person_mask(&rgb))
        .await
        .map_err(|e| e.to_string())?
}

async fn send_sticker_bytes(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    bytes: Vec<u8>,
    reply_to: Option<String>,
    reply_chat: Option<String>,
) -> Result<String, String> {
    if bytes.is_empty() || bytes.len() > MAX_STICKER || !is_webp(&bytes) {
        return Err("figurinha inválida".into());
    }
    let key = core
        .session
        .read()
        .await
        .key
        .clone()
        .ok_or("chave indisponível")?;
    let dir = crate::media::media_dir(&core);
    let prepared = tauri::async_runtime::spawn_blocking(
        move || -> Result<crate::media::PreparedMedia, String> {
            let mut p = crate::media::prepare_bytes("figurinha.webp", &bytes, &dir, &key)?;
            p.kind = ponte_core_domain::chat::MessageKind::Sticker;
            p.mimetype = "image/webp".into();
            Ok(p)
        },
    )
    .await
    .map_err(|e| e.to_string())??;
    crate::ipc::send_media(
        app,
        core,
        jid,
        prepared,
        None,
        reply_to,
        reply_chat,
        crate::ipc::MediaExtras {
            width: Some(512),
            height: Some(512),
            ..Default::default()
        },
    )
    .await
}

/// RIFF....WEBP
fn is_webp(b: &[u8]) -> bool {
    b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP"
}

#[cfg(test)]
mod tests {
    #[test]
    fn recognizes_webp() {
        let mut b = b"RIFF\x10\x00\x00\x00WEBPVP8 ".to_vec();
        assert!(super::is_webp(&b));
        b[8] = b'X';
        assert!(!super::is_webp(&b));
        assert!(!super::is_webp(b"RIFF"));
    }
}
