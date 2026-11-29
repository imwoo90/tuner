//! # Multi-Bot Virtual Office & `@Mention` Collaboration Subsystem (`office/mod.rs`)
//!
//! ## Overview
//! Powers the multi-bot specialist organization (`Woo-Tuner` executive secretary + Web-resident
//! specialist bots with isolated profile workspaces, vaults, skills, and memories), code-safe
//! `@mention` parallel fan-out/barrier routing, autonomous bot-only rooms, `--office` loopback CLI,
//! and real-time spatial desk/link telemetry for the Virtual Office stage.
//!
//! ## Submodules
//! - [`api_bots`] (`api_bots.rs`): REST endpoints for live office state and specialist bot CRUD.
//! - [`api_rooms`] (`api_rooms.rs`): REST endpoints for multi-bot rooms and synchronous discussions.
//! - [`async_observer`] (`async_observer.rs`): Reactive transcript observer for Part background tasks.
//! - [`bots`] (`bots.rs`): Persistent bot roster, isolated profile workspace init, and worker runtimes.
//! - [`bots_prompt`] (`bots_prompt.rs`): Colleague collaboration prompts and secretary Part-roster rule sync.
//! - [`cli`] (`cli.rs`): `tuner --office` loopback CLI for autonomous bot-to-bot discussions.
//! - [`coordinator`] (`coordinator.rs`): Live desk occupancy, pulsing comm links, and `@mention` wave barriers.
//! - [`mentions`] (`mentions.rs`): Code-fence-safe `@mention` parser and multi-speaker prompt formatter.
//! - [`rooms`] (`rooms.rs`): Append-only multi-party room JSONL ledger and per-bot session cursors.
//! - [`runner`] (`runner.rs`): Human & bot room entry dispatch and parallel wave fan-out.
//! - [`runner_exec`] (`runner_exec.rs`): Single-bot CLI turn execution inside isolated profiles.
//! - [`runner_wave`] (`runner_wave.rs`): Wave barrier completion, hop brake, and `/stop` interrupts.
//! - [`state_view`] (`state_view.rs`): Live multi-profile situation snapshot serializer.
//!
//! ## Search Tags
//! #virtual-office, #multi-bot, #mention-routing, #wave-barrier, #office-stage

pub mod api_bots;
pub mod api_rooms;
pub mod async_observer;
pub mod bots;
pub mod bots_prompt;
pub mod cli;
pub mod coordinator;
pub mod mentions;
pub mod rooms;
pub mod runner;
pub mod runner_exec;
pub mod runner_wave;
pub mod state_view;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
/// Integration tests for the Multi-Bot Virtual Office subsystem.
pub mod tests;

use super::WebAppCtx;
use crate::security::vault_auth::proxy::set_mode_0600;
use axum::{
    routing::{get, patch, post},
    Router,
};
use bots::{BotWorkerRuntime, OfficeBotSpec};
use coordinator::OfficeLiveState;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use tokio::sync::{Mutex, Notify, RwLock};

const IPC_FILE_NAME: &str = "office_ipc.json";

/// Loopback IPC descriptor stored at `<vault_dir>/office_ipc.json` (`0600`).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OfficeIpcDescriptor {
    /// Owning daemon PID.
    pub pid: u32,
    /// Bound HTTP control-plane port.
    pub port: u16,
    /// 256-bit hex shared token for `tuner --office` loopback calls.
    pub token: String,
}

/// Shared registry coordinating all Virtual Office bots, runtimes, and active room waves.
pub struct OfficeRegistry {
    /// Root `~/.tuner` directory for this instance.
    pub tuner_home: PathBuf,
    /// Secret loopback token injected into bot CLI environments.
    pub ipc_token: String,
    /// Registered office bots (`default` secretary + specialist bots).
    pub bots: RwLock<Vec<OfficeBotSpec>>,
    /// Lazily initialized isolated CLI runtimes keyed by `bot_id`.
    pub runtimes: Mutex<HashMap<String, Arc<BotWorkerRuntime>>>,
    /// Live desk occupancy, communication links, and active `@mention` waves.
    pub live: Mutex<OfficeLiveState>,
    /// Notifies waiters when any room wave settles to idle.
    pub settle_notify: Notify,
}

impl OfficeRegistry {
    fn new(ctx: &WebAppCtx) -> Self {
        let mut raw = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut raw);
        let ipc_token = hex::encode(raw);
        let initial_bots = bots::load_or_seed_bots(&ctx.tuner_home, &ctx.config);
        Self {
            tuner_home: ctx.tuner_home.clone(),
            ipc_token,
            bots: RwLock::new(initial_bots),
            runtimes: Mutex::new(HashMap::new()),
            live: Mutex::new(OfficeLiveState::default()),
            settle_notify: Notify::new(),
        }
    }
}

static REGISTRIES: OnceLock<std::sync::Mutex<HashMap<PathBuf, Arc<OfficeRegistry>>>> = OnceLock::new();

/// Returns (or initializes) the singleton [`OfficeRegistry`] scoped to `ctx.tuner_home`.
pub fn registry_for(ctx: &WebAppCtx) -> Arc<OfficeRegistry> {
    let map_mutex = REGISTRIES.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let mut guard = map_mutex.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = guard.get(&ctx.tuner_home) {
        return existing.clone();
    }
    let reg = Arc::new(OfficeRegistry::new(ctx));
    guard.insert(ctx.tuner_home.clone(), reg.clone());
    reg
}

/// Writes `<vault_dir>/office_ipc.json` (`0600`) so `tuner --office` CLI commands can reach `:8743`.
pub fn publish_office_ipc(ctx: &WebAppCtx, port: u16) {
    let reg = registry_for(ctx);
    let _ = std::fs::create_dir_all(&ctx.vault_dir);
    let tmp = ctx.vault_dir.join(".office_ipc.json.tmp");
    let dst = ctx.vault_dir.join(IPC_FILE_NAME);
    let desc = OfficeIpcDescriptor {
        pid: std::process::id(),
        port,
        token: reg.ipc_token.clone(),
    };
    if let Ok(raw) = serde_json::to_string(&desc)
        && std::fs::write(&tmp, raw).is_ok()
    {
        set_mode_0600(&tmp);
        let _ = std::fs::rename(&tmp, &dst);
        set_mode_0600(&dst);
    }
}

/// Reads `<vault_dir>/office_ipc.json` if its daemon PID is still alive.
pub fn load_office_ipc(vault_dir: &Path) -> Option<OfficeIpcDescriptor> {
    let raw = std::fs::read_to_string(vault_dir.join(IPC_FILE_NAME)).ok()?;
    let desc: OfficeIpcDescriptor = serde_json::from_str(&raw).ok()?;
    if desc.pid == 0 || desc.port == 0 || desc.token.len() < 32 {
        return None;
    }
    #[cfg(target_os = "linux")]
    if !Path::new(&format!("/proc/{}", desc.pid)).exists() {
        return None;
    }
    Some(desc)
}

/// Builds `/dashboard/api/office/*` routes merged into the main dashboard router.
pub fn office_routes() -> Router {
    Router::new()
        .route("/dashboard/api/office/state", get(api_bots::handle_get_office_state))
        .route("/dashboard/api/office/bots", post(api_bots::handle_create_bot))
        .route(
            "/dashboard/api/office/bots/:bot_id",
            patch(api_bots::handle_update_bot).delete(api_bots::handle_delete_bot),
        )
        .route("/dashboard/api/office/rooms", post(api_rooms::handle_create_office_room))
        .route("/dashboard/api/office/discuss", post(api_rooms::handle_office_discuss))
}
