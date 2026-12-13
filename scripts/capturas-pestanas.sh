#!/bin/bash
# Capturas de la barra de pestañas con la GUI de pruebas aislada (ignora el teclado real; roba el foco mientras dura):
# cuatro pestañas en «Terminales» (un shell, un agente, una con un título largo y una abierta con ⌘T) en el tema por
# defecto y en uno claro, sin barra lateral (como Rex), con muchas pestañas (se encogen) y dentro de un proyecto. Luego,
# cada una lado a lado con la maqueta Calma (Chrome sin ventana, con el llavero simulado y el HOME real).
# Daemon con socket corto en /tmp y HOME temporal: nada toca ~/.galgo.
#
# Uso: scripts/capturas-pestanas.sh <carpeta de salida> [--sin-compilar]
set -u
SALIDA="${1:?uso: capturas-pestanas.sh <salida> [--sin-compilar]}"; mkdir -p "$SALIDA"; SALIDA=$(cd "$SALIDA" && pwd)
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TD="${CARGO_TARGET_DIR:-$ROOT/target}"; TG="${GALGO_BANCO_GUI_TARGET:-/tmp/galgo-banco-gui}"
if [ "${2:-}" != "--sin-compilar" ]; then
  (cd "$ROOT" && cargo build --release -q -p galgo-cli -p galgo-daemon --features galgo-daemon/pruebas) || exit 1
  (cd "$ROOT/crates/galgo-gui" && CARGO_TARGET_DIR="$TG" cargo build --release -q --features pruebas) || exit 1
fi
G="$TD/release/galgo"; GUI="$TG/release/galgo-gui"
T=$(mktemp -d /tmp/gpe.XXXXXX); chmod 700 "$T"
H="$T/h"; NEXO="$H/Development/nexo"; LARGA="$H/Development/inventia/cotizador/servicios/facturacion"; INV="$H/Development/inventia"
mkdir -p "$H/.config/rex" "$NEXO" "$LARGA" "$T/bin"
HOME_REAL="$HOME"   # Chrome usa el HOME de verdad (con otro, macOS saca «Keychain Not Found»)
export GALGO_SOCKET="$T/g.sock" HOME="$H" SHELL=/bin/bash PATH="$T/bin:$PATH"
unset GALGO_PANE
P=""
parar() { [ -n "$P" ] && kill "$P" 2>/dev/null; "$G" stop >/dev/null 2>&1; rm -rf "$T"; }
trap parar EXIT INT TERM HUP
cat > "$T/ventana.swift" <<'SWIFT'
import CoreGraphics
let pid = Int(CommandLine.arguments[1])!
let lista = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
for w in lista where (w[kCGWindowOwnerPID as String] as? Int) == pid && (w[kCGWindowLayer as String] as? Int) == 0 {
  print(w[kCGWindowNumber as String] as! Int); break
}
SWIFT
swiftc -o "$T/ventana" "$T/ventana.swift" 2>/dev/null || exit 1
foto() {
  sleep "${2:-1.5}"
  local w; w=$("$T/ventana" "$P")
  [ -n "$w" ] && screencapture -x -o -l "$w" "$SALIDA/$1.png" && echo "  captura $SALIDA/$1.png"
}
orden() { echo "$*" >> "$T/ordenes"; }

# Un agente falso que se llama claude (la barra lo nombra por su nombre y le pone su punto de estado).
cat > "$T/bin/claude" <<'SH'
#!/bin/bash
printf '\033[1m✻ Claude\033[0m  revisando crates/galgo-gui\n\n> Revisa la barra de pestañas\n\n'
printf '● Leo pestanas.rs y chrome.rs…\n● La pestaña activa usa la superficie del tema.\n'
exec sleep 100000
SH
chmod +x "$T/bin/claude"
bash_en() { "$G" spawn "$1" --cwd "$2" -- bash --norc -c "cd '$2'; PS1='\\w \$ '; ${3:-}exec bash --norc -i" >/dev/null; }
bash_en shell "$H/.config/rex" "printf '\\033[32m➜\\033[0m ~/.config/rex  ls\\nconfig.toml  temas/  atajos.toml\\n'; "
"$G" spawn revisor --cwd "$NEXO" -- claude >/dev/null
"$G" spawn servidor --cwd "$LARGA" -- bash --norc -c "cd '$LARGA'; while :; do echo \"\$(date +%T) GET /facturas 200 12ms\"; sleep 1; done" >/dev/null
# Un proyecto creado a propósito (como con ⌘N): «inventia», con dos pestañas.
"$G" spawn jefe --workspace inventia --cwd "$INV" -- claude >/dev/null
"$G" spawn pruebas --workspace inventia --cwd "$INV" -- bash --norc -i >/dev/null
sleep 1
python3 - "$T" "$INV" <<'PY'
import json, sys
t, inv = sys.argv[1], sys.argv[2]
v = {"workspaces": {"pestanas": 1, "workspaces": [
    {"key": "", "explicit": False, "folder": None, "active": 0, "tabs": [
        {"focus": n, "tree": {"leaf": n}, "orden": i} for i, n in enumerate(["shell", "revisor", "servidor"])]},
    {"key": "inventia", "explicit": True, "folder": inv, "active": 0, "tabs": [
        {"focus": "jefe", "tree": {"leaf": "jefe"}, "orden": 10}, {"focus": "pruebas", "tree": {"leaf": "pruebas"}, "orden": 11}]}],
    "foco": "shell"}}
json.dump(v, open(f"{t}/gui-prefs.json", "w"))
PY
"$G" ls 2>&1 | sed 's/^/  /'
: > "$T/ordenes"
GALGO_BIN="$G" GALGO_GUI_ORDENES="$T/ordenes" "$GUI" > "$T/gui.log" 2>&1 & P=$!
sleep 5
orden "ventana 1200 760"; sleep 1
orden "enfocar revisor"; sleep 1
orden "tecla cmd+t"; sleep 2
orden "enfocar shell"; foto pestanas-calido 2
orden "tema catppuccin-latte"; foto pestanas-claro 1.5
orden "tema calido-ambar"; orden "tecla cmd+b"; foto pestanas-sin-barra 1.5
orden "tecla cmd+b"; orden "enfocar jefe"; foto pestanas-proyecto 2
for i in 1 2 3 4 5 6 7 8; do bash_en "extra$i" "$NEXO"; done
sleep 3; orden "enfocar shell"; foto pestanas-muchas 4
kill "$P" 2>/dev/null; wait "$P" 2>/dev/null; P=""
"$G" ls 2>&1 | awk '{print "  " $0}' | head -20

CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
if [ -x "$CHROME" ]; then
  png() { HOME="$HOME_REAL" "$CHROME" --headless=new --use-mock-keychain --password-store=basic --disable-gpu --hide-scrollbars --user-data-dir="$T/chrome" --window-size="$3" --screenshot="$2" "file://$1" >/dev/null 2>&1; }
  png "$ROOT/docs/maquetas/calma-2026-12.html" "$SALIDA/maqueta-calma.png" 1296,1700
  for c in "$SALIDA"/pestanas-*.png; do
    n=$(basename "$c" .png)
    cat > "$T/lado.html" <<HTML
<html><body style="margin:0;background:#0e0d0b;display:flex;gap:24px;padding:24px;font:13px -apple-system;color:#b9ae9e">
<div><div style="margin-bottom:8px">maqueta Calma</div><div style="width:1200px;height:820px;overflow:hidden;border-radius:12px">
<img src="file://$SALIDA/maqueta-calma.png" style="width:1296px;margin:-48px 0 0 -48px"></div></div>
<div><div style="margin-bottom:8px">galgo · $n</div><img src="file://$c" style="width:1200px;border-radius:12px"></div>
</body></html>
HTML
    png "$T/lado.html" "$SALIDA/lado-$n.png" 2472,900 && echo "  lado a lado $SALIDA/lado-$n.png"
  done
fi
