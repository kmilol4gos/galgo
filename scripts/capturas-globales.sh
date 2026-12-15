#!/bin/bash
# Pestañas globales: recorrido y capturas con la GUI de pruebas aislada (ignora el teclado real; roba el foco mientras
# dura). 18 agentes en 5 proyectos con la disposición guardada POR PROYECTO (versión anterior): al abrir, migra a una
# sola fila. Luego ⌘T con el foco en un agente de un proyecto (antes/después), ⌘T varias veces, ⌘1/⌘9/⌘[/⌘], ⌥2,
# clic en la barra lateral, reordenar, ⌘D y ⌘W, ⌘B, tema claro y ventana estrecha. Cada paso vuelca la fila al
# registro («fila: …») y el guion la imprime; al final, el workspace de las pestañas nuevas según el daemon.
# Daemon con socket corto en /tmp y HOME temporal: nada toca ~/.galgo.
#
# Uso: scripts/capturas-globales.sh <carpeta de salida> [--sin-compilar]
set -u
SALIDA="${1:?uso: capturas-globales.sh <salida> [--sin-compilar]}"; mkdir -p "$SALIDA"; SALIDA=$(cd "$SALIDA" && pwd)
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TD="${CARGO_TARGET_DIR:-$ROOT/target}"; TG="${GALGO_BANCO_GUI_TARGET:-/tmp/galgo-banco-gui}"
if [ "${2:-}" != "--sin-compilar" ]; then
  (cd "$ROOT" && cargo build --release -q -p galgo-cli -p galgo-daemon --features galgo-daemon/pruebas) || exit 1
  (cd "$ROOT/crates/galgo-gui" && CARGO_TARGET_DIR="$TG" cargo build --release -q --features pruebas) || exit 1
fi
G="$TD/release/galgo"; GUI="$TG/release/galgo-gui"
T=$(mktemp -d /tmp/ggl.XXXXXX); chmod 700 "$T"
H="$T/h"; D="$H/Development"
mkdir -p "$D/inventia" "$D/nexo" "$D/plataforma-sii" "$D/matrimonio" "$T/bin"
HOME_REAL="$HOME"   # Chrome usa el HOME de verdad (con otro, macOS saca «Keychain Not Found»)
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

# Agentes falsos (claude, pi, codex, opencode): anuncian su estado por hooks y su tarea con `galgo title`, y esperan.
ln -s "$G" "$T/bin/galgo"
cat > "$T/agente" <<'SH'
#!/bin/bash
h() { printf '%s\n' "$1" | galgo hook claude >/dev/null 2>&1; }
h '{"hook_event_name":"SessionStart"}'
case "$ESTADO" in
  libre) h '{"hook_event_name":"UserPromptSubmit","prompt":"hola"}'; h '{"hook_event_name":"Stop","last_assistant_message":"listo"}' ;;
  trabaja) h '{"hook_event_name":"UserPromptSubmit","prompt":"sigue"}' ;;
  necesita) h '{"hook_event_name":"UserPromptSubmit","prompt":"sigue"}'
            h '{"hook_event_name":"Notification","notification_type":"permission_prompt","message":"Claude needs your permission to use Bash"}' ;;
  termino) h '{"hook_event_name":"UserPromptSubmit","prompt":"sigue"}'; h '{"hook_event_name":"Stop","last_assistant_message":"listo"}' ;;
  falla) h '{"hook_event_name":"UserPromptSubmit","prompt":"sigue"}'; h '{"hook_event_name":"StopFailure","error":"rate_limit"}' ;;
esac
[ -n "${TAREA:-}" ] && galgo title "$TAREA" >/dev/null 2>&1
printf '\033[1m%s\033[0m · %s\n\n%s\n' "$0" "$ESTADO" "${TAREA:-}"
exec sleep 100000
SH
chmod +x "$T/agente"
# agente <nombre> <proyecto|-> <programa> <estado> [tarea]
agente() {
  local ws=(); [ "$2" != "-" ] && ws=(--workspace "$2")
  local cwd="$D/$2"; [ "$2" = "-" ] && cwd="$H"
  # Un lanzador por agente con el nombre del programa: la barra lo reconoce por el comando (claude, pi, …).
  mkdir -p "$T/a/$1"
  printf '#!/bin/bash\nexport ESTADO=%q TAREA=%q\nexec -a %q %q\n' "$4" "${5:-}" "$3" "$T/agente" > "$T/a/$1/$3"
  chmod +x "$T/a/$1/$3"
  "$G" spawn "$1" "${ws[@]}" --cwd "$cwd" -- "$T/a/$1/$3" >/dev/null
}
agente inv-stock-planner        inventia       claude   trabaja  "Plan de reposición por bodega"
agente inv-lent-reviewer        inventia       claude   necesita "Revisar el cálculo de lentes progresivos"
agente inv-api-programmer       inventia       codex    trabaja  "Endpoint de stock por sucursal"
agente inv-facturacion-tester   inventia       pi       termino  "Pruebas de boletas"
agente inv-docs                 inventia       opencode libre
agente inv-migraciones          inventia       claude   trabaja  "Migrar tabla de clientes"
agente coordinador              nexo           claude   trabaja  "Barra lateral densa"
agente planner                  nexo           pi       trabaja  "Definir contratos de navegación"
agente revisor-accesibilidad-y-contraste nexo  opencode termino  "Contraste de los 15 temas"
agente pruebas                  nexo           pi       falla    "e2e de pestañas"
agente auditor-facturacion-electronica plataforma-sii opencode trabaja "Validar reintentos y deduplicación"
agente sii-scraper              plataforma-sii codex    libre
agente sii-tests                plataforma-sii claude   termino  "Cubrir folios caducados"
agente web-astro                matrimonio     claude   libre    "Página de invitados"
agente programmer               matrimonio     claude   trabaja  "Formulario de confirmación"
agente fotos                    matrimonio     pi       libre
"$G" spawn shell --cwd "$H" -- bash --norc -i >/dev/null
"$G" spawn servidor --cwd "$D/matrimonio" -- bash --norc -c "while :; do echo \"\$(date +%T) GET / 200\"; sleep 2; done" >/dev/null
sleep 2
"$G" ls --json > "$T/ls.json"
python3 - "$T" "$D" <<'PY'
import json, sys
t, d = sys.argv[1], sys.argv[2]
panes = json.load(open(f"{t}/ls.json"))
grupos = {}
for p in panes:
    grupos.setdefault(p.get("workspace") or "", []).append(p["name"])
ws = []
for k, nombres in grupos.items():
    ws.append({"key": k, "explicit": bool(k), "folder": f"{d}/{k}" if k else None, "active": 0,
               "tabs": [{"focus": n, "tree": {"leaf": n}, "orden": i} for i, n in enumerate(nombres)]})
# Disposición de la versión anterior: una fila por proyecto (y Terminales), con el foco en coordinador.
json.dump({"workspaces": {"pestanas": 1, "workspaces": ws, "foco": "coordinador"}}, open(f"{t}/gui-prefs.json", "w"))
PY
"$G" ls 2>&1 | sed 's/^/  /' | head -30
paso() { echo "== $*"; }
: > "$T/ordenes"
GALGO_BIN="$G" GALGO_GUI_ORDENES="$T/ordenes" "$GUI" > "$T/gui.log" 2>&1 & P=$!
sleep 5
paso "abrir: la disposición por proyecto migra a una sola fila (por proyecto, Terminales al final; foco en coordinador)"
orden "ventana 1200 900"; orden "fila"; sleep 1
paso "foco en un agente de un proyecto (inv-lent-reviewer) y ⌘T"
orden "enfocar inv-lent-reviewer"; orden "fila"; foto 1-antes-cmdt 2
orden "tecla cmd+t"; sleep 2.5; orden "fila"; foto 2-despues-cmdt 1
paso "⌘T dos veces más"
orden "tecla cmd+t"; sleep 2; orden "tecla cmd+t"; sleep 2.5; orden "fila"
paso "⌘1, ⌘9, ⌘[, ⌘]"
orden "tecla cmd+1"; orden "fila"; orden "tecla cmd+9"; orden "fila"; orden "tecla cmd+["; orden "fila"; orden "tecla cmd+]"; orden "fila"; sleep 1
paso "⌥2 (primera pestaña del 2.º proyecto de la barra lateral) y clic en «planner» en la barra lateral"
orden "tecla alt+2"; orden "fila"; orden "barra-agente planner"; orden "fila"; sleep 1
paso "reordenar: arrastrar shell-2 sobre inv-stock-planner"
orden "arrastrar-pestana shell-2 inv-stock-planner"; orden "fila"; sleep 1
paso "⌘D en shell-3 (split) y ⌘W: cierra el panel, la pestaña sigue; ⌘W otra vez: se va la pestaña"
orden "enfocar shell-3"; orden "tecla cmd+d"; sleep 2.5; orden "fila"; foto 3-split 1
orden "tecla cmd+w"; sleep 2; orden "fila"; orden "tecla cmd+w"; sleep 2.5; orden "fila"
paso "⌘B: sin barra lateral, todo sigue en la fila"
orden "enfocar inv-lent-reviewer"; orden "tecla cmd+b"; foto 4-sin-barra 2
orden "tema catppuccin-latte"; foto 5-sin-barra-claro 1.5
orden "tecla cmd+b"; foto 6-claro 1.5
paso "ventana estrecha (riel compacto) y muchas pestañas"
orden "tema calido-ambar"; orden "ventana 900 900"; foto 7-estrecha 2
orden "fila"; sleep 1
kill "$P" 2>/dev/null; wait "$P" 2>/dev/null; P=""
grep -E '^fila|^guion: (tecla|barra|arrastrar)' "$T/gui.log" | sed 's/^/  /'
echo "== workspace de las pestañas nuevas según el daemon (deben ir sin proyecto)"
"$G" ls --json | python3 -c 'import json,sys; [print("  ", p["name"], "→", p.get("workspace")) for p in json.load(sys.stdin) if p["name"].startswith("shell")]'

CHROME="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
if [ -x "$CHROME" ]; then
  png() { HOME="$HOME_REAL" "$CHROME" --headless=new --use-mock-keychain --password-store=basic --disable-gpu --hide-scrollbars --user-data-dir="$T/chrome" --window-size="$3" --screenshot="$2" "file://$1" >/dev/null 2>&1; }
  png "$ROOT/docs/maquetas/calma-2026-12.html" "$SALIDA/maqueta-calma.png" 1296,1700
  for c in "$SALIDA"/[0-9]-*.png; do
    n=$(basename "$c" .png)
    cat > "$T/lado.html" <<HTML
<html><body style="margin:0;background:#0e0d0b;display:flex;gap:24px;padding:24px;font:13px -apple-system;color:#b9ae9e">
<div><div style="margin-bottom:8px">maqueta Calma</div><div style="width:1200px;height:900px;overflow:hidden;border-radius:12px">
<img src="file://$SALIDA/maqueta-calma.png" style="width:1296px;margin:-48px 0 0 -48px"></div></div>
<div><div style="margin-bottom:8px">galgo · $n</div><img src="file://$c" style="height:900px;border-radius:12px"></div>
</body></html>
HTML
    png "$T/lado.html" "$SALIDA/lado-$n.png" 2472,980 && echo "  lado a lado $SALIDA/lado-$n.png"
  done
fi
