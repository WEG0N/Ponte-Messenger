//! Canais (Fase 8b, H01–H06): retrato de um canal seguido. As publicações são mensagens comuns na conversa do canal
//! (`…@newsletter`), com o número da publicação no servidor guardado à parte (reações usam esse número).

/// Papel desta conta no canal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ChannelRole {
    Owner,
    Admin,
    Follower,
    /// Vendo sem seguir (pela prévia de um link).
    Guest,
}

impl ChannelRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Admin => "admin",
            Self::Follower => "follower",
            Self::Guest => "guest",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "owner" => Self::Owner,
            "admin" => Self::Admin,
            "follower" => Self::Follower,
            _ => Self::Guest,
        }
    }
}

/// Retrato de um canal buscado no servidor em `fetched_ms` (o mais recente vence).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChannelInfo {
    pub jid: String,
    pub name: String,
    pub description: Option<String>,
    pub followers: u64,
    pub verified: bool,
    pub role: ChannelRole,
    pub muted: bool,
    /// Código do link `https://whatsapp.com/channel/CÓDIGO`.
    pub invite: Option<String>,
    pub fetched_ms: i64,
}

/// Link público do canal.
pub fn channel_link(code: &str) -> String {
    format!("https://whatsapp.com/channel/{code}")
}

/// Código do canal a partir do link ("https://whatsapp.com/channel/CÓDIGO") ou do próprio código.
pub fn channel_code(link: &str) -> Option<String> {
    let t = link.trim();
    let code = t
        .strip_prefix("https://")
        .or_else(|| t.strip_prefix("http://"))
        .unwrap_or(t);
    let code = code
        .strip_prefix("www.")
        .unwrap_or(code)
        .strip_prefix("whatsapp.com/channel/")
        .unwrap_or(code);
    let code = code.split(['?', '#', '/']).next().unwrap_or("");
    (code.len() >= 10 && code.len() <= 40 && code.chars().all(|c| c.is_ascii_alphanumeric()))
        .then(|| code.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_and_roles() {
        assert_eq!(
            channel_code("https://whatsapp.com/channel/0029VaAbCdEf123456?x").as_deref(),
            Some("0029VaAbCdEf123456")
        );
        assert_eq!(
            channel_code("0029VaAbCdEf123456").as_deref(),
            Some("0029VaAbCdEf123456")
        );
        assert!(channel_code("https://exemplo.com/channel/x").is_none());
        assert_eq!(channel_link("ABC"), "https://whatsapp.com/channel/ABC");
        for r in [
            ChannelRole::Owner,
            ChannelRole::Admin,
            ChannelRole::Follower,
            ChannelRole::Guest,
        ] {
            assert_eq!(ChannelRole::parse(r.as_str()), r);
        }
    }
}
