//! The one thing the app ever sends to the game (ADR 0004, ADR 0006): the
//! game's own item copy, and the single clipboard read after it. Used by the
//! Price Check hotkey (spec 0004) and the Crafting hotkey (spec 0005), each
//! behind its own Module switch: one press, one copy, one read.
//!
//! The copy and the clipboard read follow LazyPoe2's `item_copy.rs`
//! (GPL-3.0, ADR 0005).

use std::time::{Duration, Instant};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard,
};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VK_CONTROL, VK_MENU,
    VK_SHIFT,
};

const VK_C: u16 = 0x43;
const CF_UNICODETEXT: u32 = 13;
/// How long the game gets to copy the hovered Item.
const COPY_TIMEOUT: Duration = Duration::from_millis(1000);
/// Once the clipboard changed, how long it must hold still before the one read.
const SETTLE: Duration = Duration::from_millis(60);
const KEY_GAP: Duration = Duration::from_millis(25);

/// Whether a key or mouse button is down right now (only observed).
pub(crate) fn key_down(vk: u16) -> bool {
    unsafe { (GetAsyncKeyState(i32::from(vk)) as u16 & 0x8000) != 0 }
}

fn key(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 },
        },
    }
}

/// The key events of the game's own item copy, given which keys are held:
/// release the hotkey's key and Shift/Alt (they would change the copy), then
/// Ctrl+C, pressing Ctrl only if it is not already down. Pure.
fn copy_keys(hotkey_vk: u16, held: impl Fn(u16) -> bool) -> Vec<(u16, bool)> {
    let mut keys = Vec::new();
    for vk in [hotkey_vk, VK_SHIFT, VK_MENU] {
        if held(vk) {
            keys.push((vk, true));
        }
    }
    let ctrl_held = held(VK_CONTROL);
    if !ctrl_held {
        keys.push((VK_CONTROL, false));
    }
    keys.push((VK_C, false));
    keys.push((VK_C, true));
    if !ctrl_held {
        keys.push((VK_CONTROL, true));
    }
    keys
}

/// Item Text starts with this line (English client only, spec 0004).
fn is_item_text(text: &str) -> bool {
    text.starts_with("Item Class: ")
}

/// One copy in the game, one clipboard read. `None` if the game copied
/// nothing in time or the text is not an Item's. The clipboard's sequence
/// number tells when it changed without reading it; the text is read a single
/// time and never written back.
pub fn copy_hovered_item(hotkey_vk: u16) -> Option<String> {
    let before = unsafe { GetClipboardSequenceNumber() };
    for (i, (vk, up)) in copy_keys(hotkey_vk, key_down).into_iter().enumerate() {
        if i > 0 {
            std::thread::sleep(KEY_GAP);
        }
        let input = key(vk, up);
        unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
    }

    let started = Instant::now();
    let mut seen = unsafe { GetClipboardSequenceNumber() };
    while seen == before {
        if started.elapsed() > COPY_TIMEOUT {
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
        seen = unsafe { GetClipboardSequenceNumber() };
    }
    // The game may write in several steps (a long unique): wait until the number holds still.
    let mut still = Instant::now();
    while still.elapsed() < SETTLE && started.elapsed() < COPY_TIMEOUT * 2 {
        std::thread::sleep(Duration::from_millis(10));
        let now = unsafe { GetClipboardSequenceNumber() };
        if now != seen {
            seen = now;
            still = Instant::now();
        }
    }
    read_clipboard_text().filter(|text| is_item_text(text))
}

fn read_clipboard_text() -> Option<String> {
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let handle = GetClipboardData(CF_UNICODETEXT);
        let mut text = None;
        if !handle.is_null() {
            let data = GlobalLock(handle) as *const u16;
            if !data.is_null() {
                let max = GlobalSize(handle) / 2;
                let units = std::slice::from_raw_parts(data, max);
                let len = units.iter().position(|&u| u == 0).unwrap_or(max);
                text = Some(String::from_utf16_lossy(&units[..len]));
                GlobalUnlock(handle);
            }
        }
        CloseClipboard();
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copy_is_ctrl_c_with_the_hotkeys_keys_released() {
        const F: u16 = 0x46;
        // Alt+F held: release F and Alt, then Ctrl+C with Ctrl pressed and released.
        let held = |vk: u16| vk == F || vk == VK_MENU;
        assert_eq!(copy_keys(F, held), [(F, true), (VK_MENU, true), (VK_CONTROL, false), (VK_C, false), (VK_C, true), (VK_CONTROL, true)]);
        // Ctrl+D held: Ctrl stays down, only C is sent.
        let held = |vk: u16| vk == 0x44 || vk == VK_CONTROL;
        assert_eq!(copy_keys(0x44, held), [(0x44, true), (VK_C, false), (VK_C, true)]);
        // Keys already released by the time the hotkey fires.
        assert_eq!(copy_keys(F, |_| false), [(VK_CONTROL, false), (VK_C, false), (VK_C, true), (VK_CONTROL, true)]);
        // Exactly one C press in every case: one copy per key press.
        for held in [0u16, F, VK_SHIFT, VK_CONTROL] {
            let keys = copy_keys(F, |vk| vk == held);
            assert_eq!(keys.iter().filter(|k| **k == (VK_C, false)).count(), 1);
        }
    }

    #[test]
    fn only_english_item_text_is_taken() {
        assert!(is_item_text("Item Class: Gloves\nRarity: Rare"));
        for text in ["", "hello", "Rarity: Rare", "Classe d'objet : Dagues", " Item Class: Gloves", "item class: gloves"] {
            assert!(!is_item_text(text), "{text:?}");
        }
    }
}
