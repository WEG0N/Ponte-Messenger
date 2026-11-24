//! S3b-3 — Teste ACÚSTICO real do cancelamento de eco no Windows.
//!
//! `acustico eco`      toca chirp + fala pelo alto-falante padrão e grava o microfone padrão ao mesmo tempo (WASAPI via cpal).
//! `acustico voz`      só grava o microfone (o usuário fala sozinho), para montar a fala simultânea com eco REAL.
//! `acustico analisar` mede o atraso real (correlação do chirp) contra o informado pelo Windows (timestamps WASAPI),
//!                     a deriva de relógio entre as placas e o desempenho dos AECs com o eco real:
//!                     Windows DSP sem/com compensação (atraso informado e medido) e `sonora`.
//!
//! Arquivos em `spikes/s3-aec/acustico/` (f32 mono 48 kHz + JSON de tempos).

#[path = "../windsp.rs"]
mod windsp;

use std::f32::consts::PI;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, StreamInstant};

const FS: usize = 48_000;
const SR: usize = 16_000;

fn dir() -> PathBuf {
    let d = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("acustico");
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn save_f32(name: &str, v: &[f32]) {
    std::fs::write(dir().join(name), v.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
}

fn load_f32(name: &str) -> Vec<f32> {
    std::fs::read(dir().join(name))
        .unwrap_or_else(|e| panic!("ler {name}: {e}"))
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes(c.try_into().unwrap()))
        .collect()
}

fn read_wav16k(path: &std::path::Path) -> Vec<f32> {
    let b = std::fs::read(path).unwrap();
    let mut i = 12;
    while i + 8 <= b.len() {
        let len = u32::from_le_bytes(b[i + 4..i + 8].try_into().unwrap()) as usize;
        if &b[i..i + 4] == b"data" {
            return b[i + 8..(i + 8 + len).min(b.len())]
                .chunks_exact(2)
                .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
                .collect();
        }
        i += 8 + len + (len & 1);
    }
    panic!("WAV sem data")
}

fn energy(v: &[f32]) -> f64 {
    v.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / v.len().max(1) as f64
}

fn db(a: f64, b: f64) -> f64 {
    10.0 * (a.max(1e-20) / b.max(1e-20)).log10()
}

fn signed_secs(a: StreamInstant, b: StreamInstant) -> f64 {
    a.duration_since(b).as_secs_f64() - b.duration_since(a).as_secs_f64()
}

/// Chirp logarítmico 300–4000 Hz, 0,5 s, com janela de Hann.
fn chirp(fs: usize) -> Vec<f32> {
    let n = fs / 2;
    let (f0, f1) = (300.0f64, 4000.0f64);
    let t_total = n as f64 / fs as f64;
    let k = (f1 / f0).ln() / t_total;
    (0..n)
        .map(|i| {
            let t = i as f64 / fs as f64;
            let phase = 2.0 * std::f64::consts::PI * f0 * ((k * t).exp() - 1.0) / k;
            let w = 0.5 - 0.5 * (2.0 * PI * i as f32 / n as f32).cos();
            (phase.sin() as f32) * 0.5 * w
        })
        .collect()
}

/// Reamostra 16 kHz para 48 kHz por interpolação linear (só para tocar; a análise volta a 16 kHz).
fn up3(v: &[f32]) -> Vec<f32> {
    let mut o = Vec::with_capacity(v.len() * 3);
    for i in 0..v.len() {
        let a = v[i];
        let b = *v.get(i + 1).unwrap_or(&a);
        o.extend([a, a + (b - a) / 3.0, a + 2.0 * (b - a) / 3.0]);
    }
    o
}

/// Passa-baixa (sinc janelado, 127 coeficientes, corte 7 kHz) + decimação 48 kHz para 16 kHz.
fn down3(v: &[f32]) -> Vec<f32> {
    let taps = 127;
    let fc = 7000.0 / FS as f32;
    let h: Vec<f32> = (0..taps)
        .map(|i| {
            let m = i as f32 - (taps as f32 - 1.0) / 2.0;
            let sinc = if m == 0.0 { 2.0 * fc } else { (2.0 * PI * fc * m).sin() / (PI * m) };
            sinc * (0.42 - 0.5 * (2.0 * PI * i as f32 / (taps - 1) as f32).cos() + 0.08 * (4.0 * PI * i as f32 / (taps - 1) as f32).cos())
        })
        .collect();
    let half = taps / 2;
    (0..v.len() / 3)
        .map(|j| {
            let c = j * 3;
            let mut acc = 0.0;
            for (k, hk) in h.iter().enumerate() {
                let idx = c as isize + k as isize - half as isize;
                if idx >= 0 && (idx as usize) < v.len() {
                    acc += hk * v[idx as usize];
                }
            }
            acc
        })
        .collect()
}

#[derive(Default)]
struct Timing {
    input: Vec<(usize, StreamInstant)>,  // (índice da 1ª amostra do bloco, instante de captura)
    output: Vec<(usize, StreamInstant)>, // (índice da 1ª amostra do bloco, instante previsto de reprodução)
}

fn record(play: Option<Vec<f32>>, secs_extra: f32) {
    let host = cpal::default_host();
    let indev = host.default_input_device().expect("sem microfone padrão");
    let incfg_s = indev.default_input_config().unwrap();
    let in_name = indev.description().map(|d| d.name().to_string()).unwrap_or_default();
    assert!(incfg_s.sample_rate() == FS as u32, "microfone não está a 48 kHz: {}", incfg_s.sample_rate());
    let in_fmt = incfg_s.sample_format();
    let incfg: cpal::StreamConfig = incfg_s.into();
    let in_ch = incfg.channels as usize;

    let total_play = play.as_ref().map(|p| p.len()).unwrap_or(0);
    let want = total_play + (secs_extra * FS as f32) as usize;
    let rec = Arc::new(Mutex::new(Vec::<f32>::with_capacity(want + FS)));
    let timing = Arc::new(Mutex::new(Timing::default()));
    let done = Arc::new(AtomicBool::new(false));

    let (r, t, d) = (rec.clone(), timing.clone(), done.clone());
    let in_stream = match in_fmt {
        SampleFormat::F32 => indev.build_input_stream(
            incfg.clone(),
            move |data: &[f32], info: &cpal::InputCallbackInfo| {
                let mut r = r.lock().unwrap();
                t.lock().unwrap().input.push((r.len(), info.timestamp().capture));
                r.extend(data.chunks(in_ch).map(|f| f.iter().sum::<f32>() / in_ch as f32));
                if r.len() >= want {
                    d.store(true, Ordering::Release);
                }
            },
            |e| eprintln!("erro no microfone: {e}"),
            None,
        ),
        SampleFormat::I16 => indev.build_input_stream(
            incfg.clone(),
            move |data: &[i16], info: &cpal::InputCallbackInfo| {
                let mut r = r.lock().unwrap();
                t.lock().unwrap().input.push((r.len(), info.timestamp().capture));
                r.extend(data.chunks(in_ch).map(|f| f.iter().map(|&s| s as f32 / 32768.0).sum::<f32>() / in_ch as f32));
                if r.len() >= want {
                    d.store(true, Ordering::Release);
                }
            },
            |e| eprintln!("erro no microfone: {e}"),
            None,
        ),
        f => panic!("formato de microfone não suportado: {f:?}"),
    }
    .expect("abrir microfone");

    let mut out_name = String::from("(nenhum)");
    let out_stream = play.map(|p| {
        let outdev = host.default_output_device().expect("sem saída padrão");
        out_name = outdev.description().map(|d| d.name().to_string()).unwrap_or_default();
        let ocfg_s = outdev.default_output_config().unwrap();
        assert!(ocfg_s.sample_rate() == FS as u32, "saída não está a 48 kHz: {}", ocfg_s.sample_rate());
        assert!(ocfg_s.sample_format() == SampleFormat::F32, "saída não é F32");
        let ocfg: cpal::StreamConfig = ocfg_s.into();
        let och = ocfg.channels as usize;
        let pos = Arc::new(AtomicUsize::new(0));
        let t = timing.clone();
        outdev
            .build_output_stream(
                ocfg,
                move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    let start = pos.load(Ordering::Relaxed);
                    t.lock().unwrap().output.push((start, info.timestamp().playback));
                    for (k, frame) in data.chunks_mut(och).enumerate() {
                        let v = *p.get(start + k).unwrap_or(&0.0);
                        frame.iter_mut().for_each(|s| *s = v);
                    }
                    pos.store(start + data.len() / och, Ordering::Relaxed);
                },
                |e| eprintln!("erro na saída: {e}"),
                None,
            )
            .expect("abrir saída")
    });

    println!("microfone: {in_name} · saída: {out_name} · {FS} Hz");
    in_stream.play().unwrap();
    if let Some(o) = &out_stream {
        o.play().unwrap();
    }
    while !done.load(Ordering::Acquire) {
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(out_stream);
    drop(in_stream);

    let rec = rec.lock().unwrap().clone();
    let tm = timing.lock().unwrap();
    let base = tm.input[0].1;
    let ser = |v: &Vec<(usize, StreamInstant)>| {
        v.iter().map(|(i, s)| format!("[{i},{:.9}]", signed_secs(*s, base))).collect::<Vec<_>>().join(",")
    };
    let json = format!(
        "{{\"fs\":{FS},\"in_device\":\"{in_name}\",\"out_device\":\"{out_name}\",\"input\":[{}],\"output\":[{}]}}",
        ser(&tm.input),
        ser(&tm.output)
    );
    let tag = if total_play > 0 { "eco" } else { "voz" };
    save_f32(&format!("{tag}-mic-48k.f32"), &rec);
    std::fs::write(dir().join(format!("{tag}-timing.json")), json).unwrap();
    let peak = rec.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
    println!(
        "gravado: {:.1} s · pico {:.3} ({:.1} dBFS) · RMS {:.1} dBFS · {} blocos de entrada, {} de saída",
        rec.len() as f32 / FS as f32,
        peak,
        20.0 * peak.max(1e-9).log10(),
        10.0 * energy(&rec).max(1e-12).log10(),
        tm.input.len(),
        tm.output.len()
    );
}

/// Ajuste linear y = a + b·x por mínimos quadrados.
fn fit(xs: &[f64], ys: &[f64]) -> (f64, f64) {
    let n = xs.len() as f64;
    let (mx, my) = (xs.iter().sum::<f64>() / n, ys.iter().sum::<f64>() / n);
    let sxy: f64 = xs.iter().zip(ys).map(|(x, y)| (x - mx) * (y - my)).sum();
    let sxx: f64 = xs.iter().map(|x| (x - mx).powi(2)).sum();
    let b = sxy / sxx;
    (my - b * mx, b)
}

fn parse_pairs(json: &str, key: &str) -> Vec<(f64, f64)> {
    let start = json.find(&format!("\"{key}\":[")).unwrap() + key.len() + 4;
    let end = json[start..].find("]]").map(|e| start + e + 1).unwrap_or(start);
    json[start..end]
        .split("],[")
        .filter_map(|p| {
            let p = p.trim_matches(|c| c == '[' || c == ']');
            let mut it = p.split(',');
            Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
        })
        .collect()
}

fn best_lag(a: &[f32], b: &[f32], max: usize) -> (usize, f64) {
    // atraso de `a` (gravado) em relação a `b` (referência), 0..max amostras
    let mut best = (0, f64::MIN);
    for lag in 0..max {
        let n = b.len().min(a.len().saturating_sub(lag));
        let c: f64 = (0..n).map(|i| a[i + lag] as f64 * b[i] as f64).sum();
        if c > best.1 {
            best = (lag, c);
        }
    }
    best
}

fn si_sdr(out: &[f32], s: &[f32], lag: usize) -> (f64, f64) {
    let n = s.len().min(out.len().saturating_sub(lag));
    let (mut os, mut ss) = (0.0f64, 0.0f64);
    for i in 0..n {
        os += out[i + lag] as f64 * s[i] as f64;
        ss += (s[i] as f64).powi(2);
    }
    let alpha = os / ss.max(1e-20);
    let (mut t, mut e) = (0.0, 0.0);
    for i in 0..n {
        let ti = alpha * s[i] as f64;
        t += ti * ti;
        e += (out[i + lag] as f64 - ti).powi(2);
    }
    (db(t, e), 20.0 * alpha.abs().max(1e-10).log10())
}

fn sonora_process(far: &[f32], mic: &[f32]) -> Vec<f32> {
    use sonora::config::EchoCanceller;
    use sonora::{AudioProcessing, Config, StreamConfig};
    let mut apm = AudioProcessing::builder()
        .config(Config { echo_canceller: Some(EchoCanceller::default()), ..Default::default() })
        .capture_config(StreamConfig::new(SR as u32, 1))
        .render_config(StreamConfig::new(SR as u32, 1))
        .build();
    let f = SR / 100;
    let n = far.len().min(mic.len()) / f * f;
    let mut out = vec![0.0f32; n];
    let mut rd = vec![0.0f32; f];
    for a in (0..n).step_by(f) {
        apm.process_render_f32(&[&far[a..a + f]], &mut [&mut rd]).unwrap();
        let _ = apm.set_stream_delay_ms(0);
        apm.process_capture_f32(&[&mic[a..a + f]], &mut [&mut out[a..a + f]]).unwrap();
    }
    out
}

/// Referência deslocada por `d` amostras: d > 0 atrasa, d < 0 adianta.
fn aligned(x: &[f32], n: usize, d: i64) -> Vec<f32> {
    (0..n)
        .map(|i| {
            let j = i as i64 - d;
            if j >= 0 && (j as usize) < x.len() { x[j as usize] } else { 0.0 }
        })
        .collect()
}

fn analyze() {
    let ref48 = load_f32("eco-ref-48k.f32");
    let mic48 = load_f32("eco-mic-48k.f32");
    let voz48 = load_f32("voz-mic-48k.f32");
    let tj = std::fs::read_to_string(dir().join("eco-timing.json")).unwrap();
    let inp = parse_pairs(&tj, "input");
    let out = parse_pairs(&tj, "output");

    // Atraso INFORMADO: a amostra de saída i toca em P(i); a amostra de entrada j é capturada em C(j).
    let (pa, pb) = fit(&out.iter().map(|p| p.0).collect::<Vec<_>>(), &out.iter().map(|p| p.1).collect::<Vec<_>>());
    let (ca, cb) = fit(&inp.iter().map(|p| p.0).collect::<Vec<_>>(), &inp.iter().map(|p| p.1).collect::<Vec<_>>());
    // Índice de entrada em que a amostra de saída 0 deveria aparecer: C(j) = P(0) → j = (pa − ca)/cb.
    let reported_samples48 = (pa - ca) / cb;
    let drift_ppm = (pb / cb - 1.0) * 1e6;

    // Atraso MEDIDO: correlação do chirp (está em 1,0–1,5 s da referência).
    let ch = &ref48[FS..FS + FS / 2];
    let (pos48, _) = best_lag(&mic48, ch, 2 * FS); // procura o chirp nos 2 primeiros segundos do microfone
    let measured48 = pos48 as f64 - FS as f64; // o chirp começa em 1,0 s na referência
    let acoustic_ms = (measured48 - reported_samples48) * 1000.0 / FS as f64;

    println!("== S3b-3: teste acústico real ==");
    println!("{}", tj.split("\"input\"").next().unwrap_or(""));
    println!("atraso INFORMADO pelo Windows (timestamps WASAPI): {:.1} ms", reported_samples48 * 1000.0 / FS as f64);
    println!("atraso MEDIDO (chirp, alto-falante → microfone):    {:.1} ms", measured48 * 1000.0 / FS as f64);
    println!("diferença (caminho acústico + erro da estimativa):  {:.1} ms", acoustic_ms);
    println!(
        "deriva de relógio saída × entrada: {:+.1} ppm ({:+.1} ms em 30 min)",
        drift_ppm,
        drift_ppm * 1e-6 * 1800.0 * 1000.0
    );

    // 16 kHz para os AECs.
    let x = down3(&ref48);
    let y = down3(&mic48);
    // 2ª medição, independente do chirp: correlação normalizada da FALA (5 s a partir de 8 s), atraso de −500 a +500 ms.
    let seg = (SR * 8)..(SR * 13);
    let xs = &x[seg.clone()];
    let mut corr: Vec<(i64, f64)> = vec![];
    for lag in -(SR as i64 / 2)..=(SR as i64 / 2) {
        let mut c = 0.0f64;
        for (k, i) in seg.clone().enumerate() {
            let j = i as i64 + lag;
            if j >= 0 && (j as usize) < y.len() {
                c += y[j as usize] as f64 * xs[k] as f64;
            }
        }
        corr.push((lag, c.abs()));
    }
    let peak = corr.iter().cloned().fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
    let mean = corr.iter().map(|c| c.1).sum::<f64>() / corr.len() as f64;
    let speech_lag = peak.0;
    println!(
        "atraso MEDIDO (fala, correlação ±500 ms):          {:.1} ms (pico/média = {:.1})",
        speech_lag as f64 * 1000.0 / SR as f64,
        peak.1 / mean
    );
    let voz = down3(&voz48);
    let n = x.len().min(y.len());
    let (x, y) = (&x[..n], &y[..n]);
    // Trecho de fala do remoto: 2,5 s em diante (depois do chirp), até o fim da fala.
    let speech = (SR * 5 / 2)..(n - SR);
    // Fala simultânea com eco REAL: soma a voz local gravada (sozinha) num trecho de 6 s.
    let dt = (SR * 18)..(SR * 24);
    let voz_seg = &voz[SR..SR + dt.len()]; // pula o 1º segundo da gravação de voz
    let mut y_dt = y.to_vec();
    for (k, i) in dt.clone().enumerate() {
        y_dt[i] += voz_seg[k];
    }
    let echo_lvl = db(energy(&y[dt.clone()]), 1.0);
    let voz_lvl = db(energy(voz_seg), 1.0);
    println!(
        "níveis no trecho de fala simultânea: eco {:.1} dBFS · voz local {:.1} dBFS (razão voz/eco {:+.1} dB)",
        echo_lvl,
        voz_lvl,
        voz_lvl - echo_lvl
    );
    // Ruído de fundo: 0,1–0,9 s da gravação (antes do chirp, alto-falante em silêncio).
    let noise = db(energy(&y[SR / 10..SR * 9 / 10]), 1.0);
    let echo_speech = db(energy(&y[speech.clone()]), 1.0);
    println!(
        "ruído de fundo {:.1} dBFS · eco no trecho de fala {:.1} dBFS · eco acima do ruído (teto do ERLE medível) {:.1} dB",
        noise,
        echo_speech,
        echo_speech - noise
    );
    println!();
    println!("| AEC | ERLE eco real (mediana 1 s) | Saída no trecho de eco (dBFS) | Eco residual acima do ruído | SI-SDR fala simult. (sem AEC → com) | Ganho da voz local (dB) |");
    println!("|---|---|---|---|---|---|");

    let raw_sdr = si_sdr(&y_dt[dt.clone()], voz_seg, 0).0;
    let shift_rep = (reported_samples48 / 3.0).round().max(0.0) as usize;
    // Atraso medido em amostras de 16 kHz (com sinal). Deixa 10 ms de folga: a referência chega 10 ms antes do eco.
    let meas16 = (measured48 / 3.0).round() as i64 - (SR as i64 / 100);
    let delayed = |s: usize| {
        let mut r = vec![0.0f32; n];
        r[s..].copy_from_slice(&x[..n - s]);
        r
    };
    let cases: Vec<(&str, Box<dyn Fn(&[f32], &[f32]) -> Vec<f32>>)> = vec![
        ("Windows DSP, sem compensação", Box::new(|f, m| windsp::process(f, m, windsp::Mode::Default).unwrap().0)),
        (
            "Windows DSP + compensação pelo atraso INFORMADO",
            Box::new(move |_f, m| windsp::process(&delayed(shift_rep), m, windsp::Mode::Default).unwrap().0),
        ),
        (
            "Windows DSP + compensação pelo atraso MEDIDO",
            Box::new(move |_f, m| windsp::process(&aligned(&x, m.len(), meas16), m, windsp::Mode::Default).unwrap().0),
        ),
        ("sonora (Rust), sem compensação", Box::new(|f, m| sonora_process(f, m))),
        ("sonora (Rust) + compensação pelo atraso MEDIDO", Box::new(move |_f, m| sonora_process(&aligned(&x, m.len(), meas16), m))),
    ];
    for (name, f) in cases {
        let e_out = f(x, y);
        let mut w = vec![];
        for s in (speech.start..speech.end).step_by(SR) {
            let r = s..(s + SR).min(speech.end);
            if energy(&y[r.clone()]) > 1e-7 {
                w.push(db(energy(&y[r.clone()]), energy(&e_out[r])));
            }
        }
        w.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let erle = w.get(w.len() / 2).copied().unwrap_or(f64::NAN);
        let dt_out = f(x, &y_dt);
        // Alinhamento por correlação com a voz local (atraso de processamento do AEC, até 100 ms).
        let seg = &dt_out[dt.start..dt.end.min(dt_out.len())];
        let (lag, _) = best_lag(seg, &voz_seg[..voz_seg.len() - SR / 10], SR / 10);
        let (sdr, gain) = si_sdr(seg, &voz_seg[..voz_seg.len() - SR / 10], lag);
        let out_lvl = db(energy(&e_out[speech.clone()]), 1.0);
        println!("| {name} | {erle:.1} dB | {out_lvl:.1} | {:+.1} dB | {raw_sdr:.1} → {sdr:.1} | {gain:+.1} |", out_lvl - noise);
    }
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("eco") => {
            let wav = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("audio").join("far-zira.wav");
            let mut speech = read_wav16k(&wav);
            speech.truncate(SR * 30);
            let rms = energy(&speech).sqrt() as f32;
            speech.iter_mut().for_each(|s| *s *= 0.1 / rms);
            let mut play = vec![0.0f32; FS]; // 1 s de silêncio
            play.extend(chirp(FS)); // 0,5 s
            play.extend(vec![0.0f32; FS]); // 1 s
            play.extend(up3(&speech)); // 30 s
            play.extend(vec![0.0f32; FS]); // 1 s
            save_f32("eco-ref-48k.f32", &play);
            println!("tocando {:.1} s de áudio e gravando o microfone…", play.len() as f32 / FS as f32);
            record(Some(play), 0.5);
        }
        Some("voz") => {
            println!("gravando 8 s de voz local (sem tocar nada)…");
            record(None, 8.0);
        }
        Some("analisar") => analyze(),
        _ => eprintln!("uso: acustico <eco | voz | analisar>"),
    }
}
