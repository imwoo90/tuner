//! # Inline Profile Creation Form (`components/profile_create.rs`)
//!
//! ## Overview
//! Renders `.profile-create-inline` (`#inp-new-profile-name`, `#inp-new-profile-id`,
//! `#btn-profile-create-submit`) inside `#profile-switcher-menu` to provision isolated profiles.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #profile-create, #office-bots, #inline-form

use crate::api::http::api_mutate_json;
use crate::i18n::t;
use crate::state::AppState;
use crate::state::actions::{refresh_office_state, switch_profile_filter};
use crate::utils::url::slugify_profile_id;
use dioxus::prelude::*;

fn spawn_create_profile(
    state: AppState,
    id: String,
    name: String,
    mut creating: Signal<bool>,
    mut menu_open: Signal<bool>,
    mut create_err: Signal<String>,
) {
    let csrf = state.csrf_token.peek().clone();
    wasm_bindgen_futures::spawn_local(async move {
        let payload = serde_json::json!({ "id": id, "name": name, "avatar": "🗂️" });
        match api_mutate_json("/dashboard/api/office/bots", "POST", &csrf, &payload).await {
            Ok(res) if res.ok() => {
                refresh_office_state(state).await;
                switch_profile_filter(state, id).await;
                if let Ok(mut w) = creating.try_write() {
                    *w = false;
                }
                if let Ok(mut w) = menu_open.try_write() {
                    *w = false;
                }
            }
            Ok(res) => {
                if let Ok(mut w) = create_err.try_write() {
                    *w = res
                        .error_message()
                        .unwrap_or_else(|| format!("Error ({})", res.status));
                }
            }
            Err(e) => {
                if let Ok(mut w) = create_err.try_write() {
                    *w = e;
                }
            }
        }
    });
}

/// Inline creation form inside `#profile-switcher-menu`.
#[component]
pub fn ProfileCreateInlineForm(menu_open: Signal<bool>, creating: Signal<bool>) -> Element {
    let state = use_context::<AppState>();
    let lang = *state.lang.read();
    let mut name_val = use_signal(String::new);
    let mut id_val = use_signal(String::new);
    let mut id_touched = use_signal(|| false);
    let create_err = use_signal(String::new);

    let on_submit = move |ev: FormEvent| {
        ev.prevent_default();
        ev.stop_propagation();
        let name = name_val.read().trim().to_string();
        let id = slugify_profile_id(&id_val.read());
        if !name.is_empty() && !id.is_empty() {
            spawn_create_profile(state, id, name, creating, menu_open, create_err);
        }
    };

    let err_str = create_err.read().clone();
    rsx! {
        form {
            class: "profile-create-inline",
            onclick: move |ev| ev.stop_propagation(),
            onsubmit: on_submit,
            input {
                id: "inp-new-profile-name",
                r#type: "text",
                maxlength: "36",
                placeholder: "{t(lang, \"profileNamePh\")}",
                required: true,
                value: "{name_val}",
                oninput: move |e| {
                    let v = e.value();
                    if !*id_touched.peek() {
                        let auto = slugify_profile_id(&v);
                        if !auto.is_empty() {
                            id_val.set(auto);
                        }
                    }
                    name_val.set(v);
                },
            }
            div { class: "profile-create-row",
                input {
                    id: "inp-new-profile-id",
                    class: "mono",
                    r#type: "text",
                    maxlength: "24",
                    placeholder: "{t(lang, \"profileIdPh\")}",
                    required: true,
                    value: "{id_val}",
                    oninput: move |e| {
                        id_touched.set(true);
                        id_val.set(e.value());
                    },
                }
                button {
                    id: "btn-profile-create-submit",
                    class: "btn btn-primary btn-sm",
                    r#type: "submit",
                    "{t(lang, \"create\")}"
                }
            }
            if !err_str.is_empty() {
                div { class: "profile-create-err", "{err_str}" }
            }
        }
    }
}
