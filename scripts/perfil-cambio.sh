#!/bin/bash
# Cambio de panel entre 8 paneles con salida: cada cambio, desde que se enfoca el panel hasta la primera vista con su
# texto (ms; p50/p95/máx), más bloqueos del hilo de la UI (latido) y CPU de la GUI. Daemon y GUI aislados.
# Uso: scripts/perfil-cambio.sh <galgo-gui> <etiqueta> [rondas]
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
GUI=${1:?uso: perfil-cambio.sh <galgo-gui> <etiqueta> [rondas]}; ETQ=${2:?falta la etiqueta}; R=${3:-3}
G="${CARGO_TARGET_DIR:-$ROOT/target}/release/galgo"
T=$(mktemp -d /tmp/gc.XXXXXX); chmod 700 "$T"; mkdir -p "$T/h"
export GALGO_SOCKET="$T/g.sock" HOME="$T/h"; unset GALGO_PANE
M="$T/medir.jsonl"; O="$T/ordenes.1"; : > "$O"
GP=""
trap '[ -n "$GP" ] && kill "$GP" 2>/dev/null; "$G" stop >/dev/null 2>&1; rm -rf "$T"' EXIT
for i in $(seq 0 7); do
  "$G" spawn "p$i" --cwd "$T" -- sh -c "seq -f 'panel $i linea %g con algo de texto' 1 400; exec cat" >/dev/null
done
sleep 4
env GALGO_BIN="$G" GALGO_GUI_MEDIR="$M" GALGO_GUI_ORDENES="$O" "$GUI" > "$T/gui.log" 2>&1 &
GP=$!
sleep 9
echo "latido on" >> "$O"
for _ in $(seq 1 "$R"); do for i in 0 1 2 3 4 5 6 7; do echo "panel $i" >> "$O"; sleep 0.3; done; done
echo "latido off" >> "$O"; sleep 2
python3 - "$M" "$ETQ" <<'PY'
import json, sys
ls = [json.loads(l) for l in open(sys.argv[1]) if l.strip()]
c = sorted(x for l in ls for x in l.get("cambios", []))
pct = lambda p: round(c[min(len(c) - 1, int(p * len(c)))], 1) if c else None
mx = lambda k: max([l.get(k, 0) for l in ls] or [0])
print(f"{sys.argv[2]}: cambios n={len(c)} p50={pct(.5)} p95={pct(.95)} max={pct(1.0)} ms | "
      f"latido_max={mx('latido_max_ms'):.1f} update_max={mx('max_update_ms'):.1f} view_max={mx('max_view_ms'):.1f}")
PY
