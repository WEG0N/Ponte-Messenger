//! Codificador e decodificador H.264 do próprio Windows (Media Foundation), usados de forma síncrona numa thread.
//!
//! - **Codificação:** NV12 → H.264 Constrained Baseline (perfil das chamadas do WhatsApp), baixa latência, taxa
//!   constante, quadro-chave a cada `gop` quadros ou quando pedido. Cada saída é uma unidade de acesso Annex-B.
//! - **Decodificação:** unidades Annex-B → NV12, seguindo as mudanças de formato do fluxo.

use std::mem::ManuallyDrop;

use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::System::Variant::VARIANT;
use windows::core::{GUID, Interface};

use crate::frame::Nv12;

type R<T> = windows::core::Result<T>;

/// Liga o Media Foundation nesta thread (idempotente).
pub fn startup() -> R<()> {
    // SAFETY: inicialização documentada; chamar de novo só incrementa a contagem.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL)
    }
}

fn pack(a: u32, b: u32) -> u64 {
    (u64::from(a) << 32) | u64::from(b)
}

pub(crate) fn video_type(subtype: &GUID, w: u32, h: u32, fps: u32) -> R<IMFMediaType> {
    // SAFETY: atributos padrão de tipo de mídia.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, pack(w, h))?;
        t.SetUINT64(&MF_MT_FRAME_RATE, pack(fps, 1))?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack(1, 1))?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        Ok(t)
    }
}

pub(crate) fn sample_from(bytes: &[u8], time_100ns: i64, duration_100ns: i64) -> R<IMFSample> {
    // SAFETY: buffer próprio, travado só durante a cópia, com o tamanho alocado.
    unsafe {
        let buf = MFCreateMemoryBuffer(bytes.len() as u32)?;
        let mut p = std::ptr::null_mut();
        buf.Lock(&mut p, None, None)?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        buf.Unlock()?;
        buf.SetCurrentLength(bytes.len() as u32)?;
        let s = MFCreateSample()?;
        s.AddBuffer(&buf)?;
        s.SetSampleTime(time_100ns)?;
        s.SetSampleDuration(duration_100ns)?;
        Ok(s)
    }
}

fn sample_bytes(s: &IMFSample) -> R<Vec<u8>> {
    // SAFETY: lê só até o comprimento atual do buffer, travado durante a cópia.
    unsafe {
        let buf = s.ConvertToContiguousBuffer()?;
        let mut p = std::ptr::null_mut();
        let mut len = 0u32;
        buf.Lock(&mut p, None, Some(&mut len))?;
        let v = std::slice::from_raw_parts(p, len as usize).to_vec();
        buf.Unlock()?;
        Ok(v)
    }
}

/// Uma saída do transform: `Ok(None)` quando ele precisa de mais entrada; `Err(MF_E_TRANSFORM_STREAM_CHANGE)` passa adiante.
fn pull(t: &IMFTransform) -> R<Option<IMFSample>> {
    // SAFETY: segue o contrato de `ProcessOutput`: amostra nossa quando o transform não fornece a dele.
    unsafe {
        let info = t.GetOutputStreamInfo(0)?;
        let provides = info.dwFlags
            & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32
                | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0 as u32)
            != 0;
        let ours = if provides {
            None
        } else {
            let s = MFCreateSample()?;
            s.AddBuffer(&MFCreateMemoryBuffer(info.cbSize.max(1 << 20))?)?;
            Some(s)
        };
        let mut out = [MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: 0,
            pSample: ManuallyDrop::new(ours),
            dwStatus: 0,
            pEvents: ManuallyDrop::new(None),
        }];
        let mut status = 0u32;
        let r = t.ProcessOutput(0, &mut out, &mut status);
        let sample = ManuallyDrop::take(&mut out[0].pSample);
        drop(ManuallyDrop::take(&mut out[0].pEvents));
        match r {
            Ok(()) => Ok(sample),
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// Codificador H.264 em fluxo.
pub struct Encoder {
    mft: IMFTransform,
    codec: Option<ICodecAPI>,
    w: u32,
    h: u32,
    frame_100ns: i64,
    n: i64,
    params: crate::annexb::ParamSets,
}

impl Encoder {
    /// `kbps`: taxa alvo; `gop`: quadros entre quadros-chave.
    pub fn new(w: u32, h: u32, fps: u32, kbps: u32, gop: u32) -> R<Self> {
        startup()?;
        // SAFETY: criação e configuração do MFT documentadas; tipo de saída antes do de entrada, como o codificador exige.
        unsafe {
            let mft: IMFTransform =
                CoCreateInstance(&CLSID_MSH264EncoderMFT, None, CLSCTX_INPROC_SERVER)?;
            // Antes dos tipos de mídia: no Windows 11 o codificador ignora a baixa latência ligada depois deles e segura
            // 12 quadros (0,8 s a 15 fps).
            let codec: Option<ICodecAPI> = mft.cast().ok();
            if let Some(c) = &codec {
                let _ = c.SetValue(&CODECAPI_AVLowLatencyMode, &VARIANT::from(true));
                let _ = c.SetValue(&CODECAPI_AVEncMPVGOPSize, &VARIANT::from(gop));
                let _ = c.SetValue(
                    &CODECAPI_AVEncCommonRateControlMode,
                    &VARIANT::from(eAVEncCommonRateControlMode_CBR.0 as u32),
                );
                let _ = c.SetValue(&CODECAPI_AVEncMPVDefaultBPictureCount, &VARIANT::from(0u32));
            }
            let out = video_type(&MFVideoFormat_H264, w, h, fps)?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, kbps * 1000)?;
            out.SetUINT32(&MF_MT_MPEG2_LEVEL, eAVEncH264VLevel3_1.0 as u32)?;
            out.SetUINT32(
                &MF_MT_MPEG2_PROFILE,
                eAVEncH264VProfile_ConstrainedBase.0 as u32,
            )?;
            if mft.SetOutputType(0, &out, 0).is_err() {
                // Windows sem o perfil "Constrained Baseline" declarado: o "Baseline" do codificador é restrito.
                out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Base.0 as u32)?;
                mft.SetOutputType(0, &out, 0)?;
            }
            let inp = video_type(&MFVideoFormat_NV12, w, h, fps)?;
            mft.SetInputType(0, &inp, 0)?;
            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(Self {
                mft,
                codec,
                w,
                h,
                frame_100ns: 10_000_000 / i64::from(fps.max(1)),
                n: 0,
                params: crate::annexb::ParamSets::default(),
            })
        }
    }

    /// Pede um quadro-chave no próximo quadro (o outro lado perdeu pacotes ou acabou de entrar).
    pub fn force_keyframe(&self) {
        if let Some(c) = &self.codec {
            // SAFETY: propriedade documentada do codificador.
            let _ = unsafe { c.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32)) };
        }
    }

    /// Codifica um quadro; devolve as unidades de acesso prontas (normalmente uma; no começo, nenhuma).
    pub fn encode(&mut self, f: &Nv12) -> R<Vec<Vec<u8>>> {
        if f.width != self.w
            || f.height != self.h
            || f.data.len() < Nv12::len_for(f.width, f.height)
        {
            return Err(windows::core::Error::from(
                windows::Win32::Foundation::E_INVALIDARG,
            ));
        }
        let s = sample_from(&f.data, self.n * self.frame_100ns, self.frame_100ns)?;
        self.n += 1;
        // SAFETY: amostra válida, do tamanho do tipo de entrada.
        unsafe { self.mft.ProcessInput(0, &s, 0)? };
        let mut out = vec![];
        while let Some(o) = pull(&self.mft)? {
            out.push(self.params.fix(sample_bytes(&o)?));
        }
        Ok(out)
    }
}

/// Decodificador H.264 em fluxo.
pub struct Decoder {
    mft: IMFTransform,
    size: Option<(u32, u32, usize, u32)>,
}

impl Decoder {
    pub fn new() -> R<Self> {
        startup()?;
        // SAFETY: criação e configuração do MFT documentadas.
        unsafe {
            let mft: IMFTransform =
                CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)?;
            // Baixa latência: devolve cada quadro assim que decodificado (sem esperar reordenação).
            if let Ok(attrs) = mft.GetAttributes() {
                let _ = attrs.SetUINT32(&MF_LOW_LATENCY, 1);
            }
            if let Ok(c) = mft.cast::<ICodecAPI>() {
                let _ = c.SetValue(&CODECAPI_AVLowLatencyMode, &VARIANT::from(true));
            }
            let inp = MFCreateMediaType()?;
            inp.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            inp.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            mft.SetInputType(0, &inp, 0)?;
            let mut d = Self { mft, size: None };
            d.choose_nv12()?;
            d.mft
                .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            d.mft
                .ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(d)
        }
    }

    /// Escolhe NV12 entre as saídas oferecidas e lê tamanho, largura de linha e altura codificada.
    fn choose_nv12(&mut self) -> R<()> {
        // SAFETY: enumeração documentada dos tipos de saída.
        unsafe {
            let mut i = 0;
            loop {
                let t = self.mft.GetOutputAvailableType(0, i)?;
                if t.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_NV12 {
                    self.mft.SetOutputType(0, &t, 0)?;
                    self.size = Self::geometry(&t).ok();
                    return Ok(());
                }
                i += 1;
            }
        }
    }

    fn geometry(t: &IMFMediaType) -> R<(u32, u32, usize, u32)> {
        // SAFETY: leitura de atributos do tipo atual.
        unsafe {
            let fs = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
            let (cw, ch) = ((fs >> 32) as u32, fs as u32);
            let stride = t
                .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                .map_or(cw as usize, |s| (s as i32).unsigned_abs() as usize);
            // Área exibida (ex.: 1080 de 1088 codificadas).
            // Área exibida (ex.: 1080 de 1088 codificadas): MFVideoArea = {offsetX, offsetY, cx, cy}.
            let mut a = [0u8; 16];
            let mut n = 0u32;
            let (w, h) = match t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut a, Some(&mut n)) {
                Ok(()) if n == 16 => {
                    let w = i32::from_le_bytes([a[8], a[9], a[10], a[11]]) as u32;
                    let h = i32::from_le_bytes([a[12], a[13], a[14], a[15]]) as u32;
                    if w > 0 && h > 0 { (w, h) } else { (cw, ch) }
                }
                _ => (cw, ch),
            };
            Ok((w, h, stride.max(cw as usize), ch))
        }
    }

    /// Decodifica uma unidade de acesso; devolve os quadros prontos.
    pub fn decode(&mut self, au: &[u8], time_100ns: i64) -> R<Vec<Nv12>> {
        let s = sample_from(au, time_100ns, 0)?;
        // SAFETY: amostra válida com uma unidade de acesso.
        unsafe { self.mft.ProcessInput(0, &s, 0)? };
        let mut out = vec![];
        loop {
            match pull(&self.mft) {
                Ok(Some(o)) => {
                    let bytes = sample_bytes(&o)?;
                    if let Some((w, h, stride, coded)) = self.size {
                        // Largura de linha real pelo tamanho do buffer, quando o tipo não informa.
                        let stride = if bytes.len() >= stride * coded as usize * 3 / 2 {
                            stride
                        } else {
                            w as usize
                        };
                        if let Some(f) = Nv12::from_strided(w, h, stride, coded, &bytes) {
                            out.push(f);
                        }
                    }
                }
                Ok(None) => break,
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => self.choose_nv12()?,
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annexb::{is_keyframe, nal_type, nals};
    use crate::frame::luma_psnr;

    /// Quadros sintéticos codificados e decodificados de volta: estrutura H.264 certa e imagem fiel.
    #[test]
    fn encode_decode_roundtrip() {
        let (w, h, fps) = (640, 480, 15);
        let mut enc = Encoder::new(w, h, fps, 900, 30).expect("codificador H.264 do Windows");
        let mut dec = Decoder::new().expect("decodificador H.264 do Windows");
        let mut aus = vec![];
        let mut sent = vec![];
        for t in 0..45 {
            let f = Nv12::pattern(w, h, t);
            if t == 20 {
                enc.force_keyframe();
            }
            for au in enc.encode(&f).unwrap() {
                aus.push(au);
            }
            sent.push(f);
        }
        assert!(aus.len() >= 40, "{} unidades", aus.len());
        // O primeiro é quadro-chave com SPS e PPS; há outro quadro-chave depois (GOP de 30 / pedido).
        let first: Vec<u8> = nals(&aus[0]).iter().map(|n| nal_type(n)).collect();
        assert!(
            first.contains(&7) && first.contains(&8) && first.contains(&5),
            "{first:?}"
        );
        assert!(aus.iter().skip(1).any(|a| is_keyframe(a)));
        // Sem quadros B (baixa latência): nenhuma unidade com mais de um quadro.
        let mut decoded = vec![];
        for (i, au) in aus.iter().enumerate() {
            decoded.extend(dec.decode(au, i as i64 * 666_666).unwrap());
        }
        assert!(
            decoded.len() >= aus.len() - 3,
            "{} de {}",
            decoded.len(),
            aus.len()
        );
        let last = decoded.last().unwrap();
        assert_eq!((last.width, last.height), (w, h));
        // Compara o 10º decodificado com o 10º enviado.
        let psnr = luma_psnr(&sent[10], &decoded[10]);
        assert!(psnr > 28.0, "PSNR {psnr:.1} dB");
    }
}
