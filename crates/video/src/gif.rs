//! GIF → MP4 (Fase 14b, D04). O WhatsApp manda GIF como vídeo H.264 sem som, que toca em loop. Os quadros saem do
//! WIC do Windows (com a posição, o tempo e o descarte de cada quadro, compostos numa tela do tamanho do GIF); o
//! H.264 e o MP4, do Media Foundation. O MP4 passa por um arquivo temporário (o gravador de MP4 do Windows não
//! aceita fluxo em memória), apagado em seguida, inclusive se der erro; o GIF original já estava no disco.

use windows::Win32::Graphics::Imaging::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PropVariantClear};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Variant::{VT_UI1, VT_UI2};
use windows::core::HSTRING;

use crate::frame::Nv12;

type R<T> = windows::core::Result<T>;

/// Lado maior do vídeo gerado (o WhatsApp também reduz os GIFs).
pub const GIF_MAX_SIDE: u32 = 640;
/// Quadros e duração máximos aproveitados de um GIF.
pub const GIF_MAX_FRAMES: usize = 900;
pub const GIF_MAX_MS: u32 = 60_000;

/// O GIF convertido.
pub struct GifVideo {
    pub mp4: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u32,
}

fn invalid() -> windows::core::Error {
    windows::core::Error::from(windows::Win32::Foundation::E_INVALIDARG)
}

/// Lê um número da metadata do GIF (`None` se não houver).
fn meta_u16(r: &IWICMetadataQueryReader, name: &str) -> Option<u16> {
    let mut v = PROPVARIANT::default();
    // SAFETY: PROPVARIANT próprio, limpo depois da leitura; só lemos o campo do tipo informado em `vt`.
    unsafe {
        r.GetMetadataByName(&HSTRING::from(name), &mut v).ok()?;
        let inner = &v.Anonymous.Anonymous;
        let out = if inner.vt == VT_UI2 {
            Some(inner.Anonymous.uiVal)
        } else if inner.vt == VT_UI1 {
            Some(u16::from(inner.Anonymous.bVal))
        } else {
            None
        };
        let _ = PropVariantClear(&mut v);
        out
    }
}

/// Apaga o arquivo temporário ao sair, com ou sem erro.
struct TempFile(std::path::PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Converte um GIF (os bytes do arquivo) em MP4 H.264 sem som. Falha se não for GIF. `tmp`: arquivo de trabalho
/// (`.mp4`), apagado antes de voltar.
pub fn gif_to_mp4(gif: &[u8], tmp: &std::path::Path) -> R<GifVideo> {
    crate::mf::startup()?;
    // SAFETY: objetos COM do WIC e do Media Foundation usados nesta thread; buffers próprios, do tamanho declarado
    // em cada chamada; o fluxo de entrada vive enquanto `gif` vive (até o fim da função).
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let input = factory.CreateStream()?;
        input.InitializeFromMemory(gif)?;
        let dec = factory.CreateDecoderFromStream(
            &input,
            std::ptr::null(),
            WICDecodeMetadataCacheOnDemand,
        )?;
        if dec.GetContainerFormat()? != GUID_ContainerFormatGif {
            return Err(invalid());
        }
        let count = (dec.GetFrameCount()? as usize).min(GIF_MAX_FRAMES);
        if count == 0 {
            return Err(invalid());
        }
        // Tamanho da tela lógica do GIF; sem ele, o do primeiro quadro.
        let (mut cw, mut ch) = (0u32, 0u32);
        if let Ok(m) = dec.GetMetadataQueryReader() {
            cw = u32::from(meta_u16(&m, "/logscrdesc/Width").unwrap_or(0));
            ch = u32::from(meta_u16(&m, "/logscrdesc/Height").unwrap_or(0));
        }
        if cw == 0 || ch == 0 {
            dec.GetFrame(0)?.GetSize(&mut cw, &mut ch)?;
        }
        if cw == 0 || ch == 0 || cw > 4096 || ch > 4096 {
            return Err(invalid());
        }
        // Tamanho de saída: cabe em GIF_MAX_SIDE, pares (NV12) e pelo menos 64 px (o codificador recusa menos).
        let k = (f64::from(GIF_MAX_SIDE) / f64::from(cw.max(ch))).min(1.0);
        let k = k.max(64.0 / f64::from(cw.min(ch)));
        let even = |v: f64| ((v.round() as u32).max(2) + 1) & !1;
        let (ow, oh) = (even(f64::from(cw) * k), even(f64::from(ch) * k));

        let mut canvas = vec![0u8; (cw * ch * 4) as usize];
        let mut frames: Vec<(Nv12, i64)> = Vec::with_capacity(count);
        let mut total_ms = 0u32;
        for i in 0..count {
            let f = dec.GetFrame(i as u32)?;
            let (mut fw, mut fh) = (0u32, 0u32);
            f.GetSize(&mut fw, &mut fh)?;
            let (mut left, mut top, mut delay, mut disposal) = (0u32, 0u32, 10u16, 0u16);
            if let Ok(m) = f.GetMetadataQueryReader() {
                left = u32::from(meta_u16(&m, "/imgdesc/Left").unwrap_or(0));
                top = u32::from(meta_u16(&m, "/imgdesc/Top").unwrap_or(0));
                delay = meta_u16(&m, "/grctlext/Delay").unwrap_or(10);
                disposal = meta_u16(&m, "/grctlext/Disposal").unwrap_or(0);
            }
            // Como os navegadores: atrasos de 0 ou 1 centésimo viram 10 (100 ms).
            let delay_ms = if delay < 2 {
                100
            } else {
                u32::from(delay) * 10
            };
            let conv = factory.CreateFormatConverter()?;
            conv.Initialize(
                &f,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )?;
            let mut px = vec![0u8; (fw * fh * 4) as usize];
            conv.CopyPixels(std::ptr::null(), fw * 4, &mut px)?;
            let saved = (disposal == 3).then(|| canvas.clone());
            // Compõe o quadro na tela (pixels transparentes deixam o que já estava).
            for y in 0..fh {
                let cy = top + y;
                if cy >= ch {
                    break;
                }
                for x in 0..fw {
                    let cx = left + x;
                    if cx >= cw {
                        break;
                    }
                    let s = ((y * fw + x) * 4) as usize;
                    if px[s + 3] == 0 {
                        continue;
                    }
                    let d = ((cy * cw + cx) * 4) as usize;
                    canvas[d..d + 4].copy_from_slice(&px[s..s + 4]);
                }
            }
            // Fundo branco onde a tela é transparente, e reduz ao tamanho de saída.
            let mut flat = canvas.clone();
            for p in flat.as_chunks_mut::<4>().0 {
                let a = u32::from(p[3]);
                for c in &mut p[..3] {
                    *c = ((u32::from(*c) * a + 255 * (255 - a)) / 255) as u8;
                }
                p[3] = 255;
            }
            let bmp = factory.CreateBitmapFromMemory(
                cw,
                ch,
                &GUID_WICPixelFormat32bppBGRA,
                cw * 4,
                &flat,
            )?;
            let scaler = factory.CreateBitmapScaler()?;
            scaler.Initialize(&bmp, ow, oh, WICBitmapInterpolationModeFant)?;
            let mut out = vec![0u8; (ow * oh * 4) as usize];
            scaler.CopyPixels(std::ptr::null(), ow * 4, &mut out)?;
            frames.push((Nv12::from_bgra(ow, oh, &out), i64::from(delay_ms) * 10_000));
            total_ms = total_ms.saturating_add(delay_ms);
            // Descarte do quadro antes do próximo.
            match disposal {
                2 => {
                    for y in top..(top + fh).min(ch) {
                        for x in left..(left + fw).min(cw) {
                            let d = ((y * cw + x) * 4) as usize;
                            canvas[d..d + 4].fill(0);
                        }
                    }
                }
                3 => {
                    if let Some(s) = saved {
                        canvas = s;
                    }
                }
                _ => {}
            }
            if total_ms >= GIF_MAX_MS {
                break;
            }
        }

        // H.264 num MP4.
        let tmp = TempFile(tmp.to_path_buf());
        let _ = std::fs::remove_file(&tmp.0);
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 2)?;
        let attrs = attrs.ok_or_else(invalid)?;
        attrs.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
        attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 0)?;
        let url = HSTRING::from(tmp.0.as_os_str());
        let writer = MFCreateSinkWriterFromURL(&url, None, &attrs)?;
        let out_t = crate::mf::video_type(&MFVideoFormat_H264, ow, oh, 30)?;
        out_t.SetUINT32(&MF_MT_AVG_BITRATE, 1_500_000)?;
        let stream = writer.AddStream(&out_t)?;
        let in_t = crate::mf::video_type(&MFVideoFormat_NV12, ow, oh, 30)?;
        writer.SetInputMediaType(stream, &in_t, None)?;
        writer.BeginWriting()?;
        let mut t = 0i64;
        for (f, dur) in &frames {
            let s = crate::mf::sample_from(&f.data, t, *dur)?;
            writer.WriteSample(stream, &s)?;
            t += dur;
        }
        writer.Finalize()?;
        drop(writer);
        let mp4 = std::fs::read(&tmp.0).map_err(|_| invalid())?;
        Ok(GifVideo {
            mp4,
            width: ow,
            height: oh,
            duration_ms: total_ms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GIF de 3 quadros 2×2 (vermelho, verde, azul), 20 centésimos cada, montado à mão.
    fn tiny_gif() -> Vec<u8> {
        let mut g = b"GIF89a".to_vec();
        g.extend_from_slice(&[2, 0, 2, 0, 0xF1, 0, 0]); // tela 2×2, paleta global de 4 cores
        g.extend_from_slice(&[255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 255]);
        g.extend_from_slice(&[0x21, 0xFF, 11]); // repetir para sempre
        g.extend_from_slice(b"NETSCAPE2.0");
        g.extend_from_slice(&[3, 1, 0, 0, 0]);
        for color in 0u8..3 {
            g.extend_from_slice(&[0x21, 0xF9, 4, 0x04, 20, 0, 0, 0]); // 200 ms, descarte "não descartar"
            g.extend_from_slice(&[0x2C, 0, 0, 0, 0, 2, 0, 2, 0, 0]);
            // LZW com código mínimo 2: limpar, 4 pixels da cor, fim (cabe em 1 bloco).
            let codes = [
                4u16,
                u16::from(color),
                u16::from(color),
                u16::from(color),
                u16::from(color),
                5,
            ];
            let mut bits = 0u32;
            let mut n = 0u32;
            let mut out = vec![];
            let mut size = 3u32;
            let mut next = 6u32;
            for (i, c) in codes.iter().enumerate() {
                bits |= u32::from(*c) << n;
                n += size;
                while n >= 8 {
                    out.push((bits & 0xFF) as u8);
                    bits >>= 8;
                    n -= 8;
                }
                if i > 1 && i < codes.len() - 1 {
                    next += 1;
                    if next == (1 << size) && size < 12 {
                        size += 1;
                    }
                }
            }
            if n > 0 {
                out.push((bits & 0xFF) as u8);
            }
            g.push(2);
            g.push(out.len() as u8);
            g.extend_from_slice(&out);
            g.push(0);
        }
        g.push(0x3B);
        g
    }

    #[test]
    fn converts_a_gif_to_mp4() {
        let tmp = std::env::temp_dir().join(format!("ponte-gif-{}.mp4", std::process::id()));
        let v = gif_to_mp4(&tiny_gif(), &tmp).unwrap();
        assert!(!tmp.exists(), "o temporário é apagado");
        assert_eq!(v.duration_ms, 600);
        assert_eq!(
            (v.width, v.height),
            (64, 64),
            "GIF minúsculo é ampliado até 64 px"
        );
        assert_eq!(&v.mp4[4..8], b"ftyp", "começa como MP4");
        assert!(v.mp4.windows(4).any(|w| w == b"moov"));
    }

    #[test]
    fn refuses_what_is_not_gif() {
        let tmp = std::env::temp_dir().join("ponte-gif-x.mp4");
        assert!(gif_to_mp4(b"isto nao e um gif", &tmp).is_err());
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        assert!(gif_to_mp4(&png, &tmp).is_err());
    }
}
