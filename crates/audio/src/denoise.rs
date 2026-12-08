//! Supressão de ruído do microfone (ventilador, teclado, rua): RNNoise, pela nnnoiseless (Rust puro, BSD-3-Clause).
//!
//! Roda depois do cancelamento de eco (o cancelador precisa do sinal sem mexer; a supressão antes dele atrapalharia
//! a medida do eco). O RNNoise trabalha a 48 kHz em quadros de 10 ms (480 amostras); a chamada é a 16 kHz, então
//! cada quadro de 10 ms (160) sobe para 48 kHz, passa pelo modelo e desce de novo. Atraso somado: cerca de 10 ms.

use std::collections::VecDeque;

use nnnoiseless::DenoiseState;

use crate::resample::Resampler;

const RATE_NN: u32 = 48_000;

/// Supressor de ruído em fluxo, para amostras de 16 kHz.
pub struct Denoiser {
    state: Box<DenoiseState<'static>>,
    up: Resampler,
    down: Resampler,
    /// Entrada já a 48 kHz, esperando completar um quadro do modelo.
    in48: Vec<f32>,
    frame_out: Vec<f32>,
    back: Vec<f32>,
    /// Saída limpa a 16 kHz, ainda não entregue.
    out16: VecDeque<f32>,
    /// O primeiro quadro do modelo sai com transitório; é descartado.
    warm: bool,
}

impl Default for Denoiser {
    fn default() -> Self {
        Self::new()
    }
}

impl Denoiser {
    pub fn new() -> Self {
        Self {
            state: DenoiseState::new(),
            up: Resampler::new(crate::RATE, RATE_NN),
            down: Resampler::new(RATE_NN, crate::RATE),
            in48: Vec::with_capacity(DenoiseState::FRAME_SIZE * 2),
            frame_out: vec![0.0; DenoiseState::FRAME_SIZE],
            back: Vec::with_capacity(crate::STEP * 2),
            out16: VecDeque::with_capacity(crate::STEP * 4),
            warm: false,
        }
    }

    /// Limpa um bloco de 16 kHz e devolve outro do mesmo tamanho (com ~10 ms de atraso; no começo, silêncio).
    pub fn process(&mut self, input: &[i16]) -> Vec<i16> {
        // O modelo espera a escala de 16 bits (não -1..1).
        let raw: Vec<f32> = input.iter().map(|&s| f32::from(s)).collect();
        self.up.process(&raw, &mut self.in48);
        let n = DenoiseState::FRAME_SIZE;
        while self.in48.len() >= n {
            self.state
                .process_frame(&mut self.frame_out, &self.in48[..n]);
            self.in48.drain(..n);
            if !self.warm {
                self.warm = true;
                continue;
            }
            self.back.clear();
            self.down.process(&self.frame_out, &mut self.back);
            self.out16.extend(self.back.iter().copied());
        }
        // Nunca acumular atraso: se sobrar mais que dois quadros, descarta o mais antigo.
        let excess = self.out16.len().saturating_sub(crate::STEP * 3);
        self.out16.drain(..excess);
        (0..input.len())
            .map(|_| {
                self.out16
                    .pop_front()
                    .map_or(0, |v| v.round().clamp(-32768.0, 32767.0) as i16)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn energy(s: &[i16]) -> f64 {
        s.iter().map(|&v| f64::from(v) * f64::from(v)).sum::<f64>() / s.len().max(1) as f64
    }

    /// Amostras de um WAV PCM 16 bits mono (procura o bloco "data").
    fn wav16(path: &std::path::Path) -> Vec<i16> {
        let b = std::fs::read(path).unwrap();
        let mut i = 12;
        while i + 8 <= b.len() {
            let len = u32::from_le_bytes([b[i + 4], b[i + 5], b[i + 6], b[i + 7]]) as usize;
            if &b[i..i + 4] == b"data" {
                return b[i + 8..(i + 8 + len).min(b.len())]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| i16::from_le_bytes(*c))
                    .collect();
            }
            i += 8 + len + (len & 1);
        }
        panic!("WAV sem dados");
    }

    /// A voz passa: uma fala (16 kHz) sai com boa parte da energia, não vira silêncio.
    #[test]
    fn speech_passes() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../spikes/s3-aec/audio/near-maria.wav");
        let voice = wav16(&path);
        let mut d = Denoiser::new();
        let mut out = vec![];
        for block in voice.chunks(crate::STEP) {
            out.extend(d.process(block));
        }
        assert_eq!(out.len(), voice.len());
        let (a, b) = (energy(&voice), energy(&out));
        assert!(b > a * 0.3, "voz antes {a:.0}, depois {b:.0}");
    }

    /// Ruído branco constante (sem voz) sai bem mais baixo; o tamanho de cada bloco se mantém.
    #[test]
    fn steady_noise_is_reduced() {
        let mut d = Denoiser::new();
        let mut seed = 0x2545_f491_u32;
        let mut noise = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            ((seed % 4001) as i32 - 2000) as i16
        };
        let mut inp = vec![];
        let mut out = vec![];
        for _ in 0..300 {
            let block: Vec<i16> = (0..crate::STEP).map(|_| noise()).collect();
            let clean = d.process(&block);
            assert_eq!(clean.len(), block.len());
            inp.extend(block);
            out.extend(clean);
        }
        // Depois de o modelo se ajustar (último segundo).
        let tail = crate::RATE as usize;
        let (a, b) = (
            energy(&inp[inp.len() - tail..]),
            energy(&out[out.len() - tail..]),
        );
        assert!(b < a / 4.0, "ruído antes {a:.0}, depois {b:.0}");
    }
}
