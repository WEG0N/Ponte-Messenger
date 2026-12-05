//! Desfoque de fundo da câmera: um modelo de recorte de pessoa (o de selfie do MediaPipe, em ONNX; procedência em
//! `models/PROVENIENCIA.md`) marca onde está a pessoa, e o resto do quadro é trocado por uma versão borrada.
//!
//! O modelo roda numa thread própria, sobre uma cópia de 256 × 256 do quadro mais recente; a captura não espera por
//! ele e usa a máscara mais nova que houver (suavizada entre uma e outra, para não piscar). Enquanto a primeira máscara
//! não sai, o quadro inteiro vai borrado: o fundo nunca aparece sem querer. Tudo no computador; nada é enviado.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tract_onnx::prelude::*;

use crate::frame::Nv12;

/// O modelo, embutido no programa.
const MODEL: &[u8] = include_bytes!("../models/selfie_segmentation.onnx");
/// Lado da entrada e da saída do modelo.
const SIDE: usize = 256;
/// Redução do quadro antes de borrar (borrar pequeno e ampliar é muito mais barato e borra mais).
const DOWN: usize = 8;

type Plan = Arc<TypedRunnableModel>;

/// Carrega o modelo (algumas dezenas de ms).
fn load() -> TractResult<Plan> {
    // As formas intermediárias gravadas no arquivo usam um lote simbólico; com a entrada fixa em 1, elas atrapalham.
    tract_onnx::onnx()
        .with_ignore_value_info(true)
        .with_ignore_output_shapes(true)
        .model_for_read(&mut std::io::Cursor::new(MODEL))?
        .with_input_fact(0, f32::fact([1, 3, SIDE, SIDE]).into())?
        .into_optimized()?
        .into_runnable()
}

/// Roda o modelo sobre uma entrada RGB planar 0..1 (3 × 256 × 256) e devolve a chance de cada ponto ser a pessoa.
fn infer(plan: &Plan, rgb: Vec<f32>) -> TractResult<Vec<f32>> {
    let input = Tensor::from_shape(&[1, 3, SIDE, SIDE], &rgb)?;
    let out = plan.run(tvec!(input.into()))?;
    let view = out[0].to_plain_array_view::<f32>()?;
    Ok(view.iter().map(|v| v.clamp(0.0, 1.0)).collect())
}

/// Lado da imagem de entrada e da máscara de [`person_mask`].
pub const MASK_SIDE: usize = SIDE;

/// Recorte de pessoa numa foto (figurinha com o fundo recortado, D11): recebe a foto reduzida a 256 × 256 em RGB
/// (3 bytes por ponto, linha a linha) e devolve a máscara 256 × 256 (0 = fundo, 255 = pessoa). A borda é
/// apertada um pouco para o recorte não ficar com halo. Roda no computador.
pub fn person_mask(rgb: &[u8]) -> Result<Vec<u8>, String> {
    let n = SIDE * SIDE;
    if rgb.len() != 3 * n {
        return Err("imagem do recorte com tamanho errado".into());
    }
    let mut planar = vec![0.0; 3 * n];
    for (i, px) in rgb.as_chunks::<3>().0.iter().enumerate() {
        for (ch, v) in px.iter().enumerate() {
            planar[ch * n + i] = f32::from(*v) / 255.0;
        }
    }
    let plan = load().map_err(|e| e.to_string())?;
    let mask = infer(&plan, planar).map_err(|e| e.to_string())?;
    Ok(mask.into_iter().map(edge).collect())
}

/// Chance → opacidade, com a transição concentrada entre 0,3 e 0,7 (suave, sem serrilhado).
fn edge(p: f32) -> u8 {
    let t = ((p - 0.3) / 0.4).clamp(0.0, 1.0);
    (t * t * (3.0 - 2.0 * t) * 255.0).round() as u8
}

/// Cor (BT.601, faixa limitada, como o resto do vídeo) de um ponto do quadro, em 0..1.
fn rgb_at(f: &Nv12, x: usize, y: usize) -> [f32; 3] {
    let w = f.width as usize;
    let h = f.height as usize;
    let yv = f32::from(f.data[y * w + x]) - 16.0;
    let ci = w * h + (y / 2) * w + (x / 2) * 2;
    let u = f32::from(f.data[ci]) - 128.0;
    let v = f32::from(f.data[ci + 1]) - 128.0;
    let c = 1.164 * yv;
    [
        ((c + 1.596 * v) / 255.0).clamp(0.0, 1.0),
        ((c - 0.392 * u - 0.813 * v) / 255.0).clamp(0.0, 1.0),
        ((c + 2.017 * u) / 255.0).clamp(0.0, 1.0),
    ]
}

/// Entrada do modelo: o quadro reduzido para 256 × 256 (vizinho mais próximo), RGB planar.
fn model_input(f: &Nv12) -> Vec<f32> {
    let (w, h) = (f.width as usize, f.height as usize);
    let mut out = vec![0.0; 3 * SIDE * SIDE];
    for sy in 0..SIDE {
        let y = (sy * h + h / 2) / SIDE;
        for sx in 0..SIDE {
            let x = (sx * w + w / 2) / SIDE;
            let [r, g, b] = rgb_at(f, x.min(w - 1), y.min(h - 1));
            let i = sy * SIDE + sx;
            out[i] = r;
            out[SIDE * SIDE + i] = g;
            out[2 * SIDE * SIDE + i] = b;
        }
    }
    out
}

/// Plano pequeno (redução por média) e borrado (três passadas de caixa = quase gaussiano).
struct Small {
    w: usize,
    h: usize,
    px: Vec<f32>,
}

impl Small {
    /// Reduz um plano `w × h` (com `step` bytes entre amostras, `off` de deslocamento) por `k`.
    fn from_plane(data: &[u8], w: usize, h: usize, step: usize, off: usize, k: usize) -> Self {
        let (sw, sh) = ((w / k).max(1), (h / k).max(1));
        let mut px = vec![0.0; sw * sh];
        for sy in 0..sh {
            for sx in 0..sw {
                let mut sum = 0u32;
                let mut n = 0u32;
                for y in sy * k..((sy + 1) * k).min(h) {
                    for x in sx * k..((sx + 1) * k).min(w) {
                        sum += u32::from(data[(y * w + x) * step + off]);
                        n += 1;
                    }
                }
                px[sy * sw + sx] = sum as f32 / n.max(1) as f32;
            }
        }
        let mut s = Self { w: sw, h: sh, px };
        for _ in 0..3 {
            s.box_pass(2);
        }
        s
    }

    fn box_pass(&mut self, r: usize) {
        let (w, h) = (self.w, self.h);
        let mut tmp = vec![0.0; w * h];
        for y in 0..h {
            for x in 0..w {
                let (a, b) = (x.saturating_sub(r), (x + r).min(w - 1));
                let s: f32 = self.px[y * w + a..=y * w + b].iter().sum();
                tmp[y * w + x] = s / (b - a + 1) as f32;
            }
        }
        for y in 0..h {
            for x in 0..w {
                let (a, b) = (y.saturating_sub(r), (y + r).min(h - 1));
                let s: f32 = (a..=b).map(|yy| tmp[yy * w + x]).sum();
                self.px[y * w + x] = s / (b - a + 1) as f32;
            }
        }
    }

    /// Valor bilinear em coordenadas 0..1.
    fn at(&self, u: f32, v: f32) -> f32 {
        bilinear(&self.px, self.w, self.h, u, v)
    }
}

fn bilinear(px: &[f32], w: usize, h: usize, u: f32, v: f32) -> f32 {
    let x = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let y = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let top = px[y0 * w + x0] * (1.0 - fx) + px[y0 * w + x1] * fx;
    let bot = px[y1 * w + x0] * (1.0 - fx) + px[y1 * w + x1] * fx;
    top * (1.0 - fy) + bot * fy
}

/// Borda suave: abaixo de 0,3 é fundo, acima de 0,7 é pessoa.
fn soften(m: f32) -> f32 {
    let t = ((m - 0.3) / 0.4).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Mistura o quadro com a versão borrada conforme a máscara (`None`: tudo borrado).
fn compose(f: &mut Nv12, mask: Option<&[f32]>) {
    let (w, h) = (f.width as usize, f.height as usize);
    if w < 2 || h < 2 || f.data.len() < Nv12::len_for(f.width, f.height) {
        return;
    }
    let by = Small::from_plane(&f.data[..w * h], w, h, 1, 0, DOWN);
    let uv = &f.data[w * h..];
    let bu = Small::from_plane(uv, w / 2, h / 2, 2, 0, DOWN / 2);
    let bv = Small::from_plane(uv, w / 2, h / 2, 2, 1, DOWN / 2);
    let m = |u: f32, v: f32| mask.map_or(0.0, |m| soften(bilinear(m, SIDE, SIDE, u, v)));
    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let a = m(u, v);
            let i = y * w + x;
            f.data[i] = (f32::from(f.data[i]) * a + by.at(u, v) * (1.0 - a)).round() as u8;
        }
    }
    let (cw, ch) = (w / 2, h / 2);
    for y in 0..ch {
        let v = (y as f32 + 0.5) / ch as f32;
        for x in 0..cw {
            let u = (x as f32 + 0.5) / cw as f32;
            let a = m(u, v);
            let i = w * h + y * w + x * 2;
            f.data[i] = (f32::from(f.data[i]) * a + bu.at(u, v) * (1.0 - a)).round() as u8;
            f.data[i + 1] = (f32::from(f.data[i + 1]) * a + bv.at(u, v) * (1.0 - a)).round() as u8;
        }
    }
}

/// Estado compartilhado com a thread do modelo.
#[derive(Default)]
struct Shared {
    /// Entrada mais recente esperando o modelo (a anterior, se não foi usada, é descartada).
    input: Option<Vec<f32>>,
    /// Máscara mais recente (nenhuma se o modelo não carregou: aí o quadro vai todo borrado).
    mask: Option<Arc<Vec<f32>>>,
}

/// Desfoque de fundo de um fluxo de câmera.
pub struct BackgroundBlur {
    shared: Arc<(Mutex<Shared>, std::sync::Condvar)>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Máscara suavizada entre as que o modelo entrega.
    smooth: Option<Vec<f32>>,
    seen: Option<Arc<Vec<f32>>>,
}

fn guard(m: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl BackgroundBlur {
    pub fn new() -> Self {
        let shared: Arc<(Mutex<Shared>, std::sync::Condvar)> = Arc::default();
        let stop = Arc::new(AtomicBool::new(false));
        let (s2, st2) = (shared.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("ponte-desfoque".into())
            .spawn(move || worker(&s2, &st2))
            .ok();
        Self {
            shared,
            stop,
            thread,
            smooth: None,
            seen: None,
        }
    }

    /// Borra o fundo do quadro (no lugar).
    pub fn apply(&mut self, f: &mut Nv12) {
        let input = model_input(f);
        let mask = {
            let (m, cv) = &*self.shared;
            let mut g = guard(m);
            g.input = Some(input);
            cv.notify_one();
            g.mask.clone()
        };
        if let Some(m) = mask
            && !self.seen.as_ref().is_some_and(|s| Arc::ptr_eq(s, &m))
        {
            self.smooth = Some(match self.smooth.take() {
                Some(old) => old
                    .iter()
                    .zip(m.iter())
                    .map(|(a, b)| a * 0.4 + b * 0.6)
                    .collect(),
                None => m.to_vec(),
            });
            self.seen = Some(m);
        }
        compose(f, self.smooth.as_deref());
    }
}

impl Default for BackgroundBlur {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for BackgroundBlur {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.shared.1.notify_all();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn worker(shared: &(Mutex<Shared>, std::sync::Condvar), stop: &AtomicBool) {
    let plan = match load() {
        Ok(p) => p,
        Err(e) => {
            tracing::warn!(erro = %e, "modelo do desfoque de fundo não carregou; o quadro vai todo borrado");
            return;
        }
    };
    let (m, cv) = shared;
    while !stop.load(Ordering::Relaxed) {
        let input = {
            let mut g = guard(m);
            while g.input.is_none() && !stop.load(Ordering::Relaxed) {
                g = cv
                    .wait_timeout(g, std::time::Duration::from_millis(200))
                    .map(|(g, _)| g)
                    .unwrap_or_else(|p| p.into_inner().0);
            }
            g.input.take()
        };
        let Some(input) = input else { continue };
        match infer(&plan, input) {
            Ok(mask) => guard(m).mask = Some(Arc::new(mask)),
            Err(e) => tracing::debug!(erro = %e, "quadro sem máscara"),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn person_mask_checks_size_and_returns_a_mask() {
        assert!(super::person_mask(&[0; 10]).is_err());
        let m = super::person_mask(&vec![128; 3 * super::MASK_SIDE * super::MASK_SIDE]).unwrap();
        assert_eq!(m.len(), super::MASK_SIDE * super::MASK_SIDE);
        assert_eq!(
            (
                super::edge(0.0),
                super::edge(0.3),
                super::edge(0.7),
                super::edge(1.0)
            ),
            (0, 0, 255, 255)
        );
        assert!((127..=128).contains(&super::edge(0.5)));
    }

    use super::*;

    #[test]
    fn model_loads_and_gives_a_mask_of_the_right_size() {
        let plan = load().unwrap();
        let f = Nv12::pattern(640, 480, 0);
        let t = std::time::Instant::now();
        let mask = infer(&plan, model_input(&f)).unwrap();
        assert_eq!(mask.len(), SIDE * SIDE);
        assert!(mask.iter().all(|v| (0.0..=1.0).contains(v)));
        eprintln!("inferência: {:?}", t.elapsed());
    }

    /// Sem máscara, tudo borrado: um padrão listrado perde o contraste; com máscara cheia (pessoa em tudo), nada muda.
    #[test]
    fn without_mask_everything_is_blurred_and_full_mask_keeps_the_frame() {
        let mut f = Nv12::pattern(640, 480, 3);
        let orig = f.clone();
        compose(&mut f, None);
        let spread = |n: &Nv12| {
            let y = &n.data[..640 * 480];
            let mean = y.iter().map(|&v| f64::from(v)).sum::<f64>() / y.len() as f64;
            y.iter()
                .map(|&v| (f64::from(v) - mean).powi(2))
                .sum::<f64>()
                / y.len() as f64
        };
        assert!(spread(&f) < spread(&orig) / 2.0);
        let mut g = orig.clone();
        compose(&mut g, Some(&vec![1.0; SIDE * SIDE]));
        assert_eq!(g, orig);
    }
}
