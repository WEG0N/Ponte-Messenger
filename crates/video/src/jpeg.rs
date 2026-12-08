//! Quadro → JPEG pelo WIC do Windows, para mostrar o vídeo na interface (WebView) sem codec no navegador.

use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, IStream, STATFLAG_NONAME, STREAM_SEEK_SET,
};

use crate::frame::Nv12;

type R<T> = windows::core::Result<T>;

/// Codificador JPEG reaproveitável (a fábrica do WIC é criada uma vez).
pub struct Jpeg {
    factory: IWICImagingFactory,
}

impl Jpeg {
    pub fn new() -> R<Self> {
        crate::mf::startup()?;
        // SAFETY: criação da fábrica do WIC documentada.
        let factory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
        Ok(Self { factory })
    }

    /// Codifica o quadro em JPEG.
    pub fn encode(&self, f: &Nv12) -> R<Vec<u8>> {
        self.encode_rotated(f, 0)
    }

    /// Codifica o quadro em JPEG depois de girá-lo `quarters` quartos de volta (anti-horário), para ficar em pé.
    pub fn encode_rotated(&self, f: &Nv12, quarters: u8) -> R<Vec<u8>> {
        let (bgr, width, height) =
            crate::frame::rotate_bgr(&f.to_bgr(), f.width, f.height, quarters);
        let stride = width * 3;
        // SAFETY: fluxo em memória e buffer de pixels próprios, do tamanho declarado; leitura do fluxo até o tamanho dele.
        unsafe {
            let stream: IStream = CreateStreamOnHGlobal(Default::default(), true)?;
            let enc = self
                .factory
                .CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
            enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            let mut props = None;
            enc.CreateNewFrame(&mut frame, &mut props)?;
            let frame = frame
                .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
            frame.Initialize(props.as_ref())?;
            frame.SetSize(width, height)?;
            let mut fmt = GUID_WICPixelFormat24bppBGR;
            frame.SetPixelFormat(&mut fmt)?;
            frame.WritePixels(height, stride, &bgr)?;
            frame.Commit()?;
            enc.Commit()?;
            let mut st = Default::default();
            stream.Stat(&mut st, STATFLAG_NONAME)?;
            let len = st.cbSize as usize;
            stream.Seek(0, STREAM_SEEK_SET, None)?;
            let mut out = vec![0u8; len];
            let mut read = 0u32;
            stream
                .Read(out.as_mut_ptr().cast(), len as u32, Some(&mut read))
                .ok()?;
            out.truncate(read as usize);
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_a_jpeg() {
        let j = Jpeg::new().unwrap();
        let img = j.encode(&Nv12::pattern(320, 240, 3)).unwrap();
        assert!(
            img.starts_with(&[0xFF, 0xD8]) && img.ends_with(&[0xFF, 0xD9]),
            "JPEG"
        );
        assert!(img.len() > 1_000 && img.len() < 100_000, "{}", img.len());
        // Em pé: um quadro 320x240 girado sai 240x320 (no cabeçalho SOF0 do JPEG: altura, largura).
        let r = j.encode_rotated(&Nv12::pattern(320, 240, 3), 1).unwrap();
        let sof = r.windows(2).position(|w| w == [0xFF, 0xC0]).expect("SOF0");
        let hw = |i: usize| u16::from_be_bytes([r[i], r[i + 1]]);
        assert_eq!((hw(sof + 5), hw(sof + 7)), (320, 240));
    }
}
