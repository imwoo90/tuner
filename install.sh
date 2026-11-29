#!/bin/bash
set -e

echo "🤖 Installing tuner..."

# 1. Detect target directory (defaults to ~/.tuner/bin)
INSTALL_DIR="${TUNER_INSTALL_DIR:-$HOME/.tuner/bin}"
mkdir -p "$INSTALL_DIR"

# 2. Fetch latest release information from GitHub
REPO="imwoo90/tuner"
echo "🔍 Fetching latest release info from GitHub..."
LATEST_RELEASE=$(curl -s "https://api.github.com/repos/$REPO/releases/latest")
TAG=$(echo "$LATEST_RELEASE" | grep -m 1 '"tag_name":' | awk -F '"' '{print $4}')

if [ -z "$TAG" ]; then
    echo "❌ Error: Could not retrieve latest release tag."
    exit 1
fi
echo "📦 Found latest release: $TAG"

# 3. Detect host CPU architecture & download the matching tarball package
RAW_ARCH="$(uname -m)"
case "$RAW_ARCH" in
    aarch64|arm64) ARCH="arm64" ;;
    *) ARCH="amd64" ;;
esac
PKG_STEM="tuner-linux-${ARCH}"
DOWNLOAD_URL="https://github.com/$REPO/releases/download/$TAG/${PKG_STEM}.tar.gz"
TMP_DIR=$(mktemp -d)
TARBALL="$TMP_DIR/tuner.tar.gz"

echo "📥 Downloading package (${ARCH}) from $DOWNLOAD_URL..."
curl -fsSL -o "$TARBALL" "$DOWNLOAD_URL"

# 4. Extract package
echo "📦 Extracting package..."
tar -xzf "$TARBALL" -C "$TMP_DIR"

# 5. Copy files to install directory
echo "🚚 Copying files to $INSTALL_DIR..."
cp "$TMP_DIR/$PKG_STEM/tuner" "$INSTALL_DIR/tuner"
chmod +x "$INSTALL_DIR/tuner"

# Copy _home_defaults next to the binary
cp -r "$TMP_DIR/$PKG_STEM/_home_defaults" "$INSTALL_DIR/"

# 6. Auto-install cloudflared for /vault and /review Web UI tunnels
if [ ! -f "$INSTALL_DIR/cloudflared" ]; then
    echo "🌐 Installing cloudflared tunnel binary (${ARCH})..."
    CF_URL="https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-linux-${ARCH}"
    if curl -fsSL -o "$INSTALL_DIR/cloudflared" "$CF_URL"; then
        chmod +x "$INSTALL_DIR/cloudflared"
        echo "✅ cloudflared installed to $INSTALL_DIR/cloudflared"
    else
        echo "⚠️ Warning: Could not download cloudflared; run '$INSTALL_DIR/tuner --doctor --fix' later."
    fi
fi

# 7. Run system dependency doctor (--fix)
echo "🩺 Running tuner --doctor --fix to verify and install runtime dependencies..."
"$INSTALL_DIR/tuner" --doctor --fix || true

# Cleanup temp files
rm -rf "$TMP_DIR"

echo "✅ tuner installed successfully to $INSTALL_DIR/tuner"
echo "💡 To configure tuner, please run: $INSTALL_DIR/tuner --setup"
echo "💡 To check/repair dependencies anytime, run: $INSTALL_DIR/tuner --doctor --fix"
