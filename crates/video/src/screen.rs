//! Captura da tela principal (J06) pelo GDI: copia a tela reduzida para `w × h` (filtro HALFTONE) e converte para NV12.
//! Sem dependências novas; a 5 qps em 1280×720 o custo fica baixo. Nada é gravado: os quadros vão direto ao
//! codificador. Uma janela também pode ser compartilhada: ela é desenhada pelo `PrintWindow` (mesmo coberta por
//! outras) e encaixada no quadro com faixas pretas.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CAPTUREBLT, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HALFTONE, HBITMAP, HDC, ReleaseDC,
    SRCCOPY, SelectObject, SetBrushOrgEx, SetStretchBltMode, StretchBlt,
};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

use crate::frame::Nv12;

type R<T> = windows::core::Result<T>;

fn fail() -> windows::core::Error {
    windows::core::Error::from(windows::Win32::Foundation::E_FAIL)
}

/// Um monitor do computador, em coordenadas da área de trabalho virtual.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonitorInfo {
    /// Nome do dispositivo ("\\.\DISPLAY1"), estável enquanto o monitor estiver ligado.
    pub id: String,
    pub primary: bool,
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// Monitores ligados, o principal primeiro.
pub fn monitors() -> Vec<MonitorInfo> {
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HMONITOR, MONITORINFOEXW,
    };
    use windows::core::BOOL;
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        // SAFETY: `data` é o `Vec` passado abaixo, vivo durante a enumeração; MONITORINFOEXW com o tamanho certo.
        unsafe {
            let out = &mut *(data.0 as *mut Vec<MonitorInfo>);
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if GetMonitorInfoW(m, (&raw mut info).cast()).as_bool() {
                let r = info.monitorInfo.rcMonitor;
                let name = String::from_utf16_lossy(&info.szDevice);
                out.push(MonitorInfo {
                    id: name.trim_end_matches('\0').to_owned(),
                    primary: info.monitorInfo.dwFlags & 1 != 0,
                    left: r.left,
                    top: r.top,
                    width: r.right - r.left,
                    height: r.bottom - r.top,
                });
            }
            BOOL(1)
        }
    }
    let mut out: Vec<MonitorInfo> = Vec::new();
    // SAFETY: enumeração síncrona; o ponteiro para `out` só é usado dentro dela.
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut out as isize));
    }
    out.sort_by_key(|m| !m.primary);
    out
}

/// Prefixo do id de uma janela na escolha do compartilhamento ("window:<handle>").
pub const WINDOW_PREFIX: &str = "window:";

/// Janela aberta que dá para compartilhar (J06). O título aparece só na escolha, nunca em log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: String,
    pub title: String,
}

/// Janelas abertas de outros programas (visíveis, com título, fora da bandeja e não minimizadas), na ordem da
/// área de trabalho (a de cima primeiro). As do próprio Ponte ficam de fora.
pub fn windows() -> Vec<WindowInfo> {
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongW, GetWindowTextLengthW,
        GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, WS_EX_TOOLWINDOW,
    };
    use windows::core::BOOL;
    unsafe extern "system" fn each(h: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` é o `Vec` passado abaixo, vivo durante a enumeração; as consultas só leem a janela.
        unsafe {
            let out = &mut *(data.0 as *mut Vec<WindowInfo>);
            if out.len() >= 60 || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
                return BOOL(1);
            }
            if GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
                return BOOL(1);
            }
            if (GetWindowLongW(h, GWL_EXSTYLE) as u32) & WS_EX_TOOLWINDOW.0 != 0 {
                return BOOL(1);
            }
            let mut cloaked = 0u32;
            if DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4).is_ok()
                && cloaked != 0
            {
                return BOOL(1);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&raw mut pid));
            if pid == std::process::id() {
                return BOOL(1);
            }
            let n = GetWindowTextLengthW(h);
            if n <= 0 {
                return BOOL(1);
            }
            let mut buf = vec![0u16; n as usize + 1];
            let got = GetWindowTextW(h, &mut buf).max(0) as usize;
            let title = String::from_utf16_lossy(&buf[..got.min(buf.len())])
                .trim()
                .to_owned();
            if !title.is_empty() {
                out.push(WindowInfo {
                    id: format!("{WINDOW_PREFIX}{}", h.0 as isize),
                    title,
                });
            }
            BOOL(1)
        }
    }
    let mut out: Vec<WindowInfo> = Vec::new();
    // SAFETY: enumeração síncrona; o ponteiro para `out` só é usado dentro dela.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut out as isize));
    }
    out
}

/// Onde a janela de `src` (largura, altura) cabe em `dst` sem distorcer: (x, y, largura, altura), centralizada.
pub fn fit(src: (i32, i32), dst: (i32, i32)) -> (i32, i32, i32, i32) {
    let (sw, sh) = (i64::from(src.0.max(1)), i64::from(src.1.max(1)));
    let (dw, dh) = (i64::from(dst.0), i64::from(dst.1));
    let (w, h) = if sw * dh > sh * dw {
        (dw, (sh * dw / sw).max(1))
    } else {
        ((sw * dh / sh).max(1), dh)
    };
    (
        ((dw - w) / 2) as i32,
        ((dh - h) / 2) as i32,
        w as i32,
        h as i32,
    )
}

/// Cópia da janela compartilhada no tamanho dela (refeita quando a janela muda de tamanho).
struct WindowCopy {
    hwnd: HWND,
    dc: Option<(HDC, HBITMAP, i32, i32)>,
}

/// Captura repetida de um monitor (o principal, se nenhum for escolhido) ou de uma janela.
pub struct Screen {
    width: u32,
    height: u32,
    /// Retângulo do monitor na área de trabalho virtual.
    src: (i32, i32, i32, i32),
    screen: HDC,
    mem: HDC,
    bmp: HBITMAP,
    buf: Vec<u8>,
    window: Option<WindowCopy>,
}

// SAFETY: os handles do GDI são usados só pela thread dona da captura (a thread de vídeo).
unsafe impl Send for Screen {}

impl Screen {
    /// Prepara a captura do monitor `monitor` (ou do principal) em `width × height` (pares). Um id
    /// "window:<handle>" (de [`windows`]) captura aquela janela.
    pub fn open(width: u32, height: u32, monitor: Option<&str>) -> R<Self> {
        let (w, h) = (width & !1, height & !1);
        let window = match monitor.and_then(|m| m.strip_prefix(WINDOW_PREFIX)) {
            Some(raw) => {
                let hwnd =
                    HWND(raw.parse::<isize>().map_err(|_| fail())? as *mut core::ffi::c_void);
                // SAFETY: só consulta se o handle ainda é uma janela.
                if !unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(hwnd)) }
                    .as_bool()
                {
                    return Err(fail());
                }
                Some(WindowCopy { hwnd, dc: None })
            }
            None => None,
        };
        let src = monitor
            .and_then(|id| monitors().into_iter().find(|m| m.id == id))
            .map(|m| (m.left, m.top, m.width, m.height))
            // SAFETY: consulta simples de métricas.
            .unwrap_or_else(|| unsafe {
                (
                    0,
                    0,
                    GetSystemMetrics(SM_CXSCREEN),
                    GetSystemMetrics(SM_CYSCREEN),
                )
            });
        // SAFETY: chamadas documentadas do GDI; os handles são liberados no Drop (ou aqui, em caso de falha).
        unsafe {
            let screen = GetDC(None);
            if screen.is_invalid() {
                return Err(fail());
            }
            let mem = CreateCompatibleDC(Some(screen));
            if mem.is_invalid() {
                ReleaseDC(None, screen);
                return Err(fail());
            }
            let bmp = CreateCompatibleBitmap(screen, w as i32, h as i32);
            if bmp.is_invalid() {
                let _ = DeleteDC(mem);
                ReleaseDC(None, screen);
                return Err(fail());
            }
            SelectObject(mem, bmp.into());
            SetStretchBltMode(mem, HALFTONE);
            let _ = SetBrushOrgEx(mem, 0, 0, None);
            Ok(Self {
                width: w,
                height: h,
                src,
                screen,
                mem,
                bmp,
                buf: vec![0; (w * h * 4) as usize],
                window,
            })
        }
    }

    /// Um quadro da tela agora.
    pub fn grab(&mut self) -> R<Nv12> {
        let (w, h) = (self.width as i32, self.height as i32);
        // SAFETY: os DCs e o bitmap são válidos enquanto `self` vive; `buf` tem w*h*4 bytes, o que o BITMAPINFO pede
        // (32 bits por pixel, de cima para baixo).
        unsafe {
            if self.window.is_some() {
                self.draw_window()?;
            } else {
                let (sx, sy, sw, sh) = self.src;
                StretchBlt(
                    self.mem,
                    0,
                    0,
                    w,
                    h,
                    Some(self.screen),
                    sx,
                    sy,
                    sw,
                    sh,
                    SRCCOPY | CAPTUREBLT,
                )
                .ok()?;
            }
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let lines = GetDIBits(
                self.mem,
                self.bmp,
                0,
                h as u32,
                Some(self.buf.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            );
            if lines != h {
                return Err(fail());
            }
        }
        Ok(Nv12::from_bgra(self.width, self.height, &self.buf))
    }

    /// Desenha a janela compartilhada no quadro, encaixada com faixas pretas. Fechada a janela, dá erro.
    unsafe fn draw_window(&mut self) -> R<()> {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::Gdi::{BLACKNESS, PatBlt};
        use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
        use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindow};
        /// Pede o conteúdo inteiro da janela, também o desenhado pela GPU.
        const PW_RENDERFULLCONTENT: PRINT_WINDOW_FLAGS = PRINT_WINDOW_FLAGS(2);
        let (w, h) = (self.width as i32, self.height as i32);
        let screen = self.screen;
        let Some(win) = self.window.as_mut() else {
            return Err(fail());
        };
        // SAFETY: handles válidos (os do GDI criados aqui ou em `open`); a janela é conferida antes de usar.
        unsafe {
            if !IsWindow(Some(win.hwnd)).as_bool() {
                return Err(fail());
            }
            let mut r = RECT::default();
            GetWindowRect(win.hwnd, &mut r)?;
            let (ww, wh) = (r.right - r.left, r.bottom - r.top);
            if ww <= 0 || wh <= 0 {
                return Err(fail());
            }
            if win.dc.is_none_or(|(_, _, cw, ch)| (cw, ch) != (ww, wh)) {
                if let Some((dc, bmp, _, _)) = win.dc.take() {
                    let _ = DeleteObject(bmp.into());
                    let _ = DeleteDC(dc);
                }
                let dc = CreateCompatibleDC(Some(screen));
                if dc.is_invalid() {
                    return Err(fail());
                }
                let bmp = CreateCompatibleBitmap(screen, ww, wh);
                if bmp.is_invalid() {
                    let _ = DeleteDC(dc);
                    return Err(fail());
                }
                SelectObject(dc, bmp.into());
                win.dc = Some((dc, bmp, ww, wh));
            }
            let Some((dc, _, _, _)) = win.dc else {
                return Err(fail());
            };
            if !PrintWindow(win.hwnd, dc, PW_RENDERFULLCONTENT).as_bool() {
                return Err(fail());
            }
            PatBlt(self.mem, 0, 0, w, h, BLACKNESS).ok()?;
            let (x, y, fw, fh) = fit((ww, wh), (w, h));
            StretchBlt(self.mem, x, y, fw, fh, Some(dc), 0, 0, ww, wh, SRCCOPY).ok()?;
        }
        Ok(())
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        // SAFETY: handles criados em `open` e ainda não liberados.
        unsafe {
            if let Some((dc, bmp, _, _)) = self.window.as_mut().and_then(|w| w.dc.take()) {
                let _ = DeleteObject(bmp.into());
                let _ = DeleteDC(dc);
            }
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.mem);
            ReleaseDC(None, self.screen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_at_least_one_monitor_primary_first() {
        let m = monitors();
        assert!(!m.is_empty());
        assert!(m[0].primary);
        assert!(m[0].width > 0 && m[0].height > 0);
    }

    #[test]
    fn window_fits_with_bars() {
        // Janela larga num quadro 16:9: faixas em cima e embaixo.
        assert_eq!(fit((2000, 500), (1280, 720)), (0, 200, 1280, 320));
        // Janela alta: faixas dos lados.
        assert_eq!(fit((500, 1000), (1280, 720)), (460, 0, 360, 720));
        // Mesma proporção: ocupa tudo.
        assert_eq!(fit((1920, 1080), (1280, 720)), (0, 0, 1280, 720));
    }

    #[test]
    fn bad_window_id_fails() {
        assert!(Screen::open(320, 240, Some("window:abc")).is_err());
        assert!(Screen::open(320, 240, Some("window:0")).is_err());
    }

    /// Captura uma janela criada pelo próprio teste (fora da área visível, sem ícone na barra de tarefas).
    #[test]
    fn captures_own_window() {
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        };
        use windows::core::w;
        // SAFETY: janela simples ("STATIC") criada e destruída nesta thread.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                w!("teste de captura"),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                -4000,
                -4000,
                400,
                300,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        // A janela se desenha antes da captura (esta thread não tem laço de mensagens).
        {
            use windows::Win32::Graphics::Gdi::UpdateWindow;
            use windows::Win32::UI::WindowsAndMessaging::{
                DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
            };
            // SAFETY: mensagens da janela criada nesta thread.
            unsafe {
                let _ = UpdateWindow(hwnd);
                for _ in 0..10 {
                    let mut m = MSG::default();
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
        }
        let id = format!("{WINDOW_PREFIX}{}", hwnd.0 as isize);
        let mut s = Screen::open(320, 240, Some(&id)).unwrap();
        // O meio do quadro é a janela (cinza claro do fundo), não a faixa preta. Com a máquina carregada (testes em
        // paralelo com o build de release), a 1ª pintura pode atrasar: tenta algumas vezes antes de reprovar.
        let mut mid = 0;
        for _ in 0..20 {
            let f = s.grab().unwrap();
            assert_eq!((f.width, f.height), (320, 240));
            mid = f.data[(120 * 320 + 160) as usize];
            if mid > 60 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        assert!(mid > 60, "meio do quadro escuro demais: {mid}");
        drop(s);
        // SAFETY: a janela criada acima.
        unsafe { DestroyWindow(hwnd) }.unwrap();
        assert!(Screen::open(320, 240, Some(&id)).is_err());
        // As janelas do próprio processo não aparecem na escolha.
        assert!(windows().iter().all(|w| w.id != id));
    }

    /// Lê a tela do usuário: só roda à mão, com ele presente (`cargo test -p ponte-video -- --ignored screen`).
    #[test]
    #[ignore = "lê a tela do computador"]
    fn screen_grabs_frames() {
        let mut s = Screen::open(1280, 720, None).unwrap();
        let f = s.grab().unwrap();
        assert_eq!((f.width, f.height), (1280, 720));
        assert_eq!(f.data.len(), Nv12::len_for(1280, 720));
    }
}
