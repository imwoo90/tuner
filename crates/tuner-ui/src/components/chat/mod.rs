//! # Center Chat Pane Components (`components/chat/mod.rs`)
//!
//! ## Overview
//! Coordinates `#chat-scroll` containing `#chat-messages` (Draft Hero, Onboarding/Engine Manager,
//! Telegram Connect Card, or message bubbles), `#live-stream-bubble`, and `#ask-card`, alongside
//! the floating `.composer-shell`, provider/model toolbar, and `#slash-menu` autocomplete.
//!
//! ## Submodules
//! - [`ask_card`] (`ask_card.rs`): Interactive single/multi-question `#ask-card` component.
//! - [`composer`] (`composer.rs`): Floating `.composer-shell`, `#hitl-banner`, and `#chat-input`.
//! - [`composer_toolbar`] (`composer_toolbar.rs`): Attachment, slash, and send/stop toolbar row.
//! - [`messages`] (`messages.rs`): Sanitized Markdown message bubbles and `#live-stream-bubble`.
//! - [`model_chips`] (`model_chips.rs`): Ready-only `#sel-provider`, `#sel-model`, and `#sel-effort` selects.
//! - [`slash_menu`] (`slash_menu.rs`): `/` command and `@` profile/model autocomplete engine.
//! - [`studio_drafts`] (`studio_drafts.rs`): Quiet composer-integrated Studio review draft memos.
//!
//! ## Search Tags
//! #chat-pane, #draft-hero, #chat-scroll, #live-stream

pub mod ask_card;
pub mod composer;
pub mod composer_toolbar;
pub mod messages;
pub mod model_chips;
pub mod slash_menu;
pub mod studio_drafts;

use crate::components::chat::ask_card::AskQuestionCard;
use crate::components::chat::messages::{LiveStreamBubble, MessageBubble};
use crate::components::onboarding::{
    EngineManagerView, OnboardingWizard, TelegramConnectCard,
};
use crate::i18n::t;
use crate::state::AppState;
use dioxus::prelude::*;

/// Renders `#chat-scroll` with `#chat-messages`, `#live-stream-bubble`, and `#ask-card`.
#[component]
pub fn ChatScrollArea() -> Element {
    let state = use_context::<AppState>();
    let lang = *state.lang.read();
    let managing = *state.engine_manager_open.read();
    let needs_onboard = *state.needs_onboarding.read();
    let is_draft = state.active_session_key.read().is_empty();
    let is_tg = *state.transport_tab.read() == "tg";
    let tg_connected = *state.telegram_connected.read();
    let msgs = state.messages.read().clone();

    let hero_title = if is_tg { t(lang, "draftHeroTitleTg") } else { t(lang, "draftHeroTitleWeb") };
    let hero_sub = if is_tg { t(lang, "draftHeroSubTg") } else { t(lang, "draftHeroSubWeb") };

    rsx! {
        div { id: "chat-scroll", class: "chat-scroll",
            div { id: "chat-messages", class: "chat-messages",
                if managing {
                    EngineManagerView {}
                } else if is_draft && msgs.is_empty() {
                    if needs_onboard {
                        OnboardingWizard {}
                    } else if is_tg && !tg_connected {
                        TelegramConnectCard {}
                    } else {
                        div { id: "draft-hero", class: "draft-hero",
                            h2 { "{hero_title}" }
                            p { "{hero_sub}" }
                        }
                    }
                } else if msgs.is_empty() {
                    div { class: "empty-state", "{t(lang, \"emptyNoMessages\")}" }
                } else {
                    for (idx, m) in msgs.into_iter().enumerate() {
                        MessageBubble { key: "msg-{idx}-{m.timestamp}", message: m }
                    }
                }
            }
            LiveStreamBubble {}
            AskQuestionCard {}
        }
    }
}
