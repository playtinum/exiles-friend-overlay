//! Turning Client Log lines into reducer inputs, shared by live tailing and
//! the timer rebuild (spec 0002, "Replay, persistence of the timer and
//! determinism").

use super::parser::{parse_line, parse_time_point, LogEvent};
use super::state::{reduce_batch, State};
use super::tailer::Tailer;
use super::timer::{self, apply_user_event, TimePoint};
use std::io;
use std::path::Path;

pub type Input = (LogEvent, Option<TimePoint>);

/// Computes every line's time point and emits the parsed events, plus the
/// `lastLineAt` updates the timer needs: one for the line before each
/// `LOG FILE OPENING` (crash rule) and one at the end of each poll.
#[derive(Debug, Default)]
pub struct LineFeeder {
    prev: Option<TimePoint>,
    lines_since_poll: bool,
}

impl LineFeeder {
    pub fn line(&mut self, line: &str, out: &mut Vec<Input>) {
        let at = parse_time_point(line);
        match parse_line(line) {
            Some(LogEvent::ClientStarted) => {
                if let Some(prev) = self.prev {
                    out.push((LogEvent::LineSeen, Some(prev)));
                }
                out.push((LogEvent::ClientStarted, at));
            }
            Some(event) => out.push((event, at)),
            None => {}
        }
        if at.is_some() {
            self.prev = at;
        }
        self.lines_since_poll = true;
    }

    /// Call after all lines of one poll; adds the last line's time point if
    /// any line was read since the previous call.
    pub fn end_of_poll(&mut self, out: &mut Vec<Input>) {
        if std::mem::take(&mut self.lines_since_poll) {
            if let Some(prev) = self.prev {
                out.push((LogEvent::LineSeen, Some(prev)));
            }
        }
    }
}

/// What a rebuild did, for the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RebuildStats {
    pub lines: usize,
    pub runs: usize,
}

/// Rebuilds the timer by replaying the Client Log at `path` from offset 0 up
/// to `stop_offset` into a fresh state, re-applying the stored user events
/// at their log offsets (those beyond the replayed range, or out of order
/// because they belong to an older file, afterwards in stored order). The
/// result is `stored` with the replay's timer; Characters, the Active
/// Character and the current Area keep their stored values. Stored Runs the
/// replay does not reproduce are kept; reproduced ones are replaced.
pub fn rebuild_timer(stored: &State, path: &Path, stop_offset: u64) -> io::Result<(State, RebuildStats)> {
    let events = stored.timer.user_events.clone();
    let mut next = 0;
    let mut fresh = State::default();
    let mut batch: Vec<Input> = Vec::new();
    let mut feeder = LineFeeder::default();
    let mut line_start = 0u64;
    let mut lines = 0usize;
    let mut tailer = Tailer::new(path, 0);
    tailer.poll_lines(|line, end| {
        if end > stop_offset {
            return;
        }
        while next < events.len() && events[next].log_offset <= line_start {
            feeder.end_of_poll(&mut batch);
            fresh = reduce_batch(std::mem::take(&mut fresh), batch.drain(..));
            fresh = apply_user_event(std::mem::take(&mut fresh), events[next].clone());
            next += 1;
        }
        feeder.line(line, &mut batch);
        line_start = end;
        lines += 1;
    })?;
    feeder.end_of_poll(&mut batch);
    fresh = reduce_batch(fresh, batch);
    for event in &events[next..] {
        fresh = apply_user_event(fresh, event.clone());
    }

    let mut timer = fresh.timer;
    for run in &stored.timer.runs {
        if timer.run(&run.id).is_none() {
            timer.runs.push(run.clone());
        }
    }
    let mut state = State {
        timer,
        ..stored.clone()
    };
    timer::normalize(&mut state);
    let runs = state.timer.runs.len();
    Ok((state, RebuildStats { lines, runs }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::timer::{display, Run, TimerState, TimerStatus, UserAction, UserEvent, Wall};
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct TempFile(PathBuf);

    impl TempFile {
        fn new(content: &str) -> Self {
            static N: AtomicUsize = AtomicUsize::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!("exiles-friend-replay-{}-{n}.txt", std::process::id()));
            std::fs::File::create(&path).unwrap().write_all(content.as_bytes()).unwrap();
            TempFile(path)
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    /// A Client Log line on 2026-12-`day` at `hms`, ticks following the wall
    /// clock (as in the timer tests).
    fn line(day: u32, hms: &str, message: &str) -> String {
        let ts = format!("2026/12/{day:02} {hms}");
        if message == "OPEN" {
            format!("{ts} ***** LOG FILE OPENING *****\r\n")
        } else {
            let ticks = now(day, hms).ticks.unwrap();
            format!("{ts} {ticks} 3ef23348 [INFO Client 4242] {message}\r\n")
        }
    }

    fn area(id: &str, seed: u64) -> String {
        let level = if id == "G1_1" { 1 } else { 10 };
        format!(r#"Generating level {level} area "{id}" with seed {seed}"#)
    }

    /// The lines of reducer test cases 1 and 2.
    fn cases_1_and_2_log() -> String {
        [
            line(3, "10:00:00", "OPEN"),
            line(3, "10:00:05", "Async connecting to login.example.net:20481"),
            line(3, "10:00:30", &area("G1_1", 111)),
            line(3, "10:00:30", "[SCENE] Set Source [The Riverbank]"),
            line(3, "10:00:42", "Wounded Man: By the First Ones! You're alive!"),
            line(3, "10:01:30", ": Newbie (Witch) is now level 2"),
            line(3, "10:39:57", "[SCENE] Set Source [Act 1]"),
            line(3, "10:40:00", &area("G1_town", 1)),
            line(3, "11:00:00", &area("G2_1", 222)),
            line(3, "11:05:00", "#Someone: Closing game gracefully"),
            line(3, "11:10:00", "Async connecting to login.example.net:20481"),
            line(3, "11:12:00", &area("G2_town", 1)),
            line(3, "11:20:00", "Closing game gracefully"),
            line(4, "09:00:00", "OPEN"),
            line(4, "09:00:10", "Async connecting to login.example.net:20481"),
            line(4, "09:01:00", &area("G2_2", 333)),
        ]
        .concat()
    }

    fn now(day: u32, hms: &str) -> TimePoint {
        let p: Vec<u32> = hms.split(':').map(|x| x.parse().unwrap()).collect();
        let wall = Wall::new(2026, 12, day, p[0], p[1], p[2]).unwrap();
        let base = Wall::new(2026, 12, 1, 0, 0, 0).unwrap();
        TimePoint { wall, ticks: Some((wall.secs() - base.secs()) as u64 * 1000 + 1_000_000) }
    }

    #[test]
    fn case_21_rebuild_without_timer_block() {
        let log = cases_1_and_2_log();
        let f = TempFile::new(&log);
        // A state.json without `timer` (spec 0001), offset at the file's end;
        // its own Characters and Active Character are kept.
        let stored: State = serde_json::from_str(
            r#"{"characters": [{"name": "Newbie", "class": "Witch", "level": 9}], "activeCharacter": "Newbie"}"#,
        )
        .unwrap();
        assert_eq!(stored.timer, TimerState::default());
        let (state, stats) = rebuild_timer(&stored, &f.0, log.len() as u64).unwrap();
        assert_eq!(stats, RebuildStats { lines: 16, runs: 1 });
        assert_eq!(state.characters, stored.characters);
        let run = state.timer.run("2026-12-03T10:00:30#111").unwrap();
        assert_eq!(run.character.as_deref(), Some("Newbie"));
        let d = display(&state, Some(&now(4, "09:31:00")), true);
        assert_eq!(d.status, TimerStatus::Running);
        assert_eq!((d.act, d.act_ms, d.run_ms), (Some(2), 48 * 60_000, (107 * 60 + 30) * 1000));
        assert_eq!(run.acts[0].ms, (59 * 60 + 30) * 1000);
    }

    #[test]
    fn rebuild_stops_at_the_stored_offset_and_keeps_unreproduced_runs() {
        let log = cases_1_and_2_log();
        let f = TempFile::new(&log);
        // Stop before the day-2 lines.
        let stop = log.find("2026/12/04").unwrap() as u64;
        let mut stored = State::default();
        stored.timer.runs.push(Run { id: "old#1".into(), character: Some("Gone".into()), ..Run::default() });
        stored.timer.runs.push(Run { id: "2026-12-03T10:00:30#111".into(), highest_act: 9, ..Run::default() });
        let (state, stats) = rebuild_timer(&stored, &f.0, stop).unwrap();
        assert_eq!(stats.lines, 13);
        assert!(state.timer.run("old#1").is_some());
        let run = state.timer.run("2026-12-03T10:00:30#111").unwrap();
        assert_eq!(run.highest_act, 2, "the replay's version replaces the stored one");
        assert_eq!(state.timer.runs.len(), 2);
    }

    #[test]
    fn rebuild_reapplies_user_events_at_their_offsets() {
        let log = cases_1_and_2_log();
        let f = TempFile::new(&log);
        // Pause recorded right after the 11:00:00 line, at 11:10:00 (before
        // the 11:10:00 login line was read); resume after the end.
        let offset = (log.find("2026/12/03 11:05:00").unwrap()) as u64;
        let pause = UserEvent { action: UserAction::Pause, at: now(3, "11:02:00"), log_offset: offset };
        let resume = UserEvent { action: UserAction::Resume, at: now(4, "09:11:00"), log_offset: log.len() as u64 + 50 };
        let mut stored = State::default();
        stored.timer.user_events = vec![pause, resume];
        let (state, _) = rebuild_timer(&stored, &f.0, log.len() as u64).unwrap();
        assert_eq!(state.timer.user_events.len(), 2);
        assert!(!state.timer.manual_pause);
        // Active Character from the replay is not kept (stored had none), so
        // look at the Run directly: Act 2 = 11:00-11:02 + 09:11-now.
        let run = state.timer.run("2026-12-03T10:00:30#111").unwrap();
        assert_eq!(run.acts[1].ms, 2 * 60_000);
    }

    #[test]
    fn feeder_emits_last_line_before_client_start_and_at_poll_end() {
        let mut f = LineFeeder::default();
        let mut out = Vec::new();
        f.line(&line(3, "11:20:00", "[WINDOW] Lost focus"), &mut out);
        assert!(out.is_empty());
        f.line(&line(3, "11:25:00", "OPEN"), &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].0, LogEvent::LineSeen);
        assert_eq!(out[0].1.unwrap().wall.to_iso(), "2026-12-03T11:20:00");
        assert_eq!(out[1].0, LogEvent::ClientStarted);
        f.end_of_poll(&mut out);
        assert_eq!(out.len(), 3);
        f.end_of_poll(&mut out); // no new lines: nothing
        assert_eq!(out.len(), 3);
    }
}
