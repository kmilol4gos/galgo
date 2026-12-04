#!/bin/bash
# Banco de rendimiento reproducible: daemon y GUI aislados (socket corto en /tmp, HOME aparte), una sola ventana de
# pruebas para casi todo (roba el foco: ciérrala si la ves) y dos más para el arranque.
#
# Uso: scripts/banco.sh <salida.json> [--sin-compilar]
# Deja en <salida.json> las cifras y las imprime como tabla. Mide:
#   1. CPU y memoria en reposo (GUI y daemon) con 1 y con 8 paneles.
#   2. CPU con un panel imprimiendo 20, 200 y 2000 líneas/s (y bytes/s daemon → GUI).
#   3. Latencia tecla → vista con su eco (aprox. de tecla → píxel: falta el dibujado de ese cuadro).
#   4. Arranque hasta el primer pintado con contenido, con 8 paneles restaurados.
#   5. Desplazamiento por 10.000 líneas de historial: vistas por segundo y bloqueos del hilo de la UI.
#   6. Cambio de panel entre 8: bloqueos del hilo de la UI (latido) y vistas de más de 16 ms.
# CPU: tiempo de CPU acumulado (ps) en la ventana de medida / duración. Memoria: RSS al final de la ventana.
set -u
SALIDA="${1:?uso: banco.sh <salida.json> [--sin-compilar]}"
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TD="${CARGO_TARGET_DIR:-$ROOT/target}"
TG="${GALGO_BANCO_GUI_TARGET:-/tmp/galgo-banco-gui}"
if [ "${2:-}" != "--sin-compilar" ]; then
  (cd "$ROOT" && cargo build --release -q -p galgo-cli -p galgo-daemon --features galgo-daemon/pruebas) || exit 1
  (cd "$ROOT/crates/galgo-gui" && CARGO_TARGET_DIR="$TG" cargo build --release -q --features pruebas) || exit 1
fi
G="$TD/release/galgo"; GUI="$TG/release/galgo-gui"
[ -x "$G" ] && [ -x "$TD/release/galgod" ] && [ -x "$GUI" ] || { echo "faltan binarios"; exit 1; }

T=$(mktemp -d /tmp/gb.XXXXXX); chmod 700 "$T"; mkdir -p "$T/h"
export GALGO_SOCKET="$T/g.sock" HOME="$T/h"
unset GALGO_PANE
M="$T/medir.jsonl"; R="$T/res"; : > "$R"; N=0
GUIPID=""
parar() {
  [ -n "$GUIPID" ] && kill "$GUIPID" 2>/dev/null && wait "$GUIPID" 2>/dev/null
  "$G" stop >/dev/null 2>&1
}
trap parar EXIT INT TERM HUP

cpu() { ps -o time= -p "$1" 2>/dev/null | python3 -c 'import sys
t=sys.stdin.read().strip()
if not t: print(0); sys.exit()
p=[float(x) for x in t.replace("-",":").split(":")]
s=0
for x in p: s=s*60+x
print(s)'; }
rss_mb() { ps -o rss= -p "$1" 2>/dev/null | awk '{printf "%.1f", $1/1024}'; }
daemon_pid() { for p in $(lsof -t "$T/g.sock" 2>/dev/null); do ps -o comm= -p "$p" | grep -q galgod && { echo "$p"; return; }; done; }
orden() { echo "$*" >> "$O"; }
anota() { echo "$1=$2" >> "$R"; echo "  $1 = $2"; }
# ventana NOMBRE SEGUNDOS: CPU (%) de GUI y daemon, RSS (MB) y las medidas de la GUI en esa ventana.
ventana() {
  local n=$1 s=$2 g0 d0 g1 d1 t0 t1
  g0=$(cpu "$GUIPID"); d0=$(cpu "$DPID"); t0=$(python3 -c 'import time; print(time.time())')
  sleep "$s"
  g1=$(cpu "$GUIPID"); d1=$(cpu "$DPID"); t1=$(python3 -c 'import time; print(time.time())')
  anota "$n.cpu_gui" "$(python3 -c "print(round(($g1-$g0)/($t1-$t0)*100,1))")"
  anota "$n.cpu_daemon" "$(python3 -c "print(round(($d1-$d0)/($t1-$t0)*100,1))")"
  anota "$n.rss_gui_mb" "$(rss_mb "$GUIPID")"
  anota "$n.rss_daemon_mb" "$(rss_mb "$DPID")"
  python3 - "$M" "$t0" "$t1" "$n" >> "$R" <<'PY'
import json, sys
ruta, t0, t1, n = sys.argv[1], float(sys.argv[2]), float(sys.argv[3]), sys.argv[4]
ls = [json.loads(l) for l in open(ruta) if l.strip()]
ls = [l for l in ls if t0 + 0.5 <= l["unix"] <= t1 + 0.5]
seg = max(len(ls), 1)
lat = sorted(x for l in ls for x in l["latencias"])
def pct(p): return round(lat[min(len(lat) - 1, int(p * len(lat)))], 1) if lat else None
out = {
  "vistas_s": round(sum(l["vistas"] for l in ls) / seg, 1),
  "bytes_s": round(sum(l["bytes"] for l in ls) / seg),
  "lentos": sum(l["lentos"] for l in ls),
  "max_vista_ms": max([l["max_view_ms"] for l in ls] or [0]),
  "max_update_ms": max([l["max_update_ms"] for l in ls] or [0]),
  "latido_max_ms": max([l["latido_max_ms"] for l in ls] or [0]),
  "filas_rehechas_s": round(sum(l["filas_rehechas"] for l in ls) / seg, 1),
  "latencia_p50_ms": pct(0.5), "latencia_p95_ms": pct(0.95), "latencias_n": len(lat),
}
for k, v in out.items():
    print(f"{n}.{k}={v}")
PY
  grep "^$n\.\(vistas_s\|bytes_s\|lentos\|latido_max_ms\|latencia_p50_ms\|filas_rehechas_s\)=" "$R" | sed 's/^/  /'
}
abrir_gui() { # extra env. Cada apertura con su archivo de órdenes y su log (una ventana nueva no repite las de otra).
  N=$((N + 1)); O="$T/ordenes.$N"; : > "$O"; LOG="$T/gui.$N.log"
  env "$@" GALGO_BIN="$G" GALGO_GUI_MEDIR="$M" GALGO_GUI_ORDENES="$O" "$GUI" > "$LOG" 2>&1 &
  GUIPID=$!
}
viva() { kill -0 "$GUIPID" 2>/dev/null || { echo "  LA GUI SE CERRÓ (ver $LOG)"; tail -5 "$LOG"; }; }

# Programa que imprime N líneas/s (líneas distintas, ~70 caracteres, como la salida de un test o de un compilador).
cat > "$T/imprime.py" <<'PY'
import sys, time
n = int(sys.argv[1]); i = 0; t0 = time.time()
while True:
    debe = int((time.time() - t0) * n)
    while i < debe:
        i += 1
        sys.stdout.write(f"test modulo_{i % 97}::caso_{i} ... ok ({i * 7 % 1000} ms) {'x' * (i % 13)}\n")
    sys.stdout.flush()
    time.sleep(0.005)
PY

echo "banco en $T"
"$G" spawn p0 --cwd "$T" -- bash --norc >/dev/null || exit 1
DPID=$(daemon_pid); [ -n "$DPID" ] || { echo "sin daemon"; exit 1; }
abrir_gui; sleep 10
echo "1. reposo con 1 panel"; ventana reposo1 20
for i in 1 2 3 4 5 6 7; do "$G" spawn p$i --cwd "$T" -- bash --norc >/dev/null; done; sleep 6
echo "1b. reposo con 8 paneles"; ventana reposo8 20
echo "6. cambio de panel entre 8 (latido activo)"
orden "latido on"; ( for k in 1 2 3; do for i in 0 1 2 3 4 5 6 7; do orden "panel $i"; sleep 0.3; done; done ) & H=$!; sleep 0.2
ventana cambio 8; wait "$H"; orden "latido off"; viva
for i in 1 2 3 4 5 6 7; do "$G" kill p$i --remove >/dev/null 2>&1; done; sleep 2; viva
for n in 20 200 2000; do
  echo "2. un panel imprimiendo $n líneas/s"
  "$G" spawn imp$n --cwd "$T" -- python3 "$T/imprime.py" $n >/dev/null; orden "enfocar imp$n"; sleep 5
  ventana imprime$n 15; viva
  "$G" kill imp$n --remove >/dev/null 2>&1; sleep 2
done
echo "3. latencia tecla → vista (bash, 30 teclas)"
orden "enfocar p0"; sleep 2
( for k in $(seq 1 30); do orden "tecla a"; sleep 0.35; done ) & H=$!; sleep 0.1
ventana latencia 11; wait "$H"; orden "tecla ctrl+u"; sleep 1; viva
echo "5. desplazamiento por 10.000 líneas de historial"
"$G" spawn hist --cwd "$T" -- sh -c 'seq -f "linea %g del historial con algo de texto para que se vea" 1 10000; exec cat' >/dev/null
sleep 4; orden "enfocar hist"; sleep 2
orden "desplazar 8"; sleep 0.3
ventana desplazar 7
kill "$GUIPID" 2>/dev/null; wait "$GUIPID" 2>/dev/null; GUIPID=""
"$G" kill hist --remove >/dev/null 2>&1

echo "4. arranque con 8 paneles restaurados (2 aperturas)"
for i in 1 2 3 4 5 6 7; do "$G" spawn p$i --cwd "$T" -- bash --norc >/dev/null; done; sleep 2
for k in 1 2; do
  abrir_gui GALGO_TRACE_STARTUP=1; sleep 9
  v=$(grep 'primer pintado con contenido del panel' "$LOG" | awk '{print $2}')
  anota "arranque.$k.primer_pintado_ms" "${v:-n/a}"
  kill "$GUIPID" 2>/dev/null; wait "$GUIPID" 2>/dev/null; GUIPID=""
done

python3 - "$R" "$SALIDA" <<'PY'
import json, sys
d = {}
for l in open(sys.argv[1]):
    k, _, v = l.strip().partition("=")
    try: v = float(v)
    except ValueError: pass
    d[k] = v
json.dump(d, open(sys.argv[2], "w"), indent=1, sort_keys=True)
print("cifras en", sys.argv[2])
PY
