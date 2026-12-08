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
    /// Coleção (pacote) de que a figurinha faz parte, como gravado nela (0.1.14).
    pub pack: Option<String>,
    /// Emojis associados, para a busca (0.1.14).
    pub emojis: Vec<String>,
}

/// O que a figurinha diz de si no EXIF do WebP (o formato que os apps de figurinhas e o WhatsApp usam).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StickerMeta {
    pub pack: Option<String>,
    pub emojis: Vec<String>,
}

/// Lê pacote e emojis do bloco EXIF de um WebP (o JSON com "sticker-pack-name" e "emojis"). Sem EXIF: vazio.
pub fn sticker_meta(webp: &[u8]) -> StickerMeta {
    let Some(exif) = webp_chunk(webp, b"EXIF") else {
        return StickerMeta::default();
    };
    let (Some(a), Some(b)) = (
        exif.iter().position(|&c| c == b'{'),
        exif.iter().rposition(|&c| c == b'}'),
    ) else {
        return StickerMeta::default();
    };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(exif.get(a..=b).unwrap_or_default())
    else {
        return StickerMeta::default();
    };
    let clip = |s: &str, n: usize| s.chars().take(n).collect::<String>();
    StickerMeta {
        pack: v
            .get("sticker-pack-name")
            .and_then(|p| p.as_str())
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(|p| clip(p, 60)),
        emojis: v
            .get("emojis")
            .and_then(|e| e.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|e| e.as_str())
                    .filter(|e| !e.is_empty())
                    .take(10)
                    .map(|e| clip(e, 16))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

/// Conteúdo do primeiro bloco `fourcc` de um WebP.
fn webp_chunk<'a>(b: &'a [u8], fourcc: &[u8; 4]) -> Option<&'a [u8]> {
    if !is_webp(b) {
        return None;
    }
    let mut at = 12;
    while at + 8 <= b.len() {
        let id = &b[at..at + 4];
        let len = u32::from_le_bytes(b[at + 4..at + 8].try_into().ok()?) as usize;
        let body = b.get(at + 8..at + 8 + len)?;
        if id == fourcc {
            return Some(body);
        }
        at += 8 + len + (len & 1);
    }
    None
}

/// Grava pacote e emojis no WebP (bloco EXIF, como os apps de figurinhas). Um WebP simples (VP8/VP8L, como o que o
/// navegador gera) vira estendido (VP8X) com a marca de EXIF; `side` é o lado da figurinha (512).
pub fn with_sticker_meta(webp: &[u8], meta: &StickerMeta, side: u32) -> Vec<u8> {
    if !is_webp(webp) || webp_chunk(webp, b"EXIF").is_some() {
        return webp.to_vec();
    }
    let json = serde_json::json!({
        "sticker-pack-id": "ponte.messenger.criadas",
        "sticker-pack-name": meta.pack.clone().unwrap_or_default(),
        "sticker-pack-publisher": "Ponte Messenger",
        "emojis": meta.emojis,
    })
    .to_string();
    // Cabeçalho TIFF com uma entrada (etiqueta 0x5741, tipo "indefinido") apontando para o JSON logo depois.
    let mut exif = vec![
        0x49, 0x49, 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00, 0x01, 0x00, 0x41, 0x57, 0x07, 0x00,
    ];
    exif.extend_from_slice(&(json.len() as u32).to_le_bytes());
    exif.extend_from_slice(&[0x16, 0x00, 0x00, 0x00]);
    exif.extend_from_slice(json.as_bytes());
    let chunk = |id: &[u8; 4], body: &[u8]| {
        let mut c = id.to_vec();
        c.extend_from_slice(&(body.len() as u32).to_le_bytes());
        c.extend_from_slice(body);
        if body.len() % 2 == 1 {
            c.push(0);
        }
        c
    };
    let rest = &webp[12..];
    let mut body: Vec<u8> = b"WEBP".to_vec();
    if &rest[0..4.min(rest.len())] == b"VP8X" && rest.len() >= 18 {
        let mut x = rest.to_vec();
        x[8] |= 0x08; // tem EXIF
        body.extend_from_slice(&x);
    } else {
        let mut vp8x = vec![0x08, 0, 0, 0];
        let (w, h) = (side.saturating_sub(1), side.saturating_sub(1));
        vp8x.extend_from_slice(&w.to_le_bytes()[..3]);
        vp8x.extend_from_slice(&h.to_le_bytes()[..3]);
        body.extend(chunk(b"VP8X", &vp8x));
        body.extend_from_slice(rest);
    }
    if body.len() % 2 == 1 {
        body.push(0);
    }
    body.extend(chunk(b"EXIF", &exif));
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend(body);
    out
}

/// Metadados já lidos, por SHA-256 da figurinha (ler pede decifrar o arquivo).
static META: std::sync::Mutex<Option<std::collections::HashMap<String, StickerMeta>>> =
    std::sync::Mutex::new(None);

/// Limite de figurinhas listadas no seletor (com as coleções, 0.1.14, passou de 120).
const LIST: i64 = 400;
/// Figurinha estática do WhatsApp: até 100 KB; animada, até 500 KB (com folga).
const MAX_STICKER: usize = 1024 * 1024;

#[tauri::command]
#[specta::specta]
pub(crate) async fn list_stickers(core: State<'_, Core>) -> Result<Vec<StickerView>, String> {
    let list = with_db(&core, |c| ponte_sync::stickers(c, LIST)).await?;
    let list: Vec<_> = list
        .into_iter()
        .filter(|s| crate::media::valid_file_name(&s.file))
        .collect();
    let key = core.session.read().await.key.clone();
    let dir = crate::media::media_dir(&core);
    let todo: Vec<(String, String)> = {
        let g = META.lock().unwrap_or_else(|p| p.into_inner());
        list.iter()
            .filter(|s| g.as_ref().is_none_or(|m| !m.contains_key(&s.sha)))
            .map(|s| (s.sha.clone(), s.file.clone()))
            .collect()
    };
    if let (Some(key), false) = (key, todo.is_empty()) {
        let found = tauri::async_runtime::spawn_blocking(move || {
            todo.into_iter()
                .map(|(sha, file)| {
                    let mut bytes = Vec::new();
                    let ok = EncFile::open(&dir.join(&file), &key, &file)
                        .and_then(|f| f.take(MAX_STICKER as u64).read_to_end(&mut bytes))
                        .is_ok();
                    (
                        sha,
                        if ok {
                            sticker_meta(&bytes)
                        } else {
                            StickerMeta::default()
                        },
                    )
                })
                .collect::<Vec<_>>()
        })
        .await
        .map_err(|e| e.to_string())?;
        META.lock()
            .unwrap_or_else(|p| p.into_inner())
            .get_or_insert_default()
            .extend(found);
    }
    let g = META.lock().unwrap_or_else(|p| p.into_inner());
    Ok(list
        .into_iter()
        .map(|s| {
            let meta = g
                .as_ref()
                .and_then(|m| m.get(&s.sha))
                .cloned()
                .unwrap_or_default();
            StickerView {
                url: crate::media::url_for(&s.file),
                sha: s.sha,
                chat: s.chat,
                id: s.id,
                favorite: s.favorite,
                pack: meta.pack,
                emojis: meta.emojis,
            }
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
    send_sticker_bytes(app, core, jid, bytes, reply_to, reply_chat, None).await
}

/// Figurinha nova feita no Ponte (D11): WebP 512×512 gerado pela interface. Com `with_audio`, a gravação em
/// andamento (a mesma das mensagens de voz) vira o som da figurinha (0.1.14).
#[allow(clippy::too_many_arguments)]
#[tauri::command]
#[specta::specta]
pub(crate) async fn send_new_sticker(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    bytes: Vec<u8>,
    reply_to: Option<String>,
    reply_chat: Option<String>,
    with_audio: bool,
    emojis: Vec<String>,
) -> Result<String, String> {
    // Coleção "Criadas no Ponte" e os emojis escolhidos (0.1.14), gravados na própria figurinha.
    let meta = StickerMeta {
        pack: Some(crate::ui_lang::tr("Criadas no Ponte").to_owned()),
        emojis: emojis
            .into_iter()
            .filter(|e| !e.trim().is_empty())
            .take(3)
            .collect(),
    };
    let bytes = with_sticker_meta(&bytes, &meta, 512);
    let audio = if with_audio {
        let rec = core
            .voice
            .lock()
            .map_err(|e| e.to_string())?
            .take()
            .ok_or("nenhum som gravado para a figurinha")?;
        let secs = rec.seconds();
        if secs < 1 {
            rec.discard();
            return Err("o som da figurinha ficou curto demais".into());
        }
        if secs > MAX_AUDIO_SECS {
            rec.discard();
            return Err(format!(
                "o som da figurinha passa de {MAX_AUDIO_SECS} segundos"
            ));
        }
        let done = tauri::async_runtime::spawn_blocking(move || rec.finish())
            .await
            .map_err(|e| e.to_string())??;
        Some((
            ponte_core_domain::chat::MediaRef {
                kind: ponte_core_domain::chat::MessageKind::Audio,
                direct_path: String::new(),
                media_key: vec![],
                file_enc_sha256: vec![],
                file_sha256: vec![],
                file_length: done.size,
                mimetype: Some("audio/ogg; codecs=opus".into()),
                file_name: None,
                width: None,
                height: None,
                duration_secs: Some(done.duration_secs),
                thumbnail: None,
                waveform: None,
                url: None,
                sidecar: None,
                key_timestamp: None,
            },
            done.file,
        ))
    } else {
        None
    };
    send_sticker_bytes(app, core, jid, bytes, reply_to, reply_chat, audio).await
}

/// Som de figurinha: curto, como no app oficial.
const MAX_AUDIO_SECS: u64 = 15;

/// Máscara de recorte de pessoa (figurinha com o fundo recortado, D11): foto 256 × 256 RGB → máscara 256 × 256.
/// Tudo no computador, com o mesmo modelo do desfoque de fundo das chamadas.
#[tauri::command]
#[specta::specta]
pub(crate) async fn person_mask(rgb: Vec<u8>) -> Result<Vec<u8>, String> {
    tauri::async_runtime::spawn_blocking(move || ponte_video::blur::person_mask(&rgb))
        .await
        .map_err(|e| e.to_string())?
}

/// Prepara os bytes WebP como figurinha e manda pela fila de saída.
async fn send_sticker_bytes(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    bytes: Vec<u8>,
    reply_to: Option<String>,
    reply_chat: Option<String>,
    sticker_audio: Option<(ponte_core_domain::chat::MediaRef, String)>,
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
            sticker_audio,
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
    use super::*;

    #[test]
    fn sticker_meta_round_trip() {
        // WebP simples (VP8L) de mentira: só o envelope importa aqui.
        let mut plain = b"RIFF\x0e\x00\x00\x00WEBPVP8L\x01\x00\x00\x00\x2f\x00".to_vec();
        plain[4] = (plain.len() - 8) as u8;
        assert_eq!(sticker_meta(&plain), StickerMeta::default());
        let meta = StickerMeta {
            pack: Some("Criadas no Ponte".into()),
            emojis: vec!["😂".into(), "❤️".into()],
        };
        let out = with_sticker_meta(&plain, &meta, 512);
        assert!(is_webp(&out));
        assert_eq!(
            u32::from_le_bytes(out[4..8].try_into().unwrap()) as usize,
            out.len() - 8
        );
        assert_eq!(&out[12..16], b"VP8X");
        assert_eq!(out[20] & 0x08, 0x08);
        assert!(webp_chunk(&out, b"VP8L").is_some());
        assert_eq!(sticker_meta(&out), meta);
        // Já com EXIF: não mexe.
        assert_eq!(with_sticker_meta(&out, &StickerMeta::default(), 512), out);
    }

    #[test]
    fn sticker_meta_survives_junk() {
        assert_eq!(
            sticker_meta(b"RIFF\xff\xff\x00\x00WEBPEXIF\xff\xff\xff\x7f{"),
            StickerMeta::default()
        );
        assert_eq!(sticker_meta(b""), StickerMeta::default());
    }
    #[test]
    fn recognizes_webp() {
        let mut b = b"RIFF\x10\x00\x00\x00WEBPVP8 ".to_vec();
        assert!(super::is_webp(&b));
        b[8] = b'X';
        assert!(!super::is_webp(&b));
        assert!(!super::is_webp(b"RIFF"));
    }
}
