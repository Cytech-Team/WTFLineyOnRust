#!/usr/bin/env sh
# Copies the exact Liney React production bundle into ui-dist and injects the
# Tauri bridge before the app module. This is the fidelity path: the UI source
# is reused verbatim instead of being rewritten in GTK.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
LINEY_UI="${LINEY_UI_DIST:-/home/namkrub/liney/dist}"
DEST="$ROOT/ui-dist"

test -f "$LINEY_UI/index.html" || {
  echo "Liney UI build not found at $LINEY_UI (set LINEY_UI_DIST)" >&2
  exit 1
}
rm -rf "$DEST"
cp -a "$LINEY_UI" "$DEST"
# Load the bridge before the React bundle so window.lineyDesktop exists when
# the engine module evaluates.
python3 - "$DEST/index.html" <<'PY'
import sys
path = sys.argv[1]
html = open(path, encoding="utf-8").read()
tag = '<script src="/tauri-bridge.js"></script>'
if tag not in html:
    html = html.replace("<head>", "<head>\n    " + tag, 1)
open(path, "w", encoding="utf-8").write(html)
PY
cp "$ROOT/scripts/tauri-bridge.js" "$DEST/tauri-bridge.js"
echo "ui-dist ready from $LINEY_UI"
