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
# Carpeta ya confiada para claude (el escenario 4 no debe encontrar diálogos de confianza).
DEMO_CLAUDE="${GALGO_DEMO_CLAUDE:-$CARPETA}"
nuevo() { # arranca un daemon aislado (y detiene el del escenario anterior, para no dejar ninguno vivo)
  [ -n "$T" ] && "$G" stop >/dev/null 2>&1
  T=$(mktemp -d); export GALGO_SOCKET="$T/g.sock"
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
nuevo; "$G" spawn shell --cwd "$CARPETA" -- /bin/zsh >/dev/null
mkdir -p "$T/bin" "$T/sin"; cp /bin/zsh "$T/bin/claude" && codesign -f -s - "$T/bin/claude" 2>/dev/null
printf '#!/bin/sh\nexec sleep 3600\n' > "$T/sin/claude"; chmod +x "$T/sin/claude"
abrir "esperar 24" "tecla cmd+shift+n" "texto plataforma" "tecla enter" "esperar 30" \
  "agregar" "elegir 0" "esperar 16" "agregar" "elegir 0" "esperar 16" "agregar" "elegir 0" "esperar 16" \
  "tecla cmd+shift+n" "texto optica" "tecla enter" "esperar 30" \
  "agregar" "elegir 0" "esperar 16" "agregar" "elegir 0" "esperar 16" "agregar" "elegir 0" "esperar 16" "esperar 8"
/bin/sleep 56; cerrar_ventana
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
echo "capturas en $SALIDA: hay que mirarlas una a una"
