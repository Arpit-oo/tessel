//! The Tessel Bluetooth link (protocol v1).
//!
//! The tablet's bridge (Kotlin, `BtLink.kt`) listens on its own `127.0.0.1:7420` and `:7443` and
//! carries every connection made there over one RFCOMM socket to the PC, as numbered streams. The
//! PC side ([`server::serve`]) opens each stream to its own `127.0.0.1:<port>` and pipes bytes both
//! ways. It is a dumb pipe: TLS, the key pin and token checks run end to end above it, exactly as
//! with `adb reverse`.
//!
//! Wire format and rules: [`frame`] and `docs/superpowers/specs/2026-12-11-tessel-bluetooth-design.md`.
pub mod frame;
pub mod server;

pub use server::{serve, Config, Targets};
