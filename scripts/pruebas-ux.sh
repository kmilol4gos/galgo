#!/bin/bash
# Recorre la lista docs/pruebas-ux.md en una ventana aislada y deja una captura por paso para mirarla.
# No toca tu galgo ni usa tu teclado o ratón: la ventana ejecuta su guion (--features pruebas).
# Uso: scripts/pruebas-ux.sh <directorio-de-capturas> <carpeta-de-trabajo>
set -u
SALIDA="${1:?uso: pruebas-ux.sh <capturas> <carpeta>}"
CARPETA="${2:?falta la carpeta de trabajo}"
ROOT=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$SALIDA"
(cd "$ROOT" && cargo build --release -q 2>/dev/null) || exit 1
# El daemon de la batería lleva la feature «pruebas» (la GUI de pruebas no está junto a él): solo esta build acepta como
# persona cualquier galgo-gui. Va después del build normal, que es el que sobrescribe galgod.
(cd "$ROOT" && cargo build --release -q -p galgo-daemon --features pruebas 2>/dev/null) || exit 1
(cd "$ROOT/crates/galgo-gui" && CARGO_TARGET_DIR=/tmp/galgo-gui-pruebas cargo build -q --features pruebas 2>/dev/null) || exit 1
G="$ROOT/target/release/galgo"
GUI=/tmp/galgo-gui-pruebas/debug/galgo-gui
unset GALGO_PANE
cat > "$SALIDA/ventana.swift" <<'SWIFT'
import CoreGraphics
let l = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as! [[String: Any]]
for w in l where (w[kCGWindowOwnerPID as String] as? Int) == Int(CommandLine.arguments[1]) {
    let b = w[kCGWindowBounds as String] as! [String: Any]
    if (b["Width"] as! Double) > 600 && (b["Height"] as! Double) > 300 { print(w[kCGWindowNumber as String]!); break }
}
SWIFT
swiftc -o "$SALIDA/ventana" "$SALIDA/ventana.swift" || exit 1

T=""; P=""
# Cada daemon de la batería se anota aquí y se detiene al salir (también si la corrida falla o se interrumpe): sin esto,
# los del escenario que cierra solo su ventana quedaban vivos.
REGISTRO="$SALIDA/daemons.txt"; : > "$REGISTRO"
parar_todo() {
  local t n=0
  while read -r t; do [ -n "$t" ] && GALGO_SOCKET="$t/g.sock" "$G" stop >/dev/null 2>&1 && n=$((n+1)); done < "$REGISTRO"
  [ -s "$REGISTRO" ] && echo "daemons de la batería detenidos: $n de $(wc -l < "$REGISTRO" | tr -d ' ')"
  : > "$REGISTRO"
}
trap parar_todo EXIT INT TERM HUP
# Carpeta ya confiada para claude (el escenario 4 no debe encontrar diálogos de confianza).
DEMO_CLAUDE="${GALGO_DEMO_CLAUDE:-$CARPETA}"
nuevo() { # arranca un daemon aislado (y detiene el del escenario anterior, para no dejar ninguno vivo)
  [ -n "$T" ] && "$G" stop >/dev/null 2>&1
  T=$(mktemp -d); export GALGO_SOCKET="$T/g.sock"
  echo "$T" >> "$REGISTRO"
}
abrir() { # guion (líneas)
  printf '%s\n' "$@" > "$T/guion"
  GALGO_BIN="$G" GALGO_GUI_GUION="$T/guion" "$GUI" > "$T/gui.log" 2>&1 &
  P=$!
}
foto() { # nombre, segundos de espera
  /bin/sleep "$2"
  local w; w=$("$SALIDA/ventana" "$P")
  [ -n "$w" ] && screencapture -x -o -l "$w" "$SALIDA/$1.png" && sips -Z 1400 "$SALIDA/$1.png" >/dev/null && echo "  captura $1"
}
cerrar() { kill "$P" 2>/dev/null; wait "$P" 2>/dev/null; "$G" stop >/dev/null 2>&1; }

echo "1. abrir, ráfaga de tamaños"
nuevo; "$G" spawn shell --cwd "$CARPETA" -- /bin/zsh >/dev/null
abrir "esperar 24" "ventana 900 600" "ventana 1300 800" "ventana 800 500" "ventana 1200 750" "ventana 700 450" "ventana 1100 700"
foto 01-abrir 5; foto 02-tras-redimensionar 7; cerrar

echo "2. salida larga, split y pestaña nueva"
nuevo; "$G" spawn shell --cwd "$ROOT" -- /bin/zsh >/dev/null
abrir "esperar 24" "tecla cmd+d" "esperar 16" "tecla cmd+t"
/bin/sleep 3; "$G" send shell 'git log --oneline | head -30' >/dev/null
foto 03-salida-larga 2; foto 04-split 4; foto 05-pestana-nueva 5; cerrar

echo "3. vim y redimensionar"
nuevo; "$G" spawn shell --cwd "$ROOT" -- /bin/zsh >/dev/null
abrir "esperar 32" "ventana 800 500" "ventana 1100 700" "esperar 16"
/bin/sleep 3; "$G" send shell 'vim README.md' >/dev/null
foto 06-vim 3; foto 07-vim-redimensionado 5
"$G" send shell "$(printf '\033:q!')" >/dev/null; foto 08-tras-vim 3; cerrar

echo "4. claude y redimensionar (carpeta ya confiada; no se responde ningún diálogo)"
nuevo; "$G" spawn shell --cwd "$DEMO_CLAUDE" -- /bin/zsh >/dev/null
abrir "esperar 80" "ventana 800 500" "ventana 1100 700"
/bin/sleep 3; "$G" send shell 'claude --model haiku' >/dev/null
/bin/sleep 7; "$G" send shell 'en dos líneas: qué es una tupla en python; no escribas archivos' >/dev/null
foto 09-claude 9; foto 10-claude-redimensionado 8; cerrar

echo "5. proyecto: crear, agregar, cambiar"
# Cada paso va en su propia sesión de ventana: el guion avanza a su ritmo y no conviene depender de tiempos exactos.
# Cada captura cae en un estado estable (el guion espera mucho después de cada acción). El proyecto y sus paneles
# persisten entre sesiones: la disposición se guarda y el daemon sigue vivo (solo se cierra la ventana).
cerrar_ventana() { kill "$P" 2>/dev/null; wait "$P" 2>/dev/null; }
nuevo; "$G" spawn shell --cwd "$CARPETA" -- /bin/zsh >/dev/null
abrir "esperar 24" "tecla cmd+shift+n" "texto inventia" "esperar 400"
foto 11-dialogo-proyecto 12; cerrar_ventana
abrir "esperar 24" "tecla cmd+shift+n" "texto inventia" "tecla enter" "esperar 400"
foto 12-proyecto-creado 14; cerrar_ventana
abrir "esperar 24" "agregar" "esperar 400"
foto 13-menu-agregar 14; cerrar_ventana
abrir "esperar 24" "agregar" "elegir 0" "esperar 400"
foto 14-dos-terminales 16; cerrar_ventana
abrir "esperar 24" "ventana 700 480" "esperar 400"
foto 15-ventana-estrecha 12; cerrar
echo "6. quién me necesita: dos proyectos (píldoras), agentes en cada estado, Enter a otro proyecto, ventana estrecha y vacía"
# Los proyectos con nombre se crean en la GUI (⌘⇧N) y sus paneles se crean dentro con «+ Agregar»: así la GUI los pone en
# su proyecto. Luego cada terminal se convierte en un agente simulado (exec de una copia de zsh llamada claude; sus hooks
# salen de su propia shell). Las preferencias (gui-prefs.json) están junto al socket aislado.
nuevo
# Claude y PI «instalados» (stubs en el PATH antes de arrancar el daemon): el selector de un proyecto vacío ofrece tres
# tarjetas y la tecla 3 es Terminal, sin depender de lo que tenga instalado la máquina.
mkdir -p "$T/ofrece" && printf '#!/bin/sh\nwhile IFS= read -r l; do eval "$l"; done\n' | tee "$T/ofrece/claude" "$T/ofrece/pi" >/dev/null && chmod +x "$T/ofrece/claude" "$T/ofrece/pi"
export PATH="$T/ofrece:$PATH"
"$G" spawn shell --cwd "$CARPETA" -- /bin/zsh >/dev/null
mkdir -p "$T/bin" "$T/sin"; cp /bin/zsh "$T/bin/claude" && codesign -f -s - "$T/bin/claude" 2>/dev/null
printf '#!/bin/sh\nexec sleep 3600\n' > "$T/sin/claude"; chmod +x "$T/sin/claude"
# Un proyecto vacío pregunta quién trabaja: el primer panel es la tarjeta Terminal (3, con Claude y PI instalados).
abrir "esperar 24" "tecla cmd+shift+n" "texto plataforma" "tecla enter" "esperar 8" "tecla 3" "esperar 22" \
  "agregar" "elegir 0" "esperar 16" "agregar" "elegir 0" "esperar 16" "agregar" "elegir 0" "esperar 16" \
  "tecla cmd+shift+n" "texto optica" "tecla enter" "esperar 8" "tecla 3" "esperar 22" \
  "agregar" "elegir 0" "esperar 16" "agregar" "elegir 0" "esperar 16" "agregar" "elegir 0" "esperar 16" "esperar 8"
# La ventana avanza a su ritmo: se espera a que existan los 4 paneles de cada proyecto (hasta 150 s), no un tiempo fijo.
for _ in $(seq 150); do
  [ "$("$G" ls --json | python3 -c 'import json,sys; ws=[p.get("workspace") for p in json.load(sys.stdin)]; print(min(ws.count("plataforma"), ws.count("optica")))')" -ge 4 ] && break
  /bin/sleep 1
done
/bin/sleep 3; cerrar_ventana
# Paneles por proyecto (el primero de cada uno queda como shell normal).
ids() { "$G" ls --json | python3 -c 'import json,sys; ws=sys.argv[1]; print(" ".join(str(p["id"]) for p in sorted(json.load(sys.stdin), key=lambda p: p["id"]) if p.get("workspace")==ws))' "$1"; }
PL=($(ids plataforma)); OP=($(ids optica))
[ "${#PL[@]}" -ge 4 ] && [ "${#OP[@]}" -ge 4 ] || { echo "  no hay 4 paneles por proyecto: ${PL[*]} / ${OP[*]}"; cerrar; exit 1; }
D=${PL[1]}; T1=${PL[2]}; S=${PL[3]}; P=${OP[1]}; R=${OP[2]}; L=${OP[3]}
hook() { "$G" send "$1" "printf '%s' '$2' | nocorrect \"$G\" hook claude" >/dev/null; }
exec_en() { "$G" send "$1" "exec \"$T/bin/claude\" -f +m" >/dev/null; }
exec_en "$D"; exec_en "$T1"; "$G" send "$S" "exec \"$T/sin/claude\"" >/dev/null
exec_en "$P"; exec_en "$R"; exec_en "$L"
/bin/sleep 3
hook "$D" '{"hook_event_name":"Notification","notification_type":"permission_prompt","message":"¿borro la columna legacy?"}'
hook "$T1" '{"hook_event_name":"StopFailure","error":"falló el test de redondeo"}'
hook "$P" '{"hook_event_name":"UserPromptSubmit","prompt":"importa recetas"}'
hook "$R" '{"hook_event_name":"UserPromptSubmit","prompt":"revisa"}'
hook "$R" '{"hook_event_name":"Notification","notification_type":"idle_prompt"}'
hook "$L" '{"hook_event_name":"UserPromptSubmit","prompt":"catálogo"}'
/bin/sleep 3
# Con la ventana abierta: Enter sobre el primer agente (plataforma) deja sin seleccionar a planificador; luego planificador
# termina su turno (queda «terminó» sin ver) y la vista se vuelve a abrir. ↓↓ + Enter lo llevan a optica: la píldora cambia.
abrir "esperar 24" "tecla cmd+shift+j" "tecla enter" "esperar 40" "tecla cmd+shift+j" "esperar 16" "tecla down" "tecla down" "esperar 8" "tecla enter" "esperar 400"
# Resumen largo y multilínea con markdown: la fila debe mostrar solo su primera línea, sin marcas.
printf '%s\n' '**Catálogo listo**' '' '- tallas 36 a 46' '- `falta` revisar los precios' 'detalle que no se ve' > "$T/resumen.md"
/bin/sleep 8; "$G" send "$L" "\"$G\" done --summary \"\$(cat $T/resumen.md)\"" >/dev/null
foto 16-quien-me-necesita 12; foto 17-quien-enter-otro-proyecto 12; cerrar_ventana
# Barra estrecha con píldoras y sin la vista; luego la vista estrecha.
abrir "esperar 24" "ventana 700 480" "esperar 400"
foto 18-barra-estrecha-pildoras 10; cerrar_ventana
abrir "esperar 24" "ventana 700 480" "tecla cmd+shift+j" "esperar 400"
foto 19-quien-estrecha 12; cerrar_ventana
# Muchos agentes: 16 más en TRABAJANDO (22 filas). La selección baja con el teclado y debe quedar siempre a la vista.
for i in $(seq 1 16); do "$G" spawn "extra-$i" --cwd "$CARPETA" -- "$T/bin/claude" -f +m >/dev/null; done
/bin/sleep 3
for i in $(seq 1 16); do hook "extra-$i" '{"hook_event_name":"UserPromptSubmit","prompt":"tarea '$i'"}'; done
/bin/sleep 2
KEYS=(); for i in $(seq 1 15); do KEYS+=("tecla down"); done
abrir "esperar 24" "tecla cmd+shift+j" "esperar 20" "${KEYS[@]}" "esperar 400"
foto 21-quien-muchos-agentes 14; cerrar_ventana
nuevo; "$G" spawn shell --cwd "$CARPETA" -- /bin/zsh >/dev/null
abrir "esperar 24" "tecla cmd+shift+j" "esperar 400"
foto 20-quien-vacia 12; cerrar
"$G" stop >/dev/null 2>&1
echo "7. propuestas de agentes: aviso, recuadro, aprobada, rechazada, ventana estrecha"
# Un «claude» de mentira en el PATH (un shell que ejecuta lo que le llega, sin usar sus argumentos): aprobar crea agentes
# que no tocan el claude del usuario, y los mensajes de cada panel se pueden mandar con galgo send. Las
# propuestas salen del MCP real (galgo-mcp) desde la shell de cada panel, así que las valida el daemon de verdad.
nuevo; mkdir -p "$T/bin"; printf '#!/bin/sh\nwhile IFS= read -r l; do eval "$l"; done\n' > "$T/bin/claude"; chmod +x "$T/bin/claude"
export PATH="$T/bin:$PATH"
MCP="$ROOT/target/release/galgo-mcp"
"$G" spawn jefe --workspace plataforma --cwd "$CARPETA" -- "$T/bin/claude" >/dev/null
"$G" spawn otro --workspace plataforma --cwd "$CARPETA" -- "$T/bin/claude" >/dev/null
/bin/sleep 3
propone() { # panel, json de los argumentos
  "$G" send "$1" "printf '%s\n' '{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}' '{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/call\",\"params\":{\"name\":\"galgo_proponer\",\"arguments\":$2}}' | GALGO_PANE=$1 \"$MCP\"" >/dev/null
  /bin/sleep 2
}
propone jefe '{"agentes":[{"nombre":"revisor-1","papel":"revisa los tests","modelo":"haiku","instrucciones":"## Revisa\n- corre los tests de la GUI\n- no toques main\n- resume lo que encuentres en dos líneas"},{"nombre":"tester-2","papel":"prueba la vista","modelo":"sonnet"}]}'
propone otro '{"proyecto":"optica","agentes":[{"nombre":"docs-3","papel":"escribe la documentación"}]}'
abrir "esperar 24" "esperar 8"
foto 22-aviso-propuesta 6; cerrar_ventana
abrir "esperar 24" "propuesta" "esperar 16"
foto 23-recuadro-propuesta 8; cerrar_ventana
abrir "esperar 24" "propuesta" "tecla cmd+enter" "esperar 200"
foto 24-propuesta-aprobada 20; cerrar_ventana
abrir "esperar 24" "propuesta" "rechazar" "esperar 200"
foto 25-propuesta-rechazada 10; cerrar_ventana
propone jefe '{"agentes":[{"nombre":"docs-4","papel":"documenta el modo orquestador","instrucciones":"Primer párrafo con contexto largo para que se vea el desplazamiento.\n\nSegundo párrafo con más detalles sobre lo que hay que documentar y cómo.\n\nTercer párrafo: no toques el código, solo la documentación del modo orquestador en docs/."}]}'
abrir "esperar 24" "ventana 700 480" "propuesta" "esperar 16"
foto 26-recuadro-estrecho 8; cerrar
echo "8. retomar: «+ Agregar → Claude» en un proyecto creado en la ventana; reinicio; aviso y ⌘⇧R en la misma píldora"
# Claude de mentira: un shell que ejecuta lo que le llega y, al arrancar, imprime sus argumentos. Su sesión está en una
# carpeta de configuración de prueba (CLAUDE_CONFIG_DIR): retomar escribe «claude --resume <id>» en su terminal.
nuevo; mkdir -p "$T/bin" "$T/cfg/projects/prueba"
SESION=0f8c3a1e-2b4d-4c5e-9a7f-1234567890ab
touch "$T/cfg/projects/prueba/$SESION.jsonl"
printf '#!/bin/sh\necho "claude-de-mentira $*"\nwhile IFS= read -r l; do eval "$l"; done\n' > "$T/bin/claude"; chmod +x "$T/bin/claude"
export PATH="$T/bin:$PATH" CLAUDE_CONFIG_DIR="$T/cfg"
# El shell de login de zsh reordena el PATH con su perfil (path_helper) y el «claude» real quedaría delante del de
# mentira. Un .zshrc de prueba (ZDOTDIR) pone el stub primero después de ese perfil.
mkdir -p "$T/zdot"; printf 'export PATH="%s:$PATH"\nPROMPT="❯ "\n' "$T/bin" > "$T/zdot/.zshrc"; export ZDOTDIR="$T/zdot"
# Un prompt de una sola marca (❯): así el daemon sabe que la línea está libre, como con un prompt de verdad.
"$G" spawn shell8 --cwd "$CARPETA" -- /bin/zsh >/dev/null
# En la ventana: proyecto nuevo, y «+ Agregar → Claude» (el segundo elemento del menú).
abrir "esperar 24" "tecla cmd+shift+n" "texto retomar8" "tecla enter" "esperar 8" "tecla 1" "esperar 24" "esperar 8"
foto 25-menu-agregar 58; foto 26-agregar-claude-proyecto 30; cerrar_ventana
# La sesión llega por el hook de arranque, desde el propio panel de Claude. Se busca por nombre: el hook aún no lo marca agente.
NOMBRE_CLAUDE=$("$G" ls --json | python3 -c 'import json,sys; print(next((p["name"] for p in json.load(sys.stdin) if p.get("workspace")=="retomar8" and p["name"].startswith("claude")), ""))')
"$G" send "$NOMBRE_CLAUDE" "printf '%s\n' '{\"hook_event_name\":\"SessionStart\",\"source\":\"startup\",\"session_id\":\"$SESION\"}' | \"$G\" hook claude" >/dev/null
/bin/sleep 2
# Reinicio del daemon (con los scripts): la sesión queda guardada; la GUI guardó el sitio del panel al cerrar.
"$G" stop >/dev/null 2>&1; /bin/sleep 1; "$G" ls --json > "$SALIDA/ls-tras-reinicio.json" 2>&1
abrir "esperar 24" "esperar 16"
foto 27-aviso-retomar 8; "$G" ls --json > "$SALIDA/ls-27.json" 2>&1; cerrar_ventana
abrir "esperar 24" "esperar 16" "tecla cmd+shift+r" "esperar 60"
foto 28-retomado 12; cerrar
echo "9. maqueta «de cero a un equipo»: nuevo proyecto con carpeta; ruta inexistente; quién trabaja; equipo con estados; aviso; encargo"
# Un «claude» y un «pi» de mentira en el PATH (shells que ejecutan lo que les llega): el selector ofrece los instalados.
nuevo; mkdir -p "$T/bin" "$T/zdot"
printf '#!/bin/sh\necho "claude-de-mentira $*"\nwhile IFS= read -r l; do eval "$l"; done\n' > "$T/bin/claude"; chmod +x "$T/bin/claude"
printf '#!/bin/sh\necho "pi-de-mentira $*"\nwhile IFS= read -r l; do eval "$l"; done\n' > "$T/bin/pi"; chmod +x "$T/bin/pi"
printf 'export PATH="%s:$PATH"\nPROMPT="❯ "\n' "$T/bin" > "$T/zdot/.zshrc"
export PATH="$T/bin:$PATH" ZDOTDIR="$T/zdot"
"$G" spawn sitio9 --cwd "$CARPETA" -- /bin/zsh >/dev/null
# 9a. El diálogo: nombre escrito; la carpeta se prellena con la de la terminal enfocada (sin crear nada).
abrir "esperar 24" "tecla cmd+shift+n" "texto maqueta9" "esperar 2"
foto 29-nuevo-proyecto 26; cerrar_ventana
# 9b. Una ruta que no existe es un error en su campo; no se crea nada.
abrir "esperar 24" "tecla cmd+shift+n" "texto maqueta9" "carpeta /no/existe/jamas" "tecla enter" "esperar 2"
foto 30-ruta-inexistente 30; cerrar_ventana
# 9c. Una sola sesión: «maqueta9» con su carpeta; el proyecto vacío pregunta; «1» lanza Claude; luego el equipo, el aviso y el encargo.
# (Una línea del guion = 250 ms: «esperar 240» son 60 s. La tecla 1 llega después de la captura del selector.)
abrir "esperar 24" "tecla cmd+shift+n" "texto maqueta9" "tecla enter" "esperar 240" "tecla 1" "esperar 120"
foto 31-quien-trabaja 30
foto 32-claude-en-el-proyecto 42
"$G" ls --json > "$SALIDA/ls-32.json" 2>&1
NOMBRE_C9=$("$G" ls --json | python3 -c 'import json,sys; print(next((p["name"] for p in json.load(sys.stdin) if p.get("workspace")=="maqueta9" and p["name"].startswith("claude")), ""))')
"$G" send "$NOMBRE_C9" "printf '%s\n' '{\"hook_event_name\":\"SessionStart\",\"source\":\"startup\",\"session_id\":\"0f8c3a1e-2b4d-4c5e-9a7f-1234567890ab\"}' | \"$G\" hook claude" >/dev/null
"$G" spawn pi9 --workspace maqueta9 --cwd "$CARPETA" -- "$T/bin/pi" >/dev/null
/bin/sleep 2
"$G" send pi9 "printf '%s\n' '{\"type\":\"session_start\",\"idle\":true}' | \"$G\" hook pi" >/dev/null
/bin/sleep 1
"$G" send "$NOMBRE_C9" "\"$G\" delegate pi9 'revisa suma.py' >/dev/null 2>&1" >/dev/null
/bin/sleep 2
"$G" send "$NOMBRE_C9" "printf '%s\n' '{\"hook_event_name\":\"Notification\",\"notification_type\":\"permission_prompt\",\"message\":\"¿Prefieres que actualice también las pruebas?\"}' | \"$G\" hook claude" >/dev/null
/bin/sleep 2
foto 33-equipo-y-encargo 15
cerrar_ventana
echo "capturas en $SALIDA: hay que mirarlas una a una"

