//! Tradução local de mensagens (0.1.14), toda neste computador. O modelo é o MADLAD-400 3B (Google, Apache 2.0),
//! na versão quantizada em 4 bits publicada para o candle (~1,6 GB), baixado sob demanda e conferido por SHA-256.
//! Traduz de qualquer uma das ~400 línguas que conhece para a pedida, sem precisar saber a de origem.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use candle_core::{Device, Tensor};
use candle_transformers::models::quantized_t5 as t5;
use tokenizers::Tokenizer;

/// Um arquivo do modelo, numa revisão fixa do repositório (o conteúdo não muda debaixo do Ponte).
#[derive(Clone, Copy, Debug)]
pub struct ModelFile {
    pub name: &'static str,
    pub url: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// Tokenizador e pesos. A configuração (749 bytes) vem embutida, ver [`CONFIG`].
pub const FILES: [ModelFile; 2] = [
    ModelFile {
        name: "madlad400-tokenizer.json",
        url: "https://huggingface.co/jbochi/madlad400-3b-mt/resolve/bb45f1851bf13a0b8f4fcd9ecadf2cdb7cf22439/tokenizer.json",
        size: 16_629_031,
        sha256: "a2799ccc696b752ba00c34f58726bfe253a04921ceb6cfc620400f560474790b",
    },
    ModelFile {
        name: "madlad400-3b-q4k.gguf",
        url: "https://huggingface.co/jbochi/madlad400-3b-mt/resolve/bb45f1851bf13a0b8f4fcd9ecadf2cdb7cf22439/model-q4k.gguf",
        size: 1_654_597_280,
        sha256: "ea6e5531a3e95213c7f0635988d119e078a655c09306e47851e15d4c0c3f9c37",
    },
];

/// Tamanho total a baixar, em bytes (para avisar antes).
pub const MODEL_SIZE: u64 = FILES[0].size + FILES[1].size;

/// `config.json` da mesma revisão (SHA-256 cad399ca…).
const CONFIG: &str = r#"{
    "d_ff": 8192, "d_kv": 128, "d_model": 1024, "dropout_rate": 0.1,
    "decoder_start_token_id": 0, "pad_token_id": 1, "eos_token_id": 2,
    "feed_forward_proj": "gated-gelu", "initializer_factor": 1.0, "is_encoder_decoder": true,
    "layer_norm_epsilon": 1e-06, "model_type": "t5", "n_positions": 512,
    "num_decoder_layers": 32, "num_heads": 16, "num_layers": 32,
    "relative_attention_max_distance": 128, "relative_attention_num_buckets": 32,
    "tie_word_embeddings": false, "use_cache": true, "vocab_size": 256000
}"#;

/// Trechos maiores que isto (em tokens) são cortados pelo modelo; o texto é traduzido por linha.
const MAX_INPUT_TOKENS: usize = 400;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("download do modelo: {0}")]
    Download(String),
    #[error("modelo de tradução: {0}")]
    Model(String),
    #[error("cancelado")]
    Cancelled,
}

fn model_err(e: impl std::fmt::Display) -> Error {
    Error::Model(e.to_string())
}

/// O modelo está todo na pasta?
pub fn installed(dir: &Path) -> bool {
    FILES.iter().all(|f| {
        std::fs::metadata(dir.join(f.name)).is_ok_and(|m| m.is_file() && m.len() == f.size)
    })
}

/// Apaga o modelo (e downloads pela metade).
pub fn remove(dir: &Path) {
    for f in FILES {
        let _ = std::fs::remove_file(dir.join(f.name));
        let _ = std::fs::remove_file(dir.join(format!("{}.part", f.name)));
    }
}

/// Baixa o que falta do modelo para `dir`, conferindo cada arquivo. `progress(baixado, total)` conta o todo.
pub fn download_model(
    dir: &Path,
    mut progress: impl FnMut(u64, u64),
    cancel: &AtomicBool,
) -> Result<(), Error> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    let net = |e: &dyn std::fmt::Display| Error::Download(e.to_string());
    std::fs::create_dir_all(dir).map_err(|e| net(&e))?;
    let mut before = 0u64;
    for file in FILES {
        let done = dir.join(file.name);
        if std::fs::metadata(&done).is_ok_and(|m| m.len() == file.size) {
            before += file.size;
            progress(before, MODEL_SIZE);
            continue;
        }
        let part = dir.join(format!("{}.part", file.name));
        let resp = ureq::get(file.url).call().map_err(|e| net(&e))?;
        let mut body = resp
            .into_body()
            .into_with_config()
            .limit(file.size + 1)
            .reader();
        let mut f = std::fs::File::create(&part).map_err(|e| net(&e))?;
        let (mut got, mut hash, mut buf) = (0u64, Sha256::new(), vec![0u8; 1 << 20]);
        let result = (|| {
            loop {
                if cancel.load(Ordering::Relaxed) {
                    return Err(Error::Cancelled);
                }
                let n = body.read(&mut buf).map_err(|e| net(&e))?;
                if n == 0 {
                    break;
                }
                f.write_all(&buf[..n]).map_err(|e| net(&e))?;
                hash.update(&buf[..n]);
                got += n as u64;
                progress(before + got, MODEL_SIZE);
            }
            f.sync_all().map_err(|e| net(&e))?;
            if got != file.size || hex::encode(hash.finalize()) != file.sha256 {
                return Err(Error::Download(
                    "o arquivo baixado não confere com o modelo oficial".into(),
                ));
            }
            Ok(())
        })();
        drop(f);
        match result {
            Ok(()) => std::fs::rename(&part, &done).map_err(|e| net(&e))?,
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                return Err(e);
            }
        }
        before += file.size;
    }
    Ok(())
}

/// Divide o texto em linhas a traduzir (as vazias ficam como estão).
pub fn segments(text: &str) -> Vec<&str> {
    text.split('\n').collect()
}

/// O modelo carregado (~2 GB de memória). Uma tradução por vez.
pub struct Translator {
    model: t5::T5ForConditionalGeneration,
    tokenizer: Tokenizer,
    config: t5::Config,
}

impl Translator {
    pub fn load(dir: &Path) -> Result<Self, Error> {
        if !installed(dir) {
            return Err(Error::Model("o modelo não está baixado".into()));
        }
        let config: t5::Config = serde_json::from_str(CONFIG).map_err(model_err)?;
        let mut tokenizer = Tokenizer::from_file(dir.join(FILES[0].name)).map_err(model_err)?;
        tokenizer
            .with_padding(None)
            .with_truncation(None)
            .map_err(model_err)?;
        let weights: PathBuf = dir.join(FILES[1].name);
        let vb = t5::VarBuilder::from_gguf(&weights, &Device::Cpu).map_err(model_err)?;
        let model = t5::T5ForConditionalGeneration::load(vb, &config).map_err(model_err)?;
        Ok(Self {
            model,
            tokenizer,
            config,
        })
    }

    /// Traduz `text` para a língua `target` (código ISO 639-1, como "pt" ou "en"), linha por linha.
    pub fn translate(
        &mut self,
        text: &str,
        target: &str,
        cancel: &AtomicBool,
    ) -> Result<String, Error> {
        let mut out = Vec::new();
        for line in segments(text) {
            if line.trim().is_empty() {
                out.push(line.to_owned());
                continue;
            }
            out.push(self.translate_line(line.trim(), target, cancel)?);
        }
        Ok(out.join("\n"))
    }

    fn translate_line(
        &mut self,
        line: &str,
        target: &str,
        cancel: &AtomicBool,
    ) -> Result<String, Error> {
        let prompt = format!("<2{target}> {line}");
        let mut ids = self
            .tokenizer
            .encode(prompt, true)
            .map_err(model_err)?
            .get_ids()
            .to_vec();
        ids.truncate(MAX_INPUT_TOKENS);
        let dev = Device::Cpu;
        let input = Tensor::new(&ids[..], &dev)
            .and_then(|t| t.unsqueeze(0))
            .map_err(model_err)?;
        self.model.clear_kv_cache();
        let encoded = self.model.encode(&input).map_err(model_err)?;
        let start = self
            .config
            .decoder_start_token_id
            .unwrap_or(self.config.pad_token_id) as u32;
        let mut produced: Vec<u32> = Vec::new();
        let limit = (ids.len() * 2 + 16).min(512);
        let mut last = start;
        for _ in 0..limit {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            let step = Tensor::new(&[last], &dev)
                .and_then(|t| t.unsqueeze(0))
                .map_err(model_err)?;
            let logits = self
                .model
                .decode(&step, &encoded)
                .and_then(|l| l.squeeze(0))
                .map_err(model_err)?;
            // Guloso: a palavra mais provável a cada passo (tradução não pede variedade).
            let next = logits
                .argmax(candle_core::D::Minus1)
                .and_then(|t| t.to_scalar::<u32>())
                .map_err(model_err)?;
            if next as usize == self.config.eos_token_id {
                break;
            }
            produced.push(next);
            last = next;
        }
        self.model.clear_kv_cache();
        let text = self.tokenizer.decode(&produced, true).map_err(model_err)?;
        Ok(text.trim().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_is_the_published_one() {
        let c: t5::Config = serde_json::from_str(CONFIG).unwrap();
        assert_eq!((c.eos_token_id, c.pad_token_id), (2, 1));
        assert_eq!(c.decoder_start_token_id, Some(0));
    }

    #[test]
    fn keeps_blank_lines() {
        assert_eq!(segments("oi\n\ntudo bem"), vec!["oi", "", "tudo bem"]);
    }

    /// Com o modelo baixado em `PONTE_TRANSLATE_DIR` (rodar à mão, `--ignored --nocapture`).
    #[test]
    #[ignore = "precisa do modelo (1,6 GB)"]
    #[allow(clippy::print_stdout)]
    fn translates_with_the_real_model() {
        let dir = PathBuf::from(std::env::var("PONTE_TRANSLATE_DIR").expect("PONTE_TRANSLATE_DIR"));
        let t0 = std::time::Instant::now();
        let mut t = Translator::load(&dir).unwrap();
        println!("carregou em {:?}", t0.elapsed());
        let cancel = AtomicBool::new(false);
        for (text, to) in [
            (
                "Good morning! Are we still meeting tomorrow at the office?",
                "pt",
            ),
            ("¿Dónde está la estación de tren?", "pt"),
            ("Bom dia, tudo bem com você?\n\nAté amanhã.", "en"),
        ] {
            let t1 = std::time::Instant::now();
            let out = t.translate(text, to, &cancel).unwrap();
            println!("[{to}] {out}  ({:?})", t1.elapsed());
            assert!(!out.is_empty());
        }
    }
}
