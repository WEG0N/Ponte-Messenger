//! Armazenamento (Fase 11b, L05): quanto a mídia baixada ocupa neste computador, por tipo e por conversa, medido
//! nos próprios arquivos do disco, e liberar espaço (o que sai pode ser baixado de novo ao abrir).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::Core;
use crate::ipc::with_db;

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct UsageRow {
    /// Tipo (`image`, `video`, `audio`, `document`, `sticker`, `avatar`…) ou conversa.
    pub key: String,
    pub name: String,
    pub files: u32,
    pub bytes: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct StorageView {
    pub total_bytes: f64,
    pub by_kind: Vec<UsageRow>,
    /// As conversas que mais ocupam (até 30).
    pub by_chat: Vec<UsageRow>,
    /// Mídia ainda não enviada (não pode ser liberada).
    pub pending_bytes: f64,
}

/// Soma por chave, maior primeiro.
fn rows(map: HashMap<String, (u32, u64)>) -> Vec<UsageRow> {
    let mut v: Vec<UsageRow> = map
        .into_iter()
        .map(|(key, (files, bytes))| UsageRow {
            name: key.clone(),
            key,
            files,
            bytes: bytes as f64,
        })
        .collect();
    v.sort_by(|a, b| b.bytes.total_cmp(&a.bytes).then_with(|| a.key.cmp(&b.key)));
    v
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn storage_usage(core: State<'_, Core>) -> Result<StorageView, String> {
    let list = with_db(&core, ponte_sync::local_media).await?;
    let dir = crate::media::media_dir(&core);
    let sized = tauri::async_runtime::spawn_blocking(move || {
        list.into_iter()
            .filter(|m| crate::media::valid_file_name(&m.file))
            .map(|m| {
                let size = std::fs::metadata(dir.join(&m.file)).map_or(0, |md| md.len());
                (m, size)
            })
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|e| e.to_string())?;
    let (mut kinds, mut chats) = (HashMap::new(), HashMap::new());
    let (mut total, mut pending) = (0u64, 0u64);
    for (m, size) in &sized {
        total += size;
        if !m.refetchable {
            pending += size;
        }
        let k = kinds.entry(m.kind.clone()).or_insert((0u32, 0u64));
        *k = (k.0 + 1, k.1 + size);
        if m.kind != "avatar" {
            let c = chats.entry(m.chat.clone()).or_insert((0u32, 0u64));
            *c = (c.0 + 1, c.1 + size);
        }
    }
    let mut by_chat = rows(chats);
    by_chat.truncate(30);
    let by_chat = with_db(&core, move |c| {
        for r in &mut by_chat {
            r.name = ponte_sync::chat_summary(c, &r.key)?
                .map(|s| s.title)
                .unwrap_or_else(|| ponte_sync::person_name(c, &r.key));
        }
        Ok(by_chat)
    })
    .await?;
    Ok(StorageView {
        total_bytes: total as f64,
        by_kind: rows(kinds),
        by_chat,
        pending_bytes: pending as f64,
    })
}

/// Libera a mídia baixada de uma conversa e/ou de um tipo (ou toda). Devolve quantos arquivos saíram.
#[tauri::command]
#[specta::specta]
pub(crate) async fn clear_storage(
    core: State<'_, Core>,
    chat: Option<String>,
    kind: Option<String>,
) -> Result<u32, String> {
    if let Some(k) = &kind
        && ![
            "image",
            "video",
            "audio",
            "voice_note",
            "document",
            "sticker",
            "avatar",
        ]
        .contains(&k.as_str())
    {
        return Err("tipo inválido".into());
    }
    let n = with_db(&core, move |c| {
        ponte_sync::clear_media(c, chat.as_deref(), kind.as_deref())
    })
    .await?;
    crate::media::sweep_trash(&core).await;
    Ok(u32::try_from(n).unwrap_or(u32::MAX))
}

/// Um arquivo da galeria geral (Armazenamento > Ver arquivos).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct LibraryItem {
    pub chat: String,
    pub chat_title: String,
    pub id: String,
    pub kind: String,
    pub ts_ms: f64,
    pub bytes: f64,
    /// Endereço para mostrar a imagem (fotos e figurinhas).
    pub url: Option<String>,
    /// Miniatura (JPEG em base64) de vídeos e fotos.
    pub thumb: Option<String>,
    pub name: Option<String>,
    /// Pode ser baixado de novo; senão, liberar apagaria a única cópia (a interface não deixa).
    pub refetchable: bool,
}

/// Toda a mídia baixada neste computador, de um tipo ou de todos, pelos maiores ou pelos mais recentes.
#[tauri::command]
#[specta::specta]
pub(crate) async fn media_library(
    core: State<'_, Core>,
    kind: Option<String>,
    biggest_first: bool,
) -> Result<Vec<LibraryItem>, String> {
    use base64::Engine as _;
    let k = kind.clone();
    let list = with_db(&core, move |c| {
        ponte_sync::downloaded_media(c, k.as_deref())
    })
    .await?;
    let dir = crate::media::media_dir(&core);
    let mut sized = tauri::async_runtime::spawn_blocking(move || {
        list.into_iter()
            .filter(|m| crate::media::valid_file_name(&m.file))
            .map(|m| {
                let size = std::fs::metadata(dir.join(&m.file)).map_or(0, |md| md.len());
                (m, size)
            })
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|e| e.to_string())?;
    if biggest_first {
        sized.sort_by_key(|s| std::cmp::Reverse(s.1));
    }
    sized.truncate(600);
    let titles = {
        let chats: Vec<String> = sized.iter().map(|(m, _)| m.chat.clone()).collect();
        with_db(&core, move |c| {
            let mut out = HashMap::new();
            for jid in chats {
                if out.contains_key(&jid) {
                    continue;
                }
                let t = ponte_sync::chat_summary(c, &jid)?
                    .map(|s| s.title)
                    .unwrap_or_else(|| ponte_sync::person_name(c, &jid));
                out.insert(jid, t);
            }
            Ok(out)
        })
        .await?
    };
    Ok(sized
        .into_iter()
        .map(|(m, size)| LibraryItem {
            chat_title: titles.get(&m.chat).cloned().unwrap_or_default(),
            url: matches!(m.kind.as_str(), "image" | "sticker")
                .then(|| crate::media::url_for(&m.file)),
            thumb: m
                .thumb
                .as_ref()
                .map(|t| base64::engine::general_purpose::STANDARD.encode(t)),
            chat: m.chat,
            id: m.id,
            kind: m.kind,
            ts_ms: m.ts_ms as f64,
            bytes: size as f64,
            name: m.name,
            refetchable: m.refetchable,
        })
        .collect())
}

/// Libera do computador as mídias escolhidas na galeria geral. Devolve quantas saíram.
#[tauri::command]
#[specta::specta]
pub(crate) async fn free_media(
    core: State<'_, Core>,
    items: Vec<(String, String)>,
) -> Result<u32, String> {
    if items.len() > 2000 {
        return Err("escolha no máximo 2000 arquivos de uma vez".into());
    }
    let n = with_db(&core, move |c| ponte_sync::clear_media_items(c, &items)).await?;
    crate::media::sweep_trash(&core).await;
    Ok(u32::try_from(n).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_sorted_by_size() {
        let mut m = HashMap::new();
        m.insert("image".to_owned(), (3, 300));
        m.insert("video".to_owned(), (1, 900));
        m.insert("audio".to_owned(), (2, 300));
        let r = rows(m);
        assert_eq!(
            r.iter().map(|x| x.key.as_str()).collect::<Vec<_>>(),
            ["video", "audio", "image"]
        );
        assert_eq!(r[0].bytes, 900.0);
    }
}
