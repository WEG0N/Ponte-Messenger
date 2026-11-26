//! Privacidade da conta (K01–K08, J14): quem vê o quê, sem rede. Os valores vêm do servidor e voltam para ele; aqui
//! ficam só os nomes, as combinações permitidas e os temporizadores aceitos.

use serde::{Deserialize, Serialize};

/// O que se controla.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum PrivacyKey {
    /// Visto por último (K01).
    LastSeen,
    /// Online (K01): todos ou igual ao visto por último.
    Online,
    /// Foto do perfil (K02).
    Photo,
    /// Recado (K03).
    About,
    /// Confirmação de leitura (K04).
    ReadReceipts,
    /// Quem pode me adicionar a grupos (K05).
    GroupAdd,
    /// Quem pode me ligar (J14: silenciar desconhecidos = só conhecidos).
    Calls,
}

impl PrivacyKey {
    pub const ALL: [PrivacyKey; 7] = [
        PrivacyKey::LastSeen,
        PrivacyKey::Online,
        PrivacyKey::Photo,
        PrivacyKey::About,
        PrivacyKey::ReadReceipts,
        PrivacyKey::GroupAdd,
        PrivacyKey::Calls,
    ];

    /// As escolhas que se pode fazer aqui. "Meus contatos, exceto…" é mostrado quando vem do celular, mas a lista
    /// de exceções é editada no celular.
    pub fn choices(self) -> &'static [PrivacyChoice] {
        use PrivacyChoice as C;
        match self {
            Self::LastSeen | Self::Photo | Self::About | Self::GroupAdd => {
                &[C::Everyone, C::Contacts, C::Nobody]
            }
            Self::Online => &[C::Everyone, C::MatchLastSeen],
            Self::ReadReceipts => &[C::Everyone, C::Nobody],
            Self::Calls => &[C::Everyone, C::Known],
        }
    }

    /// A escolha vale para esta chave (inclusive as que só vêm do celular).
    pub fn accepts(self, c: PrivacyChoice) -> bool {
        self.choices().contains(&c)
            || (c == PrivacyChoice::ContactsExcept
                && matches!(
                    self,
                    Self::LastSeen | Self::Photo | Self::About | Self::GroupAdd
                ))
    }
}

/// Quem pode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum PrivacyChoice {
    Everyone,
    Contacts,
    /// Meus contatos, exceto alguns (a lista fica no celular).
    ContactsExcept,
    Nobody,
    /// Online: igual ao visto por último.
    MatchLastSeen,
    /// Chamadas: só quem está nos contatos ou já conversou (silencia desconhecidos).
    Known,
}

/// Temporizadores de mensagens temporárias aceitos (K07): desligado, 24 h, 7 dias e 90 dias.
pub const TIMERS: [u32; 4] = [0, 86_400, 604_800, 7_776_000];

/// O temporizador é um dos aceitos.
pub fn valid_timer(secs: u32) -> bool {
    TIMERS.contains(&secs)
}

/// Chaves das preferências da conta guardadas no banco local.
pub mod setting {
    /// Temporizador padrão de mensagens temporárias, em segundos.
    pub const DEFAULT_TIMER: &str = "default_timer";
    /// Prévias de link desativadas ("1") ou não ("0").
    pub const LINK_PREVIEWS_OFF: &str = "link_previews_off";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_match_what_the_server_accepts() {
        use PrivacyChoice as C;
        for k in PrivacyKey::ALL {
            assert!(!k.choices().is_empty());
            assert!(k.choices().iter().all(|c| k.accepts(*c)));
        }
        assert!(PrivacyKey::LastSeen.accepts(C::ContactsExcept));
        assert!(
            !PrivacyKey::LastSeen.choices().contains(&C::ContactsExcept),
            "não editável aqui"
        );
        assert!(!PrivacyKey::Online.accepts(C::Nobody));
        assert!(!PrivacyKey::ReadReceipts.accepts(C::Contacts));
        assert!(PrivacyKey::Calls.accepts(C::Known));
        assert!(!PrivacyKey::Calls.accepts(C::ContactsExcept));
    }

    #[test]
    fn timers() {
        assert!(valid_timer(0) && valid_timer(86_400) && valid_timer(7_776_000));
        assert!(!valid_timer(1) && !valid_timer(3600));
    }
}
