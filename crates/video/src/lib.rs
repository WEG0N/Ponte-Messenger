//! Vídeo das chamadas (Fase 10b, J03), só com o que o Windows já traz (Media Foundation e WIC):
//!
//! - [`Sender`]: câmera → H.264 Constrained Baseline (Annex-B) para a biblioteca, mais a prévia local em JPEG;
//! - [`Viewer`]: H.264 recebido → quadros → JPEG mais recente para a interface.
//!
//! Cada um roda numa thread própria (os objetos COM ficam nela) e para quando é descartado.

pub mod annexb;
pub mod blur;
pub mod frame;
#[cfg(windows)]
pub mod gif;
#[cfg(windows)]
pub mod mp3;
#[cfg(windows)]
pub mod trim;

#[cfg(windows)]
pub mod camera;
#[cfg(windows)]
pub mod jpeg;
#[cfg(windows)]
pub mod mf;
#[cfg(windows)]
pub mod screen;

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Tamanho e cadência do vídeo enviado (a biblioteca marca o tempo a 15 qps).
pub const WIDTH: u32 = 640;
pub const HEIGHT: u32 = 480;
pub const FPS: u32 = 15;
const KBPS: u32 = 800;
/// Quadro-chave a cada 3 s.
const GOP: u32 = FPS * 3;

/// Quadro JPEG mais recente, com número de sequência (a interface só baixa quando muda).
#[derive(Default)]
pub struct Latest {
    seq: AtomicU64,
    jpeg: Mutex<Option<Vec<u8>>>,
}

impl Latest {
    pub fn get(&self) -> Option<(u64, Vec<u8>)> {
        let j = self
            .jpeg
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()?;
        Some((self.seq.load(Ordering::Relaxed), j))
    }
    fn set(&self, j: Vec<u8>) {
        *self.jpeg.lock().unwrap_or_else(|p| p.into_inner()) = Some(j);
        self.seq.fetch_add(1, Ordering::Relaxed);
    }
    pub fn seq(&self) -> u64 {
        self.seq.load(Ordering::Relaxed)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum VideoError {
    #[error("nenhuma câmera encontrada")]
    NoCamera,
    #[error("falha no vídeo: {0}")]
    Video(String),
}

/// De onde vêm os quadros enviados.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A câmera com este id (ou a primeira).
    Camera(Option<String>),
    /// Um monitor (o principal com `None`), J06.
    Screen(Option<String>),
}

/// Tela compartilhada.
pub const SCREEN_WIDTH: u32 = 1280;
pub const SCREEN_HEIGHT: u32 = 720;

/// Tamanho, taxa e quadro-chave de cada fonte. A cadência é sempre 15 qps (o relógio que a biblioteca usa).
#[cfg(windows)]
fn profile(src: &Source) -> (u32, u32, u32, u32) {
    match src {
        Source::Camera(_) => (WIDTH, HEIGHT, KBPS, GOP),
        // Tela: texto precisa de resolução; quadro-chave a cada 2 s para quem entra no meio.
        Source::Screen(_) => (SCREEN_WIDTH, SCREEN_HEIGHT, 1500, FPS * 2),
    }
}

/// Câmera ou tela → H.264 para a chamada (e prévia local). A fonte pode ser trocada sem trocar o canal.
pub struct Sender {
    /// Unidades de acesso Annex-B para a biblioteca.
    pub frames: async_channel::Receiver<Vec<u8>>,
    pub preview: Arc<Latest>,
    #[allow(dead_code)]
    tx: async_channel::Sender<Vec<u8>>,
    keyframe: Arc<AtomicBool>,
    /// Desfoque de fundo (só na câmera).
    blur: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    source: Source,
}

#[cfg(windows)]
enum Capture {
    Camera(camera::Camera),
    Screen(screen::Screen, std::time::Instant),
}

#[cfg(windows)]
impl Capture {
    fn open(src: &Source, w: u32, h: u32) -> Result<Self, VideoError> {
        match src {
            Source::Camera(id) => camera::Camera::open(id.as_deref(), w, h, FPS)
                .map(Capture::Camera)
                .map_err(|e| {
                    if e.code() == windows::Win32::Media::MediaFoundation::MF_E_NOT_FOUND {
                        VideoError::NoCamera
                    } else {
                        VideoError::Video(e.to_string())
                    }
                }),
            Source::Screen(m) => screen::Screen::open(w, h, m.as_deref())
                .map(|s| Capture::Screen(s, std::time::Instant::now()))
                .map_err(|e| VideoError::Video(e.to_string())),
        }
    }

    /// O próximo quadro; a tela é lida no ritmo de 15 qps.
    fn read(&mut self) -> windows::core::Result<Option<frame::Nv12>> {
        match self {
            Capture::Camera(c) => c.read(),
            Capture::Screen(s, next) => {
                let now = std::time::Instant::now();
                if *next > now {
                    std::thread::sleep(*next - now);
                }
                *next = (*next + std::time::Duration::from_millis(1000 / u64::from(FPS)))
                    .max(std::time::Instant::now());
                s.grab().map(Some)
            }
        }
    }
}

impl Sender {
    /// Liga a câmera `camera` (ou a primeira) e começa a codificar.
    #[cfg(windows)]
    pub fn start(camera: Option<String>) -> Result<Self, VideoError> {
        Self::start_source(Source::Camera(camera))
    }

    /// Começa a codificar a fonte escolhida.
    #[cfg(windows)]
    pub fn start_source(source: Source) -> Result<Self, VideoError> {
        Self::start_blurred(source, false)
    }

    /// Como [`Sender::start_source`], já com o desfoque de fundo ligado ou não desde o primeiro quadro (ligar depois
    /// deixaria passar alguns quadros com o fundo).
    #[cfg(windows)]
    pub fn start_blurred(source: Source, blur: bool) -> Result<Self, VideoError> {
        let (tx, rx) = async_channel::bounded::<Vec<u8>>(4);
        let preview = Arc::new(Latest::default());
        let keyframe = Arc::new(AtomicBool::new(false));
        let blur = Arc::new(AtomicBool::new(blur));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = spawn(&source, &tx, &preview, &keyframe, &blur, &stop)?;
        Ok(Self {
            frames: rx,
            preview,
            tx,
            keyframe,
            blur,
            stop,
            thread: Some(thread),
            source,
        })
    }

    /// Troca a fonte (câmera ↔ tela) mantendo o mesmo canal para a biblioteca. O primeiro quadro da nova fonte é
    /// quadro-chave, com os parâmetros do novo tamanho. Se a nova fonte não abre, a antiga continua.
    #[cfg(windows)]
    pub fn switch(&mut self, source: Source) -> Result<(), VideoError> {
        if source == self.source {
            return Ok(());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let thread = spawn(
            &source,
            &self.tx,
            &self.preview,
            &self.keyframe,
            &self.blur,
            &stop,
        )?;
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.stop = stop;
        self.thread = Some(thread);
        self.source = source;
        Ok(())
    }

    pub fn source(&self) -> &Source {
        &self.source
    }

    /// Sinal de "precisa de quadro-chave" (o motor liga quando o outro lado pede).
    pub fn keyframe_flag(&self) -> Arc<AtomicBool> {
        self.keyframe.clone()
    }

    /// O outro lado pediu um quadro-chave.
    pub fn request_keyframe(&self) {
        self.keyframe.store(true, Ordering::Relaxed);
    }

    /// Desfoque de fundo da câmera (a tela compartilhada nunca é borrada); vale no próximo quadro.
    pub fn set_background_blur(&self, on: bool) {
        self.blur.store(on, Ordering::Relaxed);
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.frames.close();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// A thread de captura e codificação de uma fonte; devolve depois que a fonte abriu (ou o erro).
#[cfg(windows)]
fn spawn(
    source: &Source,
    tx: &async_channel::Sender<Vec<u8>>,
    preview: &Arc<Latest>,
    keyframe: &Arc<AtomicBool>,
    blur: &Arc<AtomicBool>,
    stop: &Arc<AtomicBool>,
) -> Result<std::thread::JoinHandle<()>, VideoError> {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), VideoError>>();
    let (p2, k2, b2, s2, tx, src) = (
        preview.clone(),
        keyframe.clone(),
        blur.clone(),
        stop.clone(),
        tx.clone(),
        source.clone(),
    );
    let thread = std::thread::Builder::new()
        .name("ponte-camera".into())
        .spawn(move || {
            let (w, h, kbps, gop) = profile(&src);
            let setup = (|| {
                let cap = Capture::open(&src, w, h)?;
                let enc = mf::Encoder::new(w, h, FPS, kbps, gop)
                    .map_err(|e| VideoError::Video(e.to_string()))?;
                let jpg = jpeg::Jpeg::new().map_err(|e| VideoError::Video(e.to_string()))?;
                Ok((cap, enc, jpg))
            })();
            let (mut cap, mut enc, jpg) = match setup {
                Ok(v) => {
                    let _ = ready_tx.send(Ok(()));
                    v
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                    return;
                }
            };
            let mut n = 0u64;
            let camera = matches!(src, Source::Camera(_));
            let mut blurrer: Option<blur::BackgroundBlur> = None;
            while !s2.load(Ordering::Relaxed) {
                let mut f = match cap.read() {
                    Ok(Some(f)) => f,
                    Ok(None) => continue,
                    Err(e) => {
                        tracing::warn!(erro = %e, "captura de vídeo parou");
                        break;
                    }
                };
                // Desfoque de fundo: o modelo sobe na primeira vez e para quando desligam (libera a thread dele).
                if camera && b2.load(Ordering::Relaxed) {
                    blurrer
                        .get_or_insert_with(blur::BackgroundBlur::new)
                        .apply(&mut f);
                } else {
                    blurrer = None;
                }
                if k2.swap(false, Ordering::Relaxed) {
                    enc.force_keyframe();
                }
                match enc.encode(&f) {
                    Ok(aus) => {
                        for au in aus {
                            // Fila cheia: a rede está atrasada; descartar é melhor que acumular atraso.
                            let _ = tx.try_send(au);
                        }
                    }
                    Err(e) => tracing::warn!(erro = %e, "codificação de vídeo falhou"),
                }
                // Prévia local a ~7 qps (metade dos quadros); o espelho da câmera é feito na interface.
                if n.is_multiple_of(2)
                    && let Ok(j) = jpg.encode(&f)
                {
                    p2.set(j);
                }
                n += 1;
            }
        })
        .map_err(|e| VideoError::Video(e.to_string()))?;
    match ready_rx.recv_timeout(std::time::Duration::from_secs(8)) {
        Ok(Ok(())) => Ok(thread),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => {
            stop.store(true, Ordering::Relaxed);
            Err(VideoError::Video("a captura de vídeo não respondeu".into()))
        }
    }
}

/// H.264 recebido → quadro mais recente em JPEG.
pub struct Viewer {
    /// Unidades de acesso recebidas da chamada.
    pub input: async_channel::Sender<Vec<u8>>,
    pub latest: Arc<Latest>,
    /// Quadros que não decodificaram desde o último quadro-chave (para pedir um novo).
    pub broken: Arc<AtomicBool>,
    /// Como o outro lado segura o celular (quartos de volta, anti-horário): vale para os próximos quadros.
    pub orientation: Arc<AtomicU8>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Viewer {
    #[cfg(windows)]
    pub fn start() -> Result<Self, VideoError> {
        let (tx, rx) = async_channel::bounded::<Vec<u8>>(8);
        let latest = Arc::new(Latest::default());
        let broken = Arc::new(AtomicBool::new(false));
        let orientation = Arc::new(AtomicU8::new(0));
        let (l2, b2, o2) = (latest.clone(), broken.clone(), orientation.clone());
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), VideoError>>();
        let thread = std::thread::Builder::new()
            .name("ponte-video-in".into())
            .spawn(move || {
                let setup = mf::Decoder::new()
                    .and_then(|d| Ok((d, jpeg::Jpeg::new()?)))
                    .map_err(|e| VideoError::Video(e.to_string()));
                let (mut dec, jpg) = match setup {
                    Ok(v) => {
                        let _ = ready_tx.send(Ok(()));
                        v
                    }
                    Err(e) => {
                        let _ = ready_tx.send(Err(e));
                        return;
                    }
                };
                let mut t = 0i64;
                let mut waiting_key = true;
                while let Ok(au) = rx.recv_blocking() {
                    // Só começa (e recomeça depois de erro) num quadro-chave.
                    if waiting_key && !annexb::is_keyframe(&au) {
                        b2.store(true, Ordering::Relaxed);
                        continue;
                    }
                    waiting_key = false;
                    match dec.decode(&au, t) {
                        Ok(frames) => {
                            if let Some(f) = frames.last()
                                && let Ok(j) = jpg.encode_rotated(f, o2.load(Ordering::Relaxed))
                            {
                                l2.set(j);
                            }
                        }
                        Err(_) => {
                            waiting_key = true;
                            b2.store(true, Ordering::Relaxed);
                        }
                    }
                    t += 10_000_000 / i64::from(FPS);
                }
            })
            .map_err(|e| VideoError::Video(e.to_string()))?;
        match ready_rx.recv_timeout(std::time::Duration::from_secs(5)) {
            Ok(Ok(())) => Ok(Self {
                input: tx,
                latest,
                broken,
                orientation,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err(VideoError::Video("o decodificador não respondeu".into())),
        }
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        self.input.close();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// O caminho do vídeo recebido: unidades H.264 entram, o JPEG mais recente sai.
    #[test]
    fn viewer_turns_h264_into_jpeg() {
        let mut enc = mf::Encoder::new(WIDTH, HEIGHT, FPS, KBPS, GOP).unwrap();
        let v = Viewer::start().unwrap();
        // Uma unidade comum antes do quadro-chave é ignorada (marca "precisa de quadro-chave").
        for t in 0..20 {
            for au in enc.encode(&frame::Nv12::pattern(WIDTH, HEIGHT, t)).unwrap() {
                v.input.send_blocking(au).unwrap();
            }
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while v.latest.seq() < 5 && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let (seq, jpg) = v.latest.get().expect("quadro decodificado");
        assert!(seq >= 5, "{seq}");
        assert!(jpg.starts_with(&[0xFF, 0xD8]));
    }

    /// Câmera de verdade (precisa de uma câmera e acende a luz dela): só rodando à mão.
    #[test]
    #[ignore = "usa a câmera do computador"]
    fn camera_sends_h264() {
        let s = Sender::start(None).expect("câmera");
        let mut keys = 0;
        for _ in 0..30 {
            let au = s.frames.recv_blocking().unwrap();
            if annexb::is_keyframe(&au) {
                keys += 1;
            }
        }
        assert!(keys >= 1);
        assert!(s.preview.get().is_some());
        println!("câmeras: {:?}", camera::list());
    }
}
