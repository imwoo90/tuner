//! # Virtual Office Unit & Integration Tests (`office/tests.rs`)
//!
//! ## Overview
//! Verifies code-safe `@mention` extraction, Korean honorific stripping, bot CRUD with isolated
//! profile provisioning, parallel `@mention` barrier fan-out/fan-in, bot-only autonomous rooms,
//! `@owner` attention escalation, and the 8-hop infinite-loop safety brake.
//!
//! ## Submodules
//! None (leaf module).
//!
//! ## Search Tags
//! #office-tests, #mention-barrier-tests, #bot-only-room-tests, #hop-brake-tests

use super::bots::{default_secretary_spec, OfficeBotSpec};
use super::mentions::parse_office_mentions;
use super::registry_for;
use crate::bus::bus::MessageBus;
use crate::cli::antigravity::AntigravityCli;
use crate::config::CliConfig;
use crate::cron::manager::CronManager;
use crate::messenger::telegram::TopicNameCache;
use crate::messenger::web::auth::WebAuthStore;
use crate::messenger::web::auth_http::extract_session_cookie;
use crate::messenger::web::events::WebEventHub;
use crate::messenger::web::{build_router_with_ctx, WebAppCtx};
use crate::session::manager::SessionManager;
use axum::body::{to_bytes, Body};
use axum::http::{header, Method, Request, StatusCode};
use axum::Router;
use chrono::Utc;
use std::sync::Arc;
use tokio::sync::RwLock;
use tower::ServiceExt;

fn make_ctx(root: &std::path::Path) -> Arc<WebAppCtx> {
    let profile_home = root.join("profiles").join("default");
    let vault_dir = profile_home.join("vault");
    let working_dir = profile_home.join("workspace");
    std::fs::create_dir_all(&vault_dir).unwrap();
    std::fs::create_dir_all(&working_dir).unwrap();
    let cfg = CliConfig {
        provider: "antigravity".to_string(),
        model: Some("gemini-4-hydrogen".to_string()),
        working_dir: working_dir.clone(),
        ..Default::default()
    };
    let sessions = Arc::new(SessionManager::new(
        profile_home.join("sessions.json"),
        120,
        4,
        false,
        "UTC".to_string(),
        None,
    ));
    let cli = Arc::new(AntigravityCli::new(cfg.clone()));
    let bus = Arc::new(MessageBus::with_lock_pool(sessions.lock_pool.clone()));
    Arc::new(WebAppCtx {
        profile: "default".to_string(),
        tuner_home: root.to_path_buf(),
        vault_dir: vault_dir.clone(),
        working_dir,
        config: Arc::new(cfg),
        sessions,
        cli,
        cron_manager: Arc::new(CronManager::new(profile_home.join("cron_jobs.json"))),
        topic_cache: Arc::new(TopicNameCache::new()),
        bus,
        bot: RwLock::new(None),
        events: Arc::new(WebEventHub::new()),
        auth: Arc::new(WebAuthStore::new(vault_dir)),
    })
}

async fn login_cookie_and_csrf(app: &Router, ctx: &Arc<WebAppCtx>) -> (String, String) {
    let tok = ctx.auth.issue_magic_token().await.unwrap();
    let res = app
        .clone()
        .oneshot(Request::builder().uri(format!("/dashboard/magic/{tok}")).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let set_cookie = res
        .headers()
        .get(header::SET_COOKIE)
        .unwrap()
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    let mut hdrs = axum::http::HeaderMap::new();
    hdrs.insert(header::COOKIE, set_cookie.parse().unwrap());
    assert!(extract_session_cookie(&hdrs).is_some());

    let me_res = app
        .clone()
        .oneshot(Request::builder().uri("/dashboard/api/auth/me").header(header::COOKIE, &set_cookie).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let me_json: serde_json::Value = serde_json::from_slice(&to_bytes(me_res.into_body(), 65536).await.unwrap()).unwrap();
    (set_cookie, me_json["csrf_token"].as_str().unwrap().to_string())
}

async fn hire_bot_for_test(app: &Router, cookie: &str, csrf: &str, id: &str, name: &str, role: &str) {
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/dashboard/api/office/bots")
                .header(header::COOKIE, cookie)
                .header(header::ORIGIN, "http://127.0.0.1:8743")
                .header(header::HOST, "127.0.0.1:8743")
                .header("x-tuner-csrf", csrf)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "id": id, "name": name, "role": role, "avatar": "B", "persona_prompt": role }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);
}

#[test]
fn test_parse_office_mentions_ignores_code_and_emails_and_strips_particles() {
    let mut bots = vec![default_secretary_spec(&CliConfig::default())];
    bots.push(OfficeBotSpec {
        id: "marketing".to_string(),
        name: "Marketing Lead".to_string(),
        role: "Growth".to_string(),
        avatar: "M".to_string(),
        provider: "antigravity".to_string(),
        model: "gemini-4-hydrogen".to_string(),
        effort: None,
        persona_prompt: String::new(),
        aliases: vec!["mkt".to_string()],
        is_secretary: false,
        created_at: Utc::now().to_rfc3339(),
    });
    bots.push(OfficeBotSpec {
        id: "dev".to_string(),
        name: "\u{ac1c}\u{bc1c}\u{d300}\u{c7a5}".to_string(),
        role: "Engineering".to_string(),
        avatar: "D".to_string(),
        provider: "antigravity".to_string(),
        model: "gemini-4-hydrogen".to_string(),
        effort: None,
        persona_prompt: String::new(),
        aliases: Vec::new(),
        is_secretary: false,
        created_at: Utc::now().to_rfc3339(),
    });

    let msg = "Email sales@marketing.com and `@dev` or\n```\n@mkt in fence\n```\nignored; @mkt, @\u{ac1c}\u{bc1c}\u{d300}\u{c7a5}\u{b2d8} and @owner match!";
    let parsed = parse_office_mentions(msg, &bots, None);
    assert_eq!(parsed.bots, vec!["marketing".to_string(), "dev".to_string()]);
    assert!(parsed.mentions_owner);
}

#[tokio::test]
async fn test_office_bot_crud_and_parallel_wave_barrier() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = make_ctx(dir.path());
    let app = build_router_with_ctx(ctx.clone());
    let (cookie, csrf) = login_cookie_and_csrf(&app, &ctx).await;

    let del_def = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/dashboard/api/office/bots/default")
                .header(header::COOKIE, &cookie)
                .header(header::ORIGIN, "http://127.0.0.1:8743")
                .header(header::HOST, "127.0.0.1:8743")
                .header("x-tuner-csrf", &csrf)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(del_def.status(), StatusCode::BAD_REQUEST);

    hire_bot_for_test(&app, &cookie, &csrf, "marketing", "Marketing Lead", "B2B Sales").await;
    hire_bot_for_test(&app, &cookie, &csrf, "dev", "Dev Lead", "Firmware & PCB").await;
    assert!(dir.path().join("profiles/marketing/workspace/.agents/rules/office_role.md").is_file());
    assert!(dir.path().join("profiles/dev/workspace/.agents/rules/office_role.md").is_file());

    let ipc_tok = registry_for(&ctx).ipc_token.clone();
    let disc_res = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/dashboard/api/office/discuss")
                .header("x-tuner-office-token", &ipc_tok)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "from_bot": "default",
                        "with_bots": ["marketing", "dev"],
                        "title": "Margin & Lead-Time Sync",
                        "message": "@marketing @dev check margin and PCB schedule TRIGGER_PING_BACK_TO:default",
                        "wait": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(disc_res.status(), StatusCode::OK);
    let disc_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(disc_res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    assert_eq!(disc_json["settled"], true);
    let msgs = disc_json["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 4, "Expected 4 messages in wave barrier flow, got: {msgs:?}");
    assert_eq!(msgs[3]["bot_id"], "default");
    assert!(msgs[3]["mentioned_bots"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn test_office_hop_brake_halts_infinite_bot_loop_and_flags_owner() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = make_ctx(dir.path());
    let app = build_router_with_ctx(ctx.clone());
    let (cookie, csrf) = login_cookie_and_csrf(&app, &ctx).await;
    hire_bot_for_test(&app, &cookie, &csrf, "marketing", "Marketing Lead", "B2B Sales").await;
    hire_bot_for_test(&app, &cookie, &csrf, "dev", "Dev Lead", "Firmware & PCB").await;

    let ipc_tok = registry_for(&ctx).ipc_token.clone();
    let loop_res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/dashboard/api/office/discuss")
                .header("x-tuner-office-token", &ipc_tok)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "from_bot": "marketing",
                        "with_bots": ["dev"],
                        "title": "Deadlock Debate",
                        "message": "@dev TRIGGER_INFINITE_LOOP_WITH:marketing",
                        "wait": true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(loop_res.status(), StatusCode::OK);
    let loop_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(loop_res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    assert_eq!(loop_json["settled"], true);
    let loop_sk = loop_json["session_key"].as_str().unwrap();
    assert!(loop_json["messages"].as_array().unwrap().last().unwrap()["text"].as_str().unwrap().contains("8-round safety limit"));

    let st_res = app
        .oneshot(
            Request::builder()
                .uri("/dashboard/api/office/state")
                .header("x-tuner-office-token", &ipc_tok)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let st_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(st_res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    assert_eq!(st_json["rooms"][loop_sk]["needs_owner_attention"], true);
    assert_eq!(st_json["rooms"][loop_sk]["bot_only"], true);
}
