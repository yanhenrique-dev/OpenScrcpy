//! UI-independent core for OpenScrcpy.
//!
//! Everything in this crate is free of GPUI and platform windowing so the
//! native shell and platform services share one source of truth for config,
//! validation, session policy and localization.

pub mod adb;
pub mod audio;
pub mod capabilities;
pub mod config;
pub mod device_caps;
pub mod device_tools;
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
