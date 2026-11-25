//! Mensagem de voz (D06). A interface captura o microfone e manda áudio bruto (PCM 16 bits, 48 kHz, mono) em
//! pedaços; aqui ele é codificado em Opus (libopus) e empacotado em Ogg, o formato das mensagens de voz do
//! WhatsApp, gravado já cifrado na pasta de mídia. A forma de onda (64 valores de 0 a 100) é calculada durante a
//! gravação.

use std::path::{Path, PathBuf};

use ogg::writing::{PacketWriteEndInfo, PacketWriter};
use ponte_security::MasterKey;
use ponte_security::media_file::EncFile;

pub const RATE: u32 = 48_000;
/// 20 ms por pacote Opus.
pub const FRAME: usize = 960;
/// Gravação mais longa aceita (30 min).
pub const MAX_SECS: u64 = 30 * 60;
const SERIAL: u32 = 0x504F_4E54; // "PONT"

pub struct VoiceRecorder {
    enc: opus::Encoder,
    out: PacketWriter<'static, EncFile>,
    pre_skip: u16,
    pending: Vec<i16>,
    /// Pacote codificado mais recente, segurado até saber se é o último (que fecha o fluxo).
    held: Option<Vec<u8>>,
    samples: u64,
    peaks: Vec<u16>,
    pub file: String,
    pub path: PathBuf,
}

/// Resultado da gravação, pronto para enviar.
pub struct Finished {
    pub file: String,
    pub size: u64,
    pub duration_secs: u32,
    pub waveform: Vec<u8>,
}

fn opus_head(pre_skip: u16) -> Vec<u8> {
    let mut h = b"OpusHead".to_vec();
    h.push(1); // versão
    h.push(1); // canais
    h.extend_from_slice(&pre_skip.to_le_bytes());
    h.extend_from_slice(&RATE.to_le_bytes());
    h.extend_from_slice(&0i16.to_le_bytes()); // ganho
    h.push(0); // mapeamento de canais
    h
}

fn opus_tags() -> Vec<u8> {
    let vendor = b"Ponte Messenger";
    let mut t = b"OpusTags".to_vec();
    t.extend_from_slice(&(vendor.len() as u32).to_le_bytes());
    t.extend_from_slice(vendor);
    t.extend_from_slice(&0u32.to_le_bytes());
    t
}

impl VoiceRecorder {
    pub fn start(dir: &Path, key: &MasterKey) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let file = hex::encode(rand::random::<[u8; 16]>());
        let path = dir.join(&file);
        let ef = EncFile::create(&path, key, &file).map_err(|e| e.to_string())?;
        let mut enc = opus::Encoder::new(RATE, opus::Channels::Mono, opus::Application::Voip)
            .map_err(|e| e.to_string())?;
        enc.set_bitrate(opus::Bitrate::Bits(32_000))
            .map_err(|e| e.to_string())?;
        let pre_skip = enc
            .get_lookahead()
            .ok()
            .and_then(|l| u16::try_from(l).ok())
            .unwrap_or(312);
        let mut out = PacketWriter::new(ef);
        let io = |e: std::io::Error| e.to_string();
        out.write_packet(opus_head(pre_skip), SERIAL, PacketWriteEndInfo::EndPage, 0)
            .map_err(io)?;
        out.write_packet(opus_tags(), SERIAL, PacketWriteEndInfo::EndPage, 0)
            .map_err(io)?;
        Ok(Self {
            enc,
            out,
            pre_skip,
            pending: Vec::with_capacity(FRAME * 8),
            held: None,
            samples: 0,
            peaks: vec![],
            file,
            path,
        })
    }

    /// Duração gravada até agora (segundos).
    pub fn seconds(&self) -> u64 {
        self.samples / u64::from(RATE)
    }

    fn flush_held(&mut self, last: bool) -> Result<(), String> {
        if let Some(p) = self.held.take() {
            let info = if last {
                PacketWriteEndInfo::EndStream
            } else {
                PacketWriteEndInfo::NormalPacket
            };
            // Posição em amostras de 48 kHz, contando o atraso inicial do codificador.
            let gp = u64::from(self.pre_skip) + self.samples;
            self.out
                .write_packet(p, SERIAL, info, gp)
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn encode_frame(&mut self, frame: &[i16]) -> Result<(), String> {
        let peak = frame.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
        self.peaks.push(peak);
        let mut buf = [0u8; 1500];
        let n = self
            .enc
            .encode(frame, &mut buf)
            .map_err(|e| e.to_string())?;
        self.flush_held(false)?;
        self.held = Some(buf[..n].to_vec());
        self.samples += frame.len() as u64;
        Ok(())
    }

    /// Acrescenta áudio. Passado o limite de duração, o resto é ignorado.
    pub fn push(&mut self, pcm: &[i16]) -> Result<(), String> {
        if self.seconds() >= MAX_SECS {
            return Ok(());
        }
        self.pending.extend_from_slice(pcm);
        while self.pending.len() >= FRAME {
            let frame: Vec<i16> = self.pending.drain(..FRAME).collect();
            self.encode_frame(&frame)?;
        }
        Ok(())
    }

    /// Fecha o arquivo (completa o último pacote com silêncio) e devolve duração e forma de onda.
    pub fn finish(mut self) -> Result<Finished, String> {
        if !self.pending.is_empty() {
            let mut frame = std::mem::take(&mut self.pending);
            let real = frame.len() as u64;
            frame.resize(FRAME, 0);
            self.encode_frame(&frame)?;
            // A posição final conta só as amostras reais (o silêncio de complemento é descartado na reprodução).
            self.samples = self.samples - FRAME as u64 + real;
        }
        self.flush_held(true)?;
        let ef = self.out.into_inner();
        ef.sync().map_err(|e| e.to_string())?;
        let size = ef.len().map_err(|e| e.to_string())?;
        Ok(Finished {
            file: self.file,
            size,
            duration_secs: u32::try_from(self.samples.div_ceil(u64::from(RATE)))
                .unwrap_or(u32::MAX),
            waveform: waveform(&self.peaks),
        })
    }

    /// Desiste: apaga o arquivo.
    pub fn discard(self) {
        let path = self.path.clone();
        drop(self);
        let _ = std::fs::remove_file(path);
    }
}

/// 64 valores de 0 a 100 (média dos picos em cada trecho, normalizada pelo maior).
pub fn waveform(peaks: &[u16]) -> Vec<u8> {
    if peaks.is_empty() {
        return vec![0; 64];
    }
    let buckets: Vec<f64> = (0..64)
        .map(|i| {
            let a = i * peaks.len() / 64;
            let b = ((i + 1) * peaks.len() / 64).max(a + 1).min(peaks.len());
            let s = &peaks[a.min(peaks.len() - 1)..b];
            s.iter().map(|&p| f64::from(p)).sum::<f64>() / s.len() as f64
        })
        .collect();
    let max = buckets.iter().cloned().fold(1.0, f64::max);
    buckets
        .iter()
        .map(|b| (b / max * 100.0).round() as u8)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn records_valid_ogg_opus_with_waveform() {
        let dir = std::env::temp_dir().join(format!("ponte-voice-{}", std::process::id()));
        let key = MasterKey::generate();
        let mut r = VoiceRecorder::start(&dir, &key).unwrap();
        // 2,01 s: um tom de 440 Hz que fica mais forte ao longo da gravação, em pedaços irregulares.
        let total = 96_480usize;
        let pcm: Vec<i16> = (0..total)
            .map(|i| {
                let amp = 2000.0 + 20000.0 * (i as f64 / total as f64);
                (amp * (2.0 * std::f64::consts::PI * 440.0 * i as f64 / 48_000.0).sin()) as i16
            })
            .collect();
        for chunk in pcm.chunks(4_801) {
            r.push(chunk).unwrap();
        }
        let f = r.finish().unwrap();
        assert_eq!(f.duration_secs, 3, "2,01 s arredonda para cima");
        assert_eq!(f.waveform.len(), 64);
        assert!(
            f.waveform[60] > f.waveform[2],
            "a forma de onda acompanha o volume"
        );

        // Relê (decifrando) e decodifica cada pacote com a libopus.
        let mut bytes = vec![];
        EncFile::open(&dir.join(&f.file), &key, &f.file)
            .unwrap()
            .read_to_end(&mut bytes)
            .unwrap();
        assert_eq!(bytes.len() as u64, f.size);
        assert_eq!(&bytes[..4], b"OggS");
        let mut rd = ogg::reading::PacketReader::new(std::io::Cursor::new(bytes));
        let head = rd.read_packet().unwrap().unwrap();
        assert!(head.data.starts_with(b"OpusHead"));
        assert!(
            rd.read_packet()
                .unwrap()
                .unwrap()
                .data
                .starts_with(b"OpusTags")
        );
        let mut dec = opus::Decoder::new(RATE, opus::Channels::Mono).unwrap();
        let (mut n, mut last_gp, mut out) = (0, 0, vec![0i16; FRAME]);
        while let Some(p) = rd.read_packet().unwrap() {
            assert_eq!(dec.decode(&p.data, &mut out, false).unwrap(), FRAME);
            n += 1;
            last_gp = p.absgp_page();
            if p.last_in_stream() {
                break;
            }
        }
        assert_eq!(n, total.div_ceil(FRAME));
        let pre = u64::from(u16::from_le_bytes([head.data[10], head.data[11]]));
        assert_eq!(
            last_gp,
            pre + total as u64,
            "posição final = atraso + amostras reais"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn waveform_is_normalized() {
        assert_eq!(waveform(&[]), vec![0; 64]);
        let w = waveform(&[100; 10]);
        assert!(w.iter().all(|&v| v == 100));
    }
}
