//! # Quiet Composer-Integrated Studio Draft Memos (`components/chat/studio_drafts.rs`)
//!
//! ## Overview
//! Renders the compact, unobtrusive list of Studio review memos inside `.composer-card` directly
//! above `#chat-input` when the user has annotated frames or ranges in the right Studio canvas.
//! Clicking any row jumps the Studio to that exact frame/range; sending via `↑` batches all memos.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #studio-drafts, #composer-memos, #batch-review, #jump-to-frame

use crate::i18n::{Lang, t, t_vars};
use crate::state::AppState;
use crate::state::actions::open_file_preview;
use crate::state::studio_state::{StudioMemoItem, post_studio_focus_memo};
use dioxus::prelude::*;
use gloo_timers::future::TimeoutFuture;

fn focus_studio_memo(mut state: AppState, memo_id: String, art_path: String) {
    state.studio.active_memo_id.set(memo_id.clone());
    let cur_p = state.preview_path.peek().clone();
    if !art_path.is_empty() && cur_p != art_path {
        open_file_preview(state, art_path);
        wasm_bindgen_futures::spawn_local(async move {
            TimeoutFuture::new(260).await;
            post_studio_focus_memo(&memo_id);
        });
    } else {
        post_studio_focus_memo(&memo_id);
    }
}

#[component]
fn StudioDraftRowItem(
    memo: StudioMemoItem,
    is_active: bool,
    multi_artifacts: bool,
    lang: Lang,
) -> Element {
    let state = use_context::<AppState>();
    let row_cls = if is_active { "studio-draft-row active" } else { "studio-draft-row" };
    let loc_cls = if memo.kind == "frame" {
        "studio-draft-loc frame mono"
    } else {
        "studio-draft-loc range mono"
    };
    let loc_lbl = if multi_artifacts && !memo.artifact_name.is_empty() {
        format!("{} · {}", memo.artifact_name, memo.loc_label)
    } else {
        memo.loc_label.clone()
    };
    let mid_click = memo.id.clone();
    let art_click = memo.artifact_path.clone();
    let mid_del = memo.id.clone();

    rsx! {
        div {
            class: "{row_cls}",
            "data-memo-id": "{memo.id}",
            onclick: move |_| focus_studio_memo(state, mid_click.clone(), art_click.clone()),
            span { class: "{loc_cls}", "{loc_lbl}" }
            span { class: "studio-draft-text", "{memo.text}" }
            button {
                class: "studio-draft-del",
                r#type: "button",
                "aria-label": "{t(lang, \"remove\")}",
                onclick: move |ev| {
                    ev.stop_propagation();
                    let cur_p = state.preview_path.peek().clone();
                    state.studio.remove_memo(&mid_del, &cur_p);
                },
                "×"
            }
        }
    }
}

/// Renders the quiet Studio draft memo stack above `#chat-input` (hidden when empty).
#[component]
pub fn StudioDraftMemosRow(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let memos = state.studio.memos.read().clone();
    if memos.is_empty() {
        return rsx! {};
    }
    let active_id = state.studio.active_memo_id.read().clone();
    let multi_artifacts = memos
        .iter()
        .map(|m| m.artifact_path.as_str())
        .collect::<std::collections::HashSet<_>>()
        .len()
        > 1;
    let cnt_str = memos.len().to_string();
    let hdr_txt = t_vars(lang, "studioDraftCount", &[("count", &cnt_str)]);

    rsx! {
        div { id: "studio-draft-memos", class: "studio-drafts",
            div { class: "studio-drafts-hdr",
                span { "{hdr_txt}" }
                span { class: "studio-drafts-hint", "{t(lang, \"studioDraftSendHint\")}" }
            }
            div { class: "studio-drafts-list",
                for m in memos {
                    StudioDraftRowItem {
                        key: "smemo-{m.id}",
                        is_active: active_id == m.id,
                        multi_artifacts,
                        lang,
                        memo: m,
                    }
                }
            }
        }
    }
}
