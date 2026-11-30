//! # Owner PIN & Browser Session Security Tab (`components/inspector/security_tab.rs`)
//!
//! ## Overview
//! Renders `#sec-pin-form` (`#sec-pin-input`, `#sec-pin-msg` -> `POST /dashboard/api/auth/pin`),
//! `#btn-logout` (`POST /dashboard/api/auth/logout`), and `#btn-revoke-all`
//! (`POST /dashboard/api/auth/revoke_all`).
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #security-tab, #owner-pin, #logout, #session-revoke

use crate::api::http::{api_fetch, api_get_json, api_mutate_json};
use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::utils::dom::replace_location;
use dioxus::prelude::*;
use tuner_proto::dto::AuthMeResponse;

#[component]
fn SecPinFormCard(lang: Lang) -> Element {
    let mut state = use_context::<AppState>();
    let mut pin_inp = use_signal(String::new);
    let mut pin_status = use_signal(|| None::<Result<(), String>>);

    let (msg_cls, msg_txt) = match pin_status.read().clone() {
        None => ("hidden", String::new()),
        Some(Ok(())) => ("alert alert-ok", t(lang, "secPinSavedMsg").to_string()),
        Some(Err(e)) => ("alert alert-danger", e),
    };

    rsx! {
        form {
            id: "sec-pin-form",
            class: "card",
            onsubmit: move |ev| {
                ev.prevent_default();
                let pin = pin_inp.peek().clone();
                if pin.len() < 4 {
                    return;
                }
                let csrf = state.csrf_token.peek().clone();
                spawn(async move {
                    let body = serde_json::json!({ "pin": pin });
                    match api_mutate_json("/dashboard/api/auth/pin", "POST", &csrf, &body).await {
                        Ok(res) if res.ok() => {
                            if let Ok(mut w) = pin_inp.try_write() {
                                *w = String::new();
                            }
                            state.auth_me.write().has_pin = true;
                            if let Ok(mut w) = pin_status.try_write() {
                                *w = Some(Ok(()));
                            }
                        }
                        Ok(res) => {
                            let fb = t(*state.lang.peek(), "secPinFailMsg").to_string();
                            if let Ok(mut w) = pin_status.try_write() {
                                *w = Some(Err(res.error_message().unwrap_or(fb)));
                            }
                        }
                        Err(e) => {
                            if let Ok(mut w) = pin_status.try_write() {
                                *w = Some(Err(e));
                            }
                        }
                    }
                });
            },
            strong { "{t(lang, \"secPinFormTitle\")}" }
            input {
                id: "sec-pin-input",
                r#type: "password",
                minlength: "4",
                placeholder: "{t(lang, \"secPinPh\")}",
                required: true,
                value: "{pin_inp}",
                oninput: move |e| pin_inp.set(e.value()),
            }
            button { class: "btn btn-primary btn-sm", r#type: "submit", "{t(lang, \"secPinSaveBtn\")}" }
            div { id: "sec-pin-msg", class: "{msg_cls}", "{msg_txt}" }
        }
    }
}

/// Renders the `security` tab inside `#inspector-content`.
#[component]
pub fn SecurityTabPane(lang: Lang) -> Element {
    let mut state = use_context::<AppState>();

    use_effect(move || {
        let _ = *state.inspector_refresh_seq.read();
        spawn(async move {
            if let Ok(me) = api_get_json::<AuthMeResponse>("/dashboard/api/auth/me").await {
                state.auth_me.set(me);
            }
        });
    });

    let me = state.auth_me.read().clone();
    let prof_lbl = me.profile.unwrap_or_else(|| "default".to_string());
    let has_pin_txt = if me.has_pin { t(lang, "yes") } else { t(lang, "no") };

    rsx! {
        div { class: "card",
            strong { "{t(lang, \"secStatusTitle\")}" }
            div { class: "muted",
                "{t(lang, \"secProfileLabel\")}: "
                code { "{prof_lbl}" }
                " · {t(lang, \"secPinConfigured\")}: "
                strong { "{has_pin_txt}" }
            }
        }
        SecPinFormCard { lang }
        div { class: "card",
            strong { "{t(lang, \"secRevokeTitle\")}" }
            div { class: "card-row",
                button {
                    id: "btn-logout",
                    class: "btn btn-sm",
                    r#type: "button",
                    onclick: move |_| {
                        let csrf = state.csrf_token.peek().clone();
                        wasm_bindgen_futures::spawn_local(async move {
                            let _ = api_fetch("/dashboard/api/auth/logout", "POST", &csrf, None).await;
                            replace_location("/dashboard/login");
                        });
                    },
                    "{t(lang, \"secLogoutBtn\")}"
                }
                button {
                    id: "btn-revoke-all",
                    class: "btn btn-danger btn-sm",
                    r#type: "button",
                    onclick: move |_| {
                        let csrf = state.csrf_token.peek().clone();
                        wasm_bindgen_futures::spawn_local(async move {
                            let _ = api_fetch("/dashboard/api/auth/revoke_all", "POST", &csrf, None).await;
                            replace_location("/dashboard/login");
                        });
                    },
                    "{t(lang, \"secRevokeAllBtn\")}"
                }
            }
        }
    }
}
