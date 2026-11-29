//! # Multi-Party Office Room JSONL Ledger & Metadata Store (`office/rooms.rs`)
//!
//! ## Overview
//! Stores per-room participant lists, `bot_only` flags, owner escalation state, per-bot CLI
//! session mappings, per-bot message cursors, and ordered multi-speaker transcripts under
//! `~/.tuner/office_rooms/`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-rooms, #room-ledger, #bot-cursors, #multi-party-history

use crate::security::vault_auth::proxy::set_mode_0600;
use crate::session::key::SessionKey;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

const ROOMS_DIR: &str = "office_rooms";

/// Single message entry in a Virtual Office room transcript.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoomMessageEntry {
    /// Monotonic zero-based sequence index in this room.
    pub seq: usize,
    /// RFC3339 timestamp.
    pub timestamp: String,
    /// `"user"`, `"bot"`, or `"system"`.
    pub sender: String,
    /// Speaking bot ID when `sender == "bot"`.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub bot_id: Option<String>,
    /// Speaking bot display name when `sender == "bot"`.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub bot_name: Option<String>,
    /// Speaking bot emoji avatar when `sender == "bot"`.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub bot_avatar: Option<String>,
    /// Raw Markdown text.
    pub text: String,
    /// Canonical `bot_id`s mentioned in `text`.
    #[serde(default)]
    pub mentioned_bots: Vec<String>,
    /// True if `@owner` was mentioned in `text`.
    #[serde(default)]
    pub mentions_owner: bool,
    /// True unless the turn failed with a CLI error.
    pub is_success: bool,
    /// Safe workspace preview file paths extracted from `text`.
    #[serde(default)]
    pub files: Vec<String>,
}

/// Persisted metadata for an office room (`<safe_key>.meta.json`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoomMeta {
    /// Session storage key (`web:0:<tid>` or `tg:...`).
    pub session_key: String,
    /// Primary / moderator bot ID (`"default"` unless assigned to a specialist).
    pub owner_bot_id: String,
    /// Ordered actor IDs (`"owner"` and/or `bot_id`s).
    pub participants: Vec<String>,
    /// True when created as a back-office bot-only room without `"owner"` in initial participants.
    #[serde(default)]
    pub bot_only: bool,
    /// True when `@owner` was mentioned or autonomous hop brake fired.
    #[serde(default)]
    pub needs_owner_attention: bool,
    /// True when archived out of the active sidebar list into the Archive drawer.
    #[serde(default)]
    pub archived: bool,
    /// Consecutive bot-to-bot hops since the last human owner message.
    #[serde(default)]
    pub autonomous_hops: usize,
    /// Per-bot index of the next unseen `RoomMessageEntry` (`bot_id -> next_seq`).
    #[serde(default)]
    pub bot_cursors: HashMap<String, usize>,
    /// Per-bot per-provider CLI session IDs (`bot_id -> provider -> session_id`).
    #[serde(default)]
    pub bot_sessions: HashMap<String, HashMap<String, String>>,
}

impl RoomMeta {
    /// Creates default 1:1 metadata for `(owner, owner_bot_id)`.
    pub fn new_1on1(session_key: &str, owner_bot_id: &str) -> Self {
        Self {
            session_key: session_key.to_string(),
            owner_bot_id: owner_bot_id.to_string(),
            participants: vec!["owner".to_string(), owner_bot_id.to_string()],
            bot_only: false,
            needs_owner_attention: false,
            archived: false,
            autonomous_hops: 0,
            bot_cursors: HashMap::new(),
            bot_sessions: HashMap::new(),
        }
    }

    /// Creates multi-actor or bot-only room metadata.
    pub fn new_room(session_key: &str, owner_bot_id: &str, participants: Vec<String>, bot_only: bool) -> Self {
        Self {
            session_key: session_key.to_string(),
            owner_bot_id: owner_bot_id.to_string(),
            participants,
            bot_only,
            needs_owner_attention: false,
            archived: false,
            autonomous_hops: 0,
            bot_cursors: HashMap::new(),
            bot_sessions: HashMap::new(),
        }
    }
}

fn safe_key_stem(sk: &str) -> String {
    sk.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect()
}

fn meta_path(tuner_home: &Path, sk: &str) -> PathBuf {
    tuner_home.join(ROOMS_DIR).join(format!("{}.meta.json", safe_key_stem(sk)))
}

fn log_path(tuner_home: &Path, sk: &str) -> PathBuf {
    tuner_home.join(ROOMS_DIR).join(format!("{}.jsonl", safe_key_stem(sk)))
}

/// Returns `true` if `key` is a specialist or multi-part office room backed by `office_rooms/`.
pub fn has_office_room(tuner_home: &Path, key: &SessionKey) -> bool {
    let sk = key.storage_key();
    if log_path(tuner_home, &sk).is_file() {
        return true;
    }
    load_room_meta(tuner_home, &sk).is_some_and(|m| {
        m.bot_only
            || m.owner_bot_id != "default"
            || m.participants.iter().filter(|p| p.as_str() != "owner").count() > 1
    })
}

/// Marks `sk` as archived or unarchived on disk without altering standard `default` routing.
pub fn set_topic_archived(tuner_home: &Path, sk: &str, archived: bool) {
    let mut meta = load_room_meta(tuner_home, sk).unwrap_or_else(|| RoomMeta::new_1on1(sk, "default"));
    if meta.archived == archived {
        return;
    }
    meta.archived = archived;
    let _ = save_room_meta(tuner_home, &meta);
}

/// Loads [`RoomMeta`] for `sk` if persisted on disk.
pub fn load_room_meta(tuner_home: &Path, sk: &str) -> Option<RoomMeta> {
    let raw = std::fs::read_to_string(meta_path(tuner_home, sk)).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Atomically saves [`RoomMeta`] (`0600`).
pub fn save_room_meta(tuner_home: &Path, meta: &RoomMeta) -> Result<(), String> {
    let dir = tuner_home.join(ROOMS_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dst = meta_path(tuner_home, &meta.session_key);
    let tmp = dir.join(format!(".{}.meta.tmp", safe_key_stem(&meta.session_key)));
    let raw = serde_json::to_string_pretty(meta).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, raw).map_err(|e| e.to_string())?;
    set_mode_0600(&tmp);
    std::fs::rename(&tmp, &dst).map_err(|e| e.to_string())?;
    set_mode_0600(&dst);
    Ok(())
}

/// Deletes persisted room metadata and transcript when a session is deleted.
pub fn remove_room_files(tuner_home: &Path, sk: &str) {
    let _ = std::fs::remove_file(meta_path(tuner_home, sk));
    let _ = std::fs::remove_file(log_path(tuner_home, sk));
}

/// Reads all [`RoomMessageEntry`] records for `sk` in chronological order.
pub fn read_room_messages(tuner_home: &Path, sk: &str) -> Vec<RoomMessageEntry> {
    let Ok(raw) = std::fs::read_to_string(log_path(tuner_home, sk)) else {
        return Vec::new();
    };
    raw.lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<RoomMessageEntry>(l).ok())
        .collect()
}

/// Appends a [`RoomMessageEntry`] to `<safe_key>.jsonl` and returns the committed entry.
pub fn append_room_message(
    tuner_home: &Path,
    sk: &str,
    sender: &str,
    bot_meta: Option<(&str, &str, &str)>,
    text: &str,
    mentions: (&[String], bool),
    outcome: (bool, Vec<String>),
) -> RoomMessageEntry {
    let dir = tuner_home.join(ROOMS_DIR);
    let _ = std::fs::create_dir_all(&dir);
    let existing_len = read_room_messages(tuner_home, sk).len();
    let entry = RoomMessageEntry {
        seq: existing_len,
        timestamp: Utc::now().to_rfc3339(),
        sender: sender.to_string(),
        bot_id: bot_meta.map(|m| m.0.to_string()),
        bot_name: bot_meta.map(|m| m.1.to_string()),
        bot_avatar: bot_meta.map(|m| m.2.to_string()),
        text: text.to_string(),
        mentioned_bots: mentions.0.to_vec(),
        mentions_owner: mentions.1,
        is_success: outcome.0,
        files: outcome.1,
    };
    let path = log_path(tuner_home, sk);
    if let Ok(line) = serde_json::to_string(&entry)
        && let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path)
    {
        let _ = writeln!(f, "{line}");
        set_mode_0600(&path);
    }
    entry
}

/// Lists all persisted [`RoomMeta`] records under `office_rooms/`.
pub fn list_all_room_metas(tuner_home: &Path) -> HashMap<String, RoomMeta> {
    let mut out = HashMap::new();
    let Ok(entries) = std::fs::read_dir(tuner_home.join(ROOMS_DIR)) else {
        return out;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".meta.json"))
            && let Ok(raw) = std::fs::read_to_string(&p)
            && let Ok(meta) = serde_json::from_str::<RoomMeta>(&raw)
        {
            out.insert(meta.session_key.clone(), meta);
        }
    }
    out
}

/// Resolved Virtual Office fields attached to [`crate::messenger::web::api_sessions::SessionSummary`].
pub struct SessionOfficeFields {
    /// True when an office wave is running in this room.
    pub office_busy: bool,
    /// Owning Part ID.
    pub owner_bot_id: String,
    /// Participating actors.
    pub participants: Vec<String>,
    /// True for autonomous bot-to-bot coordination rooms.
    pub bot_only: bool,
    /// True when awaiting owner review.
    pub needs_attn: bool,
    /// True when moved to the Archive list.
    pub archived: bool,
}

/// Resolves [`SessionOfficeFields`] for `sk`.
pub async fn resolve_session_office_fields(
    ctx: &super::WebAppCtx,
    sk: &str,
    asking: bool,
) -> SessionOfficeFields {
    let meta_opt = load_room_meta(&ctx.tuner_home, sk);
    let office_busy = !super::coordinator::is_room_settled(ctx, sk).await;
    let owner_bot_id = meta_opt
        .as_ref()
        .map(|m| m.owner_bot_id.clone())
        .unwrap_or_else(|| "default".to_string());
    let participants = meta_opt
        .as_ref()
        .map(|m| m.participants.clone())
        .unwrap_or_else(|| vec!["owner".to_string(), "default".to_string()]);
    let bot_only = meta_opt.as_ref().is_some_and(|m| m.bot_only);
    let needs_attn = asking || meta_opt.as_ref().is_some_and(|m| m.needs_owner_attention);
    let archived = meta_opt.as_ref().is_some_and(|m| m.archived);
    SessionOfficeFields {
        office_busy,
        owner_bot_id,
        participants,
        bot_only,
        needs_attn,
        archived,
    }
}

/// Initializes [`RoomMeta`] on disk when creating a specialist or multi-bot Web session.
pub fn init_web_session_room_meta(
    tuner_home: &Path,
    sess: &crate::session::data::SessionData,
    owner_bot: Option<String>,
    mut req_parts: Vec<String>,
    bot_only: bool,
) {
    if sess.transport != "web"
        || (owner_bot.as_deref().is_none_or(|b| b == "default")
            && req_parts.is_empty()
            && !bot_only)
    {
        return;
    }
    let ob = owner_bot.unwrap_or_else(|| "default".to_string());
    if req_parts.is_empty() {
        if !bot_only {
            req_parts.push("owner".to_string());
        }
        req_parts.push(ob.clone());
    }
    let meta = RoomMeta::new_room(&sess.session_key().storage_key(), &ob, req_parts, bot_only);
    let _ = save_room_meta(tuner_home, &meta);
}
