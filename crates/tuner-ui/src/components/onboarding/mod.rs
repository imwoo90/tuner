//! # Onboarding, Engine Manager, and Telegram Setup (`components/onboarding/mod.rs`)
//!
//! ## Overview
//! Coordinates Zero-State Onboarding (`#onboarding-card`), Center Engine Manager
//! (`#engine-manager-card`), shared `<ProviderCardsPanel />`, and `<TelegramConnectCard />`.
//!
//! ## Submodules
//! - [`extra_cards`] (`extra_cards.rs`): Gemini API Studio browser card and Telegram status card.
//! - [`provider_actions`] (`provider_actions.rs`): Install, OAuth, API key actions, and OAuth box.
//! - [`provider_card`] (`provider_card.rs`): Individual CLI provider card (`antigravity`/`claude`/`codex`).
//! - [`provider_panel`] (`provider_panel.rs`): Shared provider status & Gemini/Telegram cards panel.
//! - [`tg_connect`] (`tg_connect.rs`): Standalone `#tg-connect-card` bot hot-connect form.
//!
//! ## Search Tags
//! #onboarding, #engine-manager, #telegram-connect, #provider-setup

pub mod extra_cards;
pub mod provider_actions;
pub mod provider_card;
pub mod provider_panel;
pub mod tg_connect;

pub use provider_panel::{ProviderCardsPanel, ProviderPanelMode};
pub use tg_connect::TelegramConnectCard;

use dioxus::prelude::*;

/// First-run zero-engine Onboarding Wizard (`#onboarding-card`).
#[component]
pub fn OnboardingWizard() -> Element {
    rsx! { ProviderCardsPanel { mode: ProviderPanelMode::Wizard } }
}

/// Center-pane Engine Manager (`#engine-manager-card`) opened from `__manage_engines__`.
#[component]
pub fn EngineManagerView() -> Element {
    rsx! { ProviderCardsPanel { mode: ProviderPanelMode::Manager } }
}
