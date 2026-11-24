//! Spike S3a — avaliação OBJETIVA de cancelamento de eco para chamadas, sem conta e sem hardware.
//!
//! Simula o cenário mais difícil de um notebook: alto-falante alto e microfone próximo.
//!   far-end x (voz remota sintética) → caminho de eco (atraso + resposta de sala RT60≈250 ms) → microfone
//!   microfone y = eco + fala local s (só em trechos) + ruído
//! Processa com o `sonora` (port em Rust puro do WebRTC APM/AEC3) em quadros de 10 ms a 16 kHz
//! (a taxa do PCM da pilha VoIP do whatsapp-rust) e mede:
//!   - ERLE: quanto do eco foi removido em fala só do lado remoto (dB; mais é melhor)
//!   - tempo de convergência até ERLE ≥ 15 dB
//!   - fala simultânea: SDR da fala local na saída (dB) vs. sem AEC
//!   - fala local isolada: atenuação indevida (dB; perto de 0 é melhor)
//!   - CPU: fator de tempo real e ms por quadro de 10 ms (média e p99)
//! para vários atrasos de eco (o atraso real no Windows varia de ~20 a >200 ms).
//!
//! Os sinais são SINTÉTICOS (determinísticos, semente fixa). Um teste acústico real com
//! alto-falante e microfone é a etapa S3b.

mod windsp;

use std::f32::consts::PI;
use std::time::Instant;

use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};
use sonora::config::{EchoCanceller, GainController2, NoiseSuppression};
use sonora::{AudioProcessing, Config, StreamConfig};

const SR: usize = 16_000;
const FRAME: usize = SR / 100; // 10 ms
const SECS: usize = 30;

fn gauss(r: &mut StdRng) -> f32 {
    let u1: f32 = r.random::<f32>().max(1e-9);
    let u2: f32 = r.random();
    (-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos()
}

/// Voz sintética: segmentos sonoros (harmônicos de f0 variável com envelope silábico)
/// intercalados com pausas e ruído fricativo. Não é fala real, mas tem espectro e
/// intermitência parecidos, o que basta para comparar configurações.
fn synth_voice(r: &mut StdRng, n: usize, f0_lo: f32, f0_hi: f32, active: impl Fn(f32) -> bool) -> Vec<f32> {
    let mut out = vec![0.0f32; n];
    let mut phase = 0.0f32;
    let mut f0 = (f0_lo + f0_hi) / 2.0;
    let mut syl_gain = 1.0f32;
    let mut lp = 0.0f32;
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / SR as f32;
        if i % (SR / 5) == 0 {
            f0 = f0_lo + r.random::<f32>() * (f0_hi - f0_lo);
            syl_gain = if r.random::<f32>() < 0.25 { 0.0 } else { 0.5 + r.random::<f32>() * 0.5 };
        }
        if !active(t) {
            continue;
        }
        let env = (2.0 * PI * 3.5 * t).sin().powi(2) * syl_gain;
        phase += 2.0 * PI * f0 / SR as f32;
        let mut v = 0.0;
        for k in 1..=12 {
            let fk = f0 * k as f32;
            // Ênfase grosseira de formantes em ~500 Hz e ~1500 Hz.
            let w = (-(fk - 500.0).powi(2) / 2.0e5).exp() + 0.6 * (-(fk - 1500.0).powi(2) / 4.0e5).exp() + 0.05;
            v += w * (phase * k as f32).sin();
        }
        lp = 0.7 * lp + 0.3 * gauss(r);
        let fric = if (t * 2.3).fract() < 0.12 { 0.15 * (gauss(r) - lp) } else { 0.0 };
        *o = 0.25 * env * v + fric * syl_gain;
    }
    out
}

fn room_ir(r: &mut StdRng, delay_ms: usize) -> Vec<f32> {
    let d = delay_ms * SR / 1000;
    let len = SR / 5; // 200 ms de cauda
    let tau = 0.0362 * SR as f32; // RT60 ≈ 250 ms
    let mut h = vec![0.0f32; d + len];
    for i in 0..len {
        h[d + i] = (-(i as f32) / tau).exp() * gauss(r);
    }
    h[d] += 2.0; // caminho direto alto-falante → microfone
    h
}

fn convolve(x: &[f32], h: &[f32]) -> Vec<f32> {
    let nz: Vec<(usize, f32)> = h.iter().copied().enumerate().filter(|(_, v)| v.abs() > 1e-6).collect();
    let mut y = vec![0.0f32; x.len()];
    for (n, yn) in y.iter_mut().enumerate() {
        let mut acc = 0.0;
        for &(k, hk) in &nz {
            if k > n {
                break;
            }
            acc += hk * x[n - k];
        }
        *yn = acc;
    }
    y
}

fn energy(v: &[f32]) -> f64 {
    v.iter().map(|&s| (s as f64) * (s as f64)).sum::<f64>() / v.len().max(1) as f64
}

fn db(a: f64, b: f64) -> f64 {
    10.0 * (a.max(1e-20) / b.max(1e-20)).log10()
}

fn range(a: f32, b: f32) -> std::ops::Range<usize> {
    (a * SR as f32) as usize..(b * SR as f32) as usize
}

/// Atraso (em amostras) de `out` em relação a `reference` que maximiza a correlação, em ±max_lag.
fn best_lag(out: &[f32], reference: &[f32], r: std::ops::Range<usize>, max_lag: i64) -> i64 {
    let mut best = (0i64, f64::MIN);
    for lag in -max_lag..=max_lag {
        let mut c = 0.0f64;
        for i in r.clone() {
            let j = i as i64 + lag;
            if j >= 0 && (j as usize) < out.len() {
                c += out[j as usize] as f64 * reference[i] as f64;
            }
        }
        if c > best.1 {
            best = (lag, c);
        }
    }
    best.0
}

/// SI-SDR (dB) e ganho (dB) da fala local `s` dentro de `out`, já compensando o atraso.
fn si_sdr(out: &[f32], s: &[f32], r: std::ops::Range<usize>, lag: i64) -> (f64, f64) {
    let (mut os, mut ss) = (0.0f64, 0.0f64);
    for i in r.clone() {
        let o = out[(i as i64 + lag) as usize] as f64;
        os += o * s[i] as f64;
        ss += (s[i] as f64).powi(2);
    }
    let alpha = os / ss.max(1e-20);
    let (mut target, mut noise) = (0.0f64, 0.0f64);
    for i in r {
        let o = out[(i as i64 + lag) as usize] as f64;
        let t = alpha * s[i] as f64;
        target += t * t;
        noise += (o - t).powi(2);
    }
    (db(target, noise), 20.0 * alpha.abs().max(1e-10).log10())
}

struct Outcome {
    erle_db: f64,
    converge_s: Option<f32>,
    dt_sdr_db: f64,
    dt_sdr_raw_db: f64,
    lag: i64,
    dt_gain_db: f64,
    ne_atten_db: f64,
    rtf: f64,
    frame_ms_mean: f64,
    frame_ms_p99: f64,
}

/// Lê WAV PCM 16 bits mono 16 kHz (o formato gerado pelo SAPI) e normaliza para RMS 0,1.
fn read_wav(path: &std::path::Path) -> Vec<f32> {
    let b = std::fs::read(path).unwrap_or_else(|e| panic!("ler {}: {e}", path.display()));
    let mut i = 12;
    while i + 8 <= b.len() {
        let id = &b[i..i + 4];
        let len = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
        if id == b"fmt " {
            let ch = u16::from_le_bytes([b[i + 10], b[i + 11]]);
            let sr = u32::from_le_bytes(b[i + 12..i + 16].try_into().unwrap());
            let bits = u16::from_le_bytes([b[i + 22], b[i + 23]]);
            assert!(ch == 1 && sr == SR as u32 && bits == 16, "WAV precisa ser mono, 16 kHz, 16 bits");
        }
        if id == b"data" {
            let d = &b[i + 8..(i + 8 + len).min(b.len())];
            let mut v: Vec<f32> = d.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
            let rms = (energy(&v)).sqrt() as f32;
            v.iter_mut().for_each(|s| *s *= 0.1 / rms.max(1e-6));
            return v;
        }
        i += 8 + len + (len & 1);
    }
    panic!("WAV sem bloco data: {}", path.display())
}

/// Fala real (TTS do Windows, duas vozes diferentes) quando `S3_SPEECH=1`; senão, sintética.
fn speech() -> Option<&'static (Vec<f32>, Vec<f32>)> {
    static CACHE: std::sync::OnceLock<Option<(Vec<f32>, Vec<f32>)>> = std::sync::OnceLock::new();
    CACHE
        .get_or_init(|| {
            (std::env::var("S3_SPEECH").as_deref() == Ok("1")).then(|| {
                let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("audio");
                (read_wav(&dir.join("far-zira.wav")), read_wav(&dir.join("near-maria.wav")))
            })
        })
        .as_ref()
}

#[derive(Clone, Copy, PartialEq)]
enum Variant { AecOnly, AecTuned, Full, WebRtcCpp, WinDspDefault, WinDspAecOnly, WinDspCompensated }

fn run(delay_ms: usize, variant: Variant) -> Outcome {
    let with_ns_agc = variant == Variant::Full;
    let mut r = StdRng::seed_from_u64(42 + delay_ms as u64);
    let n = SR * SECS;
    // Remoto fala quase o tempo todo, exceto 25–29 s; local fala em 18–24 s (simultânea) e 26–28 s (sozinho).
    let (x, s) = match speech() {
        Some((far, near)) => {
            let mut x: Vec<f32> = far[..n].to_vec();
            x[range(25.0, 29.0)].iter_mut().for_each(|v| *v = 0.0);
            let mut s = vec![0.0f32; n];
            s[range(18.0, 24.0)].copy_from_slice(&near[range(0.0, 6.0)]);
            s[range(26.0, 28.0)].copy_from_slice(&near[range(6.5, 8.5)]);
            (x, s)
        }
        None => (
            synth_voice(&mut r, n, 100.0, 170.0, |t| !(25.0..29.0).contains(&t)),
            synth_voice(&mut r, n, 190.0, 260.0, |t| (18.0..24.0).contains(&t) || (26.0..28.0).contains(&t)),
        ),
    };
    let h = room_ir(&mut r, delay_ms);
    let mut echo = convolve(&x, &h);
    // Normaliza o eco para ficar ~6 dB abaixo do sinal remoto (alto-falante de notebook alto).
    let g = ((energy(&x) / energy(&echo)).sqrt() * 0.5) as f32;
    echo.iter_mut().for_each(|e| *e *= g);
    let y: Vec<f32> = (0..n).map(|i| (echo[i] + s[i] + 0.001 * gauss(&mut r)).clamp(-1.0, 1.0)).collect();

    if matches!(variant, Variant::WinDspDefault | Variant::WinDspAecOnly | Variant::WinDspCompensated) {
        let mode = if variant == Variant::WinDspAecOnly { windsp::Mode::AecOnly } else { windsp::Mode::Default };
        // Compensação de atraso: o app atrasa a referência pelo atraso conhecido do caminho de áudio
        // (latências WASAPI de saída + entrada), deixando um erro residual de 20 ms.
        let shift = if variant == Variant::WinDspCompensated { delay_ms.saturating_sub(residual_ms()) * SR / 1000 } else { 0 };
        let mut far_ref = vec![0.0f32; n];
        far_ref[shift..].copy_from_slice(&x[..n - shift]);
        let (out, ms_per_frame) = windsp::process(&far_ref, &y, mode).expect("Voice Capture DSP falhou");
        let times = vec![ms_per_frame; n / FRAME];
        return metrics(&x, &y, &s, out, times, ms_per_frame / 10.0);
    }
    if variant == Variant::WebRtcCpp {
        let (out, ms_per_frame) = run_cpp_reference(&x, &y, delay_ms);
        let times = vec![ms_per_frame; n / FRAME];
        return metrics(&x, &y, &s, out, times, ms_per_frame / 10.0);
    }

    let config = Config {
        echo_canceller: Some(EchoCanceller::default()),
        noise_suppression: with_ns_agc.then(NoiseSuppression::default),
        gain_controller2: with_ns_agc.then(GainController2::default),
        ..Default::default()
    };
    let mut builder = AudioProcessing::builder()
        .config(config)
        .capture_config(StreamConfig::new(SR as u32, 1))
        .render_config(StreamConfig::new(SR as u32, 1));
    if variant == Variant::AecTuned {
        // Ajuste para fala simultânea: detecção de fala local dominante mais sensível + por sub-banda.
        let mut c = sonora::config::EchoCanceller3Config::default();
        c.suppressor.dominant_nearend_detection.snr_threshold = 10.0;
        c.suppressor.dominant_nearend_detection.enr_threshold = 0.5;
        c.suppressor.use_subband_nearend_detection = true;
        builder = builder.echo_canceller3_config(c);
    }
    let mut apm = builder.build();

    let mut out = vec![0.0f32; n];
    let mut times = Vec::with_capacity(n / FRAME);
    let mut render_dst = vec![0.0f32; FRAME];
    let total = Instant::now();
    for f in 0..n / FRAME {
        let a = f * FRAME;
        let t = Instant::now();
        apm.process_render_f32(&[&x[a..a + FRAME]], &mut [&mut render_dst]).unwrap();
        let _ = apm.set_stream_delay_ms(0); // sem dica de atraso: o AEC3 precisa estimar sozinho
        apm.process_capture_f32(&[&y[a..a + FRAME]], &mut [&mut out[a..a + FRAME]]).unwrap();
        times.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let rtf = total.elapsed().as_secs_f64() / SECS as f64;
    metrics(&x, &y, &s, out, times, rtf)
}

/// Processa os mesmos sinais com o WebRTC original (C++) no WSL: `spikes/s3-aec/ref/aecref.cc`.
fn run_cpp_reference(x: &[f32], y: &[f32], delay_ms: usize) -> (Vec<f32>, f64) {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tmp");
    std::fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, v: &[f32]| {
        let p = dir.join(name);
        std::fs::write(&p, v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        p
    };
    let tag = format!("d{delay_ms}-{}", if speech().is_some() { "fala" } else { "sint" });
    let fx = write(&format!("far-{tag}.f32"), x);
    let fy = write(&format!("mic-{tag}.f32"), y);
    let fo = dir.join(format!("out-cpp-{tag}.f32"));
    let to_wsl = |p: &std::path::Path| {
        let s = p.to_string_lossy().replace('\\', "/");
        format!("/mnt/{}{}", s[..1].to_lowercase(), &s[2..])
    };
    let o = std::process::Command::new("wsl.exe")
        .args(["-d", "Ubuntu", "-u", "root", "--", "/root/aecref/aecref"])
        .args([to_wsl(&fx), to_wsl(&fy), to_wsl(&fo)])
        .output()
        .expect("falha ao executar wsl.exe");
    let stdout = String::from_utf8_lossy(&o.stdout);
    assert!(o.status.success(), "aecref falhou: {stdout} {}", String::from_utf8_lossy(&o.stderr));
    let ms_per_frame: f64 = stdout
        .split_whitespace()
        .find_map(|t| t.strip_prefix("ms_per_frame="))
        .and_then(|v| v.parse().ok())
        .unwrap_or(f64::NAN);
    let b = std::fs::read(&fo).unwrap();
    let out = b.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
    (out, ms_per_frame)
}

fn metrics(x: &[f32], y: &[f32], s: &[f32], out: Vec<f32>, times: Vec<f64>, rtf: f64) -> Outcome {
    let _ = x;
    // ERLE em janelas de 1 s na fala só remota (5–17 s), após convergência.
    let mut erle_windows = vec![];
    let mut converge_s = None;
    for w in 0..17 {
        let rr = range(w as f32, w as f32 + 1.0);
        let e = db(energy(&y[rr.clone()]), energy(&out[rr]));
        if converge_s.is_none() && e >= 15.0 {
            converge_s = Some(w as f32 + 1.0);
        }
        if w >= 5 {
            erle_windows.push(e);
        }
    }
    erle_windows.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let erle_db = erle_windows[erle_windows.len() / 2];

    // Alinhamento: o atraso de processamento é medido na fala local isolada (26–28 s).
    let lag = best_lag(&out, &s, range(26.2, 27.8), 1600);
    let dt = range(18.5, 24.0);
    let (dt_sdr_db, dt_gain_db) = si_sdr(&out, &s, dt.clone(), lag);
    let (dt_sdr_raw_db, _) = si_sdr(&y, &s, dt.clone(), 0);

    let ne = range(26.2, 28.0);
    let ne_atten_db = db(energy(&out[ne.clone()]), energy(&s[ne]));

    let mut sorted = times.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Outcome {
        erle_db,
        converge_s,
        dt_sdr_db,
        dt_sdr_raw_db,
        lag,
        dt_gain_db,
        ne_atten_db,
        rtf,
        frame_ms_mean: times.iter().sum::<f64>() / times.len() as f64,
        frame_ms_p99: sorted[(sorted.len() as f64 * 0.99) as usize],
    }
}

fn main() {
    println!("== S3a: cancelamento de eco (sonora / WebRTC AEC3 em Rust puro), 16 kHz, quadros de 10 ms ==");
    println!("Sinais: {}, {SECS} s por cenário.", if speech().is_some() { "FALA REAL (TTS do Windows: Zira en-US remoto, Maria pt-BR local)" } else { "sintéticos" });
    println!(" Critérios: ERLE ≥ 20 dB; fala simultânea melhor que sem AEC;");
    println!("atenuação da fala local isolada ≥ −3 dB; CPU < 2 % de um núcleo (fator de tempo real < 0,02).\n");
    println!("| Atraso do eco | Config. | ERLE (dB) | Converge em | SI-SDR fala simult. (sem AEC → com) | Ganho da fala local na fala simult. (dB) | Fala local isolada (dB) | Atraso de processamento | Fator tempo real | ms/quadro (média · p99) |");
    println!("|---|---|---|---|---|---|---|---|---|---|");
    let mut ok = true;
    for &d in &[20usize, 60, 120, 250] {
        let mut variants = vec![Variant::AecOnly, Variant::AecTuned, Variant::Full];
        if std::env::var("S3_REF").as_deref() == Ok("1") {
            variants.push(Variant::WebRtcCpp);
        }
        if std::env::var("S3_WIN").as_deref() == Ok("1") {
            variants.push(Variant::WinDspDefault);
            variants.push(Variant::WinDspAecOnly);
            variants.push(Variant::WinDspCompensated);
        }
        for &v in &variants {
            let o = run(d, v);
            if v == Variant::AecOnly {
                ok &= o.erle_db >= 20.0 && o.dt_sdr_db > o.dt_sdr_raw_db && o.ne_atten_db >= -3.0 && o.rtf < 0.02;
            }
            println!(
                "| {d} ms | {} | {:.1} | {} | {:.1} → {:.1} | {:+.1} | {:+.1} | {:.1} ms | {:.4} | {:.3} · {:.3} |",
                match v { Variant::AecOnly => "só AEC", Variant::AecTuned => "AEC ajustado", Variant::Full => "AEC+NS+AGC2", Variant::WebRtcCpp => "**WebRTC C++ (ref.)**", Variant::WinDspDefault => "**Windows DSP (padrão)**", Variant::WinDspAecOnly => "**Windows DSP (só AEC, 512 ms)**", Variant::WinDspCompensated => "**Windows DSP + compensação de atraso**" },
                o.erle_db,
                o.converge_s.map(|s| format!("{s:.0} s")).unwrap_or("não convergiu".into()),
                o.dt_sdr_raw_db,
                o.dt_sdr_db,
                o.dt_gain_db,
                o.ne_atten_db,
                o.lag as f64 * 1000.0 / SR as f64,
                o.rtf,
                o.frame_ms_mean,
                o.frame_ms_p99
            );
        }
    }
    println!();
    println!("Critérios (só AEC, todos os atrasos): {}", if ok { "ATENDIDOS" } else { "NÃO atendidos — ver tabela" });
}

/// Erro residual da compensação de atraso (ms). Padrão 20; ajustável com `S3_RESIDUAL_MS`.
fn residual_ms() -> usize {
    std::env::var("S3_RESIDUAL_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(20)
}
