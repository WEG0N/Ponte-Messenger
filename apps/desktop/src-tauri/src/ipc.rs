//! IPC tipado (tauri-specta): comandos e eventos, com bindings TypeScript gerados em
//! `apps/desktop/src/lib/ipc/bindings.ts`. O CI regenera o arquivo e falha se ele estiver desatualizado.
//!
//! Comandos são assíncronos: rodam no runtime do Tokio, nunca na thread principal da janela.

use ponte_core_domain::chat::{Activity, ChatAction, MessageAction, MessageKind, Quote, SyncFact};
use ponte_core_domain::{ConnectionState, DomainEvent};
use ponte_sync::{ChatFilter, ChatList, ContactView, MessageView};
use ponte_wa_adapter::{EngineError, ReadMark, WaEngine, now_ms};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_specta::Event as _;

use crate::Core;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum EngineKind {
    /// Nenhum motor (`PONTE_ENGINE=none`): só para diagnóstico.
    None,
    /// Motor simulado de desenvolvimento (`PONTE_ENGINE=sim`): não conecta ao WhatsApp.
    Simulated,
    /// Motor real (whatsapp-rust).
    Real,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct AppStatus {
    pub version: String,
    pub engine: EngineKind,
    pub connection: ConnectionState,
    pub db_cipher_version: String,
    /// Nome com que este computador aparece no celular, em "Dispositivos conectados".
    pub device_name: String,
}

/// QR de vinculação pronto para exibir (SVG gerado no núcleo).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct PairingQr {
    pub svg: String,
    pub valid_for_secs: u32,
}

/// Emitido sempre que o estado da conexão muda.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct ConnectionChangedEvent(pub ConnectionState);

/// Novo QR de vinculação (eles se renovam a cada ~20–60 s).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct PairingQrEvent(pub PairingQr);

/// Os QRs se esgotaram sem leitura: a interface oferece "Gerar novo QR".
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct PairingQrExhaustedEvent;

/// O pedido de código por número falhou.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct PairingCodeFailedEvent {
    pub retry_in_secs: Option<u32>,
}

/// Conversas mudaram no banco local: a interface recarrega a lista (eventos agrupados no núcleo).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct ChatsChangedEvent;

/// Progresso da sincronização inicial do histórico (0–100).
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct HistorySyncProgressEvent {
    pub percent: u32,
}

/// Alguém está digitando ou gravando numa conversa (C14). Não é gravado; some sozinho na interface.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct ActivityEvent {
    pub chat: String,
    pub sender: Option<String>,
    pub activity: Activity,
}

/// Um aviso pediu para abrir esta conversa.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct OpenChatEvent {
    pub jid: String,
}

/// A conta foi desvinculada e os dados locais foram apagados; uma nova vinculação começou.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
pub struct SessionWipedEvent;

#[tauri::command]
#[specta::specta]
async fn app_status(core: State<'_, Core>) -> Result<AppStatus, String> {
    let session = core.session.read().await;
    let db = session
        .db
        .as_ref()
        .map_err(|e| format!("banco local indisponível: {e}"))?;
    Ok(AppStatus {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        engine: core.engine_kind,
        connection: session
            .engine
            .as_ref()
            .map(|e| e.state())
            .unwrap_or(ConnectionState::NotLinked),
        db_cipher_version: db.cipher_version().map_err(|e| e.to_string())?,
        device_name: ponte_wa_adapter::real::DEVICE_NAME.to_owned(),
    })
}

/// QR atual, se houver (a janela pode ter sido recriada a partir da bandeja no meio da vinculação).
#[tauri::command]
#[specta::specta]
async fn current_pairing_qr(core: State<'_, Core>) -> Result<Option<PairingQr>, String> {
    Ok(core.last_qr.lock().map_err(|e| e.to_string())?.clone())
}

/// Se os QR da vinculação acabaram sem ser lidos (a tela pode ter sido recarregada depois do aviso).
#[tauri::command]
#[specta::specta]
async fn pairing_qr_exhausted(core: State<'_, Core>) -> Result<bool, String> {
    Ok(core.qr_exhausted.load(std::sync::atomic::Ordering::Acquire))
}

/// Vinculação por número (A02): devolve o código de 8 caracteres para digitar no celular.
#[tauri::command]
#[specta::specta]
async fn request_pair_code(
    app: AppHandle,
    core: State<'_, Core>,
    phone: String,
) -> Result<String, String> {
    let engine = core
        .session
        .read()
        .await
        .engine
        .clone()
        .ok_or("nenhum motor ativo")?;
    if core.qr_exhausted.load(std::sync::atomic::Ordering::Acquire) {
        // Quando os QR acabam, a biblioteca encerra a conexão; sem ela o pedido de código não chega ao servidor.
        // Reconecta e espera o primeiro QR (sinal de que a conexão de vinculação está de pé).
        let _ = engine.stop().await;
        let mut rx = engine.subscribe();
        crate::start_engine(&app, engine.clone())
            .await
            .map_err(|e| e.to_string())?;
        let ready = tokio::time::timeout(std::time::Duration::from_secs(60), async {
            loop {
                if !core.qr_exhausted.load(std::sync::atomic::Ordering::Acquire)
                    && core.last_qr.lock().map(|q| q.is_some()).unwrap_or(false)
                {
                    break true;
                }
                match tokio::time::timeout(std::time::Duration::from_millis(500), rx.recv()).await {
                    Ok(Ok(DomainEvent::PairingQr { .. })) => break true,
                    Ok(Err(tokio::sync::broadcast::error::RecvError::Closed)) => break false,
                    _ => {}
                }
            }
        })
        .await
        .unwrap_or(false);
        if !ready {
            return Err(
                "não foi possível conectar ao WhatsApp para pedir o código; tente de novo".into(),
            );
        }
    }
    let code = engine
        .request_pair_code(&phone)
        .await
        .map_err(|e| e.to_string())?;
    let c = code.expose();
    // Exibição no formato do WhatsApp: ABCD-1234.
    Ok(if c.len() == 8 {
        format!("{}-{}", &c[..4], &c[4..])
    } else {
        c.to_owned()
    })
}

/// Reinicia o motor: novo ciclo de QR (A01) ou "usar aqui" depois de sessão substituída (A06).
#[tauri::command]
#[specta::specta]
async fn restart_engine(app: AppHandle, core: State<'_, Core>) -> Result<(), String> {
    let engine = core
        .session
        .read()
        .await
        .engine
        .clone()
        .ok_or("nenhum motor ativo")?;
    let _ = engine.stop().await;
    crate::start_engine(&app, engine)
        .await
        .map_err(|e| e.to_string())
}

/// "Desconectar este computador": desvincula no servidor; o núcleo então apaga os dados locais.
#[tauri::command]
#[specta::specta]
async fn logout(core: State<'_, Core>) -> Result<(), String> {
    let engine = core
        .session
        .read()
        .await
        .engine
        .clone()
        .ok_or("nenhum motor ativo")?;
    engine.logout().await.map_err(|e| e.to_string())
}

pub(crate) async fn engine(core: &Core) -> Result<std::sync::Arc<dyn WaEngine>, String> {
    core.session
        .read()
        .await
        .engine
        .clone()
        .ok_or_else(|| "nenhum motor ativo".to_owned())
}

pub(crate) async fn with_db<T: Send + 'static>(
    core: &Core,
    f: impl FnOnce(&mut diesel::SqliteConnection) -> Result<T, ponte_sync::SyncError> + Send + 'static,
) -> Result<T, String> {
    let db = core
        .session
        .read()
        .await
        .db
        .clone()
        .map_err(|e| format!("banco local indisponível: {e}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut conn = db.conn().map_err(|e| e.to_string())?;
        f(&mut conn).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Ao conectar: os LIDs ainda gravados como conversa, contato ou participante cujo número o motor já conhece são
/// juntados ao número (conversas duplicadas da mesma pessoa, de antes de o número ser conhecido).
pub(crate) async fn merge_known_lids(app: &AppHandle, core: &Core, engine: &dyn WaEngine) {
    let Ok(lids) = with_db(core, |c| ponte_sync::unmapped_lids(c, 500)).await else {
        return;
    };
    if lids.is_empty() {
        return;
    }
    let facts: Vec<SyncFact> = engine
        .lid_numbers(lids)
        .await
        .into_iter()
        .map(|(lid, pn)| SyncFact::LidMapped { lid, pn })
        .collect();
    if facts.is_empty() {
        return;
    }
    let n = facts.len();
    match with_db(core, move |c| ponte_sync::apply(c, &facts)).await {
        Ok(()) => {
            tracing::info!(juntadas = n, "conversas por LID juntadas ao número");
            let _ = ChatsChangedEvent.emit(app);
        }
        Err(e) => tracing::warn!(erro = %e, "falha ao juntar conversas por LID"),
    }
}

/// Lista de conversas (B01, B07): filtro, busca por nome e contadores de arquivadas e não lidas. `limit` corta
/// a página (as primeiras, na ordem da lista); `total` diz quantas há.
#[tauri::command]
#[specta::specta]
async fn list_chats(
    core: State<'_, Core>,
    filter: ChatFilter,
    query: Option<String>,
    limit: Option<u32>,
    chat_list: Option<String>,
) -> Result<ChatList, String> {
    if filter == ChatFilter::Locked && !crate::applock::locked_chats_open() {
        return Err("abra as conversas trancadas primeiro".into());
    }
    with_db(&core, move |c| {
        let mut list = ponte_sync::list_chats(c, filter, query.as_deref())?;
        // Lista personalizada (B08): só as conversas dela.
        if let Some(id) = chat_list {
            let members: std::collections::HashSet<String> = ponte_sync::chat_lists(c)?
                .into_iter()
                .find(|l| l.id == id)
                .map(|l| l.chats.into_iter().collect())
                .unwrap_or_default();
            list.chats.retain(|s| members.contains(&s.jid));
            list.total = u32::try_from(list.chats.len()).unwrap_or(u32::MAX);
        }
        if let Some(n) = limit {
            list.chats
                .truncate(usize::try_from(n).unwrap_or(usize::MAX));
        }
        Ok(list)
    })
    .await
}

/// Mensagens sincronizadas de uma conversa (leitura). `before_ms` pagina para trás.
#[tauri::command]
#[specta::specta]
async fn chat_messages(
    core: State<'_, Core>,
    jid: String,
    before_ms: Option<f64>,
    limit: u32,
) -> Result<Vec<MessageView>, String> {
    with_db(&core, move |c| {
        ponte_sync::messages(c, &jid, before_ms.map(|b| b as i64), limit)
    })
    .await
}

/// Contatos sincronizados do celular (E01, E02).
#[tauri::command]
#[specta::specta]
async fn list_contacts(
    core: State<'_, Core>,
    query: Option<String>,
) -> Result<Vec<ContactView>, String> {
    with_db(&core, move |c| ponte_sync::contacts(c, query.as_deref())).await
}

/// Fixar, arquivar, silenciar, marcar como lida/não lida, apagar ou limpar (B02–B06): vai para o WhatsApp
/// (sincroniza com o celular) e para o banco local.
#[tauri::command]
#[specta::specta]
async fn chat_action(core: State<'_, Core>, jid: String, action: ChatAction) -> Result<(), String> {
    let engine = core
        .session
        .read()
        .await
        .engine
        .clone()
        .ok_or("nenhum motor ativo")?;
    if let ChatAction::Pin { pinned: true } = action {
        let n = with_db(&core, ponte_sync::pinned_count).await?;
        if n >= ponte_sync::MAX_PINNED {
            return Err(format!(
                "Só é possível fixar até {} conversas. Desafixe uma para fixar esta.",
                ponte_sync::MAX_PINNED
            ));
        }
    }
    engine
        .chat_action(&jid, action)
        .await
        .map_err(|e| e.to_string())
}

/// Limite de tamanho de uma mensagem de texto (o do WhatsApp é 65 536 caracteres).
pub const MAX_TEXT_CHARS: usize = 65_536;

/// Envia um texto (C01): grava como pendente com o id definitivo e entrega à fila de saída, que envia quando
/// houver conexão. Devolve o id da mensagem.
#[tauri::command]
#[specta::specta]
pub(crate) async fn send_text(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    text: String,
    reply_to: Option<String>,
    reply_chat: Option<String>,
    preview: Option<ponte_core_domain::card::LinkCard>,
) -> Result<String, String> {
    queue_text(&app, &core, jid, text, reply_to, reply_chat, preview, true).await
}

/// O envio de texto em si (também usado pelas mensagens agendadas, que não apagam o rascunho em andamento).
#[allow(clippy::too_many_arguments)]
pub(crate) async fn queue_text(
    app: &AppHandle,
    core: &Core,
    jid: String,
    text: String,
    reply_to: Option<String>,
    reply_chat: Option<String>,
    preview: Option<ponte_core_domain::card::LinkCard>,
    clear_draft: bool,
) -> Result<String, String> {
    let body = text.trim_end().to_owned();
    if body.trim().is_empty() {
        return Err("mensagem vazia".into());
    }
    if body.chars().count() > MAX_TEXT_CHARS {
        return Err(format!(
            "mensagem longa demais (máximo de {MAX_TEXT_CHARS} caracteres)"
        ));
    }
    if ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err(EngineError::InvalidChat.to_string());
    }
    let id = engine(core)
        .await?
        .new_message_id()
        .await
        .map_err(|e| e.to_string())?;
    let (j, i) = (jid.clone(), id.clone());
    with_db(core, move |c| {
        // Resposta (C03): a citada leva id, autor e uma prévia curta do texto atual.
        let quote = reply_quote(c, &j, reply_to.as_deref(), reply_chat.as_deref())?;
        // Menções (C10): a própria mensagem já mostra os nomes das pessoas citadas.
        let mentions = text_mentions(&j, &body);
        // Prévia de link (C19): só a do link que está no texto, sem miniatura vinda da interface.
        let preview = preview
            .filter(|p| body.contains(&p.url) && !p.title.trim().is_empty())
            .and_then(|p| {
                Some(ponte_core_domain::card::LinkCard {
                    url: ponte_core_domain::card::web_url(&p.url)?,
                    title: p.title.chars().take(200).collect(),
                    description: p.description.map(|d| d.chars().take(300).collect()),
                    thumb: None,
                })
            });
        ponte_sync::enqueue_text(c, &j, &i, &body, quote, now_ms())?;
        if let Some(card) = preview {
            ponte_sync::apply(
                c,
                &[SyncFact::Card {
                    chat: j.clone(),
                    id: i.clone(),
                    card: ponte_core_domain::card::Card::Link(card),
                }],
            )?;
        }
        if !mentions.is_empty() {
            ponte_sync::apply(
                c,
                &[SyncFact::Mentions {
                    chat: j.clone(),
                    id: i.clone(),
                    mentions,
                }],
            )?;
        }
        if clear_draft {
            ponte_sync::set_draft(c, &j, "", now_ms())?;
        }
        Ok(())
    })
    .await?;
    core.outbox_wake.notify_one();
    let _ = crate::ipc::ChatsChangedEvent.emit(app);
    Ok(id)
}

/// Busca nas mensagens (C30) ou numa conversa (C29).
#[tauri::command]
#[specta::specta]
async fn search_messages(
    core: State<'_, Core>,
    query: String,
    jid: Option<String>,
) -> Result<Vec<ponte_sync::SearchHit>, String> {
    with_db(&core, move |c| {
        ponte_sync::search_messages(c, &query, jid.as_deref(), 80)
    })
    .await
}

/// Busca com filtros (tipo, conversa, data) na lista de conversas.
#[tauri::command]
#[specta::specta]
async fn search_messages_filtered(
    core: State<'_, Core>,
    query: String,
    filter: ponte_sync::SearchFilter,
) -> Result<Vec<ponte_sync::SearchHit>, String> {
    with_db(&core, move |c| {
        ponte_sync::search_filtered(c, &query, &filter, 120)
    })
    .await
}

/// Nova conversa por número (B13): confere se o número tem WhatsApp e abre a conversa.
#[tauri::command]
#[specta::specta]
async fn start_chat_with_number(
    app: AppHandle,
    core: State<'_, Core>,
    phone: String,
) -> Result<ponte_sync::ChatSummary, String> {
    let now = now_ms();
    crate::limits::NUMBER_CHECK_MINUTE
        .take(now)
        .and_then(|()| crate::limits::NUMBER_CHECK_DAY.take(now))
        .map_err(|w| crate::limits::too_fast("Verificações de número", w))?;
    let jid = engine(&core)
        .await?
        .check_number(&phone)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("este número não tem WhatsApp")?;
    open_chat_inner(&app, &core, jid).await
}

/// Abre uma conversa (por exemplo, a partir de um contato), criando-a se ainda não existir.
#[tauri::command]
#[specta::specta]
async fn open_chat(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
) -> Result<ponte_sync::ChatSummary, String> {
    if ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err(EngineError::InvalidChat.to_string());
    }
    open_chat_inner(&app, &core, jid).await
}

async fn open_chat_inner(
    app: &AppHandle,
    core: &Core,
    jid: String,
) -> Result<ponte_sync::ChatSummary, String> {
    let (j, now) = (jid.clone(), now_ms());
    if with_db(core, move |c| ponte_sync::chat_summary(c, &j))
        .await?
        .is_none()
    {
        crate::limits::NEW_CHATS_HOUR
            .take(now)
            .map_err(|w| crate::limits::too_fast("Conversas novas", w))?;
    }
    let j2 = jid.clone();
    if !crate::applock::locked_chats_open()
        && with_db(core, ponte_sync::locked_chats).await?.contains(&j2)
    {
        return Err("conversa trancada: abra as conversas trancadas primeiro".into());
    }
    let summary = with_db(core, move |c| {
        if ponte_sync::chat_summary(c, &jid)?.is_none() {
            ponte_sync::touch_chat(c, &jid, now_ms())?;
        }
        ponte_sync::chat_summary(c, &jid)
    })
    .await?
    .ok_or("conversa indisponível")?;
    let _ = ChatsChangedEvent.emit(app);
    Ok(summary)
}

/// Mídia da mensagem pronta para mostrar (D01–D07, D10): baixa se preciso e devolve a URL `media://`.
#[tauri::command]
#[specta::specta]
async fn media_url(core: State<'_, Core>, jid: String, id: String) -> Result<String, String> {
    let file = crate::media::ensure_downloaded(&core, &jid, &id).await?;
    Ok(crate::media::url_for(&file))
}

/// Código de segurança da conversa individual (E07): 60 dígitos, ou `null` se ainda não há sessão cifrada.
#[tauri::command]
#[specta::specta]
async fn security_code(core: State<'_, Core>, jid: String) -> Result<Option<String>, String> {
    if !(jid.ends_with("@s.whatsapp.net") || jid.ends_with("@lid"))
        || ponte_core_domain::Jid::parse(&jid).is_err()
    {
        return Err(EngineError::InvalidChat.to_string());
    }
    engine(&core)
        .await?
        .security_code(&jid)
        .await
        .map_err(|e| e.to_string())
}

/// Salva uma cópia (decifrada) em Downloads e mostra no Explorador (D05). Devolve o caminho.
#[tauri::command]
#[specta::specta]
async fn save_media(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    id: String,
) -> Result<String, String> {
    use tauri::Manager;
    let file = crate::media::ensure_downloaded(&core, &jid, &id).await?;
    let (j, i) = (jid.clone(), id.clone());
    let (media, _) = with_db(&core, move |c| ponte_sync::media_ref(c, &j, &i))
        .await?
        .ok_or("esta mensagem não tem mídia")?;
    let name = media.file_name.clone().unwrap_or_else(|| {
        format!(
            "Ponte Messenger {id}{}",
            crate::media::ext_for(media.mimetype.as_deref())
        )
    });
    let downloads = app.path().download_dir().map_err(|e| e.to_string())?;
    let key = core
        .session
        .read()
        .await
        .key
        .clone()
        .ok_or("chave indisponível")?;
    let src = crate::media::media_dir(&core).join(&file);
    let out = tauri::async_runtime::spawn_blocking(move || {
        crate::media::export_copy(&src, &key, &file, &downloads, &name)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    let _ = std::process::Command::new("explorer")
        .arg(format!("/select,{}", out.display()))
        .spawn();
    Ok(out.display().to_string())
}

/// Foto de perfil de uma pessoa ou grupo (E03), ou `null` se não há (ou ainda não dá para buscar).
#[tauri::command]
#[specta::specta]
async fn avatar_url(core: State<'_, Core>, jid: String) -> Result<Option<String>, String> {
    if ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err(EngineError::InvalidChat.to_string());
    }
    crate::media::avatar_url(&core, &jid).await
}

/// Presença desta conta conforme o uso da janela (foco), como o WhatsApp Web.
#[tauri::command]
#[specta::specta]
async fn set_presence(core: State<'_, Core>, available: bool) -> Result<(), String> {
    match engine(&core).await?.set_presence(available).await {
        Ok(()) | Err(EngineError::Offline | EngineError::NotRunning) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// Começa a gravar uma mensagem de voz (D06). Uma gravação anterior não enviada é descartada.
#[tauri::command]
#[specta::specta]
async fn voice_start(core: State<'_, Core>) -> Result<(), String> {
    let key = core
        .session
        .read()
        .await
        .key
        .clone()
        .ok_or("chave indisponível")?;
    let rec = crate::voice::VoiceRecorder::start(&crate::media::media_dir(&core), &key)?;
    if let Some(old) = core.voice.lock().map_err(|e| e.to_string())?.replace(rec) {
        old.discard();
    }
    Ok(())
}

/// Áudio capturado (PCM 16 bits, 48 kHz, mono), em pedaços de ~100 ms.
#[tauri::command]
#[specta::specta]
async fn voice_chunk(core: State<'_, Core>, samples: Vec<i16>) -> Result<(), String> {
    match core.voice.lock().map_err(|e| e.to_string())?.as_mut() {
        Some(r) => r.push(&samples),
        None => Err("nenhuma gravação em andamento".into()),
    }
}

/// Descarta a gravação (o arquivo é apagado).
#[tauri::command]
#[specta::specta]
async fn voice_cancel(core: State<'_, Core>) -> Result<(), String> {
    if let Some(r) = core.voice.lock().map_err(|e| e.to_string())?.take() {
        r.discard();
    }
    Ok(())
}

/// Termina a gravação e envia como mensagem de voz pela fila de saída. Devolve o id da mensagem.
#[tauri::command]
#[specta::specta]
async fn voice_send(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    reply_to: Option<String>,
    reply_chat: Option<String>,
) -> Result<String, String> {
    let rec = core
        .voice
        .lock()
        .map_err(|e| e.to_string())?
        .take()
        .ok_or("nenhuma gravação em andamento")?;
    if ponte_core_domain::Jid::parse(&jid).is_err() {
        rec.discard();
        return Err(EngineError::InvalidChat.to_string());
    }
    if rec.seconds() < 1 {
        rec.discard();
        return Err("mensagem de voz curta demais".into());
    }
    let done = tauri::async_runtime::spawn_blocking(move || rec.finish())
        .await
        .map_err(|e| e.to_string())??;
    let id = engine(&core)
        .await?
        .new_message_id()
        .await
        .map_err(|e| e.to_string())?;
    let media = ponte_core_domain::chat::MediaRef {
        kind: ponte_core_domain::chat::MessageKind::VoiceNote,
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
        waveform: Some(done.waveform),
        url: None,
        sidecar: None,
        key_timestamp: None,
    };
    let (j, i, file) = (jid.clone(), id.clone(), done.file);
    with_db(&core, move |c| {
        let quote = reply_quote(c, &j, reply_to.as_deref(), reply_chat.as_deref())?;
        ponte_sync::enqueue_media(c, &j, &i, None, quote, media, &file, now_ms())
    })
    .await?;
    core.outbox_wake.notify_one();
    let _ = ChatsChangedEvent.emit(&app);
    Ok(id)
}

/// Encaminhar uma mensagem para até 5 conversas (C05). Devolve os ids das mensagens novas.
#[tauri::command]
#[specta::specta]
async fn forward_message(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    id: String,
    targets: Vec<String>,
) -> Result<Vec<String>, String> {
    let mut targets = targets;
    targets.sort();
    targets.dedup();
    if targets.is_empty() {
        return Err("escolha pelo menos uma conversa".into());
    }
    if targets.len() > crate::limits::FORWARD_MAX_CHATS {
        return Err(format!(
            "dá para encaminhar para até {} conversas de uma vez",
            crate::limits::FORWARD_MAX_CHATS
        ));
    }
    if targets
        .iter()
        .any(|t| ponte_core_domain::Jid::parse(t).is_err())
    {
        return Err(EngineError::InvalidChat.to_string());
    }
    let eng = engine(&core).await?;
    let mut ids = vec![];
    for to in targets {
        let new_id = eng.new_message_id().await.map_err(|e| e.to_string())?;
        let (j, i, n) = (jid.clone(), id.clone(), new_id.clone());
        with_db(&core, move |c| {
            ponte_sync::enqueue_forward(c, &to, &n, &j, &i, now_ms())
        })
        .await?
        .map_err(str::to_owned)?;
        ids.push(new_id);
    }
    core.outbox_wake.notify_one();
    let _ = ChatsChangedEvent.emit(&app);
    Ok(ids)
}

/// Imagem colada (C27): prepara como um arquivo escolhido.
#[tauri::command]
#[specta::specta]
async fn prepare_media_bytes(
    core: State<'_, Core>,
    name: String,
    bytes: Vec<u8>,
) -> Result<crate::media::PreparedMedia, String> {
    let key = core
        .session
        .read()
        .await
        .key
        .clone()
        .ok_or("chave indisponível")?;
    let dir = crate::media::media_dir(&core);
    tauri::async_runtime::spawn_blocking(move || {
        crate::media::prepare_bytes(&name, &bytes, &dir, &key)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Conversa aberta na tela (sem aviso para ela enquanto a janela estiver em foco).
#[tauri::command]
#[specta::specta]
async fn set_active_chat(core: State<'_, Core>, jid: Option<String>) -> Result<(), String> {
    *core.active_chat.lock().map_err(|e| e.to_string())? = jid;
    Ok(())
}

/// Conversa pedida por um aviso antes de a janela abrir (a interface abre ao iniciar).
#[tauri::command]
#[specta::specta]
async fn take_pending_open(core: State<'_, Core>) -> Result<Option<String>, String> {
    Ok(core.pending_open.lock().map_err(|e| e.to_string())?.take())
}

/// Escolher arquivos para anexar (seletor do Windows). `filter`: todos os arquivos, só fotos e vídeos, ou só imagens.
#[tauri::command]
#[specta::specta]
async fn pick_files(
    app: AppHandle,
    filter: crate::media::PickFilter,
) -> Result<Vec<String>, String> {
    use tauri::Manager;
    let owner = app
        .get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as isize);
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::spawn(move || crate::media::pick_files_blocking(owner, filter))
            .join()
            .map_err(|_| "o seletor de arquivos falhou".to_owned())?
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Prepara um arquivo para enviar: cópia cifrada na pasta de mídia, tipo e prévia (D01, D03, D05).
#[tauri::command]
#[specta::specta]
async fn prepare_media(
    core: State<'_, Core>,
    path: String,
) -> Result<crate::media::PreparedMedia, String> {
    let key = core
        .session
        .read()
        .await
        .key
        .clone()
        .ok_or("chave indisponível")?;
    let dir = crate::media::media_dir(&core);
    tauri::async_runtime::spawn_blocking(move || {
        crate::media::prepare(std::path::Path::new(&path), &dir, &key)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Descarta um arquivo preparado e não enviado.
#[tauri::command]
#[specta::specta]
async fn discard_prepared(core: State<'_, Core>, file: String) -> Result<(), String> {
    if !crate::media::valid_file_name(&file) {
        return Err("arquivo inválido".into());
    }
    crate::media::forget_prepared(&file);
    let f = file.clone();
    if with_db(&core, move |c| ponte_sync::media_file_mime(c, &f))
        .await?
        .is_none()
    {
        let _ = std::fs::remove_file(crate::media::media_dir(&core).join(file));
    }
    Ok(())
}

/// Citação da resposta: a mensagem `reply_to` desta conversa ou, na resposta em particular (C04), do grupo
/// `reply_chat`. Apagada ou inexistente: sem citação.
fn reply_quote(
    c: &mut diesel::SqliteConnection,
    chat: &str,
    reply_to: Option<&str>,
    reply_chat: Option<&str>,
) -> Result<Option<Quote>, ponte_sync::SyncError> {
    let Some(rid) = reply_to else {
        return Ok(None);
    };
    let from = reply_chat.filter(|r| *r != chat && r.ends_with("@g.us"));
    Ok(ponte_sync::message_target(c, from.unwrap_or(chat), rid)?
        .filter(|t| !t.revoked)
        .map(|t| Quote {
            id: t.id,
            sender: t.sender,
            from_me: t.from_me,
            preview: t.body.map(|b| b.chars().take(200).collect()),
            status: false,
            remote: from.map(str::to_owned),
        }))
}

/// Responde a uma mensagem de empresa tocando numa opção (C26): botão, item de lista ou resposta rápida. Botão
/// de link não passa por aqui (a interface abre o endereço no navegador).
#[tauri::command]
#[specta::specta]
pub(crate) async fn answer_choice(
    app: AppHandle,
    core: State<'_, Core>,
    chat: String,
    id: String,
    index: u32,
) -> Result<(), String> {
    use ponte_core_domain::card::Card;
    if ponte_core_domain::Jid::parse(&chat).is_err() {
        return Err(EngineError::InvalidChat.to_string());
    }
    let (j, i) = (chat.clone(), id.clone());
    let (card, quote) = with_db(&core, move |c| {
        let card = ponte_sync::message_card(c, &j, &i)?;
        Ok((card, reply_quote(c, &j, Some(&i), None)?))
    })
    .await?;
    let Some(Card::Choices(card)) = card else {
        return Err("opções não encontradas".into());
    };
    let option = usize::try_from(index)
        .ok()
        .and_then(|n| card.options.get(n))
        .filter(|o| o.url.is_none())
        .cloned()
        .ok_or("opção não encontrada")?;
    let quote = quote.ok_or("mensagem não encontrada")?;
    let eng = engine(&core).await?;
    let mid = eng.new_message_id().await.map_err(|e| e.to_string())?;
    eng.send_choice(&chat, &mid, &quote, card.style, &option, index)
        .await
        .map_err(|e| e.to_string())?;
    let fact = SyncFact::Message(ponte_core_domain::chat::MessageRecord {
        chat,
        id: mid,
        sender: None,
        from_me: true,
        ts_ms: now_ms(),
        kind: MessageKind::Text,
        text: Some(option.text),
        quoted: Some(quote),
    });
    with_db(&core, move |c| ponte_sync::apply(c, &[fact])).await?;
    let _ = crate::ipc::ChatsChangedEvent.emit(&app);
    Ok(())
}

/// Pede ao celular mensagens mais antigas que a mais antiga guardada aqui (C31). Elas chegam depois pelo histórico.
#[tauri::command]
#[specta::specta]
pub(crate) async fn request_older_history(
    core: State<'_, Core>,
    jid: String,
) -> Result<(), String> {
    if ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err(EngineError::InvalidChat.to_string());
    }
    let j = jid.clone();
    let (id, from_me, sender, ts_ms) = with_db(&core, move |c| ponte_sync::oldest_message(c, &j))
        .await?
        .ok_or("ainda não há mensagens nesta conversa")?;
    let target = ponte_wa_adapter::MsgRef {
        id,
        sender,
        from_me,
        ts_ms,
    };
    engine(&core)
        .await?
        .request_older(&jid, &target, 50)
        .await
        .map_err(|e| e.to_string())
}

/// O que a interface mede no arquivo antes de enviar, e as opções de envio.
#[derive(Clone, Debug, Default, Serialize, Deserialize, specta::Type)]
pub struct MediaExtras {
    /// Miniatura em data URL (JPEG).
    pub thumbnail: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_secs: Option<u32>,
    /// Visualização única (C16), só para foto ou vídeo.
    pub view_once: bool,
    /// Álbum aberto com `start_album` (D02), para foto ou vídeo.
    pub album: Option<String>,
    /// Som da figurinha (0.1.14): a mídia de áudio e o arquivo gravado. Preenchido pelo núcleo, nunca pela interface.
    #[serde(skip)]
    pub sticker_audio: Option<(ponte_core_domain::chat::MediaRef, String)>,
}

/// Listas de conversas criadas pela pessoa (B08).
#[tauri::command]
#[specta::specta]
pub(crate) async fn chat_lists(
    core: State<'_, Core>,
) -> Result<Vec<ponte_sync::ChatListView>, String> {
    with_db(&core, ponte_sync::chat_lists).await
}

/// Cria uma lista de conversas (B08), sincronizada com o celular. Devolve o id.
#[tauri::command]
#[specta::specta]
pub(crate) async fn create_chat_list(
    app: AppHandle,
    core: State<'_, Core>,
    name: String,
) -> Result<String, String> {
    let name = name.trim().to_owned();
    if name.is_empty() || name.chars().count() > 40 {
        return Err("dê um nome de até 40 caracteres à lista".into());
    }
    let id = with_db(&core, ponte_sync::next_list_id).await?;
    engine(&core)
        .await?
        .save_chat_list(&id, &name)
        .await
        .map_err(|e| e.to_string())?;
    let fact = SyncFact::ListEdit {
        id: id.clone(),
        name,
        deleted: false,
        custom: true,
        business: false,
        color: None,
        order: 0,
        at_ms: now_ms(),
    };
    with_db(&core, move |c| ponte_sync::apply(c, &[fact])).await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(id)
}

/// Apaga a lista (B08); as conversas continuam.
#[tauri::command]
#[specta::specta]
pub(crate) async fn delete_chat_list(
    app: AppHandle,
    core: State<'_, Core>,
    id: String,
) -> Result<(), String> {
    let lists = with_db(&core, ponte_sync::chat_lists).await?;
    let Some(l) = lists.into_iter().find(|l| l.id == id) else {
        return Err("lista não encontrada".into());
    };
    if l.business {
        return Err("etiquetas comerciais são criadas e apagadas no celular".into());
    }
    engine(&core)
        .await?
        .delete_chat_list(&id)
        .await
        .map_err(|e| e.to_string())?;
    let fact = SyncFact::ListEdit {
        id,
        name: l.name,
        deleted: true,
        custom: true,
        business: false,
        color: None,
        order: 0,
        at_ms: now_ms(),
    };
    with_db(&core, move |c| ponte_sync::apply(c, &[fact])).await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(())
}

/// A conversa avisa mesmo com o Não perturbe ligado (M08).
#[tauri::command]
#[specta::specta]
pub(crate) async fn dnd_exception(core: State<'_, Core>, jid: String) -> Result<bool, String> {
    with_db(&core, move |c| ponte_sync::dnd_exception(c, &jid)).await
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn set_dnd_exception(
    core: State<'_, Core>,
    jid: String,
    on: bool,
) -> Result<(), String> {
    with_db(&core, move |c| ponte_sync::set_dnd_exception(c, &jid, on)).await
}

/// Respostas rápidas (C32) e se a conta é comercial. Na comercial, as sincronizadas com o celular; na comum, as
/// respostas prontas pessoais, que ficam só neste computador.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type)]
pub struct QuickRepliesView {
    pub business: bool,
    pub items: Vec<ponte_sync::QuickReplyView>,
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn quick_replies(core: State<'_, Core>) -> Result<QuickRepliesView, String> {
    with_db(&core, |c| {
        let business = ponte_sync::is_business(c)?;
        Ok(QuickRepliesView {
            business,
            items: if business {
                ponte_sync::quick_replies(c)?
            } else {
                ponte_sync::personal_replies(c)?
            },
        })
    })
    .await
}

/// Atalho de resposta rápida: sem a barra e sem espaços, até 25 caracteres (como no WhatsApp Business).
pub(crate) fn quick_shortcut(raw: &str) -> Result<String, String> {
    let s = raw.trim().trim_start_matches('/').to_owned();
    if s.is_empty() || s.chars().count() > 25 || s.chars().any(char::is_whitespace) {
        return Err("o atalho precisa ter de 1 a 25 caracteres, sem espaços".into());
    }
    Ok(s)
}

/// Cria (`id` vazio) ou edita uma resposta rápida (C32), sincronizada com o celular. Devolve o id.
#[tauri::command]
#[specta::specta]
pub(crate) async fn save_quick_reply(
    app: AppHandle,
    core: State<'_, Core>,
    id: Option<String>,
    shortcut: String,
    message: String,
) -> Result<String, String> {
    let shortcut = quick_shortcut(&shortcut)?;
    let message = message.trim().to_owned();
    if message.is_empty() || message.chars().count() > MAX_TEXT_CHARS {
        return Err("escreva o texto da resposta rápida".into());
    }
    let (business, personal) = with_db(&core, |c| {
        Ok((
            ponte_sync::is_business(c)?,
            ponte_sync::personal_replies(c)?,
        ))
    })
    .await?;
    if !business {
        // Conta comum: resposta pronta pessoal, só neste computador.
        if personal.iter().any(|q| {
            Some(q.id.as_str()) != id.as_deref() && q.shortcut.eq_ignore_ascii_case(&shortcut)
        }) {
            return Err("já existe uma resposta rápida com esse atalho".into());
        }
        return with_db(&core, move |c| {
            ponte_sync::save_personal_reply(c, id.as_deref(), &shortcut, &message)
        })
        .await;
    }
    let (items, next) = with_db(&core, |c| {
        Ok((
            ponte_sync::quick_replies(c)?,
            ponte_sync::next_quick_reply_id(c)?,
        ))
    })
    .await?;
    let old = id
        .as_deref()
        .and_then(|i| items.iter().find(|q| q.id == i).cloned());
    if id.is_some() && old.is_none() {
        return Err("resposta rápida não encontrada".into());
    }
    let id = old.as_ref().map_or(next, |q| q.id.clone());
    if items
        .iter()
        .any(|q| q.id != id && q.shortcut.eq_ignore_ascii_case(&shortcut))
    {
        return Err("já existe uma resposta rápida com esse atalho".into());
    }
    // Palavras-chave e contagem de uso vêm do celular e são mantidas.
    let (keywords, count) = old.map_or((vec![], 0), |q| (q.keywords, q.count));
    engine(&core)
        .await?
        .save_quick_reply(&id, &shortcut, &message, keywords.clone(), count)
        .await
        .map_err(|e| e.to_string())?;
    let fact = SyncFact::QuickReply {
        id: id.clone(),
        shortcut,
        message,
        keywords,
        count,
        deleted: false,
        at_ms: now_ms(),
    };
    with_db(&core, move |c| ponte_sync::apply(c, &[fact])).await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(id)
}

/// Apaga a resposta rápida (C32).
#[tauri::command]
#[specta::specta]
pub(crate) async fn delete_quick_reply(
    app: AppHandle,
    core: State<'_, Core>,
    id: String,
) -> Result<(), String> {
    if id.starts_with('p') {
        // Resposta pronta pessoal (conta comum): só neste computador.
        return with_db(&core, move |c| ponte_sync::delete_personal_reply(c, &id)).await;
    }
    engine(&core)
        .await?
        .delete_quick_reply(&id)
        .await
        .map_err(|e| e.to_string())?;
    let fact = SyncFact::QuickReply {
        id,
        shortcut: String::new(),
        message: String::new(),
        keywords: vec![],
        count: 0,
        deleted: true,
        at_ms: now_ms(),
    };
    with_db(&core, move |c| ponte_sync::apply(c, &[fact])).await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(())
}

/// Põe ou tira a conversa da lista (B08).
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_chat_in_list(
    app: AppHandle,
    core: State<'_, Core>,
    list: String,
    jid: String,
    member: bool,
) -> Result<(), String> {
    if ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err(EngineError::InvalidChat.to_string());
    }
    engine(&core)
        .await?
        .set_chat_list_member(&list, &jid, member)
        .await
        .map_err(|e| e.to_string())?;
    let fact = SyncFact::ListMember {
        list,
        chat: jid,
        member,
        at_ms: now_ms(),
    };
    with_db(&core, move |c| ponte_sync::apply(c, &[fact])).await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(())
}

/// Tranca ou destranca a conversa (B10), sincronizado com o celular. Destrancar só com a pasta aberta.
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_chat_locked(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    locked: bool,
) -> Result<(), String> {
    if ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err(EngineError::InvalidChat.to_string());
    }
    if !locked && !crate::applock::locked_chats_open() {
        return Err("abra as conversas trancadas primeiro".into());
    }
    engine(&core)
        .await?
        .set_chat_locked(&jid, locked)
        .await
        .map_err(|e| e.to_string())?;
    let fact = SyncFact::ChatLocked {
        chat: jid,
        locked,
        at_ms: now_ms(),
    };
    with_db(&core, move |c| ponte_sync::apply(c, &[fact])).await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(())
}

/// Favoritas (B09): põe ou tira a conversa da lista, sincronizada com o celular (precisa de conexão).
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_favorite(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    favorite: bool,
) -> Result<(), String> {
    if ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err(EngineError::InvalidChat.to_string());
    }
    let mut list = with_db(&core, ponte_sync::favorites).await?;
    list.retain(|j| *j != jid);
    if favorite {
        list.push(jid);
    }
    engine(&core)
        .await?
        .set_favorites(&list)
        .await
        .map_err(|e| e.to_string())?;
    let fact = SyncFact::Favorites {
        chats: list,
        at_ms: now_ms(),
    };
    with_db(&core, move |c| ponte_sync::apply(c, &[fact])).await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(())
}

/// Abre um álbum (D02) para mandar várias fotos e vídeos juntos: devolve o id que vai em cada mídia
/// (`MediaExtras::album`). Precisa de conexão; sem ela, a interface manda as mídias soltas.
#[tauri::command]
#[specta::specta]
pub(crate) async fn start_album(
    core: State<'_, Core>,
    jid: String,
    images: u32,
    videos: u32,
) -> Result<String, String> {
    if ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err(EngineError::InvalidChat.to_string());
    }
    if images + videos < 2 || images + videos > 30 {
        return Err("um álbum tem de 2 a 30 fotos e vídeos".into());
    }
    let eng = engine(&core).await?;
    let id = eng.new_message_id().await.map_err(|e| e.to_string())?;
    eng.send_album(&jid, &id, images, videos)
        .await
        .map_err(|e| e.to_string())?;
    Ok(id)
}

/// Envia um arquivo preparado, com legenda e resposta opcionais. A miniatura e as dimensões vêm da interface.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub(crate) async fn send_media(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    prepared: crate::media::PreparedMedia,
    caption: Option<String>,
    reply_to: Option<String>,
    reply_chat: Option<String>,
    extras: MediaExtras,
) -> Result<String, String> {
    use base64::Engine as _;
    let MediaExtras {
        thumbnail,
        width,
        height,
        duration_secs,
        view_once,
        album,
        sticker_audio,
    } = extras;
    if view_once
        && !matches!(
            prepared.kind,
            ponte_core_domain::chat::MessageKind::Image
                | ponte_core_domain::chat::MessageKind::Video
        )
    {
        return Err("só fotos e vídeos podem ser de visualização única".into());
    }
    if !crate::media::valid_file_name(&prepared.file)
        || !crate::media::media_dir(&core).join(&prepared.file).exists()
    {
        return Err("o arquivo preparado não existe mais".into());
    }
    if ponte_core_domain::Jid::parse(&jid).is_err() {
        return Err(EngineError::InvalidChat.to_string());
    }
    let thumb = thumbnail
        .as_deref()
        .map(|t| t.trim_start_matches("data:image/jpeg;base64,"))
        .and_then(|t| base64::engine::general_purpose::STANDARD.decode(t).ok())
        .filter(|t| t.len() <= 64 * 1024);
    let id = engine(&core)
        .await?
        .new_message_id()
        .await
        .map_err(|e| e.to_string())?;
    let (j, i) = (jid.clone(), id.clone());
    let media = ponte_core_domain::chat::MediaRef {
        kind: prepared.kind,
        direct_path: String::new(),
        media_key: vec![],
        file_enc_sha256: vec![],
        file_sha256: vec![],
        file_length: prepared.size as u64,
        mimetype: Some(prepared.mimetype),
        file_name: Some(prepared.name),
        width,
        height,
        duration_secs,
        thumbnail: thumb,
        waveform: None,
        url: None,
        sidecar: None,
        key_timestamp: None,
    };
    let (file, gif, kind) = (prepared.file, prepared.gif, prepared.kind);
    with_db(&core, move |c| {
        let quote = reply_quote(c, &j, reply_to.as_deref(), reply_chat.as_deref())?;
        ponte_sync::enqueue_media(c, &j, &i, caption.as_deref(), quote, media, &file, now_ms())?;
        // O som da figurinha entra na mesma transação lógica, antes de a fila de saída acordar.
        if let Some((audio, audio_file)) =
            sticker_audio.filter(|_| kind == ponte_core_domain::chat::MessageKind::Sticker)
        {
            let audio_id = format!("{i}{}", ponte_wa_adapter::STICKER_AUDIO_SUFFIX);
            ponte_sync::attach_local_media(c, &j, &audio_id, audio, &audio_file)?;
        }
        // Menções na legenda (C10), como no texto.
        let mentions = text_mentions(&j, caption.as_deref().unwrap_or(""));
        if !mentions.is_empty() {
            ponte_sync::apply(
                c,
                &[SyncFact::Mentions {
                    chat: j.clone(),
                    id: i.clone(),
                    mentions,
                }],
            )?;
        }
        if let Some(album) = album.filter(|_| {
            matches!(
                kind,
                ponte_core_domain::chat::MessageKind::Image
                    | ponte_core_domain::chat::MessageKind::Video
            )
        }) {
            ponte_sync::apply(
                c,
                &[SyncFact::AlbumItem {
                    chat: j.clone(),
                    id: i.clone(),
                    album,
                }],
            )?;
        }
        if gif {
            ponte_sync::apply(
                c,
                &[SyncFact::Gif {
                    chat: j.clone(),
                    id: i.clone(),
                }],
            )?;
        }
        if view_once {
            ponte_sync::apply(
                c,
                &[ponte_core_domain::chat::SyncFact::ViewOnce {
                    chat: j.clone(),
                    id: i.clone(),
                }],
            )?;
        }
        Ok(())
    })
    .await?;
    core.outbox_wake.notify_one();
    let _ = ChatsChangedEvent.emit(&app);
    Ok(id)
}

/// Pessoas citadas com "@<número>" num texto ou legenda de grupo (C10); fora de grupo, nenhuma.
fn text_mentions(chat: &str, text: &str) -> Vec<ponte_core_domain::chat::Mention> {
    if !chat.ends_with("@g.us") {
        return vec![];
    }
    use ponte_core_domain::chat::{MENTION_ALL, Mention};
    let mut out: Vec<Mention> = ponte_wa_adapter::mention_tokens(text)
        .into_iter()
        .map(|t| Mention {
            jid: format!("{t}@s.whatsapp.net"),
            token: t,
        })
        .collect();
    if ponte_wa_adapter::mentions_all(text) {
        out.push(Mention {
            token: MENTION_ALL.into(),
            jid: MENTION_ALL.into(),
        });
    }
    out
}

/// Prazo do WhatsApp para editar uma mensagem própria.
pub const EDIT_WINDOW_MS: i64 = 15 * 60 * 1000;
/// Prazo para apagar para todos (mensagem própria).
pub const REVOKE_WINDOW_MS: i64 = 2 * 24 * 60 * 60 * 1000;

/// Regras do app oficial para cada ação; `Err` com o motivo, em português, para a interface.
/// `group_admin`: esta conta é administradora do grupo (pode apagar para todos a mensagem de outra pessoa, C08).
pub fn check_message_action(
    t: &ponte_sync::MessageTarget,
    pending: bool,
    action: &MessageAction,
    now: i64,
    group_admin: bool,
) -> Result<(), String> {
    if t.revoked && *action != MessageAction::DeleteForMe {
        return Err("esta mensagem foi apagada".into());
    }
    if pending && *action != MessageAction::DeleteForMe {
        return Err("esta mensagem ainda não foi enviada".into());
    }
    match action {
        MessageAction::Edit { text } => {
            if !t.from_me || t.kind != MessageKind::Text {
                return Err("só dá para editar mensagens de texto suas".into());
            }
            if now - t.ts_ms > EDIT_WINDOW_MS {
                return Err("o prazo para editar (15 minutos) já passou".into());
            }
            if text.trim().is_empty() || text.chars().count() > MAX_TEXT_CHARS {
                return Err("texto inválido".into());
            }
        }
        MessageAction::Revoke => {
            if !t.from_me && !group_admin {
                return Err("só dá para apagar para todos as mensagens suas".into());
            }
            if !t.from_me && t.sender.is_none() {
                return Err("autor da mensagem desconhecido".into());
            }
            if now - t.ts_ms > REVOKE_WINDOW_MS {
                return Err("o prazo para apagar para todos (2 dias) já passou".into());
            }
        }
        MessageAction::React { emoji } if emoji.chars().count() > 16 => {
            return Err("reação inválida".into());
        }
        MessageAction::Pin { secs }
            if *secs != 0 && !ponte_core_domain::chat::PIN_DURATIONS.contains(secs) =>
        {
            return Err("prazo para fixar inválido".into());
        }
        MessageAction::Pin { .. } if t.kind == MessageKind::System => {
            return Err("esta mensagem não pode ser fixada".into());
        }
        _ => {}
    }
    Ok(())
}

/// Reagir, editar, apagar ou favoritar uma mensagem (C06–C09, C12).
#[tauri::command]
#[specta::specta]
async fn message_action(
    core: State<'_, Core>,
    jid: String,
    id: String,
    action: MessageAction,
) -> Result<(), String> {
    let (j, i) = (jid.clone(), id.clone());
    let (target, pending, group_admin) = with_db(&core, move |c| {
        let t = ponte_sync::message_target(c, &j, &i)?;
        let pending = ponte_sync::is_pending(c, &j, &i)?;
        let admin = j.ends_with("@g.us")
            && ponte_sync::group_snapshot(c, &j, 0)?.is_some_and(|(g, _)| g.i_am_admin());
        Ok((t, pending, admin))
    })
    .await?;
    let t = target.ok_or("mensagem não encontrada")?;
    check_message_action(&t, pending, &action, now_ms(), group_admin)?;
    let target = ponte_wa_adapter::MsgRef {
        id: t.id,
        from_me: t.from_me,
        sender: t.sender,
        ts_ms: t.ts_ms,
    };
    match engine(&core)
        .await?
        .message_action(&jid, &target, &action)
        .await
    {
        Ok(()) => Ok(()),
        // Sem conexão: a ação já vale aqui e sai quando reconectar (a fila de saída leva).
        Err(EngineError::Offline | EngineError::NotRunning) => {
            let now = now_ms();
            with_db(&core, move |c| {
                ponte_sync::enqueue_action(
                    c,
                    &jid,
                    &target.id,
                    &action,
                    target.from_me,
                    target.sender.as_deref(),
                    target.ts_ms,
                    now,
                )?;
                ponte_sync::apply(
                    c,
                    &[ponte_wa_adapter::fact_for_message_action(
                        &jid, &target, &action, now,
                    )],
                )
            })
            .await?;
            core.outbox_wake.notify_one();
            Ok(())
        }
        Err(e) => Err(e.to_string()),
    }
}

/// "Tentar de novo" numa mensagem que não foi enviada: volta para a fila com o mesmo id.
#[tauri::command]
#[specta::specta]
async fn retry_send(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
    id: String,
) -> Result<(), String> {
    let queued = with_db(&core, move |c| {
        ponte_sync::retry_send(c, &jid, &id, now_ms())
    })
    .await?;
    if !queued {
        return Err("esta mensagem já foi enviada ou não existe mais".into());
    }
    core.outbox_wake.notify_one();
    let _ = ChatsChangedEvent.emit(&app);
    Ok(())
}

/// Mensagem de voz recebida tocada (D07): o autor recebe o recibo "reproduzida". Sem conexão, não é reenviado.
#[tauri::command]
#[specta::specta]
async fn mark_voice_played(
    core: State<'_, Core>,
    jid: String,
    id: String,
    sender: Option<String>,
) -> Result<(), String> {
    let marks = [ReadMark { id, sender }];
    match engine(&core).await?.mark_played(&jid, &marks).await {
        Ok(()) | Err(EngineError::Offline | EngineError::NotRunning) => Ok(()),
        Err(e) => {
            tracing::warn!(erro = %e, "recibo de reproduzida falhou");
            Ok(())
        }
    }
}

/// Conversa aberta e visível (B05, C13): confirma a leitura das recebidas e marca como lida neste computador.
/// Sem conexão, marca só aqui; as confirmações não são reenviadas depois.
#[tauri::command]
#[specta::specta]
pub(crate) async fn mark_chat_read(
    app: AppHandle,
    core: State<'_, Core>,
    jid: String,
) -> Result<(), String> {
    // Lida: some o aviso da conversa e zera a contagem.
    core.unread_toasts
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .remove(&jid);
    #[cfg(windows)]
    crate::notify::remove(&jid);
    let j = jid.clone();
    let unread = with_db(&core, move |c| ponte_sync::unread_incoming(c, &j)).await?;
    if !unread.is_empty() {
        let marks: Vec<ReadMark> = unread
            .iter()
            .map(|u| ReadMark {
                id: u.id.clone(),
                sender: u.sender.clone(),
            })
            .collect();
        match engine(&core).await?.mark_read(&jid, &marks).await {
            Ok(()) | Err(EngineError::Offline | EngineError::NotRunning) => {}
            Err(e) => tracing::warn!(erro = %e, "confirmação de leitura falhou"),
        }
    }
    // Lida até a mais nova recebida (ou agora, se ela estiver no futuro por relógio adiantado).
    let at = unread
        .iter()
        .map(|u| u.ts_ms)
        .max()
        .unwrap_or(0)
        .max(now_ms());
    with_db(&core, move |c| {
        ponte_sync::apply(
            c,
            &[SyncFact::MarkedRead {
                chat: jid,
                read: true,
                at_ms: at,
            }],
        )
    })
    .await?;
    let _ = ChatsChangedEvent.emit(&app);
    Ok(())
}

/// Avisa que esta conta está digitando ou parou (C14). Sem conexão, não faz nada.
#[tauri::command]
#[specta::specta]
async fn set_activity(
    core: State<'_, Core>,
    jid: String,
    activity: Activity,
) -> Result<(), String> {
    match engine(&core).await?.set_activity(&jid, activity).await {
        Ok(()) | Err(EngineError::Offline | EngineError::NotRunning) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// Rascunho salvo da conversa (B11).
#[tauri::command]
#[specta::specta]
async fn get_draft(core: State<'_, Core>, jid: String) -> Result<Option<String>, String> {
    with_db(&core, move |c| ponte_sync::draft(c, &jid)).await
}

#[tauri::command]
#[specta::specta]
async fn set_draft(core: State<'_, Core>, jid: String, text: String) -> Result<(), String> {
    with_db(&core, move |c| {
        ponte_sync::set_draft(c, &jid, &text, now_ms())
    })
    .await
}

/// Paleta e tema escolhidos (Conta → Aparência).
#[tauri::command]
#[specta::specta]
async fn get_appearance(core: State<'_, Core>) -> Result<crate::appearance::Appearance, String> {
    Ok(crate::appearance::load(&core.dir))
}

/// `false` na primeira abertura: a interface mostra as boas-vindas com a escolha da aparência.
#[tauri::command]
#[specta::specta]
async fn appearance_chosen(core: State<'_, Core>) -> Result<bool, String> {
    Ok(crate::appearance::chosen(&core.dir))
}

/// Barra de título da janela no mesmo tema da interface (`system` segue o Windows).
#[tauri::command]
#[specta::specta]
async fn sync_window_theme(
    app: AppHandle,
    theme: crate::appearance::ThemeMode,
) -> Result<(), String> {
    use crate::appearance::ThemeMode;
    use tauri::Manager;
    let t = match theme {
        ThemeMode::System => None,
        ThemeMode::Light => Some(tauri::Theme::Light),
        ThemeMode::Dark => Some(tauri::Theme::Dark),
    };
    if let Some(w) = app.get_webview_window("main") {
        w.set_theme(t).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
#[specta::specta]
async fn set_appearance(
    core: State<'_, Core>,
    appearance: crate::appearance::Appearance,
) -> Result<(), String> {
    crate::appearance::save(&core.dir, appearance).map_err(|e| e.to_string())
}

/// A interface chama isto depois da 1ª pintura. No modo de fumaça (`PONTE_SMOKE_OUT`), grava o tempo e encerra.
#[tauri::command]
#[specta::specta]
async fn ui_ready(app: AppHandle, core: State<'_, Core>) -> Result<(), String> {
    let ms = crate::uptime_ms();
    tracing::info!(ms, "interface pronta");
    if let Some(out) = &core.smoke_out {
        let ok = core.session.read().await.db.is_ok();
        let _ = std::fs::write(out, format!("{{\"ui_ready_ms\":{ms},\"db_ok\":{ok}}}"));
        let handle = app.clone();
        std::thread::spawn(move || {
            // Dá tempo para o medidor de memória amostrar a janela aberta.
            std::thread::sleep(std::time::Duration::from_secs(8));
            handle.exit(0);
        });
    }
    Ok(())
}

pub fn specta_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        .commands(tauri_specta::collect_commands![
            app_status,
            current_pairing_qr,
            pairing_qr_exhausted,
            request_pair_code,
            restart_engine,
            logout,
            list_chats,
            chat_messages,
            list_contacts,
            chat_action,
            send_text,
            retry_send,
            message_action,
            search_messages,
            start_chat_with_number,
            open_chat,
            media_url,
            save_media,
            pick_files,
            avatar_url,
            set_presence,
            voice_start,
            forward_message,
            set_active_chat,
            take_pending_open,
            crate::share::take_shared_files,
            crate::share::send_to_enabled,
            crate::share::set_send_to,
            prepare_media_bytes,
            voice_chunk,
            voice_cancel,
            voice_send,
            prepare_media,
            discard_prepared,
            crate::media::trim_prepared_video,
            answer_choice,
            send_media,
            mark_chat_read,
            mark_voice_played,
            dnd_exception,
            crate::stickers::person_mask,
            crate::snapshots::snapshot_mode,
            crate::snapshots::snapshot,
            crate::snapshots::snapshot_done,
            set_dnd_exception,
            set_activity,
            get_draft,
            set_draft,
            get_appearance,
            set_appearance,
            appearance_chosen,
            sync_window_theme,
            crate::groups::group_info,
            crate::groups::group_action,
            crate::groups::group_invite_link,
            crate::groups::group_message_receipts,
            crate::groups::mention_candidates,
            crate::groups::create_group,
            crate::groups::invite_preview,
            crate::groups::join_group,
            crate::groups::group_requests,
            crate::status::status_overview,
            crate::status::status_privacy,
            crate::status::set_status_privacy,
            crate::status::post_voice_status,
            start_album,
            set_favorite,
            set_chat_locked,
            crate::applock::open_locked_chats,
            crate::applock::close_locked_chats,
            crate::contact::save_contact,
            crate::contact::report,
            crate::contact::find_username,
            crate::groups::my_member_label,
            crate::groups::set_member_label,
            chat_lists,
            create_chat_list,
            delete_chat_list,
            set_chat_in_list,
            quick_replies,
            save_quick_reply,
            delete_quick_reply,
            crate::profiles::accounts,
            crate::profiles::add_account,
            crate::profiles::switch_account,
            crate::profiles::remove_account,
            crate::status::view_status,
            crate::status::reply_status,
            crate::status::react_status,
            crate::status::mute_status,
            crate::status::post_text_status,
            crate::status::post_media_status,
            crate::status::delete_status,
            crate::status::status_viewers,
            crate::transcribe::transcription_state,
            crate::translate::translation_state,
            crate::channels::list_channels,
            crate::calls::current_call,
            crate::calls::start_call,
            crate::calls::accept_call,
            crate::calls::reject_call,
            crate::calls::end_call,
            crate::calls::mute_call,
            crate::calls::set_camera,
            crate::calls::start_group_call,
            crate::calls::share_screen,
            crate::calls::call_reaction,
            crate::calls::raise_hand,
            crate::calls::create_call_link,
            crate::calls::preview_call_link,
            crate::calls::join_call_link,
            crate::calls::answer_waiting,
            crate::calls::set_call_approval,
            crate::calls::cancel_call_join,
            crate::calls::list_monitors,
            crate::calls::invite_to_call,
            crate::privacy::privacy_state,
            crate::privacy::set_privacy,
            crate::privacy::set_default_timer,
            crate::privacy::set_link_previews_off,
            crate::privacy::list_blocked,
            crate::privacy::set_blocked,
            crate::profile::own_profile,
            crate::prefs::get_preferences,
            crate::applock::lock_state,
            crate::applock::unlock_with_password,
            crate::applock::unlock_with_hello,
            crate::applock::lock_now,
            crate::applock::forget_lock,
            crate::applock::hello_ready,
            crate::storage::storage_usage,
            crate::storage::clear_storage,
            crate::stickers::list_stickers,
            crate::stickers::favorite_sticker,
            crate::stickers::send_sticker,
            crate::stickers::send_new_sticker,
            crate::contact::contact_info,
            crate::contact::chat_gallery,
            crate::contact::send_contacts,
            crate::location::current_location,
            crate::capture::on_battery,
            crate::calendar::add_to_calendar,
            crate::transcribe::save_voice_mp3,
            crate::popout::open_video_window,
            crate::location::send_location,
            crate::polls::send_poll,
            crate::polls::vote_poll,
            crate::polls::poll_view,
            crate::polls::send_event,
            crate::polls::respond_event,
            crate::polls::event_view,
            crate::timers::chat_timer,
            crate::pins::pinned_messages,
            crate::pins::unread_mentions,
            crate::groups::set_group_photo,
            crate::link_preview::link_preview,
            request_older_history,
            crate::profile::self_chat,
            crate::timers::set_chat_timer,
            crate::ui_lang::set_ui_language,
            crate::external::open_external,
            crate::updater::check_update,
            crate::scheduled::schedule_message,
            crate::scheduled::scheduled_list,
            crate::scheduled::cancel_scheduled,
            crate::popout::open_chat_window,
            crate::popout::set_window_on_top,
            crate::presentation::presentation_state,
            crate::presentation::set_presentation,
            crate::reports::save_text_download,
            crate::reports::save_pdf_download,
            crate::reports::problem_report,
            crate::reports::crash_pending,
            crate::reports::dismiss_crash,
            crate::storage::media_library,
            crate::storage::free_media,
            search_messages_filtered,
            crate::jumplist::update_jump_list,
            crate::groups::message_reactions,
            crate::updater::pending_update,
            crate::updater::install_update,
            crate::applock::set_lock,
            crate::prefs::set_preferences,
            crate::profile::set_profile_name,
            crate::profile::set_about,
            crate::profile::set_profile_photo,
            crate::devices::call_devices,
            crate::devices::set_call_devices,
            crate::devices::test_speaker,
            crate::devices::test_mic,
            crate::docpreview::document_preview,
            crate::calls::list_calls,
            crate::communities::list_communities,
            crate::communities::community_detail,
            crate::communities::create_community_group,
            crate::communities::join_community_group,
            crate::communities::create_community,
            crate::communities::link_community_group,
            crate::communities::unlink_community_group,
            crate::communities::deactivate_community,
            crate::communities::leave_community,
            crate::channels::channel_posts,
            crate::channels::channel_preview,
            crate::channels::follow_channel,
            crate::channels::unfollow_channel,
            crate::channels::mute_channel,
            crate::channels::react_channel,
            crate::channels::create_channel,
            crate::channels::search_channels,
            crate::dragout::drag_media_out,
            security_code,
            crate::channels::edit_channel,
            crate::channels::set_channel_photo,
            crate::channels::delete_channel,
            crate::channels::post_channel,
            crate::channels::post_channel_poll,
            crate::transcribe::enable_transcription,
            crate::transcribe::disable_transcription,
            crate::transcribe::transcribe_message,
            crate::translate::enable_translation,
            crate::translate::disable_translation,
            crate::translate::translate_text,
            ui_ready
        ])
        .events(tauri_specta::collect_events![
            ConnectionChangedEvent,
            PairingQrEvent,
            PairingQrExhaustedEvent,
            PairingCodeFailedEvent,
            ChatsChangedEvent,
            HistorySyncProgressEvent,
            ActivityEvent,
            OpenChatEvent,
            crate::share::SharedFilesEvent,
            crate::transcribe::TranscriptionStateEvent,
            crate::translate::TranslationStateEvent,
            crate::presentation::PresentationEvent,
            crate::calls::CallStateEvent,
            crate::privacy::AccountSettingsEvent,
            crate::prefs::PreferencesEvent,
            crate::applock::LockStateEvent,
            crate::updater::UpdateAvailableEvent,
            crate::scheduled::ScheduledSentEvent,
            crate::scheduled::ScheduledChangedEvent,
            crate::updater::UpdateProgressEvent,
            SessionWipedEvent
        ])
}

/// Só em desenvolvimento e testes: o release não regenera os bindings.
#[cfg(any(debug_assertions, test))]
pub fn export_bindings(b: &tauri_specta::Builder<tauri::Wry>) -> Result<(), String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/ipc/bindings.ts");
    b.export(
        specta_typescript::Typescript::default()
            .header("// Gerado por tauri-specta. Não edite à mão.\n"),
        path,
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn caption_mentions_only_in_groups() {
        let m = super::text_mentions("120363000000000001@g.us", "olha @5511900000001 aqui");
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].jid, "5511900000001@s.whatsapp.net");
        assert!(super::text_mentions("5511900000002@s.whatsapp.net", "@5511900000001").is_empty());
    }

    #[test]
    fn exports_typescript_bindings() {
        super::export_bindings(&super::specta_builder()).expect("export");
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/ipc/bindings.ts");
        let ts = std::fs::read_to_string(path).unwrap();
        for needle in [
            "appStatus",
            "currentPairingQr",
            "requestPairCode",
            "restartEngine",
            "logout",
            "uiReady",
            "connectionChangedEvent",
            "pairingQrEvent",
            "sessionWipedEvent",
            "listChats",
            "chatMessages",
            "listContacts",
            "chatAction",
            "chatsChangedEvent",
            "sendText",
            "retrySend",
            "messageAction",
            "searchMessages",
            "startChatWithNumber",
            "openChat",
            "mediaUrl",
            "saveMedia",
            "prepareMedia",
            "avatarUrl",
            "voiceStart",
            "forwardMessage",
            "voiceSend",
            "sendMedia",
            "markChatRead",
            "setActivity",
            "getDraft",
            "setDraft",
            "activityEvent",
            "getAppearance",
            "groupInfo",
            "groupAction",
            "groupInviteLink",
            "groupMessageReceipts",
            "mentionCandidates",
            "createGroup",
            "invitePreview",
            "joinGroup",
            "groupRequests",
            "statusOverview",
            "postTextStatus",
            "replyStatus",
            "transcribeMessage",
            "listChannels",
            "startCall",
            "acceptCall",
            "listCalls",
            "callStateEvent",
            "listCommunities",
            "communityDetail",
            "channelPosts",
            "followChannel",
            "transcriptionStateEvent",
            "translateText",
            "translationStateEvent",
            "GroupView",
            "Palette",
            "MessageStatus",
            "ChatSummary",
            "ConnectionState",
            "EngineKind",
        ] {
            assert!(ts.contains(needle), "bindings sem {needle}");
        }
    }

    #[test]
    fn message_action_rules() {
        use super::*;
        let now = 10 * 60 * 60 * 1000;
        let t = |from_me: bool, age: i64| ponte_sync::MessageTarget {
            id: "X".into(),
            from_me,
            sender: None,
            ts_ms: now - age,
            kind: MessageKind::Text,
            body: Some("oi".into()),
            revoked: false,
        };
        let edit = MessageAction::Edit {
            text: "novo".into(),
        };
        assert!(check_message_action(&t(true, 60_000), false, &edit, now, false).is_ok());
        assert!(
            check_message_action(&t(true, EDIT_WINDOW_MS + 1), false, &edit, now, false).is_err()
        );
        assert!(check_message_action(&t(false, 1), false, &edit, now, false).is_err());
        assert!(
            check_message_action(&t(true, 1), true, &edit, now, false).is_err(),
            "pendente"
        );
        assert!(
            check_message_action(&t(true, 1), false, &MessageAction::Revoke, now, false).is_ok()
        );
        assert!(
            check_message_action(&t(false, 1), false, &MessageAction::Revoke, now, false).is_err()
        );
        let star = MessageAction::Star { starred: true };
        assert!(check_message_action(&t(false, 9_000_000), false, &star, now, false).is_ok());
        let mut gone = t(true, 1);
        gone.revoked = true;
        assert!(check_message_action(&gone, false, &star, now, false).is_err());
        assert!(
            check_message_action(&gone, false, &MessageAction::DeleteForMe, now, false).is_ok()
        );
        // Admin do grupo apaga para todos a mensagem de outra pessoa (C08), se o autor é conhecido.
        let mut other = t(false, 1);
        assert!(check_message_action(&other, false, &MessageAction::Revoke, now, true).is_err());
        other.sender = Some("5511900000001@s.whatsapp.net".into());
        assert!(check_message_action(&other, false, &MessageAction::Revoke, now, true).is_ok());
        assert!(check_message_action(&other, false, &MessageAction::Revoke, now, false).is_err());
    }

    #[test]
    fn qr_svg_renders() {
        let svg = crate::qr_svg("2@exemplo,abc").unwrap();
        assert!(svg.contains("<svg") && svg.contains("</svg>"));
    }
}
