//! # Inspector AI Engines Tab (`components/inspector/engines_tab.rs`)
//!
//! ## Overview
//! Mounts `<ProviderCardsPanel mode=ProviderPanelMode::InspectorTab />` (`#engines-panel`) inside
//! `#inspector-content` for CLI installation, OAuth sign-in, API key storage, and `GEMINI_API_KEY`
//! Built-in Browser harvesting.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #engines-tab, #engines-panel, #inspector-engines

use crate::components::onboarding::{ProviderCardsPanel, ProviderPanelMode};
use dioxus::prelude::*;

/// Renders the `engines` tab (`#engines-panel`) inside `#inspector-content`.
#[component]
pub fn EnginesTabPane() -> Element {
    rsx! { ProviderCardsPanel { mode: ProviderPanelMode::InspectorTab } }
}
