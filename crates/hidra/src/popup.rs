//! A small text at the bottom of the screen that goes away by itself. It takes neither
//! clicks nor the keyboard, so a game doesn't notice it. Programs that have the screen for
//! themselves ("exclusive full screen") cover it.

use std::cell::RefCell;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateRoundRectRgn, CreateSolidBrush, DeleteObject, EndPaint, FillRect, GetDC, GetMonitorInfoW, GetTextExtentPoint32W, InvalidateRect, MonitorFromWindow, ReleaseDC,
    SelectObject, SetBkMode, SetTextColor, SetWindowRgn, TextOutW, CLEARTYPE_QUALITY, HDC, MONITORINFO, MONITOR_DEFAULTTOPRIMARY, PAINTSTRUCT, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetForegroundWindow, KillTimer, RegisterClassW, SetLayeredWindowAttributes, SetTimer, SetWindowPos, ShowWindow, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SW_HIDE, WM_PAINT, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const SHOWN_FOR_MS: u32 = 1600;
const BACKGROUND: u32 = 0x24_20_20; // blue, green, red
const WEAK: u32 = 0xB4_AE_AE;
const STRONG: u32 = 0xFF_FF_FF;

struct Popup {
    window: HWND,
    look: Look,
}

/// What it says, and how large one pixel of the design is.
#[derive(Clone, Default)]
struct Look {
    title: Vec<u16>,
    text: Vec<u16>,
    scale: f32,
}

thread_local! {
    static POPUP: RefCell<Option<Popup>> = const { RefCell::new(None) };
}

impl Look {
    fn px(&self, v: i32) -> i32 {
        (v as f32 * self.scale).round() as i32
    }

    /// Draw a line of text, or only measure it.
    ///
    /// # Safety
    /// `dc` must be valid.
    unsafe fn line(&self, dc: HDC, text: &[u16], size: i32, weight: i32, color: u32, at: Option<(i32, i32)>) -> i32 {
        let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        // SAFETY: the font is taken out of `dc` again before it is deleted; text and face
        // outlive the calls.
        unsafe {
            let font = CreateFontW(-self.px(size), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, u32::from(CLEARTYPE_QUALITY), 0, face.as_ptr());
            let old = SelectObject(dc, font);
            let mut wide = SIZE { cx: 0, cy: 0 };
            GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut wide);
            if let Some((x, y)) = at {
                SetBkMode(dc, TRANSPARENT as i32);
                SetTextColor(dc, color);
                TextOutW(dc, x, y, text.as_ptr(), text.len() as i32);
            }
            SelectObject(dc, old);
            DeleteObject(font);
            wide.cx
        }
    }

    /// Draw it all, or only measure it. Returns width and height.
    ///
    /// # Safety
    /// `dc` must be valid.
    unsafe fn draw(&self, dc: HDC, paint: bool) -> (i32, i32) {
        let at = |y| paint.then_some((self.px(22), self.px(y)));
        // SAFETY: as the caller promises; the brush is ours.
        unsafe {
            if paint {
                let brush = CreateSolidBrush(BACKGROUND);
                FillRect(dc, &RECT { left: 0, top: 0, right: 10_000, bottom: 10_000 }, brush);
                DeleteObject(brush);
            }
            let title = self.line(dc, &self.title, 13, 400, WEAK, at(11));
            let text = self.line(dc, &self.text, 20, 600, STRONG, at(28));
            (title.max(text).max(self.px(110)) + self.px(44), self.px(66))
        }
    }
}

unsafe extern "system" fn wndproc(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: the window is the one the message is for.
    unsafe {
        match message {
            WM_PAINT => {
                let mut p: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(window, &mut p);
                let look = POPUP.with(|p| p.try_borrow().ok().and_then(|p| Some(p.as_ref()?.look.clone())));
                if let Some(look) = look {
                    look.draw(dc, true);
                }
                EndPaint(window, &p);
                0
            }
            WM_TIMER => {
                KillTimer(window, w);
                ShowWindow(window, SW_HIDE);
                0
            }
            _ => DefWindowProcW(window, message, w, l),
        }
    }
}

fn create() -> HWND {
    let class: Vec<u16> = "hidra-popup\0".encode_utf16().collect();
    // SAFETY: the class name outlives the calls, and the window lives as long as we do.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: instance, lpszClassName: class.as_ptr(), ..std::mem::zeroed() });
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
        let window = CreateWindowExW(style, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 1, 1, std::ptr::null_mut(), std::ptr::null_mut(), instance, std::ptr::null());
        if !window.is_null() {
            SetLayeredWindowAttributes(window, 0, 240, LWA_ALPHA);
        }
        window
    }
}

/// Show it on the screen of the program in front. Needs the message loop of this thread.
pub fn show(title: &str, text: &str) {
    let mut look = Look { title: title.encode_utf16().collect(), text: text.encode_utf16().collect(), scale: 1.0 };
    // SAFETY: no pointers but to locals; the thread gets its own setting back at the end.
    unsafe {
        // Windows would blow the text up on a large screen otherwise.
        let before = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let window = POPUP.with(|p| p.borrow().as_ref().map(|p| p.window)).unwrap_or_else(create);
        if window.is_null() {
            tracing::warn!("no popup: {}", std::io::Error::last_os_error());
        } else {
            let screen = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
            let (mut dpi, mut dpi_y) = (96, 96);
            GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            look.scale = dpi as f32 / 96.0;
            let dc = GetDC(window);
            let (width, height) = look.draw(dc, false);
            ReleaseDC(window, dc);
            let corner = look.px(16);
            let gap = look.px(60);
            POPUP.with(|p| *p.borrow_mut() = Some(Popup { window, look }));

            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(screen, &mut info);
            let area = info.rcWork;
            // The window owns the region from here on.
            SetWindowRgn(window, CreateRoundRectRgn(0, 0, width + 1, height + 1, corner, corner), 0);
            InvalidateRect(window, std::ptr::null(), 0);
            SetWindowPos(window, HWND_TOPMOST, (area.left + area.right - width) / 2, area.bottom - height - gap, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            SetTimer(window, 1, SHOWN_FOR_MS, None);
        }
        SetThreadDpiAwarenessContext(before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Graphics::Gdi::{CreateCompatibleDC, CreateDIBSection, DeleteDC, GdiFlush, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS};

    /// Draws into memory, not on the screen.
    fn picture(look: &Look) -> (i32, i32, Vec<u8>) {
        // SAFETY: the pixels are read before the bitmap goes, and have four bytes each.
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let (w, h) = look.draw(dc, false);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            assert!(!bitmap.is_null());
            let old = SelectObject(dc, bitmap);
            look.draw(dc, true);
            GdiFlush();
            let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize).to_vec();
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            (w, h, pixels)
        }
    }

    #[test]
    fn it_fits_its_text() {
        let look = |text: &str, scale| Look { title: "Profile".encode_utf16().collect(), text: text.encode_utf16().collect(), scale };
        let (short, long) = (picture(&look("Game", 1.0)), picture(&look("A game with a rather long name", 1.0)));
        assert!(short.0 < long.0 && short.1 == long.1);
        for (w, _, p) in [&short, &long] {
            let bright = |x: i32| p.chunks(4).skip(x as usize).step_by(*w as usize).any(|c| c[1] > 120);
            assert!((0..*w).any(bright), "there is text");
            assert!((w - 20..*w).all(|x| !bright(x)), "and it isn't cut off");
        }
        assert_eq!(picture(&look("Game", 2.0)).1, short.1 * 2);

        // To look at: target/popup.bmp.
        let (w, h, p) = picture(&look("Entertainment", 2.0));
        let mut f = Vec::from(*b"BM");
        f.extend((54 + p.len() as u32).to_le_bytes());
        f.extend([0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0]);
        f.extend(w.to_le_bytes());
        f.extend((-h).to_le_bytes());
        f.extend([1, 0, 32, 0]);
        f.extend([0; 24]);
        f.extend(p);
        let _ = std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/popup.bmp"), f);
    }
}
