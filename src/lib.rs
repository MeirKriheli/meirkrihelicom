//! Meir Kriheli's personal website, built with Lahak.

pub use lahak::{auth, core};

/// Application modules mounted by this site.
pub mod apps;
/// Command-line entry point and custom server assembly.
pub mod cli;
/// Production security headers.
pub mod security;
/// Application server assembly with site-aware admin translations.
mod server;
