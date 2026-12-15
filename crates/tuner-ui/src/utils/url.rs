//! # Pure-Rust URL, Base64, and Topic Formatting Helpers (`utils/url.rs`)
//!
//! ## Overview
//! Provides zero-dependency RFC 3986 URI component encoding/decoding, UTF-8 Base64 encoding/decoding,
//! profile ID slugification, short model formatting, and automatic draft topic title derivation.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #url-encode, #base64, #slugify, #topic-title, #pure-rust

const HEX_UPPER: &[u8; 16] = b"0123456789ABCDEF";
const B64_TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Percent-encodes an arbitrary UTF-8 string for safe use as a URI query component.
pub fn encode_uri_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX_UPPER[(b >> 4) as usize] as char);
            out.push(HEX_UPPER[(b & 0x0F) as usize] as char);
        }
    }
    out
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Decodes percent-encoded UTF-8 sequences, falling back to raw bytes on invalid sequences.
pub fn decode_uri_component(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut raw = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            raw.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        raw.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(raw).unwrap_or_else(|_| input.to_string())
}

/// Encodes a UTF-8 string into standard Base64.
pub fn base64_encode_utf8(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0];
        let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };
        out.push(B64_TABLE[(b0 >> 2) as usize] as char);
        out.push(B64_TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_TABLE[(((b1 & 0x0F) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_TABLE[(b2 & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Decodes a standard Base64 string into raw bytes.
pub fn base64_decode_bytes(b64: &str) -> Option<Vec<u8>> {
    let clean: Vec<u8> = b64.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        if chunk.len() < 2 {
            return None;
        }
        let v0 = b64_val(chunk[0])?;
        let v1 = b64_val(chunk[1])?;
        out.push((v0 << 2) | (v1 >> 4));
        if chunk.len() > 2 && chunk[2] != b'=' {
            let v2 = b64_val(chunk[2])?;
            out.push(((v1 & 0x0F) << 4) | (v2 >> 2));
            if chunk.len() > 3 && chunk[3] != b'=' {
                let v3 = b64_val(chunk[3])?;
                out.push(((v2 & 0x03) << 6) | v3);
            }
        }
    }
    Some(out)
}

/// Decodes a standard Base64 string back into UTF-8 text.
pub fn base64_decode_utf8(b64: &str) -> Option<String> {
    let bytes = base64_decode_bytes(b64)?;
    String::from_utf8(bytes).ok()
}

/// Normalizes raw input into a valid lowercase profile slug (`a-z0-9_-`, max 24 chars).
pub fn slugify_profile_id(raw: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() || lower == '_' || lower == '-' {
            slug.push(lower);
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-');
    trimmed.chars().take(24).collect()
}

/// Strips verbose `antigravity-` prefixes from model display labels.
pub fn format_short_model(model: &str) -> &str {
    model.strip_prefix("antigravity-").unwrap_or(model)
}

fn strip_markdown_links_and_urls(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while !rest.is_empty() {
        if let Some(after_open) = rest.strip_prefix('[')
            && let Some((label, after_bracket)) = after_open.split_once("](")
            && let Some((_, tail)) = after_bracket.split_once(')')
        {
            out.push_str(label);
            rest = tail;
            continue;
        }
        let lower_prefix: String = rest.chars().take(8).collect::<String>().to_ascii_lowercase();
        if lower_prefix.starts_with("file://")
            || lower_prefix.starts_with("http://")
            || lower_prefix.starts_with("https://")
        {
            let token_end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let url_tok = &rest[..token_end];
            let seg = url_tok.rsplit('/').find(|s| !s.is_empty()).unwrap_or("");
            out.push_str(seg);
            rest = &rest[token_end..];
            continue;
        }
        if let Some(ch) = rest.chars().next() {
            out.push(ch);
            rest = &rest[ch.len_utf8()..];
        }
    }
    out
}

/// Derives an automatic topic title from initial prompt text or uploaded filenames.
pub fn derive_auto_topic_title(raw_text: &str, files: &[String]) -> Option<String> {
    let mut trimmed = raw_text.trim_start();
    if trimmed.starts_with('@')
        && let Some(idx) = trimmed.find(char::is_whitespace)
    {
        trimmed = trimmed[idx..].trim_start();
    }
    if let Some(after_slash) = trimmed.strip_prefix('/')
        && let Some(idx) = after_slash.find(char::is_whitespace)
        && after_slash[..idx]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        trimmed = after_slash[idx..].trim_start();
    }
    for raw_line in trimmed.lines() {
        let stripped = strip_markdown_links_and_urls(raw_line);
        let collapsed: String = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
        if !collapsed.is_empty() {
            let char_cnt = collapsed.chars().count();
            if char_cnt > 36 {
                let prefix: String = collapsed.chars().take(35).collect();
                return Some(format!("{}…", prefix.trim_end()));
            }
            return Some(collapsed);
        }
    }
    if let Some(first_file) = files.first() {
        let fname = first_file.rsplit('/').next().unwrap_or("file");
        let short: String = fname.chars().take(30).collect();
        return Some(format!("📎 {short}"));
    }
    None
}

/// Formats an RFC3339 timestamp into a short `HH:MM` display string.
pub fn format_message_time(rfc3339: &str) -> String {
    if rfc3339.is_empty() {
        return String::new();
    }
    let ms = js_sys::Date::parse(rfc3339);
    if ms.is_finite() {
        let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(ms));
        return format!("{:02}:{:02}", d.get_hours(), d.get_minutes());
    }
    if let Some((_, time_part)) = rfc3339.split_once('T')
        && time_part.len() >= 5
    {
        return time_part[..5].to_string();
    }
    String::new()
}
