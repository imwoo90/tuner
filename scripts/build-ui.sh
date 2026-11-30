#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

DX_PUBLIC_DIR="$REPO_ROOT/target/dx/tuner-ui/release/web/public"
STATIC_PUBLIC_DIR="$REPO_ROOT/crates/tuner-ui/public"
OUT_DIR="$REPO_ROOT/ui-dist"

echo "==> Building tuner-ui WASM bundle (release, base_path=dashboard)..."
rm -rf "$DX_PUBLIC_DIR"
dx build --package tuner-ui --platform web --release --debug-symbols=false --base-path dashboard

if [ ! -d "$DX_PUBLIC_DIR" ]; then
  echo "ERROR: Expected dx output directory not found: $DX_PUBLIC_DIR" >&2
  exit 1
fi

rm -rf "$OUT_DIR"
mkdir -p "$OUT_DIR/assets"

cp -r "$DX_PUBLIC_DIR"/. "$OUT_DIR"/
cp -r "$STATIC_PUBLIC_DIR"/. "$OUT_DIR"/

# Single-entry WASM SPA: remove any legacy login.html so /dashboard/login serves index.html
rm -f "$OUT_DIR/login.html" "$OUT_DIR/dashboard.html"

# Ensure required head tags and clean /dashboard/assets/ paths in ui-dist/index.html
python3 - "$OUT_DIR/index.html" << 'PY'
import pathlib, sys

idx_path = pathlib.Path(sys.argv[1])
html = idx_path.read_text(encoding="utf-8")

# Normalize /dashboard/./assets/ -> /dashboard/assets/
html = html.replace("/dashboard/./assets/", "/dashboard/assets/")

injections = []
if 'name="viewport"' not in html:
    injections.append('  <meta name="viewport" content="width=device-width, initial-scale=1.0, viewport-fit=cover">')
if 'rel="manifest"' not in html:
    injections.append('  <link rel="manifest" href="/dashboard/manifest.webmanifest">')
if '/dashboard/icon.svg' not in html:
    injections.append('  <link rel="icon" type="image/svg+xml" href="/dashboard/icon.svg">')
if 'tuner_theme' not in html:
    injections.append(
        '  <script>(() => { try { const s = localStorage.getItem("tuner_theme"); '
        'if (s === "light" || s === "dark") document.documentElement.setAttribute("data-theme", s); '
        '} catch (_) {} })();</script>'
    )
if '/dashboard/assets/dashboard.css' not in html:
    injections.append('  <link rel="stylesheet" href="/dashboard/assets/dashboard.css">')
if '/dashboard/assets/voice_audio_bridge.js' not in html:
    injections.append('  <script src="/dashboard/assets/voice_audio_bridge.js"></script>')

if injections and "</head>" in html:
    html = html.replace("</head>", "\n".join(injections) + "\n</head>", 1)

idx_path.write_text(html, encoding="utf-8")
PY

echo "==> Populated $OUT_DIR successfully."
