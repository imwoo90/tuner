#!/usr/bin/env python3
"""Query live available CLI models and the current profile's default model config.

Prevents stale hardcoded model lists when creating or editing cron jobs.

Usage:
    python3 tools/cron_tools/cron_models.py
"""

from __future__ import annotations

import json
import re
import shutil
import subprocess
from typing import Any

from _shared import CONFIG_PATH, GLOBAL_CONFIG_PATH

_ANSI_RE = re.compile(r"\x1b\[[0-9;]*[A-Za-z]")
_EFFORT_SUFFIXES = ("xhigh", "high", "medium", "low", "minimal", "max")


def _read_default_model_config() -> dict[str, Any]:
    merged: dict[str, Any] = {"provider": "antigravity", "model": None, "effort": None}
    for path in (GLOBAL_CONFIG_PATH, CONFIG_PATH):
        if not path.exists():
            continue
        try:
            raw = json.loads(path.read_text(encoding="utf-8"))
        except (json.JSONDecodeError, OSError):
            continue
        for key in ("provider", "model", "effort"):
            val = raw.get(key)
            if isinstance(val, str) and val.strip():
                merged[key] = val.strip()
    return merged


def _discover_agy_models() -> list[dict[str, Any]]:
    if not shutil.which("agy"):
        return []
    try:
        proc = subprocess.run(
            ["agy", "models"],
            capture_output=True,
            text=True,
            timeout=15,
            check=False,
        )
    except (OSError, subprocess.SubprocessError):
        return []

    grouped: dict[str, dict[str, Any]] = {}
    order: list[str] = []
    for raw_line in proc.stdout.splitlines():
        clean = _ANSI_RE.sub("", raw_line).split("\r")[-1].strip()
        if not clean or "Fetching available models" in clean or clean.startswith("Usage:"):
            continue
        parts = clean.split(None, 1)
        slug = parts[0].strip()
        label = parts[1].strip() if len(parts) > 1 else slug
        if not re.match(r"^[a-z0-9][a-z0-9._-]*$", slug):
            continue

        base = slug
        eff: str | None = None
        for suf in _EFFORT_SUFFIXES:
            token = f"-{suf}"
            if slug.endswith(token) and len(slug) > len(token):
                base = slug[: -len(token)]
                eff = suf
                break

        base_label = re.sub(r"\s*\((?:XHigh|High|Medium|Low|Minimal|Max)\)\s*$", "", label, flags=re.I)
        if base not in grouped:
            order.append(base)
            grouped[base] = {"model": base, "label": base_label, "efforts": []}
        if eff and eff not in grouped[base]["efforts"]:
            grouped[base]["efforts"].append(eff)

    return [grouped[k] for k in order]


def main() -> None:
    payload = {
        "profile_default": _read_default_model_config(),
        "providers_installed": {
            "antigravity": bool(shutil.which("agy")),
            "claude": bool(shutil.which("claude")),
            "codex": bool(shutil.which("codex")),
        },
        "antigravity_live_models": _discover_agy_models(),
    }
    print(json.dumps(payload, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
