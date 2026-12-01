//! # Dashboard PIN Login View (`components/login.rs`)
//!
//! ## Overview
//! Renders `/dashboard/login` (`#pin-login-form`, `#pin-input`, `#login-submit-btn`, `#login-error`,
//! `#no-pin-note`), checking `/dashboard/api/auth/me` on mount, handling PBKDF2 PIN verification,
//! surfacing HTTP `429` lockout messages, and redirecting to `/dashboard` on authentication.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #login-view, #pin-auth, #rate-limit-429, #magic-link-note

use crate::api::http::{api_fetch, api_mutate_json};
use crate::i18n::{Lang, detect_initial_lang, persist_lang, t, t_vars};
use crate::utils::dom::{apply_theme, effective_is_dark_theme, query_param, replace_location};
use dioxus::prelude::*;
use tuner_proto::dto::AuthMeResponse;

fn spawn_login_boot(
    mut lang: Signal<Lang>,
    mut error_msg: Signal<String>,
    mut show_no_pin: Signal<bool>,
) {
    if let Some(q_err) = query_param("error").filter(|s| !s.is_empty()) {
        error_msg.set(t_vars(*lang.peek(), "loginAuthReq", &[("err", &q_err)]));
    }
    wasm_bindgen_futures::spawn_local(async move {
        let Ok(res) = api_fetch("/dashboard/api/auth/me", "GET", "", None).await else {
            return;
        };
        let Some(me) = res.json::<AuthMeResponse>() else {
            return;
        };
        lang.set(detect_initial_lang(Some(&me.language)));
        if res.ok() && me.authenticated {
            replace_location("/dashboard");
        } else if !me.has_pin {
            show_no_pin.set(true);
        }
    });
}

fn spawn_pin_submit(
    pin: String,
    lang: Signal<Lang>,
    mut error_msg: Signal<String>,
    mut submitting: Signal<bool>,
) {
    error_msg.set(String::new());
    submitting.set(true);
    wasm_bindgen_futures::spawn_local(async move {
        let payload = serde_json::json!({ "pin": pin });
        match api_mutate_json("/dashboard/api/auth/login", "POST", "", &payload).await {
            Ok(res) => {
                let authed = res
                    .json::<serde_json::Value>()
                    .and_then(|v| v.get("authenticated")?.as_bool())
                    .unwrap_or(false);
                if res.ok() && authed {
                    replace_location("/dashboard");
                    return;
                }
                let st_str = res.status.to_string();
                let fallback = t_vars(*lang.peek(), "loginFailed", &[("status", &st_str)]);
                error_msg.set(res.error_message().unwrap_or(fallback));
            }
            Err(_) => error_msg.set(t(*lang.peek(), "loginNetErr").to_string()),
        }
        submitting.set(false);
    });
}

#[component]
fn NoPinHelpBox(lang: Lang, visible: bool) -> Element {
    let cls = if visible { "login-help" } else { "login-help hidden" };
    rsx! {
        div { id: "no-pin-note", class: "{cls}",
            strong { "{t(lang, \"loginNoPinTitle\")}" }
            p { class: "muted", "{t(lang, \"loginNoPinBody\")}" }
            pre { "tuner --dashboard [--set-pin <pin>]" }
            p { class: "muted", "{t(lang, \"loginNoPinHint\")}" }
        }
    }
}

#[component]
fn LoginTopBar(mut lang: Signal<Lang>) -> Element {
    let mut is_dark = use_signal(effective_is_dark_theme);
    let cur_lang = *lang.read();
    let cur_dark = *is_dark.read();
    let theme_icon = if cur_dark { "☀" } else { "☾" };
    let theme_title = if cur_dark { t(cur_lang, "switchToLight") } else { t(cur_lang, "switchToDark") };

    rsx! {
        div { class: "card-row",
            div { class: "login-brand",
                div { class: "brand-mark brand-mark-lg", "T" }
                div {
                    h1 { "Tuner" }
                    p { class: "muted", "{t(cur_lang, \"loginSubtitle\")}" }
                }
            }
            div { class: "login-card-prefs",
                button {
                    id: "btn-lang",
                    class: "ghost-btn lang-btn",
                    r#type: "button",
                    title: "{t(cur_lang, \"langToggleTitle\")}",
                    onclick: move |_| {
                        let next = lang.peek().toggled();
                        lang.set(next);
                        persist_lang(next);
                    },
                    "{cur_lang.badge()}"
                }
                button {
                    id: "btn-theme",
                    class: "ghost-icon-btn",
                    r#type: "button",
                    "aria-label": "Theme",
                    title: "{theme_title}",
                    onclick: move |_| {
                        let next = !*is_dark.peek();
                        is_dark.set(next);
                        apply_theme(if next { "dark" } else { "light" });
                    },
                    "{theme_icon}"
                }
            }
        }
    }
}

/// Renders the `/dashboard/login` screen.
#[component]
pub fn LoginView() -> Element {
    let lang = use_signal(|| detect_initial_lang(None));
    let mut pin_val = use_signal(String::new);
    let error_msg = use_signal(String::new);
    let submitting = use_signal(|| false);
    let show_no_pin = use_signal(|| false);

    use_hook(move || spawn_login_boot(lang, error_msg, show_no_pin));

    let cur_lang = *lang.read();
    let err_txt = error_msg.read().clone();
    let err_cls = if err_txt.is_empty() { "alert alert-danger hidden" } else { "alert alert-danger" };
    let is_busy = *submitting.read();

    rsx! {
        div { class: "login-page",
            main { class: "login-card", role: "main",
                LoginTopBar { lang }
                div { id: "login-error", class: "{err_cls}", role: "alert", "{err_txt}" }
                form {
                    id: "pin-login-form",
                    class: "login-form",
                    onsubmit: move |ev| {
                        ev.prevent_default();
                        let pin = pin_val.read().clone();
                        if !pin.is_empty() && !*submitting.peek() {
                            spawn_pin_submit(pin, lang, error_msg, submitting);
                        }
                    },
                    label { r#for: "pin-input", class: "form-label", "{t(cur_lang, \"loginPinLabel\")}" }
                    input {
                        id: "pin-input",
                        r#type: "password",
                        autocomplete: "current-password",
                        placeholder: "{t(cur_lang, \"loginPinPh\")}",
                        required: true,
                        value: "{pin_val}",
                        oninput: move |e| pin_val.set(e.value()),
                    }
                    button { id: "login-submit-btn", r#type: "submit", class: "btn btn-primary btn-block", disabled: is_busy, "{t(cur_lang, \"loginSubmitBtn\")}" }
                }
                NoPinHelpBox { lang: cur_lang, visible: *show_no_pin.read() }
            }
        }
    }
}
