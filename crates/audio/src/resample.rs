//! Reamostragem contínua (em fluxo) para voz: entre a taxa do dispositivo (44,1/48 kHz…) e os 16 kHz da chamada.
//!
//! Interpolação linear com um filtro passa-baixa simples antes de reduzir a taxa (média móvel do tamanho da razão),
//! suficiente para voz em 16 kHz; o estado atravessa os blocos, sem cliques entre eles.

/// Reamostrador mono em fluxo.
pub struct Resampler {
    /// Quantas amostras de entrada por amostra de saída.
    step: f64,
    /// Posição fracionária da próxima saída, relativa a `prev`.
    pos: f64,
    prev: f32,
    /// Filtro anti-aliasing (média móvel) quando a taxa diminui.
    taps: usize,
    hist: Vec<f32>,
    hist_i: usize,
    hist_sum: f32,
}

impl Resampler {
    pub fn new(from_hz: u32, to_hz: u32) -> Self {
        let step = f64::from(from_hz) / f64::from(to_hz);
        let taps = if step > 1.0 { step.round() as usize } else { 1 };
        Self {
            step,
            pos: 0.0,
            prev: 0.0,
            taps: taps.max(1),
            hist: vec![0.0; taps.max(1)],
            hist_i: 0,
            hist_sum: 0.0,
        }
    }

    fn filter(&mut self, x: f32) -> f32 {
        if self.taps == 1 {
            return x;
        }
        self.hist_sum += x - self.hist[self.hist_i];
        self.hist[self.hist_i] = x;
        self.hist_i = (self.hist_i + 1) % self.taps;
        self.hist_sum / self.taps as f32
    }

    /// Processa um bloco de entrada e acrescenta as amostras de saída em `out`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<f32>) {
        for &raw in input {
            let cur = self.filter(raw);
            // Saídas entre `prev` (posição 0) e `cur` (posição 1).
            while self.pos <= 1.0 {
                let t = self.pos as f32;
                out.push(self.prev + (cur - self.prev) * t);
                self.pos += self.step;
            }
            self.pos -= 1.0;
            self.prev = cur;
        }
    }
}

/// `i16` → `f32` em [-1, 1).
pub fn to_f32(s: i16) -> f32 {
    f32::from(s) / 32768.0
}

/// `f32` → `i16`, saturando.
pub fn to_i16(s: f32) -> i16 {
    (s.clamp(-1.0, 1.0) * 32767.0).round() as i16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, rate: u32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (i as f32 * hz * std::f32::consts::TAU / rate as f32).sin() * 0.5)
            .collect()
    }

    #[test]
    fn keeps_length_and_tone_across_blocks() {
        // 1 s de 440 Hz a 48 kHz, em blocos irregulares → 16 kHz.
        let input = tone(440.0, 48_000, 48_000);
        let mut r = Resampler::new(48_000, 16_000);
        let mut out = vec![];
        for chunk in input.chunks(437) {
            r.process(chunk, &mut out);
        }
        assert!((out.len() as i64 - 16_000).abs() <= 2, "{}", out.len());
        // O tom continua lá: cruzamentos por zero ≈ 2 × 440 por segundo.
        let zc = out.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        assert!((438..=442).contains(&zc), "{zc}");
        // Sem estalos entre blocos: nenhuma diferença entre amostras vizinhas maior que a do próprio tom.
        let max_step = out
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0f32, f32::max);
        assert!(max_step < 0.1, "{max_step}");
    }

    #[test]
    fn upsamples_to_device_rate() {
        let input = tone(300.0, 16_000, 16_000);
        let mut r = Resampler::new(16_000, 44_100);
        let mut out = vec![];
        for chunk in input.chunks(160) {
            r.process(chunk, &mut out);
        }
        assert!((out.len() as i64 - 44_100).abs() <= 3, "{}", out.len());
    }

    #[test]
    fn sample_conversion_saturates() {
        assert_eq!(to_i16(2.0), 32767);
        assert_eq!(to_i16(-2.0), -32767);
        assert!((to_f32(16384) - 0.5).abs() < 1e-6);
    }
}
