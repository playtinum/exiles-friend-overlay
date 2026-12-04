//! Pure domain core (spec 0001, "Architecture guidance"): no Tauri or Win32
//! dependencies, fully unit-tested.
//!
//! Data flow: Client Log ([`locator`], [`tailer`]) -> line ->
//! [`parser::parse_line`] -> [`parser::LogEvent`] -> [`state::reduce_batch`] ->
//! [`state::State`] -> [`view_model::build_view_model`].

pub mod hotkey;
pub mod locator;
pub mod parser;
pub mod recommended;
pub mod state;
pub mod tailer;
pub mod view_model;
pub mod xp;
