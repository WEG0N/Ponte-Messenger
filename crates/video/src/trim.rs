//! Cortar vídeo antes de enviar (0.1.14). O Media Foundation do Windows lê o vídeo (decodificado em NV12 e o som em
//! PCM), o trecho escolhido é regravado em H.264 + AAC num MP4, com o corte no quadro exato e o som opcional. Vídeos
//! grandes saem reduzidos (lado maior até [`TRIM_MAX_SIDE`]), como o WhatsApp faz. Tudo neste computador.

use std::path::Path;

use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Variant::VT_I8;
use windows::core::{GUID, HSTRING};

type R<T> = windows::core::Result<T>;

/// Lado maior do vídeo cortado.
pub const TRIM_MAX_SIDE: u32 = 1280;

/// O trecho a manter, em milissegundos, e se o som vai junto.
#[derive(Clone, Copy, Debug)]
pub struct TrimOpts {
    pub start_ms: u64,
    pub end_ms: u64,
    pub mute: bool,
}

/// O vídeo gravado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Trimmed {
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub has_audio: bool,
}

fn invalid() -> windows::core::Error {
    windows::core::Error::from(windows::Win32::Foundation::E_INVALIDARG)
}

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const ALL: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const ANY: u32 = MF_SOURCE_READER_ANY_STREAM.0 as u32;

fn unpack(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

/// Tamanho de saída: o lado maior até `max`, dimensões pares.
pub fn output_size(w: u32, h: u32, max: u32) -> (u32, u32) {
    let k = (f64::from(max) / f64::from(w.max(h).max(1))).min(1.0);
    let even = |v: f64| ((v.round() as u32) & !1).max(2);
    (even(f64::from(w) * k), even(f64::from(h) * k))
}

fn pcm_type(rate: u32) -> R<IMFMediaType> {
    // SAFETY: atributos padrão de tipo de mídia de áudio.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
        t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate * 4)?;
        Ok(t)
    }
}

fn aac_type(rate: u32) -> R<IMFMediaType> {
    // SAFETY: atributos padrão do codificador AAC do Windows (128 kbit/s, estéreo).
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 16_000)?;
        t.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
        Ok(t)
    }
}

/// Corta `input` (qualquer vídeo que o Windows saiba abrir) para `output` (MP4).
pub fn trim(input: &Path, output: &Path, o: TrimOpts) -> R<Trimmed> {
    if o.end_ms <= o.start_ms {
        return Err(invalid());
    }
    crate::mf::startup()?;
    let _ = std::fs::remove_file(output);
    let start = o.start_ms as i64 * 10_000;
    let end = o.end_ms as i64 * 10_000;
    // SAFETY: objetos COM do Media Foundation usados só nesta thread; PROPVARIANT montado com o tipo que declara.
    unsafe {
        let mut a = None;
        MFCreateAttributes(&mut a, 1)?;
        let a = a.ok_or_else(invalid)?;
        // Converte a cor e redimensiona no próprio leitor.
        a.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(input.as_os_str()), &a)?;
        reader.SetStreamSelection(ALL, false)?;
        reader.SetStreamSelection(VIDEO, true)?;

        let native = reader.GetNativeMediaType(VIDEO, 0)?;
        let (w, h) = unpack(native.GetUINT64(&MF_MT_FRAME_SIZE)?);
        let (num, den) = native
            .GetUINT64(&MF_MT_FRAME_RATE)
            .map(unpack)
            .unwrap_or((30, 1));
        let fps = num.checked_div(den).map_or(30, |f| f.clamp(1, 60));
        let rotation = native.GetUINT32(&MF_MT_VIDEO_ROTATION).ok();
        let (ow, oh) = output_size(w, h, TRIM_MAX_SIDE);
        let vin = crate::mf::video_type(&MFVideoFormat_NV12, ow, oh, fps)?;
        reader.SetCurrentMediaType(VIDEO, None, &vin)?;

        // Som: PCM estéreo a 48 kHz (ou 44,1), que o codificador AAC aceita.
        let mut rate = 0;
        if !o.mute && reader.GetNativeMediaType(AUDIO, 0).is_ok() {
            reader.SetStreamSelection(AUDIO, true)?;
            for r in [48_000, 44_100] {
                if reader
                    .SetCurrentMediaType(AUDIO, None, &pcm_type(r)?)
                    .is_ok()
                {
                    rate = r;
                    break;
                }
            }
            if rate == 0 {
                reader.SetStreamSelection(AUDIO, false)?;
            }
        }
        let has_audio = rate != 0;

        if start > 0 {
            let mut pv = PROPVARIANT::default();
            (*pv.Anonymous.Anonymous).vt = VT_I8;
            (*pv.Anonymous.Anonymous).Anonymous.hVal = start;
            reader.SetCurrentPosition(&GUID::zeroed(), &pv)?;
        }

        let mut wa = None;
        MFCreateAttributes(&mut wa, 2)?;
        let wa = wa.ok_or_else(invalid)?;
        wa.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
        wa.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(output.as_os_str()), None, &wa)?;
        let vout = crate::mf::video_type(&MFVideoFormat_H264, ow, oh, fps)?;
        // ~0,1 bit por pixel por quadro: 720p a 30 fps ≈ 2,8 Mbit/s.
        let bitrate =
            (u64::from(ow) * u64::from(oh) * u64::from(fps) / 10).clamp(600_000, 4_000_000);
        vout.SetUINT32(&MF_MT_AVG_BITRATE, bitrate as u32)?;
        if let Some(r) = rotation {
            vout.SetUINT32(&MF_MT_VIDEO_ROTATION, r)?;
        }
        let vs = writer.AddStream(&vout)?;
        writer.SetInputMediaType(vs, &vin, None)?;
        let as_ = if has_audio {
            let s = writer.AddStream(&aac_type(rate)?)?;
            writer.SetInputMediaType(s, &pcm_type(rate)?, None)?;
            Some(s)
        } else {
            None
        };
        writer.BeginWriting()?;

        // Qual fluxo do leitor é o vídeo (o índice real, não a constante "primeiro vídeo").
        let mut video_idx: Option<u32> = None;
        let (mut video_done, mut audio_done) = (false, !has_audio);
        let mut last_ms = 0i64;
        let mut wrote_video = false;
        while !(video_done && audio_done) {
            let (mut idx, mut flags, mut ts) = (0u32, 0u32, 0i64);
            let mut sample = None;
            reader.ReadSample(
                ANY,
                0,
                Some(&mut idx),
                Some(&mut flags),
                Some(&mut ts),
                Some(&mut sample),
            )?;
            let is_video = match video_idx {
                Some(v) => v == idx,
                None => {
                    let v = reader
                        .GetCurrentMediaType(idx)
                        .and_then(|t| t.GetGUID(&MF_MT_MAJOR_TYPE))
                        .is_ok_and(|g| g == MFMediaType_Video);
                    if v {
                        video_idx = Some(idx);
                    }
                    v
                }
            };
            let finished = |is_video: bool, v: &mut bool, a: &mut bool| {
                if is_video {
                    *v = true;
                } else {
                    *a = true;
                }
            };
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                finished(is_video, &mut video_done, &mut audio_done);
                continue;
            }
            if flags & MF_SOURCE_READERF_ERROR.0 as u32 != 0 {
                return Err(invalid());
            }
            let Some(s) = sample else { continue };
            if ts < start {
                continue;
            }
            if ts >= end {
                finished(is_video, &mut video_done, &mut audio_done);
                let _ = reader.SetStreamSelection(idx, false);
                continue;
            }
            s.SetSampleTime(ts - start)?;
            let stream = if is_video {
                vs
            } else {
                as_.ok_or_else(invalid)?
            };
            writer.WriteSample(stream, &s)?;
            if is_video {
                wrote_video = true;
            }
            let dur = s.GetSampleDuration().unwrap_or(0);
            last_ms = last_ms.max((ts - start + dur) / 10_000);
        }
        if !wrote_video {
            return Err(invalid());
        }
        writer.Finalize()?;
        Ok(Trimmed {
            width: ow,
            height: oh,
            duration_ms: last_ms.max(0) as u64,
            has_audio,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::Nv12;

    #[test]
    fn output_size_keeps_proportion_and_even_sides() {
        assert_eq!(output_size(1920, 1080, 1280), (1280, 720));
        assert_eq!(output_size(1080, 1920, 1280), (720, 1280));
        assert_eq!(output_size(641, 361, 1280), (640, 360));
        assert_eq!(output_size(0, 0, 1280), (2, 2));
    }

    /// MP4 de teste: `secs` segundos de vídeo 320×240 a 30 fps e um tom estéreo a 48 kHz.
    fn make_mp4(path: &Path, secs: u32) {
        crate::mf::startup().unwrap();
        // SAFETY: como em `trim`, objetos usados só nesta thread.
        unsafe {
            let mut wa = None;
            MFCreateAttributes(&mut wa, 1).unwrap();
            let wa = wa.unwrap();
            wa.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)
                .unwrap();
            let _ = std::fs::remove_file(path);
            let writer =
                MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, &wa).unwrap();
            let vout = crate::mf::video_type(&MFVideoFormat_H264, 320, 240, 30).unwrap();
            vout.SetUINT32(&MF_MT_AVG_BITRATE, 500_000).unwrap();
            let vs = writer.AddStream(&vout).unwrap();
            writer
                .SetInputMediaType(
                    vs,
                    &crate::mf::video_type(&MFVideoFormat_NV12, 320, 240, 30).unwrap(),
                    None,
                )
                .unwrap();
            let as_ = writer.AddStream(&aac_type(48_000).unwrap()).unwrap();
            writer
                .SetInputMediaType(as_, &pcm_type(48_000).unwrap(), None)
                .unwrap();
            writer.BeginWriting().unwrap();
            let frame = 333_333i64;
            for n in 0..(secs * 30) {
                let f = Nv12::pattern(320, 240, n);
                let s = crate::mf::sample_from(&f.data, i64::from(n) * frame, frame).unwrap();
                writer.WriteSample(vs, &s).unwrap();
            }
            // Som em blocos de 100 ms.
            let block = 4800usize;
            for b in 0..(secs * 10) {
                let mut pcm = Vec::with_capacity(block * 4);
                for i in 0..block {
                    let t = (b as usize * block + i) as f32 / 48_000.0;
                    let v = ((t * 440.0 * std::f32::consts::TAU).sin() * 8000.0) as i16;
                    pcm.extend_from_slice(&v.to_le_bytes());
                    pcm.extend_from_slice(&v.to_le_bytes());
                }
                let s = crate::mf::sample_from(&pcm, i64::from(b) * 1_000_000, 1_000_000).unwrap();
                writer.WriteSample(as_, &s).unwrap();
            }
            writer.Finalize().unwrap();
        }
    }

    /// Duração (ms) e se há som, lidas do arquivo.
    fn probe(path: &Path) -> (u64, bool) {
        // SAFETY: leitura de atributos do arquivo, nesta thread.
        unsafe {
            let reader =
                MFCreateSourceReaderFromURL(&HSTRING::from(path.as_os_str()), None).unwrap();
            let pv = reader
                .GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
                .unwrap();
            let d = pv.Anonymous.Anonymous.Anonymous.uhVal as u64 / 10_000;
            (d, reader.GetNativeMediaType(AUDIO, 0).is_ok())
        }
    }

    #[test]
    fn trims_with_and_without_sound() {
        let dir = std::env::temp_dir().join(format!("ponte-trim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("src.mp4");
        make_mp4(&src, 4);
        let (d, audio) = probe(&src);
        assert!(audio && (3900..=4200).contains(&d), "origem: {d} ms");

        let out = dir.join("out.mp4");
        let r = trim(
            &src,
            &out,
            TrimOpts {
                start_ms: 1000,
                end_ms: 2500,
                mute: false,
            },
        )
        .unwrap();
        assert_eq!((r.width, r.height, r.has_audio), (320, 240, true));
        let (d, audio) = probe(&out);
        assert!(audio && (1300..=1700).contains(&d), "cortado: {d} ms");

        let muted = dir.join("mudo.mp4");
        let r = trim(
            &src,
            &muted,
            TrimOpts {
                start_ms: 0,
                end_ms: 1000,
                mute: true,
            },
        )
        .unwrap();
        assert!(!r.has_audio);
        let (d, audio) = probe(&muted);
        assert!(!audio && (800..=1200).contains(&d), "mudo: {d} ms");

        assert!(
            trim(
                &src,
                &out,
                TrimOpts {
                    start_ms: 2000,
                    end_ms: 1000,
                    mute: false
                }
            )
            .is_err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
