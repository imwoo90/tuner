//! # Virtual Office Collaboration Prompts & Part-Roster Sync (`office/bots_prompt.rs`)
//!
//! ## Overview
//! Formats the inter-Part collaboration system prompts injected into isolated [`super::bots::OfficeBotSpec`]
//! runtimes and synchronizes `@default`'s Tier-0 `office_parts.md` rule file whenever the active
//! Virtual Office Part roster changes.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-prompts, #colleague-protocol, #part-roster, #tier0-sync

use super::bots::OfficeBotSpec;
use crate::workspace::paths::resolve_paths;
use std::path::Path;

/// Synchronizes `~/.tuner/profiles/default/workspace/.agents/rules/office_parts.md` with active Parts.
pub fn sync_secretary_parts_rule(tuner_home: &Path, bots: &[OfficeBotSpec]) {
    let def_rules = resolve_paths(
        Some(tuner_home.to_path_buf()),
        None,
        None,
        Some("default".to_string()),
    )
    .workspace()
    .join(".agents")
    .join("rules");
    let rule_path = def_rules.join("office_parts.md");
    let Some(hint) = format_secretary_parts_hint(bots) else {
        let _ = std::fs::remove_file(rule_path);
        return;
    };
    if std::fs::create_dir_all(&def_rules).is_ok() {
        let doc = format!(
            "---\ntrigger: always_on\ndescription: \"Active Virtual Office Parts roster\"\n---\n# Active Virtual Office Parts\n\n{hint}\n"
        );
        let _ = std::fs::write(rule_path, doc);
    }
}

/// Formats a concise active-Parts directory note when specialist Parts exist (`bots.len() > 1`).
pub fn format_secretary_parts_hint(all_bots: &[OfficeBotSpec]) -> Option<String> {
    let specialists: Vec<String> = all_bots
        .iter()
        .filter(|b| b.id != "default")
        .map(|b| format!("`@{}` ({} {} — {})", b.id, b.avatar, b.name, b.role))
        .collect();
    if specialists.is_empty() {
        return None;
    }
    Some(format!(
        "[ACTIVE OFFICE PARTS: {}. When consulting or delegating work to any Part from `@default`, run via bash: `tuner --office discuss --from default --with <part_id> --title \"<topic>\" --message \"@<part_id> ...\"` — NEVER read another Part's `~/.tuner/profiles/<id>/` directory directly from disk.]",
        specialists.join(", ")
    ))
}

/// Builds the concise Part directory & `@mention` collaboration protocol prompt.
pub fn build_colleague_system_prompt(me: &OfficeBotSpec, all_bots: &[OfficeBotSpec]) -> String {
    let mut roster = String::new();
    for b in all_bots {
        let marker = if b.id == me.id { " (YOUR PART)" } else { "" };
        roster.push_str(&format!(
            "- `@{}` — {} {} [{}]{}\n",
            b.id, b.avatar, b.name, b.role, marker
        ));
    }
    let hire_hint = if me.id == "default" {
        "\n4. As Executive Secretary (`@default`), if a distinct recurring domain workload accumulates and genuinely benefits from isolated memory/skills, you may ask the user (`AskQuestion`) whether to create a dedicated Part, and upon approval run:\n   `tuner --office hire --id <slug> --name \"<Part Name>\" --role \"<Domain>\" --persona \"<Context Handover>\"`"
    } else {
        ""
    };
    format!(
        "[TUNER VIRTUAL OFFICE PROTOCOL]\nYou belong to Part `{}` (`@{}` — {}), sharing this Part's isolated memory and skills.\nActive Parts in this office:\n{}\nCollaboration Rules:\n1. Each Part's workspace (`~/.tuner/profiles/<id>/`) is strictly isolated — NEVER read another Part's profile directory directly from disk. Whenever you need domain data, notes, or review owned by another Part, ask that Part via office collaboration: either run `tuner --office discuss --from {} --with <part_id> --title \"<topic>\" --message \"@<part_id> ...\"` from bash (waits and prints their reply so you can incorporate it immediately), OR `@mention` `@<part_id>` in chat.\n2. When another Part `@mentions` you in a shared room, answer their question concisely and `@mention` the requesting `@<part_id>` back ONLY if they need to synthesize a final response; OMIT `@mentions` when concluding a final answer so the conversation terminates cleanly.\n3. Mention `@owner` ONLY when a human owner decision is required.{}",
        me.name, me.id, me.role, roster, me.id, hire_hint
    )
}

/// Appends [`format_secretary_parts_hint`] onto `prompt` when specialist Parts exist in `ctx`.
pub async fn append_secretary_parts_hint(ctx: &super::WebAppCtx, prompt: &mut String) {
    let reg = super::registry_for(ctx);
    let bots = reg.bots.read().await;
    if let Some(hint) = format_secretary_parts_hint(&bots) {
        prompt.push_str("\n\n");
        prompt.push_str(&hint);
    }
}

/// Merges a Part's custom `persona` string with the Virtual Office collaboration protocol prompt.
pub fn combine_prompts(persona: &str, office_proto: &str) -> Option<String> {
    let p = persona.trim();
    let o = office_proto.trim();
    match (p.is_empty(), o.is_empty()) {
        (true, true) => None,
        (false, true) => Some(p.to_string()),
        (true, false) => Some(o.to_string()),
        (false, false) => Some(format!("{p}\n\n{o}")),
    }
}
