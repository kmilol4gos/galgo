#!/bin/bash
# Varias pestañas galgo: recorrido y capturas con la GUI de pruebas aislada (ignora el teclado real; roba el foco
# mientras dura). Tres workspaces con agentes falsos (anuncian su estado por hooks), uno de ellos con un jefe que itera
# de verdad (como el e2e 154: su worker le entrega un resultado y el daemon cuenta la vuelta), y una pestaña aparte.
# Recorrido: el ciclo del jefe en la barra inferior, ⌘⌥T (estado vacío), renombrar, arrastrar un workspace a otra
# pestaña galgo, «! 1» en la otra pestaña, menú del «+», menú de una pestaña galgo, ⌘⇧J entre pestañas, ⌘K, cerrar con
# agentes vivos (confirmación), tema claro y reinicio de la GUI (recuerda orden, nombres y qué workspace va en cuál).
# Con GUI_ANTES=<galgo-gui de main> hace antes la captura del título del ciclo encimado sobre la terminal.
# Daemon con socket corto en /tmp y HOME temporal: nada toca ~/.galgo.
#
# Uso: scripts/capturas-galgos.sh <carpeta de salida> [--sin-compilar]
set -u
SALIDA="${1:?uso: capturas-galgos.sh <salida> [--sin-compilar]}"; mkdir -p "$SALIDA"; SALIDA=$(cd "$SALIDA" && pwd)
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TD="${CARGO_TARGET_DIR:-$ROOT/target}"; TG="${GALGO_BANCO_GUI_TARGET:-/tmp/galgo-banco-gui}"
if [ "${2:-}" != "--sin-compilar" ]; then
  (cd "$ROOT" && cargo build --release -q -p galgo-cli -p galgo-daemon) || exit 1
  (cd "$ROOT/crates/galgo-gui" && CARGO_TARGET_DIR="$TG" cargo build --release -q --features pruebas) || exit 1
fi
G="$TD/release/galgo"; GUI="$TG/release/galgo-gui"
T=$(mktemp -d /tmp/ggl.XXXXXX); chmod 700 "$T"
H="$T/h"; D="$H/Development"
mkdir -p "$D/nexo" "$D/inventia" "$D/boda" "$H/.galgo" "$T/bin"
export GALGO_SOCKET="$T/g.sock" HOME="$H" SHELL=/bin/bash PATH="$T/bin:$PATH"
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
paso() { echo "== $*"; orden "fila"; }
ln -s "$G" "$T/bin/galgo"

# Agentes falsos: anuncian su estado por hooks y su tarea con `galgo title`, y esperan.
cat > "$T/agente" <<'SH'
#!/bin/bash
h() { printf '%s\n' "$1" | galgo hook claude >/dev/null 2>&1; }
h '{"hook_event_name":"SessionStart"}'
case "$ESTADO" in
  libre) h '{"hook_event_name":"UserPromptSubmit","prompt":"hola"}'; h '{"hook_event_name":"Stop","last_assistant_message":"listo"}' ;;
  trabaja) h '{"hook_event_name":"UserPromptSubmit","prompt":"sigue"}' ;;
  necesita) h '{"hook_event_name":"UserPromptSubmit","prompt":"sigue"}'
            h '{"hook_event_name":"Notification","notification_type":"permission_prompt","message":"Claude needs your permission to use Bash"}' ;;
esac
[ -n "${TAREA:-}" ] && galgo title "$TAREA" >/dev/null 2>&1
printf '\033[1m%s\033[0m · %s\n\n%s\n' "$NOMBRE" "$ESTADO" "${TAREA:-}"
for i in $(seq 1 30); do printf '\033[2m%02d\033[0m  línea de salida del agente %s\n' "$i" "$NOMBRE"; done
exec sleep 100000
SH
chmod +x "$T/agente"
# agente <nombre> <workspace> <estado> [tarea]
agente() {
  mkdir -p "$T/a/$1"
  printf '#!/bin/bash\nexport ESTADO=%q TAREA=%q NOMBRE=%q\nexec -a claude %q\n' "$3" "${4:-}" "$1" "$T/agente" > "$T/a/$1/claude"
  chmod +x "$T/a/$1/claude"
  "$G" spawn "$1" --workspace "$2" --cwd "$D/$2" -- "$T/a/$1/claude" >/dev/null
}
# El jefe que itera (shell-4): un claude falso orquestador que termina cada turno con Stop (así el daemon le entrega
# lo de su bandeja y cuenta la vuelta) y pinta su pantalla desde la primera línea, como Claude.
cat > "$T/jefe" <<'SH'
#!/bin/bash
printf '\033[2J\033[H\033[1;38;5;208m✻ Claude Code\033[0m  jefe del proyecto nexo\n'
printf '\033[2m  cwd: %s\033[0m\n\n' "$PWD"
for i in $(seq 1 20); do printf '  ⏺ paso %02d del plan: revisar lo que entrega programmer\n' "$i"; done
echo '{"hook_event_name":"Stop"}' | galgo hook claude >/dev/null 2>&1
# Como el hook asyncRewake de Claude: espera lo siguiente de su bandeja (el resultado del worker cuenta una vuelta).
( galgo esperar-entrega 2>/dev/null ) &
while IFS= read -r linea; do
  echo "  ← $linea"
  echo '{"hook_event_name":"Stop"}' | galgo hook claude >/dev/null 2>&1
done
SH
chmod +x "$T/jefe"
mkdir -p "$T/a/shell-4" && ln -s "$T/jefe" "$T/a/shell-4/claude"
"$G" spawn shell-4 --workspace nexo --cwd "$D/nexo" -- "$T/a/shell-4/claude" >/dev/null
# El worker: entrega un resultado al jefe y sigue trabajando (su turno: «turno de programmer»).
cat > "$T/worker" <<'SH'
#!/bin/bash
h() { printf '%s\n' "$1" | galgo hook claude >/dev/null 2>&1; }
h '{"hook_event_name":"SessionStart"}'
sleep 2
galgo done --summary "primera parte lista" >/dev/null 2>&1
sleep 1
h '{"hook_event_name":"UserPromptSubmit","prompt":"sigue con la segunda parte"}'
echo "programmer · trabajando en la segunda parte"
exec sleep 100000
SH
chmod +x "$T/worker"
mkdir -p "$T/a/programmer" && ln -s "$T/worker" "$T/a/programmer/claude"
"$G" spawn programmer --workspace nexo --cwd "$D/nexo" --manager shell-4 -- "$T/a/programmer/claude" >/dev/null
agente coordinador inventia trabaja "Plan de reposición por bodega"
agente revisor     inventia libre
agente web-astro   boda     trabaja "Página de invitados"
"$G" spawn shell --cwd "$H" -- bash --norc -i >/dev/null
# Los workspaces, como los deja main (sin `pestanas_galgo`): la migración los pone todos en la primera pestaña galgo.
python3 - "$T/gui-prefs.json" "$D" <<'PY'
import json, sys
ruta, d = sys.argv[1], sys.argv[2]
ws = [{"key": "", "explicit": False, "folder": None, "active": 0, "tabs": [{"focus": "shell", "tree": {"leaf": "shell"}}]}]
for k in ["boda", "inventia", "nexo"]:
    ws.append({"key": k, "explicit": True, "folder": f"{d}/{k}", "active": 0, "tabs": []})
json.dump({"workspaces": {"pestanas": 1, "workspaces": ws, "foco": "shell-4"}}, open(ruta, "w"))
PY
sleep 6
echo "== vueltas según el daemon"; "$G" vueltas 2>&1 | sed 's/^/  /'

# Antes (main): el título del ciclo se apila sobre la primera línea de la terminal del jefe.
if [ -n "${GUI_ANTES:-}" ] && [ -x "${GUI_ANTES:-}" ]; then
  echo "== antes (main): ciclo del jefe"
  : > "$T/ordenes"
  cp "$T/gui-prefs.json" "$T/prefs-inicial.json"
  GALGO_BIN="$G" GALGO_GUI_ORDENES="$T/ordenes" "$GUI_ANTES" > "$T/gui0.log" 2>&1 & P=$!
  sleep 5; orden "ventana 1200 800"; orden "enfocar shell-4"; foto 0-ciclo-antes 3
  kill "$P" 2>/dev/null; wait "$P" 2>/dev/null; P=""
  cp "$T/prefs-inicial.json" "$T/gui-prefs.json"
fi

: > "$T/ordenes"
GALGO_BIN="$G" GALGO_GUI_ORDENES="$T/ordenes" "$GUI" > "$T/gui.log" 2>&1 & P=$!
sleep 5
orden "ventana 1200 800"; sleep 1
paso "abrir: migración (todo en la primera pestaña galgo, «galgo»); el ciclo del jefe va en la barra inferior"
orden "enfocar shell-4"; foto 1-ciclo-despues 3
paso "⌘⌥T: pestaña galgo nueva, vacía"
orden "tecla cmd+alt+t"; foto 2-galgo-vacia 1.5
paso "renombrar la nueva (doble clic): «personal»; y la primera: «trabajo»"
orden "galgo 2"; orden "galgo 2"; orden "texto personal"; orden "tecla enter"; sleep 1
orden "galgo 1"; sleep 1; orden "galgo 1"; orden "galgo 1"; orden "texto trabajo"; foto 3-renombrar 1; orden "tecla enter"; sleep 1
paso "arrastrar la cabecera de «boda» hasta la pestaña ◆ personal"
orden "puntero 400 22"; orden "agarrar ws:boda"; orden "sobre galgo 2"; foto 4-arrastre-workspace 1.5
orden "soltar"; sleep 1.5
paso "en «personal», un agente que te necesita; desde «trabajo» se ve «! 1» en su pestaña"
mkdir -p "$T/a/fotos"; printf '#!/bin/bash\nexport ESTADO=necesita TAREA=%q NOMBRE=fotos\nexec -a claude %q\n' "Elegir portada" "$T/agente" > "$T/a/fotos/claude"; chmod +x "$T/a/fotos/claude"
"$G" spawn fotos --workspace boda --cwd "$D/boda" -- "$T/a/fotos/claude" >/dev/null; sleep 3
orden "enfocar coordinador"; foto 5-aviso-otra-galgo 2
paso "⌘T: terminal aparte; «! 1» sigue en «personal»; menú del «+» (clic derecho)"
orden "tecla cmd+t"; sleep 2.5; orden "puntero 640 40"; orden "menu-mas"; foto 6-menu-mas 1.5; orden "tecla esc"
paso "⌘⇧J: al agente que te necesita (en «personal»); ⌘⇧J otra vez: de vuelta"
orden "tecla cmd+shift+j"; foto 7-salto 2; orden "tecla cmd+shift+j"; sleep 1.5
paso "menú de una pestaña galgo (clic derecho)"
orden "galgo 1"; sleep 1; orden "puntero 150 40"; orden "menu-galgo 1"; foto 8-menu-galgo 1.5; orden "tecla esc"
paso "⌘K: pestañas galgo en la paleta"
orden "tecla cmd+k"; orden "buscar galgo"; foto 9-paleta 1.5; orden "tecla esc"
paso "cerrar «personal» con agentes vivos: pide confirmar (Esc cancela)"
orden "cerrar-galgo 2"; foto 10-cerrar-confirmar 1.5; orden "tecla esc"; sleep 0.5
paso "tema claro: dos pestañas galgo y la vacía"
orden "tema catppuccin-latte"; orden "galgo 1"; foto 11-claro 2
orden "tecla cmd+alt+t"; foto 12-vacia-claro 1.5
orden "tema calido-ambar"; sleep 0.5
paso "antes de reiniciar la GUI"
sleep 1.5
kill "$P" 2>/dev/null; wait "$P" 2>/dev/null; P=""
grep -E '^fila|^== ' "$T/gui.log" | sed 's/^/  /'
cp "$T/gui.log" "$SALIDA/gui-1.log"
echo "== reinicio de la GUI (el daemon sigue): pestañas galgo, nombres y reparto vuelven"
: > "$T/ordenes"
GALGO_BIN="$G" GALGO_GUI_ORDENES="$T/ordenes" "$GUI" > "$T/gui2.log" 2>&1 & P=$!
sleep 6; orden "ventana 1200 800"; orden "fila"; orden "galgo 2"; orden "fila"; foto 13-tras-reiniciar 2
kill "$P" 2>/dev/null; wait "$P" 2>/dev/null; P=""
grep -E '^fila' "$T/gui2.log" | sed 's/^/  /'
python3 -c 'import json,sys; print("  pestanas_galgo:", json.dumps(json.load(open(sys.argv[1])).get("pestanas_galgo"), ensure_ascii=False))' "$T/gui-prefs.json"
