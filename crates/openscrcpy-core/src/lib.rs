//! UI-independent core for OpenScrcpy.
//!
//! Everything in this crate is free of Tauri, GPUI and platform windowing so the
//! existing Tauri backend and the new GPUI application can share one source of
//! truth during the migration. Each module mirrors the frontend/backend logic
//! that used to be duplicated across TypeScript and Rust.

pub mod adb;
pub mod audio;
pub mod capabilities;
pub mod config;
pub mod device_caps;
pub mod download;
pub mod i18n;
pub mod logs;
pub mod models;
pub mod notifications;
pub mod process;
pub mod render;
pub mod session;
pub mod storage;
pub mod terminal;
pub mod validate;

pub use config::{ScrcpyConfig, normalize_config, normalize_config_value};
pub use i18n::{I18n, Locale};
pub use models::*;
