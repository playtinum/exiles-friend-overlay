//! Incremental Client Log reader (spec 0001, "Reading strategy").
//!
//! [`Tailer::poll`] reads every byte appended since the last call, in fixed
//! chunks (the file may be hundreds of MB), and hands each complete line to a
//! callback. An unterminated last line is kept until its newline arrives.
//! Lines are decoded lossily, so invalid UTF-8 never stops the reader. If the
//! file shrank, reading restarts from offset 0.
//!
//! The file is opened per poll with full sharing, so the game can always
//! write (and even delete or rename) it.

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const CHUNK_SIZE: usize = 1 << 20;

/// What one [`Tailer::poll`] did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PollOutcome {
    /// Bytes read from the file in this poll.
    pub bytes_read: u64,
    /// The file was smaller than the read position, so reading restarted at 0.
    pub restarted: bool,
    /// File length observed in this poll.
    pub file_len: u64,
}

#[derive(Debug)]
pub struct Tailer {
    path: PathBuf,
    /// File offset up to which bytes have been read (including `partial`).
    read_offset: u64,
    /// Bytes of an unterminated last line.
    partial: Vec<u8>,
}

impl Tailer {
    /// Starts reading `path` at `offset`, which must be the start of a line
    /// (as returned by [`Tailer::line_offset`]).
    pub fn new(path: impl Into<PathBuf>, offset: u64) -> Self {
        Tailer {
            path: path.into(),
            read_offset: offset,
            partial: Vec::new(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Offset just after the last complete line handed out: where a restart
    /// should continue so that no line is lost or read twice.
    pub fn line_offset(&self) -> u64 {
        self.read_offset - self.partial.len() as u64
    }

    /// Reads all appended bytes and calls `on_line` for each complete line,
    /// without its `\n` / `\r\n`. Errors (e.g. the file does not exist yet)
    /// leave the position unchanged.
    pub fn poll(&mut self, mut on_line: impl FnMut(&str)) -> io::Result<PollOutcome> {
        self.poll_lines(|line, _| on_line(line))
    }

    /// Like [`Tailer::poll`], also passing each line's end offset (the start
    /// of the next line).
    pub fn poll_lines(&mut self, mut on_line: impl FnMut(&str, u64)) -> io::Result<PollOutcome> {
        let mut file = open_shared(&self.path)?;
        let file_len = file.metadata()?.len();
        let mut outcome = PollOutcome {
            file_len,
            ..PollOutcome::default()
        };
        if file_len < self.read_offset {
            self.read_offset = 0;
            self.partial.clear();
            outcome.restarted = true;
        }
        if file_len == self.read_offset {
            return Ok(outcome);
        }
        file.seek(SeekFrom::Start(self.read_offset))?;

        let mut chunk = vec![0u8; CHUNK_SIZE];
        loop {
            let n = file.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            self.read_offset += n as u64;
            outcome.bytes_read += n as u64;
            self.consume(&chunk[..n], &mut on_line);
        }
        Ok(outcome)
    }

    /// `data` was just read; it ends at `self.read_offset`.
    fn consume(&mut self, mut data: &[u8], on_line: &mut impl FnMut(&str, u64)) {
        let data_start = self.read_offset - data.len() as u64;
        let mut consumed = 0u64;
        while let Some(pos) = data.iter().position(|&b| b == b'\n') {
            let (line, rest) = data.split_at(pos);
            data = &rest[1..];
            consumed += pos as u64 + 1;
            let end = data_start + consumed;
            if self.partial.is_empty() {
                emit(line, end, on_line);
            } else {
                self.partial.extend_from_slice(line);
                let joined = std::mem::take(&mut self.partial);
                emit(&joined, end, on_line);
            }
        }
        self.partial.extend_from_slice(data);
    }

    /// Reads the file's first line (up to 4 KiB), e.g. to tell whether the
    /// Client Log was replaced. `None` if unreadable or empty.
    pub fn first_line(path: &Path) -> Option<String> {
        let mut file = open_shared(path).ok()?;
        let mut buf = vec![0u8; 4096];
        let n = file.read(&mut buf).ok()?;
        let data = &buf[..n];
        let end = data.iter().position(|&b| b == b'\n').unwrap_or(n);
        let line = String::from_utf8_lossy(&data[..end]).trim_end_matches('\r').to_string();
        (!line.is_empty()).then_some(line)
    }
}

fn emit(line: &[u8], end: u64, on_line: &mut impl FnMut(&str, u64)) {
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    on_line(&String::from_utf8_lossy(line), end);
}

/// Opens for reading with read, write and delete sharing, so the reader never
/// blocks the game from writing, rotating or deleting the file.
fn open_shared(path: &Path) -> io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x1;
        const FILE_SHARE_WRITE: u32 = 0x2;
        const FILE_SHARE_DELETE: u32 = 0x4;
        opts.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE);
    }
    opts.open(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A unique temp file path, removed on drop.
    struct TempFile(PathBuf);

    impl TempFile {
        fn new() -> Self {
            static N: AtomicUsize = AtomicUsize::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            TempFile(std::env::temp_dir().join(format!(
                "exiles-friend-tailer-{}-{n}.txt",
                std::process::id()
            )))
        }

        fn append(&self, bytes: &[u8]) {
            let mut f = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.0)
                .unwrap();
            f.write_all(bytes).unwrap();
        }

        fn replace(&self, bytes: &[u8]) {
            std::fs::write(&self.0, bytes).unwrap();
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn lines(t: &mut Tailer) -> Vec<String> {
        let mut out = Vec::new();
        t.poll(|l| out.push(l.to_string())).unwrap();
        out
    }

    #[test]
    fn missing_file_is_an_error_and_keeps_position() {
        let f = TempFile::new();
        let mut t = Tailer::new(&f.0, 0);
        assert!(t.poll(|_| {}).is_err());
        f.append(b"a\n");
        assert_eq!(lines(&mut t), ["a"]);
    }

    #[test]
    fn reads_appended_lines_incrementally() {
        let f = TempFile::new();
        f.append(b"one\ntwo\n");
        let mut t = Tailer::new(&f.0, 0);
        assert_eq!(lines(&mut t), ["one", "two"]);
        assert_eq!(lines(&mut t), Vec::<String>::new());
        f.append(b"three\n");
        assert_eq!(lines(&mut t), ["three"]);
        assert_eq!(t.line_offset(), 14);
    }

    #[test]
    fn partial_last_line_waits_for_its_newline() {
        let f = TempFile::new();
        f.append(b"done\nhal");
        let mut t = Tailer::new(&f.0, 0);
        assert_eq!(lines(&mut t), ["done"]);
        assert_eq!(t.line_offset(), 5);
        f.append(b"f");
        assert_eq!(lines(&mut t), Vec::<String>::new());
        f.append(b" line\r\nnext\n");
        assert_eq!(lines(&mut t), ["half line", "next"]);
        assert_eq!(t.line_offset(), 21);
    }

    #[test]
    fn crlf_is_stripped_and_empty_lines_kept() {
        let f = TempFile::new();
        f.append(b"a\r\n\r\nb\r\n");
        let mut t = Tailer::new(&f.0, 0);
        assert_eq!(lines(&mut t), ["a", "", "b"]);
    }

    #[test]
    fn invalid_utf8_is_decoded_lossily() {
        let f = TempFile::new();
        f.append(b"ok \xff\xfe end\nJ\xc3\xb6rd\n");
        let mut t = Tailer::new(&f.0, 0);
        assert_eq!(lines(&mut t), ["ok \u{fffd}\u{fffd} end", "Jörd"]);
    }

    #[test]
    fn shrinking_file_restarts_from_zero() {
        let f = TempFile::new();
        f.append(b"old line one\nold line two\n");
        let mut t = Tailer::new(&f.0, 0);
        lines(&mut t);
        f.replace(b"new\n");
        let mut out = Vec::new();
        let outcome = t.poll(|l| out.push(l.to_string())).unwrap();
        assert!(outcome.restarted);
        assert_eq!(out, ["new"]);
        assert_eq!(t.line_offset(), 4);
    }

    #[test]
    fn resumes_from_a_stored_offset() {
        let f = TempFile::new();
        f.append(b"seen\nnew\n");
        let mut t = Tailer::new(&f.0, 5);
        assert_eq!(lines(&mut t), ["new"]);
    }

    #[test]
    fn lines_spanning_chunks_are_joined() {
        let f = TempFile::new();
        let long = "x".repeat(CHUNK_SIZE + 10);
        f.append(format!("a\n{long}\nb\n").as_bytes());
        let mut t = Tailer::new(&f.0, 0);
        let got = lines(&mut t);
        assert_eq!(got.len(), 3);
        assert_eq!(got[1].len(), CHUNK_SIZE + 10);
        assert_eq!(got[2], "b");
    }

    #[test]
    fn line_end_offsets() {
        let f = TempFile::new();
        f.append(b"ab\r\ncde\nf");
        let mut t = Tailer::new(&f.0, 0);
        let mut out = Vec::new();
        t.poll_lines(|l, end| out.push((l.to_string(), end))).unwrap();
        assert_eq!(out, [("ab".to_string(), 4), ("cde".to_string(), 8)]);
        f.append(b"g\n");
        out.clear();
        t.poll_lines(|l, end| out.push((l.to_string(), end))).unwrap();
        assert_eq!(out, [("fg".to_string(), 11)]);
        assert_eq!(t.line_offset(), 11);
        assert_eq!(Tailer::first_line(&f.0).as_deref(), Some("ab"));
    }

    #[test]
    fn file_stays_writable_while_reader_has_it_open() {
        let f = TempFile::new();
        f.append(b"a\n");
        let reader = open_shared(&f.0).unwrap();
        f.append(b"b\n"); // the game appending
        drop(reader);
        let mut t = Tailer::new(&f.0, 0);
        assert_eq!(lines(&mut t), ["a", "b"]);
    }
}
