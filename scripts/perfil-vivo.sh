#!/bin/bash
# Flujo en vivo de un agente que redibuja (como la TUI de claude): un panel enfocado imprime L líneas/s durante S
# segundos. Mide vistas/s (cuántas veces se repinta el panel), CPU de la GUI y de galgod, y gesto→fotograma de las
# vistas (ms). Sirve para comparar el intervalo del flujo en vivo. Daemon y GUI aislados.
# Uso: scripts/perfil-vivo.sh <galgo-gui> <etiqueta> [líneas_por_s=200] [segundos=6]
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
GUI=${1:?uso: perfil-vivo.sh <galgo-gui> <etiqueta> [líneas_por_s] [segundos]}; ETQ=${2:?falta la etiqueta}; L=${3:-200}; S=${4:-6}
G="${CARGO_TARGET_DIR:-$ROOT/target}/release/galgo"
T=$(mktemp -d /tmp/gv.XXXXXX); chmod 700 "$T"; mkdir -p "$T/h"
export GALGO_SOCKET="$T/g.sock" HOME="$T/h"; unset GALGO_PANE
M="$T/medir.jsonl"; O="$T/ordenes.1"; : > "$O"
GP=""
trap '[ -n "$GP" ] && kill "$GP" 2>/dev/null; "$G" stop >/dev/null 2>&1; rm -rf "$T"' EXIT
"$G" spawn otro --cwd "$T" -- sh -c 'seq -f "otro %g" 1 100000; exec cat' >/dev/null
"$G" spawn agente --cwd "$T" -- python3 -c "import sys,time
i=0
while True:
    i+=1; sys.stdout.write(f'\033[2J\033[H'+''.join(f'linea {i} {k} agente redibuja su TUI\n' for k in range(24))); sys.stdout.flush(); time.sleep(1.0/$L)" >/dev/null
sleep 3
env GALGO_BIN="$G" GALGO_GUI_MEDIR="$M" GALGO_GUI_ORDENES="$O" "$GUI" > "$T/gui.log" 2>&1 &
GP=$!
sleep 9
echo "enfocar agente" >> "$O"; sleep 2
cpu() { ps -o time= -p "$1" 2>/dev/null | python3 -c 'import sys
t=sys.stdin.read().strip(); s=0
for x in ([float(v) for v in t.replace("-",":").split(":")] if t else [0]): s=s*60+x
print(s)'; }
c0=$(cpu $GP); t0=$(python3 -c 'import time;print(time.time())')
sleep "$S"
t1=$(python3 -c 'import time;print(time.time())'); c1=$(cpu $GP)
sleep 1.5
python3 - "$M" "$ETQ" "$t0" "$t1" "$c0" "$c1" <<'PY'
import json, sys
ruta, etq, t0, t1, c0, c1 = sys.argv[1], sys.argv[2], float(sys.argv[3]), float(sys.argv[4]), float(sys.argv[5]), float(sys.argv[6])
ls = [json.loads(l) for l in open(ruta) if l.strip()]
ls = [l for l in ls if t0 <= l["unix"] <= t1 + 1]
dur = max(t1 - t0, 1)
g = sorted(x for l in ls for x in l.get("gestos", []))
pct = lambda q: round(g[min(len(g) - 1, int(q * len(g)))], 1) if g else None
print(f"{etq}: cpu_gui={(c1-c0)/dur*100:.1f}% filas_rehechas/s={sum(l['filas_rehechas'] for l in ls)/dur:.1f} "
      f"fotograma_ms p50={pct(.5)} p95={pct(.95)} | latido_max={max([l['latido_max_ms'] for l in ls] or [0]):.1f}")
PY
