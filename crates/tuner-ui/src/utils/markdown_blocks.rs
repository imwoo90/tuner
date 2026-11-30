//! # Block-Level Markdown Section Builders (`utils/markdown_blocks.rs`)
//!
//! ## Overview
//! Helper builders for CoT `>!` spoiler `<details>`, GFM tables, headings, blockquotes, lists,
//! and paragraphs consumed by `utils/markdown.rs`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #markdown-blocks, #gfm-table, #cot-details, #blockquote

use crate::i18n::{Lang, t};
use crate::utils::markdown::escape_html;
use crate::utils::markdown_inline::render_inline_with_tokens;

pub(crate) fn parse_code_placeholder(trimmed: &str) -> Option<usize> {
    trimmed.strip_prefix("@@CODE_")?.strip_suffix("@@")?.parse::<usize>().ok()
}

pub(crate) fn split_table_row(line: &str) -> Vec<&str> {
    let mut s = line.trim();
    if let Some(stripped) = s.strip_prefix('|') {
        s = stripped;
    }
    if let Some(stripped) = s.strip_suffix('|') {
        s = stripped;
    }
    s.split('|').map(str::trim).collect()
}

pub(crate) fn is_table_divider(line: &str) -> bool {
    let cells = split_table_row(line);
    !cells.is_empty()
        && cells.iter().all(|c| {
            let core = c.strip_prefix(':').unwrap_or(c);
            let core = core.strip_suffix(':').unwrap_or(core);
            core.len() >= 2 && core.bytes().all(|b| b == b'-')
        })
}

pub(crate) fn parse_heading(trimmed: &str) -> Option<(usize, &str)> {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    if (1..=4).contains(&hashes) {
        let rest = &trimmed[hashes..];
        if rest.starts_with(char::is_whitespace) {
            let title = rest.trim_start();
            if !title.is_empty() {
                return Some((hashes, title));
            }
        }
    }
    None
}

pub(crate) fn parse_list_bullet(trimmed: &str) -> Option<&str> {
    let rest = trimmed.strip_prefix('-').or_else(|| trimmed.strip_prefix('*'))?;
    rest.starts_with(char::is_whitespace).then(|| rest.trim_start())
}

pub(crate) fn consume_cot_block(
    lines: &[&str],
    i: &mut usize,
    ui_lang: Lang,
    inline_tokens: &mut Vec<String>,
) -> String {
    let trimmed = lines[*i].trim();
    let mut summary = t(ui_lang, "cotSummary").to_string();
    if !trimmed.starts_with(">!") {
        summary = trimmed.replace("**", "");
        *i += 1;
    }
    let mut body_lines = Vec::new();
    while *i < lines.len() && lines[*i].trim().starts_with(">!") {
        let content = lines[*i].trim()[2..].trim_start();
        body_lines.push(render_inline_with_tokens(&escape_html(content), inline_tokens));
        *i += 1;
    }
    format!(
        "<details class=\"cot-block\"><summary>{}</summary><div class=\"cot-body\">{}</div></details>",
        escape_html(&summary),
        body_lines.join("<br>")
    )
}

pub(crate) fn consume_table_block(
    lines: &[&str],
    i: &mut usize,
    inline_tokens: &mut Vec<String>,
) -> String {
    let headers = split_table_row(lines[*i]);
    *i += 2;
    let mut rows = Vec::new();
    while *i < lines.len() && lines[*i].contains('|') && !lines[*i].trim().is_empty() {
        rows.push(split_table_row(lines[*i]));
        *i += 1;
    }
    let thead: String = headers
        .iter()
        .map(|h| format!("<th>{}</th>", render_inline_with_tokens(&escape_html(h), inline_tokens)))
        .collect();
    let tbody: String = rows
        .iter()
        .map(|r| {
            let tds: String = r
                .iter()
                .map(|c| format!("<td>{}</td>", render_inline_with_tokens(&escape_html(c), inline_tokens)))
                .collect();
            format!("<tr>{tds}</tr>")
        })
        .collect();
    format!("<div class=\"table-wrap\"><table><thead><tr>{thead}</tr></thead><tbody>{tbody}</tbody></table></div>")
}

pub(crate) fn consume_blockquote_or_list(
    lines: &[&str],
    i: &mut usize,
    inline_tokens: &mut Vec<String>,
) -> Option<String> {
    let trimmed = lines[*i].trim();
    if trimmed.starts_with("> ") {
        let mut q_lines = Vec::new();
        while *i < lines.len() && lines[*i].trim().starts_with("> ") {
            q_lines.push(render_inline_with_tokens(&escape_html(&lines[*i].trim()[2..]), inline_tokens));
            *i += 1;
        }
        return Some(format!("<blockquote>{}</blockquote>", q_lines.join("<br>")));
    }
    if parse_list_bullet(trimmed).is_some() {
        let mut items = Vec::new();
        while *i < lines.len() && let Some(txt) = parse_list_bullet(lines[*i].trim()) {
            items.push(format!("<li>{}</li>", render_inline_with_tokens(&escape_html(txt), inline_tokens)));
            *i += 1;
        }
        return Some(format!("<ul>{}</ul>", items.join("")));
    }
    None
}
