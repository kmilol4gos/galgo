#!/bin/bash
# Prueba de resistencia: 8 agentes falsos (orquestados, con hooks de Claude) imprimen sin parar y se encargan tareas en
# corro (cada uno delega al siguiente y cierra las suyas), con la GUI de pruebas abierta. Daemon y GUI aislados.
#
# Uso: scripts/resistencia.sh <segundos> <informe.txt> [--sin-gui] [--sin-compilar]
#   CI: scripts/resistencia.sh 300 /tmp/r.txt      larga: scripts/resistencia.sh 3600 /tmp/r.txt
# Cada 10 s anota RSS y CPU de daemon y GUI, tareas y si el daemon responde. Falla (código 1) si algo se cae, el daemon
# deja de responder (> 3 s), las tareas dejan de circular en el último tercio, o la memoria del último tercio supera en más de un 20 % (y 15 MB) a la del primero.
set -u
DUR="${1:?uso: resistencia.sh <segundos> <informe> [--sin-gui] [--sin-compilar]}"; INF="${2:?falta el informe}"
SIN_GUI=0; COMPILAR=1
for a in "${@:3}"; do case "$a" in --sin-gui) SIN_GUI=1 ;; --sin-compilar) COMPILAR=0 ;; esac; done
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TD="${CARGO_TARGET_DIR:-$ROOT/target}"; TG="${GALGO_BANCO_GUI_TARGET:-/tmp/galgo-banco-gui}"
if [ $COMPILAR = 1 ]; then
  (cd "$ROOT" && cargo build --release -q -p galgo-cli -p galgo-daemon --features galgo-daemon/pruebas) || exit 1
  [ $SIN_GUI = 1 ] || (cd "$ROOT/crates/galgo-gui" && CARGO_TARGET_DIR="$TG" cargo build --release -q --features pruebas) || exit 1
fi
G="$TD/release/galgo"; GUI="$TG/release/galgo-gui"
T=$(mktemp -d /tmp/gr.XXXXXX); chmod 700 "$T"; mkdir -p "$T/h" "$T/bin"
export GALGO_SOCKET="$T/g.sock" HOME="$T/h" PATH="$T/bin:$(dirname "$G"):$PATH"; unset GALGO_PANE
GUIPID=""
parar() { [ -n "$GUIPID" ] && kill "$GUIPID" 2>/dev/null; "$G" stop >/dev/null 2>&1; }
trap parar EXIT INT TERM HUP
# Agente falso: un shell que ejecuta lo que se le escribe (como en e2e.sh).
printf '#!/bin/sh\nwhile IFS= read -r l; do eval "$l"; done\n' > "$T/bin/claude"; chmod +x "$T/bin/claude"
# Bucle de cada agente (en segundo plano dentro de su panel: el agente falso sigue leyendo lo que se le entrega):
# imprime ~20 líneas/s; cada INTERVALO s delega una tarea al siguiente y cierra las que le encargaron con
# `galgo task done`. El daemon admite 20 delegaciones por remitente y hora (anti-bucles): el intervalo reparte unas 18
# por agente a lo largo de la prueba (mínimo 5 s), así las tareas circulan hasta el final.
cat > "$T/agente.sh" <<'EOF'
yo=$1; otro=$2; intervalo=$3; i=0; ultima=$(date +%s)
printf '{"hook_event_name":"SessionStart","session_id":"0f8c3a1e-2b4d-4c5e-9a7f-00000000000%s"}\n' "$yo" | galgo hook claude >/dev/null 2>&1
while :; do
  i=$((i + 1))
  printf 'ag%s línea %d \033[3%dm%s\033[0m resultado intermedio de prueba\n' "$yo" "$i" $((i % 7 + 1)) "$(date +%s)"
  ahora=$(date +%s)
  if [ $((ahora - ultima)) -ge "$intervalo" ]; then
    ultima=$ahora
    galgo delegate "$otro" "true tarea $i de ag$yo" >/dev/null 2>&1
    for id in $(galgo tasks 2>/dev/null | grep -E "→ ag$yo \[(pendiente|iniciando|en curso)" | grep -o '^#[0-9]*' | tr -d '#'); do
      galgo task done "$id" "hecha por ag$yo" >/dev/null 2>&1
    done
  fi
  sleep 0.05
done
EOF
for n in 1 2 3 4 5 6 7 8; do
  "$G" spawn "ag$n" --orquestador --workspace resistencia --cwd "$T" -- claude >/dev/null || { echo "no se creó ag$n"; exit 1; }
done
sleep 1
INTERVALO=$(( DUR / 18 )); [ "$INTERVALO" -lt 5 ] && INTERVALO=5
for n in 1 2 3 4 5 6 7 8; do "$G" send "ag$n" "sh $T/agente.sh $n ag$(( n % 8 + 1 )) $INTERVALO &" >/dev/null; done
DPID=$(for p in $(lsof -t "$T/g.sock" 2>/dev/null); do ps -o comm= -p "$p" | grep -q galgod && echo "$p"; done | head -1)
if [ $SIN_GUI = 0 ]; then
  GALGO_BIN="$G" GALGO_GUI_MEDIR="$T/medir.jsonl" "$GUI" > "$T/gui.log" 2>&1 & GUIPID=$!
fi
echo "resistencia en $T: ${DUR}s, daemon $DPID, GUI ${GUIPID:-no}" | tee "$INF"
echo "seg rss_daemon_mb rss_gui_mb cpu_daemon_s cpu_gui_s tareas_creadas resp_ms" >> "$INF"
cpu() { [ -z "$1" ] && { echo 0; return; }; ps -o time= -p "$1" 2>/dev/null | tr -d ' ' | awk -F: '{ s = 0; for (i = 1; i <= NF; i++) s = s * 60 + $i; print s + 0 }'; }
rss() { [ -z "$1" ] && { echo 0; return; }; ps -o rss= -p "$1" 2>/dev/null | awk '{printf "%.1f", $1/1024}'; }
FALLO=""; t0=$(date +%s)
while :; do
  sleep 10
  s=$(( $(date +%s) - t0 ))
  a=$(python3 -c 'import time; print(time.time())')
  tareas=$(python3 -c 'import subprocess,sys
import re
try: print(max([int(x) for x in re.findall(rb"^#([0-9]+) ", subprocess.run(sys.argv[1:], capture_output=True, timeout=3).stdout, re.M)] or [0]))
except subprocess.TimeoutExpired: print(-1)' "$G" tasks --all)
  r=$(python3 -c "import time; print(int((time.time()-$a)*1000))")
  kill -0 "$DPID" 2>/dev/null || FALLO="el daemon se cayó a los ${s}s"
  [ -n "$GUIPID" ] && { kill -0 "$GUIPID" 2>/dev/null || FALLO="la GUI se cayó a los ${s}s"; }
  [ "$r" -gt 3000 ] && FALLO="el daemon tardó ${r} ms en responder a los ${s}s"
  echo "$s $(rss "$DPID") $(rss "$GUIPID") $(cpu "$DPID") $(cpu "$GUIPID") $tareas $r" >> "$INF"
  [ -n "$FALLO" ] && break
  [ "$s" -ge "$DUR" ] && break
done
vivos=$("$G" ls 2>/dev/null | grep -c ' ag[0-9] ')
python3 - "$INF" "$FALLO" "$vivos" "$T" <<'PY' | tee -a "$INF"
import sys
inf, fallo, vivos, t = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4]
filas = [l.split() for l in open(inf) if l[:1].isdigit()]
filas = [[float(x) for x in f] for f in filas if len(f) == 7]
n = len(filas)
if n >= 6:
    tercio = n // 3
    def media(c, fs): return sum(f[c] for f in fs) / len(fs)
    for c, nombre in ((1, "daemon"), (2, "GUI")):
        a, b = media(c, filas[:tercio]), media(c, filas[-tercio:])
        if a == 0: continue
        crece = b > a * 1.2 and b - a > 15
        print(f"memoria {nombre}: primer tercio {a:.1f} MB, último {b:.1f} MB ({(b - a) / a * 100:+.1f} %){' CRECE' if crece else ''}")
        if crece and not fallo: fallo = f"la memoria de {nombre} crece"
    dur = filas[-1][0] - filas[0][0] or 1
    print(f"CPU media: daemon {(filas[-1][3] - filas[0][3]) / dur * 100:.1f} %, GUI {(filas[-1][4] - filas[0][4]) / dur * 100:.1f} %")
    print(f"respuesta del daemon: máx {max(f[6] for f in filas):.0f} ms; tareas creadas: {filas[-1][5]:.0f} (el daemon guarda las 200 últimas cerradas)")
    if filas[-1][5] <= filas[2 * n // 3][5] and not fallo: fallo = "las tareas dejaron de circular en el último tercio"
if vivos != 8 and not fallo: fallo = f"solo {vivos} de 8 agentes siguen vivos"
print("RESULTADO:", "FALLO — " + fallo if fallo else "ok (nada se cayó, nada se colgó, la memoria no crece)")
sys.exit(1 if fallo else 0)
PY
exit "${PIPESTATUS[0]}"
