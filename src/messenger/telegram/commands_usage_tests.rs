//! # Unit Tests for Model Quota and Whitelist Command Protection
//!
//! Tests quota parsing from ANSI terminal output, progress bar generation, HTML rendering,
//! and slash command whitelist escaping to protect against Antigravity modal traps.
#![allow(clippy::field_reassign_with_default)]

#[cfg(test)]
mod tests {
    use crate::messenger::telegram::commands_usage::{
        format_progress_bar, is_quota_modal_ready, parse_quota_report, render_quota_message,
        ModelQuotaGroup, QuotaLimit, QuotaReport,
    };
    use crate::messenger::telegram::commands_registry::{
        escape_non_workflow_slash, get_bot_commands, is_lock_free_command, is_workflow_slash_command,
    };

    #[test]
    fn test_format_progress_bar() {
        assert_eq!(format_progress_bar(0.0), "[░░░░░░░░░░]");
        assert_eq!(format_progress_bar(50.0), "[█████░░░░░]");
        assert_eq!(format_progress_bar(100.0), "[██████████]");
        assert_eq!(format_progress_bar(10.0), "[█░░░░░░░░░]");
    }

    const SAMPLE_AGY_USAGE: &str = r#"
Models & Quota

Account: user@example.com

GEMINI MODELS (Flash, Pro)
Weekly Limit Remaining: 95.0%
[██████████████████░░]
Resets in 3 days, 14 hours

Five Hour Limit Remaining: 100.0%
[████████████████████]
Resets in 4 hours, 50 minutes

CLAUDE AND GPT MODELS (Opus, Sonnet, GPT)
Weekly Limit Remaining: 80.0%
[████████████████░░░░]
Resets in 5 days, 2 hours

Five Hour Limit Remaining: 75.5%
[███████████████░░░░░]
Resets in 1 hour, 10 minutes

Press Esc or q to exit
"#;

    #[test]
    fn test_parse_quota_report_full() {
        let report = parse_quota_report(SAMPLE_AGY_USAGE);
        assert_eq!(report.account.as_deref(), Some("user@example.com"));

        let gemini = report.gemini.expect("Gemini models quota expected");
        let g_weekly = gemini.weekly.expect("Gemini weekly quota expected");
        assert_eq!(g_weekly.pct, 95.0);
        assert_eq!(g_weekly.detail, "Resets in 3 days, 14 hours");

        let g_five = gemini.five_hour.expect("Gemini five hour quota expected");
        assert_eq!(g_five.pct, 100.0);
        assert_eq!(g_five.detail, "Resets in 4 hours, 50 minutes");

        let claude = report.claude.expect("Claude models quota expected");
        let c_weekly = claude.weekly.expect("Claude weekly quota expected");
        assert_eq!(c_weekly.pct, 80.0);
        assert_eq!(c_weekly.detail, "Resets in 5 days, 2 hours");

        let c_five = claude.five_hour.expect("Claude five hour quota expected");
        assert_eq!(c_five.pct, 75.5);
        assert_eq!(c_five.detail, "Resets in 1 hour, 10 minutes");
    }

    #[test]
    fn test_parse_quota_report_disabled_five_hour_agy_1_4() {
        let sample = "Models & Quota\nAccount: u@e.com\nCLAUDE AND GPT MODELS\nWeekly Limit Remaining\n░░░░ 0.00%\nResets in 6d\n\nFive Hour Limit Remaining\nDisabled: Weekly limit hit.\n↑/↓ Scroll · esc Close\n";
        let report = parse_quota_report(sample);
        let claude = report.claude.unwrap();
        assert_eq!(claude.weekly.unwrap().pct, 0.0);
        let c_five = claude.five_hour.unwrap();
        assert_eq!(c_five.pct, 0.0);
        assert!(c_five.detail.starts_with("Disabled:"));
    }

    #[test]
    fn test_is_quota_modal_ready_ignores_loading_spinner_with_footer() {
        let loading_frame = "└ Models & Quota\n\n  Account: user@example.com\n\n  ⠷  Loading quota summary...\n\n  ↑/↓ Scroll · pgup/pgdown Page · esc Close\n";
        assert!(!is_quota_modal_ready(loading_frame));

        let ready_frame_refreshes = "└ Models & Quota\nGEMINI MODELS\nWeekly Limit Remaining\n47.88%\nRefreshes in 85h 0m\nFive Hour Limit Remaining\n91.37%\nRefreshes in 4h 23m\nCLAUDE AND GPT MODELS\nWeekly Limit Remaining\n0.00%\nRefreshes in 15h 16m\nFive Hour Limit Remaining\nRefreshes in 2h 10m\n↑/↓ Scroll · esc Close\n";
        assert!(is_quota_modal_ready(ready_frame_refreshes));
        assert!(is_quota_modal_ready(SAMPLE_AGY_USAGE));

        let ready_167_available = "└ Models & Quota\nAccount: u@e.com\nGEMINI MODELS\nWeekly Limit Remaining\n[███░░] 69.03%\nRefreshes in 1d 1h\nFive Hour Limit Remaining\n[█████] 98.35%\nRefreshes in 1h 13m\nCLAUDE AND GPT MODELS\nWeekly Limit Remaining\n[█████] 100.00%\nQuota available\nFive Hour Limit Remaining\n[█████] 100.00%\nQuota available\n";
        assert!(is_quota_modal_ready(ready_167_available));
    }

    #[test]
    fn test_parse_quota_report_ignores_earlier_gemini_mentions_and_stale_frames() {
        let multi_frame = concat!(
            "Using GEMINI_API_KEY in workspace...\n",
            "GEMINI MODELS\n  Loading...\n",
            "└ Models & Quota\n  Account: wimzzang@gmail.com\n\n",
            "GEMINI MODELS\r\n  Models within this group: Gemini Neon, Gemini Carbon\r\n\n",
            "  Weekly Limit Remaining\n[██████████░░░░░] 68.96%\nRefreshes in 1d 1h 36m\r\n\n",
            "  Five Hour Limit Remaining\n[██████████████░] 98.04%\nRefreshes in 1h 11m\r\n\n\n",
            "CLAUDE AND GPT MODELS\r\n  Models within this group: Claude Opus 5.5\r\n\n",
            "  Weekly Limit Remaining\n[███████████████] 100.00%\nQuota available\r\n\n",
            "  Five Hour Limit Remaining\n[███████████████] 100.00%\nQuota available\r\n"
        );
        let report = parse_quota_report(multi_frame);
        assert_eq!(report.account.as_deref(), Some("wimzzang@gmail.com"));
        let gemini = report.gemini.expect("Gemini group must not be dropped by earlier GEMINI matches");
        assert!((gemini.weekly.unwrap().pct - 68.96).abs() < 0.01);
        assert!((gemini.five_hour.unwrap().pct - 98.04).abs() < 0.01);
        let claude = report.claude.expect("Claude group expected");
        assert_eq!(claude.weekly.unwrap().detail, "Quota available");
        assert_eq!(claude.five_hour.unwrap().pct, 100.0);
    }

    #[test]
    fn test_parse_agy_usage_cli_json_v167_schema() {
        use crate::messenger::telegram::commands_usage_agy_cli::parse_agy_usage_cli_json;
        let raw = r#"{"conversation_id":"","status":"SUCCESS","command":{"name":"usage","data":{"groups":[{"name":"Gemini Models","buckets":[{"id":"gemini-weekly","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":0.6897767,"reset_time":"2099-01-02T23:25:08Z"},{"id":"gemini-5h","name":"Five Hour Limit Remaining","window":"5h","remaining_fraction":0.98133045,"reset_time":"2099-01-01T23:00:11Z"}]},{"name":"Claude and GPT models","buckets":[{"id":"3p-weekly","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":1},{"id":"3p-5h","name":"Five Hour Limit Remaining","window":"5h","remaining_fraction":1}]}]}}}"#;
        let rep = parse_agy_usage_cli_json(raw, Some("wimzzang@gmail.com")).unwrap();
        assert_eq!(rep.account.as_deref(), Some("wimzzang@gmail.com"));
        let g = rep.gemini.unwrap();
        assert!((g.weekly.as_ref().unwrap().pct - 68.97767).abs() < 0.01);
        assert!(g.weekly.unwrap().detail.starts_with("Refreshes in"));
        assert!((g.five_hour.unwrap().pct - 98.133045).abs() < 0.01);
        let c = rep.claude.unwrap();
        assert_eq!(c.weekly.as_ref().unwrap().pct, 100.0);
        assert_eq!(c.weekly.unwrap().detail, "Quota available");
        assert_eq!(c.five_hour.unwrap().pct, 100.0);
    }

    #[tokio::test]
    async fn test_query_antigravity_quota_cli_reads_unified_token_email() {
        use crate::messenger::telegram::commands_usage_agy_cli::{
            query_antigravity_quota_cli, resolve_agy_oauth_token_path,
        };
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let agy_dir = dir.path().join(".gemini/antigravity-cli");
        std::fs::create_dir_all(&agy_dir).unwrap();
        std::fs::write(
            agy_dir.join("antigravity-oauth-token"),
            r#"{"token":{"access_token":"old"}}"#,
        )
        .unwrap();
        std::fs::write(
            agy_dir.join("antigravity-oauth-token-unified"),
            r#"{"id_token_email":"unified@example.com","token":{"access_token":"new"}}"#,
        )
        .unwrap();
        assert!(resolve_agy_oauth_token_path(dir.path()).ends_with("antigravity-oauth-token-unified"));

        let fake_agy = dir.path().join("fake-agy.sh");
        std::fs::write(
            &fake_agy,
            "#!/bin/sh\nprintf '%s\\n' '{\"status\":\"SUCCESS\",\"command\":{\"name\":\"usage\",\"data\":{\"groups\":[{\"name\":\"Gemini Models\",\"buckets\":[{\"id\":\"gemini-weekly\",\"window\":\"weekly\",\"remaining_fraction\":0.72,\"reset_time\":\"2099-01-02T00:00:00Z\"},{\"id\":\"gemini-5h\",\"window\":\"5h\",\"remaining_fraction\":0.95,\"reset_time\":\"2099-01-01T00:00:00Z\"}]},{\"name\":\"Claude and GPT models\",\"buckets\":[{\"id\":\"3p-weekly\",\"window\":\"weekly\",\"remaining_fraction\":1},{\"id\":\"3p-5h\",\"window\":\"5h\",\"remaining_fraction\":1}]}]}}}'\n",
        )
        .unwrap();
        std::fs::set_permissions(&fake_agy, std::fs::Permissions::from_mode(0o755)).unwrap();

        let mut env = std::collections::HashMap::new();
        env.insert("HOME".to_string(), dir.path().to_string_lossy().to_string());
        let rep = query_antigravity_quota_cli(&fake_agy.to_string_lossy(), &env)
            .await
            .unwrap();
        assert_eq!(rep.account.as_deref(), Some("unified@example.com"));
        assert!((rep.gemini.unwrap().weekly.unwrap().pct - 72.0).abs() < 0.01);
        assert_eq!(rep.claude.unwrap().five_hour.unwrap().pct, 100.0);
    }

    #[tokio::test]
    #[ignore]
    async fn test_query_antigravity_quota_cli_real_e2e() {
        use crate::messenger::telegram::commands_usage_agy_cli::query_antigravity_quota_cli;
        let env: std::collections::HashMap<String, String> = std::env::vars().collect();
        let report = query_antigravity_quota_cli("agy", &env)
            .await
            .expect("agy usage --json should succeed");
        assert!(report.account.is_some(), "Account email should be resolved from unified token");
        let gemini = report.gemini.as_ref().expect("Gemini models group expected");
        assert!(gemini.weekly.is_some() && gemini.five_hour.is_some());
        let claude = report.claude.as_ref().expect("Claude models group expected");
        assert!(claude.weekly.is_some() && claude.five_hour.is_some());
        let rendered = render_quota_message(&report);
        println!("CLI E2E Rendered:\n{}", rendered);
        assert!(rendered.contains("GEMINI MODELS (Flash, Pro)"));
        assert!(rendered.contains("CLAUDE AND GPT MODELS (Opus, Sonnet, GPT)"));
    }

    #[test]
    fn test_parse_quota_report_with_ansi_escapes() {
        let raw_with_ansi = "\x1b[1mAccount:\x1b[0m user@google.com\n\x1b[32mGEMINI MODELS\x1b[0m\nWeekly Limit Remaining: 88.5%\n[█████████████████░░░]\nResets tomorrow\n".to_string();
        let report = parse_quota_report(&raw_with_ansi);
        assert_eq!(report.account.as_deref(), Some("user@google.com"));
        let gemini = report.gemini.expect("Gemini expected");
        let w = gemini.weekly.expect("Weekly expected");
        assert_eq!(w.pct, 88.5);
        assert_eq!(w.detail, "Resets tomorrow");
    }

    #[test]
    fn test_render_quota_message_formatting() {
        let report = QuotaReport {
            account: Some("tester@dev.com".into()),
            gemini: Some(ModelQuotaGroup {
                weekly: Some(QuotaLimit { pct: 90.0, detail: "Resets in 2 days".into() }),
                five_hour: Some(QuotaLimit { pct: 100.0, detail: "".into() }),
            }),
            claude: None,
            raw_fallback: String::new(),
        };
        let msg = render_quota_message(&report);
        assert!(msg.contains("📊 <b>[tuner] Model Quota & Usage</b>"));
        assert!(msg.contains("tester@dev.com"));
        assert!(msg.contains("GEMINI MODELS (Flash, Pro)"));
        assert!(msg.contains("Weekly Limit: <code>[█████████░]</code> 90.0%"));
        assert!(msg.contains("Resets in 2 days"));
        assert!(msg.contains("5-Hour Limit: <code>[██████████]</code> 100.0%"));
    }

    #[test]
    fn test_workflow_slash_command_whitelist() {
        assert!(is_workflow_slash_command("/goal overnight build something"));
        assert!(is_workflow_slash_command("/plan refactor architecture"));
        assert!(is_workflow_slash_command("/learn record correction"));
        assert!(is_workflow_slash_command("/grill_me"));
        assert!(is_workflow_slash_command("/grill-me"));
        assert!(is_workflow_slash_command("/teamwork"));
        assert!(!is_workflow_slash_command("/teamwork_preview"));
        assert!(!is_workflow_slash_command("/teamwork-preview"));
        assert!(is_workflow_slash_command("/browser check docs"));
        assert!(is_workflow_slash_command("/boost solve puzzle"));
        assert!(is_workflow_slash_command("/schedule every 10m"));
        assert!(is_workflow_slash_command("/compact"));
        assert!(is_workflow_slash_command("/review PR #12"));
        assert!(is_workflow_slash_command("/security_review"));
        assert!(is_workflow_slash_command("/security-review"));
        assert!(is_workflow_slash_command("/verify"));
        assert!(is_workflow_slash_command("/debug"));
        assert!(is_workflow_slash_command("/simplify"));
        assert!(is_workflow_slash_command("/deep_research"));
        assert!(is_workflow_slash_command("/deep-research"));
        assert!(is_workflow_slash_command("/code_review"));
        assert!(is_workflow_slash_command("/code-review"));
        assert!(is_workflow_slash_command("/init"));

        assert_eq!(
            crate::messenger::telegram::handler::normalize_command_text("/grill_me spec", None),
            "/grill-me spec"
        );
        assert_eq!(
            crate::messenger::telegram::handler::normalize_command_text("/security_review diff", None),
            "/security-review diff"
        );
        assert_eq!(
            crate::messenger::telegram::handler::normalize_command_text("/deep_research topic", None),
            "/deep-research topic"
        );
        assert_eq!(
            crate::messenger::telegram::handler::normalize_command_text("/code_review file", None),
            "/code-review file"
        );

        assert!(!is_workflow_slash_command("/etc/nginx/nginx.conf"));
        assert!(!is_workflow_slash_command("/usage"));
        assert!(!is_workflow_slash_command("/unknown_command"));
        assert!(!is_workflow_slash_command("plain text"));
    }

    #[test]
    fn test_escape_non_workflow_slash() {
        // Workflow commands stay unescaped
        assert_eq!(escape_non_workflow_slash("/goal overnight task"), "/goal overnight task");
        assert_eq!(escape_non_workflow_slash("/plan something"), "/plan something");
        assert_eq!(escape_non_workflow_slash("/learn fix"), "/learn fix");
        assert_eq!(escape_non_workflow_slash("/compact"), "/compact");

        // Non-workflow slash inputs are prepended with a single space
        assert_eq!(escape_non_workflow_slash("/etc/hosts"), " /etc/hosts");
        assert_eq!(escape_non_workflow_slash("/usage 설명해줘"), " /usage 설명해줘");
        assert_eq!(escape_non_workflow_slash("/usage 동작 되는거 확인했어."), " /usage 동작 되는거 확인했어.");
        assert_eq!(escape_non_workflow_slash("/var/log/syslog"), " /var/log/syslog");

        // Normal inputs without leading slash are untouched
        assert_eq!(escape_non_workflow_slash("일반 텍스트"), "일반 텍스트");
        assert_eq!(escape_non_workflow_slash("hello /world"), "hello /world");

        // Leading '?' (shortcuts modal hotkey) and '!' (bash mode hotkey) are escaped idempotently
        assert_eq!(
            escape_non_workflow_slash("??? why does that fail...\n\nsecond paragraph?"),
            " ??? why does that fail...\n\nsecond paragraph?"
        );
        assert_eq!(escape_non_workflow_slash("? single question"), " ? single question");
        assert_eq!(escape_non_workflow_slash("! echo injected"), " ! echo injected");
        assert_eq!(escape_non_workflow_slash("!!! urgent check"), " !!! urgent check");
        assert_eq!(escape_non_workflow_slash("\n??? leading newline"), " \n??? leading newline");
        assert_eq!(escape_non_workflow_slash(" ??? already escaped"), " ??? already escaped");
        assert_eq!(escape_non_workflow_slash(" /etc/hosts"), " /etc/hosts");
    }

    #[test]
    fn test_usage_command_registry_and_topic_lock() {
        // /usage is lock-free (like /status): queries HTTP/JSONL without blocking on or mutating active turns
        assert!(is_lock_free_command("/usage"));
        assert!(!is_lock_free_command("/usage help"));

        // Normal lock-free commands must remain lock-free
        assert!(is_lock_free_command("/status"));
        assert!(is_lock_free_command("/stop"));
        assert!(is_lock_free_command("/abort"));

        // Bot commands must include "usage", "cron", "boost", and "compact"
        let cmds = get_bot_commands();
        assert!(cmds.iter().any(|c| c.command == "usage"));
        assert!(cmds.iter().any(|c| c.command == "cron"));
        assert!(cmds.iter().any(|c| c.command == "boost"));
        assert!(cmds.iter().any(|c| c.command == "compact"));
    }

    #[test]
    fn test_load_home_defaults_cron_jobs() {
        let content = std::fs::read_to_string("_home_defaults/cron_jobs.json").unwrap();
        let job: crate::cron::manager::CronJob =
            serde_json::from_str(&serde_json::from_str::<serde_json::Value>(&content).unwrap()["jobs"][0].to_string())
                .unwrap();
        assert_eq!(job.id, "memory-consolidator");
        assert_eq!(job.model.as_deref(), Some("gemini-pro-orchestrator"));
        assert_eq!(job.effort, None);
    }

    #[tokio::test]
    #[ignore]
    async fn test_query_quota_from_pty_real_e2e() {
        let mut cfg = crate::config::CliConfig::default();
        cfg.working_dir = std::env::current_dir().unwrap();
        cfg.permission_mode = "bypassPermissions".to_string();
        let cli = crate::cli::antigravity::AntigravityCli::new(cfg);
        let session_id = "test-usage-e2e-session";

        let report = crate::messenger::telegram::commands_usage::query_quota_from_pty(&cli, session_id)
            .await
            .expect("query_quota_from_pty should succeed");

        println!("Report: {:?}", report);
        assert!(report.account.is_some(), "Account should be parsed");
        assert!(report.gemini.is_some(), "Gemini models should be parsed");
        assert!(report.claude.is_some(), "Claude models should be parsed");

        let gemini = report.gemini.as_ref().unwrap();
        assert!(gemini.weekly.is_some(), "Gemini weekly should exist");
        assert!(gemini.five_hour.is_some(), "Gemini 5-hour should exist");

        let claude = report.claude.as_ref().unwrap();
        assert!(claude.weekly.is_some(), "Claude weekly should exist");
        assert!(claude.five_hour.is_some(), "Claude 5-hour should exist");

        let rendered = render_quota_message(&report);
        println!("Rendered:\n{}", rendered);
        assert!(rendered.contains("GEMINI MODELS (Flash, Pro)"));
        assert!(rendered.contains("CLAUDE AND GPT MODELS (Opus, Sonnet, GPT)"));

        cli.sessions.terminate(session_id).await;
    }

    #[test]
    fn test_parse_antigravity_quota_json_and_disabled_5h() {
        let val = serde_json::json!({
            "groups": [
                {
                    "groupName": "Gemini Models",
                    "entries": [
                        {"quotaId": "gemini-weekly", "label": "Weekly Limit", "remainingFraction": 0.8834, "resetTime": "2099-01-01T00:00:00Z"},
                        {"quotaId": "gemini-5h", "label": "5-Hour Limit", "remainingFraction": 0.9922, "resetTime": "2099-01-01T00:00:00Z"}
                    ]
                },
                {
                    "groupName": "Claude and GPT models",
                    "entries": [
                        {"quotaId": "3p-weekly", "label": "Weekly Limit", "remainingFraction": 0.0, "resetTime": "2099-01-01T00:00:00Z"},
                        {"quotaId": "3p-5h", "label": "5-Hour Limit"}
                    ]
                }
            ]
        });
        let rep = crate::messenger::telegram::commands_usage_agy::parse_antigravity_quota_json(
            &val,
            Some("user@example.com"),
            Some("Google AI Ultra"),
        )
        .unwrap();
        assert_eq!(rep.account.as_deref(), Some("user@example.com (Google AI Ultra)"));
        let g = rep.gemini.unwrap();
        assert!((g.weekly.unwrap().pct - 88.34).abs() < 0.01);
        assert!((g.five_hour.unwrap().pct - 99.22).abs() < 0.01);
        let c = rep.claude.unwrap();
        assert_eq!(c.weekly.unwrap().pct, 0.0);
        let c5 = c.five_hour.unwrap();
        assert_eq!(c5.pct, 0.0);
        assert_eq!(c5.detail, "Disabled: Weekly limit hit.");
    }

    #[tokio::test]
    async fn test_antigravity_http_quota_with_oauth_refresh_and_claude_oauth_mock() {
        use axum::{routing::{get, post}, Json, Router};
        let app = Router::new()
            .route("/token", post(|| async {
                Json(serde_json::json!({
                    "access_token": "fresh_agy_token_123",
                    "expires_in": 3600,
                    "token_type": "Bearer"
                }))
            }))
            .route("/v1internal:method", post(|axum::extract::Path(method): axum::extract::Path<String>| async move {
                if method.contains("loadCodeAssist") {
                    Json(serde_json::json!({
                        "cloudaicompanionProject": "aicode-consumers",
                        "paidTier": { "name": "Google AI Ultra" }
                    }))
                } else {
                    Json(serde_json::json!({
                        "groups": [
                            {
                                "displayName": "Gemini Models",
                                "buckets": [
                                    {"bucketId": "gemini-weekly", "displayName": "Weekly Limit Remaining", "window": "weekly", "remainingFraction": 0.75, "resetTime": "2099-01-01T00:00:00Z"},
                                    {"bucketId": "gemini-5h", "displayName": "Five Hour Limit Remaining", "window": "5h", "remainingFraction": 1.0, "resetTime": "2099-01-01T00:00:00Z"}
                                ]
                            },
                            {
                                "displayName": "Claude and GPT models",
                                "buckets": [
                                    {"bucketId": "3p-weekly", "displayName": "Weekly Limit Remaining", "window": "weekly", "remainingFraction": 0.50, "resetTime": "2099-01-01T00:00:00Z"},
                                    {"bucketId": "3p-5h", "displayName": "Five Hour Limit Remaining", "window": "5h", "remainingFraction": 0.90, "resetTime": "2099-01-01T00:00:00Z"}
                                ]
                            }
                        ]
                    }))
                }
            }))
            .route("/api/oauth/usage", get(|| async {
                Json(serde_json::json!({
                    "five_hour": { "utilization": 20.0, "resets_at": "2099-01-01T00:00:00Z" },
                    "seven_day": { "utilization": 35.0, "resets_at": "2099-01-01T00:00:00Z" }
                }))
            }));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        let base_url = format!("http://{}", addr);
        let token_url = format!("{}/token", base_url);

        let dir = tempfile::tempdir().unwrap();
        let agy_tok_path = dir.path().join("antigravity-oauth-token");
        std::fs::write(
            &agy_tok_path,
            serde_json::json!({
                "id_token_email": "wim@holtlab.io",
                "token": {
                    "access_token": "expired_tok",
                    "refresh_token": "valid_refresh_tok",
                    "expiry": "2020-01-01T00:00:00Z"
                }
            })
            .to_string(),
        )
        .unwrap();

        let report = crate::messenger::telegram::commands_usage_agy::query_antigravity_quota_http_with_urls(
            &agy_tok_path,
            &base_url,
            &token_url,
        )
        .await
        .unwrap();
        assert_eq!(report.account.as_deref(), Some("wim@holtlab.io (Google AI Ultra)"));
        assert_eq!(report.gemini.unwrap().weekly.unwrap().pct, 75.0);
        assert_eq!(report.claude.unwrap().five_hour.unwrap().pct, 90.0);

        let updated_tok: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&agy_tok_path).unwrap()).unwrap();
        assert_eq!(updated_tok["token"]["access_token"].as_str(), Some("fresh_agy_token_123"));

        let claude_creds_path = dir.path().join("claude_creds.json");
        std::fs::write(
            &claude_creds_path,
            serde_json::json!({
                "claudeAiOauth": {
                    "accessToken": "claude_oauth_tok",
                    "subscriptionType": "max"
                }
            })
            .to_string(),
        )
        .unwrap();
        let mut sess = crate::session::data::SessionData::new(
            123,
            "telegram".to_string(),
            Some(42),
            "claude".to_string(),
            "claude-opus-4-7".to_string(),
        );
        sess.set_session_id("claude", "s-claude");
        let claude_html = crate::messenger::telegram::commands_usage_claude::query_claude_usage_html(
            &sess,
            Some(&claude_creds_path),
            Some(&base_url),
        )
        .await;
        assert!(claude_html.contains("Claude Code Quota & Usage"));
        assert!(claude_html.contains("Claude OAuth (max)"));
        assert!(claude_html.contains("CLAUDE SUBSCRIPTION QUOTA"));
        assert!(claude_html.contains("Weekly Limit: <code>[███████░░░]</code> 65.0%"));
        assert!(claude_html.contains("5-Hour Limit: <code>[████████░░]</code> 80.0%"));
    }

    #[test]
    fn test_parse_codex_rate_limits_json_schema() {
        let rpc_val = serde_json::json!({
            "rateLimits": {
                "planType": "plus",
                "primary": { "usedPercent": 15, "windowDurationMins": 300, "resetsAt": 4102444800i64 },
                "secondary": { "usedPercent": 40, "windowDurationMins": 10080, "resetsAt": 4102444800i64 }
            }
        });
        let (plan, grp) = crate::messenger::telegram::commands_usage_codex::parse_codex_rate_limits_json(&rpc_val);
        assert_eq!(plan.as_deref(), Some("plus"));
        let g = grp.unwrap();
        assert_eq!(g.five_hour.unwrap().pct, 85.0);
        assert_eq!(g.weekly.unwrap().pct, 60.0);
    }
}
