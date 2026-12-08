//! Memento core: everything except UI and OS integration.
//! All time-dependent functions take `now` (unix ms) so behaviour is deterministic and testable.
mod backup;
mod db;
mod error;
mod models;
mod notify;
mod projects;
mod settings;
mod stats;
mod tasks;
mod timer;

pub use backup::ImportSummary;
pub use db::{now_ms, Db, DAY_MS};
pub use error::{Error, Result};
pub use models::*;
pub use notify::Planned;
pub use settings::Settings;
pub use stats::{DayStat, HomeSummary, Slice, Totals, WeeklyStats};
pub use timer::PhaseChange;

#[cfg(test)]
mod tests;
