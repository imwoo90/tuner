# Memory Consolidator

## Goal

Consolidate, compress, and update the profile's long-term declarative memory (`MAINMEMORY.md`) and autonomously manage the lifecycle of profile-isolated on-demand skills (`skills/<skill-name>/SKILL.md` and `skills/archive/`) using the `memory-system` skill without cross-profile contamination.

> **Path Note**: When executed by `CronScheduler`, the working directory (`pwd`) is `<workspace>/cron_tasks/memory-consolidator`. Always resolve the profile workspace root first:
> ```bash
> WORKSPACE_ROOT="$( [ -d "../../memory_system" ] && realpath ../.. || pwd )"
> ```

## Assignment

1. **Read the memory-system Skill Instructions**:
   - Read `$WORKSPACE_ROOT/skills/memory-system/SKILL.md` to understand its capabilities and usage.
2. **Collect Recent Conversation Logs**:
   - Retrieve new chat history logs since the last consolidation by running the `get-logs` subcommand:
     ```bash
     WORKSPACE_ROOT="$( [ -d "../../memory_system" ] && realpath ../.. || pwd )"
     python3 "$WORKSPACE_ROOT/skills/memory-system/scripts/memory_tool.py" get-logs --workspace "$WORKSPACE_ROOT"
     ```
   - Analyze the output. If no new logs are returned, proceed directly to step 6 to update the consolidation timestamp.
3. **Understand Current Memory & Profile Skill Inventory**:
   - Read the current `$WORKSPACE_ROOT/.agents/rules/mainmemory.md` (or symlink `$WORKSPACE_ROOT/memory_system/MAINMEMORY.md`) file to review existing user details, system architecture, and preferences.
   - Inspect both active skills (`ls "$WORKSPACE_ROOT/skills/"`) and dormant skills (`ls "$WORKSPACE_ROOT/skills/archive/" 2>/dev/null || true`) to understand the current procedural skill landscape in this profile.
4. **Phase 1 — Extract and Merge Durable Facts (Declarative Memory)**:
   - Use your semantic judgment to extract any **durable factual knowledge** (long-term facts about the user, family, personal finance/assets, vehicle setup, or personal preferences).
   - **CRITICAL SCOPE BOUNDARY**: Do NOT merge operational behavioral rules, negative constraints ("절대 금지"), positive constraints ("필수 준수"), tool routing rules, or coding/deployment policies into `mainmemory.md`. Such operational directives belong permanently in Antigravity Rules Context (`AGENTS.md` / `.agents/rules/constraints.md`).
   - Merge new durable facts into the appropriate sections of `mainmemory.md`, strictly staying under the 120-line limit.
5. **Phase 2 — AI-Judged Profile-Isolated Auto-Skillification & Lifecycle Management (Procedural Memory)**:
   - **A. Creation, Refinement & Revival**:
     - Use your **semantic and engineering judgment** (not a mechanical frequency counter) to evaluate whether the recent conversations contain **reusable procedural knowledge, recurring workflows, hard-won debugging/automation recipes, or domain-specific pipelines** worth preserving as a profile skill.
     - First check `$WORKSPACE_ROOT/skills/archive/`: if a relevant dormant skill already exists in `$WORKSPACE_ROOT/skills/archive/<name>`, revive it (`mv "$WORKSPACE_ROOT/skills/archive/<name>" "$WORKSPACE_ROOT/skills/<name>"`) and update its `SKILL.md` (`last_relevant_at: YYYY-MM-DD`).
     - Prefer refining/updating an existing active skill in `$WORKSPACE_ROOT/skills/<name>/SKILL.md` if the workflow naturally extends an existing domain skill.
     - When creating a new auto-consolidated skill, author `$WORKSPACE_ROOT/skills/<skill-name>/SKILL.md` with YAML frontmatter (`name`, `description`, `origin: auto-consolidated`, `created_at: YYYY-MM-DD`, `last_relevant_at: YYYY-MM-DD`) and link `$WORKSPACE_ROOT/.agents/skills/<skill-name>` -> `realpath "$WORKSPACE_ROOT/skills/<skill-name>"`.
   - **B. Consolidation (Merge) & Dormant Decay (`skills/archive/`)**:
     - **Protected Core Skills (NEVER Archive or Delete)**: Never move or archive any skill containing a `.git` directory (e.g., `eda-factory`, `cad-factory`, `hw-procurement`), bundled skills (`memory-system`, `skill-creator`), or hand-crafted core skills that do not have `origin: auto-consolidated` (e.g., `docu-pipeline`).
     - **Merge Fragmented Auto-Skills**: If 2+ `origin: auto-consolidated` skills cover overlapping or shallow parts of the same domain, merge their content into one cohesive domain skill and move the superseded skill directory into `$WORKSPACE_ROOT/skills/archive/<old-name>` (and `rm -f "$WORKSPACE_ROOT/.agents/skills/<old-name>"`).
     - **Dormant Transition for Unused/Obsolete Auto-Skills**: If an `origin: auto-consolidated` skill was tied to a completed short-term event, a deprecated workflow, or has remained unused/irrelevant for a prolonged period (e.g., 30+ days since `last_relevant_at` with no ongoing project relevance), move it to `$WORKSPACE_ROOT/skills/archive/<skill-name>` and remove `$WORKSPACE_ROOT/.agents/skills/<skill-name>` instead of deleting it (`rm -rf`), so `<skills>` stays lean while keeping the skill recoverable on disk.
6. **Save and Validate via memory-system**:
   - Write the proposed memory content into a temporary file, then pipe it to the `save-memory` subcommand:
     ```bash
     WORKSPACE_ROOT="$( [ -d "../../memory_system" ] && realpath ../.. || pwd )"
     cat <proposed_new_memory_file> | python3 "$WORKSPACE_ROOT/skills/memory-system/scripts/memory_tool.py" save-memory --workspace "$WORKSPACE_ROOT"
     ```
   - **Note**: The tool will validate the presence of required H2 headers, the `# Main Memory` title, enforce the 120-line compaction limit, and automatically append the current KST consolidation timestamp. If it fails, compress and refine the content and try again.
7. **Phase 3 — Conservative Semantic Archiving of Concluded Web Topics (Optional)**:
   - For recent `web:0:<topic_id>` sessions whose durable facts have already been consolidated above: ONLY if a topic is **100% semantically concluded** (a completed one-off request with zero open action items, zero pending follow-ups, and not an ongoing/paused project), archive it cleanly out of the active sidebar via `tuner --office archive --room web:0:<topic_id> 2>/dev/null || true`.
   - **Conservative Rule**: If a topic is ongoing, waiting on external events, paused ("나중에 이어서 하자"), or even slightly ambiguous, **NEVER archive it** regardless of elapsed time.

## Output

After successfully running the tools, output a summary of the results:
- If factual memory or profile skills were updated: Provide a brief summary of added/modified facts (with a markdown diff of `MAINMEMORY.md`) and list any newly created, updated, merged, revived, or archived (`skills/archive/`) profile skills along with your reasoning.
- If no updates were made: Output: "No new durable information or reusable skill workflow was found compared to existing memory. Only updated the last consolidation timestamp."
