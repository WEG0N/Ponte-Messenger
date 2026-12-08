//! Quadro de vídeo NV12 (Y em cheio + UV entrelaçado a meia resolução), conversão para BGR e medida de fidelidade.

/// Quadro NV12 compacto (sem preenchimento entre linhas): `w × h` de luma seguido de `w × h/2` de croma.
#[derive(Clone, PartialEq, Eq)]
pub struct Nv12 {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl std::fmt::Debug for Nv12 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Nv12({}x{})", self.width, self.height)
    }
}

impl Nv12 {
    pub fn len_for(width: u32, height: u32) -> usize {
        (width as usize) * (height as usize) * 3 / 2
    }

    /// Copia de um buffer com `stride` bytes por linha (o que decodificadores e câmeras entregam), cortando a altura
    /// codificada (ex.: 1088) para a exibida.
    pub fn from_strided(
        width: u32,
        height: u32,
        stride: usize,
        coded_height: u32,
        buf: &[u8],
    ) -> Option<Self> {
        let (w, h) = (width as usize, height as usize);
        let y_plane = stride * coded_height as usize;
        if stride < w || buf.len() < y_plane + stride * (h / 2) {
            return None;
        }
        let mut data = Vec::with_capacity(Self::len_for(width, height));
        for r in 0..h {
            data.extend_from_slice(&buf[r * stride..r * stride + w]);
        }
        for r in 0..h / 2 {
            let o = y_plane + r * stride;
            data.extend_from_slice(&buf[o..o + w]);
        }
        Some(Self {
            width,
            height,
            data,
        })
    }

    /// Quadro sintético de teste: degradê que se move com `t` e um quadrado claro (para medir codificação).
    pub fn pattern(width: u32, height: u32, t: u32) -> Self {
        let (w, h) = (width as usize, height as usize);
        let mut data = vec![0u8; Self::len_for(width, height)];
        for y in 0..h {
            for x in 0..w {
                let mut v = ((x + y + t as usize * 4) % 220) as u8 + 16;
                let (bx, by) = ((t as usize * 6) % w.max(1), h / 3);
                if x >= bx && x < bx + w / 6 && y >= by && y < by + h / 4 {
                    v = 230;
                }
                data[y * w + x] = v;
            }
        }
        for i in 0..(w * h / 2) {
            data[w * h + i] = if i % 2 == 0 { 100 } else { 160 };
        }
        Self {
            width,
            height,
            data,
        }
    }

    /// BGRA 32 bits compacto (de cima para baixo) → NV12 (BT.601, faixa limitada). Croma pela média de 2×2.
    pub fn from_bgra(width: u32, height: u32, bgra: &[u8]) -> Self {
        let (w, h) = (width as usize & !1, height as usize & !1);
        let mut data = vec![0u8; w * h * 3 / 2];
        let px = |x: usize, y: usize| {
            let o = (y * width as usize + x) * 4;
            (
                f32::from(bgra[o + 2]),
                f32::from(bgra[o + 1]),
                f32::from(bgra[o]),
            )
        };
        for y in 0..h {
            for x in 0..w {
                let (r, g, b) = px(x, y);
                data[y * w + x] = (16.0 + 0.257 * r + 0.504 * g + 0.098 * b).round() as u8;
            }
        }
        for y in (0..h).step_by(2) {
            for x in (0..w).step_by(2) {
                let (mut r, mut g, mut b) = (0.0, 0.0, 0.0);
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (pr, pg, pb) = px(x + dx, y + dy);
                    (r, g, b) = (r + pr / 4.0, g + pg / 4.0, b + pb / 4.0);
                }
                let o = w * h + (y / 2) * w + x;
                data[o] = (128.0 - 0.148 * r - 0.291 * g + 0.439 * b)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                data[o + 1] = (128.0 + 0.439 * r - 0.368 * g - 0.071 * b)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
        }
        Self {
            width: w as u32,
            height: h as u32,
            data,
        }
    }

    /// NV12 → BGR 24 bits (BT.601, faixa limitada), para o JPEG.
    pub fn to_bgr(&self) -> Vec<u8> {
        let (w, h) = (self.width as usize, self.height as usize);
        let mut out = vec![0u8; w * h * 3];
        let uv = &self.data[w * h..];
        for y in 0..h {
            for x in 0..w {
                let yy = f32::from(self.data[y * w + x]) - 16.0;
                let i = (y / 2) * w + (x / 2) * 2;
                let u = f32::from(uv[i]) - 128.0;
                let v = f32::from(uv[i + 1]) - 128.0;
                let c = 1.164 * yy;
                let r = c + 1.596 * v;
                let g = c - 0.392 * u - 0.813 * v;
                let b = c + 2.017 * u;
                let o = (y * w + x) * 3;
                out[o] = b.clamp(0.0, 255.0) as u8;
                out[o + 1] = g.clamp(0.0, 255.0) as u8;
                out[o + 2] = r.clamp(0.0, 255.0) as u8;
            }
        }
        out
    }
}

/// Gira uma imagem BGR 24 bits em `quarters` quartos de volta no sentido anti-horário (0 a 3; o resto da divisão
/// por 4). Devolve os pixels e a nova largura e altura.
pub fn rotate_bgr(bgr: &[u8], width: u32, height: u32, quarters: u8) -> (Vec<u8>, u32, u32) {
    let (w, h) = (width as usize, height as usize);
    let q = quarters % 4;
    if q == 0 {
        return (bgr.to_vec(), width, height);
    }
    let mut out = vec![0u8; w * h * 3];
    let (nw, nh) = if q == 2 { (w, h) } else { (h, w) };
    for ny in 0..nh {
        for nx in 0..nw {
            // De onde vem cada pixel da imagem girada.
            let (x, y) = match q {
                1 => (w - 1 - ny, nx),
                2 => (w - 1 - nx, h - 1 - ny),
                _ => (ny, h - 1 - nx),
            };
            let (s, d) = ((y * w + x) * 3, (ny * nw + nx) * 3);
            out[d..d + 3].copy_from_slice(&bgr[s..s + 3]);
        }
    }
    (out, nw as u32, nh as u32)
}

/// PSNR (dB) da luma entre dois quadros do mesmo tamanho.
pub fn luma_psnr(a: &Nv12, b: &Nv12) -> f64 {
    let n = (a.width * a.height) as usize;
    let mse: f64 = a.data[..n]
        .iter()
        .zip(&b.data[..n])
        .map(|(&x, &y)| (f64::from(x) - f64::from(y)).powi(2))
        .sum::<f64>()
        / n as f64;
    if mse == 0.0 {
        return 99.0;
    }
    10.0 * (255.0f64 * 255.0 / mse).log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Os quatro giros de uma imagem 3x2 com pixels distintos (cada pixel BGR = o número dele, repetido).
    #[test]
    fn rotates_quarter_turns() {
        // 0 1 2
        // 3 4 5
        let img: Vec<u8> = (0u8..6).flat_map(|v| [v, v, v]).collect();
        let px = |b: &[u8]| b.chunks(3).map(|c| c[0]).collect::<Vec<_>>();
        assert_eq!(rotate_bgr(&img, 3, 2, 0), (img.clone(), 3, 2));
        // Anti-horário: a coluna da direita vira a linha de cima.
        let (a, w, h) = rotate_bgr(&img, 3, 2, 1);
        assert_eq!((px(&a), w, h), (vec![2, 5, 1, 4, 0, 3], 2, 3));
        let (b, w, h) = rotate_bgr(&img, 3, 2, 2);
        assert_eq!((px(&b), w, h), (vec![5, 4, 3, 2, 1, 0], 3, 2));
        // Horário: a coluna da esquerda vira a linha de cima, de baixo para cima.
        let (c, w, h) = rotate_bgr(&img, 3, 2, 3);
        assert_eq!((px(&c), w, h), (vec![3, 0, 4, 1, 5, 2], 2, 3));
        // Uma volta inteira devolve a original.
        let (d, w, h) = rotate_bgr(&a, 2, 3, 3);
        assert_eq!((d, w, h), (img, 3, 2));
    }

    #[test]
    fn bgra_roundtrip_keeps_colors() {
        // Quatro faixas de cor (vermelho, verde, azul, cinza); a volta para BGR fica perto do original.
        let (w, h) = (64u32, 16u32);
        let colors = [(0u8, 0u8, 220u8), (0, 200, 0), (210, 0, 0), (128, 128, 128)];
        let mut bgra = vec![0u8; (w * h * 4) as usize];
        for y in 0..h as usize {
            for x in 0..w as usize {
                let (b, g, r) = colors[x / 16];
                let o = (y * w as usize + x) * 4;
                bgra[o..o + 4].copy_from_slice(&[b, g, r, 255]);
            }
        }
        let f = Nv12::from_bgra(w, h, &bgra);
        assert_eq!(
            (f.width, f.height, f.data.len()),
            (w, h, Nv12::len_for(w, h))
        );
        let back = f.to_bgr();
        for (i, &(b, g, r)) in colors.iter().enumerate() {
            let o = (8 * w as usize + i * 16 + 8) * 3;
            for (got, want) in back[o..o + 3].iter().zip([b, g, r]) {
                assert!(
                    (i32::from(*got) - i32::from(want)).abs() <= 6,
                    "faixa {i}: {got} vs {want}"
                );
            }
        }
        // Largura ímpar: corta para par.
        let odd = Nv12::from_bgra(5, 3, &[0u8; 5 * 3 * 4]);
        assert_eq!((odd.width, odd.height), (4, 2));
    }

    #[test]
    fn strided_copy_and_bgr() {
        let f = Nv12::pattern(32, 16, 0);
        // Simula um buffer com 48 bytes por linha e altura codificada 32.
        let (stride, coded) = (48usize, 32u32);
        let mut buf = vec![0u8; stride * coded as usize * 3 / 2];
        for r in 0..16 {
            buf[r * stride..r * stride + 32].copy_from_slice(&f.data[r * 32..r * 32 + 32]);
        }
        for r in 0..8 {
            let o = stride * coded as usize + r * stride;
            buf[o..o + 32].copy_from_slice(&f.data[32 * 16 + r * 32..32 * 16 + r * 32 + 32]);
        }
        let back = Nv12::from_strided(32, 16, stride, coded, &buf).unwrap();
        assert_eq!(back, f);
        assert_eq!(f.to_bgr().len(), 32 * 16 * 3);
        assert!(luma_psnr(&f, &back) > 90.0);
        assert!(
            Nv12::from_strided(32, 16, 16, 16, &buf).is_none(),
            "stride menor que a largura"
        );
    }
}
