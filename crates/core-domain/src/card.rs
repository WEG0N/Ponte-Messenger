//! Cartões dentro da mensagem (Fase 14b): contato compartilhado (vCard, C24) e localização (C25).
//!
//! A localização guarda as coordenadas em milionésimos de grau (inteiros), para os fatos continuarem comparáveis e
//! sem perda na ida e volta.

use serde::{Deserialize, Serialize};

/// Telefone de um contato compartilhado; `wa` é o JID quando o número tem WhatsApp (o `waid` do vCard).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct CardPhone {
    pub number: String,
    pub wa: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ContactCard {
    pub name: String,
    pub phones: Vec<CardPhone>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LocationCard {
    /// Latitude em milionésimos de grau.
    pub lat_e6: i32,
    /// Longitude em milionésimos de grau.
    pub lng_e6: i32,
    pub name: Option<String>,
    pub address: Option<String>,
    /// Localização em tempo real (mostrada como a última posição recebida).
    pub live: bool,
}

/// Prévia de link (C19): título, descrição e miniatura que vêm com a mensagem.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct LinkCard {
    pub url: String,
    pub title: String,
    pub description: Option<String>,
    /// Miniatura em data URL (JPEG), se veio e é pequena.
    pub thumb: Option<String>,
}

/// De que jeito a empresa mandou as opções (C26): cada um tem a sua resposta no protocolo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum ChoiceStyle {
    /// Botões de resposta.
    Buttons,
    /// Lista de opções (abre com o botão da lista).
    List,
    /// Modelo com respostas rápidas e botões de link.
    Template,
}

/// Uma opção de mensagem de empresa (C26).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChoiceOption {
    /// O id que volta para a empresa na resposta (pode vir vazio).
    pub id: String,
    pub text: String,
    /// Botão de link: o endereço, aberto no navegador (não responde nada).
    pub url: Option<String>,
}

/// Botões, lista ou respostas rápidas de uma mensagem de empresa (C26): tocar numa opção responde.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct ChoiceCard {
    pub style: ChoiceStyle,
    pub options: Vec<ChoiceOption>,
    /// Texto do botão que abre a lista ("Ver opções"), quando a empresa manda.
    pub button: Option<String>,
}

/// Máximo de opções guardadas de uma mensagem de empresa (listas vêm com até 10 seções de 10 itens).
pub const MAX_CHOICES: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Card {
    Contacts { contacts: Vec<ContactCard> },
    Location(LocationCard),
    Link(LinkCard),
    Choices(ChoiceCard),
}

/// Maior miniatura de prévia guardada (o WhatsApp manda umas poucas dezenas de KB).
pub const MAX_LINK_THUMB: usize = 48 * 1024;

/// Só endereços web de verdade viram prévia clicável.
pub fn web_url(s: &str) -> Option<String> {
    let t = s.trim();
    let ok = (t.starts_with("https://") || t.starts_with("http://"))
        && t.len() <= 2048
        && !t.chars().any(|c| c.is_whitespace() || c.is_control());
    ok.then(|| t.to_owned())
}

/// Máximo de contatos num cartão (o app oficial manda até 250; aqui basta um número que caiba numa bolha).
pub const MAX_CONTACTS: usize = 50;

/// Graus → milionésimos de grau, recusando valores fora do globo.
pub fn degrees_e6(lat: f64, lng: f64) -> Option<(i32, i32)> {
    let ok = lat.is_finite() && lng.is_finite() && lat.abs() <= 90.0 && lng.abs() <= 180.0;
    #[allow(clippy::cast_possible_truncation)]
    ok.then(|| ((lat * 1e6).round() as i32, (lng * 1e6).round() as i32))
}

/// Endereço do mapa (OpenStreetMap) para abrir no navegador.
pub fn map_url(l: &LocationCard) -> String {
    let (lat, lng) = (f64::from(l.lat_e6) / 1e6, f64::from(l.lng_e6) / 1e6);
    format!("https://www.openstreetmap.org/?mlat={lat:.6}&mlon={lng:.6}#map=16/{lat:.6}/{lng:.6}")
}

/// Lê um vCard (2.1, 3.0 ou 4.0) do jeito que o WhatsApp manda: o nome (`FN`, senão `N`) e os telefones (`TEL`, com
/// `waid=` quando o número tem WhatsApp). Linhas dobradas (continuação começando com espaço) são juntadas.
pub fn parse_vcard(vcard: &str, display_name: Option<&str>) -> ContactCard {
    let mut lines: Vec<String> = Vec::new();
    for raw in vcard.lines() {
        let l = raw.trim_end_matches('\r');
        if (l.starts_with(' ') || l.starts_with('\t')) && !lines.is_empty() {
            if let Some(last) = lines.last_mut() {
                last.push_str(l.trim_start());
            }
        } else {
            lines.push(l.to_owned());
        }
    }
    let mut fn_name = None;
    let mut n_name = None;
    let mut phones = Vec::new();
    for l in &lines {
        let Some((head, value)) = l.split_once(':') else {
            continue;
        };
        // "item1.TEL;type=CELL;waid=5511…" → propriedade "TEL", parâmetros depois do ";".
        let mut parts = head.split(';');
        let prop = parts
            .next()
            .unwrap_or("")
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_uppercase();
        let value = value.trim();
        match prop.as_str() {
            "FN" if !value.is_empty() => fn_name = Some(unescape(value)),
            "N" if !value.is_empty() => {
                let p: Vec<&str> = value.split(';').collect();
                let joined = [p.get(1), p.get(2), p.first()]
                    .into_iter()
                    .flatten()
                    .filter(|s| !s.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(" ");
                if !joined.is_empty() {
                    n_name = Some(unescape(&joined));
                }
            }
            "TEL" if !value.is_empty() => {
                let wa = parts
                    .filter_map(|p| p.split_once('='))
                    .find(|(k, _)| k.eq_ignore_ascii_case("waid"))
                    .map(|(_, v)| v.chars().filter(char::is_ascii_digit).collect::<String>())
                    .filter(|d| (8..=15).contains(&d.len()))
                    .map(|d| format!("{d}@s.whatsapp.net"));
                let number = value.trim_start_matches("tel:").to_owned();
                if phones.len() < 10 {
                    phones.push(CardPhone { number, wa });
                }
            }
            _ => {}
        }
    }
    let name = display_name
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(str::to_owned)
        .or(fn_name)
        .or(n_name)
        .unwrap_or_else(|| "Contato".to_owned());
    ContactCard {
        name: name.chars().take(100).collect(),
        phones,
    }
}

fn unescape(s: &str) -> String {
    s.replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\n", " ")
}

/// Monta o vCard 3.0 que o WhatsApp manda ao compartilhar um contato.
pub fn build_vcard(c: &ContactCard) -> String {
    let esc = |s: &str| {
        s.replace(['\r', '\n'], " ")
            .replace(';', "\\;")
            .replace(',', "\\,")
    };
    let mut out = format!(
        "BEGIN:VCARD\nVERSION:3.0\nN:;{};;;\nFN:{}\n",
        esc(&c.name),
        esc(&c.name)
    );
    for p in &c.phones {
        let num = esc(&p.number);
        match p.wa.as_deref().and_then(|w| w.split('@').next()) {
            Some(id) => out.push_str(&format!("TEL;type=CELL;waid={id}:{num}\n")),
            None => out.push_str(&format!("TEL;type=CELL:{num}\n")),
        }
    }
    out.push_str("END:VCARD");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_whatsapp_vcards() {
        let v = "BEGIN:VCARD\r\nVERSION:3.0\r\nN:Souza;Ana;;;\r\nFN:Ana Souza\r\nitem1.TEL;waid=5511900000001:+55 11 90000-0001\r\nitem1.X-ABLabel:Celular\r\nTEL;type=HOME:+55 11 3333-4444\r\nEND:VCARD";
        let c = parse_vcard(v, None);
        assert_eq!(c.name, "Ana Souza");
        assert_eq!(c.phones.len(), 2);
        assert_eq!(
            c.phones[0].wa.as_deref(),
            Some("5511900000001@s.whatsapp.net")
        );
        assert_eq!(c.phones[0].number, "+55 11 90000-0001");
        assert_eq!(c.phones[1].wa, None);
        // Sem FN: usa N; o nome exibido pela mensagem tem prioridade.
        assert_eq!(parse_vcard("N:Lima;Bia;;;", None).name, "Bia Lima");
        assert_eq!(parse_vcard(v, Some("Aninha")).name, "Aninha");
        assert_eq!(parse_vcard("", None).name, "Contato");
        // Linha dobrada.
        assert_eq!(
            parse_vcard("FN:Maria da\r\n  Silva", None).name,
            "Maria daSilva"
        );
    }

    #[test]
    fn vcard_round_trip() {
        let c = ContactCard {
            name: "Ana; Souza".into(),
            phones: vec![CardPhone {
                number: "+55 11 90000-0001".into(),
                wa: Some("5511900000001@s.whatsapp.net".into()),
            }],
        };
        let back = parse_vcard(&build_vcard(&c), None);
        assert_eq!(back, c);
    }

    #[test]
    fn coordinates() {
        assert_eq!(
            degrees_e6(-23.5505, -46.6333),
            Some((-23_550_500, -46_633_300))
        );
        assert_eq!(degrees_e6(91.0, 0.0), None);
        assert_eq!(degrees_e6(f64::NAN, 0.0), None);
        let l = LocationCard {
            lat_e6: -23_550_500,
            lng_e6: -46_633_300,
            name: None,
            address: None,
            live: false,
        };
        assert!(
            map_url(&l)
                .starts_with("https://www.openstreetmap.org/?mlat=-23.550500&mlon=-46.633300")
        );
    }
}
