//! Estimador do atraso entre o que saiu no alto-falante (referência) e o eco dele no microfone (ADR 0005).
//!
//! O cancelamento de eco do Windows falha com atraso de 120 ms ou mais, e o atraso informado pelo WASAPI erra
//! 9–42 ms. Por isso o atraso é medido pela correlação normalizada entre a referência e o microfone, em versões
//! a 4 kHz dos dois sinais (barato), e só é aceito quando o pico se destaca da média.

/// Taxa dos sinais de entrada.
const RATE: usize = 16_000;
/// Redução para a busca (16 kHz → 4 kHz).
const DECIM: usize = 4;
/// Janela analisada: 1,5 s.
const WINDOW: usize = RATE * 3 / 2;
/// Maior atraso procurado: 400 ms (Bluetooth chega a 250 ms).
pub const MAX_DELAY_MS: usize = 400;

pub struct DelayEstimator {
    far: Vec<f32>,
    mic: Vec<f32>,
    /// Último atraso aceito, em amostras a 16 kHz.
    current: Option<usize>,
}

impl Default for DelayEstimator {
    fn default() -> Self {
        Self::new()
    }
}

impl DelayEstimator {
    pub fn new() -> Self {
        Self {
            far: Vec::with_capacity(WINDOW + MAX_DELAY_MS * RATE / 1000),
            mic: Vec::with_capacity(WINDOW),
            current: None,
        }
    }

    /// Atraso aceito, em amostras a 16 kHz.
    pub fn delay(&self) -> Option<usize> {
        self.current
    }

    /// Acrescenta um quadro sincronizado de referência e microfone (mesmo instante, mesmo tamanho). Quando a janela
    /// enche, estima e recomeça. Devolve o novo atraso quando ele muda.
    pub fn push(&mut self, far: &[f32], mic: &[f32]) -> Option<usize> {
        let keep = WINDOW + MAX_DELAY_MS * RATE / 1000;
        self.far.extend_from_slice(far);
        self.mic.extend_from_slice(mic);
        if self.mic.len() < keep {
            return None;
        }
        let found = estimate(&self.far, &self.mic);
        self.far.clear();
        self.mic.clear();
        match found {
            Some(d) if self.current.is_none_or(|c| c.abs_diff(d) > RATE / 200) => {
                self.current = Some(d);
                Some(d)
            }
            _ => None,
        }
    }
}

fn decimate(x: &[f32]) -> Vec<f32> {
    x.as_chunks::<DECIM>()
        .0
        .iter()
        .map(|c| c.iter().sum::<f32>() / DECIM as f32)
        .collect()
}

/// Atraso de `mic` em relação a `far` (amostras a 16 kHz), ou `None` se não houver eco claro (silêncio, fone).
pub fn estimate(far: &[f32], mic: &[f32]) -> Option<usize> {
    let f = decimate(far);
    let m = decimate(mic);
    let max_lag = MAX_DELAY_MS * RATE / 1000 / DECIM;
    let n = m.len().saturating_sub(max_lag);
    if n < 400 {
        return None;
    }
    // Precisa haver som na referência para medir.
    let far_energy: f32 = f[..n].iter().map(|v| v * v).sum::<f32>() / n as f32;
    if far_energy < 1e-6 {
        return None;
    }
    let mut scores = Vec::with_capacity(max_lag + 1);
    for lag in 0..=max_lag {
        let (mut xy, mut xx, mut yy) = (0f32, 0f32, 0f32);
        for i in 0..n {
            let x = f[i];
            let y = m[i + lag];
            xy += x * y;
            xx += x * x;
            yy += y * y;
        }
        let c = if xx > 0.0 && yy > 0.0 {
            (xy / (xx * yy).sqrt()).abs()
        } else {
            0.0
        };
        scores.push(c);
    }
    let (best, peak) = scores
        .iter()
        .copied()
        .enumerate()
        .fold((0, 0f32), |a, (i, c)| if c > a.1 { (i, c) } else { a });
    let mean = scores.iter().sum::<f32>() / scores.len() as f32;
    // Pico claro: bem acima da média e com correlação razoável.
    (peak > 0.25 && peak > mean * 4.0).then_some(best * DECIM)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ruído pseudoaleatório com envelope de fala (rajadas), reproduzível.
    fn speechy(n: usize, seed: u64) -> Vec<f32> {
        let mut x = seed;
        (0..n)
            .map(|i| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                let noise = ((x >> 11) as f32 / (1u64 << 53) as f32) * 2.0 - 1.0;
                let env = if (i / 3200) % 3 == 2 { 0.05 } else { 0.6 };
                noise * env
            })
            .collect()
    }

    #[test]
    fn finds_bluetooth_like_delay_in_echo() {
        for delay_ms in [30usize, 120, 250] {
            let d = delay_ms * RATE / 1000;
            let total = WINDOW + MAX_DELAY_MS * RATE / 1000;
            let far = speechy(total, 7);
            let local = speechy(total, 99);
            // Microfone: eco atenuado e atrasado + voz local fraca.
            let mic: Vec<f32> = (0..total)
                .map(|i| if i >= d { far[i - d] * 0.3 } else { 0.0 } + local[i] * 0.05)
                .collect();
            let mut e = DelayEstimator::new();
            let mut got = None;
            for (fa, mi) in far.chunks(160).zip(mic.chunks(160)) {
                if let Some(v) = e.push(fa, mi) {
                    got = Some(v);
                }
            }
            let got = got.expect("achou o atraso");
            assert!(got.abs_diff(d) <= 8, "{delay_ms} ms: {got} vs {d}");
        }
    }

    #[test]
    fn no_echo_means_no_estimate() {
        let total = WINDOW + MAX_DELAY_MS * RATE / 1000;
        let far = speechy(total, 1);
        let mic = speechy(total, 2); // fone de ouvido: o microfone não ouve a referência
        assert!(estimate(&far, &mic).is_none());
        assert!(
            estimate(&vec![0.0; total], &mic).is_none(),
            "referência em silêncio"
        );
    }
}
