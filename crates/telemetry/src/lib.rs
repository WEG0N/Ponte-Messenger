//! Telemetria do Ponte: `tracing` com **redação obrigatória** de dados pessoais.
//!
//! Toda saída de log passa por [`RedactingMakeWriter`], que substitui números de telefone, identificadores do
//! WhatsApp (JIDs), e-mails e segredos longos antes de escrever. A redação é a última barreira: o código continua
//! obrigado a não logar conteúdo de mensagens, e deve usar [`masked`] quando precisar correlacionar um identificador.

use std::borrow::Cow;
use std::io::{self, Write};
use std::path::Path;
use std::sync::{LazyLock, OnceLock};

use regex::Regex;
use sha2::{Digest, Sha256};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, fmt};

static JID: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[0-9A-Za-z._:+\-]+@(s\.whatsapp\.net|c\.us|lid|g\.us|newsletter|broadcast|hosted|hosted\.lid|call)\b")
        .expect("regex JID")
});
static EMAIL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}").expect("regex e-mail")
});
// Sequências de dígitos com separadores comuns (espaço, ponto, hífen, parênteses); viram <telefone> se tiverem
// de 10 a 15 dígitos (E.164). Pode pegar outros números longos: erro pelo lado seguro.
static PHONE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\+?\(?\d[\d \t().\-]{8,22}\d").expect("regex telefone"));
// Base64/hex longos: chaves, tokens, conteúdo de QR.
static SECRET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9+/_\-]{40,}={0,2}").expect("regex segredo"));

/// Remove dados pessoais e segredos de um texto de log.
pub fn redact(input: &str) -> Cow<'_, str> {
    let mut out = Cow::Borrowed(input);
    for (re, rep) in [
        (&*JID, "<jid>@$1"),
        (&*EMAIL, "<email>"),
        (&*SECRET, "<segredo>"),
    ] {
        if re.is_match(&out) {
            out = Cow::Owned(re.replace_all(&out, rep).into_owned());
        }
    }
    if PHONE.is_match(&out) {
        let replaced = PHONE.replace_all(&out, |c: &regex::Captures<'_>| {
            let digits = c[0].chars().filter(char::is_ascii_digit).count();
            if (10..=15).contains(&digits) {
                "<telefone>".to_owned()
            } else {
                c[0].to_owned()
            }
        });
        out = Cow::Owned(replaced.into_owned());
    }
    out
}

static SALT: OnceLock<[u8; 16]> = OnceLock::new();

/// Identificador mascarado para logs: `id#a1b2c3`, estável dentro do mesmo processo e irreversível
/// (SHA-256 com sal aleatório por execução, então o mesmo número não pode ser buscado em logs de outra execução).
pub fn masked(value: &str) -> String {
    let salt = SALT.get_or_init(rand::random);
    let mut h = Sha256::new();
    h.update(salt);
    h.update(value.as_bytes());
    format!("id#{}", &hex::encode(h.finalize())[..6])
}

/// `MakeWriter` que aplica [`redact`] em tudo que o `tracing` escreve.
#[derive(Clone)]
pub struct RedactingMakeWriter<M>(pub M);

pub struct RedactingWriter<W>(W);

impl<W: Write> Write for RedactingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        // O formatador do tracing entrega cada evento inteiro numa chamada; redigimos o bloco todo.
        let text = String::from_utf8_lossy(buf);
        self.0.write_all(redact(&text).as_bytes())?;
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl<'a, M: MakeWriter<'a>> MakeWriter<'a> for RedactingMakeWriter<M> {
    type Writer = RedactingWriter<M::Writer>;
    fn make_writer(&'a self) -> Self::Writer {
        RedactingWriter(self.0.make_writer())
    }
}

/// Mantém o gravador de arquivo vivo; descartar este valor descarrega e fecha o log.
pub struct TelemetryGuard {
    _file: Option<tracing_appender::non_blocking::WorkerGuard>,
}

/// Inicializa os logs: arquivo diário em `log_dir` (sem ANSI) e, em build de desenvolvimento, também stderr.
/// O filtro vem de `PONTE_LOG` (padrão `info`).
pub fn init(log_dir: Option<&Path>) -> TelemetryGuard {
    let filter = EnvFilter::try_from_env("PONTE_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    let (file_layer, guard) = match log_dir {
        Some(dir) => {
            let appender = tracing_appender::rolling::daily(dir, "ponte.log");
            let (nb, guard) = tracing_appender::non_blocking(appender);
            let layer = fmt::layer()
                .with_ansi(false)
                .with_target(true)
                .with_writer(RedactingMakeWriter(nb));
            (Some(layer), Some(guard))
        }
        None => (None, None),
    };
    let stderr_layer = cfg!(debug_assertions).then(|| {
        fmt::layer()
            .with_target(true)
            .with_writer(RedactingMakeWriter(io::stderr))
    });
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(file_layer)
        .with(stderr_layer)
        .try_init();
    TelemetryGuard { _file: guard }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<u8>>>);
    impl Write for Capture {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    impl<'a> MakeWriter<'a> for Capture {
        type Writer = Capture;
        fn make_writer(&'a self) -> Capture {
            self.clone()
        }
    }

    #[test]
    fn redact_covers_known_personal_data() {
        let cases = [
            (
                "msg de 5511999990000@s.whatsapp.net",
                "<jid>@s.whatsapp.net",
            ),
            ("grupo 120363012345678901@g.us", "<jid>@g.us"),
            ("lid 123456789012345:7@lid", "<jid>@lid"),
            (
                "ligar para +55 11 99999-0000 ou +5511999990000",
                "<telefone>",
            ),
            ("contato joao.silva@example.com", "<email>"),
            (
                "qr 2@AbCdEfGhIjKlMnOpQrStUvWxYz0123456789+/AbCdEf==",
                "<segredo>",
            ),
        ];
        for (input, must_contain) in cases {
            let out = redact(input);
            assert!(out.contains(must_contain), "{input:?} -> {out:?}");
            for leak in [
                "5511999990000",
                "99999-0000",
                "120363012345678901",
                "123456789012345",
                "joao.silva",
                "AbCdEfGhIjKlMnOp",
            ] {
                assert!(!out.contains(leak), "vazou {leak:?} em {out:?}");
            }
        }
        assert_eq!(
            redact("conectado em 842 ms, 3 tentativas"),
            "conectado em 842 ms, 3 tentativas"
        );
    }

    #[test]
    fn subscriber_output_is_redacted_end_to_end() {
        let cap = Capture::default();
        let sub = tracing_subscriber::registry().with(
            fmt::layer()
                .with_ansi(false)
                .with_writer(RedactingMakeWriter(cap.clone())),
        );
        tracing::subscriber::with_default(sub, || {
            let peer = "5511988887777@s.whatsapp.net";
            tracing::info!(%peer, phone = "+5511988887777", "mensagem recebida de {peer}");
            tracing::warn!(
                chave = "dGhpcyBpcyBhIHZlcnkgbG9uZyBzZWNyZXQga2V5IGZvciB0ZXN0cw==",
                "falha"
            );
        });
        let out = String::from_utf8(cap.0.lock().unwrap().clone()).unwrap();
        assert!(!out.contains("5511988887777"), "{out}");
        assert!(!out.contains("dGhpcyBpcyBh"), "{out}");
        assert!(out.contains("mensagem recebida"), "{out}");
    }

    #[test]
    fn masked_is_stable_and_irreversible() {
        let a = masked("5511999990000@s.whatsapp.net");
        assert_eq!(a, masked("5511999990000@s.whatsapp.net"));
        assert_ne!(a, masked("5511999990001@s.whatsapp.net"));
        assert!(a.starts_with("id#") && a.len() == 9 && !a.contains("5511"));
    }
}
