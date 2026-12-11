#!/bin/bash
# Capturas de los temas con la GUI de pruebas aislada (ignora el teclado real; roba el foco mientras dura): Ajustes >
# Temas (con un tema oscuro y con uno claro) y el terminal con One Dark Pro, Dracula, Catppuccin Latte, Gruvbox Dark y
# un tema importado con `galgo tema importar`. Luego, cada una lado a lado con la maqueta Calma (Chrome sin ventana).
# Daemon con socket corto en /tmp, HOME y GALGO_TEMAS temporales: nada toca ~/.galgo.
#
# Uso: scripts/capturas-temas.sh <carpeta de salida> [--sin-compilar]
set -u
SALIDA="${1:?uso: capturas-temas.sh <salida> [--sin-compilar]}"; mkdir -p "$SALIDA"; SALIDA=$(cd "$SALIDA" && pwd)
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TD="${CARGO_TARGET_DIR:-$ROOT/target}"; TG="${GALGO_BANCO_GUI_TARGET:-/tmp/galgo-banco-gui}"
if [ "${2:-}" != "--sin-compilar" ]; then
  (cd "$ROOT" && cargo build --release -q -p galgo-cli -p galgo-daemon --features galgo-daemon/pruebas) || exit 1
  (cd "$ROOT/crates/galgo-gui" && CARGO_TARGET_DIR="$TG" cargo build --release -q --features pruebas) || exit 1
fi
G="$TD/release/galgo"; GUI="$TG/release/galgo-gui"
T=$(mktemp -d /tmp/gtm.XXXXXX); chmod 700 "$T"; mkdir -p "$T/h" "$T/temas"
HOME_REAL="$HOME"   # Chrome usa el HOME de verdad (con otro, macOS saca «Keychain Not Found»)
export GALGO_SOCKET="$T/g.sock" HOME="$T/h" GALGO_TEMAS="$T/temas" SHELL=/bin/bash
unset GALGO_PANE
P=""
parar() { [ -n "$P" ] && kill "$P" 2>/dev/null; "$G" stop >/dev/null 2>&1; rm -rf "$T"; }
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

# Tema importado: Monokai Remastered (Ghostty), con la CLI.
"$G" tema importar "$ROOT/crates/galgo-cli/tests/temas/Monokai Remastered" | sed 's/^/  /'
# Un panel con algo que enseñe los colores: un prompt, un ls con color y la paleta ANSI.
cat > "$T/muestra.sh" <<'SH'
printf '\033[34m~/Development/nexo\033[0m on \033[35m main\033[0m \033[32m✓\033[0m\n$ git log --oneline -4\n'
printf '\033[33m25fc98a\033[0m Temas populares de serie\n\033[33m0726918\033[0m GUI de pruebas: órdenes en orden\n'
printf '\033[33m1b449ec\033[0m prueba-cerrar-app.sh\n\033[33m41ef48b\033[0m docs/pantalla-vacia.md\n'
printf '$ cargo test -q\n\033[32mtest result: ok.\033[0m 382 passed; \033[31m0 failed\033[0m\n\n'
for i in 0 1 2 3 4 5 6 7; do printf '\033[4%sm   \033[0m' $i; done; printf '  normales\n'
for i in 0 1 2 3 4 5 6 7; do printf '\033[10%sm   \033[0m' $i; done; printf '  brillantes\n'
for i in 0 1 2 3 4 5 6 7; do printf '\033[3%sm■ %s\033[0m ' $i $i; done; printf '\n'
SH
"$G" spawn nexo --workspace nexo --cwd "$T" -- bash --norc -c "PS1='\$ '; bash $T/muestra.sh; exec bash --norc -i" >/dev/null
sleep 1
: > "$T/ordenes"
GALGO_BIN="$G" GALGO_GUI_ORDENES="$T/ordenes" "$(echo "$GUI")" > "$T/gui.log" 2>&1 & P=$!
sleep 4
orden "ventana 1200 760"; sleep 1.5
orden "ajustes temas"; foto ajustes-temas-oscuro 2
orden "ajustes-final"; foto ajustes-temas-oscuro-final 1.5
orden "tema catppuccin-latte"; foto ajustes-temas-claro 1.5
orden "tecla esc"; sleep 1
orden "ventana 1200 760"; orden "enfocar nexo"; sleep 1.5
for t in one-dark-pro dracula catppuccin-latte gruvbox-dark monokai-remastered calido-ambar; do
  orden "tema $t"; foto "terminal-$t" 1.5
done
grep -i 'aviso\|contraste' "$T/gui.log" | head -5
kill "$P" 2>/dev/null; wait "$P" 2>/dev/null; P=""

# La maqueta Calma en PNG y cada captura a su lado (Chrome sin ventana, perfil temporal).
CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
if [ -x "$CHROME" ]; then
  png() { HOME="$HOME_REAL" "$CHROME" --headless=new --use-mock-keychain --password-store=basic --disable-gpu --hide-scrollbars --user-data-dir="$T/chrome" --window-size="$3" --screenshot="$2" "file://$1" >/dev/null 2>&1; }
  png "$ROOT/docs/maquetas/calma-2026-12.html" "$SALIDA/maqueta-calma.png" 1296,1700
  for c in "$SALIDA"/ajustes-temas-*.png "$SALIDA"/terminal-*.png; do
    n=$(basename "$c" .png)
    cat > "$T/lado.html" <<HTML
<html><body style="margin:0;background:#0e0d0b;display:flex;gap:24px;padding:24px;font:13px -apple-system;color:#b9ae9e">
<div><div style="margin-bottom:8px">maqueta Calma</div><div style="width:1200px;height:820px;overflow:hidden;border-radius:12px">
<img src="file://$SALIDA/maqueta-calma.png" style="width:1296px;margin:-48px 0 0 -48px"></div></div>
<div><div style="margin-bottom:8px">galgo · $n</div><img src="file://$c" style="width:1200px;border-radius:12px"></div>
</body></html>
HTML
    png "$T/lado.html" "$SALIDA/lado-$n.png" 2472,900 && echo "  lado a lado $SALIDA/lado-$n.png"
  done
fi
