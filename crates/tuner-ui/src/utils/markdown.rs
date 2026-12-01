//! # Pure-Rust Safe Markdown Renderer (`utils/markdown.rs`)
//!
//! ## Overview
//! Converts raw Markdown strings into sanitized HTML matching legacy `markdown.js`: HTML entity
//! escaping, line-numbered fenced code blocks with copy buttons, CoT `>!` spoiler blocks, GFM tables,
//! headings (`h1`..`h4`), blockquotes, lists, and `file://` / `https://` inline elements.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #markdown, #html-sanitizer, #code-block, #file-preview-chip, #gfm-table

use crate::i18n::{Lang, t};
use crate::utils::markdown_blocks::{
    consume_blockquote_or_list, consume_cot_block, consume_table_block, is_quote_line,
    is_table_divider, parse_code_placeholder, parse_heading, parse_list_bullet,
};
use crate::utils::markdown_inline::render_inline_with_tokens;
use crate::utils::url::{base64_encode_utf8, decode_uri_component};

/// Escapes `&`, `<`, `>`, `"`, and `'` to prevent XSS injection when rendering HTML.
pub fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 16);
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Strips `file://` scheme, query/hash fragments, and percent-decodes an absolute file path.
pub fn clean_file_path(raw_url: &str) -> String {
    let without_scheme = if raw_url.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("file://")) {
        &raw_url[7..]
    } else {
        raw_url
    };
    let no_hash = without_scheme.split('#').next().unwrap_or(without_scheme);
    decode_uri_component(no_hash.split('?').next().unwrap_or(no_hash))
}

fn render_code_block(lang_hint: &str, code_text: &str, ui_lang: Lang) -> String {
    let safe_lang = escape_html(if lang_hint.is_empty() { "text" } else { lang_hint });
    let trimmed_code = code_text.strip_suffix('\n').unwrap_or(code_text);
    let mut numbered = String::new();
    for (idx, line) in trimmed_code.split('\n').enumerate() {
        numbered.push_str(&format!(
            "<div class=\"code-line\"><span class=\"ln\">{}</span><span>{}</span></div>",
            idx + 1,
            escape_html(line)
        ));
    }
    let b64 = base64_encode_utf8(code_text);
    let copy_lbl = escape_html(t(ui_lang, "copy"));
    format!(
        "<div class=\"code-block\"><div class=\"code-header\"><span>{safe_lang}</span><button type=\"button\" class=\"btn btn-sm copy-code-btn code-copy-btn\" data-code-b64=\"{}\">{copy_lbl}</button></div><pre class=\"code-pre\"><code>{numbered}</code></pre></div>",
        escape_html(&b64)
    )
}

fn extract_fenced_code_blocks(raw: &str, ui_lang: Lang) -> (String, Vec<String>) {
    let mut code_blocks = Vec::new();
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(fence_pos) = rest.find("```") {
        out.push_str(&rest[..fence_pos]);
        let after_fence = &rest[fence_pos + 3..];
        if let Some(nl_pos) = after_fence.find('\n') {
            let lang_tag = &after_fence[..nl_pos];
            if lang_tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                && let Some(close_pos) = after_fence[nl_pos + 1..].find("```")
            {
                let code_body = &after_fence[nl_pos + 1..nl_pos + 1 + close_pos];
                out.push_str(&format!("\n@@CODE_{}@@\n", code_blocks.len()));
                code_blocks.push(render_code_block(lang_tag, code_body, ui_lang));
                rest = &after_fence[nl_pos + 1 + close_pos + 3..];
                continue;
            }
        }
        out.push_str("```");
        rest = after_fence;
    }
    out.push_str(rest);
    (out, code_blocks)
}

fn consume_paragraph(lines: &[&str], i: &mut usize, inline_tokens: &mut Vec<String>) -> Option<String> {
    let mut p_lines = Vec::new();
    while *i < lines.len() {
        let cur_t = lines[*i].trim();
        if cur_t.is_empty()
            || parse_code_placeholder(cur_t).is_some()
            || parse_heading(cur_t).is_some()
            || is_quote_line(cur_t)
            || cur_t.starts_with(">!")
            || parse_list_bullet(cur_t).is_some()
        {
            break;
        }
        p_lines.push(render_inline_with_tokens(&escape_html(lines[*i]), inline_tokens));
        *i += 1;
    }
    (!p_lines.is_empty()).then(|| format!("<p>{}</p>", p_lines.join("<br>")))
}

/// Renders Markdown using Korean default labels (used by JS shim and default calls).
pub fn render_markdown(raw: &str) -> String {
    render_markdown_with_lang(raw, Lang::Ko)
}

/// Renders Markdown into safe HTML localized for `ui_lang`.
pub fn render_markdown_with_lang(raw: &str, ui_lang: Lang) -> String {
    if raw.is_empty() {
        return String::new();
    }
    let (with_placeholders, code_blocks) = extract_fenced_code_blocks(raw, ui_lang);
    let lines: Vec<&str> = with_placeholders.split('\n').collect();
    let mut out = Vec::new();
    let mut inline_tokens = Vec::new();
    let mut i = 0;

    while i < lines.len() {
        let trimmed = lines[i].trim();
        if trimmed.is_empty() {
            i += 1;
        } else if let Some(b) = parse_code_placeholder(trimmed).and_then(|idx| code_blocks.get(idx)) {
            out.push(b.clone());
            i += 1;
        } else if trimmed.starts_with(">!")
            || ((trimmed.contains("Thinking Process") || trimmed.contains("Tool Calls"))
                && i + 1 < lines.len()
                && lines[i + 1].trim().starts_with(">!"))
        {
            out.push(consume_cot_block(&lines, &mut i, ui_lang, &mut inline_tokens));
        } else if lines[i].contains('|') && i + 1 < lines.len() && is_table_divider(lines[i + 1]) {
            out.push(consume_table_block(&lines, &mut i, &mut inline_tokens));
        } else if let Some((lvl, title)) = parse_heading(trimmed) {
            out.push(format!("<h{lvl}>{}</h{lvl}>", render_inline_with_tokens(&escape_html(title), &mut inline_tokens)));
            i += 1;
        } else if let Some(bl_html) = consume_blockquote_or_list(&lines, &mut i, &mut inline_tokens) {
            out.push(bl_html);
        } else if let Some(p_html) = consume_paragraph(&lines, &mut i, &mut inline_tokens) {
            out.push(p_html);
        }
    }

    let mut final_html = out.join("");
    for (idx, tok_html) in inline_tokens.iter().enumerate() {
        final_html = final_html.replacen(&format!("@@TKN_{idx}@@"), tok_html, 1);
    }
    final_html
}

#[cfg(test)]
mod tests {
    use super::render_markdown;

    #[test]
    fn renders_bare_file_and_https_query_urls_cleanly() {
        let html = render_markdown(
            "Bare file:///home/wimvm/.tuner/profiles/default/workspace/test_log.md and https://github.com/imwoo90/tuner?a=1&b=2.",
        );
        assert!(html.contains(
            "data-file-path=\"/home/wimvm/.tuner/profiles/default/workspace/test_log.md\""
        ));
        assert!(html.contains("href=\"https://github.com/imwoo90/tuner?a=1&amp;b=2\""));
    }

    #[test]
    fn renders_markdown_links_headings_code_and_escapes_xss() {
        let md = "#### Title <script>alert(1)</script>\n\nSee [sample.md](file:///tmp/sample.md#L10).\n\n```rust\nfn ok() {}\n```";
        let html = render_markdown(md);
        assert!(html.contains("<h4>Title &lt;script&gt;alert(1)&lt;/script&gt;</h4>"));
        assert!(html.contains("class=\"file-chip\" data-file-path=\"/tmp/sample.md\""));
        assert!(html.contains("copy-code-btn code-copy-btn"));
        assert!(!html.contains("<script>"));
    }

    #[test]
    fn renders_all_five_gfm_callouts_and_bare_quote_continuity() {
        let md = "\
> [!NOTE]
> First note paragraph
>
> Second note paragraph

> [!tip] Quick inline tip

> [!IMPORTANT]
> Must-know detail

> [!WARNING] Custom Warning Header
> Watch out for <img onerror=1>

> [!caution]
> Destructive step

> Plain quote para 1
>
> Plain quote para 2

>! Hidden reasoning line";
        let html = render_markdown(md);
        for kind in ["note", "tip", "important", "warning", "caution"] {
            assert!(
                html.contains(&format!("class=\"gfm-callout gfm-callout-{kind}\"")),
                "missing callout class for {kind}"
            );
        }
        assert_eq!(html.matches("class=\"gfm-callout ").count(), 5);
        assert!(html.contains("<svg class=\"gfm-callout-icon\" width=\"13\" height=\"13\""));
        assert!(html.contains("<p>First note paragraph</p><p>Second note paragraph</p>"));
        assert!(html.contains("<span>Custom Warning Header</span>"));
        assert!(html.contains("&lt;img onerror=1&gt;"));
        assert_eq!(html.matches("<blockquote>").count(), 1);
        assert!(html.contains("<blockquote><p>Plain quote para 1</p><p>Plain quote para 2</p></blockquote>"));
        assert!(html.contains("<details class=\"cot-block\">"));
    }
}
