//! # Code-Safe `@Mention` Parser & Multi-Speaker Prompt Formatter (`office/mentions.rs`)
//!
//! ## Overview
//! Extracts `@bot` and `@owner` mentions outside Markdown fenced/inline code spans while
//! ignoring email addresses and stripping common trailing punctuation or honorific suffixes.
//! Formats unseen multi-party room messages into structured context for each awakened bot.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #mention-parser, #multi-speaker-prompt, #owner-escalation

use super::bots::OfficeBotSpec;
use super::rooms::RoomMessageEntry;

const OWNER_ALIASES: &[&str] = &[
    "owner",
    "user",
    "human",
    "boss",
    "\u{c778}\u{ba85}",
    "\u{c778}\u{ba85}\u{b2d8}",
    "\u{b300}\u{d45c}",
    "\u{b300}\u{d45c}\u{b2d8}",
    "\u{c624}\u{b108}",
];

const TRAILING_PARTICLES: &[&str] = &[
    "\u{b2d8}\u{c5d0}\u{ac8c}",
    "\u{b2d8}\u{d55c}\u{d14c}",
    "\u{b2d8}\u{c740}",
    "\u{b2d8}\u{c774}",
    "\u{b2d8}\u{b3c4}",
    "\u{c5d0}\u{ac8c}",
    "\u{d55c}\u{d14c}",
    "\u{b2d8}",
    "\u{c528}",
];

/// Extracted `@mention` targets from a single message.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedMentions {
    /// Ordered, deduplicated canonical `bot_id`s mentioned in the message.
    pub bots: Vec<String>,
    /// True when the human owner (`@owner`, etc.) was explicitly mentioned.
    pub mentions_owner: bool,
}

/// Replaces fenced (```` ``` ````) and inline (`` ` ``) code spans with spaces so code never triggers `@mentions`.
pub fn strip_code_spans(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let mut in_fence = false;
    let mut in_inline = false;
    while i < chars.len() {
        if !in_inline && i + 2 < chars.len() && chars[i] == '`' && chars[i + 1] == '`' && chars[i + 2] == '`' {
            in_fence = !in_fence;
            out.push_str("   ");
            i += 3;
            continue;
        }
        if !in_fence && chars[i] == '`' {
            in_inline = !in_inline;
            out.push(' ');
            i += 1;
            continue;
        }
        out.push(if in_fence || in_inline { ' ' } else { chars[i] });
        i += 1;
    }
    out
}

fn normalize_handle(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_lowercase()
}

fn match_token_against_bots(raw_token: &str, bots: &[OfficeBotSpec]) -> Option<Option<String>> {
    let trimmed = raw_token.trim_matches(|c: char| {
        matches!(c, ',' | '.' | ':' | ';' | '!' | '?' | ')' | ']' | '}' | '"' | '\'' | '~')
    });
    if trimmed.is_empty() {
        return None;
    }
    let mut candidates = vec![normalize_handle(trimmed)];
    for suf in TRAILING_PARTICLES {
        if let Some(stripped) = candidates[0].strip_suffix(suf)
            && !stripped.is_empty()
        {
            candidates.push(stripped.to_string());
        }
    }
    for cand in &candidates {
        if OWNER_ALIASES.contains(&cand.as_str()) {
            return Some(None);
        }
        for b in bots {
            if b.id == *cand || normalize_handle(&b.name) == *cand {
                return Some(Some(b.id.clone()));
            }
            if b.aliases.iter().any(|a| normalize_handle(a) == *cand) {
                return Some(Some(b.id.clone()));
            }
        }
    }
    None
}

fn is_mention_boundary(prev: char) -> bool {
    prev.is_whitespace() || matches!(prev, '(' | '[' | ',' | ';' | ':' | '"' | '\'' | '>' | '/')
}

/// Parses all `@bot` and `@owner` mentions outside code blocks, optionally excluding `exclude_bot`.
pub fn parse_office_mentions(
    text: &str,
    bots: &[OfficeBotSpec],
    exclude_bot: Option<&str>,
) -> ParsedMentions {
    let scrubbed = strip_code_spans(text);
    let chars: Vec<char> = scrubbed.chars().collect();
    let mut res = ParsedMentions::default();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '@' && (i == 0 || is_mention_boundary(chars[i - 1])) {
            let start = i + 1;
            let mut end = start;
            while end < chars.len() && !chars[end].is_whitespace() {
                end += 1;
            }
            if end > start {
                let tok: String = chars[start..end].iter().collect();
                match match_token_against_bots(&tok, bots) {
                    Some(None) => res.mentions_owner = true,
                    Some(Some(bid)) if Some(bid.as_str()) != exclude_bot && !res.bots.contains(&bid) => {
                        res.bots.push(bid);
                    }
                    _ => {}
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    res
}

fn build_caller_instruction(caller_actor: &str) -> String {
    if caller_actor == "owner" {
        "Caller: Owner (@owner). Answer directly; mention @<colleague_id> only if delegating or consulting another bot.".to_string()
    } else {
        format!(
            "Caller: @{caller_actor}. Include `@{caller_actor}` if they need your reply to continue; OMIT all `@mentions` when the discussion is concluded so the thread stops cleanly; mention `@owner` only if human approval is required."
        )
    }
}

/// Formats unseen multi-party room messages for `target_bot` with caller & `@mention` guidance.
pub fn format_room_turn_prompt(
    topic_name: Option<&str>,
    participants: &[String],
    bots: &[OfficeBotSpec],
    target_bot: &str,
    caller_actor: &str,
    unseen: &[RoomMessageEntry],
) -> String {
    if participants.len() <= 2
        && participants.iter().any(|p| p == "owner")
        && unseen.len() == 1
        && unseen[0].sender == "user"
    {
        return unseen[0].text.clone();
    }
    let part_labels: Vec<String> = participants
        .iter()
        .map(|p| {
            if p == "owner" {
                "Owner (@owner)".to_string()
            } else if let Some(b) = bots.iter().find(|b| b.id == *p) {
                format!("{} (@{})", b.name, b.id)
            } else {
                format!("@{p}")
            }
        })
        .collect();
    let title = topic_name.unwrap_or("Office Collaboration Room");
    let mut body = format!(
        "[Virtual Office Room: \"{title}\" | Participants: {} | You: @{target_bot}]\n[{}]\n\n",
        part_labels.join(", "),
        build_caller_instruction(caller_actor)
    );
    for m in unseen {
        let speaker = match m.sender.as_str() {
            "user" => "Owner (@owner)".to_string(),
            "bot" => {
                let bid = m.bot_id.as_deref().unwrap_or("default");
                format!("{} (@{bid})", m.bot_name.as_deref().unwrap_or(bid))
            }
            _ => "System".to_string(),
        };
        body.push_str(&format!("[{speaker}]:\n{}\n\n", m.text.trim()));
    }
    body.trim().to_string()
}
