#!/bin/bash
# ¿Cuánto tarda en verse texto en la terminal? Daemon y GUI de pruebas aislados (socket corto en /tmp, HOME aparte; la
# ventana de pruebas ignora el teclado real, pero roba el foco: el guion la cierra al terminar).
#
# Uso: scripts/pantalla.sh <salida.json> [--sin-compilar]
# Casos (cada uno con su ventana de medida; ver `medir.rs`: cambios, huecos, vacio_ms):
#   abrir      abrir la app con 6 paneles en 3 proyectos: ms hasta el primer texto
#   panel      cambiar de panel dentro de un proyecto (12 cambios)
#   proyecto   cambiar de proyecto (12 cambios entre paneles de proyectos distintos)
#   nuevo      un panel recién creado (por la CLI) y enfocado al momento
#   reinicio   reiniciar el daemon con la GUI abierta (galgo stop + arranque): ¿vuelve el texto? ¿cuándo?
# Para cada caso: n cambios, p50 y máx. (ms desde enfocar hasta la primera vista con texto), el hueco vacío más largo y
# si al final de la ventana la terminal sigue vacía (vacio_ms > 0 = vacía para siempre en esa ventana).
set -u
SALIDA="${1:?uso: pantalla.sh <salida.json> [--sin-compilar]}"
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TD="${CARGO_TARGET_DIR:-$ROOT/target}"
TG="${GALGO_BANCO_GUI_TARGET:-/tmp/galgo-banco-gui}"
if [ "${2:-}" != "--sin-compilar" ]; then
  (cd "$ROOT" && cargo build --release -q -p galgo-cli -p galgo-daemon --features galgo-daemon/pruebas) || exit 1
  (cd "$ROOT/crates/galgo-gui" && CARGO_TARGET_DIR="$TG" cargo build --release -q --features pruebas) || exit 1
fi
G="$TD/release/galgo"; GUI="$TG/release/galgo-gui"
[ -x "$G" ] && [ -x "$TD/release/galgod" ] && [ -x "$GUI" ] || { echo "faltan binarios"; exit 1; }

T=$(mktemp -d /tmp/gp.XXXXXX); chmod 700 "$T"; mkdir -p "$T/h"
export GALGO_SOCKET="$T/g.sock" HOME="$T/h" SHELL=/bin/bash
unset GALGO_PANE
M="$T/medir.jsonl"; R="$T/res"; : > "$R"; N=0; GUIPID=""
parar() {
  [ -n "$GUIPID" ] && kill "$GUIPID" 2>/dev/null && wait "$GUIPID" 2>/dev/null
  "$G" stop >/dev/null 2>&1
}
trap parar EXIT INT TERM HUP
orden() { echo "$*" >> "$O"; }
ahora() { python3 -c 'import time; print(time.time())'; }
abrir_gui() {
  N=$((N + 1)); O="$T/ordenes.$N"; : > "$O"; LOG="$T/gui.$N.log"
  env GALGO_BIN="$G" GALGO_GUI_MEDIR="$M" GALGO_GUI_ORDENES="$O" "$GUI" > "$LOG" 2>&1 &
  GUIPID=$!
}
# resumen NOMBRE T0 T1: lo medido entre T0 y T1.
resumen() {
  python3 - "$M" "$2" "$3" "$1" <<'PY' | tee -a "$R"
import json, sys
ruta, t0, t1, n = sys.argv[1], float(sys.argv[2]), float(sys.argv[3]), sys.argv[4]
ls = [json.loads(l) for l in open(ruta) if l.strip()]
ls = [l for l in ls if t0 + 0.5 <= l["unix"] <= t1 + 1.0]
c = sorted(x for l in ls for x in l.get("cambios", []))
h = [x for l in ls for x in l.get("huecos", [])]
fin = ls[-1]["vacio_ms"] if ls else None
p = lambda q: round(c[min(len(c) - 1, int(q * len(c)))], 1) if c else None
print(f"{n}.cambios_n={len(c)}")
print(f"{n}.cambio_p50_ms={p(0.5)}")
print(f"{n}.cambio_max_ms={round(c[-1], 1) if c else None}")
print(f"{n}.hueco_max_ms={round(max(h), 1) if h else 0}")
print(f"{n}.huecos_n={len(h)}")
print(f"{n}.vacia_al_final_ms={fin}")
PY
}
pane() { "$G" spawn "$1" --workspace "$2" --cwd "$T/$2" -- bash --norc -c "PS1='$1\$ '; echo 'panel $1 del proyecto $2'; exec bash --norc -i" >/dev/null; }

echo "pantalla en $T"
for w in alfa beta gama; do mkdir -p "$T/$w"; done
pane a1 alfa; pane a2 alfa; pane b1 beta; pane b2 beta; pane c1 gama; pane c2 gama
sleep 1
# alfa y beta son proyectos con nombre (como «Inventia»: vista de proyecto, un panel por pestaña); gama, un workspace
# sin carpeta. Lo mismo que deja la GUI en gui-prefs.json.
python3 - "$T" <<'PY'
import json, sys
t = sys.argv[1]
def ws(key, explicito, nombres):
    return {"key": key, "explicit": explicito, "folder": f"{t}/{key}" if explicito else None, "active": 0,
            "tabs": [{"focus": n, "tree": {"leaf": n}, "orden": i + 1} for i, n in enumerate(nombres)]}
v = {"workspaces": {
    "workspaces": [ws("alfa", True, ["a1", "a2"]), ws("beta", True, ["b1", "b2"]), ws("gama", False, ["c1", "c2"])],
    "panes": {n: {"cwd": f"{t}/{w}", "workspace": w} for w, ns in (("alfa", "a1 a2"), ("beta", "b1 b2"), ("gama", "c1 c2")) for n in ns.split()},
    "foco": "a1"}}
json.dump(v, open(f"{t}/gui-prefs.json", "w"))
PY

echo "abrir: la app con 6 paneles en 3 proyectos"
t0=$(ahora); abrir_gui; sleep 6; t1=$(ahora)
python3 - "$M" "$t0" <<'PY' | tee -a "$R"
import json, sys
ls = [json.loads(l) for l in open(sys.argv[1]) if l.strip()]
t0 = float(sys.argv[2])
# El primer hueco cerrado es el arranque: desde la primera vista vacía hasta la primera con texto.
h = [x for l in ls for x in l.get("huecos", [])]
print(f"abrir.primer_texto_ms={round(h[0], 1) if h else 0}")
PY
resumen abrir "$t0" "$t1"

echo "panel: cambiar de panel dentro de un proyecto"
orden "enfocar a1"; sleep 1.5
t0=$(ahora)
for k in 1 2 3 4 5 6; do orden "enfocar a2"; sleep 0.6; orden "enfocar a1"; sleep 0.6; done
sleep 1; t1=$(ahora); resumen panel "$t0" "$t1"

echo "proyecto: cambiar de proyecto"
t0=$(ahora)
for k in 1 2 3 4; do orden "enfocar b1"; sleep 0.6; orden "enfocar c2"; sleep 0.6; orden "enfocar a1"; sleep 0.6; done
sleep 1; t1=$(ahora); resumen proyecto "$t0" "$t1"

echo "proyecto (primera visita): paneles que la GUI aún no ha mostrado"
t0=$(ahora)
for p in b2 c1; do orden "enfocar $p"; sleep 1.5; done
t1=$(ahora); resumen primera "$t0" "$t1"

echo "nuevo: panel recién creado y enfocado"
t0=$(ahora)
for k in 1 2 3; do pane n$k beta; orden "enfocar n$k"; sleep 2; done
t1=$(ahora); resumen nuevo "$t0" "$t1"

echo "reinicio: el daemon se reinicia con la GUI abierta"
orden "enfocar a1"; sleep 1.5
t0=$(ahora)
"$G" stop >/dev/null 2>&1; sleep 1
"$G" ls >/dev/null 2>&1   # arranca un daemon nuevo (restaura lo guardado)
sleep 10
t1=$(ahora); resumen reinicio "$t0" "$t1"
"$G" ls 2>&1 | sed 's/^/  tras el reinicio: /' | head -12
orden "enfocar b1"; sleep 1.5; orden "enfocar a1"; sleep 1.5
t2=$(ahora); resumen reinicio_cambio "$t1" "$t2"
kill -0 "$GUIPID" 2>/dev/null || { echo "LA GUI SE CERRÓ"; tail -5 "$LOG"; }
kill "$GUIPID" 2>/dev/null; wait "$GUIPID" 2>/dev/null; GUIPID=""

python3 - "$R" "$SALIDA" <<'PY'
import json, sys
d = {}
for l in open(sys.argv[1]):
    k, _, v = l.strip().partition("=")
    try: v = float(v)
    except ValueError: v = None if v == "None" else v
    d[k] = v
json.dump(d, open(sys.argv[2], "w"), indent=1, sort_keys=True)
print("cifras en", sys.argv[2])
PY
