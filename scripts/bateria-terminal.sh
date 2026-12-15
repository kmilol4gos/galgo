#!/bin/bash
# Batería de fidelidad de la terminal (al estilo de esctest) contra un daemon aislado: un programa dentro de un panel
# pregunta por su TTY (DA1/DA2, XTVERSION, DSR/CPR, DECRQM, colores OSC, teclado kitty, XTWINOPS) y comprueba que la
# respuesta llega por su entrada; luego activa modos (DECCKM, DECKPAM, DECSCUSR, ?1004, kitty, líneas DEC, subrayado
# ondulado) y se comprueba lo que el daemon publica en el snapshot. También vim de verdad (cursor barra en inserción,
# pantalla alternativa, DECCKM) y la salida sincronizada (?2026: un fotograma a medias no se anuncia; se suelta a los
# 150 ms). Sin ventanas. Daemon con socket corto en /tmp y HOME temporal: nada toca ~/.galgo.
#
# Uso: scripts/bateria-terminal.sh [--sin-compilar]
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TD="${CARGO_TARGET_DIR:-$ROOT/target}"
if [ "${1:-}" != "--sin-compilar" ]; then
  (cd "$ROOT" && cargo build --release -q -p galgo-cli -p galgo-daemon) || exit 1
fi
G="$TD/release/galgo"
T=$(mktemp -d /tmp/gbt.XXXXXX); chmod 700 "$T"; mkdir -p "$T/h"
export GALGO_SOCKET="$T/g.sock" HOME="$T/h" SHELL=/bin/bash TERM=xterm-256color
unset GALGO_PANE
parar() { "$G" stop >/dev/null 2>&1; rm -rf "$T"; }
trap parar EXIT INT TERM HUP
OK=0; MAL=0
bien() { OK=$((OK + 1)); echo "  ok    $1"; }
fallo() { MAL=$((MAL + 1)); echo "  FALLA $1"; }

# Cliente mínimo del socket: una petición JSON por línea.
cat > "$T/pide.py" <<'PY'
import json, os, socket, sys
s = socket.socket(socket.AF_UNIX); s.connect(os.environ["GALGO_SOCKET"])
s.sendall((sys.argv[1] + "\n").encode()); f = s.makefile()
print(f.readline().strip())
PY

# Sonda: pregunta por su TTY en modo crudo y apunta cada respuesta (o «sin respuesta» tras 1 s).
cat > "$T/sonda.py" <<'PY'
import json, os, select, sys, termios, tty, time
fd = os.open("/dev/tty", os.O_RDWR)
viejo = termios.tcgetattr(fd); tty.setraw(fd)
def pregunta(q, fin):
    os.write(fd, q); buf = b""; t = time.time()
    while time.time() - t < 1.0:
        r, _, _ = select.select([fd], [], [], 0.1)
        if r:
            buf += os.read(fd, 1024)
            if buf.endswith(fin):
                break
    return buf.decode("latin-1")
os.write(fd, b"hola\r\n")
res = {
    "da1": pregunta(b"\x1b[c", b"c"),
    "da2": pregunta(b"\x1b[>c", b"c"),
    "xtversion": pregunta(b"\x1b[>q", b"\x1b\\"),
    "dsr": pregunta(b"\x1b[5n", b"n"),
    "cpr": pregunta(b"\x1b[6n", b"R"),
    "decxcpr": pregunta(b"\x1b[?6n", b"R"),
    "decrqm_2026": pregunta(b"\x1b[?2026$p", b"y"),
    "decrqm_7": pregunta(b"\x1b[?7$p", b"y"),
    "osc11": pregunta(b"\x1b]11;?\x1b\\", b"\x1b\\"),
    "osc10": pregunta(b"\x1b]10;?\x07", b"\x07"),
    "osc4": pregunta(b"\x1b]4;1;?\x07", b"\x07"),
    "kitty": pregunta(b"\x1b[?u", b"u"),
    "kitty_tras_push": pregunta(b"\x1b[>1u\x1b[?u", b"u"),
    "xtwinops18": pregunta(b"\x1b[18t", b"t"),
}
termios.tcsetattr(fd, termios.TCSADRAIN, viejo)
with open(sys.argv[1] + ".tmp", "w") as f:
    json.dump(res, f)
os.rename(sys.argv[1] + ".tmp", sys.argv[1])
# Modos para el snapshot: DECCKM, DECKPAM, barra fija, foco, kitty (sigue el 1 de antes), líneas DEC y ondulado.
os.write(fd, b"\x1b[?1h\x1b=\x1b[6 q\x1b[?1004h\r\n\x1b(0lqqk\x1b(B \x1b[4:3;58:2::255:0:0monda\x1b[0m\r\n")
time.sleep(60)
PY

"$G" spawn sonda --cwd "$T/h" -- python3 "$T/sonda.py" "$T/res.json" >/dev/null
for _ in $(seq 1 50); do [ -s "$T/res.json" ] && break; sleep 0.2; done
sleep 0.5
echo "1. respuestas a consultas"
comprueba() { # clave, esperado
  local v; v=$(python3 -c "import json,sys; print(repr(json.load(open('$T/res.json'))['$1']))")
  if [ "$v" = "$2" ]; then bien "$1 → $v"; else fallo "$1: $v (esperado $2)"; fi
}
comprueba da1 "'\\x1b[?62;22c'"
comprueba da2 "'\\x1b[>1;10;0c'"
comprueba xtversion "'\\x1bP>|galgo\\x1b\\\\'"
comprueba dsr "'\\x1b[0n'"
comprueba cpr "'\\x1b[2;1R'"
comprueba decxcpr "'\\x1b[?2;1R'"
comprueba decrqm_2026 "'\\x1b[?2026;2\$y'"
comprueba decrqm_7 "'\\x1b[?7;1\$y'"
comprueba osc11 "'\\x1b]11;rgb:1c1c/1a1a/1717\\x1b\\\\'"
comprueba osc10 "'\\x1b]10;rgb:d8d8/cfcf/bdbd\\x07'"
comprueba osc4 "'\\x1b]4;1;rgb:c4c4/7878/6a6a\\x07'"
comprueba kitty "'\\x1b[?0u'"
comprueba kitty_tras_push "'\\x1b[?1u'"
comprueba xtwinops18 "'\\x1b[8;40;140t'"  # tamaño por defecto de un panel

echo "2. colores del tema que manda la ventana"
python3 "$T/pide.py" '{"op":"colores_terminal","colores":{"texto":[1,2,3],"fondo":[250,250,245],"cursor":[9,9,9],"ansi":[[0,0,0],[200,0,0],[0,0,0],[0,0,0],[0,0,0],[0,0,0],[0,0,0],[0,0,0],[0,0,0],[0,0,0],[0,0,0],[0,0,0],[0,0,0],[0,0,0],[0,0,0],[0,0,0]]}}' >/dev/null
cat > "$T/fondo.py" <<'PY'
import os, select, sys, termios, tty, time
fd = os.open("/dev/tty", os.O_RDWR); tty.setraw(fd)
os.write(fd, b"\x1b]11;?\x07\x1b]4;1;?\x07"); buf = b""; t = time.time()
while time.time() - t < 1 and buf.count(b"\x07") < 2:
    if select.select([fd], [], [], 0.1)[0]:
        buf += os.read(fd, 256)
open(sys.argv[1], "w").write(repr(buf.decode()))
time.sleep(30)
PY
"$G" spawn fondo --cwd "$T/h" -- python3 "$T/fondo.py" "$T/fondo.txt" >/dev/null
for _ in $(seq 1 30); do [ -s "$T/fondo.txt" ] && break; sleep 0.2; done
f=$(cat "$T/fondo.txt" 2>/dev/null)
[ "$f" = "'\\x1b]11;rgb:fafa/fafa/f5f5\\x07\\x1b]4;1;rgb:c8c8/0000/0000\\x07'" ] && bien "OSC 11 y 4 con el tema claro: $f" || fallo "colores del tema: $f"

echo "3. modos en el snapshot"
snap() { python3 "$T/pide.py" "{\"op\":\"snapshot\",\"pane\":\"$1\"}"; }
python3 - "$(snap sonda)" <<'PY' && bien "DECCKM, DECKPAM, DECSCUSR 6, ?1004, kitty 1, líneas DEC y subrayado ondulado rojo" || fallo "modos en el snapshot"
import json, sys
d = json.loads(sys.argv[1])["data"]
texto = "\n".join("".join(r["t"] for r in l) for l in d["lines"])
ondulado = [r for l in d["lines"] for r in l if r.get("ul_estilo") == 3]
problemas = []
if not d.get("app_cursor"): problemas.append("app_cursor")
if not d.get("app_keypad"): problemas.append("app_keypad")
if d.get("cursor_forma") != 6: problemas.append(f"cursor_forma {d.get('cursor_forma')}")
if not d.get("foco"): problemas.append("foco")
if d.get("kitty") != 1: problemas.append(f"kitty {d.get('kitty')}")
if "┌──┐" not in texto: problemas.append("líneas DEC")
if not ondulado or ondulado[0]["t"] != "onda" or ondulado[0].get("ul_color") != {"rgb": [255, 0, 0]} and ondulado[0].get("ul_color") != {"Rgb": [255, 0, 0]}:
    problemas.append(f"ondulado {ondulado}")
if problemas:
    print("   ", problemas, file=sys.stderr); sys.exit(1)
PY

echo "4. vim: barra en inserción, pantalla alternativa, DECCKM"
"$G" spawn vim --cwd "$T/h" -- vim -u NONE -N --cmd 'let &t_SI="\e[6 q" | let &t_EI="\e[2 q"' >/dev/null
sleep 1.5
campo() { snap vim | python3 -c "import json,sys; d=json.load(sys.stdin)['data']; print(d.get('$1', 0))"; }
[ "$(campo alt_screen)" = "True" ] && bien "vim usa la pantalla alternativa" || fallo "alt_screen $(campo alt_screen)"
[ "$(campo app_cursor)" = "True" ] && bien "vim pide DECCKM (smkx)" || fallo "app_cursor $(campo app_cursor)"
"$G" send vim "i" >/dev/null; sleep 0.6
[ "$(campo cursor_forma)" = "6" ] && bien "en inserción, cursor barra (DECSCUSR 6)" || fallo "inserción: cursor_forma $(campo cursor_forma)"
"$G" send vim $'\x1b' >/dev/null; sleep 0.6
[ "$(campo cursor_forma)" = "2" ] && bien "al salir de inserción, bloque (DECSCUSR 2)" || fallo "normal: cursor_forma $(campo cursor_forma)"
"$G" send vim $':q!\r' >/dev/null

echo "5. salida sincronizada (?2026)"
cat > "$T/sinc.py" <<'PY'
import os, sys, time
fd = os.open("/dev/tty", os.O_RDWR)
os.write(fd, b"antes\r\n"); time.sleep(1.0)
open(sys.argv[1], "w").write(repr(time.time()))
os.write(fd, b"\x1b[?2026hmedio fotograma\r\n"); time.sleep(1.0)
os.write(fd, b"\x1b[?2026l"); time.sleep(30)
PY
"$G" spawn sinc --cwd "$T/h" -- python3 "$T/sinc.py" "$T/sinc.t" >/dev/null
sleep 0.6
python3 - "$T/pide.py" "$T/sinc.t" <<'PY' && bien "el fotograma a medias no se anuncia y se suelta tras ~150 ms" || fallo "salida sincronizada"
import json, subprocess, sys, time
pide = lambda q: json.loads(subprocess.check_output(["python3", sys.argv[1], json.dumps(q)]))["data"]
g = pide({"op": "snapshot", "pane": "sinc"})["gen"]
# Empieza el fotograma (a los 1.0 s del arranque, ~0.4 s desde aquí): justo después no hay cambios anunciados.
t0 = time.time()
while time.time() - t0 < 2:
    d = pide({"op": "snapshot", "pane": "sinc", "since": g})
    if not d.get("unchanged"):
        break
    time.sleep(0.01)
visto = time.time()
escrito = float(open(sys.argv[2]).read())
d = pide({"op": "snapshot", "pane": "sinc"})
texto = "".join(r["t"] for l in d["lines"] for r in l)
# Sin 2026 el cambio se anunciaría en cuanto se escribe (unos ms); con 2026 abierto se retiene MAX_SINCRONIZADO.
retraso = visto - escrito
print(f"    anunciado {retraso * 1000:.0f} ms después de escribirlo", file=sys.stderr)
sys.exit(0 if "medio fotograma" in texto and 0.13 <= retraso <= 0.5 else 1)
PY

echo
echo "resultado: $OK ok, $MAL con falla"
[ "$MAL" = 0 ]
