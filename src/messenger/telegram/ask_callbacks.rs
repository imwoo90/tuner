//! # Interactive Prompt Question Callback Router
//!
//! ## Overview
//! Routes button click interactions resulting from agent `ask_question` dialogs. Maps choice
//! coordinates back to active execution flows.
//!
//! ## Search Tags
//! #ask-callbacks, #interactive-dialogs, #button-mapping

use teloxide::prelude::*;
use crate::config::CliConfig;
use crate::cli::antigravity::{
    ask_fallback::resolve_agy_ask_resume_prompt, session::AskState, AntigravityCli,
};
use crate::session::{data::SessionData, manager::SessionManager};
use super::multi_select::get_multiselect_keystrokes_and_options;
use super::ask_process::{process_answer, process_submit, advance_ask_index_or_finish, send_agy_ask_key};
use super::ask_helpers::build_ask_keyboard_helper;

pub(crate) fn spawn_cli_stream_in_background(
    bot: &Bot,
    msg: &Message,
    ask_resume: (String, Option<AskState>),
    cli: AntigravityCli,
    sess_ctx: (std::sync::Arc<SessionManager>, SessionData),
    config: CliConfig,
    turn_guard: crate::cli::antigravity::pty_sync::TopicTurnGuard,
) {
    let (b, m) = (bot.clone(), msg.clone());
    let (sessions, sess) = sess_ctx;
    let (session_id, fallback_ask) = ask_resume;
    tokio::spawn(async move {
        let _turn_guard = turn_guard;
        let topic_id = sess.topic_id.or_else(|| super::get_topic_id(&m));
        let lock = sessions.lock_pool.get((m.chat.id.0, topic_id));
        let _topic_guard = lock.lock().await;
        let turn_prov = SessionData::effective_provider(&sess.provider, &config.provider);
        let active = match sessions.get_active(&sess.session_key()).await {
            Ok(Some(latest)) => {
                let latest_prov = SessionData::effective_provider(&latest.provider, &config.provider);
                if latest_prov != turn_prov || latest.get_session_id(turn_prov) != session_id {
                    return;
                }
                latest
            }
            _ => sess,
        };
        let resume_prompt = resolve_agy_ask_resume_prompt(&cli.sessions, turn_prov, &session_id, fallback_ask.as_ref()).await;
        let _ = super::run_cli_stream(&b, &m, &resume_prompt, &session_id, &cli, (&sessions, active), &config).await;
    });
}

pub(crate) async fn validate_active_ask_callback(
    bot: &Bot,
    msg: &Message,
    sid: &str,
    cli: &AntigravityCli,
    sessions: &SessionManager,
    config: &CliConfig,
) -> bool {
    let topic_id = super::get_topic_id(msg);
    let key = crate::session::key::SessionKey::telegram(msg.chat.id.0, topic_id);
    let valid = if let Ok(Some(sess)) = sessions.get_active(&key).await {
        let prov = SessionData::effective_provider(&sess.provider, &config.provider);
        sess.get_session_id(prov) == sid
            && cli.sessions.is_ask_active(sid).await
            && cli.is_ask_backing_alive(prov, msg.chat.id.0, topic_id, sid).await
    } else {
        false
    };
    if !valid {
        cli.sessions.set_ask_active(sid, false).await;
        let _ = bot.edit_message_reply_markup(msg.chat.id, msg.id).await;
    }
    valid
}

pub(crate) async fn submit_peer_ask_answers_if_needed(
    chat_id: i64,
    sess: &SessionData,
    config: &CliConfig,
    answers: &[String],
) {
    match SessionData::effective_provider(&sess.provider, &config.provider) {
        "claude" => crate::cli::claude::submit_ask_answers(chat_id, sess.topic_id, answers).await,
        "codex" => crate::cli::codex::submit_ask_answers(chat_id, sess.topic_id, answers).await,
        _ => {}
    }
}

pub(crate) async fn handle_ask_answer_callback(
    bot: &teloxide::Bot,
    msg: &Message,
    data: &str,
    cli: &AntigravityCli,
    sessions: &std::sync::Arc<SessionManager>,
    config: &CliConfig,
) {
    let Some(sid) = data.split(':').nth(1) else { return; };
    let Some(idx) = data.split(':').nth(2).and_then(|i| i.parse::<usize>().ok()) else { return; };

    let key = crate::session::key::SessionKey::telegram(msg.chat.id.0, crate::telegram::get_topic_id(msg));
    let dm = config.model.as_deref().unwrap_or("");
    if let Ok((sess, _)) = sessions.get_or_init_session(&key, &config.provider, dm).await {
        let _ = process_answer(bot, msg, sid, (idx, data), cli, (sessions, sess), config).await;
    }
}

pub(crate) async fn handle_ask_submit_callback(
    bot: &teloxide::Bot,
    msg: &Message,
    data: &str,
    cli: &AntigravityCli,
    sessions: &std::sync::Arc<SessionManager>,
    config: &CliConfig,
) {
    let Some(sid) = data.split(':').nth(1) else { return; };
    let mut bitmap_str = data.split(':').nth(2).unwrap_or("").to_string();
    let mut prev_ans = String::new();
    let mut full_options = Vec::new();
    if let Some(state) = cli.sessions.get_ask_state(sid).await {
        if bitmap_str.is_empty() {
            bitmap_str = state.current_bitmap.clone();
        }
        if let Some(ans) = state.answers.get(state.current_index) {
            prev_ans = ans.clone();
        }
        if let Some(q) = state.questions.get(state.current_index) {
            full_options = q.options.clone();
        }
    }
    if bitmap_str.is_empty() {
        return;
    }
    let mut ks = "\r".to_string();
    let mut opts = Vec::new();
    if let Some(rm) = msg.reply_markup() {
        let options_to_use = if full_options.is_empty() {
            super::multi_select::extract_options_from_markup(rm)
        } else {
            full_options
        };
        let (k, o) = get_multiselect_keystrokes_and_options(rm, &bitmap_str, &prev_ans, &options_to_use);
        ks = k;
        opts = o;
    }
    let key = crate::session::key::SessionKey::telegram(msg.chat.id.0, crate::telegram::get_topic_id(msg));
    let dm = config.model.as_deref().unwrap_or("");
    if let Ok((sess, _)) = sessions.get_or_init_session(&key, &config.provider, dm).await {
        let _ = process_submit(bot, msg, sid, (&ks, &opts), cli, (sessions, sess), config).await;
    }
}

pub(crate) async fn handle_ask_prev_callback(
    bot: &teloxide::Bot,
    msg: &Message,
    data: &str,
    cli: &AntigravityCli,
    _c: &CliConfig,
) {
    let Some(sid) = data.split(':').nth(1) else { return; };
    if let Some(mut state) = cli.sessions.get_ask_state(sid).await
        && state.current_index > 0 {
            let topic_id = super::get_topic_id(msg);
            super::history::log_telegram_message(
                &_c.working_dir,
                sid,
                (topic_id, None),
                "user",
                Some(msg.id.0),
                "Clicked [Prev] Button",
                (true, None),
            );
            let key = "\x1B[D";
            state.current_index -= 1;
            let prev_q = state.questions[state.current_index].clone();
            let bitmap = super::multi_select::get_bitmap_for_question(&prev_q, &state.answers, state.current_index);
            state.current_bitmap = bitmap.clone();
            state.waiting_for_write_in = false;
            let fallback = state.agy_fallback;
            let show_prev = state.current_index > 0;
            cli.sessions.set_ask_state(sid, state).await;
            crate::messenger::web::events_bridge::tg_ask_by_sid(msg.chat.id.0, sid, false, "").await;
            if !fallback {
                let _ = cli.sessions.write_to_session(sid, key).await;
            }
            let markup = build_ask_keyboard_helper(sid, &prev_q, &bitmap, show_prev);
            let html = super::formatting::markdown_to_telegram_html(&prev_q.question);
            let _ = bot.edit_message_text(msg.chat.id, msg.id, html)
                .parse_mode(teloxide::types::ParseMode::Html)
                .reply_markup(markup)
                .await;
        }
}

pub(crate) async fn process_skip(
    bot: &Bot,
    msg: &Message,
    sid: &str,
    cli: &AntigravityCli,
    sessions: &std::sync::Arc<SessionManager>,
    sess: SessionData,
    config: &CliConfig,
) -> Result<(), teloxide::RequestError> {
    if let Some(mut state) = cli.sessions.get_ask_state(sid).await {
        super::history::log_telegram_message(
            &config.working_dir,
            sid,
            (sess.topic_id, sess.topic_name.as_deref()),
            "user",
            Some(msg.id.0),
            "Clicked [Skip] Button",
            (true, None),
        );

        let is_agy = send_agy_ask_key(cli, &sess, config, sid, &mut state, true, "\x1B").await;

        if state.current_index < state.answers.len() {
            state.answers[state.current_index] = "User Skipped".to_string();
        }

        let turn_guard = cli.begin_topic_turn(msg.chat.id.0, sess.topic_id.or_else(|| super::get_topic_id(msg)));
        if !advance_ask_index_or_finish(bot, msg.chat.id, msg.id, sid, cli, &mut state).await? {
            submit_peer_ask_answers_if_needed(msg.chat.id.0, &sess, config, &state.answers).await;
            let fallback_ask = (is_agy && state.agy_fallback).then_some(state);
            let txt = format!("{}\n\n(Selected: **User Skipped**)", msg.text().unwrap_or(""));
            let html = super::formatting::markdown_to_telegram_html(&txt);
            let _ = bot.edit_message_text(msg.chat.id, msg.id, html)
                .parse_mode(teloxide::types::ParseMode::Html)
                .await;
            spawn_cli_stream_in_background(
                bot, msg, (sid.to_string(), fallback_ask), cli.clone(), (sessions.clone(), sess), config.clone(), turn_guard,
            );
        }
    }
    Ok(())
}

pub(crate) async fn handle_ask_skip_callback(
    bot: &teloxide::Bot,
    msg: &Message,
    data: &str,
    cli: &AntigravityCli,
    sessions: &std::sync::Arc<SessionManager>,
    config: &CliConfig,
) {
    let Some(sid) = data.split(':').nth(1) else { return; };
    let key = crate::session::key::SessionKey::telegram(msg.chat.id.0, crate::telegram::get_topic_id(msg));
    let dm = config.model.as_deref().unwrap_or("");
    if let Ok((sess, _)) = sessions.get_or_init_session(&key, &config.provider, dm).await {
        let _ = process_skip(bot, msg, sid, cli, sessions, sess, config).await;
    }
}
