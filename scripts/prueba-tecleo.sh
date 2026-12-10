#!/bin/bash
# Teclear rápido llega en orden: (1) envíos seguidos al daemon aislado por el socket, como los manda la GUI (letra,
# resto, Enter suelto), a una shell y a un agente falso; (2) la GUI de pruebas teclea líneas con su Enter justo detrás.
# Daemon y GUI aislados (socket y HOME en una carpeta temporal).
#
# Uso: scripts/prueba-tecleo.sh [--sin-compilar]
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TD="${CARGO_TARGET_DIR:-$ROOT/target}"
TG="${GALGO_BANCO_GUI_TARGET:-/tmp/galgo-banco-gui}"
if [ "${1:-}" != "--sin-compilar" ]; then
  (cd "$ROOT" && cargo build --release -q -p galgo-cli -p galgo-daemon --features galgo-daemon/pruebas) || exit 1
  (cd "$ROOT/crates/galgo-gui" && CARGO_TARGET_DIR="$TG" cargo build --release -q --features pruebas) || exit 1
fi
G="$TD/release/galgo"; GUI="$TG/release/galgo-gui"
[ -x "$G" ] && [ -x "$GUI" ] || { echo "faltan binarios"; exit 1; }
T=$(mktemp -d /tmp/gt.XXXXXX); chmod 700 "$T"; mkdir -p "$T/h" "$T/bin"
export GALGO_SOCKET="$T/g.sock" HOME="$T/h" SHELL=/bin/bash PATH="$T/bin:$PATH"
unset GALGO_PANE
fallos=0; GUIPID=""
parar() { [ -n "$GUIPID" ] && kill "$GUIPID" 2>/dev/null; "$G" stop >/dev/null 2>&1; rm -rf "$T"; }
trap parar EXIT INT TERM HUP
prueba() { local d="$1"; shift; if "$@"; then echo "ok:    $d"; else echo "FALLA: $d"; fallos=$((fallos + 1)); fi; }
# Agente falso: anota cada línea que recibe.
printf '#!/bin/bash\nwhile IFS= read -r l; do echo "$l" >> "%s/agente.log"; done\n' "$T" > "$T/bin/claude"; chmod +x "$T/bin/claude"
"$G" spawn sh1 --cwd "$T" -- bash --norc -i >/dev/null
"$G" spawn ag1 --cwd "$T" -- claude >/dev/null
sleep 2
"$G" send sh1 "PS1='$ '; exec 2>/dev/null" >/dev/null; sleep 0.5

echo "== 1. al daemon: 20 líneas seguidas, cada una en tres envíos (letra, resto, Enter)"
for panel in sh1 ag1; do
  python3 - "$T/g.sock" "$panel" "$T/$panel.esperado" <<'PY'
import socket, json, sys
sock, panel, esperado = sys.argv[1:]
def req(r):
    s = socket.socket(socket.AF_UNIX); s.connect(sock); s.sendall((json.dumps(r) + "\n").encode())
    out = b""
    while not out.endswith(b"\n"):
        c = s.recv(65536)
        if not c: break
        out += c
    s.close()
lineas = [f"linea{i}" for i in range(20)]
for l in lineas:
    orden = f"echo {l} >> {esperado}.got" if panel == "sh1" else l
    req({"op": "send", "pane": panel, "text": orden[0], "enter": False})
    req({"op": "send", "pane": panel, "text": orden[1:], "enter": False})
    req({"op": "send", "pane": panel, "text": "", "enter": True})
open(esperado, "w").write("".join(l + "\n" for l in lineas))
PY
done
sleep 3
prueba "la shell ejecutó las 20 órdenes, en orden" cmp -s "$T/sh1.esperado" "$T/sh1.esperado.got"
prueba "el agente recibió las 20 líneas, en orden" cmp -s "$T/ag1.esperado" "$T/agente.log"

echo "== 2. desde la GUI de pruebas: líneas tecleadas con su Enter justo detrás"
O="$T/ordenes"; : > "$O"
GALGO_BIN="$G" GALGO_GUI_ORDENES="$O" "$GUI" > "$T/gui.log" 2>&1 & GUIPID=$!
sleep 4
echo "enfocar sh1" >> "$O"; sleep 1.5
# Todo de una vez: el guion lee las órdenes juntas, como teclas que llegan seguidas.
{ for i in 1 2 3 4 5; do echo "texto echo gui$i >> $T/gui.got"; echo "tecla enter"; done; } >> "$O"
sleep 4
printf 'gui%s\n' 1 2 3 4 5 > "$T/gui.esperado"
prueba "la shell ejecutó las 5 líneas tecleadas, en orden" cmp -s "$T/gui.esperado" "$T/gui.got"
[ -f "$T/gui.got" ] && cmp -s "$T/gui.esperado" "$T/gui.got" || { echo "  pantalla:"; "$G" read sh1 | grep -v '^\s*$' | tail -8 | sed 's/^/    /'; }

echo
if [ "$fallos" -eq 0 ]; then echo "TECLEO: todo ok"; else echo "TECLEO: $fallos fallo(s)"; fi
exit "$fallos"
