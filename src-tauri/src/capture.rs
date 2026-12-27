//! One picture of the game window, for the Siege Planner (spec 0006; ADR 0006).
//!
//! `siege_planner.rs` calls this once per press of its hotkey and at no other
//! time. The picture is copied from the screen (the desktop as Windows shows
//! it), not from the game: no game memory is read, nothing is injected and
//! nothing is sent to the game. It stays in memory until the Siege Planner
//! window has taken it; it is never written to disk and never leaves the
//! computer.

use crate::core::layout::WindowRect;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;

const FILE_HEADER: usize = 14;
const INFO_HEADER: usize = 40;
/// Larger than any monitor; guards the buffer size against a broken rectangle.
const MAX_SIDE: i32 = 16_384;

/// A window's client area (the part the game draws, without title bar and
/// borders) in physical screen pixels.
pub fn client_area(hwnd: HWND) -> Option<WindowRect> {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    let mut origin = POINT { x: 0, y: 0 };
    unsafe {
        if GetClientRect(hwnd, &mut r) == 0 || ClientToScreen(hwnd, &mut origin) == 0 {
            return None;
        }
    }
    let rect = WindowRect { x: origin.x, y: origin.y, width: r.right - r.left, height: r.bottom - r.top };
    (rect.width > 0 && rect.height > 0).then_some(rect)
}

/// Copies a rectangle of the screen: its pixels as B, G, R, A bytes, top row
/// first. `None` if Windows refuses any step.
pub fn screen_pixels(rect: WindowRect) -> Option<Vec<u8>> {
    let (width, height) = (rect.width, rect.height);
    if width <= 0 || height <= 0 || width > MAX_SIDE || height > MAX_SIDE {
        return None;
    }
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let copied = unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let mut copied = false;
        if !memory.is_null() && !bitmap.is_null() {
            let previous = SelectObject(memory, bitmap);
            let blitted = BitBlt(memory, 0, 0, width, height, screen, rect.x, rect.y, SRCCOPY) != 0;
            // GetDIBits wants the bitmap out of the device context again.
            SelectObject(memory, previous);
            if blitted {
                let mut info: BITMAPINFO = std::mem::zeroed();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height, // top row first
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..std::mem::zeroed()
                };
                let rows = GetDIBits(memory, bitmap, 0, height as u32, pixels.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
                copied = rows == height;
            }
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        if !memory.is_null() {
            DeleteDC(memory);
        }
        ReleaseDC(std::ptr::null_mut(), screen);
        copied
    };
    copied.then_some(pixels)
}

/// A BMP file of B, G, R, A pixels (top row first), which the Siege Planner
/// page decodes like any image. The fourth byte of every pixel is set to
/// opaque: the screen copy leaves it undefined. Pure.
pub fn bmp(width: u32, height: u32, mut pixels: Vec<u8>) -> Vec<u8> {
    debug_assert_eq!(pixels.len(), width as usize * height as usize * 4);
    for pixel in pixels.chunks_exact_mut(4) {
        pixel[3] = 0xFF;
    }
    let offset = (FILE_HEADER + INFO_HEADER) as u32;
    let size = offset + pixels.len() as u32;
    let mut file = Vec::with_capacity(size as usize);
    file.extend_from_slice(b"BM");
    file.extend_from_slice(&size.to_le_bytes());
    file.extend_from_slice(&0u32.to_le_bytes()); // reserved
    file.extend_from_slice(&offset.to_le_bytes());
    file.extend_from_slice(&(INFO_HEADER as u32).to_le_bytes());
    file.extend_from_slice(&(width as i32).to_le_bytes());
    file.extend_from_slice(&(-(height as i32)).to_le_bytes()); // top row first
    file.extend_from_slice(&1u16.to_le_bytes()); // planes
    file.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
    file.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB: not compressed
    file.extend_from_slice(&(pixels.len() as u32).to_le_bytes());
    file.extend_from_slice(&[0u8; 16]); // resolution and palette: unused
    file.extend_from_slice(&pixels);
    file
}

/// True if every pixel has the same colour: what a screen copy of a game in
/// exclusive fullscreen looks like (all black). Pure.
pub fn is_blank(pixels: &[u8]) -> bool {
    let Some(first) = pixels.get(..3) else { return true };
    pixels.chunks_exact(4).all(|p| &p[..3] == first)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bmp_has_a_top_down_32_bit_header_and_opaque_pixels() {
        // 2 x 1 pixels: blue and red, with whatever in the fourth byte.
        let file = bmp(2, 1, vec![255, 0, 0, 0, 0, 0, 255, 7]);
        assert_eq!(&file[..2], b"BM");
        assert_eq!(u32::from_le_bytes(file[2..6].try_into().unwrap()), 54 + 8);
        assert_eq!(u32::from_le_bytes(file[10..14].try_into().unwrap()), 54);
        assert_eq!(u32::from_le_bytes(file[14..18].try_into().unwrap()), 40);
        assert_eq!(i32::from_le_bytes(file[18..22].try_into().unwrap()), 2);
        assert_eq!(i32::from_le_bytes(file[22..26].try_into().unwrap()), -1);
        assert_eq!(u16::from_le_bytes(file[26..28].try_into().unwrap()), 1);
        assert_eq!(u16::from_le_bytes(file[28..30].try_into().unwrap()), 32);
        assert_eq!(u32::from_le_bytes(file[30..34].try_into().unwrap()), 0);
        assert_eq!(file.len(), 62);
        assert_eq!(&file[54..], &[255, 0, 0, 255, 0, 0, 255, 255]);
    }

    /// Needs a desktop session, so it runs only on request:
    /// `cargo test screen_copy -- --ignored`.
    #[test]
    #[ignore]
    fn a_screen_copy_has_the_asked_size_and_is_not_blank() {
        let rect = WindowRect { x: 0, y: 0, width: 640, height: 360 };
        let pixels = screen_pixels(rect).expect("Windows gives a picture of the screen");
        assert_eq!(pixels.len(), 640 * 360 * 4);
        assert!(!is_blank(&pixels));
        assert!(screen_pixels(WindowRect { x: 0, y: 0, width: 0, height: 10 }).is_none());
    }

    #[test]
    fn a_picture_of_one_colour_is_blank() {
        assert!(is_blank(&[]));
        assert!(is_blank(&[0, 0, 0, 0, 0, 0, 0, 255]));
        assert!(!is_blank(&[0, 0, 0, 0, 0, 1, 0, 0]));
    }
}
