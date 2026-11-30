//! # Voice Desk Stage Submodules (`components/voice/mod.rs`)
//!
//! ## Overview
//! Groups the modular subsystems of the Gemini Live Voice Desk Stage: WebAudio FFI bridge,
//! `/dashboard/api/voice/ws` lifecycle client & frame decoder, audio/shield config panel, live
//! sub-topic deck, slide-over peek sheet, and bottom thumb-zone dock controls.
//!
//! ## Submodules
//! - [`bridge`] (`bridge.rs`): Thin JS interop wrappers calling `window.__tunerAudioBridge`.
//! - [`cfg_panel`] (`cfg_panel.rs`): Volume, spoken language, ambient shield, and model settings.
//! - [`dock`] (`dock.rs`): Quick text input drawer, PTT/mute button, and hangup controls.
//! - [`peek_sheet`] (`peek_sheet.rs`): Slide-over `#voice-peek-sheet` transcript viewer.
//! - [`topic_deck`] (`topic_deck.rs`): Live `#voice-topic-deck` sub-topic activity cards.
//! - [`ws_client`] (`ws_client.rs`): `/dashboard/api/voice/ws` connection lifecycle.
//! - [`ws_frames`] (`ws_frames.rs`): Incoming Gemini Live WebSocket JSON frame handlers.
//!
//! ## Search Tags
//! #voice-modules, #gemini-live, #voice-desk-stage

pub mod bridge;
pub mod cfg_panel;
pub mod dock;
pub mod peek_sheet;
pub mod topic_deck;
pub mod ws_client;
pub mod ws_frames;
