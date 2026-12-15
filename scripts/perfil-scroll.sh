#!/bin/bash
# Scroll de 10.000 líneas de historial con la rueda durante S segundos: vistas por segundo, bloqueos del hilo de la UI
# (latido máximo), CPU de la GUI. Daemon y GUI aislados. Variables de entorno de la GUI (p. ej. ICED_PRESENT_MODE) se pasan.
# Uso: [VENTANA="ANCHO ALTO"] scripts/perfil-scroll.sh <galgo-gui> <etiqueta> [segundos]
#   VENTANA fija el tamaño de la ventana (lógico) antes de medir.
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
GUI=${1:?uso: perfil-scroll.sh <galgo-gui> <etiqueta> [segundos]}; ETQ=${2:?falta la etiqueta}; S=${3:-7}
G="${CARGO_TARGET_DIR:-$ROOT/target}/release/galgo"
T=$(mktemp -d /tmp/gs.XXXXXX); chmod 700 "$T"; mkdir -p "$T/h"
export GALGO_SOCKET="$T/g.sock" HOME="$T/h"; unset GALGO_PANE
M="$T/medir.jsonl"; O="$T/ordenes.1"; : > "$O"
GP=""
trap '[ -n "$GP" ] && kill "$GP" 2>/dev/null; "$G" stop >/dev/null 2>&1; rm -rf "$T"' EXIT
"$G" spawn hist --cwd "$T" -- sh -c 'seq -f "linea %g del historial con algo de texto para que se vea" 1 10000; exec cat' >/dev/null
sleep 4
env GALGO_BIN="$G" GALGO_GUI_MEDIR="$M" GALGO_GUI_ORDENES="$O" "$GUI" > "$T/gui.log" 2>&1 &
GP=$!
sleep 9
[ -n "${VENTANA:-}" ] && echo "ventana $VENTANA" >> "$O" && sleep 2
echo "enfocar hist" >> "$O"; sleep 2
cpu() { ps -o time= -p "$1" 2>/dev/null | python3 -c 'import sys
t=sys.stdin.read().strip()
s=0
for x in ([float(v) for v in t.replace("-",":").split(":")] if t else [0]): s=s*60+x
print(s)'; }
c0=$(cpu $GP); t0=$(python3 -c 'import time;print(time.time())')
echo "desplazar $S" >> "$O"; sleep $((S + 1))
c1=$(cpu $GP); t1=$(python3 -c 'import time;print(time.time())')
python3 - "$M" "$ETQ" "$t0" "$t1" "$c0" "$c1" <<'PY'
import json, sys
ruta, etq, t0, t1, c0, c1 = sys.argv[1], sys.argv[2], *map(float, sys.argv[3:])
ls = [json.loads(l) for l in open(ruta) if l.strip()]
ls = [l for l in ls if t0 <= l["unix"] <= t1]
dur = max(t1 - t0, 1)
mx = lambda k: max([l.get(k, 0) for l in ls] or [0])
g = sorted(x for l in ls for x in l.get("gestos", []))
gp = lambda q: round(g[min(len(g) - 1, int(q * len(g)))], 1) if g else None
print(f"{etq}: gesto→fotograma n={len(g)} p50={gp(.5)} p95={gp(.95)} max={gp(1.0)} ms")
print(f"{etq}: vistas/s={sum(l['vistas'] for l in ls)/dur:.1f} latido_max_ms={mx('latido_max_ms'):.1f} "
      f"update_max_ms={mx('max_update_ms'):.1f} view_max_ms={mx('max_view_ms'):.1f} lentos={sum(l.get('lentos', 0) for l in ls)} "
      f"cpu_gui={(c1-c0)/dur*100:.1f}% filas_rehechas/s={sum(l['filas_rehechas'] for l in ls)/dur:.1f}")
PY
