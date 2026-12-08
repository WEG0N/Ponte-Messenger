//! Transcrição local de mensagens de voz (D08), com o Whisper (whisper.cpp, MIT).
//!
//! Tudo roda neste computador: o áudio nunca sai dele. O modelo só fica na memória durante uma transcrição (zero de
//! RAM extra quando ninguém está transcrevendo), e só existe no disco depois que o usuário ativa a transcrição.

use std::path::Path;

/// Modelo usado: "base" multilíngue (~142 MB), bom equilíbrio entre qualidade em português e velocidade.
pub const MODEL_FILE: &str = "ggml-base.bin";
/// Endereço oficial do modelo (repositório do whisper.cpp no Hugging Face).
pub const MODEL_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin";
/// Tamanho esperado do arquivo, em bytes.
pub const MODEL_SIZE: u64 = 147_951_465;
/// SHA-256 do modelo (conferido no download; arquivo diferente é descartado).
pub const MODEL_SHA256: &str = "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe";

/// Taxa que o Whisper espera.
pub const RATE: u32 = 16_000;
/// Áudio mais longo que isso não é transcrito (15 minutos).
pub const MAX_SECS: usize = 15 * 60;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("áudio em formato inesperado: {0}")]
    Format(String),
    #[error("áudio longo demais para transcrever (máximo de 15 minutos)")]
    TooLong,
    #[error("o modelo de transcrição não abriu: {0}")]
    Model(String),
    #[error("falha na transcrição: {0}")]
    Whisper(String),
    #[error("falha ao baixar o modelo de transcrição: {0}")]
    Download(String),
}

/// Baixa o modelo para `dir` (I/O em blocos de 1 MB, memória constante), conferindo tamanho e SHA-256; arquivo
/// diferente é apagado. `progress(baixados, total)` é chamado a cada bloco; `cancel` interrompe.
pub fn download_model(
    dir: &Path,
    mut progress: impl FnMut(u64, u64),
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<std::path::PathBuf, Error> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    use std::sync::atomic::Ordering;
    let net = |e: &dyn std::fmt::Display| Error::Download(e.to_string());
    std::fs::create_dir_all(dir).map_err(|e| net(&e))?;
    let part = dir.join(format!("{MODEL_FILE}.part"));
    let done = dir.join(MODEL_FILE);
    let resp = ureq::get(MODEL_URL).call().map_err(|e| net(&e))?;
    let mut body = resp
        .into_body()
        .into_with_config()
        .limit(MODEL_SIZE + 1)
        .reader();
    let mut f = std::fs::File::create(&part).map_err(|e| net(&e))?;
    let (mut got, mut hash, mut buf) = (0u64, Sha256::new(), vec![0u8; 1 << 20]);
    let result = (|| {
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::Download("cancelado".into()));
            }
            let n = body.read(&mut buf).map_err(|e| net(&e))?;
            if n == 0 {
                break;
            }
            f.write_all(&buf[..n]).map_err(|e| net(&e))?;
            hash.update(&buf[..n]);
            got += n as u64;
            progress(got, MODEL_SIZE);
        }
        f.sync_all().map_err(|e| net(&e))?;
        if got != MODEL_SIZE || hex::encode(hash.finalize()) != MODEL_SHA256 {
            return Err(Error::Download(
                "o arquivo baixado não confere com o modelo oficial".into(),
            ));
        }
        Ok(())
    })();
    drop(f);
    match result {
        Ok(()) => {
            std::fs::rename(&part, &done).map_err(|e| net(&e))?;
            Ok(done)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

/// O processador tem as instruções com que o Whisper foi compilado (AVX2, FMA, F16C)?
pub fn cpu_supported() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("avx2")
            && std::arch::is_x86_feature_detected!("fma")
            && std::arch::is_x86_feature_detected!("f16c")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

/// Mensagem de voz do WhatsApp (OGG/Opus) → PCM mono 16 kHz em `f32`, como o Whisper espera.
pub fn decode_voice(ogg_bytes: &[u8]) -> Result<Vec<f32>, Error> {
    decode_opus(ogg_bytes, RATE, MAX_SECS)
}

/// OGG/Opus → PCM mono a `rate` Hz (8, 12, 16, 24 ou 48 kHz), com até `max_secs` segundos (0.1.14: também para salvar a
/// mensagem de voz em MP3, a 48 kHz).
pub fn decode_opus(ogg_bytes: &[u8], rate: u32, max_secs: usize) -> Result<Vec<f32>, Error> {
    if ![8_000, 12_000, 16_000, 24_000, 48_000].contains(&rate) {
        return Err(Error::Format(format!("taxa {rate}")));
    }
    let mut rd = ogg::reading::PacketReader::new(std::io::Cursor::new(ogg_bytes));
    let fmt = |e: &dyn std::fmt::Display| Error::Format(e.to_string());
    let head = rd
        .read_packet()
        .map_err(|e| fmt(&e))?
        .ok_or_else(|| Error::Format("arquivo vazio".into()))?;
    let h = &head.data;
    if h.len() < 19 || !h.starts_with(b"OpusHead") {
        return Err(Error::Format("não é Opus".into()));
    }
    let channels = match h[9] {
        1 => opus::Channels::Mono,
        2 => opus::Channels::Stereo,
        n => return Err(Error::Format(format!("{n} canais"))),
    };
    let n_ch = if channels == opus::Channels::Mono {
        1
    } else {
        2
    };
    // O "pre-skip" vem em amostras a 48 kHz; o decodificador trabalha a `rate`.
    let pre_skip = usize::from(u16::from_le_bytes([h[10], h[11]])) / (48_000 / rate as usize);
    let mut dec = opus::Decoder::new(rate, channels).map_err(|e| fmt(&e))?;
    let max_frame = (rate as usize / 1000) * 120; // pacote de até 120 ms
    let mut buf = vec![0f32; max_frame * n_ch];
    let mut out: Vec<f32> = Vec::new();
    let mut first_audio = true;
    while let Some(p) = rd.read_packet().map_err(|e| fmt(&e))? {
        if first_audio && p.data.starts_with(b"OpusTags") {
            first_audio = false;
            continue;
        }
        first_audio = false;
        let n = dec
            .decode_float(&p.data, &mut buf, false)
            .map_err(|e| fmt(&e))?;
        if n_ch == 1 {
            out.extend_from_slice(&buf[..n]);
        } else {
            out.extend(
                buf[..n * 2]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|[a, b]| (a + b) * 0.5),
            );
        }
        if out.len() > max_secs * rate as usize + pre_skip {
            return Err(Error::TooLong);
        }
    }
    Ok(out.split_off(pre_skip.min(out.len())))
}

/// Transcreve o áudio com o modelo do arquivo `model`. `language`: "pt", "en"… ou `None` para detectar sozinho.
pub fn transcribe(model: &Path, pcm: &[f32], language: Option<&str>) -> Result<String, Error> {
    use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};
    if !cpu_supported() {
        return Err(Error::Model(
            "este processador não tem as instruções AVX2 necessárias para transcrever".into(),
        ));
    }
    if pcm.is_empty() {
        return Ok(String::new());
    }
    let path = model
        .to_str()
        .ok_or_else(|| Error::Model("caminho do modelo inválido".into()))?;
    let ctx = WhisperContext::new_with_params(path, WhisperContextParameters::default())
        .map_err(|e| Error::Model(e.to_string()))?;
    let mut state = ctx
        .create_state()
        .map_err(|e| Error::Whisper(e.to_string()))?;
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some(language.unwrap_or("auto")));
    params.set_translate(false);
    params.set_no_context(true);
    params.set_print_special(false);
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(1, 8));
    params.set_n_threads(i32::try_from(threads).unwrap_or(4));
    state
        .full(params, pcm)
        .map_err(|e| Error::Whisper(e.to_string()))?;
    let mut text = String::new();
    for i in 0..state.full_n_segments() {
        if let Some(seg) = state.get_segment(i) {
            let t = seg
                .to_str_lossy()
                .map_err(|e| Error::Whisper(e.to_string()))?;
            text.push_str(t.trim());
            text.push(' ');
        }
    }
    Ok(text.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Monta um OGG/Opus mínimo (como o Ponte grava as mensagens de voz) com `secs` de um tom.
    fn voice(secs: f32) -> Vec<u8> {
        use ogg::writing::{PacketWriteEndInfo, PacketWriter};
        let mut out = Vec::new();
        {
            let mut w = PacketWriter::new(&mut out);
            let mut head = b"OpusHead".to_vec();
            head.extend([1u8, 1]);
            head.extend(312u16.to_le_bytes());
            head.extend(48_000u32.to_le_bytes());
            head.extend([0u8, 0, 0]);
            w.write_packet(head, 1, PacketWriteEndInfo::EndPage, 0)
                .unwrap();
            w.write_packet(
                b"OpusTags\x05\x00\x00\x00Ponte\x00\x00\x00\x00".to_vec(),
                1,
                PacketWriteEndInfo::EndPage,
                0,
            )
            .unwrap();
            let mut enc =
                opus::Encoder::new(48_000, opus::Channels::Mono, opus::Application::Voip).unwrap();
            let frames = (secs * 50.0) as usize; // 20 ms
            for f in 0..frames {
                let pcm: Vec<i16> = (0..960)
                    .map(|i| {
                        (((f * 960 + i) as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin()
                            * 8000.0) as i16
                    })
                    .collect();
                let pkt = enc.encode_vec(&pcm, 4000).unwrap();
                let end = if f + 1 == frames {
                    PacketWriteEndInfo::EndStream
                } else {
                    PacketWriteEndInfo::NormalPacket
                };
                w.write_packet(pkt, 1, end, ((f + 1) * 960) as u64).unwrap();
            }
        }
        out
    }

    #[test]
    fn decodes_voice_to_16k_mono() {
        let pcm = decode_voice(&voice(2.0)).unwrap();
        // 2 s a 16 kHz, menos o pre-skip (312 / 3 = 104 amostras).
        assert_eq!(pcm.len(), 32_000 - 104);
        assert!(pcm.iter().any(|s| s.abs() > 0.05), "tem som");
        assert!(pcm.iter().all(|s| s.abs() <= 1.5));
    }

    #[test]
    fn rejects_what_is_not_voice() {
        assert!(matches!(decode_voice(b"nada"), Err(Error::Format(_))));
        assert!(decode_voice(&[]).is_err());
    }

    /// Transcrição real do caminho completo (OGG/Opus → PCM → Whisper), com o modelo baixado e uma fala em português
    /// gravada em WAV 16 kHz mono (`PONTE_WHISPER_MODEL`, `PONTE_WHISPER_WAV`).
    #[test]
    #[ignore = "precisa do modelo e de uma gravação de fala"]
    fn transcribes_real_speech() {
        use ogg::writing::{PacketWriteEndInfo, PacketWriter};
        let model = std::env::var("PONTE_WHISPER_MODEL").expect("PONTE_WHISPER_MODEL");
        let wav =
            std::fs::read(std::env::var("PONTE_WHISPER_WAV").expect("PONTE_WHISPER_WAV")).unwrap();
        let data = wav.windows(4).position(|w| w == b"data").unwrap() + 8;
        let pcm16: Vec<i16> = wav[data..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b))
            .collect();
        // 16 → 48 kHz (repetição simples) e codificação como mensagem de voz.
        let pcm48: Vec<i16> = pcm16.iter().flat_map(|&x| [x, x, x]).collect();
        let mut ogg_bytes = Vec::new();
        {
            let mut w = PacketWriter::new(&mut ogg_bytes);
            let mut head = b"OpusHead".to_vec();
            head.extend([1u8, 1]);
            head.extend(312u16.to_le_bytes());
            head.extend(48_000u32.to_le_bytes());
            head.extend([0u8, 0, 0]);
            w.write_packet(head, 1, PacketWriteEndInfo::EndPage, 0)
                .unwrap();
            w.write_packet(
                b"OpusTags   Ponte    ".to_vec(),
                1,
                PacketWriteEndInfo::EndPage,
                0,
            )
            .unwrap();
            let mut enc =
                opus::Encoder::new(48_000, opus::Channels::Mono, opus::Application::Voip).unwrap();
            enc.set_bitrate(opus::Bitrate::Bits(32_000)).unwrap();
            let frames: Vec<&[i16; 960]> = pcm48.as_chunks::<960>().0.iter().collect();
            for (f, fr) in frames.iter().enumerate() {
                let pkt = enc.encode_vec(&fr[..], 4000).unwrap();
                let end = if f + 1 == frames.len() {
                    PacketWriteEndInfo::EndStream
                } else {
                    PacketWriteEndInfo::NormalPacket
                };
                w.write_packet(pkt, 1, end, ((f + 1) * 960) as u64).unwrap();
            }
        }
        let pcm = decode_voice(&ogg_bytes).unwrap();
        let t = std::time::Instant::now();
        let text = transcribe(Path::new(&model), &pcm, None).unwrap();
        println!(
            "áudio de {:.1} s transcrito em {:?}: {text}",
            pcm.len() as f32 / 16_000.0,
            t.elapsed()
        );
        let low = text.to_lowercase();
        assert!(low.contains("teste") && low.contains("mensagem"), "{text}");
    }

    /// O download pelo app: tamanho e SHA-256 conferidos e arquivo final no lugar (`PONTE_DOWNLOAD_DIR`).
    #[test]
    #[ignore = "baixa ~141 MB da internet"]
    fn downloads_and_verifies_model() {
        let dir = std::path::PathBuf::from(
            std::env::var("PONTE_DOWNLOAD_DIR").expect("PONTE_DOWNLOAD_DIR"),
        );
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let mut calls = 0u32;
        let path = download_model(&dir, |_, _| calls += 1, &cancel).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), MODEL_SIZE);
        assert!(!dir.join(format!("{MODEL_FILE}.part")).exists());
        assert!(calls > 100, "progresso informado");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
