#!/bin/bash
# Capturas del renombrado en el sitio (panel y proyecto) con la GUI de pruebas aislada: el campo al entrar (texto
# seleccionado), lo escrito, y un nombre repetido (aviso). Tema por defecto y uno claro. Daemon aislado, socket corto.
# Uso: scripts/capturas-renombrar.sh <carpeta de salida> [--gui <galgo-gui>] [--sin-compilar]
#   --gui: binario de la GUI a fotografiar (p. ej. el de main, para el «antes'»). Por defecto, la de esta rama.
set -u
SALIDA="${1:?uso: capturas-renombrar.sh <salida> [--gui <binario>] [--sin-compilar]}"; mkdir -p "$SALIDA"; SALIDA=$(cd "$SALIDA" && pwd)
shift
GUI=""; COMPILAR=1
while [ $# -gt 0 ]; do case "$1" in --gui) GUI="$2"; shift 2 ;; --sin-compilar) COMPILAR=0; shift ;; *) shift ;; esac; done
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TD="${CARGO_TARGET_DIR:-$ROOT/target}"; TG="${GALGO_BANCO_GUI_TARGET:-/tmp/galgo-banco-gui}"
if [ $COMPILAR = 1 ]; then
  (cd "$ROOT" && cargo build --release -q -p galgo-cli -p galgo-daemon --features galgo-daemon/pruebas) || exit 1
  (cd "$ROOT/crates/galgo-gui" && CARGO_TARGET_DIR="$TG" cargo build --release -q --features pruebas) || exit 1
fi
G="$TD/release/galgo"; [ -n "$GUI" ] || GUI="$TG/release/galgo-gui"
T=$(mktemp -d /tmp/grn.XXXXXX); chmod 700 "$T"; mkdir -p "$T/h" "$T/d/alfa" "$T/d/beta"
export GALGO_SOCKET="$T/g.sock" HOME="$T/h" SHELL=/bin/bash; unset GALGO_PANE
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
foto() { sleep "${2:-1.5}"; local w; w=$("$T/ventana" "$P"); [ -n "$w" ] && screencapture -x -o -l "$w" "$SALIDA/$1.png" && echo "  captura $1"; }
orden() { echo "$*" >> "$T/ordenes"; }
"$G" spawn alfa-agente --workspace alfa --cwd "$T/d/alfa" -- bash --norc >/dev/null
"$G" spawn alfa-revision --workspace alfa --cwd "$T/d/alfa" -- bash --norc >/dev/null
"$G" spawn beta-agente --workspace beta --cwd "$T/d/beta" -- bash --norc >/dev/null
# Proyectos explícitos (píldora de proyecto): alfa y beta, con su carpeta.
python3 - "$T" "$T/d" <<'PY'
import json, sys
t, d = sys.argv[1], sys.argv[2]
ws = [
  {"key": "alfa", "explicit": True, "folder": d + "/alfa", "active": 0,
   "tabs": [{"focus": "alfa-agente", "tree": {"leaf": "alfa-agente"}, "orden": 0}, {"focus": "alfa-revision", "tree": {"leaf": "alfa-revision"}, "orden": 1}]},
  {"key": "beta", "explicit": True, "folder": d + "/beta", "active": 0,
   "tabs": [{"focus": "beta-agente", "tree": {"leaf": "beta-agente"}, "orden": 0}]},
]
json.dump({"workspaces": {"pestanas": 1, "workspaces": ws, "foco": "alfa-agente"}}, open(f"{t}/gui-prefs.json", "w"))
PY
sleep 2
env GALGO_SOCKET="$T/g.sock" HOME="$T/h" GALGO_GUI_ORDENES="$T/ordenes" "$GUI" > "$T/gui.log" 2>&1 &
P=$!
sleep 8
for tema in "" "catppuccin-latte"; do
  sfx=$([ -n "$tema" ] && echo claro || echo oscuro)
  [ -n "$tema" ] && orden "tema $tema"
  orden "enfocar alfa-agente"; sleep 2
  orden "renombrar-panel alfa-revision"; foto "panel-$sfx-entrar" 2
  orden "texto revisión"; foto "panel-$sfx-escrito" 2
  orden "tecla enter"; sleep 2
  orden "renombrar-proyecto alfa"; foto "proyecto-$sfx-entrar" 2
  orden "texto beta"; sleep 1; orden "tecla enter"; foto "proyecto-$sfx-repetido" 2
  orden "tecla esc"; sleep 1
done
echo "listo: $SALIDA"
