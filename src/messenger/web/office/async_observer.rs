//! # Virtual Office Specialist Async Turn Observer (`office/async_observer.rs`)
//!
//! ## Overview
//! Watches isolated `antigravity` session transcripts (`transcript_full.jsonl`) for Virtual Office
//! Parts so background `run_command` tasks, `invoke_subagent` completions, and `schedule` wakeups
//! keep the Part worker seated on the Office floor, stream `OfficeBotDelta` previews, and commit
//! reactive final replies into the room ledger (`office_rooms/<sk>.jsonl`).
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-async-observer, #background-task-wakeup, #part-reactive-turn

use super::bots::{BotWorkerRuntime, OfficeBotSpec};
use super::coordinator::emit_office_updated;
use super::runner_exec::emit_bot_delta;
use super::runner_wave::commit_reactive_bot_turn;
use super::{registry_for, WebAppCtx};
use crate::cli::antigravity::completion::is_completion_entry;
use crate::cli::antigravity::events::agy_state_root;
use crate::cli::antigravity::log_parser::AntigravityLogParser;
use crate::cli::antigravity::polling::create_brain_dir_watcher;
use crate::session::key::SessionKey;
use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const BG_TASK_MARKER: &str = "Tool is running as a background task with task id:";
const MAX_BG_HOLD_SECS: u64 = 180;

static WATCHED_OFFICE_SESSIONS: LazyLock<Mutex<HashSet<String>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

fn resolve_bot_transcript_path(rt: &BotWorkerRuntime, sid: &str) -> (PathBuf, PathBuf) {
    let br = agy_state_root(Some(&rt.cli.build_env())).join("brain").join(sid);
    let tp = br.join(".system_generated/logs/transcript_full.jsonl");
    (br, tp)
}

fn line_starts_daemon_cmd(val: &serde_json::Value) -> bool {
    val.get("tool_calls")
        .and_then(|v| v.as_array())
        .is_some_and(|arr| {
            arr.iter().any(|tc| {
                tc.get("args")
                    .and_then(|a| a.get("IsDaemon"))
                    .and_then(|d| d.as_bool())
                    == Some(true)
            })
        })
}

fn extract_bg_task_id(content: &str) -> Option<String> {
    let idx = content.find(BG_TASK_MARKER)?;
    let rest = content[idx + BG_TASK_MARKER.len()..].trim_start();
    let tid = rest.lines().next()?.trim();
    (!tid.is_empty()).then(|| tid.to_string())
}

fn read_recent_transcript_tail(tp: &Path) -> Option<String> {
    let meta = std::fs::metadata(tp).ok()?;
    if meta.len() == 0 {
        return None;
    }
    let mtime = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    if now.saturating_sub(mtime) > MAX_BG_HOLD_SECS {
        return None;
    }
    let seek_pos = meta.len().saturating_sub(128 * 1024);
    let mut f = std::fs::File::open(tp).ok()?;
    f.seek(SeekFrom::Start(seek_pos)).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    let slice = if seek_pos > 0 {
        let nl = buf.iter().position(|&b| b == b'\n')?;
        &buf[nl + 1..]
    } else {
        &buf[..]
    };
    Some(String::from_utf8_lossy(slice).into_owned())
}

/// Returns `true` if `tp` was modified within `MAX_BG_HOLD_SECS` and has an unsettled background task or system wakeup.
pub fn has_pending_bg_task(tp: &Path) -> bool {
    let Some(tail) = read_recent_transcript_tail(tp) else {
        return false;
    };
    let mut open_tasks: HashSet<String> = HashSet::new();
    let mut awaiting_sys_reply = false;
    let mut prev_was_daemon = false;
    for line in tail.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Ok(val) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let etype = val.get("type").and_then(|s| s.as_str());
        let source = val.get("source").and_then(|s| s.as_str());
        let content = val.get("content").and_then(|s| s.as_str()).unwrap_or("");
        if line_starts_daemon_cmd(&val) {
            prev_was_daemon = true;
        } else if etype == Some("GENERIC") {
            if !prev_was_daemon
                && let Some(tid) = extract_bg_task_id(content)
            {
                open_tasks.insert(tid);
            }
            prev_was_daemon = false;
        } else if etype == Some("SYSTEM_MESSAGE") {
            open_tasks.retain(|tid| !content.contains(tid.as_str()));
            awaiting_sys_reply = true;
        } else if etype == Some("USER_INPUT") || (source == Some("MODEL") && is_completion_entry(line)) {
            awaiting_sys_reply = false;
        }
    }
    !open_tasks.is_empty() || awaiting_sys_reply
}

/// Sets or clears an asynchronous background-task seat on `bot_id`'s desk for `sk`.
pub async fn set_async_desk_seat(
    ctx: &Arc<WebAppCtx>,
    sk: &str,
    bot_id: &str,
    preview: Option<&str>,
) {
    let reg = registry_for(ctx);
    let mut changed = false;
    {
        let mut live = reg.live.lock().await;
        if let Some(txt) = preview {
            let entry = live.desk_runs.entry(bot_id.to_string()).or_default();
            if entry.get(sk).map(String::as_str) != Some(txt) {
                entry.insert(sk.to_string(), txt.to_string());
                changed = true;
            }
        } else if let Some(runs) = live.desk_runs.get_mut(bot_id)
            && runs.remove(sk).is_some()
        {
            if runs.is_empty() {
                live.desk_runs.remove(bot_id);
            }
            changed = true;
        }
    }
    if changed {
        reg.settle_notify.notify_waiters();
        emit_office_updated(ctx).await;
    }
}

/// Checks whether `rt`'s `antigravity` session `sid` currently has an in-flight background task.
pub fn has_pending_bg_task_for_bot(rt: &BotWorkerRuntime, sid: &str) -> bool {
    if sid.is_empty() || sid.starts_with("mock-") || cfg!(test) {
        return false;
    }
    let (_, tp) = resolve_bot_transcript_path(rt, sid);
    has_pending_bg_task(&tp)
}

/// Spawns a deduplicated background transcript observer when `prov == "antigravity"`.
pub fn spawn_office_bot_async_observer(
    prov: &str,
    ctx: Arc<WebAppCtx>,
    key: SessionKey,
    spec: OfficeBotSpec,
    rt: Arc<BotWorkerRuntime>,
    sid: String,
) {
    if prov != "antigravity" || sid.is_empty() || sid.starts_with("mock-") || cfg!(test) {
        return;
    }
    let watch_key = format!("{}:{}:{sid}", key.storage_key(), spec.id);
    if !WATCHED_OFFICE_SESSIONS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(watch_key.clone())
    {
        return;
    }
    tokio::spawn(async move {
        run_office_observer_loop(ctx, key, spec, rt, sid).await;
        WATCHED_OFFICE_SESSIONS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&watch_key);
    });
}

async fn process_reactive_delta(
    ctx: &Arc<WebAppCtx>,
    key: &SessionKey,
    spec: &OfficeBotSpec,
    rt: &BotWorkerRuntime,
    sid: &str,
    tp: &Path,
    (last_size, parser): (&mut u64, &mut AntigravityLogParser),
) {
    let Ok(meta) = std::fs::metadata(tp) else { return };
    if meta.len() <= *last_size {
        return;
    }
    let sk = key.storage_key();
    let delta = parser.parse_log_delta_structured(tp, Some(*last_size));
    *last_size = delta.new_size;
    *parser = AntigravityLogParser::new();
    if !delta.has_activity {
        return;
    }
    crate::upgrade::record_user_activity();
    if let Some(txt) = delta.final_content {
        rt.cli.sessions.set_async_running(sid, false).await;
        let still_bg = has_pending_bg_task(tp);
        if !still_bg {
            set_async_desk_seat(ctx, &sk, &spec.id, None).await;
        }
        commit_reactive_bot_turn(ctx.clone(), key.clone(), spec.clone(), rt, sid, txt, still_bg).await;
    } else {
        rt.cli.sessions.set_async_running(sid, true).await;
        set_async_desk_seat(ctx, &sk, &spec.id, Some("⚡ Processing background result...")).await;
        if let Some(d) = delta.formatted {
            emit_bot_delta(ctx, &sk, spec, d).await;
        }
    }
}

async fn sync_fg_running_cursor(
    rt: &BotWorkerRuntime,
    sid: &str,
    tp: &Path,
    was_fg: &mut bool,
    idle_since: &mut Instant,
    last_size: &mut u64,
    parser: &mut AntigravityLogParser,
) -> bool {
    if rt.cli.sessions.is_running(sid).await {
        *was_fg = true;
        *idle_since = Instant::now();
        *last_size = std::fs::metadata(tp).map(|m| m.len()).unwrap_or(*last_size);
        *parser = AntigravityLogParser::new();
        return true;
    }
    if *was_fg {
        *was_fg = false;
        *idle_since = Instant::now();
        *last_size = std::fs::metadata(tp).map(|m| m.len()).unwrap_or(*last_size);
        *parser = AntigravityLogParser::new();
        return true;
    }
    false
}

async fn run_office_observer_loop(
    ctx: Arc<WebAppCtx>,
    key: SessionKey,
    spec: OfficeBotSpec,
    rt: Arc<BotWorkerRuntime>,
    sid: String,
) {
    let sk = key.storage_key();
    let (brain_dir, tp) = resolve_bot_transcript_path(&rt, &sid);
    let mut last_size = std::fs::metadata(&tp).map(|m| m.len()).unwrap_or(0);
    let mut parser = AntigravityLogParser::new();
    let (fs_tx, mut fs_rx) = tokio::sync::mpsc::unbounded_channel();
    let watcher = create_brain_dir_watcher(&brain_dir, fs_tx);
    let (mut fs_closed, mut tick) = (watcher.is_none(), tokio::time::interval(Duration::from_millis(450)));
    let (mut was_fg, mut idle_since) = (false, Instant::now());

    loop {
        tokio::select! {
            _ = rt.cli.sessions.interrupt_notify.notified() => {}
            _ = rt.cli.pty_sync.observer_notify.notified() => {}
            _ = tick.tick() => {}
            r = fs_rx.recv(), if !fs_closed => if r.is_none() { fs_closed = true; },
        }
        if !rt.cli.sessions.is_active(&sid).await && (!tp.exists() || idle_since.elapsed() > Duration::from_secs(600)) {
            break;
        }
        if sync_fg_running_cursor(&rt, &sid, &tp, &mut was_fg, &mut idle_since, &mut last_size, &mut parser).await {
            continue;
        }
        let prev = last_size;
        process_reactive_delta(&ctx, &key, &spec, &rt, &sid, &tp, (&mut last_size, &mut parser)).await;
        if last_size > prev {
            idle_since = Instant::now();
        } else if !has_pending_bg_task(&tp) {
            set_async_desk_seat(&ctx, &sk, &spec.id, None).await;
        }
    }
    rt.cli.sessions.set_async_running(&sid, false).await;
    set_async_desk_seat(&ctx, &sk, &spec.id, None).await;
    drop(watcher);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::has_pending_bg_task;

    #[test]
    fn test_has_pending_bg_task_lifecycle() {
        let dir = tempfile::tempdir().unwrap();
        let tp = dir.path().join("transcript_full.jsonl");
        let l1 = r#"{"source":"MODEL","type":"GENERIC","status":"RUNNING","content":"Created At: 2026-11-29T13:00:00Z\nTool is running as a background task with task id: conv-1/task-99\n"}"#;
        let l2 = r#"{"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","content":"Waiting for task."}"#;
        std::fs::write(&tp, format!("{l1}\n{l2}\n")).unwrap();
        assert!(has_pending_bg_task(&tp));

        let l3 = r#"{"source":"SYSTEM","type":"SYSTEM_MESSAGE","status":"DONE","content":"Task id \"conv-1/task-99\" finished with result: OK"}"#;
        std::fs::write(&tp, format!("{l1}\n{l2}\n{l3}\n")).unwrap();
        assert!(has_pending_bg_task(&tp));

        let l4 = r#"{"source":"MODEL","type":"PLANNER_RESPONSE","status":"DONE","content":"Final synthesized answer."}"#;
        std::fs::write(&tp, format!("{l1}\n{l2}\n{l3}\n{l4}\n")).unwrap();
        assert!(!has_pending_bg_task(&tp));
    }
}
