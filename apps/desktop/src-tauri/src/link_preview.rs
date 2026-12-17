//! Prévia de link ao enviar (Fase 14b, C19): busca a página e lê título e descrição (Open Graph, senão `<title>`).
//!
//! Cuidados, porque a busca sai deste computador:
//! - nada é buscado com "desativar prévias de link" (K08) ligado;
//! - só `http`/`https`, nunca endereços da rede local ou do próprio PC: o endereço é conferido e fixado antes de
//!   conectar (sem nova resolução no meio), e cada redirecionamento (até 3) é conferido de novo;
//! - 6 s no total, no máximo 512 KB lidos, só `text/html`, sem cookies e com um agente genérico.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use ponte_core_domain::card::LinkCard;
use tauri::State;

use crate::Core;
use crate::ipc::with_db;

const MAX_BODY: usize = 512 * 1024;
const TIMEOUT: Duration = Duration::from_secs(6);
const MAX_REDIRECTS: usize = 3;

/// Endereço que não pode ser buscado: o próprio PC, a rede local, endereços reservados.
pub fn forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            v.is_loopback()
                || v.is_private()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_broadcast()
                || v.is_multicast()
                || v.is_documentation()
                || o[0] == 0
                || (o[0] == 100 && (64..128).contains(&o[1])) // CGNAT
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || o[0] >= 240
        }
        IpAddr::V6(v) => {
            let s = v.segments();
            v.is_loopback()
                || v.is_unspecified()
                || v.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00 // única local
                || (s[0] & 0xffc0) == 0xfe80 // enlace local
                || v.to_ipv4_mapped().is_some_and(|m| forbidden_ip(IpAddr::V4(m)))
        }
    }
}

/// Lê a prévia do HTML: `og:title`/`twitter:title`/`<title>` e `og:description`/`description`.
pub fn parse_html(url: &str, html: &str) -> Option<LinkCard> {
    let head = match html.find("</head>").or_else(|| html.find("</HEAD>")) {
        Some(i) => &html[..i],
        None => &html[..html.len().min(MAX_BODY)],
    };
    let metas = meta_tags(head);
    let get = |keys: &[&str]| -> Option<String> {
        keys.iter().find_map(|k| {
            metas
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(k))
                .map(|(_, v)| clean(v))
                .filter(|v| !v.is_empty())
        })
    };
    let title = get(&["og:title", "twitter:title"]).or_else(|| title_tag(head))?;
    Some(LinkCard {
        url: url.to_owned(),
        title: title.chars().take(200).collect(),
        description: get(&["og:description", "twitter:description", "description"])
            .map(|d| d.chars().take(300).collect()),
        thumb: None,
    })
}

/// Pares (nome ou propriedade, conteúdo) das tags `<meta>`.
fn meta_tags(head: &str) -> Vec<(String, String)> {
    let lower = head.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = lower[from..].find("<meta") {
        let start = from + i;
        let Some(len) = lower[start..].find('>') else {
            break;
        };
        let tag = &head[start..start + len];
        let name = attr(tag, "property").or_else(|| attr(tag, "name"));
        if let (Some(n), Some(c)) = (name, attr(tag, "content")) {
            out.push((n, c));
        }
        from = start + len;
        if out.len() > 200 {
            break;
        }
    }
    out
}

/// Valor de um atributo (aspas duplas, simples ou sem aspas).
fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name) {
        let at = from + i;
        let before_ok = at == 0 || !lower.as_bytes()[at - 1].is_ascii_alphanumeric();
        let rest = tag[at + name.len()..].trim_start();
        if before_ok && let Some(v) = rest.strip_prefix('=') {
            let v = v.trim_start();
            let value = match v.chars().next() {
                Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or(""),
                _ => v
                    .split(|c: char| c.is_whitespace() || c == '>' || c == '/')
                    .next()
                    .unwrap_or(""),
            };
            return Some(value.to_owned());
        }
        from = at + name.len();
    }
    None
}

fn title_tag(head: &str) -> Option<String> {
    let lower = head.to_ascii_lowercase();
    let i = lower.find("<title")?;
    let open = lower[i..].find('>')? + i + 1;
    let close = lower[open..].find("</title")? + open;
    Some(clean(&head[open..close])).filter(|t| !t.is_empty())
}

/// Entidades HTML comuns e espaços repetidos.
fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        let end = after.find(';').filter(|e| *e <= 10);
        let decoded = end.and_then(|e| {
            let ent = &after[1..e];
            let ch = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" | "#39" => Some('\''),
                "nbsp" => Some(' '),
                _ => ent
                    .strip_prefix("#x")
                    .or_else(|| ent.strip_prefix("#X"))
                    .and_then(|h| u32::from_str_radix(h, 16).ok())
                    .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            };
            ch.map(|c| (c, e))
        });
        match decoded {
            Some((c, e)) => {
                out.push(c);
                rest = &after[e + 1..];
            }
            None => {
                out.push('&');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Confere o endereço e devolve onde conectar (o primeiro IP permitido, fixado no cliente).
async fn vet(url: &reqwest::Url) -> Result<(String, SocketAddr), String> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err("link inválido".into());
    }
    let host = url.host_str().ok_or("link inválido")?.to_owned();
    let port = url.port_or_known_default().ok_or("link inválido")?;
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|_| "endereço não encontrado".to_owned())?
        .collect();
    if addrs.is_empty() || addrs.iter().any(|a| forbidden_ip(a.ip())) {
        return Err("endereço não permitido".into());
    }
    Ok((host, addrs[0]))
}

/// Instala o ring como provedor de criptografia do rustls para o processo, se ainda não houver um.
/// O rustls 0.23.49 marcou o ring como obsoleto por não ter troca de chaves pós-quântica; o Ponte e a biblioteca do
/// WhatsApp continuam nele (o aws-lc-rs exige C, CMake e NASM no build).
pub fn install_tls_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
    }
}

/// Busca a página e lê a prévia; `None` quando não há o que mostrar.
pub async fn fetch(url: &str) -> Result<Option<LinkCard>, String> {
    let original = ponte_core_domain::card::web_url(url).ok_or("link inválido")?;
    install_tls_provider();
    let deadline = tokio::time::Instant::now() + TIMEOUT;
    let mut current = reqwest::Url::parse(&original).map_err(|_| "link inválido".to_owned())?;
    for _ in 0..=MAX_REDIRECTS {
        let (host, addr) = vet(&current).await?;
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .resolve(&host, addr)
            .timeout(TIMEOUT)
            .user_agent("Mozilla/5.0 (compatible; PonteMessenger)")
            .build()
            .map_err(|e| e.to_string())?;
        let resp = tokio::time::timeout_at(
            deadline,
            client
                .get(current.clone())
                .header("Accept", "text/html")
                .send(),
        )
        .await
        .map_err(|_| "a página demorou demais".to_owned())?
        .map_err(|_| "a página não respondeu".to_owned())?;
        if resp.status().is_redirection() {
            let next = resp
                .headers()
                .get(reqwest::header::LOCATION)
                .and_then(|l| l.to_str().ok())
                .and_then(|l| current.join(l).ok())
                .ok_or("redirecionamento inválido")?;
            current = next;
            continue;
        }
        if !resp.status().is_success() {
            return Ok(None);
        }
        let html_ok = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|c| c.to_str().ok())
            .is_some_and(|c| c.to_ascii_lowercase().contains("text/html"));
        if !html_ok {
            return Ok(None);
        }
        let mut body = Vec::new();
        let mut resp = resp;
        while body.len() < MAX_BODY {
            match tokio::time::timeout_at(deadline, resp.chunk()).await {
                Ok(Ok(Some(c))) => body.extend_from_slice(&c),
                Ok(Ok(None)) => break,
                Ok(Err(_)) => break,
                Err(_) => break,
            }
        }
        body.truncate(MAX_BODY);
        return Ok(parse_html(&original, &String::from_utf8_lossy(&body)));
    }
    Err("redirecionamentos demais".into())
}

/// Prévia para o link que está sendo digitado. Com "desativar prévias de link" (K08), não busca nada.
#[tauri::command]
#[specta::specta]
pub(crate) async fn link_preview(
    core: State<'_, Core>,
    url: String,
) -> Result<Option<LinkCard>, String> {
    let off = with_db(&core, |c| {
        ponte_sync::account_setting(c, ponte_core_domain::privacy::setting::LINK_PREVIEWS_OFF)
    })
    .await?
    .as_deref()
        == Some("1");
    if off {
        return Ok(None);
    }
    fetch(&url).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_open_graph_and_title() {
        let html = r#"<html><head><title>Fallback &amp; tal</title>
            <meta property="og:title" content="Notícia &quot;boa&quot;">
            <meta name='description' content='Resumo   da   página'>
            <META PROPERTY=og:description CONTENT="Descrição OG"></head><body>…</body></html>"#;
        let c = parse_html("https://ex.com/a", html).unwrap();
        assert_eq!(c.title, "Notícia \"boa\"");
        assert_eq!(c.description.as_deref(), Some("Descrição OG"));
        let c = parse_html("https://ex.com", "<title>Só &#233;sse &#x21;</title>").unwrap();
        assert_eq!(c.title, "Só ésse !");
        assert_eq!(c.description, None);
        assert!(parse_html("https://ex.com", "<html><body>nada</body></html>").is_none());
    }

    /// Busca de verdade (rede): `cargo test -p ponte-desktop --lib real_fetch -- --ignored`.
    #[tokio::test]
    #[ignore = "usa a internet"]
    async fn real_fetch() {
        let c = fetch("https://example.com/").await.unwrap().unwrap();
        assert!(c.title.contains("Example"), "{}", c.title);
        assert!(
            fetch("http://127.0.0.1/").await.is_err(),
            "rede local recusada"
        );
        assert!(
            fetch("http://localhost:1420/").await.is_err(),
            "o próprio PC recusado"
        );
    }

    #[test]
    fn blocks_local_addresses() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.0.10",
            "172.16.5.4",
            "169.254.1.1",
            "100.64.0.1",
            "0.0.0.0",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:192.168.1.1",
        ] {
            assert!(forbidden_ip(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "142.250.79.46", "2606:4700::1111"] {
            assert!(!forbidden_ip(ip.parse().unwrap()), "{ip}");
        }
    }
}
