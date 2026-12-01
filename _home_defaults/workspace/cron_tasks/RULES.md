# Cron Tasks

This directory contains isolated task workspaces executed by scheduled jobs.
For cron lifecycle commands (`add` / `edit` / `remove` / `list` / `models`), always read and follow `tools/cron_tools/RULES.md`.

## Model Selection & Creation Rules

1. **Never hardcode or guess model IDs**: Model catalogs evolve across CLI updates.
2. **Inherit by default**: Prefer the active conversation's current model/effort (or omit `--model` / `--effort` so the job inherits the profile's default `config.json`).
3. **Persona-aware UX**: Follow `.agents/rules/constraints.md`. Do not dump raw internal model slugs on non-technical users; only query and present live model IDs via `python3 tools/cron_tools/cron_models.py` when the user wants to select a specific model.
4. **CLI Parameters**: Only pass `--cli-parameters '<json-array>'` if explicitly requested by the user.

## Rules for Task Maintenance

1. Do not create or delete directories under `cron_tasks/` manually; use `tools/cron_tools/cron_add.py` and `cron_remove.py`.
2. Read `cron_tasks/<task-name>/TASK_DESCRIPTION.md` to inspect a job's assignment.
3. When updating an existing cron job's behavior, keep `cron_tasks/<task-name>/TASK_DESCRIPTION.md` synchronized.
