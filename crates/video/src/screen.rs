//! Captura da tela principal (J06) pelo GDI: copia a tela reduzida para `w × h` (filtro HALFTONE) e converte para NV12.
//! Sem dependências novas; a 5 qps em 1280×720 o custo fica baixo. Nada é gravado: os quadros vão direto ao
//! codificador.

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

/// Captura repetida da tela principal.
pub struct Screen {
    width: u32,
    height: u32,
    screen: HDC,
    mem: HDC,
    bmp: HBITMAP,
    buf: Vec<u8>,
}

// SAFETY: os handles do GDI são usados só pela thread dona da captura (a thread de vídeo).
unsafe impl Send for Screen {}

impl Screen {
    /// Prepara a captura em `width × height` (pares).
    pub fn open(width: u32, height: u32) -> R<Self> {
        let (w, h) = (width & !1, height & !1);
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
                screen,
                mem,
                bmp,
                buf: vec![0; (w * h * 4) as usize],
            })
        }
    }

    /// Um quadro da tela agora.
    pub fn grab(&mut self) -> R<Nv12> {
        let (w, h) = (self.width as i32, self.height as i32);
        // SAFETY: os DCs e o bitmap são válidos enquanto `self` vive; `buf` tem w*h*4 bytes, o que o BITMAPINFO pede
        // (32 bits por pixel, de cima para baixo).
        unsafe {
            let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            StretchBlt(
                self.mem,
                0,
                0,
                w,
                h,
                Some(self.screen),
                0,
                0,
                sw,
                sh,
                SRCCOPY | CAPTUREBLT,
            )
            .ok()?;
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
}

impl Drop for Screen {
    fn drop(&mut self) {
        // SAFETY: handles criados em `open` e ainda não liberados.
        unsafe {
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.mem);
            ReleaseDC(None, self.screen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lê a tela do usuário: só roda à mão, com ele presente (`cargo test -p ponte-video -- --ignored screen`).
    #[test]
    #[ignore = "lê a tela do computador"]
    fn screen_grabs_frames() {
        let mut s = Screen::open(1280, 720).unwrap();
        let f = s.grab().unwrap();
        assert_eq!((f.width, f.height), (1280, 720));
        assert_eq!(f.data.len(), Nv12::len_for(1280, 720));
    }
}
