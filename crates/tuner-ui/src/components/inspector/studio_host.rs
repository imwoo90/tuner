//! # Studio Plugin Host & Topic Artifact Switcher (`components/inspector/studio_host.rs`)
//!
//! ## Overview
//! Dispatches supported workspace artifacts (starting with `"video"`) to isolated same-origin
//! Studio plugin iframes (`/dashboard/assets/studios/*`), renders the `1 Session : N Artifacts`
//! switcher dropdown discovered from active topic messages, and pushes `tuner_studio_init` events.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #studio-host, #video-studio, #artifact-switcher, #iframe-plugin

use crate::api::FilePreviewDto;
use crate::i18n::{Lang, t};
use crate::state::AppState;
use crate::state::actions::open_file_preview;
use crate::state::studio_state::{StudioMemoItem, post_studio_iframe_message};
use crate::state::studio_sync::{
    close_dedicated_studio, collect_active_session_studio_artifacts, open_dedicated_studio,
};
use crate::utils::url::encode_uri_component;
use dioxus::prelude::*;

/// Resolves the Studio plugin HTML URL for a detected file `language`, if supported.
pub fn resolve_studio_plugin_url(language: &str) -> Option<&'static str> {
    match language {
        "video" => Some("/dashboard/assets/studios/video_studio.html"),
        _ => None,
    }
}

/// Collects deduplicated Studio-compatible artifact paths referenced in the active topic (newest first).
pub fn collect_topic_studio_artifacts(state: &AppState, current_path: &str) -> Vec<String> {
    let mut out = collect_active_session_studio_artifacts(state);
    if !current_path.is_empty() && !out.iter().any(|p| p == current_path) {
        out.insert(0, current_path.to_string());
    }
    out
}

fn push_studio_init_payload(
    dto: &FilePreviewDto,
    prof: &str,
    lang: Lang,
    is_dark: bool,
    memos: &[StudioMemoItem],
    active_memo_id: &str,
) {
    let enc_p = encode_uri_component(&dto.path);
    let enc_prof = encode_uri_component(prof);
    let payload = serde_json::json!({
        "type": "tuner_studio_init",
        "artifact_path": dto.path,
        "filename": dto.filename,
        "language": dto.language,
        "raw_url": format!("/dashboard/api/file?path={enc_p}&raw=1&profile={enc_prof}"),
        "meta_url": format!("/dashboard/api/studio/video/meta?path={enc_p}&profile={enc_prof}"),
        "strip_url": format!("/dashboard/api/studio/video/strip?path={enc_p}&profile={enc_prof}&cols=16"),
        "lang": lang.code(),
        "theme": if is_dark { "dark" } else { "light" },
        "memos": memos,
        "active_memo_id": active_memo_id,
    });
    post_studio_iframe_message(&payload);
}

#[component]
fn StudioArtifactPicker(
    artifacts: Vec<String>,
    current_path: String,
    filename: String,
    lang: Lang,
) -> Element {
    let state = use_context::<AppState>();
    rsx! {
        div { class: "studio-artifact-picker",
            if artifacts.len() > 1 {
                select {
                    id: "studio-artifact-select",
                    class: "studio-artifact-select mono",
                    "aria-label": "{t(lang, \"studioArtifactSwitcher\")}",
                    value: "{current_path}",
                    onchange: move |ev| {
                        let chosen = ev.value();
                        if !chosen.is_empty() {
                            open_file_preview(state, chosen);
                        }
                    },
                    for art_path in &artifacts {
                        {
                            let fname = art_path.rsplit('/').next().unwrap_or(art_path);
                            let sel = *art_path == current_path;
                            rsx! {
                                option { key: "art-{art_path}", value: "{art_path}", selected: sel, "🎬 {fname}" }
                            }
                        }
                    }
                }
            } else {
                span { class: "studio-artifact-title mono", "🎬 {filename}" }
            }
        }
    }
}

/// Context-aware header button (`#btn-studio`) shown only when the active session has Studio artifacts.
#[component]
pub fn HeaderStudioButton(lang: Lang) -> Element {
    let state = use_context::<AppState>();
    let hide_stage = *state.office_open.read() || *state.engine_manager_open.read();
    let arts = collect_active_session_studio_artifacts(&state);
    if hide_stage || arts.is_empty() {
        return rsx! {};
    }
    let count = arts.len();
    let latest = arts[0].clone();
    let is_active = *state.inspector_open.read() && *state.studio.studio_mode.read();
    let cls = if is_active {
        "ghost-btn studio-hdr-btn active"
    } else {
        "ghost-btn studio-hdr-btn"
    };
    rsx! {
        button {
            id: "btn-studio",
            class: "{cls}",
            r#type: "button",
            title: "{t(lang, \"studioBtnTitle\")}",
            onclick: move |_| {
                let open_now = *state.inspector_open.peek() && *state.studio.studio_mode.peek();
                if open_now {
                    close_dedicated_studio(state, false);
                } else {
                    open_dedicated_studio(state, latest.clone());
                }
            },
            span { "🎬" }
            span { class: "studio-btn-label", "{t(lang, \"studioBtn\")}" }
            span { class: "studio-hdr-badge", "{count}" }
        }
    }
}

/// Renders the embedded Studio plugin host card (`#studio-host`) with Topic Artifact Switcher.
#[component]
pub fn StudioHostCard(dto: FilePreviewDto, lang: Lang, plugin_url: &'static str) -> Element {
    let state = use_context::<AppState>();
    let prof = state.inspector_profile_id();
    let artifacts = collect_topic_studio_artifacts(&state, &dto.path);

    use_effect(move || {
        let _ready = *state.studio.ready_seq.read();
        let cur_lang = *state.lang.read();
        let cur_dark = *state.is_dark.read();
        let cur_prof = state.inspector_profile_id();
        let preview_guard = state.preview_data.read();
        let Some(Ok(cur_dto)) = preview_guard.as_ref() else {
            return;
        };
        if resolve_studio_plugin_url(&cur_dto.language).is_none() {
            return;
        }
        let cur_active = state.studio.active_memo_id.peek().clone();
        let artifact_memos: Vec<StudioMemoItem> = state
            .studio
            .memos
            .peek()
            .iter()
            .filter(|m| m.artifact_path == cur_dto.path)
            .cloned()
            .collect();
        push_studio_init_payload(cur_dto, &cur_prof, cur_lang, cur_dark, &artifact_memos, &cur_active);
    });

    let raw_url = format!(
        "/dashboard/api/file?path={}&raw=1&profile={}",
        encode_uri_component(&dto.path),
        encode_uri_component(&prof)
    );

    rsx! {
        div { id: "studio-host", class: "studio-host",
            div { class: "studio-host-bar",
                StudioArtifactPicker {
                    artifacts,
                    current_path: dto.path.clone(),
                    filename: dto.filename.clone(),
                    lang,
                }
                a { class: "btn btn-sm", href: "{raw_url}", download: "{dto.filename}", "{t(lang, \"download\")}" }
            }
            iframe {
                id: "studio-plugin-iframe",
                class: "studio-plugin-iframe",
                src: "{plugin_url}",
                title: "{t(lang, \"studioFrameTitle\")}",
            }
        }
    }
}
