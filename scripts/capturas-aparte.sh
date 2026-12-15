#!/bin/bash
# Pestañas aparte (como Rex con herdr dentro): recorrido y capturas con la GUI de pruebas aislada (ignora el teclado
# real; roba el foco mientras dura). 18 agentes en 5 workspaces y 2 terminales sueltas, con la disposición guardada
# como la deja main (fila global: todo en «»): al abrir, migra (agentes a sus workspaces en galgo, sueltas a pestañas
# aparte). Luego: ⌘T desde galgo, ⌘D/⌘W en la aparte, aviso «! 1», ⌘⇧J ida y vuelta, ⌘1/⌘]/⌥2, menús Mover/Sacar,
# arrastres (reordenar, a otro workspace, a la fila, sobre un panel = split), splits en galgo (⌘D, ⌘W), agente lanzado a mano en una aparte (oferta), ⌘⇧T, tema claro,
# ventana estrecha y reinicio de la GUI. Cada paso vuelca la fila al registro («fila: …») y el guion lo imprime.
# Daemon con socket corto en /tmp y HOME temporal: nada toca ~/.galgo.
#
# Uso: scripts/capturas-aparte.sh <carpeta de salida> [--sin-compilar]
set -u
SALIDA="${1:?uso: capturas-aparte.sh <salida> [--sin-compilar]}"; mkdir -p "$SALIDA"; SALIDA=$(cd "$SALIDA" && pwd)
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TD="${CARGO_TARGET_DIR:-$ROOT/target}"; TG="${GALGO_BANCO_GUI_TARGET:-/tmp/galgo-banco-gui}"
if [ "${2:-}" != "--sin-compilar" ]; then
  (cd "$ROOT" && cargo build --release -q -p galgo-cli -p galgo-daemon --features galgo-daemon/pruebas) || exit 1
  (cd "$ROOT/crates/galgo-gui" && CARGO_TARGET_DIR="$TG" cargo build --release -q --features pruebas) || exit 1
fi
G="$TD/release/galgo"; GUI="$TG/release/galgo-gui"
T=$(mktemp -d /tmp/gap.XXXXXX); chmod 700 "$T"
H="$T/h"; D="$H/Development"
mkdir -p "$D/inventia" "$D/nexo" "$D/plataforma-sii" "$D/matrimonio" "$D/blog" "$T/bin"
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
agente blog-editor              blog           claude   libre    "Reseña de diciembre"
agente blog-imagenes            blog           pi       termino  "Portadas"
"$G" spawn shell --cwd "$H" -- bash --norc -i >/dev/null
"$G" spawn servidor --cwd "$D/matrimonio" -- bash --norc -c "while :; do echo \"\$(date +%T) GET / 200\"; sleep 2; done" >/dev/null
sleep 2
"$G" ls --json > "$T/ls.json"
python3 - "$T" "$D" <<'PY'
import json, sys
t, d = sys.argv[1], sys.argv[2]
panes = json.load(open(f"{t}/ls.json"))
# Como lo guarda main (pestañas globales): todas las pestañas en la clave «», por workspace y las sueltas al final, y
# cada workspace guardado aparte, sin pestañas. Una pestaña mezclada: shell con coordinador al lado.
orden = sorted(panes, key=lambda p: (p.get("workspace") is None, p.get("workspace") or "", p["id"]))
tabs = []
for p in orden:
    if p["name"] == "coordinador":
        continue
    if p["name"] == "shell":
        tabs.append({"focus": "shell", "tree": {"split": {"v": True, "r": 0.5, "a": {"leaf": "shell"}, "b": {"leaf": "coordinador"}}}})
    else:
        tabs.append({"focus": p["name"], "tree": {"leaf": p["name"]}})
for i, tab in enumerate(tabs):
    tab["orden"] = i
ws = [{"key": "", "explicit": False, "folder": None, "active": 0, "tabs": tabs}]
for k in sorted({p["workspace"] for p in panes if p.get("workspace")}):
    ws.append({"key": k, "explicit": True, "folder": f"{d}/{k}", "active": 0, "tabs": []})
json.dump({"workspaces": {"pestanas": 1, "workspaces": ws, "foco": "inv-lent-reviewer"}}, open(f"{t}/gui-prefs.json", "w"))
PY
"$G" ls 2>&1 | sed 's/^/  /' | head -30
paso() { echo "== $*"; orden "fila"; }
id_de() { "$G" ls --json | python3 -c "import json,sys; print(next(p['id'] for p in json.load(sys.stdin) if p['name']=='$1'))"; }
: > "$T/ordenes"
GALGO_BIN="$G" GALGO_GUI_ORDENES="$T/ordenes" "$GUI" > "$T/gui.log" 2>&1 & P=$!
sleep 5
orden "ventana 1200 900"; sleep 1
paso "abrir: migración desde la fila global (agentes a sus workspaces, sueltas a pestañas aparte; coordinador sale del split)"
orden "enfocar inv-lent-reviewer"; foto 1-galgo 2.5
paso "⌘T desde galgo (foco en inv-lent-reviewer, que te necesita)"
orden "tecla cmd+t"; sleep 2.5; foto 2-aparte-nueva-aviso 1
paso "⌘D en la pestaña aparte"
orden "tecla cmd+d"; sleep 2.5; foto 3-aparte-split 1
paso "⌘W cierra el panel del split; la pestaña sigue"
orden "tecla cmd+w"; sleep 2
paso "⌘⇧J: al agente que te necesita"
orden "tecla cmd+shift+j"; sleep 1
paso "⌘⇧J otra vez: de vuelta"
orden "tecla cmd+shift+j"; sleep 1
paso "⌘1 (galgo), ⌘] (siguiente), ⌘[ (anterior), ⌘9 (última)"
orden "tecla cmd+1"; orden "fila"; orden "tecla cmd+]"; orden "fila"; orden "tecla cmd+["; orden "fila"; orden "tecla cmd+9"; sleep 1
paso "⌥2: segundo workspace de la barra lateral; clic en «planner»: la fila no cambia"
orden "tecla alt+2"; orden "fila"; orden "barra-agente planner"; sleep 1
paso "reordenar pestañas aparte: servidor delante de shell"
orden "arrastrar-pestana servidor shell"; sleep 1
paso "menú de una pestaña aparte (Llevar a…)"
orden "tecla cmd+9"; sleep 1; orden "puntero 700 40"; orden "menu-panel $(id_de shell-2)"; foto 4-menu-llevar 1.5; orden "tecla esc"
paso "menú de un agente de galgo (Sacar a pestaña)"
orden "barra-agente inv-docs"; sleep 1; orden "puntero 160 470"; orden "menu-panel $(id_de inv-docs)"; foto 5-menu-sacar 1.5
paso "Sacar a pestaña: inv-docs (elige «Sacar a pestaña» en el menú)"
orden "elegir 5"; sleep 2.5
paso "arrastrar en la barra lateral: web-astro sobre la cabecera de nexo (otro workspace)"
orden "barra-agente web-astro"; sleep 1; orden "agarrar web-astro"; orden "puntero 150 640"; orden "sobre proyecto nexo"; foto 6-arrastre-workspace 1.5
orden "soltar"; sleep 2.5
paso "arrastrar en la barra lateral: planner delante de coordinador (reordenar)"
orden "agarrar planner"; orden "sobre agente coordinador"; orden "soltar"; sleep 1.5
paso "arrastrar un agente a la fila de arriba: fotos sale a pestaña aparte"
orden "agarrar fotos"; orden "puntero 760 22"; orden "sobre fila"; foto 7-arrastre-fila 1.5
orden "soltar"; sleep 2.5
paso "Esc cancela un arrastre"
orden "agarrar sii-tests"; orden "sobre proyecto inventia"; orden "tecla esc"; orden "soltar"; sleep 1
paso "split en galgo: arrastrar planner sobre la mitad derecha de coordinador"
orden "barra-agente coordinador"; sleep 1; orden "agarrar planner"; orden "puntero 1000 420"; orden "sobre der coordinador"; foto 7b-arrastre-split 1.5
orden "soltar"; sleep 2.5; foto 7c-galgo-split 2
paso "clic en planner y en coordinador en la barra lateral: los enfoca sin deshacer el split"
orden "barra-agente planner"; orden "fila"; orden "barra-agente coordinador"; sleep 1
paso "⌘D dentro del split (tres paneles) y ⌘W (con confirmación) lo cierra"
orden "tecla cmd+d"; sleep 2.5; foto 7d-galgo-split-cmdd 1; orden "tecla cmd+w"; sleep 0.5; orden "tecla enter"; sleep 1.5
paso "un agente lanzado a mano en una pestaña aparte (claude sin workspace): insignia y oferta"
mkdir -p "$T/a/manual"; printf '#!/bin/bash\nexport ESTADO=trabaja TAREA=%q\nexec -a claude %q\n' "Revisar el README" "$T/agente" > "$T/a/manual/claude"; chmod +x "$T/a/manual/claude"
"$G" spawn shell-9 --cwd "$D/blog" -- "$T/a/manual/claude" >/dev/null; sleep 3
orden "enfocar shell-9"; foto 8-agente-a-mano 2
paso "⌘W y ⌘⇧T: reabrir la pestaña cerrada"
orden "enfocar shell-2"; orden "tecla cmd+w"; sleep 2; orden "fila"; orden "tecla cmd+shift+t"; sleep 2.5
paso "tema claro: galgo y una aparte"
orden "tema catppuccin-latte"; orden "tecla cmd+1"; orden "barra-agente inv-lent-reviewer"; foto 9-galgo-claro 2
orden "barra-agente coordinador"; foto 9b-galgo-split-claro 1.5
orden "enfocar servidor"; foto 10-aparte-claro 1.5
paso "ventana estrecha (riel compacto) en galgo"
orden "tema calido-ambar"; orden "ventana 900 900"; orden "tecla cmd+1"; orden "barra-agente inv-lent-reviewer"; foto 11-estrecha 2
orden "barra-agente coordinador"; foto 11b-estrecha-split 1.5
orden "ventana 1200 900"; sleep 1
paso "antes de reiniciar la GUI"
sleep 1.5
kill "$P" 2>/dev/null; wait "$P" 2>/dev/null; P=""
grep -E '^fila|^guion: (tecla|barra|arrastrar|agarrar|sobre|soltar|elegir|menu)|^== ' "$T/gui.log" | sed 's/^/  /'
cp "$T/gui.log" "$SALIDA/gui-1.log"
echo "== reinicio de la GUI (el daemon sigue): la fila y los workspaces vuelven"
: > "$T/ordenes"
GALGO_BIN="$G" GALGO_GUI_ORDENES="$T/ordenes" "$GUI" > "$T/gui2.log" 2>&1 & P=$!
sleep 6; orden "ventana 1200 900"; orden "fila"; foto 12-tras-reiniciar 2
kill "$P" 2>/dev/null; wait "$P" 2>/dev/null; P=""
grep -E '^fila' "$T/gui2.log" | sed 's/^/  /'
echo "== workspace de cada panel según el daemon"
"$G" ls --json | python3 -c 'import json,sys; [print("  ", p["name"], "→", p.get("workspace")) for p in json.load(sys.stdin)]'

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
