//! Conversas, contatos e mensagens como fatos de sincronização (Fase 4).
//!
//! Cada fato tem um carimbo de tempo (`at_ms`). O materializador (`ponte-sync`) aplica a regra
//! "o mais recente vence" campo a campo, o que torna o resultado independente da ordem de chegada e de repetições.
//! O histórico, o app-state e as mensagens ao vivo chegam fora de ordem e às vezes duplicados.

use serde::{Deserialize, Serialize};

/// Tipo de conversa, derivado do servidor do identificador.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ChatKind {
    Direct,
    Group,
    Newsletter,
    Broadcast,
    Other,
}

impl ChatKind {
    pub fn from_server(server: &str) -> Self {
        match server {
            "s.whatsapp.net" | "c.us" | "lid" | "hosted" | "hosted.lid" => Self::Direct,
            "g.us" => Self::Group,
            "newsletter" => Self::Newsletter,
            "broadcast" => Self::Broadcast,
            _ => Self::Other,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Direct => "direct",
            Self::Group => "group",
            Self::Newsletter => "newsletter",
            Self::Broadcast => "broadcast",
            Self::Other => "other",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "direct" => Self::Direct,
            "group" => Self::Group,
            "newsletter" => Self::Newsletter,
            "broadcast" => Self::Broadcast,
            _ => Self::Other,
        }
    }
}

/// Tipo de mensagem, para prévia e ícone na lista (o conteúdo completo é da Fase 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    Text,
    Image,
    Video,
    Audio,
    VoiceNote,
    Document,
    Sticker,
    Location,
    Contact,
    Poll,
    /// Evento (C18).
    Event,
    /// Chegou, mas ainda não foi decifrada (C20): "Aguardando esta mensagem" até a de verdade chegar com o mesmo id.
    Pending,
    System,
    Other,
}

impl MessageKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Image => "image",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::VoiceNote => "voice_note",
            Self::Document => "document",
            Self::Sticker => "sticker",
            Self::Location => "location",
            Self::Contact => "contact",
            Self::Poll => "poll",
            Self::Event => "event",
            Self::Pending => "pending",
            Self::System => "system",
            Self::Other => "other",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "text" => Self::Text,
            "image" => Self::Image,
            "video" => Self::Video,
            "audio" => Self::Audio,
            "voice_note" => Self::VoiceNote,
            "document" => Self::Document,
            "sticker" => Self::Sticker,
            "location" => Self::Location,
            "contact" => Self::Contact,
            "poll" => Self::Poll,
            "event" => Self::Event,
            "pending" => Self::Pending,
            "system" => Self::System,
            _ => Self::Other,
        }
    }
}

/// Uma mensagem, como chega do histórico ou ao vivo. Identidade: (chat, id, from_me) — o mesmo id pode existir
/// nos dois sentidos em casos raros.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct MessageRecord {
    pub chat: String,
    pub id: String,
    /// Autor em grupos (participante); `None` em conversas diretas.
    pub sender: Option<String>,
    pub from_me: bool,
    pub ts_ms: i64,
    pub kind: MessageKind,
    /// Texto ou legenda, quando houver.
    pub text: Option<String>,
    /// Mensagem citada (resposta, C03).
    pub quoted: Option<Quote>,
}

/// Mídia de uma mensagem (Fase 6): o necessário para baixar do servidor e mostrar antes de baixar.
/// `Debug` não mostra chave, caminho nem conteúdo.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct MediaRef {
    pub kind: MessageKind,
    pub direct_path: String,
    pub media_key: Vec<u8>,
    pub file_enc_sha256: Vec<u8>,
    pub file_sha256: Vec<u8>,
    pub file_length: u64,
    pub mimetype: Option<String>,
    pub file_name: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration_secs: Option<u32>,
    /// Miniatura JPEG que vem dentro da mensagem (mostrada borrada até a mídia carregar).
    pub thumbnail: Option<Vec<u8>>,
    /// Forma de onda da mensagem de voz (64 amostras, 0–100).
    pub waveform: Option<Vec<u8>>,
    /// URL no servidor (mídia enviada por esta conta).
    pub url: Option<String>,
    /// Tabela para reprodução progressiva de vídeo e áudio enviados.
    pub sidecar: Option<Vec<u8>>,
    pub key_timestamp: Option<i64>,
}

impl MediaRef {
    /// Já está no servidor (recebida, ou enviada e com upload concluído).
    pub fn uploaded(&self) -> bool {
        !self.direct_path.is_empty() && !self.media_key.is_empty()
    }
}

impl std::fmt::Debug for MediaRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MediaRef")
            .field("kind", &self.kind)
            .field("file_length", &self.file_length)
            .finish()
    }
}

/// Referência à mensagem respondida: id, autor e uma prévia curta para mostrar acima da resposta.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Quote {
    pub id: String,
    /// Autor da citada (em grupos e quando conhecido).
    pub sender: Option<String>,
    /// A citada é desta conta.
    pub from_me: bool,
    pub preview: Option<String>,
    /// A citada é um status (resposta a status, I04): vai com `remote_jid = status@broadcast`.
    pub status: bool,
    /// Conversa da citada quando não é esta: resposta em particular a uma mensagem de grupo (C04).
    pub remote: Option<String>,
}

impl std::fmt::Debug for Quote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Quote")
            .field("from_me", &self.from_me)
            .finish()
    }
}

impl std::fmt::Debug for MessageRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Sem chat, autor nem texto: dados pessoais.
        f.debug_struct("MessageRecord")
            .field("from_me", &self.from_me)
            .field("ts_ms", &self.ts_ms)
            .field("kind", &self.kind)
            .field("has_text", &self.text.is_some())
            .finish()
    }
}

/// Estado de entrega de uma mensagem enviada por esta conta (C13). Só avança: um recibo atrasado nunca rebaixa
/// o estado, então a ordem de chegada dos recibos não importa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum MessageStatus {
    /// Na fila de saída deste computador (relógio).
    Pending,
    /// Aceita pelo servidor (✓).
    Sent,
    /// Entregue no aparelho do destinatário (✓✓).
    Delivered,
    /// Lida (✓✓ azul).
    Read,
    /// Mensagem de voz ou vídeo reproduzida.
    Played,
}

impl MessageStatus {
    pub fn rank(self) -> i64 {
        match self {
            Self::Pending => 1,
            Self::Sent => 2,
            Self::Delivered => 3,
            Self::Read => 4,
            Self::Played => 5,
        }
    }
    pub fn from_rank(r: i64) -> Option<Self> {
        Some(match r {
            1 => Self::Pending,
            2 => Self::Sent,
            3 => Self::Delivered,
            4 => Self::Read,
            5 => Self::Played,
            _ => return None,
        })
    }
}

/// O que alguém está fazendo numa conversa agora (C14). Não é gravado: só avisa a interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    Typing,
    Recording,
    Idle,
}

/// Silêncio de uma conversa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mute {
    Off,
    Until(i64),
    Forever,
}

/// Fatos de sincronização. Os carimbos `at_ms` vêm do app-state (horário da ação) ou do histórico.
#[derive(Clone, PartialEq, Eq, Hash)]
pub enum SyncFact {
    /// A conversa existe; nome opcional (do histórico ou do grupo).
    ChatSeen {
        chat: String,
        name: Option<String>,
        at_ms: i64,
    },
    /// Retrato do histórico: não lidas segundo o celular naquele momento.
    UnreadHint {
        chat: String,
        count: u32,
        at_ms: i64,
    },
    Message(MessageRecord),
    /// Estado de entrega de uma mensagem enviada por esta conta (`from_me`). O maior vence.
    Status {
        chat: String,
        id: String,
        status: MessageStatus,
    },
    /// O envio desistiu (`failed = true`) ou foi pedido de novo (`false`). O mais recente vence; só aparece
    /// enquanto a mensagem não chegou ao servidor.
    SendFailed {
        chat: String,
        id: String,
        failed: bool,
        at_ms: i64,
    },
    /// Mídia da mensagem `id` (descrição para baixar; o arquivo só é baixado quando pedido).
    Media {
        chat: String,
        id: String,
        media: MediaRef,
    },
    /// A mensagem é encaminhada (C05): mostra o rótulo "Encaminhada"; com `score` 5 ou mais, "Encaminhada com
    /// frequência". `score` = quantas vezes já foi encaminhada (1 = só agora).
    Forwarded {
        chat: String,
        id: String,
        score: u32,
    },
    /// Enquete (C17): pergunta, opções e o segredo que decifra os votos. `creator` = quem criou ("me" para esta conta).
    Poll {
        chat: String,
        id: String,
        creator: String,
        question: String,
        options: Vec<String>,
        /// Quantas opções cada pessoa pode marcar (0 ou 1 = uma só).
        selectable: u32,
        secret: Vec<u8>,
    },
    /// Voto numa enquete (C17): as opções escolhidas por `voter` ("me" para esta conta); o mais recente vence, e lista
    /// vazia tira o voto.
    PollVote {
        chat: String,
        poll_id: String,
        voter: String,
        options: Vec<String>,
        at_ms: i64,
    },
    /// Temporizador das mensagens temporárias da conversa (C15), em segundos; 0 desliga. O mais recente vence.
    ChatTimer {
        chat: String,
        secs: u32,
        at_ms: i64,
    },
    /// O grupo faz parte da comunidade `parent` (`None` = de nenhuma), visto em `at_ms` (G01). O mais recente vence.
    GroupParent {
        chat: String,
        parent: Option<String>,
        at_ms: i64,
    },
    /// A pessoa endereçada por `lid` (`…@lid`) é a do número `pn` (`…@s.whatsapp.net`). O que estava gravado pelo
    /// LID passa para o número e os fatos seguintes com o LID também vão para o número: uma conversa só por pessoa.
    LidMapped {
        lid: String,
        pn: String,
    },
    /// Nome de uma comunidade (G01), para a lista de conversas. O mais recente vence.
    CommunityName {
        jid: String,
        name: String,
        at_ms: i64,
    },
    /// Mensagem de outra pessoa apagada para todos por um admin do grupo (C08): quem apagou ("me" = esta conta).
    RevokedByAdmin {
        chat: String,
        id: String,
        admin: String,
    },
    /// Cartão da mensagem (C24, C25): contato compartilhado ou localização.
    Card {
        chat: String,
        id: String,
        card: crate::card::Card,
    },
    /// Mensagem fixada na conversa (C11) até `until_ms`; 0 = desafixada. O mais recente vence.
    MessagePin {
        chat: String,
        id: String,
        until_ms: i64,
        at_ms: i64,
    },
    /// Vídeo-mensagem circular (D09): mostrado num círculo, toca com um clique.
    RoundVideo {
        chat: String,
        id: String,
    },
    /// O vídeo é um GIF (D04): toca em loop, sem som e sem controles.
    Gif {
        chat: String,
        id: String,
    },
    /// Lista de conversas (B08; etiqueta do WhatsApp). `custom`: lista criada pela pessoa (as outras são as
    /// embutidas do celular, como "Não lidas"). `business`: etiqueta do WhatsApp Business (C32), com `color`
    /// (índice da paleta do WhatsApp). O mais recente vence.
    ListEdit {
        id: String,
        name: String,
        deleted: bool,
        custom: bool,
        business: bool,
        color: Option<i32>,
        order: i32,
        at_ms: i64,
    },
    /// Resposta rápida do WhatsApp Business (C32): "/atalho" vira o texto salvo. O mais recente vence.
    QuickReply {
        id: String,
        shortcut: String,
        message: String,
        keywords: Vec<String>,
        count: i32,
        deleted: bool,
        at_ms: i64,
    },
    /// A conversa entrou (`member`) ou saiu da lista (B08). O mais recente vence.
    ListMember {
        list: String,
        chat: String,
        member: bool,
        at_ms: i64,
    },
    /// Evento (C18): o convite e o segredo que decifra as respostas.
    Event(EventRecord),
    /// Resposta a um evento (C18): `response` = "going", "maybe", "not_going" ou "" (tirou a resposta). O
    /// `responder` é "me" para esta conta. A mais recente vence.
    EventResponse {
        chat: String,
        event_id: String,
        responder: String,
        response: String,
        at_ms: i64,
    },
    /// Etiqueta que a pessoa `member` escolheu para si no grupo `chat` (F11); vazia = sem etiqueta. A mais
    /// recente vence.
    MemberLabel {
        chat: String,
        member: String,
        label: String,
        at_ms: i64,
    },
    /// Conversa trancada (B10): fica numa pasta à parte, aberta com o Windows Hello ou a senha do app. O mais
    /// recente vence.
    ChatLocked {
        chat: String,
        locked: bool,
        at_ms: i64,
    },
    /// Conversas favoritas (B09), na ordem do celular. A lista inteira vem de uma vez; a mais recente vence.
    Favorites {
        chats: Vec<String>,
        at_ms: i64,
    },
    /// A foto ou o vídeo `id` faz parte do álbum `album` (D02): aparecem juntos.
    AlbumItem {
        chat: String,
        id: String,
        album: String,
    },
    /// Foto ou vídeo de visualização única (C16): o conteúdo nunca é guardado nem mostrado aqui (abre só no celular).
    ViewOnce {
        chat: String,
        id: String,
    },
    /// A mensagem é temporária (C15): some `secs` segundos depois de enviada.
    Expiring {
        chat: String,
        id: String,
        secs: u32,
    },
    /// A foto de perfil de `jid` mudou: a guardada deixa de valer (E03).
    AvatarChanged {
        jid: String,
    },
    /// Reação (C09). `reactor = "me"` para esta conta; `emoji = None` remove. A mais recente de cada pessoa vence.
    Reaction {
        chat: String,
        target_id: String,
        reactor: String,
        emoji: Option<String>,
        at_ms: i64,
    },
    /// Novo texto de uma mensagem editada (C06). A edição mais recente vence.
    Edited {
        chat: String,
        id: String,
        text: String,
        at_ms: i64,
    },
    /// Apagada para todos (C08): o conteúdo sai do disco; fica "Mensagem apagada".
    Revoked {
        chat: String,
        id: String,
        at_ms: i64,
    },
    /// Apagada só para mim (C07): some deste computador e não volta.
    DeletedForMe {
        chat: String,
        id: String,
        at_ms: i64,
    },
    /// Favoritada ou não (C12). O mais recente vence.
    Starred {
        chat: String,
        id: String,
        starred: bool,
        at_ms: i64,
    },
    Pinned {
        chat: String,
        pinned: bool,
        at_ms: i64,
    },
    Archived {
        chat: String,
        archived: bool,
        at_ms: i64,
    },
    Muted {
        chat: String,
        mute: Mute,
        at_ms: i64,
    },
    /// `read = true`: tudo até `at_ms` foi lido. `read = false`: marcada como não lida.
    MarkedRead {
        chat: String,
        read: bool,
        at_ms: i64,
    },
    /// Apaga a conversa e as mensagens até `at_ms`. Mensagens posteriores a fazem reaparecer.
    ChatDeleted {
        chat: String,
        at_ms: i64,
    },
    /// Limpa as mensagens até `at_ms`; a conversa continua.
    ChatCleared {
        chat: String,
        at_ms: i64,
    },
    /// Nome salvo na agenda do celular.
    ContactName {
        jid: String,
        full_name: Option<String>,
        first_name: Option<String>,
        at_ms: i64,
    },
    /// Nome que a própria pessoa definiu no WhatsApp.
    PushName {
        jid: String,
        name: String,
        at_ms: i64,
    },
    /// Retrato dos dados de um grupo (Fase 8); o de `fetched_ms` maior vence e substitui os participantes.
    Group(crate::group::GroupInfo),
    /// Algo mudou no grupo (aviso do servidor): o retrato guardado ficou velho e é buscado de novo.
    GroupStale {
        chat: String,
        at_ms: i64,
    },
    /// Recibo de um participante para uma mensagem desta conta num grupo (C13). O maior vence.
    GroupReceipt {
        chat: String,
        id: String,
        participant: String,
        status: MessageStatus,
    },
    /// Retrato de um canal seguido (H01); o de `fetched_ms` maior vence.
    Channel(crate::channel::ChannelInfo),
    /// Deixou de seguir o canal (H02) em `at_ms`: o retrato some se for mais antigo.
    ChannelLeft {
        chat: String,
        at_ms: i64,
    },
    /// Publicação de canal: número no servidor e contagem de reações (H04).
    ChannelPost {
        chat: String,
        id: String,
        server_id: u64,
        /// (emoji, quantidade), na ordem do servidor.
        reactions: Vec<(String, u64)>,
        /// Quando a contagem foi lida do servidor; a mais recente vence.
        at_ms: i64,
    },
    /// Registro de chamada no histórico (J08); o de `at_ms` maior vence.
    Call(crate::call::CallRecord),
    /// Status visto (aqui ou em outro aparelho desta conta) (I03).
    StatusViewed {
        id: String,
    },
    /// Status de uma pessoa silenciados ou não (I08). O mais recente vence.
    StatusMuted {
        jid: String,
        muted: bool,
        at_ms: i64,
    },
    /// Aparência de um status de texto: cor de fundo (0xAARRGGBB) e fonte.
    StatusStyle {
        id: String,
        background: u32,
        font: i32,
    },
    /// Pessoas citadas com @ na mensagem `id` (C10).
    Mentions {
        chat: String,
        id: String,
        mentions: Vec<Mention>,
    },
}

/// Evento (C18). Horários em ms. `creator` = quem criou ("me" para esta conta), como veio.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct EventRecord {
    pub chat: String,
    pub id: String,
    pub creator: String,
    pub name: String,
    pub description: Option<String>,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
    pub location: Option<String>,
    pub join_link: Option<String>,
    pub canceled: bool,
    pub secret: Vec<u8>,
    /// Quando esta versão do convite foi vista (edições: a mais recente vence).
    pub at_ms: i64,
}

/// Menção a todos do grupo ("@todos" na tela): no texto vai `@all`, e a mensagem leva `nonJidMentions = 1` no lugar
/// da lista de pessoas, como os apps oficiais. Guardada como uma [`Mention`] com este token e este jid.
pub const MENTION_ALL: &str = "all";

/// Menção: `token` é o que aparece no texto depois do "@" (número ou LID); `jid` é a pessoa (canônico).
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Mention {
    pub token: String,
    pub jid: String,
}

impl std::fmt::Debug for SyncFact {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let k = match self {
            Self::ChatSeen { .. } => "ChatSeen",
            Self::UnreadHint { .. } => "UnreadHint",
            Self::Message(m) => return write!(f, "Message({m:?})"),
            Self::Status { status, .. } => return write!(f, "Status({status:?})"),
            Self::SendFailed { failed, .. } => return write!(f, "SendFailed({failed})"),
            Self::Media { media, .. } => return write!(f, "Media({:?})", media.kind),
            Self::AvatarChanged { .. } => "AvatarChanged",
            Self::Forwarded { .. } => "Forwarded",
            Self::Reaction { .. } => "Reaction",
            Self::Edited { .. } => "Edited",
            Self::Revoked { .. } => "Revoked",
            Self::DeletedForMe { .. } => "DeletedForMe",
            Self::Starred { starred, .. } => return write!(f, "Starred({starred})"),
            Self::Pinned { .. } => "Pinned",
            Self::Archived { .. } => "Archived",
            Self::Muted { .. } => "Muted",
            Self::MarkedRead { .. } => "MarkedRead",
            Self::ChatDeleted { .. } => "ChatDeleted",
            Self::ChatCleared { .. } => "ChatCleared",
            Self::ContactName { .. } => "ContactName",
            Self::PushName { .. } => "PushName",
            Self::Group(g) => return write!(f, "Group({g:?})"),
            Self::GroupStale { .. } => "GroupStale",
            Self::StatusViewed { .. } => "StatusViewed",
            Self::Channel(c) => return write!(f, "Channel({:?})", c.role),
            Self::Call(c) => return write!(f, "Call({c:?})"),
            Self::ChannelLeft { .. } => "ChannelLeft",
            Self::ChannelPost { .. } => "ChannelPost",
            Self::StatusMuted { muted, .. } => return write!(f, "StatusMuted({muted})"),
            Self::StatusStyle { .. } => "StatusStyle",
            Self::GroupReceipt { status, .. } => return write!(f, "GroupReceipt({status:?})"),
            Self::Mentions { mentions, .. } => return write!(f, "Mentions({})", mentions.len()),
            // O segredo e o texto da enquete nunca vão para log.
            Self::Poll { options, .. } => return write!(f, "Poll({} opções)", options.len()),
            Self::ChatTimer { secs, .. } => return write!(f, "ChatTimer({secs})"),
            Self::ViewOnce { .. } => "ViewOnce",
            Self::Gif { .. } => "Gif",
            Self::RoundVideo { .. } => "RoundVideo",
            Self::AlbumItem { .. } => "AlbumItem",
            Self::ChatLocked { locked, .. } => return write!(f, "ChatLocked({locked})"),
            Self::MemberLabel { .. } => "MemberLabel",
            // Nome, lugar e segredo do evento nunca vão para log.
            Self::Event(e) => return write!(f, "Event(cancelado: {})", e.canceled),
            Self::EventResponse { response, .. } => return write!(f, "EventResponse({response})"),
            Self::ListEdit { deleted, .. } => return write!(f, "ListEdit(apagada: {deleted})"),
            // Atalho e texto da resposta rápida nunca vão para log.
            Self::QuickReply { deleted, .. } => return write!(f, "QuickReply(apagada: {deleted})"),
            Self::ListMember { member, .. } => return write!(f, "ListMember({member})"),
            Self::Favorites { chats, .. } => return write!(f, "Favorites({})", chats.len()),
            Self::RevokedByAdmin { .. } => "RevokedByAdmin",
            Self::GroupParent { .. } => "GroupParent",
            Self::CommunityName { .. } => "CommunityName",
            Self::LidMapped { .. } => "LidMapped",
            // Nomes, números e coordenadas nunca vão para log.
            Self::Card { card, .. } => match card {
                crate::card::Card::Contacts { contacts } => {
                    return write!(f, "Card(contatos: {})", contacts.len());
                }
                crate::card::Card::Location(_) => "Card(localização)",
                crate::card::Card::Link(_) => "Card(link)",
                crate::card::Card::Choices(c) => {
                    return write!(f, "Card(opções: {})", c.options.len());
                }
            },
            Self::MessagePin { until_ms, .. } => return write!(f, "MessagePin({})", *until_ms > 0),
            Self::Expiring { secs, .. } => return write!(f, "Expiring({secs})"),
            Self::PollVote { options, .. } => return write!(f, "PollVote({})", options.len()),
        };
        f.write_str(k)
    }
}

impl SyncFact {
    /// Visita cada identificador de pessoa ou conversa do fato (conversa, autor, contato, participantes, citados nas
    /// linhas de sistema), podendo trocá-lo: é assim que o LID vira número. Ficam de fora o criador da enquete (é a
    /// identidade que entra na cifra dos votos) e o próprio [`SyncFact::LidMapped`].
    pub fn for_each_jid_mut(&mut self, mut f: impl FnMut(&mut String)) {
        match self {
            Self::Message(m) => {
                f(&mut m.chat);
                if let Some(s) = m.sender.as_mut() {
                    f(s);
                }
                if m.kind == MessageKind::System
                    && let Some(mut ev) = m
                        .text
                        .as_deref()
                        .and_then(crate::group::SystemEvent::decode)
                {
                    let mut changed = false;
                    for j in ev.jids_mut() {
                        let before = j.clone();
                        f(j);
                        changed |= *j != before;
                    }
                    if changed {
                        m.text = Some(ev.encode());
                    }
                }
            }
            Self::ChatSeen { chat, .. }
            | Self::UnreadHint { chat, .. }
            | Self::Status { chat, .. }
            | Self::SendFailed { chat, .. }
            | Self::Pinned { chat, .. }
            | Self::Archived { chat, .. }
            | Self::Muted { chat, .. }
            | Self::MarkedRead { chat, .. }
            | Self::ChatDeleted { chat, .. }
            | Self::ChatCleared { chat, .. }
            | Self::Edited { chat, .. }
            | Self::Media { chat, .. }
            | Self::Forwarded { chat, .. }
            | Self::Revoked { chat, .. }
            | Self::DeletedForMe { chat, .. }
            | Self::Starred { chat, .. }
            | Self::GroupStale { chat, .. }
            | Self::Poll { chat, .. }
            | Self::ViewOnce { chat, .. }
            | Self::Gif { chat, .. }
            | Self::RoundVideo { chat, .. }
            | Self::AlbumItem { chat, .. }
            | Self::ListMember { chat, .. }
            | Self::ChatLocked { chat, .. }
            | Self::MessagePin { chat, .. }
            | Self::Card { chat, .. }
            | Self::ChatTimer { chat, .. }
            | Self::Expiring { chat, .. } => f(chat),
            Self::ContactName { jid, .. }
            | Self::PushName { jid, .. }
            | Self::AvatarChanged { jid }
            | Self::StatusMuted { jid, .. } => f(jid),
            Self::Reaction { chat, reactor, .. } => {
                f(chat);
                f(reactor);
            }
            Self::PollVote { chat, voter, .. } => {
                f(chat);
                f(voter);
            }
            Self::Event(e) => f(&mut e.chat),
            Self::EventResponse {
                chat, responder, ..
            } => {
                f(chat);
                f(responder);
            }
            Self::RevokedByAdmin { chat, admin, .. } => {
                f(chat);
                f(admin);
            }
            Self::MemberLabel { chat, member, .. } => {
                f(chat);
                f(member);
            }
            Self::GroupReceipt {
                chat, participant, ..
            } => {
                f(chat);
                f(participant);
            }
            Self::Mentions { chat, mentions, .. } => {
                f(chat);
                for m in mentions {
                    f(&mut m.jid);
                }
            }
            Self::Group(g) => {
                if let Some(cr) = g.creator.as_mut() {
                    f(cr);
                }
                for m in &mut g.members {
                    f(&mut m.jid);
                }
            }
            Self::Call(r) => f(&mut r.peer),
            Self::Favorites { chats, .. } => {
                for c in chats {
                    f(c);
                }
            }
            Self::StatusViewed { .. }
            | Self::StatusStyle { .. }
            | Self::Channel(_)
            | Self::ChannelLeft { .. }
            | Self::ChannelPost { .. }
            | Self::GroupParent { .. }
            | Self::CommunityName { .. }
            | Self::ListEdit { .. }
            | Self::QuickReply { .. }
            | Self::LidMapped { .. } => {}
        }
    }
}

/// Ações sobre uma mensagem (C06–C09, C12), enviadas ao WhatsApp e aplicadas localmente.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MessageAction {
    /// Reagir; `emoji` vazio remove a reação.
    React {
        emoji: String,
    },
    /// Editar o texto (só mensagens próprias, até 15 minutos depois do envio).
    Edit {
        text: String,
    },
    /// Apagar para todos (só mensagens próprias, até 2 dias depois do envio).
    Revoke,
    /// Apagar só deste aparelho e dos outros desta conta.
    DeleteForMe,
    Star {
        starred: bool,
    },
    /// Fixar na conversa por `secs` segundos (24 h, 7 dias ou 30 dias); 0 desafixa (C11).
    Pin {
        secs: u32,
    },
}

/// Prazos aceitos para fixar uma mensagem (C11): 24 horas, 7 dias e 30 dias.
pub const PIN_DURATIONS: [u32; 3] = [86_400, 604_800, 2_592_000];

/// Ações que o usuário pede sobre uma conversa (enviadas ao WhatsApp e aplicadas localmente).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ChatAction {
    Pin {
        pinned: bool,
    },
    Archive {
        archived: bool,
    },
    /// `until_ms = None`: silenciar para sempre; `Some(0)`: reativar o som.
    Mute {
        // Milissegundos Unix cabem com folga no inteiro exato de um `number` do JavaScript.
        #[cfg_attr(feature = "specta", specta(type = Option<f64>))]
        until_ms: Option<i64>,
    },
    MarkRead {
        read: bool,
    },
    Delete,
    Clear,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kind_from_server_and_roundtrip() {
        assert_eq!(ChatKind::from_server("g.us"), ChatKind::Group);
        assert_eq!(ChatKind::from_server("lid"), ChatKind::Direct);
        assert_eq!(ChatKind::from_server("newsletter"), ChatKind::Newsletter);
        for k in [
            ChatKind::Direct,
            ChatKind::Group,
            ChatKind::Newsletter,
            ChatKind::Broadcast,
            ChatKind::Other,
        ] {
            assert_eq!(ChatKind::parse(k.as_str()), k);
        }
        for k in [
            MessageKind::Text,
            MessageKind::VoiceNote,
            MessageKind::Poll,
            MessageKind::Pending,
            MessageKind::Other,
        ] {
            assert_eq!(MessageKind::parse(k.as_str()), k);
        }
    }

    #[test]
    fn debug_hides_personal_data() {
        let m = MessageRecord {
            quoted: None,
            chat: "5511999990000@s.whatsapp.net".into(),
            id: "ABC".into(),
            sender: None,
            from_me: false,
            ts_ms: 1,
            kind: MessageKind::Text,
            text: Some("segredo".into()),
        };
        let s = format!("{:?}", SyncFact::Message(m));
        assert!(!s.contains("5511") && !s.contains("segredo"), "{s}");
    }
}
