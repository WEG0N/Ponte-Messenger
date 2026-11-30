//! Grupos (Fase 8): dados do grupo, participantes, papéis e as regras de quem pode fazer o quê.
//!
//! As regras ficam aqui, sem IO, para o núcleo conferir antes de pedir ao WhatsApp (a interface só esconde o que
//! não é permitido; quem decide é o núcleo). O servidor confere de novo do lado dele.

use serde::{Deserialize, Serialize};

/// Tamanho máximo do nome do grupo (limite do WhatsApp).
pub const SUBJECT_MAX: usize = 100;
/// Tamanho máximo da descrição do grupo (limite do WhatsApp).
pub const DESCRIPTION_MAX: usize = 2048;
/// Participantes adicionados de uma vez (proteção da conta: evita adicionar em massa).
pub const ADD_MAX: usize = 20;

/// Papel no grupo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum GroupRole {
    Member,
    Admin,
    /// Quem criou o grupo: é administrador e não pode ser removido nem rebaixado.
    SuperAdmin,
}

impl GroupRole {
    pub fn is_admin(self) -> bool {
        matches!(self, Self::Admin | Self::SuperAdmin)
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Member => "member",
            Self::Admin => "admin",
            Self::SuperAdmin => "superadmin",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "admin" => Self::Admin,
            "superadmin" => Self::SuperAdmin,
            _ => Self::Member,
        }
    }
}

/// Participante: `jid` canônico (número, quando conhecido) e se é esta conta.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct GroupMember {
    pub jid: String,
    pub role: GroupRole,
    pub me: bool,
}

/// Retrato dos dados do grupo buscado no servidor em `fetched_ms`. O mais recente vence.
/// `Debug` não mostra nomes, descrição nem números.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct GroupInfo {
    pub jid: String,
    pub subject: Option<String>,
    pub description: Option<String>,
    /// Identificador da descrição atual (o servidor exige para trocar a descrição).
    pub description_id: Option<String>,
    pub creator: Option<String>,
    pub created_ms: Option<i64>,
    /// Só administradores editam os dados do grupo.
    pub locked: bool,
    /// Só administradores enviam mensagens.
    pub announce: bool,
    /// Novos participantes precisam da aprovação de um administrador.
    pub approval: bool,
    /// Qualquer participante pode adicionar outros (senão, só administradores).
    pub all_can_add: bool,
    pub members: Vec<GroupMember>,
    pub fetched_ms: i64,
}

impl GroupInfo {
    /// Papel desta conta; `None` se não participa (saiu ou foi removida).
    pub fn my_role(&self) -> Option<GroupRole> {
        self.members.iter().find(|m| m.me).map(|m| m.role)
    }
    pub fn i_am_admin(&self) -> bool {
        self.my_role().is_some_and(GroupRole::is_admin)
    }
    /// Esta conta pode enviar mensagens (participa e, se só admins enviam, é admin).
    pub fn can_send(&self) -> bool {
        self.my_role()
            .is_some_and(|r| !self.announce || r.is_admin())
    }
    /// Esta conta pode trocar nome, descrição e foto.
    pub fn can_edit_info(&self) -> bool {
        self.my_role().is_some_and(|r| !self.locked || r.is_admin())
    }
    /// Esta conta pode adicionar participantes.
    pub fn can_add(&self) -> bool {
        self.my_role()
            .is_some_and(|r| self.all_can_add || r.is_admin())
    }
    fn member(&self, jid: &str) -> Option<&GroupMember> {
        self.members.iter().find(|m| m.jid == jid)
    }
}

impl std::fmt::Debug for GroupMember {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "GroupMember({:?}, me={})", self.role, self.me)
    }
}

impl std::fmt::Debug for GroupInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GroupInfo")
            .field("members", &self.members.len())
            .field("locked", &self.locked)
            .field("announce", &self.announce)
            .field("approval", &self.approval)
            .field("fetched_ms", &self.fetched_ms)
            .finish_non_exhaustive()
    }
}

/// Ações sobre um grupo (F02–F05, F08).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GroupAction {
    SetSubject {
        subject: String,
    },
    /// `None` (ou texto vazio) apaga a descrição.
    SetDescription {
        description: Option<String>,
    },
    Add {
        members: Vec<String>,
    },
    Remove {
        member: String,
    },
    Promote {
        member: String,
    },
    Demote {
        member: String,
    },
    SetLocked {
        on: bool,
    },
    SetAnnounce {
        on: bool,
    },
    SetApproval {
        on: bool,
    },
    Leave,
    /// Aprovar ou recusar um pedido de entrada (F07). Só administradores.
    Approve {
        member: String,
    },
    Reject {
        member: String,
    },
}

/// Por que uma ação foi recusada antes de ir ao WhatsApp (mensagens para o usuário).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum GroupDenied {
    #[error("você não participa mais deste grupo")]
    NotMember,
    #[error("só administradores podem fazer isso")]
    NotAdmin,
    #[error("só administradores podem editar os dados deste grupo")]
    Locked,
    #[error("o nome do grupo não pode ficar vazio")]
    EmptySubject,
    #[error("texto longo demais (máximo de {0} caracteres)")]
    TooLong(usize),
    #[error("essa pessoa não participa do grupo")]
    NotParticipant,
    #[error("essa pessoa já participa do grupo")]
    AlreadyParticipant,
    #[error("escolha ao menos uma pessoa")]
    NobodyChosen,
    #[error("adicione no máximo {ADD_MAX} pessoas por vez")]
    TooMany,
    #[error("não é possível fazer isso com você mesmo aqui")]
    SelfTarget,
    #[error("quem criou o grupo não pode ser removido nem rebaixado")]
    Creator,
    #[error("essa pessoa já é administradora")]
    AlreadyAdmin,
    #[error("essa pessoa não é administradora")]
    NotAnAdmin,
}

/// Confere se esta conta pode fazer `action` no grupo descrito por `info` (as mesmas regras do WhatsApp).
pub fn check(info: &GroupInfo, action: &GroupAction) -> Result<(), GroupDenied> {
    let Some(role) = info.my_role() else {
        return Err(GroupDenied::NotMember);
    };
    let admin = || {
        if role.is_admin() {
            Ok(())
        } else {
            Err(GroupDenied::NotAdmin)
        }
    };
    // Alvo de remover/promover/rebaixar: participante, não esta conta.
    let target = |jid: &str| -> Result<&GroupMember, GroupDenied> {
        let m = info.member(jid).ok_or(GroupDenied::NotParticipant)?;
        if m.me {
            Err(GroupDenied::SelfTarget)
        } else {
            Ok(m)
        }
    };
    match action {
        GroupAction::Leave => Ok(()),
        GroupAction::SetSubject { subject } => {
            if !info.can_edit_info() {
                return Err(GroupDenied::Locked);
            }
            let s = subject.trim();
            if s.is_empty() {
                return Err(GroupDenied::EmptySubject);
            }
            if s.chars().count() > SUBJECT_MAX {
                return Err(GroupDenied::TooLong(SUBJECT_MAX));
            }
            Ok(())
        }
        GroupAction::SetDescription { description } => {
            if !info.can_edit_info() {
                return Err(GroupDenied::Locked);
            }
            if description
                .as_deref()
                .is_some_and(|d| d.chars().count() > DESCRIPTION_MAX)
            {
                return Err(GroupDenied::TooLong(DESCRIPTION_MAX));
            }
            Ok(())
        }
        GroupAction::Add { members } => {
            if !info.can_add() {
                return Err(GroupDenied::NotAdmin);
            }
            if members.is_empty() {
                return Err(GroupDenied::NobodyChosen);
            }
            if members.len() > ADD_MAX {
                return Err(GroupDenied::TooMany);
            }
            if members.iter().any(|j| info.member(j).is_some()) {
                return Err(GroupDenied::AlreadyParticipant);
            }
            Ok(())
        }
        GroupAction::Remove { member } => {
            admin()?;
            if target(member)?.role == GroupRole::SuperAdmin {
                return Err(GroupDenied::Creator);
            }
            Ok(())
        }
        GroupAction::Promote { member } => {
            admin()?;
            if target(member)?.role.is_admin() {
                return Err(GroupDenied::AlreadyAdmin);
            }
            Ok(())
        }
        GroupAction::Demote { member } => {
            admin()?;
            match target(member)?.role {
                GroupRole::SuperAdmin => Err(GroupDenied::Creator),
                GroupRole::Member => Err(GroupDenied::NotAnAdmin),
                GroupRole::Admin => Ok(()),
            }
        }
        GroupAction::Approve { member } | GroupAction::Reject { member } => {
            admin()?;
            if info.member(member).is_some() {
                return Err(GroupDenied::AlreadyParticipant);
            }
            Ok(())
        }
        GroupAction::SetLocked { .. }
        | GroupAction::SetAnnounce { .. }
        | GroupAction::SetApproval { .. } => admin(),
    }
}

/// Prazo das mensagens temporárias em palavras: "em 24 horas", "em 7 dias", "em 90 dias".
pub fn timer_label(secs: u32) -> String {
    match secs {
        0 => "nunca".into(),
        s if s % 86_400 == 0 && s >= 2 * 86_400 => format!("em {} dias", s / 86_400),
        s if s % 3_600 == 0 => format!("em {} horas", s / 3_600),
        s => format!("em {s} segundos"),
    }
}

/// O mesmo prazo em inglês: "after 24 hours".
fn timer_label_en(secs: u32) -> String {
    match secs {
        0 => "never".into(),
        s if s % 86_400 == 0 && s >= 2 * 86_400 => format!("after {} days", s / 86_400),
        s if s % 3_600 == 0 => format!("after {} hours", s / 3_600),
        s => format!("after {s} seconds"),
    }
}

/// Código de convite a partir do link ("https://chat.whatsapp.com/CÓDIGO") ou do próprio código. `None` se não
/// parecer um convite de grupo.
pub fn invite_code(link: &str) -> Option<String> {
    let t = link.trim();
    let code = t
        .strip_prefix("https://chat.whatsapp.com/")
        .or_else(|| t.strip_prefix("http://chat.whatsapp.com/"))
        .or_else(|| t.strip_prefix("chat.whatsapp.com/"))
        .unwrap_or(t);
    let code = code.split(['?', '#', '/']).next().unwrap_or("");
    (code.len() >= 10 && code.len() <= 40 && code.chars().all(|c| c.is_ascii_alphanumeric()))
        .then(|| code.to_owned())
}

/// Mudança no grupo mostrada como linha na conversa (C21, F10): "Ana adicionou Bia", "Você saiu".
///
/// Fica guardada como mensagem do tipo `System`, com os identificadores (não os nomes) codificados no texto; o
/// texto em português é montado na hora de mostrar, com os nomes atuais. `"me"` é esta conta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SystemOp {
    Create,
    Add,
    Remove,
    Leave,
    /// Entrou pelo link de convite.
    Join,
    Promote,
    Demote,
    Subject,
    Description,
    DescriptionRemoved,
    Icon,
    Locked,
    Unlocked,
    Announce,
    NotAnnounce,
    ApprovalOn,
    ApprovalOff,
    InviteReset,
    /// Mensagens temporárias (C15): `value` = segundos ("0" desligou). Também em conversas 1:1.
    Timer,
}

impl SystemOp {
    const ALL: [Self; 19] = [
        Self::Create,
        Self::Add,
        Self::Remove,
        Self::Leave,
        Self::Join,
        Self::Promote,
        Self::Demote,
        Self::Subject,
        Self::Description,
        Self::DescriptionRemoved,
        Self::Icon,
        Self::Locked,
        Self::Unlocked,
        Self::Announce,
        Self::NotAnnounce,
        Self::ApprovalOn,
        Self::ApprovalOff,
        Self::InviteReset,
        Self::Timer,
    ];
    fn code(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Add => "add",
            Self::Remove => "remove",
            Self::Leave => "leave",
            Self::Join => "join",
            Self::Promote => "promote",
            Self::Demote => "demote",
            Self::Subject => "subject",
            Self::Description => "description",
            Self::DescriptionRemoved => "description_removed",
            Self::Icon => "icon",
            Self::Locked => "locked",
            Self::Unlocked => "unlocked",
            Self::Announce => "announce",
            Self::NotAnnounce => "not_announce",
            Self::ApprovalOn => "approval_on",
            Self::ApprovalOff => "approval_off",
            Self::InviteReset => "invite_reset",
            Self::Timer => "timer",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct SystemEvent {
    pub op: SystemOp,
    /// Quem fez a mudança (`None` quando o servidor não informa).
    pub actor: Option<String>,
    /// Pessoas afetadas (adicionadas, removidas, promovidas…).
    pub targets: Vec<String>,
    /// Nome novo do grupo, quando for o caso.
    pub value: Option<String>,
}

impl std::fmt::Debug for SystemEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "SystemEvent({:?}, {} alvos)",
            self.op,
            self.targets.len()
        )
    }
}

const SYS_PREFIX: &str = "ponte-sys:1";
const SEP: char = '\u{1f}';

impl SystemEvent {
    /// Esta conta.
    pub const ME: &'static str = "me";

    pub fn encode(&self) -> String {
        let clean = |s: &str| s.replace([SEP, ','], " ");
        let targets: Vec<String> = self.targets.iter().map(|t| clean(t)).collect();
        format!(
            "{SYS_PREFIX}{SEP}{}{SEP}{}{SEP}{}{SEP}{}",
            self.op.code(),
            self.actor.as_deref().map(clean).unwrap_or_default(),
            targets.join(","),
            self.value
                .as_deref()
                .map(|v| v.replace(SEP, " "))
                .unwrap_or_default()
        )
    }

    pub fn decode(s: &str) -> Option<Self> {
        let mut it = s.splitn(5, SEP);
        if it.next()? != SYS_PREFIX {
            return None;
        }
        let code = it.next()?;
        let op = SystemOp::ALL.into_iter().find(|o| o.code() == code)?;
        let actor = it.next().filter(|a| !a.is_empty()).map(str::to_owned);
        let targets = it
            .next()
            .unwrap_or("")
            .split(',')
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
            .collect();
        let value = it.next().filter(|v| !v.is_empty()).map(str::to_owned);
        Some(Self {
            op,
            actor,
            targets,
            value,
        })
    }

    /// Todos os identificadores citados (autor e alvos).
    pub fn jids_mut(&mut self) -> impl Iterator<Item = &mut String> {
        self.actor.iter_mut().chain(self.targets.iter_mut())
    }

    /// Texto no idioma da interface. `name` devolve o nome de cada identificador (nunca é chamado com
    /// [`Self::ME`]).
    pub fn render(&self, name: impl Fn(&str) -> String) -> String {
        self.render_in(crate::lang::english(), name)
    }

    /// Texto em inglês (`en`) ou em português.
    pub fn render_in(&self, en: bool, name: impl Fn(&str) -> String) -> String {
        if en {
            return self.render_en(name);
        }
        let who = |j: &str, start: bool| -> String {
            if j == Self::ME {
                if start {
                    "Você".into()
                } else {
                    "você".into()
                }
            } else {
                name(j)
            }
        };
        let list = |ts: &[String]| -> String {
            let names: Vec<String> = ts.iter().map(|t| who(t, false)).collect();
            match names.as_slice() {
                [] => "alguém".into(),
                [one] => one.clone(),
                [init @ .., last] => format!("{} e {last}", init.join(", ")),
            }
        };
        let actor = self.actor.as_deref().map(|a| who(a, true));
        let by = |verb: &str, rest: &str| match &actor {
            Some(a) => format!("{a} {verb}{rest}"),
            None => {
                let mut s = format!("{verb}{rest}");
                if let Some(c) = s.get_mut(0..1) {
                    c.make_ascii_uppercase();
                }
                s
            }
        };
        let targets = list(&self.targets);
        let first_target = self.targets.first().map(|t| who(t, true));
        let single_self = self.targets.len() == 1
            && self.actor.as_deref() == self.targets.first().map(String::as_str);
        let value = self.value.as_deref().unwrap_or("");
        match self.op {
            SystemOp::Create => by("criou o grupo", &format!(" “{value}”")),
            SystemOp::Add if single_self || self.actor.is_none() => {
                format!("{} entrou", first_target.unwrap_or_else(|| "Alguém".into()))
            }
            SystemOp::Add => by("adicionou ", &targets),
            SystemOp::Leave => format!(
                "{} saiu",
                actor.or(first_target).unwrap_or_else(|| "Alguém".into())
            ),
            SystemOp::Remove if single_self => format!("{} saiu", actor.unwrap_or_default()),
            SystemOp::Remove => by("removeu ", &targets),
            SystemOp::Join => format!(
                "{} entrou usando o link de convite",
                actor.or(first_target).unwrap_or_else(|| "Alguém".into())
            ),
            SystemOp::Promote => {
                let t = targets;
                if self.targets.len() == 1 && self.targets[0] == Self::ME {
                    "Agora você é admin do grupo".into()
                } else {
                    format!(
                        "{t} agora {} admin do grupo",
                        if self.targets.len() > 1 { "são" } else { "é" }
                    )
                }
            }
            SystemOp::Demote => {
                if self.targets.len() == 1 && self.targets[0] == Self::ME {
                    "Você não é mais admin do grupo".into()
                } else {
                    format!(
                        "{targets} não {} mais admin do grupo",
                        if self.targets.len() > 1 { "são" } else { "é" }
                    )
                }
            }
            SystemOp::Subject => by("mudou o nome do grupo para", &format!(" “{value}”")),
            SystemOp::Description => by("mudou a descrição do grupo", ""),
            SystemOp::DescriptionRemoved => by("apagou a descrição do grupo", ""),
            SystemOp::Icon => by("mudou a imagem do grupo", ""),
            SystemOp::Locked => by(
                "mudou as configurações para que só admins possam editar os dados do grupo",
                "",
            ),
            SystemOp::Unlocked => by(
                "mudou as configurações para que todos os participantes possam editar os dados do grupo",
                "",
            ),
            SystemOp::Announce => by(
                "mudou as configurações para que só admins possam enviar mensagens",
                "",
            ),
            SystemOp::NotAnnounce => by(
                "mudou as configurações para que todos os participantes possam enviar mensagens",
                "",
            ),
            SystemOp::ApprovalOn => by("ativou a aprovação de novos participantes", ""),
            SystemOp::ApprovalOff => by("desativou a aprovação de novos participantes", ""),
            SystemOp::InviteReset => by("redefiniu o link de convite do grupo", ""),
            SystemOp::Timer => match value.parse::<u32>().unwrap_or(0) {
                0 => by("desativou as mensagens temporárias", ""),
                s => by(
                    "ativou as mensagens temporárias:",
                    &format!(" as novas mensagens somem {}", timer_label(s)),
                ),
            },
        }
    }

    fn render_en(&self, name: impl Fn(&str) -> String) -> String {
        let who = |j: &str, start: bool| -> String {
            if j == Self::ME {
                if start { "You" } else { "you" }.into()
            } else {
                name(j)
            }
        };
        let names: Vec<String> = self.targets.iter().map(|t| who(t, false)).collect();
        let targets = match names.as_slice() {
            [] => "someone".to_owned(),
            [one] => one.clone(),
            [init @ .., last] => format!("{} and {last}", init.join(", ")),
        };
        let actor = self.actor.as_deref().map(|a| who(a, true));
        let by = |rest: &str| match &actor {
            Some(a) => format!("{a} {rest}"),
            None => {
                let mut s = rest.to_owned();
                if let Some(c) = s.get_mut(0..1) {
                    c.make_ascii_uppercase();
                }
                s
            }
        };
        let first_target = self.targets.first().map(|t| who(t, true));
        let single_self = self.targets.len() == 1
            && self.actor.as_deref() == self.targets.first().map(String::as_str);
        let only_me = self.targets.len() == 1 && self.targets[0] == Self::ME;
        let many = self.targets.len() > 1;
        let value = self.value.as_deref().unwrap_or("");
        let someone = || "Someone".to_owned();
        match self.op {
            SystemOp::Create => by(&format!("created the group “{value}”")),
            SystemOp::Add if single_self || self.actor.is_none() => {
                format!("{} joined", first_target.unwrap_or_else(someone))
            }
            SystemOp::Add => by(&format!("added {targets}")),
            SystemOp::Leave => format!("{} left", actor.or(first_target).unwrap_or_else(someone)),
            SystemOp::Remove if single_self => format!("{} left", actor.unwrap_or_default()),
            SystemOp::Remove => by(&format!("removed {targets}")),
            SystemOp::Join => format!(
                "{} joined using the group invite link",
                actor.or(first_target).unwrap_or_else(someone)
            ),
            SystemOp::Promote if only_me => "You're now an admin".into(),
            SystemOp::Promote if many => format!("{targets} are now admins"),
            SystemOp::Promote => format!("{targets} is now an admin"),
            SystemOp::Demote if only_me => "You're no longer an admin".into(),
            SystemOp::Demote if many => format!("{targets} are no longer admins"),
            SystemOp::Demote => format!("{targets} is no longer an admin"),
            SystemOp::Subject => by(&format!("changed the group name to “{value}”")),
            SystemOp::Description => by("changed the group description"),
            SystemOp::DescriptionRemoved => by("deleted the group description"),
            SystemOp::Icon => by("changed the group icon"),
            SystemOp::Locked => by("changed the settings so only admins can edit the group info"),
            SystemOp::Unlocked => {
                by("changed the settings so all participants can edit the group info")
            }
            SystemOp::Announce => by("changed the settings so only admins can send messages"),
            SystemOp::NotAnnounce => {
                by("changed the settings so all participants can send messages")
            }
            SystemOp::ApprovalOn => by("turned on admin approval for new participants"),
            SystemOp::ApprovalOff => by("turned off admin approval for new participants"),
            SystemOp::InviteReset => by("reset the group invite link"),
            SystemOp::Timer => match value.parse::<u32>().unwrap_or(0) {
                0 => by("turned off disappearing messages"),
                s => by(&format!(
                    "turned on disappearing messages: new messages will disappear {}",
                    timer_label_en(s)
                )),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(my: Option<GroupRole>) -> GroupInfo {
        let mut members = vec![
            GroupMember {
                jid: "1@s.whatsapp.net".into(),
                role: GroupRole::SuperAdmin,
                me: false,
            },
            GroupMember {
                jid: "2@s.whatsapp.net".into(),
                role: GroupRole::Admin,
                me: false,
            },
            GroupMember {
                jid: "3@s.whatsapp.net".into(),
                role: GroupRole::Member,
                me: false,
            },
        ];
        if let Some(role) = my {
            members.push(GroupMember {
                jid: "9@s.whatsapp.net".into(),
                role,
                me: true,
            });
        }
        GroupInfo {
            jid: "1-2@g.us".into(),
            subject: Some("Teste".into()),
            description: None,
            description_id: None,
            creator: Some("1@s.whatsapp.net".into()),
            created_ms: None,
            locked: false,
            announce: false,
            approval: false,
            all_can_add: false,
            members,
            fetched_ms: 1,
        }
    }

    fn m(s: &str) -> String {
        format!("{s}@s.whatsapp.net")
    }

    #[test]
    fn member_permissions() {
        let g = info(Some(GroupRole::Member));
        assert!(g.can_send() && g.can_edit_info() && !g.can_add() && !g.i_am_admin());
        let ok = |a: GroupAction| check(&g, &a);
        assert_eq!(ok(GroupAction::Leave), Ok(()));
        assert_eq!(
            ok(GroupAction::SetSubject {
                subject: "Novo".into()
            }),
            Ok(())
        );
        assert_eq!(
            ok(GroupAction::Remove { member: m("3") }),
            Err(GroupDenied::NotAdmin)
        );
        assert_eq!(
            ok(GroupAction::Add {
                members: vec![m("4")]
            }),
            Err(GroupDenied::NotAdmin)
        );
        assert_eq!(
            ok(GroupAction::SetAnnounce { on: true }),
            Err(GroupDenied::NotAdmin)
        );
    }

    #[test]
    fn locked_and_announce() {
        let mut g = info(Some(GroupRole::Member));
        g.locked = true;
        g.announce = true;
        assert!(!g.can_send());
        assert_eq!(
            check(
                &g,
                &GroupAction::SetSubject {
                    subject: "x".into()
                }
            ),
            Err(GroupDenied::Locked)
        );
        let mut a = info(Some(GroupRole::Admin));
        a.locked = true;
        a.announce = true;
        assert!(a.can_send() && a.can_edit_info());
        g.all_can_add = true;
        assert!(g.can_add());
    }

    #[test]
    fn admin_rules() {
        let g = info(Some(GroupRole::Admin));
        let ok = |a: GroupAction| check(&g, &a);
        assert_eq!(ok(GroupAction::Promote { member: m("3") }), Ok(()));
        assert_eq!(
            ok(GroupAction::Promote { member: m("2") }),
            Err(GroupDenied::AlreadyAdmin)
        );
        assert_eq!(ok(GroupAction::Demote { member: m("2") }), Ok(()));
        assert_eq!(
            ok(GroupAction::Demote { member: m("3") }),
            Err(GroupDenied::NotAnAdmin)
        );
        assert_eq!(
            ok(GroupAction::Demote { member: m("1") }),
            Err(GroupDenied::Creator)
        );
        assert_eq!(
            ok(GroupAction::Remove { member: m("1") }),
            Err(GroupDenied::Creator)
        );
        assert_eq!(ok(GroupAction::Remove { member: m("3") }), Ok(()));
        assert_eq!(
            ok(GroupAction::Remove { member: m("9") }),
            Err(GroupDenied::SelfTarget)
        );
        assert_eq!(
            ok(GroupAction::Remove { member: m("7") }),
            Err(GroupDenied::NotParticipant)
        );
        assert_eq!(
            ok(GroupAction::Add {
                members: vec![m("3")]
            }),
            Err(GroupDenied::AlreadyParticipant)
        );
        assert_eq!(
            ok(GroupAction::Add { members: vec![] }),
            Err(GroupDenied::NobodyChosen)
        );
        let many = (100..100 + ADD_MAX as u32 + 1)
            .map(|i| m(&i.to_string()))
            .collect();
        assert_eq!(
            ok(GroupAction::Add { members: many }),
            Err(GroupDenied::TooMany)
        );
        assert_eq!(ok(GroupAction::SetApproval { on: true }), Ok(()));
    }

    #[test]
    fn text_limits_and_non_member() {
        let g = info(Some(GroupRole::Admin));
        assert_eq!(
            check(
                &g,
                &GroupAction::SetSubject {
                    subject: "   ".into()
                }
            ),
            Err(GroupDenied::EmptySubject)
        );
        assert_eq!(
            check(
                &g,
                &GroupAction::SetSubject {
                    subject: "é".repeat(SUBJECT_MAX + 1)
                }
            ),
            Err(GroupDenied::TooLong(SUBJECT_MAX))
        );
        assert_eq!(
            check(
                &g,
                &GroupAction::SetSubject {
                    subject: "é".repeat(SUBJECT_MAX)
                }
            ),
            Ok(())
        );
        assert_eq!(
            check(
                &g,
                &GroupAction::SetDescription {
                    description: Some("a".repeat(DESCRIPTION_MAX + 1))
                }
            ),
            Err(GroupDenied::TooLong(DESCRIPTION_MAX))
        );
        let out = info(None);
        assert!(!out.can_send());
        assert_eq!(
            check(&out, &GroupAction::Leave),
            Err(GroupDenied::NotMember)
        );
    }

    #[test]
    fn requests_and_invite_codes() {
        let g = info(Some(GroupRole::Admin));
        assert_eq!(check(&g, &GroupAction::Approve { member: m("7") }), Ok(()));
        assert_eq!(
            check(&g, &GroupAction::Reject { member: m("3") }),
            Err(GroupDenied::AlreadyParticipant)
        );
        assert_eq!(
            check(
                &info(Some(GroupRole::Member)),
                &GroupAction::Approve { member: m("7") }
            ),
            Err(GroupDenied::NotAdmin)
        );
        assert_eq!(
            invite_code(" https://chat.whatsapp.com/AbCdEf1234567890?x=1 ").as_deref(),
            Some("AbCdEf1234567890")
        );
        assert_eq!(
            invite_code("AbCdEf1234567890").as_deref(),
            Some("AbCdEf1234567890")
        );
        assert!(invite_code("https://exemplo.com/abc").is_none());
        assert!(invite_code("curto").is_none());
    }

    #[test]
    fn system_event_roundtrip_and_text() {
        let name = |j: &str| match j {
            "a" => "Ana".to_owned(),
            "b" => "Bia".to_owned(),
            other => format!("+{other}"),
        };
        let ev = |op, actor: Option<&str>, targets: &[&str], value: Option<&str>| SystemEvent {
            op,
            actor: actor.map(str::to_owned),
            targets: targets.iter().map(|t| (*t).to_owned()).collect(),
            value: value.map(str::to_owned),
        };
        let cases = [
            (
                ev(SystemOp::Add, Some("a"), &["b"], None),
                "Ana adicionou Bia",
            ),
            (
                ev(SystemOp::Add, Some("me"), &["a", "b", "c"], None),
                "Você adicionou Ana, Bia e +c",
            ),
            (
                ev(SystemOp::Add, Some("a"), &["me"], None),
                "Ana adicionou você",
            ),
            (ev(SystemOp::Add, Some("b"), &["b"], None), "Bia entrou"),
            (ev(SystemOp::Remove, Some("a"), &["a"], None), "Ana saiu"),
            (ev(SystemOp::Leave, Some("me"), &[], None), "Você saiu"),
            (
                ev(SystemOp::Remove, Some("a"), &["me"], None),
                "Ana removeu você",
            ),
            (
                ev(SystemOp::Join, Some("b"), &[], None),
                "Bia entrou usando o link de convite",
            ),
            (
                ev(SystemOp::Promote, Some("a"), &["me"], None),
                "Agora você é admin do grupo",
            ),
            (
                ev(SystemOp::Demote, Some("a"), &["b"], None),
                "Bia não é mais admin do grupo",
            ),
            (
                ev(SystemOp::Subject, Some("a"), &[], Some("Família")),
                "Ana mudou o nome do grupo para “Família”",
            ),
            (
                ev(SystemOp::Announce, None, &[], None),
                "Mudou as configurações para que só admins possam enviar mensagens",
            ),
        ];
        for (e, want) in cases {
            let back = SystemEvent::decode(&e.encode()).expect("decodifica");
            assert_eq!(back, e);
            assert_eq!(back.render_in(false, name), want);
        }
        assert!(SystemEvent::decode("texto comum").is_none());
        assert!(SystemEvent::decode("ponte-sys:1\u{1f}desconhecido\u{1f}\u{1f}\u{1f}").is_none());
        // Separadores no nome do grupo não quebram a codificação.
        let tricky = ev(SystemOp::Subject, Some("a"), &[], Some("a\u{1f}b"));
        assert_eq!(
            SystemEvent::decode(&tricky.encode())
                .unwrap()
                .value
                .as_deref(),
            Some("a b")
        );
    }

    #[test]
    fn system_event_text_in_english() {
        let name = |j: &str| match j {
            "a" => "Ana".to_owned(),
            "b" => "Bia".to_owned(),
            other => format!("+{other}"),
        };
        let ev = |op, actor: Option<&str>, targets: &[&str], value: Option<&str>| SystemEvent {
            op,
            actor: actor.map(str::to_owned),
            targets: targets.iter().map(|t| (*t).to_owned()).collect(),
            value: value.map(str::to_owned),
        };
        let cases = [
            (ev(SystemOp::Add, Some("a"), &["b"], None), "Ana added Bia"),
            (
                ev(SystemOp::Add, Some("me"), &["a", "b", "c"], None),
                "You added Ana, Bia and +c",
            ),
            (ev(SystemOp::Add, Some("b"), &["b"], None), "Bia joined"),
            (ev(SystemOp::Leave, Some("me"), &[], None), "You left"),
            (
                ev(SystemOp::Remove, Some("a"), &["me"], None),
                "Ana removed you",
            ),
            (
                ev(SystemOp::Promote, None, &["me"], None),
                "You're now an admin",
            ),
            (
                ev(SystemOp::Promote, None, &["a", "b"], None),
                "Ana and Bia are now admins",
            ),
            (
                ev(SystemOp::Demote, None, &["b"], None),
                "Bia is no longer an admin",
            ),
            (
                ev(SystemOp::Subject, Some("a"), &[], Some("Família")),
                "Ana changed the group name to “Família”",
            ),
            (
                ev(SystemOp::Announce, None, &[], None),
                "Changed the settings so only admins can send messages",
            ),
            (
                ev(SystemOp::Timer, Some("a"), &[], Some("604800")),
                "Ana turned on disappearing messages: new messages will disappear after 7 days",
            ),
            (
                ev(SystemOp::Timer, Some("me"), &[], Some("0")),
                "You turned off disappearing messages",
            ),
        ];
        for (e, want) in cases {
            assert_eq!(e.render_in(true, name), want);
        }
    }
}
