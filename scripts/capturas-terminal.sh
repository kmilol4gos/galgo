#!/bin/bash
# Capturas de la fidelidad de la terminal (fase 1B) con la GUI de pruebas aislada (roba el foco mientras dura):
# líneas de ncurses de verdad (python curses: cajas con DEC Special Graphics), vim en modo inserción con el cursor de
# barra que pide (DECSCUSR), subrayados con estilo y color (ondulado de diagnósticos, doble, punteado, discontinuo,
# sobrerrayado) en tema oscuro y claro. Con GUI_ANTES=<galgo-gui de main> y DAEMON_ANTES=<carpeta release de main>
# hace también las mismas capturas de ncurses y subrayados con lo de main. Daemon con socket corto en /tmp y HOME
# temporal: nada toca ~/.galgo.
#
# Uso: scripts/capturas-terminal.sh <carpeta de salida> [--sin-compilar]
set -u
SALIDA="${1:?uso: capturas-terminal.sh <salida> [--sin-compilar]}"; mkdir -p "$SALIDA"; SALIDA=$(cd "$SALIDA" && pwd)
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TD="${CARGO_TARGET_DIR:-$ROOT/target}"; TG="${GALGO_BANCO_GUI_TARGET:-/tmp/galgo-banco-gui}"
if [ "${2:-}" != "--sin-compilar" ]; then
  (cd "$ROOT" && cargo build --release -q -p galgo-cli -p galgo-daemon) || exit 1
  (cd "$ROOT/crates/galgo-gui" && CARGO_TARGET_DIR="$TG" cargo build --release -q --features pruebas) || exit 1
fi
T=$(mktemp -d /tmp/gct.XXXXXX); chmod 700 "$T"; mkdir -p "$T/h"
export HOME="$T/h" SHELL=/bin/bash TERM=xterm-256color
unset GALGO_PANE
P=""; G=""
parar() { [ -n "$P" ] && kill "$P" 2>/dev/null; [ -n "$G" ] && "$G" stop >/dev/null 2>&1; rm -rf "$T"; }
trap parar EXIT INT TERM HUP
cat > "$T/ventana.swift" <<'SWIFT'
import CoreGraphics
let pid = Int(CommandLine.arguments[1])!
let lista = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
for w in lista where (w[kCGWindowOwnerPID as String] as? Int) == pid && (w[kCGWindowLayer as String] as? Int) == 0 {
  print(w[kCGWindowNumber as String] as! Int); break
}
SWIFT
swiftc -o "$T/ventana" "$T/ventana.swift" 2>/dev/null || exit 1
foto() {
  sleep "${2:-1.5}"
  local w; w=$("$T/ventana" "$P")
  [ -n "$w" ] && screencapture -x -o -l "$w" "$SALIDA/$1.png" && echo "  captura $SALIDA/$1.png"
}
orden() { echo "$*" >> "$T/ordenes"; }

# ncurses de verdad: una ventana con caja (ACS: smacs/rmacs = ESC ( 0 / ESC ( B) y una lista con separadores.
cat > "$T/ncurses.py" <<'PY'
import curses, time
def main(s):
    curses.curs_set(0)
    s.addstr(0, 2, "python curses (ncurses): cajas con DEC Special Graphics")
    w = curses.newwin(9, 46, 2, 2); w.box()
    w.addstr(0, 3, " Elegir rama ")
    for i, r in enumerate(["main", "fase1-terminal", "fase1-daemon", "varias-galgo"]):
        w.addstr(2 + i, 3, ("> " if i == 1 else "  ") + r)
    w.hline(7, 1, curses.ACS_HLINE, 44); w.addch(7, 0, curses.ACS_LTEE); w.addch(7, 45, curses.ACS_RTEE)
    w.refresh()
    v = curses.newwin(5, 30, 2, 50); v.border()
    v.addstr(1, 2, "ACS: "); v.addch(curses.ACS_DIAMOND); v.addch(curses.ACS_CKBOARD); v.addch(curses.ACS_DEGREE)
    v.addch(curses.ACS_PLMINUS); v.addch(curses.ACS_BULLET); v.addch(curses.ACS_PI); v.addch(curses.ACS_NEQUAL)
    v.addstr(3, 2, "├┼┤ a mano: "); v.addch(curses.ACS_PLUS); v.refresh()
    time.sleep(100000)
curses.wrapper(main)
PY
# Subrayados: lo que pinta neovim en los diagnósticos (ondulado de color) y los demás estilos.
cat > "$T/subrayados.sh" <<'SH'
#!/bin/bash
e=$'\033'
printf '%s\n\n' "Subrayados (SGR 4:x, 21, 58, 53) — como los diagnósticos de neovim:"
printf '  fn main() { let %s[4:3;58:2::230:90:80mx%s[0m = 1; }   %s[2m← error: ondulado rojo%s[0m\n' "$e" "$e" "$e" "$e"
printf '  let %s[4:3;58:2::220:180:60mvalor_sin_usar%s[0m = 2;   %s[2m← aviso: ondulado ámbar%s[0m\n' "$e" "$e" "$e" "$e"
printf '  %s[4mSimple%s[0m   %s[21mDoble%s[0m   %s[4:4mPunteado%s[0m   %s[4:5mDiscontinuo%s[0m   %s[53mSobrerrayado%s[0m\n' "$e" "$e" "$e" "$e" "$e" "$e" "$e" "$e" "$e" "$e"
printf '  %s[4;58;5;39mSubrayado azul (58;5;39)%s[0m   %s[38:2::120:200:120mtrue color con dos puntos%s[0m\n' "$e" "$e" "$e" "$e"
printf '\n  %s(0lqqqqqqqqqqqqqqqqqqqqk%s(B\n  %s(0x%s(B  caja DEC a mano   %s(0x%s(B\n  %s(0mqqqqqqqqqqqqqqqqqqqqj%s(B\n' "$e" "$e" "$e" "$e" "$e" "$e" "$e" "$e"
exec cat
SH
chmod +x "$T/subrayados.sh"

# ronda <prefijo> <carpeta release> <gui>: lanza daemon y GUI, hace las capturas y para.
ronda() {
  local pre=$1 rel=$2 gui=$3
  G="$rel/galgo"; export GALGO_SOCKET="$T/$pre.sock"
  "$G" spawn ncurses --cwd "$T/h" -- python3 "$T/ncurses.py" >/dev/null
  "$G" spawn subrayados --cwd "$T/h" -- "$T/subrayados.sh" >/dev/null
  "$G" spawn vim --cwd "$T/h" -- vim -u NONE -N --cmd 'let &t_SI="\e[6 q" | let &t_EI="\e[2 q" | syntax on' >/dev/null
  sleep 1.5
  : > "$T/ordenes"
  GALGO_BIN="$G" GALGO_GUI_ORDENES="$T/ordenes" "$gui" > "$T/gui-$pre.log" 2>&1 & P=$!
  sleep 5
  orden "ventana 1100 640"; orden "tema calido-ambar"
  orden "enfocar ncurses"; foto "$pre-ncurses" 2.5
  orden "enfocar subrayados"; foto "$pre-subrayados" 2
  if [ "$pre" != 0-antes ]; then
    orden "enfocar vim"; sleep 1.5
    "$G" send --no-enter vim $'i// cursor de barra en modo inserción' >/dev/null
    foto "$pre-vim-insercion" 1.5
    "$G" send --no-enter vim $'\x1b' >/dev/null
    foto "$pre-vim-normal" 1.5
    orden "tema catppuccin-latte"; orden "enfocar subrayados"; foto "$pre-subrayados-claro" 2
    orden "enfocar ncurses"; foto "$pre-ncurses-claro" 2
  fi
  kill "$P" 2>/dev/null; wait "$P" 2>/dev/null; P=""
  "$G" stop >/dev/null 2>&1; G=""
}
# Primero lo nuevo: la primera ventana se queda con el foco (el cursor de barra de vim solo se ve con foco; sin él
# se dibuja el bloque hueco de inactividad).
echo "== después"
ronda 1 "$TD/release" "$TG/release/galgo-gui"
if [ -n "${GUI_ANTES:-}" ] && [ -n "${DAEMON_ANTES:-}" ]; then
  echo "== antes (main)"
  ronda 0-antes "$DAEMON_ANTES" "$GUI_ANTES"
fi
