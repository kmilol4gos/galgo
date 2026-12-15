#!/bin/bash
# Entrada al daemon sin GUI: (1) Enter seguidos en una shell, (2) texto y Enter pegados, (3) cuántas escrituras acepta
# un programa que no lee su entrada (sleep). Una conexión al socket, como la GUI. Daemon aislado (socket y HOME propios).
# Uso: scripts/perfil-enter.sh <carpeta con galgo y galgod> <etiqueta>
#   p. ej.: scripts/perfil-enter.sh /tmp/galgo-base/release base
set -u
DIR=${1:?uso: perfil-enter.sh <carpeta galgo/galgod> <etiqueta>}; ETQ=${2:?falta la etiqueta}
G="$DIR/galgo"
T=$(mktemp -d /tmp/ge.XXXXXX); chmod 700 "$T"; mkdir -p "$T/h"
export GALGO_SOCKET="$T/g.sock" HOME="$T/h" SHELL=/bin/bash; unset GALGO_PANE
trap '"$G" stop >/dev/null 2>&1; rm -rf "$T"' EXIT
"$G" spawn sh1 --cwd "$T" -- bash --norc -i >/dev/null
"$G" spawn lento --cwd "$T" -- sleep 300 >/dev/null
sleep 2
python3 - "$T/g.sock" "$ETQ" <<'PY'
import json, socket, statistics, sys, time
ruta, etq = sys.argv[1], sys.argv[2]
s = socket.socket(socket.AF_UNIX); s.connect(ruta); f = s.makefile("rb")
def pide(req):
    s.sendall((json.dumps(req) + "\n").encode())
    return json.loads(f.readline())
def envia(texto, enter):
    t0 = time.perf_counter()
    r = pide({"op": "send", "pane": "sh1", "text": texto, "enter": enter})
    return (time.perf_counter() - t0) * 1000, r
# (1) 40 Enter seguidos
lat = [envia("", True)[0] for _ in range(40)]
print(f"{etq} enter_seguidos n=40 total={sum(lat):.0f} ms p50={statistics.median(lat):.1f} p95={sorted(lat)[int(.95*len(lat))-1]:.1f} max={max(lat):.1f} ms")
# (2) texto y Enter pegados, 20 veces
lat = []
for _ in range(20):
    envia("x", False)
    lat.append(envia("", True)[0])
print(f"{etq} texto_enter n=20 enter_p50={statistics.median(lat):.1f} enter_max={max(lat):.1f} ms")
# (3) escrituras aceptadas por un programa que no lee: trozos de 1 KB hasta que se rechaza
aceptadas = 0
for _ in range(3000):
    r = pide({"op": "send", "pane": "lento", "text": "y" * 1024, "enter": False})
    if not r.get("ok"):
        break
    aceptadas += 1
print(f"{etq} sin_lector aceptadas={aceptadas} KiB≈{aceptadas} (rechazo: {r.get('error')})")
PY
