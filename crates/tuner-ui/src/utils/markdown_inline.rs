//! # Inline Markdown & Bare URL Parser (`utils/markdown_inline.rs`)
//!
//! ## Overview
//! Token-stashing inline Markdown parser handling inline code spans, `[label](file://...)` and
//! `[label](/abs/path)` preview chips, `[label](https://...)` external links, bare `file://` and
//! `https://` URLs (including `&amp;` query strings without corrupting `t`/`g`/`l`/`&`), and emphasis.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #markdown-inline, #file-chip, #bare-url, #xss-safe, #token-stash

use crate::utils::markdown::{clean_file_path, escape_html};

fn stash_token(tokens: &mut Vec<String>, html: String) -> String {
    let id = format!("@@TKN_{}@@", tokens.len());
    tokens.push(html);
    id
}

fn stash_inline_code(input: &str, tokens: &mut Vec<String>) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(open_idx) = rest.find('`') {
        out.push_str(&rest[..open_idx]);
        let after_open = &rest[open_idx + 1..];
        if let Some(close_idx) = after_open.find('`') && close_idx > 0 {
            let code = &after_open[..close_idx];
            out.push_str(&stash_token(tokens, format!("<code>{code}</code>")));
            rest = &after_open[close_idx + 1..];
        } else {
            out.push('`');
            rest = after_open;
        }
    }
    out.push_str(rest);
    out
}

fn build_markdown_link_html(label: &str, raw_href: &str) -> Option<String> {
    if raw_href.is_empty() || raw_href.chars().any(char::is_whitespace) {
        return None;
    }
    let raw_dec = raw_href.replace("&amp;", "&");
    let is_file = raw_dec.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("file://"))
        || (raw_dec.starts_with('/') && !raw_dec.starts_with("//"));
    if is_file {
        let fpath = clean_file_path(&raw_dec);
        return Some(format!(
            "<button type=\"button\" class=\"file-chip\" data-file-path=\"{}\">📄 {label}</button>",
            escape_html(&fpath)
        ));
    }
    let is_http = raw_dec.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("http://"))
        || raw_dec.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("https://"));
    if is_http {
        return Some(format!(
            "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{label}</a>",
            escape_html(&raw_dec)
        ));
    }
    None
}

fn stash_markdown_links(input: &str, tokens: &mut Vec<String>) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let bang = bytes[i] == b'!' && i + 1 < bytes.len() && bytes[i + 1] == b'[';
        let bpos_opt = if bang {
            Some(i + 1)
        } else if bytes[i] == b'[' {
            Some(i)
        } else {
            None
        };
        if let Some(bpos) = bpos_opt
            && let Some(rel_close_b) = input[bpos + 1..].find("](")
        {
            let label = &input[bpos + 1..bpos + 1 + rel_close_b];
            let href_start = bpos + 1 + rel_close_b + 2;
            if !label.is_empty()
                && !label.contains(']')
                && let Some(rel_close_p) = input[href_start..].find(')')
                && let Some(link_html) = build_markdown_link_html(label, &input[href_start..href_start + rel_close_p])
            {
                out.push_str(&stash_token(tokens, link_html));
                i = href_start + rel_close_p + 1;
                continue;
            }
        }
        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn find_url_end(slice: &str, stop_at_comma_semi: bool) -> usize {
    let mut idx = 0;
    while idx < slice.len() {
        let rem = &slice[idx..];
        if rem.starts_with("&lt;")
            || rem.starts_with("&gt;")
            || rem.starts_with("&quot;")
            || rem.starts_with("&#39;")
            || rem.starts_with("@@TKN_")
        {
            break;
        }
        let Some(ch) = rem.chars().next() else {
            break;
        };
        if ch.is_whitespace()
            || matches!(ch, '(' | ')' | '[' | ']' | '`')
            || (stop_at_comma_semi && matches!(ch, ',' | ';'))
        {
            break;
        }
        idx += ch.len_utf8();
    }
    idx
}

fn stash_bare_file_urls(input: &str, tokens: &mut Vec<String>) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let rem = &input[i..];
        if rem.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("file://")) {
            let end = find_url_end(rem, true);
            if end > 7 {
                let matched = &rem[..end];
                let trimmed = matched.trim_end_matches(['.', ',', ';']);
                let trail = &matched[trimmed.len()..];
                let fpath = clean_file_path(&trimmed.replace("&amp;", "&"));
                let base = fpath.rsplit('/').find(|s| !s.is_empty()).unwrap_or(&fpath);
                out.push_str(&stash_token(
                    tokens,
                    format!(
                        "<button type=\"button\" class=\"file-chip\" data-file-path=\"{}\">📄 {}</button>",
                        escape_html(&fpath),
                        escape_html(base)
                    ),
                ));
                out.push_str(trail);
                i += end;
                continue;
            }
        }
        if let Some(ch) = rem.chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn stash_bare_http_urls(input: &str, tokens: &mut Vec<String>) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let rem = &input[i..];
        let scheme_len = if rem.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("https://")) {
            Some(8)
        } else if rem.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("http://")) {
            Some(7)
        } else {
            None
        };
        if let Some(slen) = scheme_len {
            let end = find_url_end(rem, false);
            if end > slen {
                let matched = &rem[..end];
                let trimmed = matched.trim_end_matches(['.', ',', ';', '!', '?']);
                if trimmed.len() > slen {
                    let trail = &matched[trimmed.len()..];
                    let raw_href = trimmed.replace("&amp;", "&");
                    out.push_str(&stash_token(
                        tokens,
                        format!(
                            "<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{trimmed}</a>",
                            escape_html(&raw_href)
                        ),
                    ));
                    out.push_str(trail);
                    i += end;
                    continue;
                }
            }
        }
        if let Some(ch) = rem.chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn replace_delimited(input: &str, delim: &str, open_tag: &str, close_tag: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    let dlen = delim.len();
    while let Some(pos) = rest.find(delim) {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + dlen..];
        if let Some(end_pos) = after.find(delim)
            && end_pos > 0
            && !after[..end_pos].contains('*')
        {
            out.push_str(open_tag);
            out.push_str(&after[..end_pos]);
            out.push_str(close_tag);
            rest = &after[end_pos + dlen..];
        } else {
            out.push_str(delim);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

/// Renders inline Markdown elements on an already HTML-escaped line, pushing HTML into `tokens`.
pub fn render_inline_with_tokens(escaped_line: &str, tokens: &mut Vec<String>) -> String {
    let s1 = stash_inline_code(escaped_line, tokens);
    let s2 = stash_markdown_links(&s1, tokens);
    let s3 = stash_bare_file_urls(&s2, tokens);
    let s4 = stash_bare_http_urls(&s3, tokens);
    let s5 = replace_delimited(&s4, "***", "<strong><em>", "</em></strong>");
    let s6 = replace_delimited(&s5, "**", "<strong>", "</strong>");
    replace_delimited(&s6, "*", "<em>", "</em>")
}
