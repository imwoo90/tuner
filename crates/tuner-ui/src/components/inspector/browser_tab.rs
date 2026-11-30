//! # Embedded Web-in-Web Remote CDP Browser Tab (`components/inspector/browser_tab.rs`)
//!
//! ## Overview
//! Renders `#hitl-launch-form` (`#hitl-target-input`, `#btn-hitl-launch`) or the live embedded
//! `<iframe id="hitl-iframe">` remote Chrome viewer, synchronizing KO/EN live via `postMessage`
//! (`tuner_set_lang`) and displaying `#hitl-done-alert` upon session completion.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #browser-tab, #hitl-iframe, #web-in-web, #remote-browser

use crate::api::HitlSessionItemDto;
use crate::i18n::{Lang, t, t_vars};
use crate::state::AppState;
use crate::state::actions::refresh_hitl_status;
use crate::state::chat_actions::launch_browser_auth;
use crate::utils::dom::post_lang_to_hitl_iframe;
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;

#[component]
fn ActiveHitlViewer(
    chosen: HitlSessionItemDto,
    sessions: Vec<HitlSessionItemDto>,
    lang: Lang,
    mut manual_seq: Signal<u64>,
) -> Element {
    let mut state = use_context::<AppState>();
    let viewer_url = if chosen.viewer_path.is_empty() {
        format!("/auth/{}", chosen.token)
    } else {
        chosen.viewer_path.clone()
    };
    let mins = ((chosen.remaining_secs as f64) / 60.0).ceil().max(1.0) as u64;
    let site_lbl = if chosen.site_key.is_empty() { "auth" } else { &chosen.site_key };

    rsx! {
        div { class: "card", style: "padding:8px 11px;",
            div { class: "card-row",
                div { class: "card-row",
                    if sessions.len() > 1 {
                        select {
                            id: "hitl-session-select",
                            class: "ctrl-select",
                            value: "{chosen.token}",
                            onchange: move |e| state.active_browser_token.set(e.value()),
                            for s in &sessions {
                                option {
                                    key: "hsel-{s.token}",
                                    value: "{s.token}",
                                    selected: s.token == chosen.token,
                                    if s.site_key.is_empty() { "auth" } else { "{s.site_key}" }
                                }
                            }
                        }
                    } else {
                        strong { "🌐 {site_lbl}" }
                        span { class: "pill pill-ok", "~{mins}m" }
                    }
                }
                div { class: "card-row",
                    a {
                        id: "hitl-popout-btn",
                        class: "btn btn-sm",
                        href: "{viewer_url}",
                        target: "_blank",
                        rel: "noopener",
                        "{t(lang, \"browserNewTabBtn\")} ↗"
                    }
                    button {
                        id: "btn-refresh-browser",
                        class: "btn btn-sm",
                        r#type: "button",
                        onclick: move |_| {
                            let next = manual_seq.peek().wrapping_add(1);
                            manual_seq.set(next);
                        },
                        "{t(lang, \"refresh\")}"
                    }
                }
            }
        }
        div { class: "hitl-frame-wrap",
            iframe {
                key: "hitl-frame-{chosen.token}",
                id: "hitl-iframe",
                class: "hitl-frame",
                "data-token": "{chosen.token}",
                src: "{viewer_url}",
                title: "Remote Browser",
            }
        }
    }
}

#[component]
fn HitlLaunchFormCard(lang: Lang, mut manual_seq: Signal<u64>) -> Element {
    let state = use_context::<AppState>();
    let mut target_inp = use_signal(String::new);

    rsx! {
        form {
            id: "hitl-launch-form",
            class: "card",
            onsubmit: move |ev| {
                ev.prevent_default();
                let val = target_inp.peek().trim().to_string();
                if !val.is_empty() {
                    target_inp.set(String::new());
                    launch_browser_auth(state, val, None);
                }
            },
            div { class: "card-row",
                strong { id: "browser-tab-heading", "{t(lang, \"browserLaunchTitle\")}" }
                button {
                    id: "btn-refresh-browser",
                    class: "btn btn-sm",
                    r#type: "button",
                    onclick: move |_| {
                        let next = manual_seq.peek().wrapping_add(1);
                        manual_seq.set(next);
                    },
                    "{t(lang, \"refresh\")}"
                }
            }
            div { class: "muted", "{t(lang, \"browserLaunchHint\")}" }
            div { class: "ask-writein-row",
                input {
                    id: "hitl-target-input",
                    r#type: "text",
                    placeholder: "{t(lang, \"browserTargetPh\")}",
                    required: true,
                    value: "{target_inp}",
                    oninput: move |e| target_inp.set(e.value()),
                }
                button {
                    id: "btn-hitl-launch",
                    class: "btn btn-primary btn-sm",
                    r#type: "submit",
                    "{t(lang, \"browserLaunchBtn\")}"
                }
            }
        }
    }
}

async fn poll_hitl_loop(state: AppState, mut initial_checked: Signal<bool>, poll_gen: Signal<u64>, my_gen: u64) {
    loop {
        let prev_non_empty = !state.hitl_sessions.peek().is_empty();
        let prev_site = state
            .hitl_sessions
            .peek()
            .first()
            .map(|s| s.site_key.clone())
            .unwrap_or_else(|| "site".to_string());
        refresh_hitl_status(state).await;
        if let Ok(mut w) = initial_checked.try_write() {
            *w = true;
        } else {
            break;
        }
        let now_empty = state.hitl_sessions.peek().is_empty();
        if prev_non_empty && now_empty {
            if let Ok(mut w) = state.active_browser_token.clone().try_write() {
                *w = String::new();
            }
            if state.browser_done_site.peek().is_none()
                && let Ok(mut w) = state.browser_done_site.clone().try_write()
            {
                *w = Some(prev_site);
            }
        }
        if now_empty || poll_gen.try_read().map(|g| *g != my_gen).unwrap_or(true) {
            break;
        }
        TimeoutFuture::new(1_200).await;
        if poll_gen.try_read().map(|g| *g != my_gen).unwrap_or(true) {
            break;
        }
    }
}

/// Renders the `browser` tab inside `#inspector-content`.
#[component]
pub fn BrowserTabPane(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let manual_seq = use_signal(|| 0u64);
    let initial_checked = use_signal(|| false);
    let mut poll_gen = use_signal(|| 0u64);

    use_effect(move || {
        post_lang_to_hitl_iframe(state.lang.read().code());
    });

    use_effect(move || {
        let _ = *state.inspector_refresh_seq.read();
        let _ = *manual_seq.read();
        let my_gen = poll_gen.peek().wrapping_add(1);
        poll_gen.set(my_gen);
        spawn(poll_hitl_loop(state, initial_checked, poll_gen, my_gen));
    });

    if *state.browser_launching.read() {
        return rsx! {
            div { class: "inspector-loading", role: "status", "aria-live": "polite",
                span { class: "loading-spinner", "aria-hidden": "true" }
                span { "{t(lang, \"launchingBrowser\")}" }
            }
        };
    }

    let sessions = state.hitl_sessions.read().clone();
    if !*initial_checked.read() && sessions.is_empty() {
        return rsx! {
            div { class: "inspector-loading", role: "status", "aria-live": "polite",
                span { class: "loading-spinner", "aria-hidden": "true" }
                span { "{t(lang, \"loadingBrowser\")}" }
            }
        };
    }

    let active_tok = state.active_browser_token.read().clone();
    let chosen = sessions
        .iter()
        .find(|s| s.token == active_tok)
        .or_else(|| sessions.first())
        .cloned();
    let err_txt = state.browser_launch_error.read().clone();
    let done_site = state.browser_done_site.read().clone();

    rsx! {
        if !err_txt.is_empty() {
            div { id: "hitl-launch-error", class: "alert alert-danger", "{err_txt}" }
        }
        if let Some(site) = done_site {
            div {
                id: "hitl-done-alert",
                class: "alert alert-ok",
                "{t_vars(lang, \"browserDoneNotice\", &[(\"site\", &site)])}"
            }
        }
        if let Some(ch) = chosen {
            ActiveHitlViewer { chosen: ch, sessions, lang, manual_seq }
        } else {
            HitlLaunchFormCard { lang, manual_seq }
        }
    }
}
