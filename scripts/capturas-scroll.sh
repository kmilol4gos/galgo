#!/bin/bash
# Capturas del scroll local y suave con la GUI de pruebas aislada (roba el foco mientras dura): un historial con
# colores, fondos, cajas, anchos (CJK, emoji), subrayado e inverso, desplazado a una fila entera y a media fila (desfase
# de píxeles: la fila de encima asoma y la de abajo se recorta), en tema oscuro y claro; y un panel con salida en vivo
# mientras se está desplazado («↓ n líneas nuevas», la vista no se mueve). Daemon con socket corto en /tmp y HOME
# temporal: nada toca ~/.galgo.
#
# Uso: scripts/capturas-scroll.sh <carpeta de salida> [--sin-compilar]
set -u
SALIDA="${1:?uso: capturas-scroll.sh <salida> [--sin-compilar]}"; mkdir -p "$SALIDA"; SALIDA=$(cd "$SALIDA" && pwd)
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TD="${CARGO_TARGET_DIR:-$ROOT/target}"; TG="${GALGO_BANCO_GUI_TARGET:-/tmp/galgo-banco-gui}"
if [ "${2:-}" != "--sin-compilar" ]; then
  (cd "$ROOT" && cargo build --release -q -p galgo-cli -p galgo-daemon) || exit 1
  (cd "$ROOT/crates/galgo-gui" && CARGO_TARGET_DIR="$TG" cargo build --release -q --features pruebas) || exit 1
fi
G="$TD/release/galgo"; GUI="$TG/release/galgo-gui"
T=$(mktemp -d /tmp/gsc.XXXXXX); chmod 700 "$T"; mkdir -p "$T/h"
export GALGO_SOCKET="$T/g.sock" HOME="$T/h" SHELL=/bin/bash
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

# Historial variado: cada línea lleva su número, para ver en la captura qué fila asoma y cuál se recorta.
cat > "$T/historia" <<'SH'
#!/bin/bash
e=$'\033'
for i in $(seq 1 400); do
  case $((i % 8)) in
    0) printf '%s[38;5;%dm%4d%s[0m ┌──────────────┐ %s[48;5;24m fondo azul %s[0m %s[4msubrayado%s[0m\n' "$e" $((i % 200 + 20)) "$i" "$e" "$e" "$e" "$e" "$e" ;;
    1) printf '%s[38;5;%dm%4d%s[0m │ caja %-7s │ 日本語のテキスト 🚀 ok\n' "$e" $((i % 200 + 20)) "$i" "$e" "$i" ;;
    2) printf '%s[38;5;%dm%4d%s[0m └──────────────┘ %s[7m inverso %s[0m %s[1mnegrita%s[0m %s[2mtenue%s[0m\n' "$e" $((i % 200 + 20)) "$i" "$e" "$e" "$e" "$e" "$e" "$e" "$e" ;;
    3) printf '%s[38;5;%dm%4d%s[0m %s[42m%-40s%s[0m barra\n' "$e" $((i % 200 + 20)) "$i" "$e" "$e" "" "$e" ;;
    *) printf '%s[38;5;%dm%4d%s[0m linea %d del historial con texto normal para leer: el veloz murciélago hindú\n' "$e" $((i % 200 + 20)) "$i" "$e" "$i" ;;
  esac
done
exec cat
SH
chmod +x "$T/historia"
"$G" spawn historia --cwd "$T/h" -- "$T/historia" >/dev/null
# Salida en vivo: una línea numerada cada 0,3 s.
"$G" spawn vivo --cwd "$T/h" -- bash --norc -c 'for i in $(seq 1 100000); do echo "vivo $i · $(date +%T.%N | cut -c1-12)"; sleep 0.3; done' >/dev/null
sleep 2
: > "$T/ordenes"
GALGO_BIN="$G" GALGO_GUI_ORDENES="$T/ordenes" "$GUI" > "$T/gui.log" 2>&1 & P=$!
sleep 5
orden "ventana 1100 760"; orden "tema calido-ambar"; orden "enfocar historia"; sleep 2.5
orden "desplazar-a 40"; foto 1-fila-entera-oscuro 2
orden "desplazar-a 40.5"; foto 2-media-fila-oscuro 1.5
orden "desplazar-a 40.25"; foto 3-cuarto-de-fila-oscuro 1.5
orden "tema catppuccin-latte"; orden "desplazar-a 40.5"; foto 4-media-fila-claro 2
orden "desplazar-a 40"; foto 5-fila-entera-claro 1.5
orden "tema calido-ambar"; orden "enfocar vivo"; sleep 4
orden "desplazar-a 20.5"; foto 6-vivo-desplazado 1
foto 7-vivo-desplazado-3s-despues 3
orden "tecla enter"; foto 8-vivo-al-final 1.5
grep '^pruebas: desplazado' "$T/gui.log" | sed 's/^/  /'
kill "$P" 2>/dev/null; wait "$P" 2>/dev/null; P=""
