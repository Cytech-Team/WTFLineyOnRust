//! Core runtime for WTF Liney on Rust.
//!
//! This crate is deliberately independent of GTK. The GTK shell owns the
//! window and main loop; this crate owns the LINE session, SQLite cache,
//! sync policy and outbox.

pub mod avatar_cache;
pub mod error;
pub mod events;
pub mod line_api;
pub mod media;
pub mod models;
pub mod outbox;
pub mod paths;
pub mod runtime;
pub mod session;
pub mod settings;
pub mod storage;
pub mod sync;

pub const APP_ID: &str = "dev.cytechteam.wtf-liney";
pub const APP_NAME: &str = "WTF Liney";

pub use error::{Error, Result};
pub use paths::AppPaths;
