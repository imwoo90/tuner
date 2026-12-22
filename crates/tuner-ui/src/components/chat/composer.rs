//! # Floating Chat Composer Shell (`components/chat/composer.rs`)
//!
//! ## Overview
//! Renders `footer.composer-shell` containing `#hitl-banner`, `<SlashMenu />`,
//! `#pending-attachments`, `textarea#chat-input` (responsive placeholder & slash keyboard navigation),
//! and `<ComposerToolbar />`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #composer, #chat-input, #hitl-banner, #pending-attachments

use crate::components::chat::composer_toolbar::ComposerToolbar;
use crate::components::chat::slash_menu::{
    AcItem, SlashMenu, apply_autocomplete_item, compute_autocomplete_items,
};
use crate::components::chat::studio_drafts::StudioDraftMemosRow;
use crate::i18n::{Lang, t, t_vars};
use crate::state::AppState;
use crate::state::actions::open_file_preview;
use crate::state::chat_actions::{open_browser_session, send_composer_prompt};
use crate::utils::dom::sync_textarea_height;
use crate::utils::url::encode_uri_component;
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;

#[component]
fn HitlBannerBar(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let hitl_list = state.hitl_sessions.read().clone();
    let browser_visible = *state.inspector_open.read() && *state.inspector_tab.read() == "browser";
    let cls = if !hitl_list.is_empty() && !browser_visible {
        "hitl-banner"
    } else {
        "hitl-banner hidden"
    };
    let sites = hitl_list
        .iter()
        .map(|s| if s.site_key.is_empty() { "auth" } else { s.site_key.as_str() })
        .collect::<Vec<_>>()
        .join(", ");
    let label = format!("🌐 {}", t_vars(lang, "hitlBannerText", &[("site", &sites)]));
    let first_tok = hitl_list.first().map(|s| s.token.clone()).unwrap_or_default();

    rsx! {
        div { id: "hitl-banner", class: "{cls}", role: "status",
            div { class: "hitl-banner-info",
                span { class: "pulse-dot" }
                span { id: "hitl-banner-label", "{label}" }
            }
            button {
                id: "btn-hitl-open",
                class: "btn btn-primary btn-sm",
                r#type: "button",
                onclick: move |_| open_browser_session(state, &first_tok),
                "{t(lang, \"hitlBannerOpenBtn\")}"
            }
        }
    }
}

fn is_image_attachment(path: &str) -> bool {
    let low = path.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp", ".avif"]
        .iter()
        .any(|ext| low.ends_with(ext))
}

#[component]
fn PendingAttachmentsRow(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let pending = state.pending_attachments.read().clone();
    let uploading = *state.uploading_attachments.read();
    let cls = if pending.is_empty() && uploading == 0 {
        "pending-attachments hidden"
    } else {
        "pending-attachments"
    };
    rsx! {
        div { id: "pending-attachments", class: "{cls}",
            for f in &pending {
                {
                    let base = f.rsplit('/').next().unwrap_or(f);
                    let path_c = f.clone();
                    let img_src = is_image_attachment(f)
                        .then(|| format!("/dashboard/api/file?path={}&raw=1", encode_uri_component(f)));
                    rsx! {
                        button {
                            key: "att-{f}",
                            class: "pill att-pill",
                            r#type: "button",
                            title: "{base}",
                            onclick: move |_| open_file_preview(state, path_c.clone()),
                            if let Some(src) = img_src {
                                img { class: "att-thumb", src: "{src}", alt: "{base}" }
                            } else {
                                span { "📎" }
                            }
                            span { class: "att-name", "{base}" }
                        }
                    }
                }
            }
            if uploading > 0 {
                span { id: "uploading-pill", class: "pill pill-info", "⏳ {t(lang, \"uploadingFiles\")}" }
            }
        }
    }
}

fn handle_composer_keydown(
    state: AppState,
    ev: KeyboardEvent,
    mut slash_open: Signal<bool>,
    mut slash_idx: Signal<usize>,
    ac_items: &[AcItem],
) {
    let is_open = *slash_open.peek() && !ac_items.is_empty();
    let len = ac_items.len();
    if is_open {
        match ev.key() {
            Key::ArrowDown => {
                ev.prevent_default();
                let cur = *slash_idx.peek();
                slash_idx.set((cur + 1) % len);
                return;
            }
            Key::ArrowUp => {
                ev.prevent_default();
                let cur = *slash_idx.peek();
                slash_idx.set((cur + len - 1) % len);
                return;
            }
            Key::Escape => {
                ev.prevent_default();
                slash_open.set(false);
                return;
            }
            Key::Tab => {
                ev.prevent_default();
                let idx = (*slash_idx.peek()).min(len - 1);
                apply_autocomplete_item(state, slash_open, &ac_items[idx], "tab");
                return;
            }
            Key::Enter if !ev.modifiers().shift() && !ev.is_composing() => {
                let idx = (*slash_idx.peek()).min(len - 1);
                if apply_autocomplete_item(state, slash_open, &ac_items[idx], "enter") {
                    ev.prevent_default();
                    return;
                }
            }
            _ => {}
        }
    }
    if ev.key() == Key::Enter && !ev.modifiers().shift() && !ev.is_composing() {
        ev.prevent_default();
        if *state.is_sending.peek() {
            return;
        }
        slash_open.set(false);
        wasm_bindgen_futures::spawn_local(async move {
            send_composer_prompt(state).await;
        });
    }
}

#[component]
fn ComposerErrorBanner() -> Element {
    let mut state = use_context::<AppState>();
    let Some(err_msg) = state.composer_error.read().clone() else {
        return rsx! {};
    };
    rsx! {
        div { id: "composer-error", class: "composer-error", role: "alert",
            span { "⚠️ {err_msg}" }
            button {
                class: "ghost-icon-btn",
                r#type: "button",
                onclick: move |_| state.composer_error.set(None),
                "×"
            }
        }
    }
}

/// Renders `footer.composer-shell` at the bottom of `#chat-pane`.
#[component]
pub fn ComposerFooter() -> Element {
    let mut state = use_context::<AppState>();
    let lang = *state.lang.read();
    let narrow = *state.is_mobile_narrow.read();
    let managing = *state.engine_manager_open.read();
    let is_draft = state.active_session_key.read().is_empty();
    let needs_onboard = *state.needs_onboarding.read();
    let is_tg = *state.transport_tab.read() == "tg";
    let tg_connected = *state.telegram_connected.read();

    let mut slash_open = use_signal(|| false);
    let mut slash_idx = use_signal(|| 0usize);

    let hide = *state.voice_open.read()
        || managing
        || (is_draft && (needs_onboard || (is_tg && !tg_connected)));
    let shell_cls = if hide { "composer-shell hidden" } else { "composer-shell" };
    let has_ask = !managing && state.ask_state.read().as_ref().is_some_and(|a| !a.questions.is_empty());
    let has_studio_memos = !state.studio.memos.read().is_empty();
    let placeholder = if has_ask {
        t(lang, "composerAskPlaceholder")
    } else if has_studio_memos {
        t(lang, "studioComposerPlaceholder")
    } else if narrow {
        t(lang, "composerPlaceholderMobile")
    } else {
        t(lang, "composerPlaceholder")
    };

    let cur_text = state.composer_text.read().clone();
    let ac_items = if *slash_open.read() { compute_autocomplete_items(&state, &cur_text) } else { Vec::new() };
    let ac_for_key = ac_items.clone();

    rsx! {
        footer { class: "{shell_cls}",
            div { class: "composer-container",
                HitlBannerBar { lang }
                ComposerErrorBanner {}
                SlashMenu { items: ac_items, menu_open: slash_open, active_index: slash_idx }
                div { class: "composer-card",
                    StudioDraftMemosRow { lang }
                    PendingAttachmentsRow { lang }
                    textarea {
                        id: "chat-input",
                        rows: "1",
                        placeholder: "{placeholder}",
                        value: "{state.composer_text}",
                        oninput: move |ev| {
                            let val = ev.value();
                            state.composer_text.set(val.clone());
                            slash_idx.set(0);
                            slash_open.set(!compute_autocomplete_items(&state, &val).is_empty());
                            sync_textarea_height("chat-input", false);
                        },
                        onblur: move |_| {
                            wasm_bindgen_futures::spawn_local(async move {
                                TimeoutFuture::new(150).await;
                                slash_open.set(false);
                            });
                        },
                        onkeydown: move |ev| handle_composer_keydown(state, ev, slash_open, slash_idx, &ac_for_key),
                    }
                    ComposerToolbar { lang, slash_open, slash_idx }
                }
            }
        }
    }
}
