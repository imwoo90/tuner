//! # Tuner Shared Wire Protocol (`tuner-proto`)
//!
//! ## Overview
//! Target-agnostic wire protocol crate shared between the `tuner` native daemon and the
//! `wasm32-unknown-unknown` Web Dashboard UI. Defines `WebEvent` WebSocket envelopes,
//! Multi-Profile Virtual Office descriptors/ledgers, and Dashboard REST API DTOs.
//!
//! ## Submodules
//! - [`dto`] (`dto.rs`): Shared Dashboard REST DTOs and interactive `AskQuestionData`.
//! - [`events`] (`events.rs`): Real-time `WebEvent` broadcast variants over `/dashboard/api/ws`.
//! - [`office`] (`office.rs`): Multi-profile Virtual Office roster, room ledger, and live telemetry types.
//!
//! ## Search Tags
//! #tuner-proto, #wire-protocol, #wasm-dto, #web-events, #office-schema

pub mod dto;
pub mod events;
pub mod office;

pub use dto::AskQuestionData;
pub use events::WebEvent;
