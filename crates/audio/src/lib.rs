//! Áudio das chamadas (Fase 10, ADR 0005/0006): microfone e alto-falante pelo cpal (WASAPI), reamostragem para os
//! 16 kHz da chamada, cancelamento de eco do Windows com o atraso medido por correlação, e quadros de 60 ms (960
//! amostras) nos canais que a biblioteca do WhatsApp consome.
//!
//! Fluxo:
//! - **microfone:** dispositivo → 16 kHz → cancelamento de eco (com a referência alinhada) → supressão de ruído
//!   (se ligada) → quadros de 60 ms → `mic`;
//! - **alto-falante:** `speaker` → fila de 16 kHz → taxa do dispositivo → alto-falante. O que de fato toca volta
//!   como referência do eco.
//!
//! Os fluxos do cpal não podem mudar de thread, então vivem numa thread de áudio própria, que também faz o
//! processamento a cada 10 ms. Tudo para quando o [`CallAudio`] é descartado.

pub mod delay;
pub mod denoise;
pub mod resample;

#[cfg(windows)]
pub mod aec;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::resample::{Resampler, to_f32, to_i16};

/// Taxa da chamada.
pub const RATE: u32 = 16_000;
/// Quadro que a biblioteca espera: 60 ms.
pub const CALL_FRAME: usize = 960;
/// Quadro de processamento (cancelamento de eco): 10 ms.
const STEP: usize = 160;
/// Fila máxima do alto-falante (200 ms): acima disso, o mais antigo é descartado para não acumular atraso.
const MAX_PLAY: usize = RATE as usize / 5;
/// Palpite inicial do atraso de eco (até o estimador medir).
const INITIAL_DELAY: usize = RATE as usize * 40 / 1000;

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("nenhum microfone encontrado")]
    NoInput,
    #[error("nenhum alto-falante encontrado")]
    NoOutput,
    #[error("falha no dispositivo de áudio: {0}")]
    Device(String),
}

/// Estado compartilhado entre os callbacks do cpal e o processamento.
#[derive(Default)]
struct Queues {
    /// Microfone já a 16 kHz.
    mic: VecDeque<f32>,
    /// O que vai tocar, a 16 kHz.
    play: VecDeque<f32>,
    /// O que tocou (referência do eco), a 16 kHz.
    played: VecDeque<f32>,
}

/// Um microfone ou alto-falante do Windows (J05).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioDevice {
    /// Identificador estável do dispositivo (o que se guarda na preferência).
    pub id: String,
    /// Nome para mostrar.
    pub name: String,
}

/// Microfones e alto-falantes disponíveis, nesta ordem.
pub fn devices() -> (Vec<AudioDevice>, Vec<AudioDevice>) {
    let host = cpal::default_host();
    (
        describe(host.input_devices()),
        describe(host.output_devices()),
    )
}

fn describe(it: Result<impl Iterator<Item = cpal::Device>, cpal::Error>) -> Vec<AudioDevice> {
    it.into_iter()
        .flatten()
        .filter_map(|d| {
            Some(AudioDevice {
                id: d.id().ok()?.to_string(),
                name: d.description().ok()?.name().to_owned(),
            })
        })
        .collect()
}

/// Dispositivos preferidos para a chamada; `None` (ou um que não existe mais) usa o padrão do Windows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceChoice {
    pub input: Option<String>,
    pub output: Option<String>,
}

/// Áudio de uma chamada em andamento.
pub struct CallAudio {
    /// Quadros do microfone (960 amostras, 16 kHz) para a biblioteca.
    pub mic: async_channel::Receiver<Vec<i16>>,
    /// Quadros decodificados do outro lado, para tocar.
    pub speaker: async_channel::Sender<Vec<i16>>,
    muted: Arc<AtomicBool>,
    denoise: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// Atraso de eco medido (ms), para diagnóstico.
    delay_ms: Arc<std::sync::atomic::AtomicU32>,
    /// Troca de dispositivos pedida durante a chamada (a thread reabre os fluxos).
    switch: Arc<Mutex<Option<DeviceChoice>>>,
}

impl CallAudio {
    /// Abre o microfone e o alto-falante padrão do Windows e começa a processar.
    pub fn start() -> Result<Self, AudioError> {
        Self::start_with(&DeviceChoice::default())
    }

    /// Como [`CallAudio::start`], com os dispositivos escolhidos (J05).
    pub fn start_with(choice: &DeviceChoice) -> Result<Self, AudioError> {
        let choice = choice.clone();
        let (mic_tx, mic_rx) = async_channel::bounded::<Vec<i16>>(4);
        let (spk_tx, spk_rx) = async_channel::bounded::<Vec<i16>>(8);
        let muted = Arc::new(AtomicBool::new(false));
        let denoise = Arc::new(AtomicBool::new(true));
        let stop = Arc::new(AtomicBool::new(false));
        let delay_ms = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), AudioError>>();
        let switch = Arc::new(Mutex::new(None));
        let (m2, n2, s2, d2, w2) = (
            muted.clone(),
            denoise.clone(),
            stop.clone(),
            delay_ms.clone(),
            switch.clone(),
        );
        let thread = std::thread::Builder::new()
            .name("ponte-audio".into())
            .spawn(move || {
                run(
                    mic_tx,
                    spk_rx,
                    Flags {
                        muted: m2,
                        denoise: n2,
                        stop: s2,
                        delay_ms: d2,
                        switch: w2,
                    },
                    ready_tx,
                    choice,
                )
            })
            .map_err(|e| AudioError::Device(e.to_string()))?;
        match ready_rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Self {
                mic: mic_rx,
                speaker: spk_tx,
                muted,
                denoise,
                stop,
                thread: Some(thread),
                delay_ms,
                switch,
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                stop.store(true, Ordering::Relaxed);
                Err(AudioError::Device("o áudio não respondeu".into()))
            }
        }
    }

    /// Microfone mudo: manda silêncio (o outro lado é avisado pela biblioteca).
    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
    }

    pub fn is_muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
    }

    /// Supressão de ruído do microfone (ligada por padrão); vale na hora, sem reabrir nada.
    pub fn set_noise_suppression(&self, on: bool) {
        self.denoise.store(on, Ordering::Relaxed);
    }

    /// Troca o microfone e o alto-falante sem desligar a chamada: a thread reabre os fluxos no próximo ciclo.
    pub fn switch_devices(&self, choice: DeviceChoice) {
        *self.switch.lock().unwrap_or_else(|p| p.into_inner()) = Some(choice);
    }

    /// Atraso de eco medido, em ms (0 enquanto não medido).
    pub fn echo_delay_ms(&self) -> u32 {
        self.delay_ms.load(Ordering::Relaxed)
    }
}

impl Drop for CallAudio {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn lock(q: &Mutex<Queues>) -> std::sync::MutexGuard<'_, Queues> {
    q.lock().unwrap_or_else(|p| p.into_inner())
}

/// Sinais compartilhados entre a chamada e a thread de áudio.
struct Flags {
    muted: Arc<AtomicBool>,
    denoise: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    delay_ms: Arc<std::sync::atomic::AtomicU32>,
    switch: Arc<Mutex<Option<DeviceChoice>>>,
}

/// Contadores de uma chamada, sem conteúdo nenhum: só quantidades e níveis, para o log dizer onde o som parou
/// (não chegou nada, chegou silêncio, o microfone não captou).
#[derive(Default)]
struct Tally {
    sent: u32,
    received: u32,
    peak_in: u16,
    peak_mic: u16,
    reopened: u32,
    warned_silence: bool,
}

impl Tally {
    fn peak(frame: &[i16]) -> u16 {
        frame.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0)
    }

    /// Nível em porcentagem da escala (0 a 100).
    fn pct(v: u16) -> u32 {
        u32::from(v) * 100 / 32768
    }
}

fn run(
    mic_tx: async_channel::Sender<Vec<i16>>,
    spk_rx: async_channel::Receiver<Vec<i16>>,
    flags: Flags,
    ready: std::sync::mpsc::Sender<Result<(), AudioError>>,
    choice: DeviceChoice,
) {
    let Flags {
        muted,
        denoise,
        stop,
        delay_ms,
        switch,
    } = flags;
    let q = Arc::new(Mutex::new(Queues::default()));
    let broken = Arc::new(AtomicBool::new(false));
    let mut current = choice.clone();
    let mut tally = Tally::default();
    let began = std::time::Instant::now();
    let mut streams = match open_streams(&q, &choice, &broken) {
        Ok(s) => s,
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };
    #[cfg(windows)]
    let mut aec = match aec::WinAec::new() {
        Ok(a) => Some(a),
        Err(e) => {
            tracing::warn!(erro = %e, "cancelamento de eco do Windows indisponível; segue sem");
            None
        }
    };
    let _ = ready.send(Ok(()));
    #[cfg(windows)]
    raise_priority();

    let mut est = delay::DelayEstimator::new();
    let mut delay = INITIAL_DELAY;
    // Histórico da referência para alinhar com o eco (até o maior atraso procurado + folga).
    let hist_cap = delay::MAX_DELAY_MS * RATE as usize / 1000 + STEP * 4;
    let mut far_hist: VecDeque<f32> = VecDeque::with_capacity(hist_cap);
    let mut out_frame: Vec<i16> = Vec::with_capacity(CALL_FRAME);
    let mut denoiser = denoise::Denoiser::new();

    while !stop.load(Ordering::Relaxed) {
        // Troca de microfone ou alto-falante pedida (J05), ou um fluxo que parou (fone desconectado, driver
        // reiniciado): reabre os fluxos e recomeça a medir o eco.
        let asked = switch.lock().unwrap_or_else(|p| p.into_inner()).take();
        let next = asked.or_else(|| {
            broken
                .swap(false, Ordering::Relaxed)
                .then(|| current.clone())
        });
        if let Some(c) = next {
            drop(streams);
            {
                let mut g = lock(&q);
                g.mic.clear();
                g.played.clear();
            }
            streams = match open_streams(&q, &c, &broken).or_else(|e| {
                tracing::warn!(erro = %e, "dispositivo escolhido não abriu; volta ao padrão");
                open_streams(&q, &DeviceChoice::default(), &broken)
            }) {
                Ok(s) => s,
                Err(e) => {
                    tracing::error!(erro = %e, "áudio da chamada parou");
                    log_tally(&tally, began);
                    return;
                }
            };
            current = c;
            tally.reopened += 1;
            est = delay::DelayEstimator::new();
            delay = INITIAL_DELAY;
            far_hist.clear();
        }
        // O que chegou do outro lado vai para a fila do alto-falante.
        while let Ok(frame) = spk_rx.try_recv() {
            tally.received += 1;
            tally.peak_in = tally.peak_in.max(Tally::peak(&frame));
            let mut g = lock(&q);
            g.play.extend(frame.iter().map(|&s| to_f32(s)));
            let excess = g.play.len().saturating_sub(MAX_PLAY);
            g.play.drain(..excess);
        }
        loop {
            let (mic, far) = {
                let mut g = lock(&q);
                if g.mic.len() < STEP {
                    break;
                }
                let mic: Vec<f32> = g.mic.drain(..STEP).collect();
                let n = g.played.len().min(STEP);
                let mut far: Vec<f32> = g.played.drain(..n).collect();
                far.resize(STEP, 0.0);
                (mic, far)
            };
            if let Some(d) = est.push(&far, &mic) {
                delay = d.saturating_sub(STEP / 2);
                delay_ms.store((d * 1000 / RATE as usize) as u32, Ordering::Relaxed);
            }
            far_hist.extend(far.iter().copied());
            let excess = far_hist.len().saturating_sub(hist_cap);
            far_hist.drain(..excess);
            // Referência alinhada: o que tocou `delay` amostras atrás.
            let start = far_hist.len().saturating_sub(delay + STEP);
            let aligned: Vec<i16> = (0..STEP)
                .map(|i| far_hist.get(start + i).copied().map_or(0, to_i16))
                .collect();
            let mic16: Vec<i16> = mic.iter().map(|&s| to_i16(s)).collect();
            tally.peak_mic = tally.peak_mic.max(Tally::peak(&mic16));
            #[cfg(windows)]
            let clean = match aec.as_mut() {
                Some(a) => a.process(&mic16, &aligned).unwrap_or(mic16),
                None => mic16,
            };
            #[cfg(not(windows))]
            let clean = {
                let _ = &aligned;
                mic16
            };
            // Supressão de ruído: desligada, o sinal passa direto (ao religar, o modelo leva alguns ms para se ajustar).
            let clean = if denoise.load(Ordering::Relaxed) {
                denoiser.process(&clean)
            } else {
                clean
            };
            let silent = muted.load(Ordering::Relaxed);
            for s in clean {
                out_frame.push(if silent { 0 } else { s });
                if out_frame.len() == CALL_FRAME {
                    // Fila cheia: a biblioteca está atrasada; descartar é melhor que acumular atraso.
                    if mic_tx
                        .try_send(std::mem::replace(
                            &mut out_frame,
                            Vec::with_capacity(CALL_FRAME),
                        ))
                        .is_ok()
                    {
                        tally.sent += 1;
                    }
                }
            }
        }
        // Um aviso só, se a chamada já devia ter som e nada chegou (ou só chegou silêncio).
        if !tally.warned_silence && began.elapsed() > Duration::from_secs(8) {
            if tally.received == 0 {
                tally.warned_silence = true;
                tracing::warn!(
                    enviados = tally.sent,
                    "nenhum áudio chegou do outro lado em 8 s"
                );
            } else if tally.peak_in == 0 {
                tally.warned_silence = true;
                tracing::warn!(
                    recebidos = tally.received,
                    "do outro lado só chegou silêncio em 8 s"
                );
            }
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(streams);
    log_tally(&tally, began);
}

/// Resumo da chamada no log: quantidades e níveis, nada do conteúdo.
fn log_tally(t: &Tally, began: std::time::Instant) {
    tracing::info!(
        segundos = began.elapsed().as_secs(),
        quadros_enviados = t.sent,
        quadros_recebidos = t.received,
        pico_recebido_pct = Tally::pct(t.peak_in),
        pico_microfone_pct = Tally::pct(t.peak_mic),
        reaberturas = t.reopened,
        "áudio da chamada encerrado"
    );
}

/// Quadros de 60 ms de um tom (440 Hz, volume moderado, com entrada e saída suaves) para o teste do alto-falante.
pub fn tone_frames(ms: usize) -> Vec<Vec<i16>> {
    let total = RATE as usize * ms / 1000;
    let fade = (RATE as usize / 50).min(total / 2).max(1);
    let samples: Vec<i16> = (0..total)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let edge = (i.min(total - 1 - i) as f32 / fade as f32).min(1.0);
            (f32::sin(2.0 * std::f32::consts::PI * 440.0 * t) * 0.3 * edge * 32767.0) as i16
        })
        .collect();
    samples.chunks(CALL_FRAME).map(<[i16]>::to_vec).collect()
}

/// Toca um tom curto no alto-falante escolhido, pelo mesmo caminho do som de uma chamada.
pub fn test_speaker(choice: &DeviceChoice) -> Result<(), AudioError> {
    let a = CallAudio::start_with(choice)?;
    for f in tone_frames(900) {
        // No ritmo da chamada: a fila do alto-falante guarda só 200 ms.
        let _ = a.speaker.try_send(f);
        std::thread::sleep(Duration::from_millis(60));
    }
    std::thread::sleep(Duration::from_millis(300));
    Ok(())
}

/// Escuta o microfone escolhido por `secs` segundos, pelo mesmo caminho da chamada (eco e ruído inclusos), e
/// devolve o maior nível captado, de 0 a 100.
pub fn test_mic(choice: &DeviceChoice, secs: u64) -> Result<u32, AudioError> {
    let a = CallAudio::start_with(choice)?;
    let until = std::time::Instant::now() + Duration::from_secs(secs);
    let mut peak = 0u16;
    while std::time::Instant::now() < until {
        match a.mic.try_recv() {
            Ok(f) => peak = peak.max(Tally::peak(&f)),
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    Ok(Tally::pct(peak))
}

/// O dispositivo com este id, se ainda existe.
fn find(
    it: Result<impl Iterator<Item = cpal::Device>, cpal::Error>,
    id: Option<&str>,
) -> Option<cpal::Device> {
    let id = id?;
    it.ok()?.find(|d| d.id().is_ok_and(|i| i.to_string() == id))
}

/// Abre os fluxos do microfone e do alto-falante escolhidos (ou os padrão).
fn open_streams(
    q: &Arc<Mutex<Queues>>,
    choice: &DeviceChoice,
    broken: &Arc<AtomicBool>,
) -> Result<(cpal::Stream, cpal::Stream), AudioError> {
    let host = cpal::default_host();
    let input = find(host.input_devices(), choice.input.as_deref())
        .or_else(|| host.default_input_device())
        .ok_or(AudioError::NoInput)?;
    let output = find(host.output_devices(), choice.output.as_deref())
        .or_else(|| host.default_output_device())
        .ok_or(AudioError::NoOutput)?;
    let dev = |e: &dyn std::fmt::Display| AudioError::Device(e.to_string());

    let in_cfg = input.default_input_config().map_err(|e| dev(&e))?;
    let in_rate = in_cfg.sample_rate();
    let in_ch = usize::from(in_cfg.channels());
    let mut down = Resampler::new(in_rate, RATE);
    let qi = q.clone();
    let mut mono: Vec<f32> = vec![];
    let mut res: Vec<f32> = vec![];
    // Falhas curtas (um buffer atrasado) seguem sozinhas; um fluxo que parou de vez é reaberto pela thread.
    let on_err = |b: Arc<AtomicBool>| {
        move |e: cpal::Error| match e.kind() {
            cpal::ErrorKind::Xrun => tracing::debug!(erro = %e, "falha curta no fluxo de áudio"),
            cpal::ErrorKind::DeviceChanged => {
                tracing::info!("o Windows trocou o dispositivo de áudio padrão")
            }
            _ => {
                tracing::warn!(erro = %e, "fluxo de áudio parou; reabrindo");
                b.store(true, Ordering::Relaxed);
            }
        }
    };
    let in_stream = input
        .build_input_stream(
            in_cfg.config(),
            move |data: &[f32], _| {
                mono.clear();
                mono.extend(
                    data.chunks(in_ch)
                        .map(|c| c.iter().sum::<f32>() / in_ch as f32),
                );
                res.clear();
                down.process(&mono, &mut res);
                let mut g = lock(&qi);
                g.mic.extend(res.iter().copied());
                // Nunca acumular mais de 1 s (processamento parado).
                let excess = g.mic.len().saturating_sub(RATE as usize);
                g.mic.drain(..excess);
            },
            on_err(broken.clone()),
            None,
        )
        .map_err(|e| dev(&e))?;

    let out_cfg = output.default_output_config().map_err(|e| dev(&e))?;
    let out_rate = out_cfg.sample_rate();
    let out_ch = usize::from(out_cfg.channels());
    let mut up = Resampler::new(RATE, out_rate);
    let qo = q.clone();
    let mut pending: VecDeque<f32> = VecDeque::new();
    let mut chunk16: Vec<f32> = vec![];
    let mut chunk_out: Vec<f32> = vec![];
    let out_stream = output
        .build_output_stream(
            out_cfg.config(),
            move |data: &mut [f32], _| {
                let frames = data.len() / out_ch;
                while pending.len() < frames {
                    chunk16.clear();
                    {
                        let mut g = lock(&qo);
                        let n = g.play.len().min(STEP);
                        chunk16.extend(g.play.drain(..n));
                        chunk16.resize(STEP, 0.0);
                        // Referência do eco: exatamente o que vai tocar.
                        g.played.extend(chunk16.iter().copied());
                        let excess = g.played.len().saturating_sub(RATE as usize);
                        g.played.drain(..excess);
                    }
                    chunk_out.clear();
                    up.process(&chunk16, &mut chunk_out);
                    pending.extend(chunk_out.iter().copied());
                }
                for f in data.chunks_mut(out_ch) {
                    let v = pending.pop_front().unwrap_or(0.0);
                    f.iter_mut().for_each(|s| *s = v);
                }
            },
            on_err(broken.clone()),
            None,
        )
        .map_err(|e| dev(&e))?;
    tracing::info!(
        entrada_hz = in_rate,
        entrada_canais = in_ch,
        saida_hz = out_rate,
        saida_canais = out_ch,
        "áudio da chamada aberto"
    );
    in_stream.play().map_err(|e| dev(&e))?;
    out_stream.play().map_err(|e| dev(&e))?;
    Ok((in_stream, out_stream))
}

/// Prioridade de áudio (MMCSS "Pro Audio") para a thread de processamento.
#[cfg(windows)]
fn raise_priority() {
    use windows::Win32::System::Threading::AvSetMmThreadCharacteristicsW;
    use windows::core::w;
    let mut task = 0u32;
    // SAFETY: chamada documentada; o identificador devolvido é liberado quando a thread termina.
    let _ = unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task) };
}

#[cfg(test)]
mod device_tests {
    use super::*;

    /// Lista os dispositivos sem abrir nenhum; ids únicos e nomes não vazios. Uma escolha que não existe
    /// mais cai no padrão (aqui, sem abrir: só a busca).
    #[test]
    fn lists_devices_and_ignores_unknown_choice() {
        let (inputs, outputs) = devices();
        for list in [&inputs, &outputs] {
            let mut ids: Vec<_> = list.iter().map(|d| &d.id).collect();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), list.len());
            assert!(
                list.iter()
                    .all(|d| !d.name.trim().is_empty() && !d.id.is_empty())
            );
        }
        let host = cpal::default_host();
        assert!(find(host.input_devices(), Some("nao-existe")).is_none());
        assert!(find(host.input_devices(), None).is_none());
        if let Some(d) = inputs.first() {
            assert!(find(host.input_devices(), Some(&d.id)).is_some());
        }
    }

    /// O tom do teste do alto-falante: quadros de 60 ms, audível mas sem estourar, começando e terminando no zero.
    #[test]
    fn tone_is_audible_and_soft_edged() {
        let frames = tone_frames(900);
        assert_eq!(frames.len(), 15);
        assert!(frames.iter().all(|f| f.len() == CALL_FRAME));
        let all: Vec<i16> = frames.concat();
        let peak = Tally::peak(&all);
        assert!((8000..=10_500).contains(&peak), "pico {peak}");
        assert!(all[0].unsigned_abs() < 100 && all[all.len() - 1].unsigned_abs() < 600);
        assert_eq!(Tally::pct(32767), 99);
        assert_eq!(Tally::pct(0), 0);
    }
}
