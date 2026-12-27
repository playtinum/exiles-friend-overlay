//! The log file `%APPDATA%\ExilesFriend\exiles-friend.log`: what the app did
//! and what went wrong, one line each with the local time, so a problem can
//! be traced afterwards (a release build has no console). When the file
//! passes 1 MB it becomes `exiles-friend.old.log` and a new one starts.
//!
//! Logged: start, config and window problems, each Price Check (the Item's
//! first lines), each Trade Site request (kind, status, time, limits) and
//! every error shown to the user, and each Siege Planner picture (its size
//! and how long it took, never the picture). Never logged: the clipboard when it holds
//! no Item, anything of the Client Log's chat.

use std::io::Write;

const FILE: &str = "exiles-friend.log";
const OLD_FILE: &str = "exiles-friend.old.log";
const MAX_BYTES: u64 = 1_000_000;
/// A line is cut after this many characters.
const MAX_LINE: usize = 2_000;

/// Writes a line to the log file and to stderr: `logln!("cannot open {x}")`.
macro_rules! logln {
    ($($arg:tt)*) => { $crate::log::write(&format!($($arg)*)) };
}

/// One line: no line breaks, at most `MAX_LINE` characters. Pure.
fn one_line(message: &str) -> String {
    let mut line: String = message.chars().map(|c| if c.is_control() { ' ' } else { c }).take(MAX_LINE).collect();
    if message.chars().count() > MAX_LINE {
        line.push('…');
    }
    line
}

pub fn write(message: &str) {
    let line = one_line(message);
    eprintln!("exiles-friend: {line}");
    #[cfg(not(test))]
    append(&line);
}

#[cfg(not(test))]
fn append(line: &str) {
    use std::sync::Mutex;
    static WRITING: Mutex<()> = Mutex::new(());
    let _guard = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let Some(dir) = crate::persist::data_dir() else { return };
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(FILE);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
        let _ = std::fs::rename(&path, dir.join(OLD_FILE));
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(file, "{} {line}", local_time());
    }
}

/// `2026-12-27 14:03:07.123`, local time.
#[cfg(not(test))]
fn local_time() -> String {
    let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds)
}

/// A line from a window's page (a script error): logged with its window's name.
#[tauri::command]
pub fn log_message(window: tauri::WebviewWindow, message: String) {
    logln!("[{}] {message}", window.label());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_no_breaks_and_a_limit() {
        assert_eq!(one_line("a\r\nb\tc"), "a  b c");
        let long = one_line(&"x".repeat(MAX_LINE + 5));
        assert_eq!(long.chars().count(), MAX_LINE + 1);
        assert!(long.ends_with('…'));
        let _ = (FILE, OLD_FILE, MAX_BYTES, std::io::sink().write(b""));
    }
}
