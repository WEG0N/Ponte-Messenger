//! Camada anti-corrupção do Ponte sobre o motor do WhatsApp (ADR 0001).
//!
//! O restante do núcleo conversa só com [`WaEngine`] e com os tipos de `ponte-core-domain`.
//! Implementações: [`real::WhatsAppRustEngine`] (produção) e `ponte-wa-engine-sim` (testes, ADR 0009).

mod convert;
mod inbox;
pub use convert::STICKER_AUDIO_SUFFIX;
mod map;
pub mod protocol_db;
pub mod real;
pub mod security_code;
#[cfg(any(test, feature = "testing"))]
pub mod testing;

use async_trait::async_trait;
use ponte_core_domain::chat::{Activity, ChatAction, MediaRef, MessageAction, Quote, SyncFact};
use ponte_core_domain::group::{GroupAction, GroupInfo};
use ponte_core_domain::{ConnectionState, DomainEvent, PairingSecret};
use ponte_security::media_file::EncFile;
use tokio::sync::broadcast;

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("o motor já está em execução")]
    AlreadyRunning,
    #[error("o motor não está em execução")]
    NotRunning,
    #[error("falha no armazenamento do protocolo: {0}")]
    Storage(String),
    #[error("chave do banco de protocolo incorreta")]
    WrongKey,
    #[error("número de telefone inválido: use só dígitos, com DDI (ex.: 5511999990000)")]
    InvalidPhone,
    #[error("já existe uma conta vinculada")]
    AlreadyLinked,
    #[error("identificador de conversa inválido")]
    InvalidChat,
    #[error("falha ao gravar no banco local: {0}")]
    Sink(String),
    /// Sem conexão agora; tentar de novo depois não conta como tentativa.
    #[error("sem conexão com o WhatsApp")]
    Offline,
    /// O WhatsApp recusou de forma definitiva (repetir não adianta).
    #[error("o WhatsApp recusou: {0}")]
    Rejected(String),
    /// Sem permissão; em grupos, também quando esta conta não participa mais (ou o grupo não existe).
    #[error("o WhatsApp não permitiu (sem permissão ou fora do grupo)")]
    Forbidden,
    #[error("falha do motor: {0}")]
    Engine(String),
}

/// Contrato do motor do WhatsApp. Cresce fase a fase (mensagens na Fase 5, mídia na Fase 6, …); cada método
/// novo ganha teste de contrato em [`testing`] e implementação no motor real e no simulado.
#[async_trait]
pub trait WaEngine: Send + Sync + 'static {
    /// Inicia o motor sem bloquear: conecta e, se não houver conta vinculada, inicia a vinculação por QR.
    async fn start(&self) -> Result<(), EngineError>;
    /// Para o motor de forma ordenada (descarrega o que estiver pendente).
    async fn stop(&self) -> Result<(), EngineError>;
    /// Estado atual da conexão.
    fn state(&self) -> ConnectionState;
    /// Assina os eventos do motor. Assinantes lentos perdem eventos antigos (`Lagged`), nunca travam o motor.
    fn subscribe(&self) -> broadcast::Receiver<DomainEvent>;
    /// Vinculação por número (A02): pede o código de 8 caracteres que o usuário digita no celular.
    /// `phone` só com dígitos, com DDI. Só é válido durante a vinculação.
    async fn request_pair_code(&self, phone: &str) -> Result<PairingSecret, EngineError>;
    /// Desvincula este computador da conta (remove o dispositivo no servidor) e para o motor.
    /// Depois disso o motor emite `ConnectionChanged(LoggedOut)`; apagar os dados locais é tarefa de quem o usa.
    async fn logout(&self) -> Result<(), EngineError>;
    /// Ação sobre uma conversa (fixar, arquivar, silenciar, marcar como lida, apagar, limpar), enviada ao WhatsApp
    /// para sincronizar com o celular e aplicada no banco local pelo [`SyncSink`].
    async fn chat_action(&self, chat: &str, action: ChatAction) -> Result<(), EngineError>;
    /// Gera o id definitivo de uma mensagem nova. Ele é gravado antes do primeiro envio e reaproveitado em cada
    /// nova tentativa, então reenviar nunca duplica (o destinatário descarta ids repetidos).
    async fn new_message_id(&self) -> Result<String, EngineError>;
    /// Pede ao celular até `count` mensagens anteriores a `oldest` (C31). As mensagens chegam depois, pelo mesmo
    /// caminho do histórico; o celular precisa estar ligado e conectado.
    async fn request_older(
        &self,
        chat: &str,
        oldest: &MsgRef,
        count: u32,
    ) -> Result<(), EngineError>;
    /// Envia um texto com o id dado (C01). `Ok` significa que a mensagem saiu para o servidor; a confirmação
    /// chega depois como `SyncFact::Status` pelo [`SyncSink`]. Sem conexão: [`EngineError::Offline`].
    /// `quote`: a mensagem respondida (C03), quando for uma resposta.
    async fn send_text(
        &self,
        chat: &str,
        id: &str,
        text: &str,
        quote: Option<&Quote>,
    ) -> Result<(), EngineError>;
    /// Reagir, editar, apagar ou favoritar uma mensagem. Vai para o WhatsApp e, aceito, é aplicado no banco local.
    async fn message_action(
        &self,
        chat: &str,
        target: &MsgRef,
        action: &MessageAction,
    ) -> Result<(), EngineError>;
    /// Sobe ao servidor a mídia do arquivo cifrado `source` (cifragem do WhatsApp em fluxo, com um temporário em
    /// `scratch`; memória constante mesmo para arquivos de 2 GB). Devolve a descrição para mandar a mensagem.
    async fn upload_media(
        &self,
        kind: ponte_core_domain::chat::MessageKind,
        source: EncFile,
        scratch: &std::path::Path,
    ) -> Result<MediaRef, EngineError>;
    /// Envia a mensagem de mídia já no servidor, com o id dado (fila de saída, como o texto).
    /// Denuncia (E10) a mensagem `id` (de `ts_ms`, autor `sender` num grupo): só a mensagem, o contato ou o
    /// grupo, conforme `kind`.
    async fn report(
        &self,
        chat: &str,
        id: &str,
        ts_ms: i64,
        sender: Option<&str>,
        kind: ReportKind,
        group_subject: Option<&str>,
    ) -> Result<(), EngineError>;
    /// Mídia expirada no servidor (D16): pede ao aparelho de origem que envie de novo. Devolve o caminho novo, ou
    /// `None` se ela não existe mais.
    async fn recover_media(
        &self,
        chat: &str,
        id: &str,
        from_me: bool,
        sender: Option<&str>,
        media_key: &[u8],
    ) -> Result<Option<String>, EngineError>;
    /// Cria e envia um evento (C18); devolve o id da mensagem.
    async fn create_event(&self, chat: &str, draft: &EventDraft) -> Result<String, EngineError>;
    /// Responde a um evento (C18): "going", "maybe" ou "not_going".
    async fn respond_event(&self, chat: &str, id: &str, response: &str) -> Result<(), EngineError>;
    /// Salva ou renomeia um contato (E06), também na agenda do celular.
    async fn save_contact(&self, jid: &str, full_name: &str) -> Result<(), EngineError>;
    /// Cria ou renomeia uma lista de conversas (B08), sincronizada com o celular.
    async fn save_chat_list(&self, id: &str, name: &str) -> Result<(), EngineError>;
    /// Apaga a lista (B08); as conversas continuam.
    async fn delete_chat_list(&self, id: &str) -> Result<(), EngineError>;
    /// Põe ou tira a conversa da lista (B08).
    async fn set_chat_list_member(
        &self,
        list: &str,
        chat: &str,
        member: bool,
    ) -> Result<(), EngineError>;
    /// Tranca ou destranca a conversa (B10), sincronizado com o celular.
    async fn set_chat_locked(&self, chat: &str, locked: bool) -> Result<(), EngineError>;
    /// Conversas favoritas (B09): manda a lista inteira, na ordem, para o celular.
    async fn set_favorites(&self, chats: &[String]) -> Result<(), EngineError>;
    /// Abre um álbum (D02): manda a mensagem "pai" `id`, com quantas fotos e vídeos virão. As mídias seguem com
    /// o vínculo (`SyncSink::album_of`).
    async fn send_album(
        &self,
        chat: &str,
        id: &str,
        images: u32,
        videos: u32,
    ) -> Result<(), EngineError>;
    async fn send_media(
        &self,
        chat: &str,
        id: &str,
        media: &MediaRef,
        caption: Option<&str>,
        quote: Option<&Quote>,
    ) -> Result<(), EngineError>;
    /// Envia uma mensagem encaminhada (texto e/ou mídia já no servidor), com o rótulo "Encaminhada" (C05).
    async fn send_forward(
        &self,
        chat: &str,
        id: &str,
        text: Option<&str>,
        media: Option<&MediaRef>,
        score: u32,
    ) -> Result<(), EngineError>;
    /// Baixa a mídia direto para o arquivo cifrado `dest` (nunca fica aberta no disco) e o devolve.
    async fn download_media(&self, media: &MediaRef, dest: EncFile)
    -> Result<EncFile, EngineError>;
    /// Miniatura da foto de perfil (JPEG) de uma pessoa ou grupo; `None` se não tem ou não permite ver (E03).
    async fn profile_picture(&self, jid: &str) -> Result<Option<Vec<u8>>, EngineError>;
    /// Presença desta conta: "online" só com a janela em uso, como o WhatsApp Web.
    async fn set_presence(&self, available: bool) -> Result<(), EngineError>;
    /// O número tem WhatsApp? Devolve o JID da conversa (B13). `phone` só com dígitos, com DDI.
    async fn check_number(&self, phone: &str) -> Result<Option<String>, EngineError>;
    /// Confirma a leitura das mensagens recebidas (C13, B05). `sender` é o autor, em grupos.
    async fn mark_read(&self, chat: &str, messages: &[ReadMark]) -> Result<(), EngineError>;
    /// Avisa o autor que a mensagem de voz recebida foi ouvida (D07, recibo "reproduzida"). `sender` é o autor, em
    /// grupos. O padrão não faz nada (motor simulado).
    async fn mark_played(&self, chat: &str, messages: &[ReadMark]) -> Result<(), EngineError> {
        let _ = (chat, messages);
        Ok(())
    }
    /// Avisa que esta conta está digitando, gravando ou parou (C14).
    async fn set_activity(&self, chat: &str, activity: Activity) -> Result<(), EngineError>;
    /// Dados atuais do grupo, buscados no servidor (F09), com os participantes já com o número quando conhecido.
    /// Esta conta fora do grupo: [`EngineError::Forbidden`].
    async fn group_info(&self, jid: &str) -> Result<GroupInfo, EngineError>;
    /// Ação sobre o grupo (F02–F05, F08). Devolve as pessoas que o WhatsApp recusou (ex.: a privacidade dela
    /// não permite ser adicionada), com o código da recusa; as demais foram aceitas.
    async fn group_action(
        &self,
        jid: &str,
        action: &GroupAction,
    ) -> Result<Vec<MemberRefused>, EngineError>;
    /// Link de convite do grupo (F06); `reset = true` revoga o atual e gera outro. Só administradores.
    async fn group_invite_link(&self, jid: &str, reset: bool) -> Result<String, EngineError>;
    /// Cria um grupo com o nome e as pessoas dadas (F01). Devolve o retrato do grupo novo e quem o WhatsApp não
    /// deixou adicionar.
    async fn create_group(
        &self,
        subject: &str,
        members: &[String],
    ) -> Result<(GroupInfo, Vec<MemberRefused>), EngineError>;
    /// O grupo de um convite, sem entrar (F06). `code`: só o código (sem o endereço).
    async fn invite_preview(&self, code: &str) -> Result<InvitePreview, EngineError>;
    /// Entra no grupo pelo convite. Devolve o JID do grupo e se ficou aguardando aprovação de um admin (F07).
    async fn join_group(&self, code: &str) -> Result<(String, bool), EngineError>;
    /// Pedidos de entrada pendentes (F07): quem pediu e quando (ms). Só administradores.
    async fn group_requests(&self, jid: &str) -> Result<Vec<(String, Option<i64>)>, EngineError>;
    /// Privacidade do status sincronizada do celular (I06); `None` se ainda não veio.
    async fn status_audience(
        &self,
    ) -> Result<Option<ponte_core_domain::status::StatusAudience>, EngineError>;
    /// Muda a privacidade do status (I06), sincronizada com o celular.
    async fn set_status_audience(
        &self,
        audience: &ponte_core_domain::status::StatusAudience,
    ) -> Result<(), EngineError>;
    /// Publica um status (I05) com o id dado, para os destinatários dados (calculados pelo núcleo).
    async fn post_status(
        &self,
        id: &str,
        post: &StatusPost,
        recipients: &[String],
    ) -> Result<(), EngineError>;
    /// Apaga um status meu; `recipients` deve ser a mesma lista do envio.
    async fn revoke_status(&self, id: &str, recipients: &[String]) -> Result<(), EngineError>;
    /// Reage a um status de `poster` (I04); emoji vazio remove.
    async fn react_status(&self, poster: &str, id: &str, emoji: &str) -> Result<(), EngineError>;
    /// Silencia (ou não) os status de uma pessoa (I08), sincronizado com o celular.
    async fn mute_status(&self, jid: &str, muted: bool) -> Result<(), EngineError>;
    /// Canais seguidos (H01).
    async fn channels(&self) -> Result<Vec<ponte_core_domain::channel::ChannelInfo>, EngineError>;
    /// Publicações de um canal (H01), as `count` anteriores ao número `before` no servidor (ou as mais recentes):
    /// fatos `Message`, `ChannelPost` e, para as apagadas, `Revoked`.
    async fn channel_posts(
        &self,
        jid: &str,
        before: Option<u64>,
        count: u32,
    ) -> Result<Vec<SyncFact>, EngineError>;
    /// O canal de um link de convite, sem seguir (H02).
    async fn channel_preview(
        &self,
        code: &str,
    ) -> Result<ponte_core_domain::channel::ChannelInfo, EngineError>;
    /// Seguir (H02).
    async fn follow_channel(
        &self,
        jid: &str,
    ) -> Result<ponte_core_domain::channel::ChannelInfo, EngineError>;
    /// Deixar de seguir (H02).
    async fn unfollow_channel(&self, jid: &str) -> Result<(), EngineError>;
    /// Silenciar as atualizações do canal (H06).
    async fn mute_channel(&self, jid: &str, muted: bool) -> Result<(), EngineError>;
    /// Reagir a uma publicação pelo número dela no servidor (H04); emoji vazio remove.
    async fn react_channel(
        &self,
        jid: &str,
        server_id: u64,
        emoji: &str,
    ) -> Result<(), EngineError>;
    /// Código de segurança da conversa com `peer` (E07): 60 dígitos para comparar com o celular. `None` quando
    /// ainda não há sessão cifrada com a pessoa (nenhuma mensagem trocada) ou falta o número de um dos lados.
    async fn security_code(&self, _peer: &str) -> Result<Option<String>, EngineError> {
        Ok(None)
    }
    /// Canais do diretório (H03): os que casam com `query`, ou os recomendados quando a busca está vazia.
    async fn search_channels(
        &self,
        _query: &str,
    ) -> Result<Vec<ponte_core_domain::channel::ChannelInfo>, EngineError> {
        Ok(vec![])
    }
    /// Criar canal (H05): esta conta fica como dona.
    async fn create_channel(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<ponte_core_domain::channel::ChannelInfo, EngineError>;
    /// Mudar o nome e/ou a descrição do canal (H05, dono ou administrador).
    async fn edit_channel(
        &self,
        jid: &str,
        name: Option<&str>,
        description: Option<&str>,
    ) -> Result<ponte_core_domain::channel::ChannelInfo, EngineError>;
    /// Trocar a foto do canal (JPEG quadrado) ou, com `None`, tirar (H05).
    async fn set_channel_photo(
        &self,
        jid: &str,
        jpeg: Option<Vec<u8>>,
    ) -> Result<ponte_core_domain::channel::ChannelInfo, EngineError>;
    /// Apagar o canal (H05, só o dono). Some para todos os seguidores.
    async fn delete_channel(&self, jid: &str) -> Result<(), EngineError>;
    /// Publicar um texto no canal (H05, dono ou administrador). Canais não são cifrados de ponta a ponta.
    async fn post_channel_text(&self, jid: &str, text: &str) -> Result<(), EngineError>;
    /// Publicar uma enquete no canal (H05).
    async fn post_channel_poll(
        &self,
        jid: &str,
        question: &str,
        options: &[String],
        selectable: u32,
    ) -> Result<(), EngineError>;
    /// Comunidades de que esta conta participa (G01).
    async fn communities(&self) -> Result<Vec<CommunityInfo>, EngineError>;
    /// Grupos de uma comunidade (G01, G04): o de avisos primeiro.
    async fn community_groups(&self, jid: &str) -> Result<Vec<CommunityGroup>, EngineError>;
    /// Entrar num grupo da comunidade (G05). `Ok(true)`: aguardando aprovação de um admin.
    async fn join_community_group(&self, community: &str, group: &str)
    -> Result<bool, EngineError>;
    /// Criar comunidade (G02). Devolve o retrato da comunidade (o grupo "pai").
    async fn create_community(
        &self,
        name: &str,
        description: Option<&str>,
    ) -> Result<GroupInfo, EngineError>;
    /// Criar um grupo já dentro da comunidade (G03), só com esta conta. Devolve o retrato do grupo novo.
    async fn create_community_group(
        &self,
        community: &str,
        name: &str,
    ) -> Result<GroupInfo, EngineError>;
    /// Vincular um grupo meu à comunidade (G03).
    async fn link_community_group(&self, community: &str, group: &str) -> Result<(), EngineError>;
    /// Desvincular um grupo da comunidade (G03).
    async fn unlink_community_group(&self, community: &str, group: &str)
    -> Result<(), EngineError>;
    /// Desativar a comunidade (G06, só quem criou). Os grupos continuam, sem a comunidade.
    async fn deactivate_community(&self, jid: &str) -> Result<(), EngineError>;
    /// Ligar (J02, voz 1:1): começa a tocar do outro lado. Devolve o id da chamada; o andamento chega por
    /// `DomainEvent::CallState`.
    async fn place_call(&self, peer: &str, io: CallIo) -> Result<String, EngineError>;
    /// Chamada de voz em grupo (J04) para os participantes atuais do grupo. Devolve o id da chamada.
    async fn place_group_call(&self, group: &str, io: CallIo) -> Result<String, EngineError>;
    /// Atender uma chamada recebida (J01).
    async fn accept_call(&self, call_id: &str, io: CallIo) -> Result<(), EngineError>;
    /// Recusar uma chamada recebida (J01).
    async fn reject_call(&self, call_id: &str) -> Result<(), EngineError>;
    /// Desligar (ou cancelar a que está tocando).
    async fn end_call(&self, call_id: &str) -> Result<(), EngineError>;
    /// Mudo (J05): o outro lado é avisado.
    async fn mute_call(&self, call_id: &str, muted: bool) -> Result<(), EngineError>;
    /// Liga (com a câmera dada) ou desliga o vídeo durante a chamada (J03). Se o outro lado pediu vídeo, ligar
    /// aceita o pedido.
    async fn set_call_video(
        &self,
        call_id: &str,
        video: Option<VideoIo>,
    ) -> Result<(), EngineError>;
    /// O vídeo recebido quebrou (perda de pacotes): pede um quadro-chave ao outro lado.
    async fn request_peer_keyframe(&self, call_id: &str) -> Result<(), EngineError>;
    /// Reação numa chamada em grupo (J10); vazio tira a anterior.
    async fn call_reaction(&self, call_id: &str, emoji: &str) -> Result<(), EngineError>;
    /// Levantar ou abaixar a mão numa chamada em grupo (J10).
    async fn raise_hand(&self, call_id: &str, raised: bool) -> Result<(), EngineError>;
    /// Avisa que o vídeo enviado passou a ser a tela (ou voltou a ser a câmera) (J06). Os quadros são do app.
    async fn share_screen(&self, call_id: &str, on: bool) -> Result<(), EngineError>;
    /// Cria um link de chamada (J07). Devolve o endereço.
    async fn create_call_link(&self, video: bool) -> Result<String, EngineError>;
    /// Quem criou o link e se há sala de espera, sem entrar.
    async fn preview_call_link(&self, link: &str) -> Result<CallLinkInfo, EngineError>;
    /// Entra na chamada do link; espera a aprovação quando há sala de espera. Devolve o id da chamada.
    async fn join_call_link(&self, link: &str, io: CallIo) -> Result<String, EngineError>;
    /// Aprova (ou recusa) quem está na sala de espera.
    async fn answer_waiting(
        &self,
        call_id: &str,
        who: &str,
        admit: bool,
    ) -> Result<(), EngineError>;
    /// Liga ou desliga a sala de espera da chamada por link.
    async fn set_call_approval(&self, call_id: &str, on: bool) -> Result<(), EngineError>;
    /// Chama mais alguém para a chamada em grupo (J11); `ring_again`: toca de novo para quem já foi chamado e não
    /// entrou.
    async fn invite_to_call(
        &self,
        call_id: &str,
        who: &str,
        ring_again: bool,
    ) -> Result<(), EngineError>;
    /// Privacidade da conta como o servidor guarda (K01–K05, J14).
    async fn privacy(&self) -> Result<Vec<(PrivacyKey, PrivacyChoice)>, EngineError>;
    async fn set_privacy(&self, key: PrivacyKey, choice: PrivacyChoice) -> Result<(), EngineError>;
    /// Contatos bloqueados (K06), pelo número.
    async fn blocked(&self) -> Result<Vec<String>, EngineError>;
    async fn set_blocked(&self, jid: &str, blocked: bool) -> Result<(), EngineError>;
    /// Temporizador padrão das mensagens temporárias (K07), em segundos; 0 desliga.
    async fn set_default_timer(&self, secs: u32) -> Result<(), EngineError>;
    /// Desativar as prévias de link da conta (K08).
    async fn set_link_previews_off(&self, off: bool) -> Result<(), EngineError>;
    /// O número (JID) desta conta, sem ir ao servidor; `None` se ainda não vinculada (B12).
    async fn own_jid(&self) -> Option<String>;
    /// O número de cada LID que o motor já conhece, sem ir ao servidor (para juntar conversas da mesma pessoa).
    async fn lid_numbers(&self, _lids: Vec<String>) -> Vec<(String, String)> {
        Vec::new()
    }
    /// O perfil desta conta (L01) e quantos aparelhos estão conectados (L06).
    async fn own_profile(&self) -> Result<OwnProfile, EngineError>;
    /// Recado de um contato (E04), se a privacidade dele deixar ver.
    async fn contact_about(&self, jid: &str) -> Result<Option<String>, EngineError>;
    /// Conta por trás de um nome de usuário (E08); `None` se não existe. O número quando o servidor diz, senão o LID.
    async fn find_username(&self, _username: &str) -> Result<Option<String>, EngineError> {
        Err(EngineError::Rejected(
            "busca por usuário indisponível".into(),
        ))
    }
    /// Resposta tocando numa opção de mensagem de empresa (C26): botão, item de lista ou resposta rápida de um
    /// modelo. `id`: o id desta resposta; `quote`: a mensagem da empresa; `index`: a posição da opção.
    async fn send_choice(
        &self,
        _chat: &str,
        _id: &str,
        _quote: &Quote,
        _style: ponte_core_domain::card::ChoiceStyle,
        _option: &ponte_core_domain::card::ChoiceOption,
        _index: u32,
    ) -> Result<(), EngineError> {
        Err(EngineError::Rejected(
            "resposta a botões indisponível".into(),
        ))
    }
    /// Cria ou edita uma resposta rápida (C32, WhatsApp Business), sincronizada com o celular.
    async fn save_quick_reply(
        &self,
        _id: &str,
        _shortcut: &str,
        _message: &str,
        _keywords: Vec<String>,
        _count: i32,
    ) -> Result<(), EngineError> {
        Err(EngineError::Rejected(
            "respostas rápidas indisponíveis".into(),
        ))
    }
    /// Apaga a resposta rápida (C32).
    async fn delete_quick_reply(&self, _id: &str) -> Result<(), EngineError> {
        Err(EngineError::Rejected(
            "respostas rápidas indisponíveis".into(),
        ))
    }
    /// Minha etiqueta no grupo (F11); vazia tira.
    async fn set_member_label(&self, _group: &str, _label: &str) -> Result<(), EngineError> {
        Err(EngineError::Rejected("etiqueta indisponível".into()))
    }
    /// Perfil comercial (E09), se a pessoa usa o WhatsApp Business; `None` para conta comum.
    async fn business_profile(&self, _jid: &str) -> Result<Option<BusinessInfo>, EngineError> {
        Ok(None)
    }
    /// Cria uma enquete (C17) e a grava no banco local; devolve o id da mensagem. `selectable` = quantas opções cada
    /// pessoa pode marcar (1 = uma só; 0 = quantas quiser). Valide antes com [`validate_poll`].
    async fn create_poll(
        &self,
        chat: &str,
        question: &str,
        options: &[String],
        selectable: u32,
    ) -> Result<String, EngineError>;
    /// Compartilha contatos (C24) como vCard e grava a mensagem localmente; devolve o id.
    async fn send_contacts(
        &self,
        chat: &str,
        contacts: &[ponte_core_domain::card::ContactCard],
    ) -> Result<String, EngineError>;
    /// Envia uma localização fixa (0.1.14), com nome e endereço opcionais, e grava a mensagem localmente.
    async fn send_location(
        &self,
        chat: &str,
        location: &ponte_core_domain::card::LocationCard,
    ) -> Result<String, EngineError>;
    /// Liga ou desliga as mensagens temporárias da conversa (C15): `secs` é um de
    /// [`ponte_core_domain::privacy::TIMERS`] (0 desliga). Em grupos com dados travados, só admins.
    async fn set_chat_timer(&self, chat: &str, secs: u32) -> Result<(), EngineError>;
    /// Vota numa enquete (C17) com as opções dadas (lista vazia tira o voto) e grava o voto localmente.
    async fn vote_poll(
        &self,
        chat: &str,
        poll_id: &str,
        options: &[String],
    ) -> Result<(), EngineError>;
    /// Nome que os outros veem (até 25 caracteres).
    async fn set_profile_name(&self, name: &str) -> Result<(), EngineError>;
    /// Recado (até 139 caracteres); vazio apaga.
    async fn set_about(&self, text: &str) -> Result<(), EngineError>;
    /// Foto do perfil em JPEG (quadrada); `None` tira a foto.
    async fn set_profile_photo(&self, jpeg: Option<Vec<u8>>) -> Result<(), EngineError>;
    /// Foto do grupo em JPEG quadrado (640×640, como o perfil); `None` tira a foto. Precisa poder editar os dados.
    async fn set_group_photo(&self, group: &str, jpeg: Option<Vec<u8>>) -> Result<(), EngineError>;
}

/// O perfil desta conta.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnProfile {
    pub jid: String,
    pub name: String,
    pub about: Option<String>,
    /// Aparelhos conectados à conta, contando o celular (0 quando o servidor não informa).
    pub devices: u32,
}

/// Limites do perfil, os mesmos do app oficial.
pub const PROFILE_NAME_MAX: usize = 25;
pub const ABOUT_MAX: usize = 139;
/// Foto de perfil: até 1 MB.
pub const PROFILE_PHOTO_MAX: usize = 1024 * 1024;

/// Confere nome e recado antes de mandar (contagem em caracteres, não bytes).
pub fn check_profile_text(name: Option<&str>, about: Option<&str>) -> Result<(), EngineError> {
    if let Some(n) = name {
        let n = n.trim();
        if n.is_empty() || n.chars().count() > PROFILE_NAME_MAX {
            return Err(EngineError::Rejected(format!(
                "o nome precisa ter de 1 a {PROFILE_NAME_MAX} caracteres"
            )));
        }
    }
    if let Some(a) = about
        && a.chars().count() > ABOUT_MAX
    {
        return Err(EngineError::Rejected(format!(
            "o recado pode ter até {ABOUT_MAX} caracteres"
        )));
    }
    Ok(())
}

/// A foto é um JPEG de tamanho aceito.
pub fn check_profile_photo(jpeg: &[u8]) -> Result<(), EngineError> {
    if jpeg.len() < 4 || jpeg[..3] != [0xFF, 0xD8, 0xFF] || jpeg.len() > PROFILE_PHOTO_MAX {
        return Err(EngineError::Rejected(
            "a foto precisa ser um JPEG de até 1 MB".into(),
        ));
    }
    Ok(())
}

pub use ponte_core_domain::privacy::{PrivacyChoice, PrivacyKey};

/// Prévia de um link de chamada (J07).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallLinkInfo {
    pub url: String,
    pub video: bool,
    /// Quem criou, pelo número quando conhecido.
    pub creator: String,
    pub waiting_room: bool,
    pub is_admin: bool,
}

/// Unidade H.264 recebida; `from` é quem a mandou numa chamada em grupo (pelo número quando conhecido).
#[derive(Clone, Debug)]
pub struct VideoUnit {
    pub from: Option<String>,
    pub data: Vec<u8>,
    /// Quartos de volta (0 a 3, sentido anti-horário) para mostrar a imagem em pé: o celular manda o quadro
    /// como a câmera captou e diz à parte como ele está segurado.
    pub orientation: u8,
}

/// Vídeo de uma chamada: unidades H.264 Annex-B da câmera e para a tela; `keyframe_needed` vira verdadeiro quando
/// o outro lado precisa de um quadro-chave.
pub struct VideoIo {
    pub source: whatsapp_rust::async_channel::Receiver<Vec<u8>>,
    pub sink: whatsapp_rust::async_channel::Sender<VideoUnit>,
    pub keyframe_needed: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// Áudio de uma chamada: quadros de 60 ms (960 amostras PCM mono a 16 kHz) do microfone e para o alto-falante.
pub struct CallIo {
    pub mic: whatsapp_rust::async_channel::Receiver<Vec<i16>>,
    pub speaker: whatsapp_rust::async_channel::Sender<Vec<i16>>,
    /// Chamada de vídeo (J03).
    pub video: Option<VideoIo>,
}

/// Comunidade de que esta conta participa.
#[derive(Clone, PartialEq, Eq)]
pub struct CommunityInfo {
    pub jid: String,
    pub name: Option<String>,
    pub size: Option<u32>,
}

impl std::fmt::Debug for CommunityInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CommunityInfo({:?})", self.size)
    }
}

/// Grupo de uma comunidade.
#[derive(Clone, PartialEq, Eq)]
pub struct CommunityGroup {
    pub jid: String,
    pub name: String,
    pub members: Option<u32>,
    /// Grupo de avisos (só admins enviam).
    pub announcements: bool,
}

impl std::fmt::Debug for CommunityGroup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CommunityGroup(avisos={})", self.announcements)
    }
}

/// Conteúdo de um status a publicar.
#[derive(Clone, PartialEq, Eq)]
pub enum StatusPost {
    /// Texto sobre uma cor de fundo (0xAARRGGBB), com a fonte.
    Text {
        text: String,
        background: u32,
        font: i32,
    },
    /// Imagem ou vídeo já no servidor, com legenda opcional.
    Media {
        media: Box<MediaRef>,
        caption: Option<String>,
    },
}

impl std::fmt::Debug for StatusPost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text { .. } => f.write_str("StatusPost::Text"),
            Self::Media { media, .. } => write!(f, "StatusPost::Media({:?})", media.kind),
        }
    }
}

/// Grupo de um convite, antes de entrar.
#[derive(Clone, PartialEq, Eq)]
pub struct InvitePreview {
    pub jid: String,
    pub subject: Option<String>,
    pub description: Option<String>,
    pub size: u32,
    /// Entrar precisa da aprovação de um administrador.
    pub approval: bool,
}

impl std::fmt::Debug for InvitePreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "InvitePreview({} participantes)", self.size)
    }
}

/// Pessoa recusada pelo WhatsApp numa ação de grupo. `code`: código do servidor (403 = privacidade não permite
/// adicionar, 408 = saiu há pouco, 409 = já participa).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberRefused {
    pub jid: String,
    pub code: String,
}

/// Números citados com "@" no texto (C10), na ordem e sem repetir: "@" no começo ou depois de algo que não é
/// letra nem número, seguido de 8 a 15 dígitos.
pub fn mention_tokens(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<String> = vec![];
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '@' && (i == 0 || !chars[i - 1].is_alphanumeric()) {
            let digits: String = chars[i + 1..]
                .iter()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            let end = i + 1 + digits.len();
            let boundary = chars.get(end).is_none_or(|c| !c.is_alphanumeric());
            if (8..=15).contains(&digits.len()) && boundary && !out.contains(&digits) {
                out.push(digits.clone());
            }
            i = end.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

/// O texto menciona todos do grupo: `@all` com "@" no começo ou depois de algo que não é letra nem número, e sem
/// letra ou número logo depois (`@allan` e `email@all` não contam).
pub fn mentions_all(text: &str) -> bool {
    let token = format!("@{}", ponte_core_domain::chat::MENTION_ALL);
    text.match_indices(&token).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let after = text[i + token.len()..].chars().next();
        before.is_none_or(|c| !c.is_alphanumeric()) && after.is_none_or(|c| !c.is_alphanumeric())
    })
}

/// Link de convite completo a partir do código devolvido pelo servidor.
pub fn invite_url(code: &str) -> String {
    if code.starts_with("https://") {
        code.to_owned()
    } else {
        format!("https://chat.whatsapp.com/{code}")
    }
}

/// Mensagem sobre a qual se age: id, se é desta conta e o autor (em grupos).
#[derive(Clone, PartialEq, Eq)]
pub struct MsgRef {
    pub id: String,
    pub from_me: bool,
    pub sender: Option<String>,
    pub ts_ms: i64,
}

impl std::fmt::Debug for MsgRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MsgRef")
            .field("from_me", &self.from_me)
            .finish()
    }
}

/// Fato local de uma ação sobre mensagem já aceita pelo WhatsApp (a própria ação não volta como evento).
pub fn fact_for_message_action(
    chat: &str,
    target: &MsgRef,
    action: &MessageAction,
    at_ms: i64,
) -> SyncFact {
    let (chat, id) = (chat.to_owned(), target.id.clone());
    match action {
        MessageAction::React { emoji } => SyncFact::Reaction {
            chat,
            target_id: id,
            reactor: "me".into(),
            emoji: Some(emoji.clone()).filter(|e| !e.is_empty()),
            at_ms,
        },
        MessageAction::Edit { text } => SyncFact::Edited {
            chat,
            id,
            text: text.clone(),
            at_ms,
        },
        MessageAction::Revoke => SyncFact::Revoked { chat, id, at_ms },
        MessageAction::DeleteForMe => SyncFact::DeletedForMe { chat, id, at_ms },
        MessageAction::Star { starred } => SyncFact::Starred {
            chat,
            id,
            starred: *starred,
            at_ms,
        },
        MessageAction::Pin { secs } => SyncFact::MessagePin {
            chat,
            id,
            until_ms: if *secs == 0 {
                0
            } else {
                at_ms.saturating_add(i64::from(*secs) * 1000)
            },
            at_ms,
        },
    }
}

/// Mensagem recebida a confirmar como lida.
#[derive(Clone, PartialEq, Eq)]
pub struct ReadMark {
    pub id: String,
    pub sender: Option<String>,
}

impl std::fmt::Debug for ReadMark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReadMark(<oculto>)")
    }
}

/// Perfil comercial (E09).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BusinessInfo {
    pub description: Option<String>,
    pub categories: Vec<String>,
    pub address: Option<String>,
    pub email: Option<String>,
    pub websites: Vec<String>,
}

/// Evento a criar (C18). Horários em ms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventDraft {
    pub name: String,
    pub description: Option<String>,
    pub start_ms: i64,
    pub end_ms: Option<i64>,
    pub join_link: Option<String>,
}

/// De onde vem a denúncia (E10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportKind {
    /// Do menu da mensagem.
    Message,
    /// Dos dados do contato.
    Contact,
    /// Dos dados do grupo.
    Group,
}

/// Destino dos fatos de sincronização: grava no `app.db` (implementado pelo app sobre `ponte-sync`).
///
/// Chamado fora do runtime assíncrono (`spawn_blocking`). Para mensagens ao vivo, o motor só confirma o
/// recebimento ao servidor depois que `apply` retorna `Ok` — nenhuma mensagem se perde se o app cair.
pub trait SyncSink: Send + Sync + 'static {
    fn apply(&self, facts: Vec<SyncFact>) -> Result<(), String>;
    /// O que decifra os votos de uma enquete guardada (C17); `None` se não há enquete ou segredo.
    fn poll_secret(&self, _chat: &str, _id: &str) -> Option<PollSecret> {
        None
    }
    /// Quem criou o evento e o segredo das respostas (C18); `None` se não há evento ou segredo.
    fn event_secret(&self, _chat: &str, _id: &str) -> Option<(String, Vec<u8>)> {
        None
    }
    /// Prévia de link da mensagem a enviar (C19), gerada antes pelo app.
    fn link_card(&self, _chat: &str, _id: &str) -> Option<ponte_core_domain::card::LinkCard> {
        None
    }
    /// A mensagem a enviar é de visualização única (C16).
    fn view_once(&self, _chat: &str, _id: &str) -> bool {
        false
    }
    /// O vídeo a enviar é um GIF (D04).
    fn is_gif(&self, _chat: &str, _id: &str) -> bool {
        false
    }
    /// Álbum da mensagem a enviar (D02).
    fn album_of(&self, _chat: &str, _id: &str) -> Option<String> {
        None
    }
    /// Áudio (já no servidor) da figurinha com som a enviar (0.1.14).
    fn sticker_audio(&self, _chat: &str, _id: &str) -> Option<MediaRef> {
        None
    }
    /// Temporizador das mensagens temporárias da conversa (C15), para as mensagens enviadas saírem com o prazo.
    fn chat_timer(&self, _chat: &str) -> u32 {
        0
    }
    /// Guarda um bloco de histórico (comprimido) antes do recibo ao celular; `Ok` só depois de gravado.
    fn keep_history(&self, _key: &str, _data: &[u8]) -> Result<(), String> {
        Ok(())
    }
    /// O bloco guardado foi aplicado (ou é ilegível).
    fn drop_history(&self, _key: &str) {}
    /// Blocos guardados e ainda não aplicados (o app caiu antes), para aplicar ao conectar.
    fn kept_history(&self) -> Vec<(String, Vec<u8>)> {
        Vec::new()
    }
}

/// Dados de uma enquete para votar e decifrar votos. `Debug` não mostra o segredo.
#[derive(Clone)]
pub struct PollSecret {
    /// Quem criou ("me" para esta conta), como veio do WhatsApp.
    pub creator: String,
    pub options: Vec<String>,
    pub secret: Vec<u8>,
}

impl std::fmt::Debug for PollSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "PollSecret({} opções, <oculto>)", self.options.len())
    }
}

/// Máximo de opções numa enquete, como no WhatsApp.
pub const POLL_MAX_OPTIONS: usize = 12;

/// Valida uma enquete nova (C17): pergunta de 1 a 255 caracteres e de 2 a 12 opções distintas, de até 100
/// caracteres cada. Devolve as opções sem espaços nas pontas.
pub fn validate_poll(question: &str, options: &[String]) -> Result<Vec<String>, EngineError> {
    let q = question.trim();
    if q.is_empty() || q.chars().count() > 255 {
        return Err(EngineError::Rejected("pergunta da enquete inválida".into()));
    }
    let opts: Vec<String> = options
        .iter()
        .map(|o| o.trim().to_owned())
        .filter(|o| !o.is_empty())
        .collect();
    if opts.len() < 2 || opts.len() > POLL_MAX_OPTIONS {
        return Err(EngineError::Rejected(
            "a enquete precisa de 2 a 12 opções".into(),
        ));
    }
    if opts.iter().any(|o| o.chars().count() > 100) {
        return Err(EngineError::Rejected(
            "opção da enquete longa demais".into(),
        ));
    }
    let mut seen = std::collections::HashSet::new();
    if !opts.iter().all(|o| seen.insert(o.to_lowercase())) {
        return Err(EngineError::Rejected("opções da enquete repetidas".into()));
    }
    Ok(opts)
}

/// Fatos locais de contatos compartilhados por esta conta (C24): a mensagem (já enviada) e o cartão.
pub fn facts_for_contacts(
    chat: &str,
    id: &str,
    contacts: &[ponte_core_domain::card::ContactCard],
    at_ms: i64,
) -> Vec<SyncFact> {
    use ponte_core_domain::chat::{MessageKind, MessageRecord, MessageStatus};
    vec![
        SyncFact::Message(MessageRecord {
            chat: chat.to_owned(),
            id: id.to_owned(),
            sender: None,
            from_me: true,
            ts_ms: at_ms,
            kind: MessageKind::Contact,
            text: None,
            quoted: None,
        }),
        SyncFact::Status {
            chat: chat.to_owned(),
            id: id.to_owned(),
            status: MessageStatus::Sent,
        },
        SyncFact::Card {
            chat: chat.to_owned(),
            id: id.to_owned(),
            card: ponte_core_domain::card::Card::Contacts {
                contacts: contacts.to_vec(),
            },
        },
    ]
}

/// Fatos locais de uma localização enviada por mim.
pub fn facts_for_location(
    chat: &str,
    id: &str,
    location: &ponte_core_domain::card::LocationCard,
    at_ms: i64,
) -> Vec<SyncFact> {
    use ponte_core_domain::chat::{MessageKind, MessageRecord, MessageStatus};
    vec![
        SyncFact::Message(MessageRecord {
            chat: chat.to_owned(),
            id: id.to_owned(),
            sender: None,
            from_me: true,
            ts_ms: at_ms,
            kind: MessageKind::Location,
            text: None,
            quoted: None,
        }),
        SyncFact::Status {
            chat: chat.to_owned(),
            id: id.to_owned(),
            status: MessageStatus::Sent,
        },
        SyncFact::Card {
            chat: chat.to_owned(),
            id: id.to_owned(),
            card: ponte_core_domain::card::Card::Location(location.clone()),
        },
    ]
}

/// Confere a localização a enviar: coordenadas válidas, fixa (não em tempo real) e textos curtos.
pub fn check_location(location: &ponte_core_domain::card::LocationCard) -> Result<(), EngineError> {
    let ok = location.lat_e6.abs() <= 90_000_000
        && location.lng_e6.abs() <= 180_000_000
        && !location.live
        && [&location.name, &location.address]
            .iter()
            .all(|t| t.as_ref().is_none_or(|t| t.chars().count() <= 200));
    if ok {
        Ok(())
    } else {
        Err(EngineError::Rejected("localização inválida".into()))
    }
}

/// Confere os contatos a compartilhar: de 1 a 50, cada um com nome e ao menos um telefone.
pub fn check_contacts(
    contacts: &[ponte_core_domain::card::ContactCard],
) -> Result<(), EngineError> {
    if contacts.is_empty() || contacts.len() > ponte_core_domain::card::MAX_CONTACTS {
        return Err(EngineError::Rejected("escolha de 1 a 50 contatos".into()));
    }
    if contacts
        .iter()
        .any(|c| c.name.trim().is_empty() || c.phones.is_empty() || c.name.chars().count() > 100)
    {
        return Err(EngineError::Rejected("contato sem nome ou telefone".into()));
    }
    Ok(())
}

/// Fatos locais das mensagens temporárias ligadas ou desligadas por esta conta (C15): o temporizador e a linha
/// "Você ativou as mensagens temporárias".
pub fn facts_for_timer(chat: &str, id: &str, secs: u32, at_ms: i64) -> Vec<SyncFact> {
    convert::timer_line(chat, id, "me", secs, at_ms)
}

/// Fatos locais de uma enquete criada por esta conta: a mensagem (já enviada) e a enquete.
#[allow(clippy::too_many_arguments)]
pub fn facts_for_new_poll(
    chat: &str,
    id: &str,
    creator: &str,
    question: &str,
    options: &[String],
    selectable: u32,
    secret: Vec<u8>,
    at_ms: i64,
) -> Vec<SyncFact> {
    use ponte_core_domain::chat::{MessageKind, MessageRecord, MessageStatus};
    vec![
        SyncFact::Message(MessageRecord {
            chat: chat.to_owned(),
            id: id.to_owned(),
            sender: None,
            from_me: true,
            ts_ms: at_ms,
            kind: MessageKind::Poll,
            text: Some(question.trim().to_owned()),
            quoted: None,
        }),
        SyncFact::Status {
            chat: chat.to_owned(),
            id: id.to_owned(),
            status: MessageStatus::Sent,
        },
        SyncFact::Poll {
            chat: chat.to_owned(),
            id: id.to_owned(),
            creator: creator.to_owned(),
            question: question.trim().to_owned(),
            options: options.to_vec(),
            selectable,
            secret,
        },
    ]
}

/// Fatos locais correspondentes a uma ação do usuário, com carimbo `at_ms` (agora).
pub fn facts_for_action(chat: &str, action: ChatAction, at_ms: i64) -> Vec<SyncFact> {
    use ponte_core_domain::chat::Mute;
    let chat = chat.to_owned();
    vec![match action {
        ChatAction::Pin { pinned } => SyncFact::Pinned {
            chat,
            pinned,
            at_ms,
        },
        ChatAction::Archive { archived } => SyncFact::Archived {
            chat,
            archived,
            at_ms,
        },
        ChatAction::Mute { until_ms: None } => SyncFact::Muted {
            chat,
            mute: Mute::Forever,
            at_ms,
        },
        ChatAction::Mute { until_ms: Some(0) } => SyncFact::Muted {
            chat,
            mute: Mute::Off,
            at_ms,
        },
        ChatAction::Mute { until_ms: Some(t) } => SyncFact::Muted {
            chat,
            mute: Mute::Until(t),
            at_ms,
        },
        ChatAction::MarkRead { read } => SyncFact::MarkedRead { chat, read, at_ms },
        ChatAction::Delete => SyncFact::ChatDeleted { chat, at_ms },
        ChatAction::Clear => SyncFact::ChatCleared { chat, at_ms },
    }]
}

/// Milissegundos desde a época Unix, agora.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Normaliza e valida o número para vinculação por código: só dígitos, 10 a 15 (E.164 sem "+").
pub fn normalize_phone(raw: &str) -> Result<String, EngineError> {
    let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
    let only_allowed = raw
        .chars()
        .all(|c| c.is_ascii_digit() || " +-().".contains(c));
    if only_allowed && (10..=15).contains(&digits.len()) {
        Ok(digits)
    } else {
        Err(EngineError::InvalidPhone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mentions_in_text() {
        assert_eq!(
            mention_tokens("@5511900000001 oi @5511900000002, e @5511900000001 de novo"),
            ["5511900000001", "5511900000002"]
        );
        assert!(
            mention_tokens("email@5511900000001 @123 @1234567890123456 @55119000000a").is_empty()
        );
        assert_eq!(mention_tokens("(@5511900000003)"), ["5511900000003"]);
        assert!(mentions_all("@all reunião às 10"));
        assert!(mentions_all("oi, @all!"));
        assert!(!mentions_all("@allan chegou"));
        assert!(!mentions_all("email@all.com"));
        assert!(!mentions_all("sem menção"));
    }

    #[test]
    fn poll_validation() {
        let o = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            validate_poll(" Pizza? ", &o(&[" Sim ", "Não", "  "])).unwrap(),
            ["Sim", "Não"]
        );
        assert!(validate_poll("", &o(&["a", "b"])).is_err());
        assert!(validate_poll("q", &o(&["a"])).is_err());
        assert!(validate_poll("q", &o(&["a", "A"])).is_err());
        assert!(validate_poll("q", &o(&["a"; 13])).is_err());
        let many: Vec<String> = (0..13).map(|i| i.to_string()).collect();
        assert!(validate_poll("q", &many).is_err());
        assert!(validate_poll("q", &many[..12]).is_ok());
        assert!(validate_poll("q", &[String::from("x").repeat(101), "b".into()]).is_err());
        let p = PollSecret {
            creator: "me".into(),
            options: o(&["a"]),
            secret: vec![9; 32],
        };
        assert!(!format!("{p:?}").contains('9'));
    }

    #[test]
    fn phone_normalization() {
        assert_eq!(
            normalize_phone("+55 (11) 99999-0000").unwrap(),
            "5511999990000"
        );
        assert!(matches!(
            normalize_phone("123"),
            Err(EngineError::InvalidPhone)
        ));
        assert!(matches!(
            normalize_phone("55119999abc0000"),
            Err(EngineError::InvalidPhone)
        ));
        assert!(matches!(
            normalize_phone("1234567890123456"),
            Err(EngineError::InvalidPhone)
        ));
    }
}
