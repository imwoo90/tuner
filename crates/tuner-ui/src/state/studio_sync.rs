//! # Context-Aware Studio Artifact Discovery & Session Auto-Sync (`state/studio_sync.rs`)
//!
//! ## Overview
//! Keeps the Dedicated Studio right pane automatically synchronized with the active chat session:
//! discovers Studio-supported artifacts from session messages (`1 Session : N Artifacts`), toggles
//! Clean Dedicated Studio Mode on click, switches or closes Studio on topic switches, and updates
//! the Studio live when an agent produces a newer artifact version (`TurnResult` / `OfficeBotResult`).
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #studio-sync, #auto-link, #session-artifacts, #dedicated-studio-mode

use crate::state::AppState;
use crate::state::session_ops::open_file_preview;
use dioxus::prelude::*;
use std::collections::HashSet;
use tuner_proto::dto::ChatMessageDto;

/// Returns `true` when `path` has an extension backed by a Studio plugin (currently Video Studio).
pub fn is_studio_artifact_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".mp4")
        || lower.ends_with(".webm")
        || lower.ends_with(".mov")
        || lower.ends_with(".mkv")
        || lower.ends_with(".m4v")
}

/// Scans `messages` (newest-first, deduplicated) for Studio-compatible artifact paths.
pub fn collect_studio_artifacts_from_messages(messages: &[ChatMessageDto]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for msg in messages.iter().rev() {
        for f in msg.files.iter().rev() {
            if is_studio_artifact_path(f) && seen.insert(f.clone()) {
                out.push(f.clone());
            }
        }
    }
    out
}

/// Collects deduplicated Studio artifacts for the active session (messages newest-first + memos).
pub fn collect_active_session_studio_artifacts(state: &AppState) -> Vec<String> {
    let mut out = collect_studio_artifacts_from_messages(&state.messages.read());
    let mut seen: HashSet<String> = out.iter().cloned().collect();
    for m in state.studio.memos.read().iter() {
        if !m.artifact_path.is_empty()
            && is_studio_artifact_path(&m.artifact_path)
            && seen.insert(m.artifact_path.clone())
        {
            out.push(m.artifact_path.clone());
        }
    }
    out
}

/// Collects recent unique workspace file paths from the active session (newest-first, up to 12).
pub fn collect_active_session_files(state: &AppState) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for msg in state.messages.read().iter().rev() {
        for f in msg.files.iter().rev() {
            if !f.is_empty() && seen.insert(f.clone()) {
                out.push(f.clone());
                if out.len() >= 12 {
                    return out;
                }
            }
        }
    }
    out
}

/// Opens Clean Dedicated Studio Mode targeting `path` (hiding 8 admin tabs and manual path input).
pub fn open_dedicated_studio(mut state: AppState, path: String) {
    state.studio.studio_mode.set(true);
    open_file_preview(state, path);
}

/// Toggles the right Tools/Inspector panel from the header, cleanly exiting Studio Mode if active.
pub fn toggle_tools_inspector_panel(mut state: AppState) {
    let was_open = *state.inspector_open.peek();
    let was_studio = *state.studio.studio_mode.peek();
    if was_open && was_studio {
        state.studio.studio_mode.set(false);
        crate::state::actions::notify_inspector_refresh(state);
        return;
    }
    let next = !was_open;
    state.studio.studio_mode.set(false);
    state.inspector_open.set(next);
    state.inspector_mobile_open.set(next);
    state.sidebar_open.set(false);
    if next {
        crate::state::actions::notify_inspector_refresh(state);
    }
}

/// Closes Dedicated Studio Mode cleanly and clears stale video preview if requested.
pub fn close_dedicated_studio(mut state: AppState, clear_preview: bool) {
    state.studio.studio_mode.set(false);
    state.inspector_open.set(false);
    state.inspector_mobile_open.set(false);
    if clear_preview {
        state.preview_path.set(String::new());
        state.preview_data.set(None);
    }
}

/// Synchronizes Dedicated Studio Mode right after a selected session's messages hydrate.
pub fn sync_studio_for_session_messages(mut state: AppState, messages: &[ChatMessageDto]) {
    let arts = collect_studio_artifacts_from_messages(messages);
    let in_studio = *state.studio.studio_mode.peek() && *state.inspector_open.peek();
    let cur_preview = state.preview_path.peek().clone();
    if let Some(latest) = arts.first() {
        if in_studio && cur_preview != *latest {
            open_dedicated_studio(state, latest.clone());
        }
        return;
    }
    if in_studio {
        close_dedicated_studio(state, true);
    } else if !cur_preview.is_empty() && is_studio_artifact_path(&cur_preview) {
        state.preview_path.set(String::new());
        state.preview_data.set(None);
    }
}

/// Auto-updates an open Dedicated Studio when the agent produces a newer artifact in `files`.
pub fn sync_studio_on_incoming_files(state: AppState, files: &[String]) {
    let latest_studio = files.iter().rev().find(|f| is_studio_artifact_path(f));
    let Some(new_path) = latest_studio else {
        return;
    };
    if *state.inspector_open.peek() && *state.studio.studio_mode.peek() {
        open_dedicated_studio(state, new_path.clone());
    }
}
