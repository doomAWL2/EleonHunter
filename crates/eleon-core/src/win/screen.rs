//! Screen capture with GDI BitBlt (the same idea as Python's mss).

use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

use crate::vision::Frame;

/// Tell Windows that this process handles DPI itself, so screen pixels and
/// mouse coordinates use the same physical scale.
pub fn init_dpi() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Size of the primary monitor in pixels.
pub fn screen_size() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// Copy a rectangle of the primary monitor into a BGRA frame.
pub fn capture(x: i32, y: i32, width: i32, height: i32) -> Result<Frame, String> {
    if width <= 0 || height <= 0 {
        return Err("The capture area is empty.".to_string());
    }
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return Err("Could not open the screen for reading.".to_string());
        }
        let mem = CreateCompatibleDC(Some(screen));
        if mem.is_invalid() {
            ReleaseDC(None, screen);
            return Err("Could not prepare the screen buffer.".to_string());
        }
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        if bitmap.is_invalid() {
            let _ = DeleteDC(mem);
            ReleaseDC(None, screen);
            return Err("Could not allocate the screen image.".to_string());
        }
        let old = SelectObject(mem, bitmap.into());
        let copied = BitBlt(mem, 0, 0, width, height, Some(screen), x, y, SRCCOPY);
        let mut result = Err("Could not copy the screen image.".to_string());
        if copied.is_ok() {
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height, // top-down rows
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                bmiColors: [RGBQUAD::default(); 1],
            };
            let mut frame = Frame::new(width as usize, height as usize);
            let lines = GetDIBits(
                mem,
                bitmap,
                0,
                height as u32,
                Some(frame.bgra.as_mut_ptr() as *mut std::ffi::c_void),
                &mut info,
                DIB_RGB_COLORS,
            );
            if lines != 0 {
                // GDI leaves the alpha byte at 0; make the frame opaque.
                for px in frame.bgra.chunks_exact_mut(4) {
                    px[3] = 255;
                }
                result = Ok(frame);
            }
        }
        SelectObject(mem, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        result
    }
}

/// Capture the whole primary monitor.
pub fn full_screen() -> Result<Frame, String> {
    let (width, height) = screen_size();
    capture(0, 0, width, height)
}
