//! Cancelamento de eco do próprio Windows: Voice Capture DSP (`CLSID_CWMAudioAEC`) em **modo filtro**.
//!
//! No modo filtro, a aplicação entrega os dois sinais (fluxo 0 = microfone, fluxo 1 = alto-falante/referência)
//! e recebe o microfone processado. Isso permite medir o AEC do Windows com exatamente os mesmos sinais e
//! métricas usados para o `sonora` e para o WebRTC C++.
//! Constantes conferidas em `wmcodecdsp.h` do Windows SDK 10.0.26100.

use std::cell::{Cell, UnsafeCell};
use std::mem::ManuallyDrop;
use std::time::Instant;

use windows::Win32::Foundation::{E_INVALIDARG, PROPERTYKEY};
use windows::Win32::Media::Audio::WAVEFORMATEX;
use windows::Win32::Media::DxMediaObjects::{
    DMO_MEDIA_TYPE, DMO_OUTPUT_DATA_BUFFER, DMO_OUTPUT_DATA_BUFFERF_INCOMPLETE, IMediaBuffer, IMediaBuffer_Impl,
    IMediaObject,
};
use windows::Win32::Media::MediaFoundation::CWMAudioAEC;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::core::{BOOL, GUID, Interface, implement};

const FRAME: usize = 160; // 10 ms a 16 kHz

// MFPKEY_WMAAECMA_* = { 6f52c567-0360-4bd2-9617-ccbf1421c939 }, PID_FIRST_USABLE (2) + n
const FMTID: GUID = GUID::from_u128(0x6f52c567_0360_4bd2_9617_ccbf1421c939);
const fn key(n: u32) -> PROPERTYKEY {
    PROPERTYKEY { fmtid: FMTID, pid: 2 + n }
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
        if n as usize > unsafe { (*self.data.get()).len() } {
            return Err(E_INVALIDARG.into());
        }
        self.len.set(n);
        Ok(())
    }
    fn GetMaxLength(&self) -> windows::core::Result<u32> {
        Ok(unsafe { (*self.data.get()).len() } as u32)
    }
    fn GetBufferAndLength(&self, pp: *mut *mut u8, pl: *mut u32) -> windows::core::Result<()> {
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
    Buf { data: UnsafeCell::new(bytes), len: Cell::new(len) }.into()
}

fn pcm16(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes()).collect()
}

#[derive(Clone, Copy)]
pub enum Mode {
    /// O que um app obtém sem ajustar nada (o DSP decide NS/AGC/eco).
    Default,
    /// Só AEC: NS e AGC desligados, cauda de eco de 512 ms (cobre atraso de 250 ms + sala).
    AecOnly,
}

/// Processa `mic` com referência `far`. Devolve (saída alinhada ao início, ms por quadro de 10 ms).
pub fn process(far: &[f32], mic: &[f32], mode: Mode) -> windows::core::Result<(Vec<f32>, f64)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let dmo: IMediaObject = CoCreateInstance(&CWMAudioAEC, None, CLSCTX_INPROC_SERVER)?;
        let props: IPropertyStore = dmo.cast()?;
        props.SetValue(&SYSTEM_MODE, &PROPVARIANT::from(SINGLE_CHANNEL_AEC))?;
        props.SetValue(&DMO_SOURCE_MODE, &PROPVARIANT::from(false))?;
        if let Mode::AecOnly = mode {
            props.SetValue(&FEATURE_MODE, &PROPVARIANT::from(true))?;
            props.SetValue(&FEATR_NS, &PROPVARIANT::from(0i32))?;
            props.SetValue(&FEATR_AGC, &PROPVARIANT::from(false))?;
            props.SetValue(&FEATR_ECHO_LENGTH, &PROPVARIANT::from(512i32))?;
        }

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
        dmo.SetInputType(1, Some(&mt), 0)?; // alto-falante (referência)
        dmo.SetOutputType(0, Some(&mt), 0)?;
        dmo.AllocateStreamingResources()?;

        let n = far.len().min(mic.len()) / FRAME * FRAME;
        let mut out: Vec<f32> = Vec::with_capacity(n);
        let cap = 32_000u32; // 1 s de folga por chamada de saída
        let t0 = Instant::now();
        for a in (0..n).step_by(FRAME) {
            let m = pcm16(&mic[a..a + FRAME]);
            let f = pcm16(&far[a..a + FRAME]);
            let (ml, fl) = (m.len() as u32, f.len() as u32);
            dmo.ProcessInput(0, &buffer(m, ml), 0, 0, 0)?;
            dmo.ProcessInput(1, &buffer(f, fl), 0, 0, 0)?;
            loop {
                let ob = buffer(vec![0u8; cap as usize], 0);
                let mut odb = [DMO_OUTPUT_DATA_BUFFER {
                    pBuffer: ManuallyDrop::new(Some(ob.clone())),
                    dwStatus: 0,
                    rtTimestamp: 0,
                    rtTimelength: 0,
                }];
                let mut status = 0u32;
                let r = dmo.ProcessOutput(0, &mut odb, &mut status);
                let flags = odb[0].dwStatus;
                ManuallyDrop::drop(&mut odb[0].pBuffer);
                r?;
                let mut p = std::ptr::null_mut();
                let mut len = 0u32;
                ob.GetBufferAndLength(Some(&mut p), Some(&mut len))?;
                let bytes = std::slice::from_raw_parts(p, len as usize);
                out.extend(bytes.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0));
                if flags & (DMO_OUTPUT_DATA_BUFFERF_INCOMPLETE.0 as u32) == 0 {
                    break;
                }
            }
        }
        let ms_per_frame = t0.elapsed().as_secs_f64() * 1000.0 / (n / FRAME) as f64;
        out.resize(n, 0.0);
        Ok((out, ms_per_frame))
    }
}
