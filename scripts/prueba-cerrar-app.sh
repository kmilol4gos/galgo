#!/bin/bash
# Recorrido real con la app aislada (GUI de pruebas, que ignora el teclado real): abrir, crear paneles con agentes falsos
# que trabajan, cerrar la app y abrirla de nuevo: todo igual, y los agentes siguieron trabajando con la app cerrada.
# Dos cierres: `salir` (lo mismo que ⌘Q o la X de la ventana) y SIGTERM (lo que manda loginwindow). Sin servicio de
# launchd (primer arranque): el daemon lo lanza la app. Nada toca ~/.galgo: HOME y socket van a una carpeta temporal.
#
# Uso: scripts/prueba-cerrar-app.sh [--sin-compilar]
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

T=$(mktemp -d /tmp/gc.XXXXXX); chmod 700 "$T"; mkdir -p "$T/h" "$T/bin" "$T/equipo" "$T/otro"
export GALGO_SOCKET="$T/g.sock" HOME="$T/h" SHELL=/bin/bash PATH="$T/bin:$PATH"
unset GALGO_PANE
fallos=0; N=0; GUIPID=""
parar() { [ -n "$GUIPID" ] && kill "$GUIPID" 2>/dev/null; "$G" stop >/dev/null 2>&1; }
trap parar EXIT INT TERM HUP
prueba() { local d="$1"; shift; if "$@"; then echo "ok:    $d"; else echo "FALLA: $d"; fallos=$((fallos + 1)); fi; }
abrir_gui() {
  N=$((N + 1)); O="$T/ordenes.$N"; : > "$O"
  env GALGO_BIN="$G" GALGO_GUI_MEDIR="$T/medir.$N.jsonl" GALGO_GUI_ORDENES="$O" "$GUI" > "$T/gui.$N.log" 2>&1 &
  GUIPID=$!
}
orden() { echo "$*" >> "$O"; }
daemon_pid() { for p in $(lsof -t "$T/g.sock" 2>/dev/null); do ps -o comm= -p "$p" | grep -q galgod && { echo "$p"; return; }; done; }
paneles() { "$G" ls --json | python3 -c 'import json,sys; print(" ".join(sorted(f"{p["id"]}:{p["name"]}:{p["status"]}" for p in json.load(sys.stdin))))'; }
lineas() { local n; n=$(wc -l < "$1" 2>/dev/null | tr -d ' '); echo "${n:-0}"; }
crece() { local a=$1 f=$2 min=$3; [ "$(lineas "$f")" -ge $((a + min)) ]; }

# Agente falso: trabaja sin parar (una línea por segundo en pantalla y en su registro), como un Claude a mitad de tarea.
cat > "$T/bin/claude" <<'EOF'
#!/bin/bash
i=0
while :; do i=$((i + 1)); echo "paso $i de la tarea larga"; echo "$i" >> "$REGISTRO"; sleep 1; done
EOF
chmod +x "$T/bin/claude"

echo "prueba en $T"
"$G" spawn ag1 --workspace equipo --cwd "$T/equipo" -- env REGISTRO="$T/ag1.log" claude >/dev/null || exit 1
"$G" spawn ag2 --workspace otro --cwd "$T/otro" -- env REGISTRO="$T/ag2.log" claude >/dev/null || exit 1
abrir_gui; sleep 4
# Una terminal creada desde la app (⌘T) con un trabajo propio.
orden "tecla cmd+t"; sleep 3
# El trabajo se le da con `galgo send`: el texto que teclea la GUI de pruebas llega a veces desordenado (fallo aparte).
"$G" send shell "while :; do date +%s >> $T/shell.log; sleep 1; done" >/dev/null; sleep 3
prueba "la app está abierta con sus paneles" kill -0 "$GUIPID"
D1=$(daemon_pid); L1=$(paneles)
echo "  paneles: $L1"
prueba "hay 3 paneles (2 agentes y la terminal de ⌘T)" [ "$(echo "$L1" | wc -w | tr -d ' ')" = 3 ]
prueba "la terminal de ⌘T trabaja" crece 0 "$T/shell.log" 1

cerrar_y_volver() { # cerrar_y_volver <cómo> <orden de cierre>
  local como=$1; shift
  echo "== cerrar la app ($como) y abrirla"
  local a1 a2 s
  a1=$(lineas "$T/ag1.log"); a2=$(lineas "$T/ag2.log"); s=$(lineas "$T/shell.log")
  "$@"
  for _ in $(seq 1 50); do kill -0 "$GUIPID" 2>/dev/null || break; sleep 0.1; done
  prueba "la app se cerró ($como)" bash -c "! kill -0 $GUIPID 2>/dev/null"
  GUIPID=""
  sleep 6
  prueba "el daemon sigue (mismo proceso)" [ "$(daemon_pid)" = "$D1" ]
  prueba "los mismos paneles, vivos" [ "$(paneles)" = "$L1" ]
  prueba "los agentes siguieron trabajando con la app cerrada" bash -c "[ \$(wc -l < $T/ag1.log) -ge $((a1 + 5)) ] && [ \$(wc -l < $T/ag2.log) -ge $((a2 + 5)) ]"
  prueba "la terminal de ⌘T también" crece "$s" "$T/shell.log" 5
  abrir_gui; sleep 5
  prueba "la app vuelve a abrirse" kill -0 "$GUIPID"
  prueba "no relanzó ni duplicó paneles" [ "$(paneles)" = "$L1" ]
  prueba "la pantalla del agente muestra su trabajo reciente" bash -c "'$G' read ag1 | grep -q \"paso \$(wc -l < $T/ag1.log | tr -d ' ')\\|paso \$((\$(wc -l < $T/ag1.log) - 1))\""
  local m="$T/medir.$N.jsonl"
  prueba "al abrir, la terminal no se queda vacía" python3 -c "
import json,sys
ls=[json.loads(l) for l in open('$m') if l.strip()]
sys.exit(0 if ls and ls[-1]['vacio_ms']==0 else 1)"
}
cerrar_y_volver "⌘Q / la X: PedirSalida" orden salir
cerrar_y_volver "SIGTERM, como loginwindow" kill -TERM "$GUIPID"

echo
if [ "$fallos" -eq 0 ]; then echo "CERRAR LA APP: todo ok"; else echo "CERRAR LA APP: $fallos fallo(s) (ver $T)"; fi
exit "$fallos"
