# Cron Tools

Scripts for creating, editing, listing, and removing scheduled jobs (`antigravity`, `claude`, or `codex`).

## Before Creating a Job

1. **Execution Model (Inherit First — Never Hardcode Stale Lists)**
   - **Default behavior**: Use the **current active session's model/effort** (pass `--provider`, `--model`, `--effort` matching the current conversation, or omit them to inherit the profile's `config.json` default).
   - **Respect Profile Persona (`.agents/rules/constraints.md`)**:
     - In non-developer / everyday assistant profiles that avoid technical jargon, do **NOT** list raw internal model IDs. Keep confirmation natural (e.g., *"현재 대화 중인 설정 그대로 예약해 둘까요?"* alongside schedule/quiet-hours confirmation).
     - Only when the user asks to choose/override the model (or in developer workflows), run `python3 tools/cron_tools/cron_models.py` first to inspect the **live installed model catalog** — never suggest memorized or static model names.

2. **Quiet Hours (When Relevant)**
   - For recurring or notification-sending jobs, ask whether execution should skip nighttime/quiet hours (`--quiet-start <0-23> --quiet-end <0-23>`, supports wrap-around such as `22` to `8`).
   - For exact one-time or time-critical reservations explicitly requested at a specific hour, do not block that target hour with quiet hours.

Do NOT suggest `--cli-parameters` proactively; only use it when explicitly requested.

## Mandatory Rules

1. Always use these scripts for cron lifecycle actions.
2. Never manually edit `cron_jobs.json` for normal operations.
3. Never manually delete `cron_tasks/` folders.
4. Run `cron_list.py` before `cron_remove.py` and use exact job IDs.

## Timezone (Critical)

All job schedules use `user_timezone` from the profile or global config unless `--timezone` is set.
Verify the active timezone and current local time first:
`python3 tools/cron_tools/cron_time.py`

## Commands

- `python3 tools/cron_tools/cron_time.py`
- `python3 tools/cron_tools/cron_models.py`
- `python3 tools/cron_tools/cron_add.py --name "task-name" --title "Task Title" --description "Task description..." --schedule "0 9 * * *"`
- `python3 tools/cron_tools/cron_edit.py JOB_ID --schedule "0 9 * * *"`
- `python3 tools/cron_tools/cron_remove.py JOB_ID`
- `python3 tools/cron_tools/cron_list.py`
