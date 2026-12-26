//! Pure domain core (spec 0001 and 0002, "Architecture guidance"): no Tauri
//! or Win32 dependencies, fully unit-tested.
//!
//! Data flow: Client Log ([`locator`], [`tailer`]) -> line ->
//! [`replay::LineFeeder`] ([`parser::parse_line`], [`parser::parse_time_point`])
//! -> ([`parser::LogEvent`], time point) -> [`state::reduce_batch`] (XP
//! Penalty part, then [`timer::on_log_event`]) -> [`state::State`] ->
//! [`view_model`]. User actions go through [`timer::apply_user_event`].

pub mod config;
pub mod hotkey;
pub mod layout;
pub mod locator;
pub mod parser;
pub mod rate_limit;
pub mod recommended;
pub mod replay;
pub mod state;
pub mod tailer;
pub mod timer;
pub mod view_model;
pub mod xp;
