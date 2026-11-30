//! # Inline Session Rename Input (`components/sidebar_rename.rs`)
//!
//! ## Overview
//! Renders `.rename-input` inside `.session-row` when a topic title is being edited, committing
//! via `PATCH /dashboard/api/sessions/config` on `Enter` or blur and cancelling on `Escape`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #sidebar-rename, #rename-input, #topic-title

use crate::state::AppState;
use crate::state::actions::patch_session_meta;
use dioxus::prelude::*;
use std::rc::Rc;

fn commit_rename(mut state: AppState, sk: &str, orig: &str, next_raw: &str) {
    let next_val = next_raw.trim().to_string();
    state.renaming_key.set(String::new());
    if !next_val.is_empty() && next_val != orig {
        let sk_owned = sk.to_string();
        wasm_bindgen_futures::spawn_local(async move {
            patch_session_meta(state, &sk_owned, serde_json::json!({ "topic_name": next_val })).await;
        });
    }
}

/// Inline rename `<input>` replacing the button row during topic rename.
#[component]
pub fn RenameInputRow(
    row_cls: &'static str,
    session_key: String,
    orig_name: String,
    initial: String,
) -> Element {
    let mut state = use_context::<AppState>();
    let mut draft = use_signal(|| initial);
    let sk_enter = session_key.clone();
    let orig_enter = orig_name.clone();

    rsx! {
        div { class: "{row_cls}",
            input {
                r#type: "text",
                class: "rename-input",
                maxlength: "80",
                autofocus: true,
                value: "{draft}",
                onmounted: move |ev| {
                    let data: Rc<MountedData> = ev.data();
                    wasm_bindgen_futures::spawn_local(async move {
                        let _ = data.set_focus(true).await;
                    });
                },
                oninput: move |e| draft.set(e.value()),
                onkeydown: move |ev| {
                    if ev.key() == Key::Enter {
                        ev.prevent_default();
                        commit_rename(state, &sk_enter, &orig_enter, &draft.peek());
                    } else if ev.key() == Key::Escape {
                        ev.prevent_default();
                        state.renaming_key.set(String::new());
                    }
                },
                onblur: move |_| {
                    if *state.renaming_key.peek() == session_key {
                        commit_rename(state, &session_key, &orig_name, &draft.peek());
                    }
                },
            }
        }
    }
}
