//! # Browser Executable Discovery & Profile Lock Hygiene (`browser_env.rs`)
//!
//! ## Overview
//! Resolves the canonical desktop Chrome/Chromium binary (preserving identical TLS/WebGL
//! fingerprints across host and Docker Playwright environments), enforces exclusive
//! `.vault_profile.lock` (`0600`) flock mutual exclusion with Python `vault_browser.py`, and
//! safely cleans stale `SingletonLock` artifacts from persistent Vault browser profile directories.
//!
//! ## Search Tags
//! #browser-discovery, #profile-lock-cleanup, #docker-sandbox-flags

use super::proxy::{set_mode_0600, set_mode_0700};
use crate::security::vault::current_unix_secs;
use crate::setup::doctor::which_bin;
use std::path::{Path, PathBuf};

/// Cross-language exclusive flock filename shared with Python `vault_browser.py`.
pub const PROFILE_LOCK_FILE: &str = ".vault_profile.lock";

/// Exclusive OS `flock` guard on `<profile_dir>/.vault_profile.lock` (`0600`).
/// Released automatically on [`Drop`].
pub struct VaultProfileLock {
    #[cfg_attr(not(unix), allow(dead_code))]
    file: std::fs::File,
}

impl Drop for VaultProfileLock {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::io::AsRawFd;
            let _ = nix::fcntl::flock(self.file.as_raw_fd(), nix::fcntl::FlockArg::Unlock);
        }
    }
}

/// Acquires an exclusive non-blocking OS `flock` on `<profile_dir>/.vault_profile.lock` (`0600`).
pub fn acquire_profile_lock(profile_dir: &Path) -> Result<VaultProfileLock, String> {
    std::fs::create_dir_all(profile_dir)
        .map_err(|e| format!("Failed to create browser profile dir {:?}: {}", profile_dir, e))?;
    set_mode_0700(profile_dir);
    let _ = std::fs::create_dir_all(profile_dir.join(".xdg_cache"));

    let lock_path = profile_dir.join(PROFILE_LOCK_FILE);
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|e| format!("Failed to open profile lock {:?}: {}", lock_path, e))?;
    set_mode_0600(&lock_path);

    #[cfg(unix)]
    {
        use std::io::{Read, Seek, SeekFrom, Write};
        use std::os::unix::io::AsRawFd;
        if let Err(err) = nix::fcntl::flock(
            file.as_raw_fd(),
            nix::fcntl::FlockArg::LockExclusiveNonblock,
        ) {
            let mut holder = String::new();
            if file.seek(SeekFrom::Start(0)).is_ok() {
                let _ = file.read_to_string(&mut holder);
            }
            let holder = holder.trim();
            let suffix = if holder.is_empty() {
                String::new()
            } else {
                format!(" ({holder})")
            };
            return Err(format!(
                "Vault browser profile '{}' is already locked by another active session{suffix} ({err}). \
                 Never open two Chrome sessions on the same Vault profile concurrently.",
                profile_dir.display()
            ));
        }
        let meta = format!("pid={} started={}\n", std::process::id(), current_unix_secs());
        if file.seek(SeekFrom::Start(0)).is_ok() && file.set_len(0).is_ok() {
            let _ = file.write_all(meta.as_bytes());
            let _ = file.flush();
        }
    }

    Ok(VaultProfileLock { file })
}

/// Resolves the Chrome/Chromium executable in deterministic fingerprint-preserving order.
pub fn resolve_browser_binary() -> Result<PathBuf, String> {
    if let Ok(env_bin) = std::env::var("TUNER_CHROME_BIN") {
        let p = PathBuf::from(env_bin.trim());
        if p.is_file() {
            return Ok(p);
        }
    }
    for sys_bin in [
        "/usr/bin/google-chrome",
        "/usr/bin/google-chrome-stable",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
    ] {
        let p = PathBuf::from(sys_bin);
        if p.is_file() {
            return Ok(p);
        }
    }
    for name in [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
    ] {
        if let Some(p) = which_bin(name) {
            return Ok(p);
        }
    }
    if let Some(pw_bin) = find_playwright_chromium() {
        return Ok(pw_bin);
    }
    Err(
        "No Chrome or Chromium binary found. Install google-chrome or run `tuner --doctor --fix`."
            .to_string(),
    )
}

fn find_playwright_chromium() -> Option<PathBuf> {
    let home = std::env::var("HOME").ok()?;
    let cache_dir = PathBuf::from(home).join(".cache/ms-playwright");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(cache_dir)
        .ok()?
        .filter_map(|e| e.ok().map(|d| d.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("chromium-"))
        })
        .collect();
    dirs.sort();
    dirs.reverse();
    for dir in dirs {
        for sub in ["chrome-linux64/chrome", "chrome-linux/chrome"] {
            let bin = dir.join(sub);
            if bin.is_file() {
                return Some(bin);
            }
        }
    }
    None
}

/// Returns `true` if a `/proc/<pid>/cmdline` payload belongs to a Chrome/Chromium process
/// targeting `profile_dir` (handling both NUL-separated and space-flattened argv).
pub(crate) fn cmdline_matches_profile(cmdline: &[u8], profile_dir: &Path) -> bool {
    if cmdline.is_empty() {
        return false;
    }
    let text = String::from_utf8_lossy(cmdline);
    let mut tokens = text
        .split(|c: char| c == '\0' || c.is_whitespace())
        .filter(|t| !t.is_empty());
    let Some(exe_tok) = tokens.next() else {
        return false;
    };
    let exe_name = Path::new(exe_tok)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(exe_tok)
        .to_ascii_lowercase();
    if !exe_name.contains("chrom") {
        return false;
    }
    let raw_needle = format!("--user-data-dir={}", profile_dir.display());
    let canon_dir = std::fs::canonicalize(profile_dir).ok();
    tokens.any(|tok| {
        tok == raw_needle
            || canon_dir.as_deref().is_some_and(|c| {
                tok.strip_prefix("--user-data-dir=").is_some_and(|arg_p| {
                    Path::new(arg_p) == c
                        || std::fs::canonicalize(arg_p).ok().as_deref() == Some(c)
                })
            })
    })
}

fn find_live_browser_pid(profile_dir: &Path) -> Option<String> {
    let self_pid = std::process::id().to_string();
    let entries = std::fs::read_dir("/proc").ok()?;
    for entry in entries.flatten() {
        let pid_name = entry.file_name();
        let Some(pid_str) = pid_name.to_str() else {
            continue;
        };
        if pid_str.is_empty()
            || !pid_str.bytes().all(|b| b.is_ascii_digit())
            || pid_str == self_pid
        {
            continue;
        }
        if let Ok(bytes) = std::fs::read(entry.path().join("cmdline"))
            && cmdline_matches_profile(&bytes, profile_dir)
        {
            return Some(pid_str.to_string());
        }
    }
    None
}

/// Removes stale `Singleton*` and `DevToolsActivePort` files if no live Chrome owns `profile_dir`.
pub fn prepare_profile_dir(profile_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(profile_dir)
        .map_err(|e| format!("Failed to create browser profile dir {:?}: {}", profile_dir, e))?;
    set_mode_0700(profile_dir);
    let _ = std::fs::create_dir_all(profile_dir.join(".xdg_cache"));
    if let Some(pid) = find_live_browser_pid(profile_dir) {
        return Err(format!(
            "Browser profile '{}' is already in use by live Chrome PID {pid}.",
            profile_dir.display()
        ));
    }
    for name in [
        "SingletonLock",
        "SingletonCookie",
        "SingletonSocket",
        "DevToolsActivePort",
    ] {
        let _ = std::fs::remove_file(profile_dir.join(name));
    }
    Ok(())
}

/// Returns `true` when Chrome must launch with `--no-sandbox` (root UID, container, or explicit env).
pub fn needs_no_sandbox() -> bool {
    if std::env::var("TUNER_NO_SANDBOX")
        .ok()
        .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    {
        return true;
    }
    if Path::new("/.dockerenv").exists() || Path::new("/run/.containerenv").exists() {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if std::fs::metadata("/proc/self").is_ok_and(|m| m.uid() == 0) {
            return true;
        }
    }
    false
}
