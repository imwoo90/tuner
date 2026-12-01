//! # Gemini API Studio & Telegram Sync Cards (`components/onboarding/extra_cards.rs`)
//!
//! ## Overview
//! Renders the `[data-prov-card="gemini"]` Web AI card (`#btn-gemini-browser` + manual
//! `GEMINI_API_KEY` save) and the Telegram Bot Sync status/disconnect card (`#btn-tg-disconnect`).
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #gemini-card, #btn-gemini-browser, #telegram-engine-card

use crate::api::http::api_fetch;
use crate::api::{GeminiApiStatusDto, GeminiBrowserStartResponse, TelegramStatusDto};
use crate::components::onboarding::provider_actions::{bump_reload, spawn_save_apikey};
use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::state::chat_actions::open_browser_session;
use dioxus::prelude::*;

#[component]
fn GeminiManualKeyDetails(
    lang: Lang,
    err_sig: Signal<String>,
    reload_seq: Signal<u64>,
) -> Element {
    let state = use_context::<AppState>();
    let mut gem_key_inp = use_signal(String::new);

    rsx! {
        details { class: "cot-block",
            summary { "{t(lang, \"geminiManualSummary\")}" }
            div { class: "ask-writein-row", style: "margin-top:6px;",
                input {
                    class: "prov-apikey-input",
                    "data-prov": "gemini",
                    r#type: "password",
                    placeholder: "{t(lang, \"geminiKeyPh\")}",
                    value: "{gem_key_inp}",
                    oninput: move |e| gem_key_inp.set(e.value()),
                }
                button {
                    class: "btn btn-sm prov-save-apikey-btn",
                    "data-prov": "gemini",
                    r#type: "button",
                    onclick: move |_| {
                        let kv = gem_key_inp.peek().clone();
                        spawn_save_apikey(state, "gemini".to_string(), kv, gem_key_inp, err_sig, reload_seq);
                    },
                    "{t(lang, \"provApiKeySaveBtn\")}"
                }
            }
        }
    }
}

/// Renders `[data-prov-card="gemini"]` with `#btn-gemini-browser` and manual key entry.
#[component]
pub fn GeminiApiCard(
    gem: GeminiApiStatusDto,
    from_inspector: bool,
    lang: Lang,
    mut err_sig: Signal<String>,
    reload_seq: Signal<u64>,
) -> Element {
    let mut state = use_context::<AppState>();
    let mut launching = use_signal(|| false);
    let gem_ok = gem.configured;
    let badge_cls = if gem_ok { "pill pill-ok" } else { "pill" };
    let badge_txt = if gem_ok {
        match &gem.masked_key {
            Some(m) if !m.is_empty() => format!("{} ({m})", t(lang, "provReadyBadge")),
            _ => t(lang, "provReadyBadge").to_string(),
        }
    } else {
        t(lang, "geminiOptionalBadge").to_string()
    };
    let btn_cls = if gem_ok { "btn btn-sm" } else { "btn btn-primary btn-sm" };

    rsx! {
        div { class: "card onboard-prov-card", "data-prov-card": "gemini",
            div { class: "card-row",
                strong { "{t(lang, \"geminiCardTitle\")}" }
                span { class: "{badge_cls}", "{badge_txt}" }
            }
            div { class: "muted", "{t(lang, \"geminiSubHint\")}" }
            div { class: "card-row",
                button {
                    id: "btn-gemini-browser",
                    class: "{btn_cls}",
                    r#type: "button",
                    disabled: *launching.read(),
                    onclick: move |_| {
                        launching.set(true);
                        err_sig.set(String::new());
                        let csrf = state.csrf_token.peek().clone();
                        wasm_bindgen_futures::spawn_local(async move {
                            match api_fetch("/dashboard/api/providers/gemini/browser", "POST", &csrf, None).await {
                                Ok(res) if res.ok() => {
                                    if from_inspector {
                                        state.office_open.set(false);
                                        state.engine_manager_open.set(true);
                                    }
                                    if let Some(d) = res.json::<GeminiBrowserStartResponse>()
                                        && let Some(hs) = d.hitl_session
                                    {
                                        let tok = hs.token.clone();
                                        state.hitl_sessions.set(vec![hs]);
                                        open_browser_session(state, &tok);
                                    }
                                }
                                Ok(res) => {
                                    err_sig.set(res.error_message().unwrap_or_else(|| format!("HTTP {}", res.status)));
                                }
                                Err(e) => err_sig.set(e),
                            }
                            launching.set(false);
                            bump_reload(reload_seq);
                        });
                    },
                    "{t(lang, \"geminiBrowserBtn\")}"
                }
            }
            GeminiManualKeyDetails { lang, err_sig, reload_seq }
        }
    }
}

/// Renders the Telegram Bot Sync status & `#btn-tg-disconnect` card.
#[component]
pub fn TelegramEngineCard(tg: TelegramStatusDto, lang: Lang, reload_seq: Signal<u64>) -> Element {
    let mut state = use_context::<AppState>();
    let mut busy = use_signal(|| false);
    let badge_cls = if tg.connected { "pill pill-ok" } else { "pill" };
    let badge_txt = if tg.connected {
        match &tg.bot_username {
            Some(u) if !u.is_empty() => format!("✓ @{u}"),
            _ => t(lang, "provReadyBadge").to_string(),
        }
    } else {
        t(lang, "tgNotConnectedBadge").to_string()
    };

    rsx! {
        div { class: "card onboard-prov-card",
            div { class: "card-row",
                strong { "✈️ {t(lang, \"tgEngineCardTitle\")}" }
                span { class: "{badge_cls}", "{badge_txt}" }
            }
            if tg.connected {
                div { class: "card-row",
                    button {
                        id: "btn-tg-disconnect",
                        class: "btn btn-danger btn-sm",
                        r#type: "button",
                        disabled: *busy.read(),
                        onclick: move |_| {
                            busy.set(true);
                            let csrf = state.csrf_token.peek().clone();
                            wasm_bindgen_futures::spawn_local(async move {
                                let _ = api_fetch("/dashboard/api/telegram/disconnect", "POST", &csrf, None).await;
                                state.telegram_connected.set(false);
                                state.telegram_bot_username.set(String::new());
                                busy.set(false);
                                bump_reload(reload_seq);
                            });
                        },
                        "{t(lang, \"tgDisconnectBtn\")}"
                    }
                }
            } else {
                div { class: "muted", "{t(lang, \"tgDisconnectedHint\")}" }
            }
        }
    }
}
