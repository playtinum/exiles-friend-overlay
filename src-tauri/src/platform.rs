//! Thin Win32 glue: foreground detection, process check, key state, clocks,
//! window styles, registry, opening the browser. Reads no game memory and
//! sends no input (ADR 0002); the one input the app ever sends, the Price
//! Check's and Crafting's item copy, is in `item_copy.rs` (ADR 0004).
//! The one picture of the screen the app ever takes, the Siege Planner's, is
//! in `capture.rs` (ADR 0007).

use crate::core::hotkey::{ActionHotkey, MoveHotkey};
use crate::core::layout::WindowRect;
use crate::core::timer::{TimePoint, Wall};
use std::path::PathBuf;
use std::sync::Mutex;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HWND, INVALID_HANDLE_VALUE, RECT, SYSTEMTIME};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, SetWindowLongPtrW,
    SetWindowPos, GWL_EXSTYLE, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW,
};

fn key_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(vk as i32) as u16 & 0x8000) != 0 }
}

/// True while every modifier of the move hotkey is held (other keys are ignored).
pub fn hotkey_held(key: MoveHotkey) -> bool {
    (!key.ctrl || key_down(VK_CONTROL))
        && (!key.shift || key_down(VK_SHIFT))
        && (!key.alt || key_down(VK_MENU))
}

/// True while the action hotkey's key and exactly its modifiers are down (an
/// extra Ctrl, Shift or Alt means no match).
pub fn action_hotkey_down(key: ActionHotkey) -> bool {
    key_down(key.key.to_vk())
        && key.ctrl == key_down(VK_CONTROL)
        && key.shift == key_down(VK_SHIFT)
        && key.alt == key_down(VK_MENU)
}

/// Now, as a timer time point: local wall clock and `GetTickCount64()` (the
/// clock of the Client Log's `<ticks>` column; verified for spec 0002).
pub fn now() -> TimePoint {
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut st) };
    let wall = Wall::new(
        i64::from(st.wYear),
        u32::from(st.wMonth),
        u32::from(st.wDay),
        u32::from(st.wHour),
        u32::from(st.wMinute),
        u32::from(st.wSecond),
    )
    .unwrap_or_default();
    TimePoint {
        wall,
        ticks: Some(unsafe { GetTickCount64() }),
    }
}

/// Milliseconds of OS uptime, for hotkey timing.
pub fn tick_ms() -> u64 {
    unsafe { GetTickCount64() }
}

/// Keeps an Overlay window from ever taking focus away from the game and
/// out of Alt+Tab: sets `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` if either is
/// missing. The window library rewrites the extended style from its own
/// flags whenever one changes (e.g. click-through on and off), which drops
/// `WS_EX_TOOLWINDOW` (and `WS_EX_NOACTIVATE` unless the window is created
/// non-focusable), so the overlay loop calls this on every pass. Returns
/// whether it had to change the style.
pub fn ensure_non_activating(hwnd: HWND) -> bool {
    let wanted = (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) as isize;
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if style & wanted == wanted {
            return false;
        }
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | wanted);
        true
    }
}

/// A window's outer rectangle in physical screen pixels (cheap; no round
/// trip to the main thread).
pub fn window_rect(hwnd: HWND) -> Option<WindowRect> {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetWindowRect(hwnd, &mut r) } == 0 {
        return None;
    }
    Some(WindowRect { x: r.left, y: r.top, width: r.right - r.left, height: r.bottom - r.top })
}

/// The window's scale factor (its monitor's DPI / 96).
pub fn window_scale(hwnd: HWND) -> f64 {
    match unsafe { GetDpiForWindow(hwnd) } {
        0 => 1.0,
        dpi => f64::from(dpi) / 96.0,
    }
}

/// Moves and resizes a window in one step without activating it or
/// changing its z-order (an Overlay window must never take focus).
pub fn set_window_rect(hwnd: HWND, r: WindowRect) -> bool {
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            r.x,
            r.y,
            r.width,
            r.height,
            SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER,
        ) != 0
    }
}

fn is_game_exe(file_name: &str) -> bool {
    file_name.to_ascii_lowercase().starts_with("pathofexile")
}

/// Who owns the foreground window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Foreground {
    /// A PoE2 client process (`PathOfExile*.exe`).
    Game,
    /// This app (the Overlay or the Settings window).
    OwnApp,
    Other,
}

/// The last foreground process and what it was, so the 50 ms loop does not
/// open the process every time.
static FOREGROUND_CACHE: Mutex<Option<(u32, Foreground)>> = Mutex::new(None);

pub fn foreground() -> Foreground {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return Foreground::Other;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return Foreground::Other;
        }
        if pid == GetCurrentProcessId() {
            return Foreground::OwnApp;
        }
        let mut cache = FOREGROUND_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((cached_pid, kind)) = *cache {
            if cached_pid == pid {
                return kind;
            }
        }
        let kind = match process_file_name(pid) {
            Some(name) if is_game_exe(&name) => Foreground::Game,
            Some(_) => Foreground::Other,
            // Not cached: the process may be starting up or access may vary.
            None => return Foreground::Other,
        };
        *cache = Some((pid, kind));
        kind
    }
}

fn process_file_name(pid: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit(['\\', '/']).next().map(str::to_owned)
    }
}

/// Whether any `PathOfExile*.exe` process exists (process names only, via a
/// Toolhelp snapshot). `true` if the snapshot fails, so a failure never
/// pauses the display.
pub fn game_process_running() -> bool {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE || snapshot.is_null() {
            return true;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut found = false;
        let mut ok = Process32FirstW(snapshot, &mut entry) != 0;
        while ok {
            let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
            if is_game_exe(&String::from_utf16_lossy(&entry.szExeFile[..len])) {
                found = true;
                break;
            }
            ok = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        found
    }
}

/// Steam's install folder, `SteamPath` under `HKCU\Software\Valve\Steam`
/// (stored with forward slashes, e.g. `c:/program files (x86)/steam`).
pub fn steam_path() -> Option<PathBuf> {
    let subkey: Vec<u16> = "Software\\Valve\\Steam\0".encode_utf16().collect();
    let value: Vec<u16> = "SteamPath\0".encode_utf16().collect();
    let mut buf = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buf) as u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if rc != ERROR_SUCCESS {
        return None;
    }
    let units = &buf[..(size as usize / 2).min(buf.len())];
    let len = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    let path = String::from_utf16(&units[..len]).ok()?;
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// Opens an `https://` address in the default browser. Used only for the
/// Trade Site's search address, which `trade.rs` builds (spec 0004).
pub fn open_in_browser(url: &str) -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    if !url.starts_with("https://") {
        return false;
    }
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let (verb, target) = (wide("open"), wide(url));
    let result = unsafe {
        ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), target.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL)
    };
    result as isize > 32
}
