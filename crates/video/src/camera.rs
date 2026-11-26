//! Câmera pelo Media Foundation (`IMFSourceReader`), com o processamento de vídeo do Windows convertendo para NV12 no
//! tamanho pedido.

use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::core::PWSTR;

use crate::frame::Nv12;

type R<T> = windows::core::Result<T>;

/// Câmera disponível.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CameraInfo {
    pub id: String,
    pub name: String,
}

fn devices() -> R<Vec<IMFActivate>> {
    crate::mf::startup()?;
    // SAFETY: enumeração documentada; o vetor devolvido pelo sistema é liberado com CoTaskMemFree.
    unsafe {
        let mut attrs = None;
        MFCreateAttributes(&mut attrs, 1)?;
        let attrs =
            attrs.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
        attrs.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )?;
        let mut ptr: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut n = 0u32;
        MFEnumDeviceSources(&attrs, &mut ptr, &mut n)?;
        let mut out = vec![];
        for i in 0..n as usize {
            if let Some(a) = (*ptr.add(i)).take() {
                out.push(a);
            }
        }
        CoTaskMemFree(Some(ptr.cast()));
        Ok(out)
    }
}

fn string_attr(a: &IMFActivate, key: &windows::core::GUID) -> Option<String> {
    // SAFETY: string alocada pelo sistema, liberada depois de copiada.
    unsafe {
        let mut p = PWSTR::null();
        let mut len = 0u32;
        a.GetAllocatedString(key, &mut p, &mut len).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        s
    }
}

/// Câmeras do computador.
pub fn list() -> Vec<CameraInfo> {
    devices()
        .unwrap_or_default()
        .iter()
        .filter_map(|a| {
            Some(CameraInfo {
                id: string_attr(a, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK)?,
                name: string_attr(a, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)
                    .unwrap_or_else(|| "Câmera".into()),
            })
        })
        .collect()
}

/// Câmera aberta, entregando NV12 em `w × h`.
pub struct Camera {
    reader: IMFSourceReader,
    source: IMFMediaSource,
    w: u32,
    h: u32,
}

impl Camera {
    /// Abre a câmera `id` (ou a primeira).
    pub fn open(id: Option<&str>, w: u32, h: u32, fps: u32) -> R<Self> {
        let all = devices()?;
        let pick = all
            .iter()
            .find(|a| {
                id.is_none_or(|i| {
                    string_attr(a, &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK)
                        .as_deref()
                        == Some(i)
                })
            })
            .or(all.first())
            .ok_or_else(|| windows::core::Error::from(MF_E_NOT_FOUND))?;
        // SAFETY: ativação e leitor documentados; o tipo pedido é NV12 com processamento avançado (escala e cor).
        unsafe {
            let source: IMFMediaSource = pick.ActivateObject()?;
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 2)?;
            let attrs = attrs
                .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
            attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            let reader = MFCreateSourceReaderFromMediaSource(&source, &attrs)?;
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            t.SetUINT64(&MF_MT_FRAME_SIZE, (u64::from(w) << 32) | u64::from(h))?;
            t.SetUINT64(&MF_MT_FRAME_RATE, (u64::from(fps) << 32) | 1)?;
            reader.SetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, None, &t)?;
            Ok(Self {
                reader,
                source,
                w,
                h,
            })
        }
    }

    /// Próximo quadro (bloqueia até a câmera entregar). `None` num intervalo sem quadro.
    pub fn read(&self) -> R<Option<Nv12>> {
        // SAFETY: leitura síncrona documentada; o buffer é travado só durante a cópia.
        unsafe {
            let mut flags = 0u32;
            let mut sample = None;
            self.reader.ReadSample(
                MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                0,
                None,
                Some(&mut flags),
                None,
                Some(&mut sample),
            )?;
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                return Err(windows::core::Error::from(MF_E_END_OF_STREAM));
            }
            let Some(s) = sample else { return Ok(None) };
            let buf = s.ConvertToContiguousBuffer()?;
            let mut p = std::ptr::null_mut();
            let mut len = 0u32;
            buf.Lock(&mut p, None, Some(&mut len))?;
            let bytes = std::slice::from_raw_parts(p, len as usize);
            let stride = (len as usize * 2 / 3) / self.h as usize;
            let f = Nv12::from_strided(self.w, self.h, stride.max(self.w as usize), self.h, bytes);
            buf.Unlock()?;
            Ok(f)
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        // SAFETY: desligar a fonte libera a câmera (a luz da câmera apaga).
        let _ = unsafe { self.source.Shutdown() };
    }
}
