//! # Block-Level Markdown Section Builders (`utils/markdown_blocks.rs`)
//!
//! ## Overview
//! Helper builders for CoT `>!` spoiler `<details>`, GFM tables, headings, GFM `[!NOTE|TIP|...]`
//! callouts, multi-paragraph bare-`>` blockquotes, and lists consumed by `utils/markdown.rs`.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #markdown-blocks, #gfm-table, #gfm-callout, #cot-details, #blockquote

use crate::i18n::{Lang, t};
use crate::utils::markdown::escape_html;
use crate::utils::markdown_inline::render_inline_with_tokens;

pub(crate) fn is_quote_line(trimmed: &str) -> bool {
    trimmed == ">" || trimmed.starts_with("> ")
}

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

fn callout_meta(tag_lower: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match tag_lower {
        "note" => Some((
            "note",
            "NOTE",
            r#"<circle cx="8" cy="8" r="6.5"/><line x1="8" y1="7.2" x2="8" y2="11"/><circle cx="8" cy="4.8" r="0.6" fill="currentColor"/>"#,
        )),
        "tip" => Some((
            "tip",
            "TIP",
            r#"<path d="M6 12.5h4M6.5 14.2h3M8 2a4.5 4.5 0 0 0-2.6 8.2c.4.3.6.8.6 1.3h4c0-.5.2-1 .6-1.3A4.5 4.5 0 0 0 8 2z"/>"#,
        )),
        "important" => Some((
            "important",
            "IMPORTANT",
            r#"<rect x="2" y="2.5" width="12" height="9.5" rx="2"/><line x1="8" y1="5.2" x2="8" y2="8.2"/><circle cx="8" cy="10" r="0.6" fill="currentColor"/>"#,
        )),
        "warning" => Some((
            "warning",
            "WARNING",
            r#"<path d="M8 2.2 14.3 13.5H1.7L8 2.2z"/><line x1="8" y1="6.5" x2="8" y2="9.8"/><circle cx="8" cy="11.7" r="0.6" fill="currentColor"/>"#,
        )),
        "caution" => Some((
            "caution",
            "CAUTION",
            r#"<polygon points="5.3 1.8 10.7 1.8 14.2 5.3 14.2 10.7 10.7 14.2 5.3 14.2 1.8 10.7 1.8 5.3"/><line x1="8" y1="5.2" x2="8" y2="8.8"/><circle cx="8" cy="11" r="0.6" fill="currentColor"/>"#,
        )),
        _ => None,
    }
}

fn parse_callout_header(line: &str) -> Option<(&'static str, &'static str, &'static str, &str)> {
    let after_open = line.trim_start().strip_prefix("[!")?;
    let (raw_tag, after_close) = after_open.split_once(']')?;
    let (kind, label, svg_inner) = callout_meta(&raw_tag.to_ascii_lowercase())?;
    Some((kind, label, svg_inner, after_close.trim()))
}

fn render_quote_paragraphs(raw_lines: &[&str], inline_tokens: &mut Vec<String>) -> String {
    let mut paras: Vec<String> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    for &line in raw_lines {
        if line.trim().is_empty() {
            if !cur.is_empty() {
                paras.push(format!("<p>{}</p>", cur.join("<br>")));
                cur.clear();
            }
        } else {
            cur.push(render_inline_with_tokens(&escape_html(line), inline_tokens));
        }
    }
    if !cur.is_empty() {
        paras.push(format!("<p>{}</p>", cur.join("<br>")));
    }
    paras.join("")
}

fn render_blockquote_or_callout(raw_lines: &[&str], inline_tokens: &mut Vec<String>) -> String {
    if let Some((kind, def_label, svg_inner, rest_first)) =
        raw_lines.first().and_then(|l| parse_callout_header(l))
    {
        let has_more_body = raw_lines[1..].iter().any(|l| !l.trim().is_empty());
        let (title_html, body_html) = if !rest_first.is_empty() && has_more_body {
            (
                render_inline_with_tokens(&escape_html(rest_first), inline_tokens),
                render_quote_paragraphs(&raw_lines[1..], inline_tokens),
            )
        } else if !rest_first.is_empty() {
            (
                def_label.to_string(),
                render_quote_paragraphs(&[rest_first], inline_tokens),
            )
        } else {
            (
                def_label.to_string(),
                render_quote_paragraphs(&raw_lines[1..], inline_tokens),
            )
        };
        let body_wrap = if body_html.is_empty() {
            String::new()
        } else {
            format!("<div class=\"gfm-callout-body\">{body_html}</div>")
        };
        return format!(
            "<div class=\"gfm-callout gfm-callout-{kind}\"><div class=\"gfm-callout-title\"><svg class=\"gfm-callout-icon\" width=\"13\" height=\"13\" viewBox=\"0 0 16 16\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.7\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\">{svg_inner}</svg><span>{title_html}</span></div>{body_wrap}</div>"
        );
    }
    format!("<blockquote>{}</blockquote>", render_quote_paragraphs(raw_lines, inline_tokens))
}

pub(crate) fn consume_blockquote_or_list(
    lines: &[&str],
    i: &mut usize,
    inline_tokens: &mut Vec<String>,
) -> Option<String> {
    let trimmed = lines[*i].trim();
    if is_quote_line(trimmed) {
        let mut raw_q_lines = Vec::new();
        while *i < lines.len() && is_quote_line(lines[*i].trim()) {
            let cur = lines[*i].trim();
            raw_q_lines.push(cur.strip_prefix("> ").unwrap_or(""));
            *i += 1;
        }
        return Some(render_blockquote_or_callout(&raw_q_lines, inline_tokens));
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
