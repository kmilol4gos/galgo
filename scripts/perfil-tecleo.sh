#!/bin/bash
# Tecleo rápido en un panel: N teclas separadas P s; latencia tecla → vista (la mide la GUI) y CPU de la GUI.
# Daemon y GUI aislados (socket y HOME en una carpeta temporal). Requiere el banco compilado (scripts/banco.sh).
# Uso: scripts/perfil-tecleo.sh <galgo-gui> <etiqueta> <separacion_s> [paneles_con_salida]
#   p. ej.: scripts/perfil-tecleo.sh /tmp/galgo-banco-gui/release/galgo-gui "rapido" 0.06 5
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
GUI=${1:?uso: perfil-tecleo.sh <galgo-gui> <etiqueta> <separacion_s> [paneles]}; ETQ=${2:?falta la etiqueta}; SEP=${3:?falta la separación}; CARGA=${4:-0}
G="${CARGO_TARGET_DIR:-$ROOT/target}/release/galgo"
T=$(mktemp -d /tmp/gq.XXXXXX); chmod 700 "$T"; mkdir -p "$T/h"
export GALGO_SOCKET="$T/g.sock" HOME="$T/h" SHELL=/bin/bash; unset GALGO_PANE
M="$T/medir.jsonl"; O="$T/ordenes.1"; : > "$O"
GP=""
trap '[ -n "$GP" ] && kill "$GP" 2>/dev/null; "$G" stop >/dev/null 2>&1; rm -rf "$T"' EXIT
"$G" spawn p0 --cwd "$T" -- bash --norc >/dev/null; sleep 2
for i in $(seq 1 "$CARGA"); do
  "$G" spawn "c$i" --cwd "$T" -- python3 -c 'import sys,time
i=0
while True:
    i+=1; sys.stdout.write(f"salida {i} "+"x"*60+"\n"); sys.stdout.flush(); time.sleep(0.05)' >/dev/null
done
sleep 2
env GALGO_BIN="$G" GALGO_GUI_MEDIR="$M" GALGO_GUI_ORDENES="$O" "$GUI" > "$T/gui.log" 2>&1 &
GP=$!
sleep 9
echo "enfocar p0" >> "$O"; sleep 2
for _ in $(seq 1 40); do echo "tecla a" >> "$O"; sleep "$SEP"; done
sleep 1.5
python3 - "$M" "$ETQ" <<'PY'
import json, sys
ls = [json.loads(l) for l in open(sys.argv[1]) if l.strip()]
lat = sorted(x for l in ls for x in l["latencias"])
def pct(p): return round(lat[min(len(lat) - 1, int(p * len(lat)))], 1) if lat else None
print(sys.argv[2], "n=", len(lat), "p50=", pct(0.5), "p95=", pct(0.95), "latido_max=", max([l["latido_max_ms"] for l in ls] or [0]))
PY
