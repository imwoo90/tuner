//! # Single CLI Provider Card (`components/onboarding/provider_card.rs`)
//!
//! ## Overview
//! Renders `[data-prov-card="{id}"]` (`antigravity`, `claude`, `codex`) with status badge,
//! install/login/use buttons, rolling installer log, `<OAuthCodeBox />`, and API key `<details>`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #provider-card, #onboard-prov-card, #apikey-details

use crate::components::onboarding::provider_actions::{
    OAuthCodeBox, activate_ready_provider, spawn_install, spawn_login_start, spawn_save_apikey,
};
use crate::i18n::{Lang, t};
use crate::state::AppState;
use dioxus::prelude::*;
use tuner_proto::dto::ProviderCardDto;

#[component]
fn ProviderActionRow(
    pid: String,
    installed: bool,
    authenticated: bool,
    installing: bool,
    show_use_btn: bool,
    from_inspector: bool,
    lang: Lang,
    err_sig: Signal<String>,
    reload_seq: Signal<u64>,
) -> Element {
    let state = use_context::<AppState>();
    let login_busy = use_signal(|| false);
    let p1 = pid.clone();
    let p2 = pid.clone();
    let p3 = pid.clone();
    let p4 = pid.clone();
    let p5 = pid.clone();

    if !installed || installing {
        return rsx! {
            div { class: "card-row",
                button {
                    class: "btn btn-primary btn-sm prov-install-btn",
                    "data-prov": "{pid}",
                    r#type: "button",
                    disabled: installing,
                    onclick: move |_| spawn_install(state, p1.clone(), err_sig, reload_seq),
                    if installing {
                        span { class: "loading-spinner spinner-xs" }
                        " {t(lang, \"provInstallingBtn\")}"
                    } else {
                        "{t(lang, \"provInstallBtn\")}"
                    }
                }
            }
        };
    }
    if !authenticated {
        return rsx! {
            div { class: "card-row",
                button {
                    class: "btn btn-primary btn-sm prov-weblogin-btn",
                    "data-prov": "{pid}",
                    r#type: "button",
                    disabled: *login_busy.read(),
                    onclick: move |_| spawn_login_start(state, p2.clone(), (true, from_inspector), login_busy, err_sig, reload_seq),
                    "{t(lang, \"provWebInWebLoginBtn\")}"
                }
                button {
                    class: "btn btn-sm prov-extlogin-btn",
                    "data-prov": "{pid}",
                    r#type: "button",
                    disabled: *login_busy.read(),
                    onclick: move |_| spawn_login_start(state, p3.clone(), (false, from_inspector), login_busy, err_sig, reload_seq),
                    "{t(lang, \"provExtLoginBtn\")}"
                }
            }
        };
    }
    rsx! {
        div { class: "card-row",
            div { class: "card-row",
                if show_use_btn {
                    button {
                        class: "btn btn-primary btn-sm prov-use-engine-btn",
                        "data-prov": "{pid}",
                        r#type: "button",
                        onclick: move |_| activate_ready_provider(state, p4.clone()),
                        "{t(lang, \"useThisEngineBtn\")}"
                    }
                }
                button {
                    class: "btn btn-sm prov-weblogin-btn",
                    "data-prov": "{pid}",
                    r#type: "button",
                    disabled: *login_busy.read(),
                    onclick: move |_| spawn_login_start(state, p5.clone(), (true, from_inspector), login_busy, err_sig, reload_seq),
                    "{t(lang, \"provReloginBtn\")}"
                }
            }
        }
    }
}

#[component]
fn ProviderApiKeyDetails(
    pid: String,
    lang: Lang,
    err_sig: Signal<String>,
    reload_seq: Signal<u64>,
) -> Element {
    let state = use_context::<AppState>();
    let mut api_key_inp = use_signal(String::new);
    let pid_save = pid.clone();

    rsx! {
        details { class: "cot-block",
            summary { "{t(lang, \"provApiKeySummary\")}" }
            div { class: "ask-writein-row", style: "margin-top:6px;",
                input {
                    class: "prov-apikey-input",
                    "data-prov": "{pid}",
                    r#type: "password",
                    placeholder: "{t(lang, \"provApiKeyPh\")}",
                    value: "{api_key_inp}",
                    oninput: move |e| api_key_inp.set(e.value()),
                }
                button {
                    class: "btn btn-sm prov-save-apikey-btn",
                    "data-prov": "{pid}",
                    r#type: "button",
                    onclick: move |_| {
                        let kv = api_key_inp.peek().clone();
                        spawn_save_apikey(state, pid_save.clone(), kv, api_key_inp, err_sig, reload_seq);
                    },
                    "{t(lang, \"provApiKeySaveBtn\")}"
                }
            }
        }
    }
}

/// Renders a single CLI provider card (`antigravity`, `claude`, `codex`).
#[component]
pub fn SingleProviderCard(
    prov: ProviderCardDto,
    show_use_btn: bool,
    from_inspector: bool,
    lang: Lang,
    err_sig: Signal<String>,
    reload_seq: Signal<u64>,
) -> Element {
    let pid = prov.id.clone();
    let ready = prov.installed && prov.authenticated;
    let installing = prov.install_job.as_ref().is_some_and(|j| j.running);
    let (badge_cls, badge_txt) = if ready {
        ("pill pill-ok", t(lang, "provReadyBadge"))
    } else if prov.installed {
        ("pill pill-warn", t(lang, "provNeedAuthBadge"))
    } else {
        ("pill", t(lang, "provMissingBadge"))
    };
    let sub_detail = match &prov.version {
        Some(v) if !v.is_empty() => format!("{v} · {}", prov.auth_detail),
        _ => prov.auth_detail.clone(),
    };
    let log_tail = prov
        .install_job
        .as_ref()
        .filter(|j| !j.log_tail.is_empty() && (installing || !prov.installed))
        .map(|j| j.log_tail.clone());
    let supports_apikey = prov.installed && (pid == "claude" || pid == "codex");

    rsx! {
        div { class: "card onboard-prov-card", "data-prov-card": "{pid}",
            div { class: "card-row",
                strong { "{prov.name}" }
                span { class: "{badge_cls}", "{badge_txt}" }
            }
            div { class: "muted", "{sub_detail}" }
            ProviderActionRow {
                pid: pid.clone(),
                installed: prov.installed,
                authenticated: prov.authenticated,
                installing,
                show_use_btn,
                from_inspector,
                lang,
                err_sig,
                reload_seq,
            }
            if let Some(tail) = log_tail {
                pre { class: "code-pre install-log-pre", "{tail}" }
            }
            if let Some(oauth) = prov.oauth_login {
                OAuthCodeBox { prov_id: pid.clone(), oauth, lang, err_sig, reload_seq }
            }
            if supports_apikey {
                ProviderApiKeyDetails { pid: pid.clone(), lang, err_sig, reload_seq }
            }
        }
    }
}
