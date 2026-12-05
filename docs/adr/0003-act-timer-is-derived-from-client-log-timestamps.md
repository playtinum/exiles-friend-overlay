# The Act Timer is derived from Client Log timestamps, not measured live

The Act Timer computes Act Times with a pure reducer over Client Log events and their own timestamps, instead of running a stopwatch while the Overlay is open. A stopwatch is simpler, but it is wrong whenever the Overlay starts after the game, crashes, or is not running at all (time is lost or credited to the wrong Act), and it can only be tested against real time. Deriving the timer from the log makes the result independent of when the Overlay ran, reproducible by replaying the log, and testable as event sequences with timestamps. Manual actions (pause, reset, finish, Character selection) are not in the log, so they are stored as timestamped user events tied to a log offset and replayed with it. The game-process check that detects crashes only changes what is displayed, never the stored state.

## Considered Options

- **Live stopwatch** in the Overlay process: rejected for the reasons above.
- **Stopwatch corrected by log events**: two sources of truth that disagree after every Overlay restart; rejected.

## Consequences

- Every running interval starts and ends at a timestamped event inside one Client Session; durations use the log's millisecond tick counter within a session (immune to wall-clock changes) and the wall clock otherwise.
- A crash is closed at the last log line before the next client start, so time between that line and the crash is not counted.
- The log's tick counter is assumed to be the OS uptime clock (`GetTickCount64`) so user actions can be placed on the same axis; if not, those intervals fall back to the wall clock.
- Runs are persisted in `state.json`; replaying from offset 0 happens only to bootstrap or after a schema change, and deleting `Client.txt` loses nothing already recorded.
