//! Status (Fase 9, I01–I09): quem recebe um status publicado aqui, segundo a privacidade sincronizada do celular.
//!
//! A biblioteca não calcula os destinatários: só informa a privacidade (meus contatos, meus contatos exceto, só com).
//! Se a privacidade é desconhecida ou usa um modo que o Ponte ainda não interpreta (amigos próximos, listas), não se
//! publica: nunca se supõe "todos os contatos".

/// Um status vale 24 horas.
pub const STATUS_TTL_MS: i64 = 24 * 60 * 60 * 1000;
/// Tamanho máximo do texto de um status (limite do app oficial).
pub const STATUS_TEXT_MAX: usize = 700;

/// Privacidade do status, como o celular a sincroniza.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StatusAudience {
    /// Meus contatos.
    Contacts,
    /// Meus contatos, exceto estes.
    Except(Vec<String>),
    /// Só estes.
    Only(Vec<String>),
    /// Modo que o Ponte ainda não interpreta (amigos próximos, listas personalizadas).
    Unsupported,
}

impl StatusAudience {
    /// Texto para a interface.
    pub fn label(&self) -> String {
        match self {
            Self::Contacts => "Meus contatos".into(),
            Self::Except(v) => format!("Meus contatos, exceto {}", plural(v.len())),
            Self::Only(v) => format!("Só com {}", plural(v.len())),
            Self::Unsupported => "Configuração do celular que o Ponte ainda não usa".into(),
        }
    }
}

fn plural(n: usize) -> String {
    if n == 1 {
        "1 pessoa".into()
    } else {
        format!("{n} pessoas")
    }
}

/// Destinatários de um status novo. `contacts`: contatos da agenda que têm WhatsApp (sem esta conta).
pub fn recipients(
    audience: Option<&StatusAudience>,
    contacts: &[String],
) -> Result<Vec<String>, &'static str> {
    let mut out: Vec<String> = match audience {
        None => {
            return Err(
                "a privacidade do status ainda não veio do celular; abra a aba Status no celular e tente de novo",
            );
        }
        Some(StatusAudience::Unsupported) => {
            return Err(
                "a privacidade do status usa amigos próximos ou uma lista; publique pelo celular",
            );
        }
        Some(StatusAudience::Contacts) => contacts.to_vec(),
        Some(StatusAudience::Except(no)) => contacts
            .iter()
            .filter(|c| !no.contains(c))
            .cloned()
            .collect(),
        Some(StatusAudience::Only(yes)) => yes.clone(),
    };
    out.sort();
    out.dedup();
    if out.is_empty() {
        return Err("ninguém receberia este status com a privacidade atual");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn recipients_follow_privacy() {
        let contacts = v(&["a", "b", "c"]);
        assert!(recipients(None, &contacts).is_err(), "nunca supõe todos");
        assert!(recipients(Some(&StatusAudience::Unsupported), &contacts).is_err());
        assert_eq!(
            recipients(Some(&StatusAudience::Contacts), &contacts).unwrap(),
            v(&["a", "b", "c"])
        );
        assert_eq!(
            recipients(Some(&StatusAudience::Except(v(&["b"]))), &contacts).unwrap(),
            v(&["a", "c"])
        );
        assert_eq!(
            recipients(Some(&StatusAudience::Only(v(&["z", "a", "z"]))), &contacts).unwrap(),
            v(&["a", "z"])
        );
        assert!(recipients(Some(&StatusAudience::Contacts), &[]).is_err());
        assert_eq!(
            StatusAudience::Except(v(&["b"])).label(),
            "Meus contatos, exceto 1 pessoa"
        );
    }
}
