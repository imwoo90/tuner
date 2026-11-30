//! # Telegram Bot Hot-Connect Setup Card (`components/onboarding/tg_connect.rs`)
//!
//! ## Overview
//! Renders `#tg-connect-card` (`#tg-connect-form`, `#tg-token-input`, `#tg-allowed-input`,
//! `#btn-tg-connect`) shown on the `tg` transport tab when no Telegram bot is connected.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #telegram-connect, #tg-setup-card, #hot-attach

use crate::api::http::api_mutate_json;
use crate::i18n::t;
use crate::state::AppState;
use dioxus::prelude::*;

fn spawn_tg_connect(
    mut state: AppState,
    tok: String,
    allowed: String,
    mut err_msg: Signal<String>,
    mut connecting: Signal<bool>,
) {
    err_msg.set(String::new());
    connecting.set(true);
    let csrf = state.csrf_token.peek().clone();
    wasm_bindgen_futures::spawn_local(async move {
        let payload = serde_json::json!({
            "token": tok,
            "allowed_ids": (!allowed.is_empty()).then_some(allowed),
        });
        match api_mutate_json("/dashboard/api/telegram/connect", "POST", &csrf, &payload).await {
            Ok(res) if res.ok() => {
                let uname = res
                    .json::<serde_json::Value>()
                    .and_then(|v| v.get("bot_username")?.as_str().map(str::to_string))
                    .unwrap_or_default();
                state.telegram_connected.set(true);
                state.telegram_bot_username.set(uname);
            }
            Ok(res) => {
                err_msg.set(
                    res.error_message()
                        .unwrap_or_else(|| format!("HTTP {}", res.status)),
                );
            }
            Err(e) => err_msg.set(e),
        }
        connecting.set(false);
    });
}

/// Telegram bot hot-connect card (`#tg-connect-card`) shown on the `tg` tab when disconnected.
#[component]
pub fn TelegramConnectCard() -> Element {
    let state = use_context::<AppState>();
    let lang = *state.lang.read();
    let mut token_val = use_signal(String::new);
    let mut allowed_val = use_signal(String::new);
    let err_msg = use_signal(String::new);
    let connecting = use_signal(|| false);

    let err_txt = err_msg.read().clone();
    let err_cls = if err_txt.is_empty() {
        "alert alert-danger hidden"
    } else {
        "alert alert-danger"
    };
    let busy = *connecting.read();
    let btn_txt = if busy {
        t(lang, "tgConnectingBtn")
    } else {
        t(lang, "tgConnectBtn")
    };

    rsx! {
        div { id: "tg-connect-card", class: "onboarding-wrap",
            div { class: "onboard-header",
                h2 { "✈️ {t(lang, \"tgSetupHeroTitle\")}" }
                p { "{t(lang, \"tgSetupHeroSub\")}" }
            }
            form {
                id: "tg-connect-form",
                class: "card tg-setup-form",
                onsubmit: move |ev| {
                    ev.prevent_default();
                    let tok = token_val.read().trim().to_string();
                    let allowed = allowed_val.read().trim().to_string();
                    if !tok.is_empty() && !*connecting.peek() {
                        spawn_tg_connect(state, tok, allowed, err_msg, connecting);
                    }
                },
                div {
                    label { class: "tg-field-label", r#for: "tg-token-input", "{t(lang, \"tgTokenLabel\")}" }
                    input {
                        id: "tg-token-input",
                        r#type: "password",
                        placeholder: "{t(lang, \"tgTokenPh\")}",
                        autocomplete: "off",
                        required: true,
                        value: "{token_val}",
                        oninput: move |e| token_val.set(e.value()),
                    }
                }
                div {
                    label { class: "tg-field-label", r#for: "tg-allowed-input", "{t(lang, \"tgAllowedLabel\")}" }
                    input {
                        id: "tg-allowed-input",
                        r#type: "text",
                        placeholder: "{t(lang, \"tgAllowedPh\")}",
                        autocomplete: "off",
                        value: "{allowed_val}",
                        oninput: move |e| allowed_val.set(e.value()),
                    }
                    div { class: "muted", style: "margin-top:4px;font-size:11.5px;", "{t(lang, \"tgAllowedHelp\")}" }
                }
                div { id: "tg-connect-err", class: "{err_cls}", "{err_txt}" }
                div { class: "card-row", style: "justify-content:flex-end;",
                    button { id: "btn-tg-connect", class: "btn btn-primary", r#type: "submit", disabled: busy, "{btn_txt}" }
                }
            }
        }
    }
}
