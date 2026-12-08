//! Salvar mensagem de voz em MP3 (0.1.14): PCM mono de 16 bits → MP3 de 96 kbit/s, pelo codificador MP3 que vem no
//! Windows (Media Foundation). Nada sai do computador.

use std::path::Path;

use windows::Win32::Media::MediaFoundation::*;
use windows::core::HSTRING;

type R<T> = windows::core::Result<T>;

/// Taxas que o codificador MP3 do Windows aceita.
pub const RATES: [u32; 3] = [32_000, 44_100, 48_000];
const BYTES_PER_SEC: u32 = 12_000; // 96 kbit/s

fn invalid() -> windows::core::Error {
    windows::core::Error::from(windows::Win32::Foundation::E_INVALIDARG)
}

fn audio_type(subtype: &windows::core::GUID, rate: u32, pcm: bool) -> R<IMFMediaType> {
    // SAFETY: atributos padrão de tipo de mídia de áudio.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        t.SetGUID(&MF_MT_SUBTYPE, subtype)?;
        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 1)?;
        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
        if pcm {
            t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 2)?;
            t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate * 2)?;
        } else {
            t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, BYTES_PER_SEC)?;
        }
        Ok(t)
    }
}

/// Grava `pcm` (mono, 16 bits, `rate` Hz, uma de [`RATES`]) em `output` como MP3.
pub fn write_mp3(pcm: &[i16], rate: u32, output: &Path) -> R<()> {
    if !RATES.contains(&rate) || pcm.is_empty() {
        return Err(invalid());
    }
    crate::mf::startup()?;
    let _ = std::fs::remove_file(output);
    // SAFETY: objetos COM do Media Foundation usados só nesta thread; os bytes das amostras são cópias locais.
    unsafe {
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(output.as_os_str()), None, None)?;
        let s = writer.AddStream(&audio_type(&MFAudioFormat_MP3, rate, false)?)?;
        writer.SetInputMediaType(s, &audio_type(&MFAudioFormat_PCM, rate, true)?, None)?;
        writer.BeginWriting()?;
        // Blocos de 100 ms.
        let chunk = (rate / 10) as usize;
        let mut written: i64 = 0;
        for block in pcm.chunks(chunk) {
            let bytes: Vec<u8> = block.iter().flat_map(|v| v.to_le_bytes()).collect();
            let dur = block.len() as i64 * 10_000_000 / i64::from(rate);
            let sample = crate::mf::sample_from(&bytes, written, dur)?;
            writer.WriteSample(s, &sample)?;
            written += dur;
        }
        writer.Finalize()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_playable_mp3() {
        let dir = std::env::temp_dir().join(format!("ponte-mp3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("tom.mp3");
        // 1 s de um tom de 440 Hz.
        let pcm: Vec<i16> = (0..48_000)
            .map(|i| ((i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 8000.0) as i16)
            .collect();
        write_mp3(&pcm, 48_000, &out).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        // Cabeçalho ID3 ou sincronismo de quadro MPEG.
        assert!(bytes.starts_with(b"ID3") || (bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0));
        // 96 kbit/s por 1 s ≈ 12 KB.
        assert!(
            (8_000..20_000).contains(&bytes.len()),
            "{} bytes",
            bytes.len()
        );
        assert!(write_mp3(&pcm, 16_000, &out).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
