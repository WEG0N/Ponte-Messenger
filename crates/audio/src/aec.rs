//! Cancelamento de eco do Windows (Voice Capture DSP, `CLSID_CWMAudioAEC`) em **modo filtro**, em fluxo (ADR 0005).
//!
//! O Ponte entrega, a cada 10 ms, o microfone (fluxo 0) e a referência do que tocou no alto-falante (fluxo 1), já
//! alinhada pelo estimador de atraso, e recebe o microfone sem o eco. A 16 kHz mono PCM16. Constantes conferidas
//! em `wmcodecdsp.h` (Windows SDK 10.0.26100); o mesmo código foi medido no spike S3 (41–44 dB de eco removido).
//!
//! O objeto COM é criado e usado na mesma thread (a do processamento de áudio).

use std::cell::{Cell, UnsafeCell};
use std::mem::ManuallyDrop;

use windows::Win32::Foundation::{E_INVALIDARG, PROPERTYKEY};
use windows::Win32::Media::Audio::WAVEFORMATEX;
use windows::Win32::Media::DxMediaObjects::{
    DMO_MEDIA_TYPE, DMO_OUTPUT_DATA_BUFFER, DMO_OUTPUT_DATA_BUFFERF_INCOMPLETE, IMediaBuffer,
    IMediaBuffer_Impl, IMediaObject,
};
use windows::Win32::Media::MediaFoundation::CWMAudioAEC;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::{BOOL, GUID, Interface, implement};

/// Quadro de 10 ms a 16 kHz.
pub const FRAME: usize = 160;

// MFPKEY_WMAAECMA_* = { 6f52c567-0360-4bd2-9617-ccbf1421c939 }, PID_FIRST_USABLE (2) + n
const FMTID: GUID = GUID::from_u128(0x6f52c567_0360_4bd2_9617_ccbf1421c939);
const fn key(n: u32) -> PROPERTYKEY {
    PROPERTYKEY {
        fmtid: FMTID,
        pid: 2 + n,
    }
}
const SYSTEM_MODE: PROPERTYKEY = key(0);
const DMO_SOURCE_MODE: PROPERTYKEY = key(1);
const FEATURE_MODE: PROPERTYKEY = key(3);
const FEATR_ECHO_LENGTH: PROPERTYKEY = key(5);
const FEATR_NS: PROPERTYKEY = key(6);
const FEATR_AGC: PROPERTYKEY = key(7);
const SINGLE_CHANNEL_AEC: i32 = 0;

const MEDIATYPE_AUDIO: GUID = GUID::from_u128(0x73647561_0000_0010_8000_00aa00389b71);
const MEDIASUBTYPE_PCM: GUID = GUID::from_u128(0x00000001_0000_0010_8000_00aa00389b71);
const FORMAT_WAVEFORMATEX: GUID = GUID::from_u128(0x05589f81_c356_11ce_bf01_00aa0055595a);

#[implement(IMediaBuffer)]
struct Buf {
    data: UnsafeCell<Vec<u8>>,
    len: Cell<u32>,
}

impl IMediaBuffer_Impl for Buf_Impl {
    fn SetLength(&self, n: u32) -> windows::core::Result<()> {
        // SAFETY: o buffer só é acessado pela thread do DSP, um chamador por vez.
        if n as usize > unsafe { (*self.data.get()).len() } {
            return Err(E_INVALIDARG.into());
        }
        self.len.set(n);
        Ok(())
    }
    fn GetMaxLength(&self) -> windows::core::Result<u32> {
        // SAFETY: idem.
        Ok(unsafe { (*self.data.get()).len() } as u32)
    }
    fn GetBufferAndLength(&self, pp: *mut *mut u8, pl: *mut u32) -> windows::core::Result<()> {
        // SAFETY: ponteiros vindos do DSP; checados antes de escrever.
        unsafe {
            if !pp.is_null() {
                *pp = (*self.data.get()).as_mut_ptr();
            }
            if !pl.is_null() {
                *pl = self.len.get();
            }
        }
        Ok(())
    }
}

fn buffer(bytes: Vec<u8>, len: u32) -> IMediaBuffer {
    Buf {
        data: UnsafeCell::new(bytes),
        len: Cell::new(len),
    }
    .into()
}

fn bytes(v: &[i16]) -> Vec<u8> {
    v.iter().flat_map(|s| s.to_le_bytes()).collect()
}

/// Cancelador de eco em fluxo.
pub struct WinAec {
    dmo: IMediaObject,
    pending: Vec<i16>,
}

impl WinAec {
    /// Cria o DSP só com cancelamento de eco (sem supressão de ruído nem ganho automático, que mudam a voz),
    /// com cauda de eco de 512 ms (cobre 250 ms de atraso + a sala).
    pub fn new() -> windows::core::Result<Self> {
        // SAFETY: chamadas COM documentadas, com tipos e tamanhos conferidos no SDK; o objeto fica nesta thread.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let dmo: IMediaObject = CoCreateInstance(&CWMAudioAEC, None, CLSCTX_INPROC_SERVER)?;
            let props: IPropertyStore = dmo.cast()?;
            props.SetValue(&SYSTEM_MODE, &PROPVARIANT::from(SINGLE_CHANNEL_AEC))?;
            props.SetValue(&DMO_SOURCE_MODE, &PROPVARIANT::from(false))?;
            props.SetValue(&FEATURE_MODE, &PROPVARIANT::from(true))?;
            props.SetValue(&FEATR_NS, &PROPVARIANT::from(0i32))?;
            props.SetValue(&FEATR_AGC, &PROPVARIANT::from(false))?;
            props.SetValue(&FEATR_ECHO_LENGTH, &PROPVARIANT::from(512i32))?;
            let mut wf = WAVEFORMATEX {
                wFormatTag: 1, // WAVE_FORMAT_PCM
                nChannels: 1,
                nSamplesPerSec: 16_000,
                nAvgBytesPerSec: 32_000,
                nBlockAlign: 2,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            let mt = DMO_MEDIA_TYPE {
                majortype: MEDIATYPE_AUDIO,
                subtype: MEDIASUBTYPE_PCM,
                bFixedSizeSamples: BOOL(1),
                bTemporalCompression: BOOL(0),
                lSampleSize: 2,
                formattype: FORMAT_WAVEFORMATEX,
                pUnk: ManuallyDrop::new(None),
                cbFormat: std::mem::size_of::<WAVEFORMATEX>() as u32,
                pbFormat: &mut wf as *mut _ as *mut u8,
            };
            dmo.SetInputType(0, Some(&mt), 0)?; // microfone
            dmo.SetInputType(1, Some(&mt), 0)?; // referência (alto-falante)
            dmo.SetOutputType(0, Some(&mt), 0)?;
            dmo.AllocateStreamingResources()?;
            Ok(Self {
                dmo,
                pending: Vec::with_capacity(FRAME * 4),
            })
        }
    }

    /// Processa 10 ms de microfone com 10 ms de referência alinhada; devolve o que o DSP liberou (normalmente 10 ms;
    /// no começo, um pouco menos, por causa da latência interna).
    pub fn process(&mut self, mic: &[i16], far: &[i16]) -> windows::core::Result<Vec<i16>> {
        debug_assert_eq!(mic.len(), FRAME);
        debug_assert_eq!(far.len(), FRAME);
        let (m, f) = (bytes(mic), bytes(far));
        let (ml, fl) = (m.len() as u32, f.len() as u32);
        // SAFETY: buffers próprios, com o tamanho informado; a saída é lida só até o comprimento devolvido.
        unsafe {
            self.dmo.ProcessInput(0, &buffer(m, ml), 0, 0, 0)?;
            self.dmo.ProcessInput(1, &buffer(f, fl), 0, 0, 0)?;
            loop {
                let ob = buffer(vec![0u8; 8_192], 0);
                let mut odb = [DMO_OUTPUT_DATA_BUFFER {
                    pBuffer: ManuallyDrop::new(Some(ob.clone())),
                    dwStatus: 0,
                    rtTimestamp: 0,
                    rtTimelength: 0,
                }];
                let mut status = 0u32;
                let r = self.dmo.ProcessOutput(0, &mut odb, &mut status);
                let flags = odb[0].dwStatus;
                ManuallyDrop::drop(&mut odb[0].pBuffer);
                r?;
                let mut p = std::ptr::null_mut();
                let mut len = 0u32;
                ob.GetBufferAndLength(Some(&mut p), Some(&mut len))?;
                let out = std::slice::from_raw_parts(p, len as usize);
                self.pending.extend(
                    out.as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| i16::from_le_bytes(*c)),
                );
                if flags & (DMO_OUTPUT_DATA_BUFFERF_INCOMPLETE.0 as u32) == 0 {
                    break;
                }
            }
        }
        Ok(std::mem::take(&mut self.pending))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn speechy(n: usize, seed: u64) -> Vec<f32> {
        let mut x = seed;
        (0..n)
            .map(|i| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                let noise = ((x >> 11) as f32 / (1u64 << 53) as f32) * 2.0 - 1.0;
                // Rajadas como fala, com um tom para dar estrutura.
                let env = if (i / 3200) % 3 == 2 { 0.05 } else { 0.5 };
                (noise * 0.6 + (i as f32 * 0.09).sin() * 0.4) * env
            })
            .collect()
    }

    fn energy(x: &[i16]) -> f64 {
        x.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / x.len().max(1) as f64
    }

    /// Eco simulado (referência atenuada e atrasada 20 ms, já alinhada pelo estimador): o DSP remove a maior parte.
    #[test]
    fn removes_simulated_echo() {
        let n = 16_000 * 8;
        let far: Vec<i16> = speechy(n, 3)
            .iter()
            .map(|&v| crate::resample::to_i16(v))
            .collect();
        let delay = 320; // 20 ms
        let mic: Vec<i16> = (0..n)
            .map(|i| {
                if i >= delay {
                    (f32::from(far[i - delay]) * 0.4) as i16
                } else {
                    0
                }
            })
            .collect();
        let mut aec = WinAec::new().expect("DSP de eco do Windows");
        let mut out = vec![];
        for (m, f) in mic
            .as_chunks::<FRAME>()
            .0
            .iter()
            .zip(far.as_chunks::<FRAME>().0)
        {
            out.extend(aec.process(m, f).unwrap());
        }
        // Mede nos últimos 3 s (depois da convergência).
        let tail = 16_000 * 3;
        let before = energy(&mic[mic.len() - tail..]);
        let after = energy(&out[out.len().saturating_sub(tail)..]);
        let erle = 10.0 * (before / after.max(1.0)).log10();
        assert!(erle > 15.0, "eco removido: {erle:.1} dB");
    }
}
