//! # Profile-Isolated Zero-Knowledge Credential Vault Tab (`components/inspector/vault_tab.rs`)
//!
//! ## Overview
//! Scopes all Vault reads, upserts, and deletions to `state.inspector_profile_id()` via
//! `?profile={prof}`, automatically refreshing whenever `active_profile` switches so secrets in
//! `profiles/<id>/vault` stay strictly isolated and never leak plaintext passwords into the DOM.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #vault-tab, #profile-vault-isolation, #zero-knowledge-vault

use crate::api::VaultListResponse;
use crate::api::http::{api_fetch, api_mutate_json};
use crate::i18n::{Lang, t, t_vars};
use crate::state::AppState;
use crate::state::chat_actions::launch_browser_auth;
use crate::utils::url::encode_uri_component;
use dioxus::prelude::*;
use tuner_proto::dto::VaultEntryDto;

type VaultResultSig = Signal<Option<(String, Result<VaultListResponse, u16>)>>;

fn submit_vault_entry(
    state: AppState,
    target_prof: String,
    payload: serde_json::Value,
    mut saving: Signal<bool>,
    mut vault_res: VaultResultSig,
    mut on_clear: impl FnMut() + 'static,
) {
    saving.set(true);
    let csrf = state.csrf_token.peek().clone();
    wasm_bindgen_futures::spawn_local(async move {
        let api_url = format!(
            "/dashboard/api/vault/entries?profile={}",
            encode_uri_component(&target_prof)
        );
        if let Ok(res) = api_mutate_json(&api_url, "POST", &csrf, &payload).await
            && res.ok()
            && let Some(updated) = res.json::<VaultListResponse>()
        {
            on_clear();
            if let Ok(mut w) = vault_res.try_write() {
                *w = Some((target_prof, Ok(updated)));
            }
        }
        if let Ok(mut w) = saving.try_write() {
            *w = false;
        }
    });
}

#[component]
fn VaultUpsertFormCard(prof: String, lang: Lang, vault_res: VaultResultSig) -> Element {
    let state = use_context::<AppState>();
    let mut site_key = use_signal(String::new);
    let mut title = use_signal(String::new);
    let mut url_val = use_signal(String::new);
    let mut username = use_signal(String::new);
    let mut password = use_signal(String::new);
    let saving = use_signal(|| false);

    rsx! {
        form {
            id: "vault-upsert-form",
            class: "card",
            onsubmit: move |ev| {
                ev.prevent_default();
                let sk = site_key.peek().trim().to_string();
                let usr = username.peek().trim().to_string();
                if sk.is_empty() || usr.is_empty() || *saving.peek() {
                    return;
                }
                let payload = serde_json::json!({
                    "site_key": sk,
                    "title": title.peek().trim(),
                    "url": url_val.peek().trim(),
                    "username": usr,
                    "password": password.peek().clone(),
                });
                password.set(String::new());
                submit_vault_entry(state, prof.clone(), payload, saving, vault_res, move || {
                    site_key.set(String::new());
                    title.set(String::new());
                    url_val.set(String::new());
                    username.set(String::new());
                });
            },
            strong { "{t(lang, \"vaultFormTitle\")}" }
            input {
                id: "v-site-key",
                r#type: "text",
                placeholder: "{t(lang, \"vaultKeyPh\")}",
                required: true,
                value: "{site_key}",
                oninput: move |e| site_key.set(e.value()),
            }
            input {
                id: "v-title",
                r#type: "text",
                placeholder: "{t(lang, \"vaultNamePh\")}",
                value: "{title}",
                oninput: move |e| title.set(e.value()),
            }
            input {
                id: "v-url",
                r#type: "url",
                placeholder: "https://...",
                value: "{url_val}",
                oninput: move |e| url_val.set(e.value()),
            }
            input {
                id: "v-user",
                r#type: "text",
                placeholder: "{t(lang, \"vaultUserPh\")}",
                required: true,
                value: "{username}",
                oninput: move |e| username.set(e.value()),
            }
            input {
                id: "v-pass",
                r#type: "password",
                placeholder: "{t(lang, \"vaultPassPh\")}",
                value: "{password}",
                oninput: move |e| password.set(e.value()),
            }
            button {
                class: "btn btn-primary btn-sm",
                r#type: "submit",
                disabled: *saving.read(),
                "{t(lang, \"vaultSaveBtn\")}"
            }
        }
    }
}

#[component]
fn VaultEntryRowCard(
    entry: VaultEntryDto,
    prof: String,
    lang: Lang,
    mut vault_res: VaultResultSig,
) -> Element {
    let state = use_context::<AppState>();
    let key_auth = entry.site_key.clone();
    let key_del = entry.site_key.clone();

    rsx! {
        div { class: "card",
            div { class: "card-row",
                strong { class: "mono", "{entry.site_key}" }
                div { class: "card-row",
                    button {
                        class: "btn btn-sm vault-auth-btn",
                        "data-key": "{entry.site_key}",
                        r#type: "button",
                        onclick: move |_| launch_browser_auth(state, key_auth.clone(), None),
                        "{t(lang, \"vaultAuthBtn\")}"
                    }
                    button {
                        class: "btn btn-danger btn-sm vault-del-btn",
                        "data-key": "{entry.site_key}",
                        r#type: "button",
                        onclick: move |_| {
                            let csrf = state.csrf_token.peek().clone();
                            let target_prof = prof.clone();
                            let sk = key_del.clone();
                            wasm_bindgen_futures::spawn_local(async move {
                                let url = format!(
                                    "/dashboard/api/vault/entries/{}?profile={}",
                                    encode_uri_component(&sk),
                                    encode_uri_component(&target_prof)
                                );
                                if let Ok(res) = api_fetch(&url, "DELETE", &csrf, None).await
                                    && res.ok()
                                    && let Some(updated) = res.json::<VaultListResponse>()
                                    && let Ok(mut w) = vault_res.try_write()
                                {
                                    *w = Some((target_prof, Ok(updated)));
                                }
                            });
                        },
                        "{t(lang, \"vaultDeleteBtn\")}"
                    }
                }
            }
            div { class: "muted",
                "{entry.title} · {t(lang, \"vaultAccountLabel\")}: "
                code { "{entry.masked_username}" }
            }
        }
    }
}

/// Renders the profile-scoped `vault` tab inside `#inspector-content`.
#[component]
pub fn VaultTabPane(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let mut vault_res: VaultResultSig = use_signal(|| None);
    let cur_prof = state.inspector_profile_id();
    let hitl_active = !state.hitl_sessions.read().is_empty();

    use_effect(move || {
        let prof = state.inspector_profile_id();
        let _ = *state.inspector_refresh_seq.read();
        spawn(async move {
            let url = format!(
                "/dashboard/api/vault/entries?profile={}",
                encode_uri_component(&prof)
            );
            let val = match api_fetch(&url, "GET", "", None).await {
                Ok(res) if res.ok() => {
                    let parsed = res.json::<VaultListResponse>().unwrap_or_default();
                    Some((prof, Ok(parsed)))
                }
                Ok(res) => Some((prof, Err(res.status))),
                Err(_) => Some((prof, Err(0))),
            };
            if let Ok(mut w) = vault_res.try_write() {
                *w = val;
            }
        });
    });

    let loaded_for_cur = vault_res
        .read()
        .as_ref()
        .filter(|(p, _)| p == &cur_prof)
        .cloned();

    let Some((_, res)) = loaded_for_cur else {
        return rsx! {
            div { class: "inspector-loading", role: "status", "aria-live": "polite",
                span { class: "loading-spinner", "aria-hidden": "true" }
                span { "{t(lang, \"loadingVault\")}" }
            }
        };
    };

    let data = match res {
        Ok(d) => d,
        Err(code) => {
            let st_str = code.to_string();
            return rsx! {
                div { class: "alert alert-danger",
                    "{t_vars(lang, \"vaultLoadError\", &[(\"status\", &st_str)])}"
                }
            };
        }
    };

    let display_prof = if data.profile.is_empty() { cur_prof.as_str() } else { data.profile.as_str() };
    let title_txt = t_vars(lang, "vaultTitle", &[("profile", display_prof)]);
    let hitl_cls = if hitl_active { "pill pill-warn" } else { "pill" };
    let hitl_txt = if hitl_active { t(lang, "hitlActive") } else { t(lang, "hitlIdle") };

    rsx! {
        div { class: "card",
            div { class: "card-row",
                strong { "{title_txt}" }
                span { class: "{hitl_cls}", "{hitl_txt}" }
            }
            div { class: "muted", "{t(lang, \"vaultZeroKnowledgeNote\")}" }
        }
        VaultUpsertFormCard { prof: cur_prof.clone(), lang, vault_res }
        for e in data.entries {
            VaultEntryRowCard {
                key: "vrow-{cur_prof}-{e.site_key}",
                entry: e,
                prof: cur_prof.clone(),
                lang,
                vault_res,
            }
        }
    }
}
