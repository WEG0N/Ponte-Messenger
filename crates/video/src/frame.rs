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
