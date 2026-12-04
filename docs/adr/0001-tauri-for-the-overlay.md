# Tauri 2 (Rust core + HTML/CSS UI) for the Overlay

We build the Overlay with Tauri 2 rather than C#/.NET WPF, even though the owner knows C# better. The project is developed agentically from specs: an HTML/CSS UI can be built, previewed and screenshot-tested by an agent in a plain browser without the game running, the owner can polish the look in HTML/CSS (their strongest skill), and the Rust core (log tailing, XP math) is small and well covered by `cargo test`.

## Considered Options

- **C# / .NET 8 WPF**: strongest owner familiarity and trivial transparent/click-through windows, but XAML UIs are hard for an agent to verify visually and harder to make "pretty" quickly.
- **Electron**: rejected; too heavy for a "lightweight" overlay.

## Consequences

- Transparent, always-on-top, click-through windows need Win32 tweaks via Tauri's window APIs (`set_ignore_cursor_events`); verify early in a spike.
- Runtime depends on WebView2 (preinstalled on Windows 11).
