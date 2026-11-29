//! # Virtual Office Bot Roster & Isolated Profile Runtimes (`office/bots.rs`)
//!
//! ## Overview
//! Persists the Virtual Office bot roster (`~/.tuner/office_bots.json`), provisions isolated
//! per-bot profile directories (`~/.tuner/profiles/<bot_id>/` with independent workspace, vault,
//! rules, memory, and skills), and constructs isolated [`AntigravityCli`] runtimes.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-bots, #bot-roster, #profile-isolation, #colleague-prompt

use super::WebAppCtx;
use crate::cli::antigravity::AntigravityCli;
use crate::config::CliConfig;
use crate::security::vault_auth::proxy::set_mode_0600;
use crate::session::data::SessionData;
use crate::workspace::paths::{resolve_paths, TunerPaths};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const BOTS_FILE: &str = "office_bots.json";
const DEFAULT_SECRETARY_KO: &str = "\u{c6b0}\u{d29c}\u{b108}";

/// Persistent specification for an office bot employee.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OfficeBotSpec {
    /// Unique lowercase identifier (`"default"` or `[a-z0-9_-]{1,24}`).
    pub id: String,
    /// Human-friendly display name.
    pub name: String,
    /// Job title / specialty summary.
    pub role: String,
    /// Single emoji avatar shown on desks and chat bubbles.
    pub avatar: String,
    /// Default CLI provider (`antigravity`, `claude`, `codex`).
    pub provider: String,
    /// Default canonical model identifier.
    pub model: String,
    /// Optional default reasoning effort level.
    pub effort: Option<String>,
    /// Role-specific persona & domain instructions.
    #[serde(default)]
    pub persona_prompt: String,
    /// Additional `@mention` aliases (without leading `@`).
    #[serde(default)]
    pub aliases: Vec<String>,
    /// True for the primary executive secretary (`default`) connected to Telegram & Voice.
    #[serde(default)]
    pub is_secretary: bool,
    /// Creation timestamp (RFC3339).
    pub created_at: String,
}

/// Isolated execution runtime for a single office bot.
pub struct BotWorkerRuntime {
    /// Bot identifier.
    pub bot_id: String,
    /// Deterministic negative `chat_id` slot preventing warm-pool collisions across bots.
    pub slot_cid: i64,
    /// Resolved profile paths (`~/.tuner/profiles/<bot_id>`).
    pub paths: TunerPaths,
    /// Isolated workspace directory.
    pub working_dir: PathBuf,
    /// Base CLI configuration for this bot.
    pub config: CliConfig,
    /// Dedicated multi-provider CLI orchestrator & PTY pool.
    pub cli: Arc<AntigravityCli>,
}

/// Default built-in executive secretary (`default` / `Woo-Tuner`).
pub fn default_secretary_spec(cfg: &CliConfig) -> OfficeBotSpec {
    let prov = SessionData::effective_provider(&cfg.provider, "antigravity").to_string();
    let model = SessionData::default_model_for_provider(&prov, cfg.model.as_deref());
    OfficeBotSpec {
        id: "default".to_string(),
        name: DEFAULT_SECRETARY_KO.to_string(),
        role: "CEO / Executive Secretary".to_string(),
        avatar: "\u{1f916}".to_string(),
        provider: prov,
        model,
        effort: cfg.effort.clone(),
        persona_prompt: String::new(),
        aliases: vec!["wootuner".to_string(), "secretary".to_string(), "ceo".to_string()],
        is_secretary: true,
        created_at: Utc::now().to_rfc3339(),
    }
}

/// Validates a candidate `bot_id` slug (`[a-z0-9_-]{1,24}`, reserved words rejected).
pub fn validate_bot_id(raw: &str) -> Result<String, String> {
    let s = raw.trim().to_ascii_lowercase();
    if s.is_empty() || s.len() > 24 {
        return Err("Bot ID must be 1..24 characters".to_string());
    }
    if matches!(s.as_str(), "default" | "owner" | "user" | "all" | "system") {
        return Err(format!("Bot ID `{s}` is reserved"));
    }
    if !s.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) {
        return Err("Bot ID must start with a lowercase letter or digit".to_string());
    }
    if !s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_') {
        return Err("Bot ID may only contain a-z, 0-9, '-', and '_'".to_string());
    }
    Ok(s)
}

/// Loads `~/.tuner/office_bots.json`, ensuring `"default"` is always first.
pub fn load_or_seed_bots(tuner_home: &Path, default_cfg: &CliConfig) -> Vec<OfficeBotSpec> {
    let path = tuner_home.join(BOTS_FILE);
    let mut list: Vec<OfficeBotSpec> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    if let Some(pos) = list.iter().position(|b| b.id == "default") {
        list[pos].is_secretary = true;
        if pos != 0 {
            let def = list.remove(pos);
            list.insert(0, def);
        }
    } else {
        list.insert(0, default_secretary_spec(default_cfg));
    }
    list
}

/// Atomically persists the office bot roster (`0600`).
pub fn save_bots_atomic(tuner_home: &Path, bots: &[OfficeBotSpec]) -> Result<(), String> {
    std::fs::create_dir_all(tuner_home).map_err(|e| e.to_string())?;
    let tmp = tuner_home.join(".office_bots.json.tmp");
    let dst = tuner_home.join(BOTS_FILE);
    let raw = serde_json::to_string_pretty(bots).map_err(|e| e.to_string())?;
    std::fs::write(&tmp, raw).map_err(|e| e.to_string())?;
    set_mode_0600(&tmp);
    std::fs::rename(&tmp, &dst).map_err(|e| e.to_string())?;
    set_mode_0600(&dst);
    Ok(())
}

fn deterministic_slot_cid(bot_id: &str) -> i64 {
    if bot_id == "default" {
        return 0;
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bot_id.hash(&mut h);
    let offset = (h.finish() % 8_000_000) as i64;
    -9_000_000 - offset
}

/// Provisions `~/.tuner/profiles/<bot_id>/` and writes its role rule file.
pub fn ensure_bot_workspace(tuner_home: &Path, spec: &OfficeBotSpec) -> Result<TunerPaths, String> {
    let paths = resolve_paths(Some(tuner_home.to_path_buf()), None, None, Some(spec.id.clone()));
    if spec.id != "default" {
        let _ = crate::workspace::sync::init_workspace(&paths);
        let _ = std::fs::create_dir_all(paths.vault_dir());
        let rules_dir = paths.workspace().join(".agents").join("rules");
        let _ = std::fs::create_dir_all(&rules_dir);
        let role_md = format!(
            "---\ntrigger: always_on\ndescription: \"Office bot role and identity\"\n---\n# Bot Identity\n\n- **Bot ID**: `@{}`\n- **Display Name**: `{}`\n- **Role**: `{}`\n\n## Role Instructions\n{}\n",
            spec.id,
            spec.name,
            spec.role,
            if spec.persona_prompt.trim().is_empty() {
                "Operate as a domain specialist within the Tuner Virtual Office."
            } else {
                spec.persona_prompt.trim()
            }
        );
        let _ = std::fs::write(rules_dir.join("office_role.md"), role_md);
    }
    Ok(paths)
}

/// Builds the concise Part directory & `@mention` collaboration protocol prompt.
pub fn build_colleague_system_prompt(me: &OfficeBotSpec, all_bots: &[OfficeBotSpec]) -> String {
    let mut roster = String::new();
    for b in all_bots {
        let marker = if b.id == me.id { " (YOUR PART)" } else { "" };
        roster.push_str(&format!("- `@{}` — {} {} [{}]{}\n", b.id, b.avatar, b.name, b.role, marker));
    }
    let hire_hint = if me.id == "default" {
        "\n4. As Executive Secretary (`@default`), if a distinct recurring domain workload accumulates and genuinely benefits from isolated memory/skills, you may ask the user (`AskQuestion`) whether to create a dedicated Part, and upon approval run:\n   `tuner --office hire --id <slug> --name \"<Part Name>\" --role \"<Domain>\" --persona \"<Context Handover>\"`"
    } else {
        ""
    };
    format!(
        "[TUNER VIRTUAL OFFICE PROTOCOL]\nYou belong to Part `{}` (`@{}` — {}), sharing this Part's isolated memory and skills.\nActive Parts in this office:\n{}\nCollaboration Rules:\n1. In shared topics, Parts wake up ONLY when explicitly `@mentioned` (e.g. `@part_id`). Include `@<part_id>` when requesting input from another Part, and OMIT `@mentions` when concluding so discussions terminate cleanly.\n2. Mention `@owner` ONLY when a human owner decision or approval is required.\n3. To coordinate across Parts from shell/tools, run:\n   `tuner --office discuss --from {} --with <part1,part2> --title \"<topic>\" --message \"@part1 ...\"`{}",
        me.name, me.id, me.role, roster, me.id, hire_hint
    )
}

fn construct_runtime(
    ctx: &WebAppCtx,
    spec: &OfficeBotSpec,
    append_sys: Option<String>,
) -> Result<Arc<BotWorkerRuntime>, String> {
    let paths = ensure_bot_workspace(&ctx.tuner_home, spec)?;
    let working_dir = if spec.id == "default" { ctx.working_dir.clone() } else { paths.workspace() };
    let _ = std::fs::create_dir_all(&working_dir);
    let slot_cid = deterministic_slot_cid(&spec.id);
    let mut cfg = (*ctx.config).clone();
    cfg.transport = "web".to_string();
    cfg.chat_id = slot_cid;
    cfg.working_dir = working_dir.clone();
    cfg.provider = spec.provider.clone();
    cfg.model = Some(spec.model.clone());
    cfg.effort = spec.effort.clone();
    cfg.append_system_prompt = append_sys;
    let cli = if spec.id == "default" {
        let mut c = (*ctx.cli).clone();
        c.config = cfg.clone();
        Arc::new(c)
    } else {
        Arc::new(AntigravityCli::new(cfg.clone()))
    };
    Ok(Arc::new(BotWorkerRuntime {
        bot_id: spec.id.clone(),
        slot_cid,
        paths,
        working_dir,
        config: cfg,
        cli,
    }))
}

/// Resolves or initializes the [`BotWorkerRuntime`] for `bot_id`.
pub async fn get_or_init_runtime(ctx: &Arc<WebAppCtx>, bot_id: &str) -> Result<(OfficeBotSpec, Arc<BotWorkerRuntime>), String> {
    let reg = super::registry_for(ctx);
    let all_bots = reg.bots.read().await.clone();
    let spec = all_bots
        .iter()
        .find(|b| b.id == bot_id)
        .cloned()
        .ok_or_else(|| format!("Unknown office bot `{bot_id}`"))?;
    let append_sys = combine_prompts(spec.persona_prompt.as_str(), &build_colleague_system_prompt(&spec, &all_bots));
    let mut map = reg.runtimes.lock().await;
    if let Some(existing) = map.get(bot_id)
        && existing.config.append_system_prompt == append_sys
    {
        return Ok((spec, existing.clone()));
    }
    let rt = construct_runtime(ctx, &spec, append_sys)?;
    map.insert(spec.id.clone(), rt.clone());
    Ok((spec, rt))
}

fn combine_prompts(persona: &str, office_proto: &str) -> Option<String> {
    let p = persona.trim();
    let o = office_proto.trim();
    match (p.is_empty(), o.is_empty()) {
        (true, true) => None,
        (false, true) => Some(p.to_string()),
        (true, false) => Some(o.to_string()),
        (false, false) => Some(format!("{p}\n\n{o}")),
    }
}
