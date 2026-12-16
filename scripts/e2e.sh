#!/usr/bin/env bash
# Prueba de extremo a extremo: daemon real, PTYs reales.
# Uso: cargo build && scripts/e2e.sh
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
export PATH="$ROOT/target/debug:$PATH"
TMP=$(mktemp -d)
export GALGO_SOCKET="$TMP/galgo.sock"
export GALGO_ORPHAN_SECS=1
# Nunca el daemon del usuario: sin GALGO_SOCKET, galgo usa ~/.galgo/galgo.sock. Con HOME dentro de $TMP, un descuido
# futuro cae en un socket de prueba y no en los paneles reales.
HOME_REAL="$HOME"
export HOME="$TMP/home"
mkdir -p "$HOME"
pass=0
fail=0
skipped=0

check() { # descripción, código de salida
  if [ "$2" = "0" ]; then echo "  ok    $1"; pass=$((pass + 1));
  elif [ "$2" = "77" ]; then echo "  omitido $1 (falta el programa)"; skipped=$((skipped + 1));
  else echo "  FALLA $1"; fail=$((fail + 1)); fi
}
# B6: cada daemon que el script arranca (uno por socket de $TMP) se detiene antes de borrar $TMP. Un
# `galgo ls` posterior vuelve a arrancar uno, así que se para cada socket que exista, no solo el de la sección actual.
cleanup() {
  for sock in $(find "$TMP" -name '*.sock' 2>/dev/null) "$GALGO_SOCKET"; do
    GALGO_SOCKET="$sock" galgo stop >/dev/null 2>&1
  done
  rm -rf "$TMP"
}
trap cleanup EXIT
trap 'exit 130' INT TERM HUP

echo "1. wait recibe el resultado del worker apenas termina"
galgo spawn mgr -- bash --norc >/dev/null
galgo spawn w1 --manager mgr -- bash --norc >/dev/null
( galgo wait w1 --pane mgr --timeout 10 > "$TMP/wait1" 2>&1 ) &
WPID=$!
sleep 0.5
galgo send w1 'galgo done --summary "listo: 2 comentarios"'
wait $WPID
grep -q "w1: listo: 2 comentarios" "$TMP/wait1"; check "wait devuelve el resumen" $?

echo "2. wait sobre un worker que ya terminó vuelve de inmediato"
galgo wait w1 --pane mgr --timeout 2 >/dev/null 2>&1; check "no se cuelga" $?

echo "3. wait con tiempo agotado falla con mensaje claro"
galgo spawn w3 -- bash --norc >/dev/null
galgo wait w3 --pane mgr --timeout 1 2>&1 | grep -q "tiempo agotado"; check "informa timeout" $?

echo "4. entrega sin confirmar se marca como huérfana, y ack la limpia"
galgo spawn mgr4 -- bash --norc >/dev/null
galgo spawn w4 --manager mgr4 -- bash --norc >/dev/null
galgo send w4 'galgo done --summary "resultado4"'
sleep 2.5
galgo ls | grep mgr4 | grep -q "ENTREGA SIN CONFIRMAR"; check "ls marca la espera huérfana" $?
ID=$(galgo inbox --pane mgr4 | sed -n 's/^#\([0-9]*\) .*/\1/p' | head -1)
galgo inbox --pane mgr4 | grep -q "resultado4"; check "inbox muestra el resultado" $?
galgo ack "$ID" --pane mgr4 >/dev/null
galgo ls | grep mgr4 | grep -q "ENTREGA"; [ $? -ne 0 ]; check "tras ack ya no es huérfana" $?

echo "5. inject escribe el resultado en el manager cuando está idle (el manager es un agente con hooks)"
# Agente falso: avisa que está libre con Stop y guarda cada línea que recibe (lo pegado) en un archivo.
mkdir -p "$TMP/fake5" && cat > "$TMP/fake5/claude" <<FAKE_EOF
#!/bin/sh
echo '{"hook_event_name":"Stop"}' | galgo hook claude >/dev/null 2>&1
while printf '> '; IFS= read -r linea; do printf '%s\n' "\$linea" >> "$TMP/fake5/recibido"; echo '{"hook_event_name":"Stop"}' | galgo hook claude >/dev/null 2>&1; done
FAKE_EOF
chmod +x "$TMP/fake5/claude"
galgo spawn mgr5 --inject -- "$TMP/fake5/claude" >/dev/null
galgo spawn w5 --manager mgr5 -- bash --norc >/dev/null
sleep 4
galgo send w5 'galgo done --summary "hecho5"'
ok=0; for i in $(seq 1 60); do galgo read mgr5 | tr '\n' ' ' | grep -q "⟦galgo w5 terminó⟧.*│ hecho5" && { ok=1; break; }; sleep 0.25; done
[ $ok = 1 ]; check "mensaje inyectado" $?
# El falso no activa el pegado delimitado y lee línea a línea: las reglas y el resultado le llegan en UNA línea.
[ "$(wc -l < "$TMP/fake5/recibido" | tr -d ' ')" = 1 ] && grep -q "⟦galgo formato⟧ Entregas.*⟦galgo w5 terminó⟧ │ hecho5" "$TMP/fake5/recibido"; check "sin pegado delimitado, la entrega llega en una sola línea (un solo read)" $?

echo "6. inject espera si el manager está trabajando y entrega al quedar idle"
galgo spawn w6 --manager mgr5 -- bash --norc >/dev/null
galgo status working --pane mgr5
galgo send w6 'galgo done --summary "hecho6"'
sleep 4
galgo read mgr5 | grep -q "hecho6"; [ $? -ne 0 ]; check "no interrumpe mientras trabaja" $?
galgo status idle --pane mgr5
ok=0; for i in $(seq 1 60); do galgo read mgr5 | tr '\n' ' ' | grep -q "⟦galgo w6 terminó⟧.*│ hecho6" && { ok=1; break; }; sleep 0.25; done
[ $ok = 1 ]; check "se entrega al quedar idle" $?

echo "7. un worker que muere sin reportar avisa al manager"
galgo spawn mgr7 -- bash --norc >/dev/null
galgo spawn w7 --manager mgr7 -- bash --norc >/dev/null
galgo send w7 'exit'
sleep 1
galgo inbox --pane mgr7 | grep -q "w7 \[exited\]"; check "mensaje exited en el inbox" $?
galgo ls | grep w7 | grep -q exited; check "estado exited" $?

echo "8. read devuelve la pantalla del panel"
galgo send mgr 'echo hola-galgo'
sleep 0.5
galgo read mgr | grep -q "hola-galgo"; check "lee la salida" $?

echo "9. fallo explícito y errores de uso"
galgo spawn w9 --manager mgr -- bash --norc >/dev/null
galgo send w9 'galgo done --failed --summary "no compila"'
galgo wait w9 --pane mgr --timeout 2 | grep -q "no compila"; check "done --failed llega" $?
galgo spawn mgr -- bash 2>&1 | grep -q "ya existe"; check "rechaza nombre duplicado" $?
galgo read no-existe 2>&1 | grep -q "no encontrado"; check "error por panel inexistente" $?

# Revisión 17, A2: un hook solo vale si lo emite el agente de su propio panel. Por eso los hooks de estas pruebas
# salen DENTRO del panel: la orden se escribe en la shell del panel y se espera a que acabe.
en_panel() {  # en_panel <panel> <orden>: ejecuta la orden dentro del panel, espera y escribe su salida
  local p="$1"; shift
  local f="$TMP/ep.$$.$RANDOM"
  galgo send "$p" "{ $*; } >$f.out 2>&1; echo listo >$f.ok" >/dev/null
  local i; for i in $(seq 1 "${EP_TIMEOUT:-200}"); do [ -f "$f.ok" ] && break; sleep 0.05; done   # EP_TIMEOUT: décimas de segundo / 20
  cat "$f.out" 2>/dev/null; rm -f "$f.ok" "$f.out"
}
hook() { en_panel "$1" "printf '%s\\n' '$(cat)' | galgo hook claude"; }                       # JSON por stdin, desde el panel
hook_en() { en_panel "$1" "printf '%s\\n' '$(cat)' | galgo hook $2"; }                         # hook_en <panel> <agente>
hook_directo() { GALGO_PANE="$1" galgo hook claude; }   # solo para probar el comportamiento sin daemon
rpc_en() { en_panel "$1" "python3 $TMP/rpc.py '$2'"; }   # una solicitud al socket, desde el panel
mkdir -p "$TMP" && cat > "$TMP/rpc.py" <<'RPC_EOF'
import json, os, socket, sys
s = socket.socket(socket.AF_UNIX); s.connect(os.environ["GALGO_SOCKET"]); s.sendall((sys.argv[1] + "\n").encode()); buf = b""
while not buf.endswith(b"\n"):
    d = s.recv(65536)
    if not d:
        break
    buf += d
print(buf.decode().strip())
RPC_EOF

echo "10. hooks de Claude Code: estado y entrega al manager"
galgo spawn mgr10 -- bash --norc >/dev/null
galgo spawn w10 --manager mgr10 -- bash --norc >/dev/null
echo '{"hook_event_name":"UserPromptSubmit","prompt":"haz X"}' | hook w10
galgo ls | grep w10 | grep -q working; check "UserPromptSubmit -> working" $?
echo '{"hook_event_name":"Notification","notification_type":"permission_prompt","message":"Claude needs your permission to use Bash"}' | hook w10
galgo ls | grep w10 | grep -q blocked; check "permission_prompt -> blocked" $?
galgo wait w10 --pane mgr10 --timeout 2 | grep -q "necesita tu permiso"; check "el manager se entera del bloqueo (wait vuelve)" $?
echo '{"hook_event_name":"PostToolUse","tool_name":"Bash"}' | hook w10
galgo ls | grep w10 | grep -q working; check "PostToolUse tras aprobar -> working" $?
echo '{"hook_event_name":"Stop","last_assistant_message":"terminé la tarea 10: 3 archivos"}' | hook w10
galgo ls | grep w10 | grep -q done; check "Stop -> done" $?
galgo wait w10 --pane mgr10 --timeout 2 | grep -q "terminé la tarea 10: 3 archivos"; check "el manager recibe lo último que dijo el worker" $?

echo "11. Stop tras un galgo done explícito no duplica el mensaje"
galgo spawn mgr11 -- bash --norc >/dev/null
galgo spawn w11 --manager mgr11 -- bash --norc >/dev/null
# El done y el Stop van en una sola orden: cada escritura en el panel cuenta como tarea nueva (reinicia el turno).
en_panel w11 "galgo done --summary explícito; echo '{\"hook_event_name\":\"Stop\",\"last_assistant_message\":\"otro texto\"}' | galgo hook claude"
[ "$(galgo inbox --pane mgr11 | grep -c '^#')" = "1" ]; check "un solo mensaje en el inbox" $?

echo "12. StopFailure llega como fallo"
galgo spawn mgr12 -- bash --norc >/dev/null
galgo spawn w12 --manager mgr12 -- bash --norc >/dev/null
echo '{"hook_event_name":"StopFailure","error":"rate_limit"}' | hook w12
galgo inbox --pane mgr12 | grep -q "w12 \[failed\].*rate_limit"; check "mensaje failed con el motivo" $?

echo "13. el hook nunca hace ruido ni rompe a Claude"
out=$(echo '{"hook_event_name":"Stop"}' | env -u GALGO_PANE galgo hook claude 2>&1); rc=$?
[ "$rc" = "0" ] && [ -z "$out" ]; check "fuera de galgo: exit 0 y sin salida" $?
out=$(echo '{"hook_event_name":"Stop"}' | GALGO_PANE=no-existe galgo hook claude 2>&1); rc=$?
[ "$rc" = "0" ] && [ -z "$out" ]; check "panel desconocido: exit 0 y sin salida" $?
out=$(echo 'esto no es json' | hook w10 2>&1); rc=$?
[ "$rc" = "0" ] && [ -z "$out" ]; check "entrada inválida: exit 0 y sin salida" $?

echo "14. instalar y quitar los hooks en settings.json"
export CLAUDE_CONFIG_DIR="$TMP/cc"
mkdir -p "$CLAUDE_CONFIG_DIR"
S="$CLAUDE_CONFIG_DIR/settings.json"
echo '{"model":"opus","hooks":{"Stop":[{"hooks":[{"type":"command","command":"say listo"}]}]}}' > "$S"
cp "$S" "$TMP/original.json"
galgo hooks install claude --dry-run >/dev/null; cmp -s "$S" "$TMP/original.json"; check "--dry-run no escribe nada" $?
galgo hooks install claude </dev/null 2>&1 | grep -q -- "--yes"; check "sin terminal pide --yes en vez de escribir" $?
cmp -s "$S" "$TMP/original.json"; check "y el archivo sigue intacto" $?
galgo hooks install claude --yes >/dev/null
grep -q "hook claude" "$S" && grep -q "say listo" "$S" && grep -q '"model": "opus"' "$S"; check "instala y conserva lo del usuario" $?
[ -f "$S.galgo-bak" ] || [ -f "$CLAUDE_CONFIG_DIR/settings.json.galgo-bak" ]; check "deja un respaldo" $?
galgo hooks install claude --yes | grep -q "Ya está instalado"; check "segunda instalación no cambia nada" $?
galgo hooks status claude | grep -q "✓ Stop"; check "status reconoce la instalación" $?
galgo hooks uninstall claude --yes >/dev/null
! grep -q "hook claude" "$S" && grep -q "say listo" "$S"; check "uninstall quita solo lo de galgo" $?
echo '{oops' > "$S"
galgo hooks install claude --yes 2>&1 | grep -q "no es JSON válido"; check "JSON inválido: avisa" $?
[ "$(cat "$S")" = '{oops' ]; check "y no toca el archivo" $?
unset CLAUDE_CONFIG_DIR

echo "15. sin daemon, el hook sigue en silencio y no arranca uno"
galgo stop >/dev/null 2>&1
sleep 0.5
out=$(echo '{"hook_event_name":"Stop","last_assistant_message":"x"}' | hook_directo w10 2>&1); rc=$?
[ "$rc" = "0" ] && [ -z "$out" ]; check "exit 0 y sin salida" $?
[ ! -S "$GALGO_SOCKET" ]; check "no levantó un daemon" $?

echo "16. scripts/team.sh levanta el equipo con los modelos pedidos (agentes falsos)"
mkdir -p "$TMP/bin"
for b in claude pi; do
  printf '#!/bin/sh\necho "%s $*"\nsleep 30\n' "$b" > "$TMP/bin/$b"
  chmod +x "$TMP/bin/$b"
done
CLAUDE_BIN="$TMP/bin/claude" PI_BIN="$TMP/bin/pi" PLANNER_MODEL=openai/terra \
  "$ROOT/scripts/team.sh" eq "$TMP" >/dev/null
# Espera a que los agentes falsos escriban su línea (no un tiempo fijo: con la máquina cargada tardan más).
for i in $(seq 1 50); do galgo read eq-reviewer 2>/dev/null | grep -q "claude --model opus" && break; sleep 0.2; done
for i in $(seq 1 50); do galgo read eq-planner 2>/dev/null | grep -q "pi --model openai/terra" && break; sleep 0.2; done
[ "$(galgo ls | grep -c ' eq-')" = "4" ]; check "crea los 4 paneles" $?
galgo read eq-programmer | grep -q "claude --model haiku"; check "programmer usa haiku" $?
galgo read eq-reviewer | grep -q "claude --model opus"; check "reviewer usa opus" $?
galgo read eq-planner | grep -q "pi --model openai/terra"; check "planner usa PI con el modelo indicado" $?
galgo ls | grep eq-planner | grep -q "reporta a eq-manager"; check "el planner reporta al manager" $?
galgo ls | awk '$2 == "eq-manager"' | grep -q "reporta"; [ $? -ne 0 ]; check "el manager no reporta a nadie" $?

echo "17. galgo-mcp: servidor MCP por stdio contra el daemon real"
MCP="$TMP/mcp17.out"
{
  echo '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"e2e","version":"0"}}}'
  echo '{"jsonrpc":"2.0","method":"notifications/initialized"}'
  echo '{"jsonrpc":"2.0","id":2,"method":"tools/list"}'
  echo '{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"galgo_spawn","arguments":{"name":"mcp17","cmd":["bash","--norc"]}}}'
  echo '{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"galgo_send","arguments":{"pane":"mcp17","text":"echo hola-mcp-17"}}}'
  sleep 1
  echo '{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"galgo_read","arguments":{"pane":"mcp17"}}}'
  echo '{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"galgo_read","arguments":{"pane":"no-existe"}}}'
  echo '{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"galgo_nada","arguments":{}}}'
} | galgo-mcp > "$MCP" 2> "$TMP/mcp17.err"
[ "$(wc -l < "$MCP" | tr -d ' ')" = "7" ]; check "una respuesta por solicitud (la notificación no responde)" $?
[ ! -s "$TMP/mcp17.err" ]; check "stderr vacío" $?
grep '"id":1,' "$MCP" | grep -q '"protocolVersion":"2025-06-18"'; check "initialize devuelve la versión pedida" $?
grep '"id":1,' "$MCP" | grep -q '"name":"galgo"'; check "initialize identifica el servidor como galgo" $?
grep '"id":1,' "$MCP" | grep -q '"tools":{}'; check "initialize anuncia tools" $?
grep '"id":2,' "$MCP" | grep -q '"name":"galgo_spawn"'; check "tools/list incluye galgo_spawn" $?
grep '"id":2,' "$MCP" | grep -q '"name":"galgo_send"'; check "tools/list incluye galgo_send" $?
grep '"id":2,' "$MCP" | grep -q '"inputSchema"'; check "tools/list trae inputSchema" $?
grep '"id":3,' "$MCP" | grep -q '"isError":false'; check "galgo_spawn sin error" $?
grep '"id":3,' "$MCP" | grep -q 'mcp17'; check "galgo_spawn devuelve el panel creado" $?
grep '"id":4,' "$MCP" | grep -q '"isError":false'; check "galgo_send sin error" $?
grep '"id":5,' "$MCP" | grep -q '"isError":false'; check "galgo_read sin error" $?
grep '"id":5,' "$MCP" | grep -q 'hola-mcp-17'; check "galgo_read devuelve la salida del panel" $?
grep '"id":6,' "$MCP" | grep -q '"isError":true'; check "panel inexistente: isError, no error JSON-RPC" $?
grep '"id":6,' "$MCP" | grep -q '"error"'; [ $? -ne 0 ]; check "y sin campo error" $?
grep '"id":7,' "$MCP" | grep -q '"code":-32602'; check "herramienta desconocida: -32602" $?

echo
echo "30. cwd relativo se resuelve en el cliente"
mkdir -p "$TMP/cwd30/sub"
(cd "$TMP/cwd30" && galgo spawn cwd30 --cwd sub -- pwd >/dev/null)
sleep 0.5
galgo read cwd30 | grep -Fq "$(cd "$TMP/cwd30/sub" && pwd -P)"; check "cwd relativo al cliente" $?

echo "31. error de arranque del daemon incluye stderr"
LONG31="$TMP/$(printf '%0120d' 0)/galgo.sock"
GALGO_SOCKET="$LONG31" galgo ls >"$TMP/out31" 2>&1
[ $? -ne 0 ] && grep -qiE 'long|largo|sun_len|invalid' "$TMP/out31"; check "causa de error visible" $?

echo "32. team respeta GALGO_INJECT y cwd absoluto"
mkdir -p "$TMP/mock32" "$TMP/dir32"
printf '#!/bin/sh\nprintf "%%s\\n" "$*" >> "$ARGS32"\n' > "$TMP/mock32/galgo"
chmod +x "$TMP/mock32/galgo"
(cd "$TMP" && ARGS32="$TMP/args32" PATH="$TMP/mock32:$PATH" GALGO_INJECT=0 "$ROOT/scripts/team.sh" team32 dir32 >/dev/null)
grep -q -- --inject "$TMP/args32"; [ $? -ne 0 ]; check "GALGO_INJECT=0 no inyecta" $?
grep -Fq -- "--cwd $(cd "$TMP/dir32" && pwd -P)" "$TMP/args32"; check "team usa cwd absoluto" $?
ARGS32="$TMP/args321" PATH="$TMP/mock32:$PATH" GALGO_INJECT=1 "$ROOT/scripts/team.sh" team321 "$TMP" >/dev/null
grep -q -- --inject "$TMP/args321"; check "GALGO_INJECT=1 inyecta" $?

echo "18. resultado duplicado: galgo done explícito + PostToolUse + Stop entregan una sola vez"
galgo spawn mgr18 -- bash --norc >/dev/null
galgo spawn w18 --manager mgr18 -- bash --norc >/dev/null
en_panel w18 "galgo done --summary explicito18; echo '{\"hook_event_name\":\"PostToolUse\",\"tool_name\":\"Bash\"}' | galgo hook claude; echo '{\"hook_event_name\":\"Stop\",\"last_assistant_message\":\"ya reporté\"}' | galgo hook claude"
[ "$(galgo inbox --pane mgr18 | grep -c '^#')" = "1" ]; check "exactamente 1 mensaje en el inbox del manager" $?
galgo ls | grep w18 | grep -q " done "; check "PostToolUse no saca al worker de done" $?
echo '{"hook_event_name":"UserPromptSubmit","prompt":"otra tarea"}' | hook w18
echo '{"hook_event_name":"Stop","last_assistant_message":"segundo turno"}' | hook w18
[ "$(galgo inbox --pane mgr18 | grep -c '^#')" = "2" ]; check "un turno nuevo (UserPromptSubmit) sí vuelve a reportar" $?

echo "19. un wait abandonado no confirma el resultado"
galgo spawn m19 -- bash --norc >/dev/null
galgo spawn w19 --manager m19 -- bash --norc >/dev/null
galgo wait w19 --pane m19 --timeout 30 >/dev/null 2>&1 &
WPID=$!
sleep 0.5
kill "$WPID"; wait "$WPID" 2>/dev/null
galgo send w19 'galgo done --summary "resultado19"'
sleep 1.5
galgo inbox --pane m19 | grep -q "resultado19"; check "el mensaje sigue pendiente en el inbox" $?
galgo ls | grep m19 | grep -q "ENTREGA SIN CONFIRMAR"; check "ls lo marca como entrega sin confirmar" $?
galgo ls | grep m19 | grep -q "espera a"; [ $? -ne 0 ]; check "ya no figura como esperando" $?

echo "20. la inyección no pasa caracteres de control al manager"
mkdir -p "$TMP/fake20" && cat > "$TMP/fake20/claude" <<FAKE_EOF
#!/bin/sh
echo '{"hook_event_name":"Stop"}' | galgo hook claude >/dev/null 2>&1
while printf '> '; IFS= read -r linea; do printf '%s\n' "\$linea" >> "$TMP/fake20/recibido"; echo '{"hook_event_name":"Stop"}' | galgo hook claude >/dev/null 2>&1; done
FAKE_EOF
chmod +x "$TMP/fake20/claude"
galgo spawn m20 --inject -- "$TMP/fake20/claude" >/dev/null
galgo spawn w20 --manager m20 -- bash --norc >/dev/null
sleep 4
echo '{"hook_event_name":"Stop","last_assistant_message":"uno\rdos\u0003\u001b[2J"}' | hook w20
ok=0; for i in $(seq 1 60); do galgo read m20 | grep -q "w20 terminó" && { ok=1; break; }; sleep 0.25; done
galgo ls | grep m20 | grep -q exited; [ $? -ne 0 ]; check "el manager sigue vivo" $?
[ $ok = 1 ]; check "el resumen llegó al manager" $?
! grep -q "$(printf '\003')" "$TMP/fake20/recibido" 2>/dev/null; check "lo pegado no lleva Ctrl-C" $?

echo "21. un panel que no lee su entrada no congela al daemon"
galgo spawn b21 -- bash -c 'stty raw -echo; sleep 300' >/dev/null
sleep 0.3
BIG=$(head -c 100000 /dev/zero | tr '\0' 'x')
{ galgo send b21 "$BIG"; for _ in $(seq 12); do galgo send b21 x; done; } >/dev/null 2>&1 &
FLOOD=$!
sleep 0.5
galgo ls >/dev/null 2>&1 &
LS=$!
responded=1
for _ in $(seq 20); do kill -0 "$LS" 2>/dev/null || break; sleep 0.1; done
if kill -0 "$LS" 2>/dev/null; then responded=0; kill "$LS"; fi
wait "$LS" 2>/dev/null
[ "$responded" = "1" ]; check "galgo ls responde en menos de 2 s" $?
pkill -P "$FLOOD" 2>/dev/null; kill "$FLOOD" 2>/dev/null; wait "$FLOOD" 2>/dev/null
galgo kill b21 >/dev/null 2>&1

echo "22. spawns concurrentes con el mismo nombre: uno solo gana"
galgo ls >/dev/null
PIDS=""
for i in 1 2 3 4 5 6; do galgo spawn dup22 -- bash --norc > "$TMP/dup22.$i" 2>&1 & PIDS="$PIDS $!"; done
wait $PIDS
[ "$(cat "$TMP"/dup22.* | grep -c 'creado')" = "1" ]; check "exactamente un éxito" $?
[ "$(cat "$TMP"/dup22.* | grep -c 'ya existe')" = "5" ]; check "los otros cinco: ya existe" $?
[ "$(galgo ls | grep -c ' dup22 ')" = "1" ]; check "un solo panel llamado dup22" $?

echo "23. un worker terminado no deja zombis y el aviso trae el código de salida"
galgo spawn m23 -- bash --norc >/dev/null
galgo spawn z23 --manager m23 -- bash -c "echo \$PPID > $TMP/ppid23; exit 3" >/dev/null
sleep 1
galgo inbox --pane m23 | grep -q "z23 \[exited\].*código 3"; check "el aviso exited trae el código 3" $?
# Un panel que galgo mata sin tarea ni trabajo no despierta al manager; una salida propia con error sí (la de arriba).
galgo spawn k23 --manager m23 -- bash --norc >/dev/null
sleep 1; galgo kill k23 >/dev/null 2>&1
sleep 1; ! galgo inbox --pane m23 | grep -q "k23"; check "kill sin tarea: no avisa al manager" $?
DPID=$(cat "$TMP/ppid23")
[ "$(ps -axo ppid=,stat= | awk -v d="$DPID" '$1 == d && $2 ~ /Z/' | wc -l | tr -d ' ')" = "0" ]; check "ningún zombi del daemon" $?

echo "24. spawn con un cwd que no existe se rechaza"
galgo spawn c24 --cwd "$TMP/no-existe" -- bash --norc 2>&1 | grep -q "no existe"; check "error claro" $?
galgo ls | grep -q " c24 "; [ $? -ne 0 ]; check "no crea el panel" $?

echo "50. MCP cancela wait sin bloquear ping ni consumir el resultado"
galgo spawn m50 -- bash --norc >/dev/null
galgo spawn w50 --manager m50 -- bash --norc >/dev/null
GALGO_PANE=m50 python3 - <<'PY50'
import json, os, select, subprocess, time
p = subprocess.Popen(['galgo-mcp'], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
def send(o):
    p.stdin.write((json.dumps(o)+'\n').encode()); p.stdin.flush()
try:
    send({'jsonrpc':'2.0','id':50,'method':'tools/call','params':{'name':'galgo_wait','arguments':{'target':'w50','timeout_secs':20}}})
    time.sleep(.5)
    send({'jsonrpc':'2.0','method':'notifications/cancelled','params':{'requestId':50}})
    send({'jsonrpc':'2.0','id':51,'method':'ping'})
    assert select.select([p.stdout],[],[],2)[0], 'ping bloqueado'
    assert json.loads(p.stdout.readline())['id'] == 51
    subprocess.run(['galgo','done','--pane','w50','--summary','resultado50'], check=True)
    time.sleep(.6)
    assert b'resultado50' in subprocess.check_output(['galgo','inbox','--pane','m50'])
    assert not select.select([p.stdout],[],[],.3)[0], 'respuesta a llamada cancelada'
finally:
    p.kill(); p.wait()
PY50
check "cancelación y ping" $?

echo "51. temporal huérfano no impide instalar"
mkdir -p "$TMP/cc51"
echo '{}' > "$TMP/cc51/settings.json"
touch "$TMP/cc51/settings.json.galgo-tmp"
CLAUDE_CONFIG_DIR="$TMP/cc51" galgo hooks install claude --yes >/dev/null && CLAUDE_CONFIG_DIR="$TMP/cc51" galgo hooks install claude --yes >/dev/null
check "dos instalaciones con temporal huérfano" $?

echo "52. MCP recupera UTF-8 inválido y negocia versión"
printf '\377\n%s\n%s\n' '{"jsonrpc":"2.0","id":52,"method":"initialize","params":{"protocolVersion":"2099-01-01"}}' '{"jsonrpc":"2.0","id":53,"method":"ping"}' | galgo-mcp > "$TMP/mcp52" 2>/dev/null
grep -q -- '"code":-32700' "$TMP/mcp52" && grep -q '"protocolVersion":"2025-06-18"' "$TMP/mcp52" && grep -q '"id":53' "$TMP/mcp52"; check "parse error, versión y ping" $?

echo "53. log privado y sin seguir symlinks"
mkdir -p "$TMP/log53"; echo original > "$TMP/log53/target"; ln -s target "$TMP/log53/galgod.log"
GALGO_SOCKET="$TMP/log53/sock" galgo ls >"$TMP/log53/out" 2>&1
[ $? -ne 0 ] && [ "$(cat "$TMP/log53/target")" = original ]; check "rechaza symlink" $?
rm "$TMP/log53/galgod.log"
GALGO_SOCKET="$TMP/log53/sock" galgo ls >/dev/null 2>&1
python3 -c 'import os,sys; sys.exit((os.stat(sys.argv[1]).st_mode & 0o777) != 0o600)' "$TMP/log53/galgod.log"; check "log 0600" $?
GALGO_SOCKET="$TMP/log53/sock" galgo stop >/dev/null 2>&1

echo "40. el EOF tras una solicitud no la cancela"
galgo spawn mgr40 -- bash --norc >/dev/null
galgo spawn w40 --manager mgr40 -- bash --norc >/dev/null
python3 -I - "$GALGO_SOCKET" 30 w40 <<'PY' >/dev/null 2>&1
import json, socket, sys
path, count, pane = sys.argv[1], int(sys.argv[2]), sys.argv[3]
ok = 0
for i in range(count):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(path)
    s.sendall((json.dumps({"op": "done", "pane": pane, "summary": f"r{i}", "failed": False}) + "\n").encode())
    s.shutdown(socket.SHUT_WR)
    data = b""
    while not data.endswith(b"\n"):
        chunk = s.recv(4096)
        if not chunk:
            break
        data += chunk
    s.close()
    if data and json.loads(data).get("ok"):
        ok += 1
sys.exit(0 if ok == count else 1)
PY
check "las 30 solicitudes reciben respuesta" $?
[ "$(galgo inbox --pane mgr40 | grep -c '^#')" = "30" ]; check "las 30 se ejecutaron" $?

echo "41. salida después de un resultado: se avisa y queda exited"
galgo spawn m41 -- bash --norc >/dev/null
galgo spawn w41 --manager m41 -- bash --norc >/dev/null
galgo send w41 'galgo done --summary "listo41"'
sleep 0.5
galgo send w41 $'exit 7\r' --no-enter
sleep 1
galgo inbox --pane m41 | grep -q "w41 \[exited\].*código 7"; check "el manager recibe la salida con código 7" $?
galgo ls | grep w41 | grep -q exited; check "ls muestra exited" $?
galgo inbox --pane m41 | grep -q "listo41"; check "el resultado anterior sigue en el inbox" $?

echo "42. dos wait simultáneos: solo uno recibe el mismo mensaje"
galgo spawn m42 -- bash --norc >/dev/null
galgo spawn w42 --manager m42 -- bash --norc >/dev/null
galgo --json wait w42 --pane m42 --timeout 10 > "$TMP/wa42" 2>&1 &
A=$!
galgo --json wait w42 --pane m42 --timeout 10 > "$TMP/wb42" 2>&1 &
B=$!
sleep 0.5
galgo send w42 'galgo done --summary "unico42"'
wait $A $B
[ "$(cat "$TMP/wa42" "$TMP/wb42" | grep -c '"delivered"')" = "1" ]; check "solo un wait recibe el mensaje" $?

echo "43. kill: SIGKILL si ignora SIGHUP; panel terminado, mensaje claro"
galgo spawn k43 -- bash -c "trap '' HUP; echo \$\$ > $TMP/kpid43; exec sleep 300" >/dev/null
sleep 0.5
K=$(cat "$TMP/kpid43")
galgo kill k43 >/dev/null 2>&1
sleep 0.5
! kill -0 "$K" 2>/dev/null; check "mata al proceso que ignora SIGHUP" $?
kill -9 "$K" 2>/dev/null
galgo spawn fin43 -- bash -c 'exit 0' >/dev/null
sleep 1
galgo kill fin43 > "$TMP/fk43" 2>&1
grep -q "ya terminó" "$TMP/fk43"; check "panel terminado: mensaje claro" $?
! grep -q "No such process" "$TMP/fk43"; check "sin 'No such process'" $?

echo "54. MCP informa errores al iniciar galgod"
LONG54="$TMP/$(printf '%0120d' 0)/galgo.sock"
printf '%s\n' '{"jsonrpc":"2.0","id":54,"method":"tools/call","params":{"name":"galgo_list","arguments":{}}}' | GALGO_SOCKET="$LONG54" galgo-mcp > "$TMP/mcp54"
grep -qiE 'sun_len|long|largo|invalid' "$TMP/mcp54"; check "error del daemon llega a MCP" $?

echo "55. MCP respeta el orden sin bloquearse en wait"
galgo spawn m55 -- bash --norc >/dev/null
galgo spawn w55 --manager m55 -- bash --norc >/dev/null
GALGO_PANE=m55 python3 - "$TMP/55-result" <<'PY55'
import json, os, select, subprocess, sys, time
p = subprocess.Popen(['galgo-mcp'], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
def call(i, name, args):
    return {'jsonrpc':'2.0','id':i,'method':'tools/call','params':{'name':name,'arguments':args}}
def ping(i): return {'jsonrpc':'2.0','id':i,'method':'ping'}
messages = [call(1,'galgo_spawn',{'name':'pane55','cmd':['bash','--norc']}),
            call(2,'galgo_send',{'pane':'pane55','text':'echo prueba55'}),
            call(3,'galgo_read',{'pane':'pane55'}), ping(4),
            call(5,'galgo_wait',{'target':'w55','timeout_secs':10}), ping(6),
            call(7,'galgo_read',{'pane':'pane55'})]
try:
    p.stdin.write((''.join(json.dumps(x)+'\n' for x in messages)).encode()); p.stdin.flush()
    buf = b''; responses = []; deadline = time.monotonic() + 4
    while len(responses) < 6 and time.monotonic() < deadline:
        if not select.select([p.stdout], [], [], max(0, deadline-time.monotonic()))[0]: break
        chunk = os.read(p.stdout.fileno(), 65536)
        if not chunk: break
        buf += chunk
        while b'\n' in buf:
            line, buf = buf.split(b'\n', 1); responses.append(json.loads(line))
    assert [r['id'] for r in responses] == [1,2,3,4,6,7], responses
    assert all('error' not in r and not r.get('result',{}).get('isError',False) for r in responses), responses
    with open(sys.argv[1], 'w') as f: f.write('rapidas\n')
    subprocess.run(['galgo','done','--pane','w55','--summary','resultado55'], check=True)
    deadline = time.monotonic() + 4
    while b'\n' not in buf and time.monotonic() < deadline:
        if not select.select([p.stdout], [], [], max(0, deadline-time.monotonic()))[0]: break
        buf += os.read(p.stdout.fileno(), 65536)
    reply = json.loads(buf.split(b'\n', 1)[0])
    assert reply['id'] == 5 and not reply['result']['isError'], reply
    with open(sys.argv[1], 'a') as f: f.write('wait\n')
finally:
    p.kill(); p.wait()
PY55
grep -q '^rapidas$' "$TMP/55-result" 2>/dev/null; check "respuestas rápidas en orden y antes del wait" $?
grep -q '^wait$' "$TMP/55-result" 2>/dev/null; check "wait responde tras completar el worker" $?

echo "70. EOF cancela wait y conserva el resultado"
galgo spawn m70 -- bash --norc >/dev/null
galgo spawn w70 --manager m70 -- bash --norc >/dev/null
GALGO_PANE=m70 python3 - <<'PY70'
import json, subprocess, time
p = subprocess.Popen(['galgo-mcp'], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
p.stdin.write((json.dumps({'jsonrpc':'2.0','id':70,'method':'tools/call','params':{'name':'galgo_wait','arguments':{'target':'w70','timeout_secs':15}}})+'\n').encode()); p.stdin.flush()
time.sleep(.5); start = time.monotonic(); p.stdin.close()
try:
    p.wait(timeout=2)
    assert time.monotonic()-start < 2
    assert p.stdout.read() == b''
    subprocess.run(['galgo','done','--pane','w70','--summary','resultado70'], check=True)
    time.sleep(.3)
    assert b'resultado70' in subprocess.check_output(['galgo','inbox','--pane','m70'])
finally:
    if p.poll() is None: p.kill(); p.wait()
PY70
check "EOF cancela sin confirmar" $?

echo "71. id duplicado se rechaza sin cancelar el wait original"
galgo spawn m71 -- bash --norc >/dev/null
galgo spawn w71 --manager m71 -- bash --norc >/dev/null
GALGO_PANE=m71 python3 - <<'PY71'
import json, os, select, subprocess, time
p = subprocess.Popen(['galgo-mcp'], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
def send(x): p.stdin.write((json.dumps(x)+'\n').encode()); p.stdin.flush()
def recv():
    assert select.select([p.stdout],[],[],3)[0], 'sin respuesta'
    return json.loads(p.stdout.readline())
try:
    send({'jsonrpc':'2.0','id':71,'method':'tools/call','params':{'name':'galgo_wait','arguments':{'target':'w71','timeout_secs':15}}})
    time.sleep(.3)
    send({'jsonrpc':'2.0','id':71,'method':'ping'})
    assert recv()['error']['code'] == -32600
    subprocess.run(['galgo','done','--pane','w71','--summary','resultado71'], check=True)
    r = recv(); assert r['id'] == 71 and not r['result']['isError']
finally:
    p.kill(); p.wait()
PY71
check "duplicado rechazado y wait original responde" $?

echo "60. wait con shutdown(SHUT_WR): el cliente recibe el resultado"
galgo spawn m60 -- bash --norc >/dev/null
galgo spawn w60 --manager m60 -- bash --norc >/dev/null
( sleep 1; galgo send w60 'galgo done --summary "tarde60"' ) & P60=$!
python3 -I - "$GALGO_SOCKET" > "$TMP/r60" 2>&1 <<'PY'
import json, socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(sys.argv[1])
s.sendall((json.dumps({"op": "wait", "waiter": "m60", "target": "w60", "timeout_secs": 10}) + "\n").encode())
s.shutdown(socket.SHUT_WR)
print(s.makefile().readline())
PY
wait $P60
grep -q '"ok":true' "$TMP/r60" && grep -q "tarde60" "$TMP/r60"; check "el cliente recibe el resultado tardío" $?

echo "61. wait y ack en la misma conexión con shutdown(SHUT_WR): ambas respondidas"
galgo spawn m61 -- bash --norc >/dev/null
galgo spawn w61 --manager m61 -- bash --norc >/dev/null
galgo spawn x61 --manager m61 -- bash --norc >/dev/null
galgo send w61 'galgo done --summary "previo61"'
sleep 0.5
M61=$(galgo --json inbox --pane m61 | python3 -c 'import json,sys; print(json.load(sys.stdin)[0]["id"])')
( sleep 1; galgo send x61 'galgo done --summary "tarde61"' ) & P61=$!
python3 -I - "$GALGO_SOCKET" "$M61" > "$TMP/r61" 2>&1 <<'PY'
import json, socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(sys.argv[1])
s.sendall((json.dumps({"op": "wait", "waiter": "m61", "target": "x61", "timeout_secs": 10}) + "\n").encode())
s.sendall((json.dumps({"op": "ack", "pane": "m61", "msg": int(sys.argv[2])}) + "\n").encode())
s.shutdown(socket.SHUT_WR)
f = s.makefile()
print(f.readline())
print(f.readline())
PY
wait $P61
[ "$(grep -c '"ok":true' "$TMP/r61")" = "2" ]; check "ambas solicitudes respondidas" $?
galgo inbox --pane m61 | grep -q previo61; [ $? -ne 0 ]; check "el ack se ejecutó" $?

echo "62. kill mata los trabajos de la sesión que ignoran SIGHUP"
galgo spawn j62 -- bash --norc >/dev/null
galgo send j62 "trap '' HUP; sleep 301 & echo \$! > $TMP/sl62; wait"
sleep 0.7
S62=$(cat "$TMP/sl62")
galgo kill j62 >/dev/null 2>&1
sleep 1
! kill -0 "$S62" 2>/dev/null; check "ningún sleep 301 queda vivo" $?
kill -9 "$S62" 2>/dev/null

echo "63. respuesta que el cliente no lee: vence y libera el mensaje"
mkdir -p "$TMP/s63"
G63="$TMP/s63/g.sock"
GALGO_SOCKET=$G63 GALGO_WRITE_TIMEOUT_SECS=2 galgo spawn m63 -- bash --norc >/dev/null
GALGO_SOCKET=$G63 galgo spawn w63 --manager m63 -- bash --norc >/dev/null
python3 -I - "$G63" > /dev/null 2>&1 <<'PY' & P63=$!
import json, socket, sys, time
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(sys.argv[1])
s.sendall((json.dumps({"op": "wait", "waiter": "m63", "target": "w63", "timeout_secs": 20}) + "\n").encode())
time.sleep(6)
PY
sleep 0.5
python3 -I - "$G63" <<'PY'
import json, socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(sys.argv[1])
s.sendall((json.dumps({"op": "done", "pane": "w63", "summary": "x" * 1000000, "failed": False}) + "\n").encode())
s.makefile().readline()
PY
sleep 3
GALGO_SOCKET=$G63 galgo --json wait w63 --pane m63 --timeout 5 > "$TMP/o63" 2>&1
grep -q '"delivered"' "$TMP/o63"; check "tras vencer la escritura, el mensaje vuelve a entregarse" $?
kill "$P63" 2>/dev/null; wait "$P63" 2>/dev/null
GALGO_SOCKET=$G63 galgo stop >/dev/null 2>&1

echo "80. galgo env: pone variables sin pasar por el daemon ni por argv"
E80="$TMP/e80"; mkdir -p "$E80/a" "$E80/b"
printf '# nota\nFOO=1\n' > "$E80/a/.env"
printf 'sk-secreto 80\n' | galgo env set API_KEY --dir "$E80/a" --dir "$E80/b" >/dev/null
grep -q "^API_KEY='sk-secreto 80'\$" "$E80/a/.env" && grep -q '^FOO=1$' "$E80/a/.env"; check "escribe en varios directorios y conserva lo demás" $?
[ "$(stat -f %Lp "$E80/b/.env" 2>/dev/null || stat -c %a "$E80/b/.env")" = "600" ]; check "archivo nuevo con permisos 0600" $?
galgo env list --dir "$E80/a" | grep -q "API_KEY" && ! galgo env list --dir "$E80/a" | grep -q "secreto"; check "list muestra nombres, no valores" $?
galgo spawn m80 -- bash --norc >/dev/null
galgo spawn w80 --manager m80 -- bash --norc >/dev/null
galgo send w80 "cd $E80/b && galgo env request DB_URL --reason 'migraciones' --timeout 15"
sleep 1.5
galgo inbox --pane m80 | grep -q "necesita la variable DB_URL"; check "el manager recibe la petición" $?
galgo ls | grep w80 | grep -q blocked; check "el worker queda blocked mientras espera" $?
printf 'postgres://x\n' | galgo env set DB_URL --dir "$E80/b" >/dev/null
sleep 1.5
galgo read w80 | grep -q "DB_URL disponible"; check "el worker sigue al aparecer la variable" $?
galgo read w80 | grep -q "postgres://x"; [ $? -ne 0 ]; check "el valor nunca aparece en la conversación" $?
galgo inbox --pane m80 | grep -q "postgres://x"; [ $? -ne 0 ]; check "ni en el inbox del manager" $?

echo "81. galgo env: concurrencia, enlaces, multilínea y petición sin quedar blocked"
E81="$TMP/e81"; mkdir -p "$E81"
for i in $(seq 1 20); do ( printf 'v%s\n' "$i" | galgo env set "K$i" --dir "$E81" >/dev/null 2>&1 ) & done
wait
[ "$(grep -c '^K' "$E81/.env")" = "20" ]; check "20 escrituras simultáneas no pierden variables" $?
mkdir -p "$E81/l"; echo X=1 > "$E81/real"; ln -s ../real "$E81/l/.env"
printf 's\n' | galgo env set Y --dir "$E81/l" 2>&1 | grep -q "enlace simbólico"; check "rechaza escribir a través de un enlace" $?
[ "$(cat "$E81/real")" = "X=1" ]; check "el destino del enlace queda intacto" $?
printf 'PRIV="-----BEGIN\nabc/def+ghi=\n-----END"\nZ=1\n' > "$E81/.env2"
galgo env list --dir "$E81" --file .env2 | grep -q "abc"; [ $? -ne 0 ]; check "list no muestra líneas del cuerpo de un valor multilínea" $?
printf 'p`echo PWNED`\n' | galgo env set SAFE --dir "$E81" >/dev/null
( set -a; . "$E81/.env"; set +a; [ "$SAFE" = 'p`echo PWNED`' ] ); check "el valor con comillas invertidas se lee literal con source" $?
galgo spawn m81 -- bash --norc >/dev/null
galgo spawn w81 --manager m81 -- bash --norc >/dev/null
galgo send w81 'galgo env request NOPE --timeout 2 --dir . ; echo FIN81'
sleep 4
galgo ls | grep w81 | grep -q blocked; [ $? -ne 0 ]; check "tras vencer la petición el worker no queda blocked" $?
galgo inbox --pane m81 | grep -c "necesita la variable NOPE" | grep -q '^1$'; check "un solo aviso al manager" $?

echo "90. kill barre la sesión aunque el líder ya haya salido (#12)"
galgo spawn l90 -- bash -c "trap '' HUP; sleep 404 & echo \$! > $TMP/s90; exit 0" >/dev/null
sleep 1
galgo ls | grep l90 | grep -q exited; check "el líder salió" $?
S90=$(cat "$TMP/s90")
kill -0 "$S90" 2>/dev/null; check "el sleep de la sesión sigue vivo antes del kill" $?
galgo kill l90 >/dev/null 2>&1; check "kill con miembros vivos responde ok" $?
sleep 0.5
! kill -0 "$S90" 2>/dev/null; check "kill barre la sesión del líder salido" $?
kill -9 "$S90" 2>/dev/null
galgo kill l90 2>&1 | grep -q "ya terminó"; check "sin miembros, mensaje 'ya terminó'" $?

echo "95. snapshot con estilos y resize (GUI)"
galgo spawn s95 -- bash -c 'printf "\033[31mrojo\033[0m ok\n"; sleep 60' >/dev/null
sleep 1
python3 -I - "$GALGO_SOCKET" <<'PY95'
import socket, json, sys, time
def rq(m):
    s = socket.socket(socket.AF_UNIX); s.connect(sys.argv[1])
    s.send((json.dumps(m) + "\n").encode()); return json.loads(s.makefile().readline())
d = rq({"op": "snapshot", "pane": "s95"})["data"]
r0 = d["lines"][0][0]
assert r0["t"] == "rojo" and r0["fg"] == {"Idx": 1}, r0
assert rq({"op": "resize", "pane": "s95", "rows": 20, "cols": 60})["ok"]
d = rq({"op": "snapshot", "pane": "s95"})["data"]
assert (d["rows"], d["cols"]) == (20, 60), d
assert not rq({"op": "resize", "pane": "s95", "rows": 0, "cols": 60})["ok"]
PY95
check "snapshot trae color por tramo y resize cambia la pantalla" $?
galgo kill s95 >/dev/null 2>&1

echo "96. snapshot con offset: historial, fila desplazada y vuelta a la pantalla viva"
galgo spawn sb96 -- bash --norc >/dev/null
galgo send sb96 'for i in $(seq 1 100); do echo line$i; done'
sleep 1.5
python3 -I - "$GALGO_SOCKET" <<'PY96'
import json, re, socket, sys
def snap(offset):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(sys.argv[1])
    s.sendall((json.dumps({"op": "snapshot", "pane": "sb96", "offset": offset}) + "\n").encode())
    data = json.loads(s.makefile().readline())
    s.close()
    return data["data"]
def top(d):
    m = re.search(r"line(\d+)", "".join(r["t"] for r in d["lines"][0]))
    return int(m.group(1)) if m else None
live = snap(0)
back = snap(5)
clamp = snap(65535)
again = snap(0)
ok = (live["scrollback"] == 0
      and back["scrollback"] == 5
      and back["scrollback_max"] >= 5
      and clamp["scrollback"] == clamp["scrollback_max"]
      and top(live) is not None and top(back) is not None
      and top(live) - top(back) == 5
      and again["scrollback"] == 0 and top(again) == top(live))
sys.exit(0 if ok else 1)
PY96
check "offset 5 sube 5 líneas; un offset grande se recorta al historial; offset 0 vuelve en vivo" $?
galgo kill sb96 >/dev/null 2>&1

echo "97. tamaño de panel acotado: Resize y Spawn rechazan tamaños por encima del tope (M3)"
galgo spawn t97 -- bash --norc >/dev/null
python3 -I - "$GALGO_SOCKET" <<'PY97'
import json, socket, sys
def rq(m):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(sys.argv[1])
    s.sendall((json.dumps(m) + "\n").encode())
    r = json.loads(s.makefile().readline())
    s.close()
    return r
ok = (not rq({"op": "resize", "pane": "t97", "rows": 501, "cols": 80})["ok"]
      and not rq({"op": "resize", "pane": "t97", "rows": 24, "cols": 1001})["ok"]
      and rq({"op": "resize", "pane": "t97", "rows": 500, "cols": 1000})["ok"])
sp = rq({"op": "spawn", "name": "big97", "cmd": ["bash"], "cwd": None, "manager": None,
         "inject": False, "rows": 600, "cols": 80})
ok = ok and not sp["ok"] and "demasiado grande" in (sp.get("error") or "")
sys.exit(0 if ok else 1)
PY97
check "Resize y Spawn rechazan tamaños por encima del tope" $?

echo "98. ocho Resize concurrentes: el PTY y la pantalla del daemon quedan del mismo tamaño (B1)"
galgo spawn r98 -- bash --norc >/dev/null
sleep 0.5
python3 -I - "$GALGO_SOCKET" "$TMP/r98" <<'PY98'
import json, os, socket, sys, threading, time
path, out = sys.argv[1], sys.argv[2]
def rq(m):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(path)
    s.sendall((json.dumps(m) + "\n").encode())
    r = json.loads(s.makefile().readline())
    s.close()
    return r
bad = 0
N, ROUNDS = 8, 200
for i in range(ROUNDS):
    gate = threading.Barrier(N)
    def go(r, c):
        gate.wait()
        rq({"op": "resize", "pane": "r98", "rows": r, "cols": c})
    ts = [threading.Thread(target=go, args=(20 + (i * 7 + k) % 9, 60 + (i * 5 + k) % 11)) for k in range(N)]
    for t in ts: t.start()
    for t in ts: t.join()
    if os.path.exists(out): os.remove(out)
    rq({"op": "send", "pane": "r98", "text": f"stty size > {out}", "enter": True})
    for _ in range(100):
        if os.path.exists(out) and open(out).read().strip(): break
        time.sleep(0.02)
    pty = tuple(int(x) for x in open(out).read().split())
    d = rq({"op": "snapshot", "pane": "r98"})["data"]
    if pty != (d["rows"], d["cols"]): bad += 1
print(f"desajustes: {bad}/{ROUNDS}")
sys.exit(0 if bad == 0 else 1)
PY98
check "ningún Resize concurrente deja el PTY y la pantalla desalineados" $?
galgo kill r98 >/dev/null 2>&1

echo "99. snapshot indica bracketed paste mientras la aplicación lo tiene activo (M2)"
galgo spawn bp99 -- bash -c 'printf "\033[?2004h"; sleep 30' >/dev/null
galgo spawn bq99 -- bash -c 'printf "\033[?2004h\033[?2004l"; sleep 30' >/dev/null
sleep 0.7
python3 -I - "$GALGO_SOCKET" <<'PY99'
import json, socket, sys
def snap(p):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(sys.argv[1])
    s.sendall((json.dumps({"op": "snapshot", "pane": p}) + "\n").encode())
    d = json.loads(s.makefile().readline())["data"]
    s.close()
    return d
sys.exit(0 if snap("bp99")["bracketed_paste"] is True and snap("bq99")["bracketed_paste"] is False else 1)
PY99
check "bracketed_paste true con modo 2004 activo, false tras desactivarlo" $?
galgo kill bp99 >/dev/null 2>&1; galgo kill bq99 >/dev/null 2>&1

echo "97. hooks PI: instalación reversible y eventos"
HOME97="$TMP/home97"
mkdir -p "$HOME97/.pi/agent/extensions"
printf '%s\n' 'extensión anterior' > "$HOME97/.pi/agent/extensions/galgo.ts"
printf '%s\n' 'herdr intacto' > "$HOME97/.pi/agent/extensions/herdr-agent-state.ts"
HOME="$HOME97" galgo hooks install pi --yes >/dev/null && HOME="$HOME97" galgo hooks install pi --yes | grep -q 'Ya está instalado'; check "instala PI idempotentemente" $?
[ "$(cat "$HOME97/.pi/agent/extensions/galgo.ts.galgo-bak")" = 'extensión anterior' ] && [ "$(cat "$HOME97/.pi/agent/extensions/herdr-agent-state.ts")" = 'herdr intacto' ]; check "backup y extensión ajena conservados" $?
galgo spawn m97 -- bash --norc >/dev/null
galgo spawn w97 --manager m97 -- bash --norc >/dev/null
printf '%s\n' '{"type":"before_agent_start","messageType":"user"}' | hook_en w97 pi
printf '%s\n' '{"type":"ui_prompt_start","title":"permiso"}' | hook_en w97 pi
galgo ls | grep w97 | grep -q blocked; check "PI informa espera de permiso" $?
printf '%s\n' '{"type":"ui_prompt_end"}' | hook_en w97 pi
galgo ls | grep w97 | grep -q working; check "PI vuelve a working" $?
printf '%s\n' '{"type":"agent_settled","outcome":"completed","summary":"resultado PI"}' | hook_en w97 pi
galgo inbox --pane m97 | grep -q 'resultado PI'; check "PI entrega resultado al manager" $?
out=$(printf '%s\n' '{"type":"agent_start"}' | env -u GALGO_PANE GALGO_SOCKET="$TMP/no-pi.sock" galgo hook pi 2>&1); rc=$?
[ "$rc" = 0 ] && [ -z "$out" ] && [ ! -S "$TMP/no-pi.sock" ]; check "hook PI silencioso sin panel y daemon" $?
out=$(printf '%s\n' '{"type":"agent_start"}' | GALGO_PANE=w97 GALGO_SOCKET="$TMP/no-pi.sock" galgo hook pi 2>&1); rc=$?
[ "$rc" = 0 ] && [ -z "$out" ] && [ ! -S "$TMP/no-pi.sock" ]; check "hook PI silencioso con daemon ausente" $?
galgo status blocked --pane m97
if command -v pi >/dev/null 2>&1; then
# El panel llega libre: el paso anterior lo dejó bloqueado por un permiso, y un Idle ya no lo saca de Blocked (A2).
galgo status --pane m97 idle >/dev/null
GALGO_PANE=m97 PI_CODING_AGENT_DIR="$TMP/pi-config97" pi --mode rpc --no-session --offline --no-extensions -e "$HOME97/.pi/agent/extensions/galgo.ts" </dev/null >"$TMP/pi97.out" 2>"$TMP/pi97.err"
[ $? = 0 ] && [ ! -s "$TMP/pi97.out" ] && [ ! -s "$TMP/pi97.err" ] && galgo ls | grep m97 | grep -q idle; check "PI real carga extensión y reporta session_start" $?
else check "PI real carga extensión y reporta session_start" 77; fi
HOME="$HOME97" galgo hooks uninstall pi --yes >/dev/null
[ "$(cat "$HOME97/.pi/agent/extensions/galgo.ts")" = 'extensión anterior' ] && [ ! -e "$HOME97/.pi/agent/extensions/galgo.ts.galgo-bak" ]; check "uninstall restaura extensión previa" $?

echo "98. hooks Codex: instalación reversible y eventos reales"
mkdir -p "$TMP/codex-empty-home98" "$TMP/codex-cwd98"
(cd "$TMP/codex-cwd98" && CODEX_HOME= HOME="$TMP/codex-empty-home98" galgo hooks install codex --yes >/dev/null) && [ -f "$TMP/codex-empty-home98/.codex/hooks.json" ] && [ ! -e "$TMP/codex-cwd98/hooks.json" ]; check "CODEX_HOME vacío usa HOME, no cwd" $?
(cd "$TMP/codex-cwd98" && ! CODEX_HOME=rel HOME="$TMP/codex-empty-home98" galgo hooks install codex --yes >/dev/null 2>&1 && [ ! -e rel/hooks.json ]); check "CODEX_HOME relativo se rechaza" $?
HOME98="$TMP/home98"
mkdir -p "$HOME98/.codex"
printf '%s\n' '{"description":"preservar","hooks":{"Stop":[{"hooks":[{"type":"command","command":"true","timeout":2}]}]}}' > "$HOME98/.codex/hooks.json"
cp "$HOME98/.codex/hooks.json" "$TMP/original98.json"
env -u CODEX_HOME HOME="$HOME98" galgo hooks install codex --yes >/dev/null && env -u CODEX_HOME HOME="$HOME98" galgo hooks install codex --yes | grep -q 'ya está instalado'; check "instala Codex idempotentemente" $?
cmp -s "$HOME98/.codex/hooks.json.galgo-bak" "$TMP/original98.json"; check "Codex respalda configuración previa" $?
galgo spawn m98 -- bash --norc >/dev/null
galgo spawn w98 --manager m98 -- bash --norc >/dev/null
printf '%s\n' '{"hook_event_name":"UserPromptSubmit"}' | hook_en w98 codex
galgo ls | grep w98 | grep -q working; check "Codex informa prompt_submitted" $?
printf '%s\n' '{"hook_event_name":"SessionStart","source":"compact"}' | hook_en w98 codex
galgo ls | grep w98 | grep -q working; check "Codex compact no cambia working a idle" $?
printf '%s\n' '{"hook_event_name":"Stop","last_assistant_message":"resultado Codex"}' | hook_en w98 codex
galgo inbox --pane m98 | grep -q 'resultado Codex'; check "Codex entrega resultado al manager" $?
out=$(printf '%s\n' '{"hook_event_name":"SessionStart"}' | env -u GALGO_PANE GALGO_SOCKET="$TMP/no-codex.sock" galgo hook codex 2>&1); rc=$?
[ "$rc" = 0 ] && [ -z "$out" ] && [ ! -S "$TMP/no-codex.sock" ]; check "hook Codex silencioso sin panel ni daemon" $?
galgo spawn z98 --manager m98 -- bash --norc >/dev/null
printf '%s\n' '{"hook_event_name":"UserPromptSubmit"}' | hook_en z98 codex
en_panel z98 "galgo done --summary 'done explícito'; printf '%s\n' '{\"hook_event_name\":\"Stop\",\"last_assistant_message\":\"duplicado inesperado\"}' | galgo hook codex"
! galgo inbox --pane m98 | grep -q 'duplicado inesperado'; check "Codex Stop no duplica galgo done" $?
galgo status blocked --pane z98
cat > "$TMP/codex98.py" <<'CODEX98_EOF'
import shutil, sys
if not shutil.which('codex'): sys.exit(77)
import http.server, json, os, pathlib, subprocess, sys, threading
home = pathlib.Path(os.environ['HOME98'])
class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        self.rfile.read(int(self.headers.get('Content-Length', '0')))
        msg = {'id':'msg_mock','type':'message','status':'completed','role':'assistant','content':[{'type':'output_text','text':'respuesta real Codex','annotations':[]}]}
        response = {'id':'resp_mock','object':'response','status':'completed','model':'mock','output':[msg],'usage':{'input_tokens':1,'output_tokens':1,'total_tokens':2}}
        events = [
            {'type':'response.created','response':dict(response,status='in_progress',output=[])},
            {'type':'response.output_item.added','output_index':0,'item':dict(msg,status='in_progress',content=[])},
            {'type':'response.output_text.delta','item_id':'msg_mock','output_index':0,'content_index':0,'delta':'respuesta real Codex'},
            {'type':'response.output_text.done','item_id':'msg_mock','output_index':0,'content_index':0,'text':'respuesta real Codex'},
            {'type':'response.output_item.done','output_index':0,'item':msg},
            {'type':'response.completed','response':response},
        ]
        body = (''.join('event: '+e['type']+'\ndata: '+json.dumps(e)+'\n\n' for e in events)+'data: [DONE]\n\n').encode()
        self.send_response(200); self.send_header('Content-Type','text/event-stream'); self.send_header('Content-Length',str(len(body))); self.end_headers(); self.wfile.write(body)
    def log_message(self, *args): pass
server = http.server.HTTPServer(('127.0.0.1',0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
(home/'.codex/config.toml').write_text('model = "mock"\nmodel_provider = "mock"\n[model_providers.mock]\nname = "mock"\nbase_url = "http://127.0.0.1:%d/v1"\nwire_api = "responses"\nrequires_openai_auth = false\nsupports_websockets = false\n' % server.server_port)
env = dict(os.environ, HOME=str(home), CODEX_HOME=str(home/'.codex'), GALGO_PANE='z98', GALGO_SOCKET=sys.argv[1])
try:
    run = subprocess.run(['codex','exec','--skip-git-repo-check','--dangerously-bypass-hook-trust','--json','test'], cwd=home, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=35)
    # El buzón del manager lo lee la shell del test: un panel solo lee el suyo (A3).
    if run.returncode != 0:
        print('Codex exit:', run.returncode, 'stdout:', run.stdout.decode(errors='replace')[-3000:], 'stderr:', run.stderr.decode(errors='replace')[-3000:])
        sys.exit(1)
finally:
    server.shutdown()
CODEX98_EOF
# Codex se lanza DENTRO del panel z98: sus hooks salen de su propio panel (revisión 17, A2).
out98=$(EP_TIMEOUT=6000 en_panel z98 "HOME98='$HOME98' python3 -I $TMP/codex98.py '$GALGO_SOCKET'; echo RC=\$?")
rc98=$(echo "$out98" | sed -n 's/^RC=//p' | tail -1)
# 77 = falta el programa (CI): debe llegar a check como «omitido», no convertirse en fallo.
if [ "${rc98:-1}" = 0 ]; then galgo inbox --pane m98 | grep -q 'respuesta real Codex' || rc98=1; fi
[ "${rc98:-1}" = 0 ] || [ "$rc98" = 77 ] || echo "$out98" | tail -15
check "Codex real carga hooks y entrega Stop con servidor simulado" "${rc98:-1}"
env -u CODEX_HOME HOME="$HOME98" galgo hooks uninstall codex --yes >/dev/null
python3 -I - "$HOME98/.codex/hooks.json" "$TMP/original98.json" <<'PY98CHECK'
import json,sys
with open(sys.argv[1]) as a, open(sys.argv[2]) as b: sys.exit(0 if json.load(a) == json.load(b) else 1)
PY98CHECK
check "uninstall preserva hooks originales" $?
env -u CODEX_HOME HOME="$HOME98" galgo hooks uninstall codex --yes | grep -q 'No hay hooks'; check "uninstall Codex idempotente" $?

echo "99. skill Claude: instalación reversible y protección de cambios"
HOME99="$TMP/home-skill99"
SKILL99="$HOME99/.claude/skills/galgo/SKILL.md"
mkdir -p "$HOME99/.claude/skills/galgo" "$HOME99/.claude/skills/otra"
printf '%s\n' 'skill anterior' > "$SKILL99"
printf '%s\n' 'otra intacta' > "$HOME99/.claude/skills/otra/SKILL.md"
HOME="$HOME99" galgo skill install claude --yes >/dev/null && HOME="$HOME99" galgo skill install claude --yes | grep -q 'Ya está instalada'; check "instala skill Claude idempotentemente" $?
[ "$(cat "$SKILL99.galgo-bak")" = 'skill anterior' ] && [ "$(cat "$HOME99/.claude/skills/otra/SKILL.md")" = 'otra intacta' ]; check "respaldo y skill ajena conservados" $?
HOME="$HOME99" galgo skill status claude | grep -q 'instalada' && grep -q '^name: galgo$' "$SKILL99" && grep -q 'galgo_wait' "$SKILL99" && grep -q 'galgo env request' "$SKILL99"; check "status y contenido de skill" $?
cp "$SKILL99" "$TMP/skill99-installed"
printf '\n%s\n' 'edición del usuario' >> "$SKILL99"
HOME="$HOME99" galgo skill status claude | grep -q modificada && ! HOME="$HOME99" galgo skill uninstall claude --yes >/dev/null 2>&1 && grep -q 'edición del usuario' "$SKILL99" && [ "$(cat "$SKILL99.galgo-bak")" = 'skill anterior' ]; check "no sobrescribe skill editada ni respaldo" $?
cp "$TMP/skill99-installed" "$SKILL99"
HOME="$HOME99" galgo skill uninstall claude --yes >/dev/null && [ "$(cat "$SKILL99")" = 'skill anterior' ] && [ ! -e "$SKILL99.galgo-bak" ]; check "uninstall restaura el archivo previo" $?
HOME="$HOME99" galgo skill uninstall claude --yes | grep -q 'No hay skill gestionada'; check "uninstall idempotente preserva archivo ajeno" $?

echo "100. el daemon no hereda marcadores de Claude Code en el entorno de los paneles"
mkdir -p "$TMP/cc100"
CLAUDE_CODE_CHILD_SESSION=1 CLAUDECODE=1 GALGO_SOCKET="$TMP/cc100/g.sock" galgo ls >/dev/null 2>&1
GALGO_SOCKET="$TMP/cc100/g.sock" galgo spawn x100 -- sh -c "env > $TMP/env100"
sleep 0.5
! grep -q "CLAUDE_CODE_CHILD_SESSION\|^CLAUDECODE=" "$TMP/env100"; check "el hijo no ve CLAUDE_CODE_CHILD_SESSION ni CLAUDECODE" $?
grep -q "^HOME=" "$TMP/env100"; check "el resto del entorno sigue llegando" $?
GALGO_SOCKET="$TMP/cc100/g.sock" galgo stop >/dev/null 2>&1

echo "101. snapshot marca las filas que continúan (soft wrap) (M2)"
galgo spawn wr101 --cwd "$TMP" -- bash -c "printf '%0200d\n' 0; sleep 30" >/dev/null
sleep 0.7
python3 -I - "$GALGO_SOCKET" <<'PY101'
import json, socket, sys
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.connect(sys.argv[1])
s.sendall((json.dumps({"op": "snapshot", "pane": "wr101"}) + "\n").encode())
d = json.loads(s.makefile().readline())["data"]
w = d["wrapped"]
sys.exit(0 if w[0] is True and w[1] is False and len(w) == d["rows"] else 1)
PY101
check "la fila de 200 ceros continúa en la siguiente; la siguiente no" $?
galgo kill wr101 >/dev/null 2>&1

echo "110. snapshot con generación: since devuelve unchanged solo si nada cambió; Resize y escritura la suben"
galgo spawn gp110 -- bash --norc >/dev/null
sleep 0.7
python3 -I - "$GALGO_SOCKET" <<'PY110'
import json, socket, sys
def rq(m):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(sys.argv[1])
    s.sendall((json.dumps(m) + "\n").encode())
    line = s.makefile("rb").readline()
    s.close()
    return line
full = json.loads(rq({"op": "snapshot", "pane": "gp110"}))["data"]
g1 = full["gen"]
same = json.loads(rq({"op": "snapshot", "pane": "gp110", "since": g1}))["data"]
ok = same == {"unchanged": True, "gen": g1}
rq({"op": "send", "pane": "gp110", "text": "echo hola110", "enter": True})
import time; time.sleep(0.5)
after_write = json.loads(rq({"op": "snapshot", "pane": "gp110", "since": g1}))["data"]
ok = ok and "rows" in after_write and after_write["gen"] > g1
g2 = after_write["gen"]
rq({"op": "resize", "pane": "gp110", "rows": 30, "cols": 100})
after_resize = json.loads(rq({"op": "snapshot", "pane": "gp110", "since": g2}))["data"]
ok = ok and "rows" in after_resize and after_resize["gen"] > g2 and after_resize["rows"] == 30
# Un tramo sin estilo no escribe fg/bg ni los booleanos en falso.
raw = rq({"op": "snapshot", "pane": "gp110"}).decode()
ok = ok and '"fg":"Default"' not in raw and '"bold":false' not in raw
sys.exit(0 if ok else 1)
PY110
check "unchanged mientras no hay cambios; escritura y resize suben la generación; tramos compactos" $?
galgo kill gp110 >/dev/null 2>&1

echo "111. el inbox sobrevive a un reinicio del daemon; un ack anterior confirma su mensaje, no uno nuevo"
galgo spawn m111 -- bash --norc >/dev/null
galgo spawn w111 --manager m111 -- bash --norc >/dev/null
galgo send w111 'galgo done --summary "viejo111"'
sleep 0.7
OLD=$(galgo --json inbox --pane m111 | python3 -c 'import json,sys; print(json.load(sys.stdin)[0]["id"])')
galgo stop >/dev/null 2>&1
sleep 0.5
galgo ls >/dev/null
galgo inbox --pane m111 | grep -q "viejo111"; check "el resultado sigue en el inbox tras reiniciar" $?
galgo inbox --pane m111 | grep -q "ya no existe"; check "el manager recibe el aviso de que w111 ya no existe" $?
galgo spawn w111b --manager m111 -- bash --norc >/dev/null
galgo send w111b 'galgo done --summary "nuevo111"'
sleep 0.7
galgo ack "$OLD" --pane m111 >/dev/null 2>&1; check "el ack de antes del reinicio se acepta" $?
galgo inbox --pane m111 | grep -q "nuevo111"; check "ese ack no confirmó el mensaje nuevo" $?
galgo inbox --pane m111 | grep -q "viejo111"; [ $? -ne 0 ]; check "el mensaje anterior quedó confirmado" $?
FOREIGN=$(( (7 << 32) + 5 ))
galgo ack "$FOREIGN" --pane m111 2>&1 | grep -q "otra ejecución"; check "un id de otra ejecución se rechaza sin confirmar" $?
galgo inbox --pane m111 | grep -q "nuevo111"; check "tras el rechazo el mensaje nuevo sigue pendiente" $?

echo "112. entorno de paneles: sin marcadores de sesión, con la configuración del usuario (M2, M3); tokens de vista (B1, B3)"
mkdir -p "$TMP/env112"
CLAUDE_CODE_USE_BEDROCK=1 CLAUDE_PID=99 HERDR_PANE_ID=5 HERDR_ENV=1 CLAUDE_CODE_CHILD_SESSION=1 GALGO_SOCKET="$TMP/env112/g.sock" galgo ls >/dev/null 2>&1
GALGO_SOCKET="$TMP/env112/g.sock" galgo spawn e112 -- sh -c "env > $TMP/env112.out; sleep 30" >/dev/null
sleep 0.7
grep -qx 'CLAUDE_CODE_USE_BEDROCK=1' "$TMP/env112.out"; check "el panel conserva la configuración del usuario (proveedor)" $?
! grep -q '^CLAUDE_PID=\|^HERDR_\|^CLAUDE_CODE_CHILD_SESSION=' "$TMP/env112.out"; check "el panel no hereda marcadores de sesión ni de herdr" $?
python3 -I - "$TMP/env112/g.sock" <<'PY112'
import json, socket, sys
def rq(m):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(sys.argv[1])
    s.sendall((json.dumps(m) + "\n").encode())
    line = s.makefile("rb").readline()
    s.close()
    return json.loads(line)["data"]
first = rq({"op": "snapshot", "pane": "e112"})
token = first["gen"]
ok = token >> 16 > 1000000
ok = ok and "rows" in rq({"op": "snapshot", "pane": "e112", "offset": 30, "since": token})
ok = ok and rq({"op": "snapshot", "pane": "e112", "since": token}) == {"unchanged": True, "gen": token}
sys.exit(0 if ok else 1)
PY112
check "el token de vista sale de la hora de arranque y un offset distinto no devuelve unchanged" $?
GALGO_SOCKET="$TMP/env112/g.sock" galgo stop >/dev/null 2>&1

echo "113. workspaces: spawn, ls agrupado y filtrado, deducción desde git, estado anterior sin el campo"
galgo spawn ws-a --workspace "inventia/cotizacion" -- bash --norc >/dev/null
galgo spawn ws-b --workspace "galgo/main" -- bash --norc >/dev/null
galgo ls | grep -q "── inventia/cotizacion (1)"; check "ls agrupa por workspace" $?
galgo ls --workspace "galgo/main" | grep -q "ws-b"; check "ls --workspace muestra los del workspace" $?
galgo ls --workspace "galgo/main" | grep -q "ws-a"; [ $? -ne 0 ]; check "ls --workspace oculta los demás" $?
galgo --json ls --workspace "inventia/cotizacion" | grep -q '"workspace": "inventia/cotizacion"'; check "--json trae el workspace" $?
REPO113="$TMP/repo113"
mkdir -p "$REPO113"
git -C "$REPO113" init -q -b feat-113
git -C "$REPO113" -c user.email=t@t -c user.name=t commit -q --allow-empty -m x
galgo spawn ws-git --cwd "$REPO113" -- bash --norc >/dev/null
galgo --json ls | python3 -c 'import json,sys; p=[x for x in json.load(sys.stdin) if x["name"]=="ws-git"][0]; sys.exit(0 if p["workspace"].endswith("/feat-113") and p["workspace"].startswith("repo113") else 1)'
check "sin --workspace se deduce <repo>/<rama> de git" $?
mkdir -p "$TMP/c113"
printf '%s' '{"version":1,"epoch":1,"next_pane":1,"next_msg":0,"panes":[{"id":1,"name":"viejo","cmd":["bash"],"manager":null,"alive":false,"inbox":[]}]}' > "$TMP/c113/g.state.json"
GALGO_SOCKET="$TMP/c113/g.sock" galgo ls | grep -q "viejo"; check "un estado anterior sin campo de workspace se carga" $?
GALGO_SOCKET="$TMP/c113/g.sock" galgo stop >/dev/null 2>&1

echo "120. M3: un Send no reescribe el estado; un cambio del inbox sí, agrupado"
galgo spawn mw120 -- bash --norc >/dev/null
galgo spawn sw120 --manager mw120 -- bash --norc >/dev/null
sleep 0.8
ST="$TMP/galgo.state.json"
M0=$(python3 -c "import os,sys; print(os.stat(sys.argv[1]).st_mtime_ns)" "$ST")
for i in $(seq 1 200); do galgo send sw120 "x" --no-enter >/dev/null; done
sleep 0.5
M1=$(python3 -c "import os,sys; print(os.stat(sys.argv[1]).st_mtime_ns)" "$ST")
[ "$M0" = "$M1" ]; check "200 Send seguidos no reescriben state.json" $?
galgo send sw120 $'\x15' --no-enter >/dev/null
galgo send sw120 'galgo done --summary "cambio120"' >/dev/null
sleep 0.8
M2=$(python3 -c "import os,sys; print(os.stat(sys.argv[1]).st_mtime_ns)" "$ST")
[ "$M1" != "$M2" ]; check "un resultado sí se guarda" $?

echo "121. M2: sin state.json (o corrupto) el epoch no vuelve a 1; un ack de antes no confirma uno nuevo"
mkdir -p "$TMP/c121" && chmod 700 "$TMP/c121"
export GALGO_SOCKET="$TMP/c121/g.sock"
galgo spawn m121 -- bash --norc >/dev/null
galgo spawn w121 --manager m121 -- bash --norc >/dev/null
galgo send w121 'galgo done --summary "viejo121"' >/dev/null
sleep 0.8
OLD121=$(galgo --json inbox --pane m121 | python3 -c 'import json,sys; print(json.load(sys.stdin)[0]["id"])')
galgo stop >/dev/null 2>&1; sleep 0.5
printf '%s' '{corrupto' > "$TMP/c121/g.state.json"
galgo ls >/dev/null
ls "$TMP/c121" | grep -q "corrupt"; check "el estado corrupto se aparta, no se sobrescribe" $?
galgo spawn m121b -- bash --norc >/dev/null 2>&1
galgo spawn w121b --manager m121b -- bash --norc >/dev/null
galgo send w121b 'galgo done --summary "nuevo121"' >/dev/null
sleep 0.8
galgo ack "$OLD121" --pane m121b >/dev/null 2>&1; [ $? -ne 0 ]; check "el ack de antes del corrupto se rechaza" $?
galgo inbox --pane m121b | grep -q "nuevo121"; check "el mensaje nuevo sigue pendiente" $?
galgo stop >/dev/null 2>&1 || true
export GALGO_SOCKET="$TMP/galgo.sock"

echo "122. M1: un fantasma con mensajes pendientes deja reutilizar su nombre (hereda el inbox) y se puede quitar"
mkdir -p "$TMP/c122" && chmod 700 "$TMP/c122"
export GALGO_SOCKET="$TMP/c122/g.sock"
galgo spawn m122 -- bash --norc >/dev/null
galgo spawn g122 --manager m122 -- bash --norc >/dev/null
galgo spawn w122 --manager g122 -- bash --norc >/dev/null
galgo send w122 'galgo done --summary "resultado122"' >/dev/null
sleep 0.8
galgo stop >/dev/null 2>&1; sleep 0.5
galgo ls >/dev/null
galgo spawn g122 --manager m122 -- bash --norc >/dev/null 2>&1; check "un fantasma con mensajes no bloquea su nombre" $?
galgo inbox --pane g122 | grep -q "resultado122"; check "el nombre reutilizado hereda el inbox pendiente" $?
galgo stop >/dev/null 2>&1; sleep 0.5
galgo ls >/dev/null
galgo kill g122 >/dev/null 2>&1; check "kill quita un fantasma" $?
galgo inbox --pane m122 | grep -q "resultado122"; check "su resultado pasa al manager" $?
galgo ls | grep -q " g122 "; [ $? -ne 0 ]; check "el fantasma desaparece de ls" $?
galgo stop >/dev/null 2>&1 || true
export GALGO_SOCKET="$TMP/galgo.sock"

echo "123. B2: dos daemons en el mismo directorio no comparten estado"
mkdir -p "$TMP/c123" && chmod 700 "$TMP/c123"
GALGO_SOCKET="$TMP/c123/a.sock" galgo spawn soloA -- bash --norc >/dev/null
GALGO_SOCKET="$TMP/c123/b.sock" galgo spawn soloB -- bash --norc >/dev/null
sleep 0.8
grep -q soloA "$TMP/c123/a.state.json" && ! grep -q soloB "$TMP/c123/a.state.json"; check "el estado de A solo tiene sus paneles" $?
grep -q soloB "$TMP/c123/b.state.json" && ! grep -q soloA "$TMP/c123/b.state.json"; check "el estado de B solo tiene sus paneles" $?
GALGO_SOCKET="$TMP/c123/a.sock" galgo stop >/dev/null 2>&1; GALGO_SOCKET="$TMP/c123/b.sock" galgo stop >/dev/null 2>&1

echo "124. B3: un state.json que no es un archivo regular no cuelga el arranque"
mkdir -p "$TMP/c124" && chmod 700 "$TMP/c124"
mkfifo "$TMP/c124/g.state.json"
GALGO_SOCKET="$TMP/c124/g.sock" galgo ls >/dev/null 2>&1 &
LS124=$!
sleep 3
kill -0 "$LS124" 2>/dev/null; [ $? -ne 0 ]; check "galgo ls responde con un FIFO en el lugar del estado" $?
kill "$LS124" 2>/dev/null; wait "$LS124" 2>/dev/null
GALGO_SOCKET="$TMP/c124/g.sock" galgo stop >/dev/null 2>&1

echo "125. uso vivo: un informe del agente (statusline) llega a ls y a galgo usage; sin rutas en la salida"
mkdir -p "$TMP/c125" && chmod 700 "$TMP/c125"
export GALGO_SOCKET="$TMP/c125/g.sock"
rpc() { python3 -c 'import json,socket,sys,os
s=socket.socket(socket.AF_UNIX); s.connect(os.environ["GALGO_SOCKET"]); s.sendall((sys.argv[1]+"\n").encode()); buf=b""
while not buf.endswith(b"\n"):
    d=s.recv(65536)
    if not d: break
    buf+=d
print(buf.decode().strip())' "$1"; }
galgo spawn u125 -- bash --norc >/dev/null
RESET=$(( $(date +%s) + 8040 ))
rpc "{\"op\":\"usage_report\",\"pane\":\"u125\",\"agent\":\"claude\",\"model\":\"opus-5.5\",\"context_tokens\":598000,\"context_window\":1000000,\"cost_usd\":7.07,\"limits\":[{\"name\":\"five_hour\",\"used_pct\":15.0,\"resets_at\":$RESET},{\"name\":\"seven_day\",\"used_pct\":14.0,\"resets_at\":null}]}" | grep -q '"ok":true'; check "el informe del agente se acepta" $?
galgo --json ls | python3 -c 'import json,sys
p=[x for x in json.load(sys.stdin) if x["name"]=="u125"][0]["usage"]
assert abs(p["context_pct"]-59.8)<0.01 and p["cost_source"]=="statusline" and p["cost_usd"]==7.07 and p["model"]=="opus-5.5"'
check "ls trae contexto, coste y origen del informe" $?
OUT=$(galgo usage)
echo "$OUT" | grep -qF "60% 598k" && echo "$OUT" | grep -qF "7.07 \$ (statusline)"; check "galgo usage muestra contexto y coste con origen" $?
LIM=$(galgo usage --limits)
echo "$LIM" | grep -qF "5h 15%" && echo "$LIM" | grep -qF "7d 14%" && echo "$LIM" | grep -qF "reinicia en"; check "galgo usage --limits muestra cuotas con reinicio" $?
galgo usage --by agent | grep -q claude; check "galgo usage --by agent agrupa por agente" $?
galgo usage --by model | grep -qF "opus-5.5"; check "galgo usage --by model agrupa por modelo" $?
ALL=$(galgo usage; galgo --json usage; galgo usage --limits; galgo usage --by agent)
! echo "$ALL" | grep -qF "$TMP" && ! echo "$ALL" | grep -qF "cwd" && ! echo "$ALL" | grep -qF "/Users"; check "las salidas de galgo usage no contienen rutas" $?

echo "126. uso desde el transcript: un Hook con fuente se sigue y el sondeo recoge líneas nuevas; state.json no guarda uso"
mkdir -p "$TMP/c126" && chmod 700 "$TMP/c126"
export GALGO_SOCKET="$TMP/c126/g.sock"
TR="$TMP/c126/claude.jsonl"
printf '%s\n' '{"type":"assistant","isSidechain":false,"requestId":"r1","message":{"id":"m1","model":"claude-opus-5-5","usage":{"input_tokens":1000,"output_tokens":200,"cache_read_input_tokens":500,"cache_creation_input_tokens":0}}}' > "$TR"
galgo spawn t126 -- bash --norc >/dev/null
rpc_en t126 "{\"op\":\"hook\",\"pane\":\"t126\",\"event\":\"working\",\"summary\":null,\"source\":{\"agent\":\"claude\",\"session_id\":\"s1\",\"transcript\":\"$TR\"}}" | grep -q '"ok":true'; check "el hook con fuente se acepta" $?
sleep 2.5
galgo --json ls | python3 -c 'import json,sys
p=[x for x in json.load(sys.stdin) if x["name"]=="t126"][0]["usage"]
assert p["input"]==1000 and p["output"]==200 and p["cache_read"]==500'
check "el transcript alimenta el uso del panel" $?
printf '%s\n' '{"type":"assistant","isSidechain":false,"requestId":"r2","message":{"id":"m2","model":"claude-opus-5-5","usage":{"input_tokens":300,"output_tokens":1,"cache_read_input_tokens":0,"cache_creation_input_tokens":0}}}' >> "$TR"
sleep 2.5
galgo --json ls | python3 -c 'import json,sys
p=[x for x in json.load(sys.stdin) if x["name"]=="t126"][0]["usage"]
assert p["input"]==1300'
check "el sondeo recoge líneas nuevas sin un hook nuevo" $?
rpc '{"op":"usage_report","pane":"t126","agent":"claude","cost_usd":9.99}' | grep -q '"ok":true'
galgo --json ls | python3 -c 'import json,sys
p=[x for x in json.load(sys.stdin) if x["name"]=="t126"][0]["usage"]
assert p["cost_usd"]==9.99 and p["cost_source"]=="statusline"'
check "un informe del agente pisa el coste del transcript" $?
! grep -q "claude.jsonl" "$TMP/c126/g.state.json" && ! grep -q '"usage"' "$TMP/c126/g.state.json" && ! grep -q '"input"' "$TMP/c126/g.state.json"; check "state.json no guarda uso ni la ruta del transcript" $?

echo "127. galgo usage: errores claros; el uso vive solo en memoria y no vuelve tras reiniciar"
galgo usage --pane nope >/dev/null 2>&1; [ $? -ne 0 ]; check "--pane con un panel que no existe falla" $?
galgo usage --by agent --pane t126 >/dev/null 2>&1; [ $? -ne 0 ]; check "--by y --pane no se combinan" $?
galgo usage --by quien >/dev/null 2>&1; [ $? -ne 0 ]; check "--by solo acepta workspace, agent o model" $?
galgo stop >/dev/null 2>&1; sleep 0.5
galgo ls >/dev/null
galgo --json ls | python3 -c 'import json,sys
ps=[x for x in json.load(sys.stdin) if x["name"]=="t126"]
# Un panel sin trabajo no vuelve tras reiniciar; si volviera, no traería el uso del disco.
assert not ps or ps[0]["usage"] is None'
check "tras reiniciar el daemon, el uso no vuelve del disco" $?
galgo stop >/dev/null 2>&1
export GALGO_SOCKET="$TMP/galgo.sock"

# PID del daemon que escucha en un socket (lsof lista también a los clientes; se filtra por nombre).
daemon_pid() {
  for p in $(lsof -t "$1" 2>/dev/null); do
    if ps -o comm= -p "$p" 2>/dev/null | grep -q galgod; then echo "$p"; return; fi
  done
}

echo "130. M1: una confirmación (ack o wait) queda en disco; un SIGKILL después no la hace reaparecer"
mkdir -p "$TMP/c130" && chmod 700 "$TMP/c130"
export GALGO_SOCKET="$TMP/c130/g.sock"
galgo spawn m130 -- bash --norc >/dev/null
galgo spawn w130 --manager m130 -- bash --norc >/dev/null
galgo spawn w130b --manager m130 -- bash --norc >/dev/null
galgo done --pane w130 --summary "ackeado130" >/dev/null
galgo done --pane w130b --summary "waitres130" >/dev/null
( galgo wait w130b --pane m130 --timeout 10 > "$TMP/c130/wait" 2>&1 ) &
sleep 0.5
galgo ack "$(galgo --json inbox --pane m130 | python3 -c 'import json,sys; print([m["id"] for m in json.load(sys.stdin) if "ackeado130" in m["summary"]][0])')" --pane m130 >/dev/null
wait
grep -q "waitres130" "$TMP/c130/wait"; check "wait entrega el resultado" $?
sleep 0.5
kill -9 "$(daemon_pid "$GALGO_SOCKET")" 2>/dev/null; sleep 0.5
galgo ls >/dev/null
! galgo inbox --pane m130 | grep -q "ackeado130\|waitres130"; check "lo confirmado no reaparece tras SIGKILL" $?
galgo stop >/dev/null 2>&1; sleep 0.3

echo "131. M2: un done respondido con éxito sobrevive a un SIGTERM inmediato"
mkdir -p "$TMP/c131" && chmod 700 "$TMP/c131"
export GALGO_SOCKET="$TMP/c131/g.sock"
galgo spawn m131 -- bash --norc >/dev/null
galgo spawn w131 --manager m131 -- bash --norc >/dev/null
galgo done --pane w131 --summary "resultadoB131" >/dev/null
kill -TERM "$(daemon_pid "$GALGO_SOCKET")" 2>/dev/null; sleep 0.8
galgo ls >/dev/null
galgo inbox --pane m131 | grep -q "resultadoB131"; check "el resultado sigue tras SIGTERM justo después del done" $?
galgo stop >/dev/null 2>&1; sleep 0.3

echo "132. M3: un git que no responde no detiene al daemon: ls responde mientras el spawn espera"
mkdir -p "$TMP/c132/bin" && chmod 700 "$TMP/c132" && printf '#!/bin/sh\nexec sleep 30\n' > "$TMP/c132/bin/git" && chmod +x "$TMP/c132/bin/git"
export GALGO_SOCKET="$TMP/c132/g.sock"
PATH="$TMP/c132/bin:$PATH" galgo spawn s132 -- bash --norc > "$TMP/c132/spawn" 2>&1 &
SPAWN132=$!
sleep 0.5
MS=$(python3 -c 'import subprocess,time; t=time.time(); subprocess.run(["galgo","ls"],capture_output=True); print(int((time.time()-t)*1000))')
[ "$MS" -lt 1000 ]; check "ls responde en menos de 1 s con un git colgado ($MS ms)" $?
wait $SPAWN132; check "el spawn termina sin workspace tras el tiempo límite" $?
galgo stop >/dev/null 2>&1; sleep 0.3

echo "133. B2: un workspace con caracteres de control se rechaza"
mkdir -p "$TMP/c133" && chmod 700 "$TMP/c133"
export GALGO_SOCKET="$TMP/c133/g.sock"
galgo spawn x133 --workspace $'ws\e[31mROJO' -- bash --norc >/dev/null 2>"$TMP/c133/err"; [ $? -ne 0 ]; check "un workspace con ESC no se crea" $?
grep -q "caracteres de control" "$TMP/c133/err"; check "el error dice por qué" $?
galgo stop >/dev/null 2>&1; sleep 0.3

echo "134. B3: un fantasma reutilizado con el mismo manager hereda sin inyectar; con otro manager, sus pendientes van al suyo"
mkdir -p "$TMP/c134" && chmod 700 "$TMP/c134"
export GALGO_SOCKET="$TMP/c134/g.sock"
galgo spawn m134 -- bash --norc >/dev/null
galgo spawn w134 --manager m134 -- bash --norc >/dev/null
galgo spawn c134 --manager w134 -- bash --norc >/dev/null
galgo done --pane c134 --summary "resultado134" >/dev/null
galgo spawn w134b --manager m134 -- bash --norc >/dev/null
galgo spawn c134b --manager w134b -- bash --norc >/dev/null
galgo done --pane c134b --summary "resultado134b" >/dev/null
sleep 0.8
galgo stop >/dev/null 2>&1; sleep 0.5
galgo ls >/dev/null
galgo spawn w134 --manager m134 --inject -- bash --norc >"$TMP/c134/same" 2>&1
grep -q "mensaje(s) de la ejecución anterior de w134" "$TMP/c134/same"; check "el panel reutilizado avisa de lo heredado" $?
galgo inbox --pane w134 | grep -q "resultado134"; check "hereda el mensaje del mismo manager" $?
sleep 3
! galgo read w134 | grep -q "resultado134"; check "lo heredado no se escribe en el terminal" $?
galgo spawn m134x -- bash --norc >/dev/null
galgo spawn w134b --manager m134x -- bash --norc >/dev/null 2>&1
galgo inbox --pane m134 | grep -q "resultado134b"; check "con otro manager, el pendiente va a su manager anterior" $?
! galgo inbox --pane w134b | grep -q "resultado134b"; check "el panel nuevo no hereda lo de otro rol" $?
galgo stop >/dev/null 2>&1; sleep 0.3

echo "135. M4: un worker apuntado a un fantasma sigue entregando cuando el manager se recrea"
mkdir -p "$TMP/c135" && chmod 700 "$TMP/c135"
export GALGO_SOCKET="$TMP/c135/g.sock"
galgo spawn m135 -- bash --norc >/dev/null
galgo spawn w135 --manager m135 -- bash --norc >/dev/null
galgo stop >/dev/null 2>&1; sleep 0.5
galgo ls >/dev/null
# Sin trabajo pendiente, w135 no vuelve tras el reinicio: se recrea con su manager (nombre reutilizado).
galgo spawn m135 -- bash --norc >/dev/null 2>&1; check "el manager se recrea con su nombre" $?
galgo spawn w135 --manager m135 -- bash --norc >/dev/null 2>&1
galgo done --pane w135 --summary "resultado135" >/dev/null 2>"$TMP/c135/done"; [ $? -eq 0 ]; check "el done del worker se acepta" $?
galgo inbox --pane m135 | grep -q "resultado135"; check "el resultado llega al manager recreado" $?
galgo stop >/dev/null 2>&1; sleep 0.3

echo "136. M5: el estado de la versión anterior (state.json junto al socket) se migra sin perder pendientes"
mkdir -p "$TMP/c136" && chmod 700 "$TMP/c136"
export GALGO_SOCKET="$TMP/c136/g.sock"
galgo spawn m136 -- bash --norc >/dev/null
galgo spawn w136 --manager m136 -- bash --norc >/dev/null
galgo done --pane w136 --summary "pendiente136" >/dev/null
galgo stop >/dev/null 2>&1; sleep 0.5
mv "$TMP/c136/g.state.json" "$TMP/c136/state.json"
galgo ls >/dev/null
galgo inbox --pane m136 | grep -q "pendiente136"; check "el pendiente de la versión anterior se conserva" $?
ls "$TMP/c136" | grep -q "^state.json.migrated-"; check "el archivo anterior queda renombrado, no se vuelve a cargar" $?
[ ! -e "$TMP/c136/state.json" ]; check "state.json ya no está en su sitio" $?
galgo stop >/dev/null 2>&1; sleep 0.3
export GALGO_SOCKET="$TMP/galgo.sock"

echo "140. statusline Claude: encadenamiento, privacidad y restauración"
HOME130="$TMP/home130"; mkdir -p "$HOME130/.claude"
printf '%s\n' '{"statusLine":{"type":"command","command":"cat","padding":3},"model":"conservar"}' > "$HOME130/.claude/settings.json"
env -u CLAUDE_CONFIG_DIR HOME="$HOME130" galgo hooks install claude --statusline --yes >/dev/null
cp "$HOME130/.claude/settings.json" "$TMP/statusline130-installed"
env -u CLAUDE_CONFIG_DIR HOME="$HOME130" galgo hooks install claude --statusline --yes >/dev/null
cmp -s "$HOME130/.claude/settings.json" "$TMP/statusline130-installed"; check "statusline instalador idempotente" $?
printf '%s\n' '{"model":{"id":"claude-opus-5-5"},"cost":{"total_cost_usd":2.75},"context_window":{"context_window_size":1000,"current_usage":{"input_tokens":10,"cache_read_input_tokens":20,"cache_creation_input_tokens":3}},"rate_limits":{"five_hour":{"used_percentage":20,"resets_at":2000000000}},"private":"SECRETO"}' > "$TMP/statusline130-input"
env -u GALGO_PANE HOME="$HOME130" galgo statusline claude --backup "$HOME130/.claude/settings.json.galgo-statusline" < "$TMP/statusline130-input" > "$TMP/statusline130-output"
cmp -s "$TMP/statusline130-input" "$TMP/statusline130-output"; check "statusline previo recibe stdin y devuelve stdout exacto sin panel" $?
GALGO_SOCKET="$TMP/no-statusline.sock" GALGO_PANE=status130 HOME="$HOME130" galgo statusline claude --backup "$HOME130/.claude/settings.json.galgo-statusline" < "$TMP/statusline130-input" > "$TMP/statusline130-output"
cmp -s "$TMP/statusline130-input" "$TMP/statusline130-output" && [ ! -S "$TMP/no-statusline.sock" ]; check "statusline previo funciona sin arrancar daemon ausente" $?
galgo spawn status130 -- bash --norc >/dev/null
GALGO_PANE=status130 HOME="$HOME130" galgo statusline claude --backup "$HOME130/.claude/settings.json.galgo-statusline" < "$TMP/statusline130-input" > "$TMP/statusline130-output"
sleep 1
galgo --json usage --pane status130 > "$TMP/usage130.json"
python3 -I - "$TMP/usage130.json" <<'PY130'
import json,sys
u=json.load(open(sys.argv[1]))['panes'][0]['usage']
assert u['context_tokens']==33 and u['context_window']==1000 and u['cost_usd']==2.75
assert 'SECRETO' not in json.dumps(u)
PY130
check "statusline informa solo métricas al daemon" $?
galgo --json usage --limits > "$TMP/limits130.json"
python3 -I - "$TMP/limits130.json" <<'PY130B'
import json,sys
l=json.load(open(sys.argv[1]))['limits']; assert any(x['agent']=='claude' and any(w['minutes']==300 and w['used_pct']==20 for w in x['windows']) for x in l)
PY130B
check "statusline informa cuota cinco horas" $?
env -u CLAUDE_CONFIG_DIR HOME="$HOME130" galgo hooks uninstall claude --yes >/dev/null
python3 -I - "$HOME130/.claude/settings.json" <<'PY130C'
import json,sys
v=json.load(open(sys.argv[1])); assert v['statusLine']=={'type':'command','command':'cat','padding':3} and v['model']=='conservar'
PY130C
check "uninstall restaura statusline previo y configuración ajena" $?
[ ! -e "$HOME130/.claude/settings.json.galgo-statusline" ]; check "uninstall retira respaldo auxiliar restaurado" $?

echo "141. hooks de Claude, Codex y PI asocian fuentes de uso"
for agent in claude codex pi; do galgo spawn "source131-$agent" -- bash --norc >/dev/null; done
printf '%s\n' '{"type":"assistant","isSidechain":false,"message":{"id":"m1","model":"claude-opus-5-5","usage":{"input_tokens":123,"output_tokens":5}}}' > "$TMP/source131-claude.jsonl"
printf '{"hook_event_name":"UserPromptSubmit","session_id":"s1","transcript_path":"%s"}\n' "$TMP/source131-claude.jsonl" | hook_en source131-claude claude
printf '%s\n' '{"type":"turn_context","payload":{"model":"gpt-5.6-terra"}}' '{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":456,"output_tokens":7},"last_token_usage":{"input_tokens":456,"output_tokens":7},"model_context_window":10000}}}' > "$TMP/source131-codex.jsonl"
printf '{"hook_event_name":"UserPromptSubmit","session_id":"s2","transcript_path":"%s"}\n' "$TMP/source131-codex.jsonl" | hook_en source131-codex codex
printf '%s\n' '{"type":"message","message":{"role":"assistant","usage":{"input":12,"output":3,"cost":{"total":0.1}}}}' > "$TMP/source131-pi.jsonl"
printf '{"type":"agent_start","sessionId":"s3","sessionFile":"%s","context":{"tokens":42,"contextWindow":1000}}\n' "$TMP/source131-pi.jsonl" | hook_en source131-pi pi
sleep 3
for agent in claude codex pi; do galgo --json usage --pane "source131-$agent" > "$TMP/usage131-$agent.json"; done
python3 -I - "$TMP" <<'PY131'
import json,os,sys
p=sys.argv[1]
def u(agent): return json.load(open(os.path.join(p,'usage131-'+agent+'.json')))['panes'][0]['usage']
assert u('claude')['input']==123
assert u('codex')['input']==456
assert u('pi')['input']==12 and u('pi')['context_tokens']==42 and u('pi')['context_window']==1000
assert p not in json.dumps([u('claude'),u('codex'),u('pi')])
PY131
check "fuentes llegan al tracker y contexto PI al daemon sin rutas en salida" $?

echo "142. statusline modificado por usuario no se sobrescribe"
HOME132="$TMP/home132"; mkdir -p "$HOME132/.claude"
printf '%s\n' '{"statusLine":{"type":"command","command":"cat"}}' > "$HOME132/.claude/settings.json"
env -u CLAUDE_CONFIG_DIR HOME="$HOME132" galgo hooks install claude --statusline --yes >/dev/null
python3 -I - "$HOME132/.claude/settings.json" <<'PY132'
import json,sys
p=sys.argv[1]; v=json.load(open(p)); v['statusLine']['command']='printf usuario'; open(p,'w').write(json.dumps(v))
PY132
env -u CLAUDE_CONFIG_DIR HOME="$HOME132" galgo hooks uninstall claude --yes >/dev/null
python3 -I - "$HOME132/.claude/settings.json" "$HOME132/.claude/settings.json.galgo-statusline" <<'PY132B'
import json,sys
assert json.load(open(sys.argv[1]))['statusLine']['command']=='printf usuario'
assert json.load(open(sys.argv[2]))['previous']['command']=='cat'
PY132B
check "uninstall conserva edición y respaldo previo" $?
env -u GALGO_PANE galgo statusline claude < "$TMP/statusline130-input" | grep -qx galgo; check "sin comando previo ofrece línea propia" $?
echo "137. uso de Claude con el id real claude-sonnet-5-5: modelo y coste de lista; contexto en tokens, sin porcentaje"
mkdir -p "$TMP/c137" && chmod 700 "$TMP/c137"
export GALGO_SOCKET="$TMP/c137/g.sock"
TR137="$TMP/c137/sonnet.jsonl"
printf '%s\n' '{"type":"assistant","isSidechain":false,"requestId":"r1","message":{"id":"m1","model":"claude-sonnet-5-5","usage":{"input_tokens":1000,"output_tokens":200,"cache_read_input_tokens":500,"cache_creation_input_tokens":100,"cache_creation":{"ephemeral_5m_input_tokens":100,"ephemeral_1h_input_tokens":0}}}}' > "$TR137"
galgo spawn t137 -- bash --norc >/dev/null
rpc() { python3 -c 'import json,socket,sys,os
s=socket.socket(socket.AF_UNIX); s.connect(os.environ["GALGO_SOCKET"]); s.sendall((sys.argv[1]+"\n").encode()); buf=b""
while not buf.endswith(b"\n"):
    d=s.recv(65536)
    if not d: break
    buf+=d
print(buf.decode().strip())' "$1"; }
rpc_en t137 "{\"op\":\"hook\",\"pane\":\"t137\",\"event\":\"working\",\"summary\":null,\"source\":{\"agent\":\"claude\",\"session_id\":\"s137\",\"transcript\":\"$TR137\"}}" | grep -q '"ok":true'; check "el hook con el transcript sintético se acepta" $?
sleep 2.5
galgo --json ls | python3 -c 'import json,sys
u=[x for x in json.load(sys.stdin) if x["name"]=="t137"][0]["usage"]
assert u["model"]=="claude-sonnet-5-5", u["model"]
assert u["cost_source"]=="list_price" and abs(u["cost_usd"]-0.0043)<1e-9, (u["cost_source"], u["cost_usd"])
assert u["context_tokens"]==1600 and u["context_pct"] is None and u["context_window"] is None, u'
check "modelo, coste de lista (0,0043 \$) y contexto sin ventana inventada" $?
galgo usage --pane t137 | grep -qF "claude-sonnet-5-5"; check "galgo usage muestra el modelo" $?
galgo usage --pane t137 | grep -qF "1600"; [ $? -ne 0 ]; check "galgo usage muestra el contexto en tokens (1,6k), no en porcentaje" $?
galgo usage --by model | grep -qF "claude-sonnet-5-5"; check "galgo usage --by model agrupa por el id real" $?
galgo stop >/dev/null 2>&1; sleep 0.3
export GALGO_SOCKET="$TMP/galgo.sock"

echo "138. título de la tarea: galgo title llega a ls; vacío lo borra; caracteres de control se rechazan"
mkdir -p "$TMPDIR/c138" 2>/dev/null; mkdir -p "$TMP/c138" && chmod 700 "$TMP/c138"
export GALGO_SOCKET="$TMP/c138/g.sock"
galgo spawn t138 -- bash --norc >/dev/null
galgo title "bug de ventas" --pane t138 >/dev/null; check "galgo title acepta un título" $?
galgo --json ls | python3 -c 'import json,sys
p=[x for x in json.load(sys.stdin) if x["name"]=="t138"][0]
assert p["title"]=="bug de ventas", p.get("title")'
check "el título aparece en ls" $?
galgo title "" --pane t138 >/dev/null
galgo --json ls | python3 -c 'import json,sys
p=[x for x in json.load(sys.stdin) if x["name"]=="t138"][0]
assert p.get("title") is None'
check "un título vacío lo borra" $?
galgo title $'x\e[31m' --pane t138 >/dev/null 2>&1; [ $? -ne 0 ]; check "un título con caracteres de control se rechaza" $?

echo "139. worktree de tarea: spawn --worktree crea un worktree propio en una rama nueva y el panel arranca dentro"
mkdir -p "$TMP/c139" && chmod 700 "$TMP/c139"
export GALGO_SOCKET="$TMP/c139/g.sock"
H139="$TMP/home139"; mkdir -p "$H139"
R139="$TMP/c139/repo"; mkdir -p "$R139" && git -C "$R139" init -q && git -C "$R139" -c user.name=e2e -c user.email=e2e@test commit -q --allow-empty -m base
HOME="$H139" galgo spawn wt139 --cwd "$R139" --worktree tarea-e2e -- bash --norc >/dev/null; check "spawn con --worktree" $?
WT139=$(galgo --json ls | python3 -c 'import json,sys
p=[x for x in json.load(sys.stdin) if x["name"]=="wt139"][0]
print(p["cwd"])')
# El cwd vivo llega con la ruta real (macOS resuelve /var a /private/var): se compara con la ruta canónica.
RW139=$(cd "$H139" && pwd -P)
case "$WT139" in "$RW139/.galgo/worktrees/"*) true;; *) false;; esac; check "el panel arranca en ~/.galgo/worktrees" $?
[ "$(git -C "$WT139" rev-parse --abbrev-ref HEAD)" = tarea-e2e ]; check "el worktree está en la rama nueva" $?
galgo --json ls | python3 -c 'import json,sys
p=[x for x in json.load(sys.stdin) if x["name"]=="wt139"][0]
assert p["workspace"]=="repo/tarea-e2e", p.get("workspace")'
check "el workspace sale del repo original" $?
HOME="$H139" galgo spawn wt139b --cwd "$R139" --worktree tarea-e2e -- bash --norc >/dev/null 2>&1; [ $? -ne 0 ]; check "una rama que ya existe se rechaza" $?
HOME="$H139" galgo spawn wt139c --cwd "$TMP" --worktree otra -- bash --norc >/dev/null 2>&1; [ $? -ne 0 ]; check "fuera de un repo git no hay worktree" $?

echo "143. worktree de tarea: el resultado lleva los cambios; fusionar exige --yes y descartar borra sin fusionar"
export GALGO_SOCKET="$TMP/c139/g.sock"
galgo spawn mgr140 -- bash --norc >/dev/null
HOME="$H139" galgo spawn wt140 --cwd "$R139" --manager mgr140 --worktree tarea-140 -- bash --norc >/dev/null; check "worker con manager y worktree" $?
WT140=$(galgo --json ls | python3 -c 'import json,sys
print([x for x in json.load(sys.stdin) if x["name"]=="wt140"][0]["cwd"])')
galgo send wt140 "echo hola > nuevo140.txt && git add -A && git commit -qm trabajo140" >/dev/null
for i in $(seq 1 50); do [ -f "$WT140/nuevo140.txt" ] && git -C "$WT140" log -1 --format=%s 2>/dev/null | grep -q trabajo140 && break; sleep 0.2; done
[ "$(git -C "$WT140" log -1 --format=%s)" = trabajo140 ]; check "el worker hace su commit en el worktree" $?
galgo send wt140 "" >/dev/null 2>&1
GALGO_PANE=wt140 galgo done --summary "listo" >/dev/null; check "el worker reporta Done" $?
galgo inbox --pane mgr140 | grep -q "nuevo140.txt"; check "el resultado llega al manager con los cambios" $?
galgo worktree diff wt140 | grep -q "nuevo140.txt"; check "galgo worktree diff muestra el archivo" $?
galgo worktree accept wt140 >/dev/null 2>&1; [ $? -ne 0 ] && [ ! -f "$R139/nuevo140.txt" ]; check "fusionar sin --yes no toca el repo" $?
galgo worktree accept wt140 --yes >/dev/null; check "fusionar con --yes" $?
[ -f "$R139/nuevo140.txt" ] && [ ! -e "$WT140" ]; check "el archivo llega al repo principal y el worktree se borra" $?
HOME="$H139" galgo spawn wt140b --cwd "$R139" --worktree tarea-140b -- bash --norc >/dev/null; check "segundo worker con worktree" $?
WT140B=$(galgo --json ls | python3 -c 'import json,sys
print([x for x in json.load(sys.stdin) if x["name"]=="wt140b"][0]["cwd"])')
galgo worktree discard wt140b >/dev/null 2>&1; [ -d "$WT140B" ]; check "descartar sin --yes no borra" $?
galgo worktree discard wt140b --yes >/dev/null; check "descartar con --yes" $?
[ ! -e "$WT140B" ] && [ -z "$(git -C "$R139" branch --list tarea-140b)" ]; check "el worktree y la rama descartados desaparecen" $?
galgo stop >/dev/null 2>&1; sleep 0.3
export GALGO_SOCKET="$TMP/galgo.sock"

echo "144. suscripción empujada: un cambio de pantalla llega sin sondeo; el cierre del panel avisa"
export GALGO_SOCKET="$TMP/c144/g.sock"; mkdir -p "$TMP/c144" && chmod 700 "$TMP/c144"
galgo spawn w144 -- /bin/cat >/dev/null; check "panel para la suscripción" $?
python3 - "$GALGO_SOCKET" <<'PYEOF'
import json, socket, subprocess, sys, time
ruta = sys.argv[1]
s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
s.settimeout(3)
s.connect(ruta)
s.sendall((json.dumps({"op": "watch", "pane": "w144"}) + "\n").encode())
f = s.makefile("r")
def leer():
    return json.loads(f.readline())
assert leer()["event"] == "watching"
assert leer()["event"] == "changed", "el estado actual se avisa al abrir"
# Un panel recién creado puede emitir un aviso más al arrancar: después del envío se espera el primer aviso
# posterior, saltando los que lleguen antes del texto.
subprocess.run(["galgo", "send", "w144", "hola-suscripcion"], check=True, capture_output=True)
t0 = time.time()
ev = leer()
while ev["event"] != "changed" and time.time() - t0 < 3:
    ev = leer()
assert ev["event"] == "changed" and time.time() - t0 < 2, ev
subprocess.run(["galgo", "kill", "w144"], check=True, capture_output=True)
t0 = time.time()
ev = leer()
while ev["event"] == "changed" and time.time() - t0 < 3:
    ev = leer()
assert ev["event"] == "closed", ev
PYEOF
check "un cambio llega como aviso y el cierre también" $?
galgo stop >/dev/null 2>&1
export GALGO_SOCKET="$TMP/galgo.sock"
echo "145. modo orquestador: el remitente sale del panel real; sin hooks, con un shell o con hooks viejos no hay entrega (A1, A2)"
export GALGO_SOCKET="$TMP/c145/g.sock"; mkdir -p "$TMP/c145" "$TMP/fakebin" && chmod 700 "$TMP/c145"
# Agente falso compartido: está dentro de su panel, avisa que está libre con Stop, cierra las tareas que le llegan y,
# si le escriben DELEGAR:<destino>, delega a ese panel. Su hook sale del panel (la sesión del pty).
cat > "$TMP/fakebin/agente-falso.sh" <<'FAKE_EOF'
#!/bin/sh
emite() { echo "{\"hook_event_name\":\"$1\"}" | galgo hook claude >/dev/null 2>&1; }
printf '%s\n' "$@" > "$TMP_ARGS_DIR/$GALGO_PANE_NAME.args" 2>/dev/null
emite Stop
while printf '> '; IFS= read -r linea; do
  case "$linea" in
    *DELEGAR*)
      to=$(echo "$linea" | sed -n 's/.*DELEGAR:\([A-Za-z0-9_-]*\).*/\1/p'); [ -n "$to" ] || to="$DESTINO"
      galgo delegate "$to" crea x.txt --context "en la raíz" >"$TMP_ARGS_DIR/$GALGO_PANE_NAME.delegate.$to" 2>&1; emite Stop ;;
    *"encargo⟧"*)
      id=$(echo "$linea" | sed -n 's/.*⟦galgo #\([0-9][0-9]*\) .*/\1/p')
      galgo task done "$id" "hecho por $GALGO_PANE_NAME" >/dev/null 2>&1; emite Stop ;;
  esac
done
FAKE_EOF
cat > "$TMP/fakebin/claude" <<'FAKE_EOF'
#!/bin/sh
exec sh "$TMP_FAKE_DIR/agente-falso.sh" "$@"
FAKE_EOF
chmod +x "$TMP/fakebin/agente-falso.sh" "$TMP/fakebin/claude"
export TMP_FAKE_DIR="$TMP/fakebin" TMP_ARGS_DIR="$TMP/c145" DESTINO=codex145; ANTES_PATH="$PATH"; export PATH="$TMP/fakebin:$PATH"
galgo spawn jefe145 -- claude >/dev/null; galgo spawn codex145 -- claude >/dev/null
galgo spawn sinhooks145 -- cat >/dev/null; galgo spawn shell145 -- bash --norc >/dev/null
check "paneles de prueba" $?
for i in $(seq 1 50); do python3 -c 'import json,subprocess,sys
ps=json.loads(subprocess.run(["galgo","--json","ls"],capture_output=True,text=True).stdout)
sys.exit(0 if all(p.get("hooked") for p in ps if p["name"] in ("jefe145","codex145")) else 1)' && break; sleep 0.2; done
# Un shell con hooks viejos (turn_ended) no es un agente: su primer plano es bash y no recibe nada.
rpc_en shell145 '{"op": "hook", "pane": "shell145", "event": "turn_ended", "summary": null}' >/dev/null
galgo send jefe145 "DELEGAR:sinhooks145" >/dev/null
for i in $(seq 1 40); do galgo tasks --all 2>/dev/null | grep -q "jefe145 → sinhooks145" && break; sleep 0.2; done
galgo tasks --all | grep "jefe145 → sinhooks145" | grep -q "pendiente"; check "sin hooks la tarea queda pendiente" $?
galgo send jefe145 "DELEGAR:shell145" >/dev/null
for i in $(seq 1 40); do galgo tasks --all 2>/dev/null | grep -q "jefe145 → shell145" && break; sleep 0.2; done
galgo tasks --all | grep "jefe145 → shell145" | grep -q "pendiente"; check "un shell con hooks viejos no recibe la tarea (A1)" $?
python3 -c 'import json,subprocess,sys
ps=json.loads(subprocess.run(["galgo","--json","ls"],capture_output=True,text=True).stdout)
sys.exit(0 if not next(p for p in ps if p["name"]=="shell145").get("hooked") else 1)'; check "el shell deja de contar como agente" $?
# A2: un Stop falso desde fuera del panel (con GALGO_PANE puesto a mano) no fuerza la entrega.
echo '{"hook_event_name":"Stop"}' | hook_directo sinhooks145 >/dev/null 2>&1
sleep 0.5; galgo tasks --all | grep "jefe145 → sinhooks145" | grep -q "pendiente"; check "un hook desde fuera del panel no fuerza la entrega (A2)" $?
galgo send jefe145 "DELEGAR:codex145" >/dev/null
ok=0; for i in $(seq 1 60); do galgo inbox --pane jefe145 2>/dev/null | grep -q "hecho por codex145" && { ok=1; break; }; sleep 0.25; done
[ $ok = 1 ]; check "el worker libre recibe la tarea, la cierra y el resultado vuelve al manager" $?
galgo tasks --pane jefe145 | grep -q "lista"; check "la tarea queda lista en el registro" $?
env -u GALGO_PANE galgo delegate codex145 algo >/dev/null 2>&1; [ $? -ne 0 ]; check "un proceso fuera de los paneles no delega" $?
TID=$(galgo --json tasks --all | python3 -c 'import json,sys; print(next(t["id"] for t in json.load(sys.stdin) if t["from"]=="jefe145"))')
env -u GALGO_PANE galgo task done "$TID" "ajeno" >/dev/null 2>&1; [ $? -ne 0 ]; check "un proceso fuera de los paneles no cierra tareas" $?
export PATH="$ANTES_PATH"; unset TMP_FAKE_DIR TMP_ARGS_DIR DESTINO
echo "147. modo orquestador (lanzamiento): claude y codex arrancan con el MCP de galgo y su rol; una tarea delegada se responde de punta a punta (agentes falsos con hooks)"
export GALGO_SOCKET="$TMP/c147/g.sock"; mkdir -p "$TMP/c147" && chmod 700 "$TMP/c147"
cat > "$TMP/fakebin/claude" <<'FAKE_EOF'
#!/bin/sh
exec sh "$TMP_FAKE_DIR/agente-falso.sh" "$@"
FAKE_EOF
cat > "$TMP/fakebin/codex" <<'FAKE_EOF'
#!/bin/sh
printf '%s\n' "$@" > "$TMP_ARGS_DIR/$GALGO_PANE_NAME.args"
sleep 30
FAKE_EOF
chmod +x "$TMP/fakebin/claude" "$TMP/fakebin/codex"
export TMP_FAKE_DIR="$TMP/fakebin" TMP_ARGS_DIR="$TMP/c147" DESTINO=w147; ANTES_PATH="$PATH"; export PATH="$TMP/fakebin:$PATH"
galgo spawn jefe147 --orquestador --rol manager -- claude >/dev/null; galgo spawn w147 --orquestador --rol worker -- claude >/dev/null; galgo spawn cx147 --orquestador --rol reviewer -- codex >/dev/null
check "lanzados con --orquestador" $?
for i in $(seq 1 50); do [ -f "$TMP/c147/w147.args" ] && [ -f "$TMP/c147/cx147.args" ] && break; sleep 0.2; done
grep -q -- "--mcp-config" "$TMP/c147/jefe147.args" && grep -q 'GALGO_PANE' "$TMP/c147/jefe147.args" && grep -q 'jefe147' "$TMP/c147/jefe147.args" && ! grep -q -- "--strict-mcp-config" "$TMP/c147/jefe147.args"; check "claude recibe el MCP de galgo en línea y conserva sus MCP (sin --strict-mcp-config)" $?
grep -q '"--orquestador"' "$TMP/c147/jefe147.args"; check "el MCP de galgo se sirve en modo orquestador (A4)" $?
grep -q "Coordinas" "$TMP/c147/jefe147.args"; check "claude recibe las instrucciones de su rol" $?
grep -q "mcp_servers.galgo.command=" "$TMP/c147/cx147.args" && grep -q "developer_instructions=" "$TMP/c147/cx147.args"; check "codex recibe overrides -c para el MCP y las instrucciones" $?
for i in $(seq 1 50); do python3 -c 'import json,subprocess,sys
ps=json.loads(subprocess.run(["galgo","--json","ls"],capture_output=True,text=True).stdout)
sys.exit(0 if all(p.get("hooked") for p in ps if p["name"] in ("jefe147","w147")) else 1)' && break; sleep 0.2; done
galgo send jefe147 DELEGAR >/dev/null
ok=0; for i in $(seq 1 60); do galgo read jefe147 2>/dev/null | grep -q "w147 terminó" && { ok=1; break; }; sleep 0.25; done
[ $ok = 1 ]; check "el manager delega, el worker recibe la tarea, responde y el resultado vuelve al manager" $?
galgo tasks --pane jefe147 | grep -q "lista"; check "la tarea queda lista en el registro" $?
galgo read w147 | grep -q "encargo⟧"; check "el texto llegó al worker pegado en su terminal" $?
grep -q "SessionStart" "$TMP/c147/jefe147.args" && grep -q "hook claude" "$TMP/c147/jefe147.args"; check "claude arranca con el hook SessionStart por --settings" $?
ok=0; for i in $(seq 1 40); do [ "$(galgo read jefe147 2>/dev/null | grep -c 'w147 terminó')" -ge 1 ] && { ok=1; break; }; sleep 0.25; done
[ $ok = 1 ]; check "el resultado entra en la terminal del manager (por la compuerta, no solo en la bandeja)" $?
sleep 1; [ "$(galgo read jefe147 | grep -c 'w147 terminó')" = 1 ]; check "el resultado entra en la terminal del manager una sola vez" $?
export PATH="$ANTES_PATH"; unset TMP_ARGS_DIR TMP_FAKE_DIR DESTINO
echo "149. ratón hacia el programa: el modo que activa un programa real llega al snapshot y los bytes le llegan"
export GALGO_SOCKET="$TMP/c149/g.sock"; mkdir -p "$TMP/c149" && chmod 700 "$TMP/c149"
galgo spawn raton149 -- bash --norc >/dev/null
galgo send raton149 "printf '\\033[?1002h\\033[?1006h'; IFS= read -r -n 10 x; printf '%s' \"\$x\" > $TMP/c149/bytes; printf '\\033[?1002l\\033[?1006l'; read -r -n 1 _" >/dev/null
# Pide el snapshot crudo al socket (como hace la GUI) y busca el modo en el JSON compacto.
snap149() { python3 -c 'import json,os,socket
s = socket.socket(socket.AF_UNIX); s.connect(os.environ["GALGO_SOCKET"])
s.sendall(b"{\"op\":\"snapshot\",\"pane\":\"raton149\",\"offset\":0}\n"); buf = b""
while not buf.endswith(b"\n"):
    d = s.recv(65536)
    if not d:
        break
    buf += d
print(buf.decode())'; }
ok=0; for i in $(seq 1 50); do snap149 | grep -q '"mouse":"button_motion"' && { ok=1; break; }; sleep 0.2; done
[ $ok = 1 ]; check "el snapshot informa de 1002 (button_motion) cuando el programa lo activa" $?
snap149 | grep -q '"mouse_sgr":true'; check "y de la codificación SGR (1006)" $?
galgo send raton149 "$(printf '\033[<0;10;5M')" --no-enter >/dev/null
ok=0; for i in $(seq 1 50); do [ -s "$TMP/c149/bytes" ] && break; sleep 0.2; done
printf '\033[<0;10;5M' | cmp -s - "$TMP/c149/bytes"; check "el programa recibe la secuencia SGR intacta" $?
galgo send raton149 a --no-enter >/dev/null
ok=0; for i in $(seq 1 50); do snap149 | grep -q '"mouse":"none"' && { ok=1; break; }; sleep 0.2; done
[ $ok = 1 ]; check "al desactivarlo, el snapshot vuelve a none" $?
galgo kill raton149 --remove >/dev/null; galgo stop >/dev/null 2>&1
export GALGO_SOCKET="$TMP/galgo.sock"

echo "150. OSC 52: un programa copia al portapapeles; la lectura (?) se ignora y cada copia sale una sola vez"
export GALGO_SOCKET="$TMP/c150/g.sock"; mkdir -p "$TMP/c150" && chmod 700 "$TMP/c150"
galgo spawn osc150 -- bash --norc >/dev/null
galgo send osc150 "printf '\\033]52;c;?\\007'; printf '\\033]52;c;%s\\007' \"\$(printf 'copiado desde el programa' | base64)\"; sleep 1; printf '\\033]52;c;%s\\033\\\\' \"\$(printf 'otro' | base64)\"; sleep 1; printf '\\033]52;c;?\\033\\\\'" >/dev/null
snap150() { python3 -c 'import json,os,socket
s = socket.socket(socket.AF_UNIX); s.connect(os.environ["GALGO_SOCKET"])
s.sendall(b"{\"op\":\"snapshot\",\"pane\":\"osc150\",\"offset\":0}\n"); buf = b""
while not buf.endswith(b"\n"):
    d = s.recv(65536)
    if not d:
        break
    buf += d
print(buf.decode())'; }
# Cada snapshot con texto nuevo lo entrega una vez: se recogen los que lleguen y se comprueba el conjunto.
: > "$TMP/c150/copias"
for i in $(seq 1 40); do snap150 | grep -o '"portapapeles":"[^"]*"' >> "$TMP/c150/copias"; sleep 0.1; [ "$(sort -u "$TMP/c150/copias" | wc -l)" -ge 2 ] && break; done
grep -qx '"portapapeles":"copiado desde el programa"' "$TMP/c150/copias"; check "el texto de OSC 52 llega en el snapshot" $?
grep -qx '"portapapeles":"otro"' "$TMP/c150/copias"; check "también con terminador ST" $?
[ "$(grep -c . "$TMP/c150/copias")" = 2 ]; check "cada texto se entrega una sola vez (y la lectura ? no entrega nada)" $?
galgo kill osc150 --remove >/dev/null; galgo stop >/dev/null 2>&1
export GALGO_SOCKET="$TMP/galgo.sock"

echo "152. reflow: al estrechar la pantalla una línea larga se parte y al ensancharla vuelve a una fila"
export GALGO_SOCKET="$TMP/c152/g.sock"; mkdir -p "$TMP/c152" && chmod 700 "$TMP/c152"
galgo spawn rs152 -- bash --norc >/dev/null
rpc152() { python3 -c 'import json,os,socket,sys
s = socket.socket(socket.AF_UNIX); s.connect(os.environ["GALGO_SOCKET"]); s.sendall((sys.argv[1] + "\n").encode()); buf = b""
while not buf.endswith(b"\n"):
    d = s.recv(65536)
    if not d:
        break
    buf += d
print(buf.decode().strip())' "$1"; }
# Cuenta las filas con una tanda de x (no el comando del prompt, que también tiene una x) y dice cuántas x tiene la
# más larga de esas filas.
x152() { rpc152 '{"op":"snapshot","pane":"rs152","offset":0}' | python3 -c '
import json,sys,re
d=json.loads(sys.stdin.read())["data"]
filas=["".join(r["t"] for r in l).rstrip() for l in d["lines"]]
xs=[len(m) for t in filas for m in re.findall(r"x{10,}", t)]
print(len(xs), max(xs) if xs else 0)'; }
rpc152 '{"op":"resize","pane":"rs152","rows":20,"cols":50}' >/dev/null
galgo send rs152 "printf 'x%.0s' \$(seq 1 120); echo; echo FIN152" >/dev/null
ok=0; for i in $(seq 1 50); do galgo read rs152 2>/dev/null | grep -q "^FIN152" && { ok=1; break; }; sleep 0.2; done
[ $ok = 1 ]; check "la salida de prueba llegó" $?
read -r filas_estrecho maxima_estrecho <<< "$(x152)"
[ "$filas_estrecho" -ge 3 ] && [ "$maxima_estrecho" -le 50 ]; check "a 50 columnas la línea de 120 x se parte en al menos 3 filas" $?
rpc152 '{"op":"resize","pane":"rs152","rows":20,"cols":160}' >/dev/null
sleep 0.5
read -r filas_ancho maxima_ancho <<< "$(x152)"
[ "$filas_ancho" = 1 ] && [ "$maxima_ancho" = 120 ]; check "al ensancharla vuelve a una sola fila de 120 x" $?
galgo kill rs152 --remove >/dev/null 2>&1; galgo stop >/dev/null 2>&1
export GALGO_SOCKET="$TMP/galgo.sock"

echo "153. modo orquestador sin hooks en el arranque: prompt con sugerencia atenuada recibe la tarea, texto a medias no; galgo send separa el Enter en un agente; claude se muestra como claude"
export GALGO_SOCKET="$TMP/c153/g.sock"; mkdir -p "$TMP/c153" "$TMP/fake153" && chmod 700 "$TMP/c153"
# Claude falso: avisa de su arranque (como el hook de --settings), pinta el prompt con una sugerencia atenuada (modo
# tenue) o con texto normal tras el cursor (modo normal), y cierra las tareas que le llegan.
cat > "$TMP/fake153/agente-tenue.sh" <<'FAKE_EOF'
#!/bin/sh
emite() { echo "{\"hook_event_name\":\"$1\",\"source\":\"startup\"}" | galgo hook claude >/dev/null 2>&1; }
emite SessionStart
if [ "$1" = tenue ]; then tras='\033[2msugerencia del modelo\033[0m'; else tras='escribiendo a medias'; fi
while printf '\r\033[2K❯ %b\r\033[2C' "$tras"; IFS= read -r linea; do
  case "$linea" in
    *"encargo⟧"*) id=$(echo "$linea" | sed -n 's/.*⟦galgo #\([0-9][0-9]*\) .*/\1/p'); galgo task done "$id" "hecho" >/dev/null 2>&1; emite Stop ;;
  esac
done
FAKE_EOF
printf '#!/bin/sh\nexec sh "%s" "$@"\n' "$TMP/fake153/agente-tenue.sh" > "$TMP/fake153/claude"
# Grabador de bytes que se hace pasar por claude: cada lectura del pty queda en una línea (un trozo por línea).
mkdir -p "$TMP/fake153/rec"
cat > "$TMP/fake153/rec/claude" <<PY_EOF
#!/usr/bin/env python3
import os, tty
tty.setraw(0)
log = open("$TMP/c153/trozos", "a", buffering=1)
while True:
    data = os.read(0, 1024)
    if not data:
        break
    log.write(repr(data) + "\n")
PY_EOF
chmod +x "$TMP/fake153/claude" "$TMP/fake153/agente-tenue.sh" "$TMP/fake153/rec/claude"
ANTES_PATH="$PATH"; export PATH="$TMP/fake153:$PATH"
galgo spawn tenue153 -- claude tenue >/dev/null; galgo spawn normal153 -- claude normal >/dev/null
galgo spawn sh153 -- bash --norc >/dev/null; galgo spawn rec153 -- "$TMP/fake153/rec/claude" >/dev/null
check "paneles de prueba (agentes falsos y shell)" $?
for i in $(seq 1 50); do python3 -c 'import json,subprocess,sys
ps=json.loads(subprocess.run(["galgo","--json","ls"],capture_output=True,text=True).stdout)
sys.exit(0 if all(p.get("hooked") for p in ps if p["name"] in ("tenue153","normal153")) else 1)' && break; sleep 0.2; done
galgo send sh153 "galgo delegate tenue153 'crea tenue.txt' >/dev/null 2>&1; galgo delegate normal153 'crea normal.txt' >/dev/null 2>&1" >/dev/null
for i in $(seq 1 80); do galgo tasks --all 2>/dev/null | grep "sh153 → tenue153" | grep -qiv pendiente && break; sleep 0.25; done
galgo tasks --all | grep "sh153 → tenue153" | grep -qiv pendiente; check "el prompt con sugerencia atenuada recibe la tarea del arranque (sin esperar a un turno)" $?
galgo read tenue153 | grep -q "encargo⟧"; check "la tarea llega pegada a la terminal del agente libre" $?
sleep 8; galgo tasks --all | grep "sh153 → normal153" | grep -q pendiente; check "texto normal tras el cursor no es prompt libre: la tarea espera" $?
galgo read normal153 | grep -q "encargo⟧"; [ $? -ne 0 ]; check "el panel con texto a medias no recibe nada" $?
galgo send sh153 "echo UNA153" >/dev/null; sleep 1
galgo read sh153 | grep -q "^UNA153"; check "un shell sigue recibiendo texto y Enter de una vez" $?
galgo send rec153 "hola" >/dev/null; sleep 1
grep -qxF "b'hola'" "$TMP/c153/trozos" && grep -qxF "b'\\r'" "$TMP/c153/trozos"; check "galgo send a un agente manda el Enter en una escritura aparte" $?
mkdir -p "$TMP/v153/claude/versions"; printf '#include <unistd.h>\nint main(void){for(;;)sleep(30);}\n' > "$TMP/v153/s.c"
if cc -o "$TMP/v153/claude/versions/2.1.332" "$TMP/v153/s.c" 2>/dev/null; then
  galgo spawn ver153 -- "$TMP/v153/claude/versions/2.1.332" >/dev/null; sleep 0.5
  galgo --json ls | python3 -c 'import json,sys; ps=json.load(sys.stdin); sys.exit(0 if next(p for p in ps if p["name"]=="ver153").get("programa")=="claude" else 1)'; check "un agente con binario en .../claude/versions/<n> se muestra como claude" $?
else
  check "un agente con binario en .../claude/versions/<n> se muestra como claude" 77
fi
for p in tenue153 normal153 sh153 rec153 ver153; do galgo kill "$p" --remove >/dev/null 2>&1; done
export PATH="$ANTES_PATH"; unset ANTES_PATH

echo "154. pausa al tope de vueltas (5 aquí; 30 por defecto), Seguir y Parar, el manager que lee su inbox confirma, y un Enter omitido con el agente bloqueado (revisión 22)"
export GALGO_TOPE_VUELTAS=5
export GALGO_SOCKET="$TMP/c154/g.sock"; mkdir -p "$TMP/c154" "$TMP/fake154" && chmod 700 "$TMP/c154"
# Manager falso: termina cada turno con Stop y, si recibe la línea LEER, consulta su propio inbox (lo que confirma).
cat > "$TMP/fake154/claude" <<FAKE_EOF
#!/bin/sh
echo '{"hook_event_name":"Stop"}' | galgo hook claude >/dev/null 2>&1
while printf '> '; IFS= read -r linea; do
  case "\$linea" in
    LEER) galgo inbox > "$TMP/fake154/leido" 2>&1 ;;
  esac
  echo '{"hook_event_name":"Stop"}' | galgo hook claude >/dev/null 2>&1
done
FAKE_EOF
chmod +x "$TMP/fake154/claude"
# Grabador de bytes que se hace pasar por claude (para el Enter omitido).
mkdir -p "$TMP/fake154/rec" && cat > "$TMP/fake154/rec/claude" <<PY_EOF
#!/usr/bin/env python3
import os, tty
tty.setraw(0)
log = open("$TMP/fake154/trozos", "a", buffering=1)
while True:
    data = os.read(0, 1024)
    if not data:
        break
    log.write(repr(data) + "\\n")
PY_EOF
chmod +x "$TMP/fake154/rec/claude"
galgo spawn m154 --orquestador --rol manager -- "$TMP/fake154/claude" >/dev/null
galgo spawn w154 --manager m154 -- bash --norc >/dev/null
sleep 4
for i in 1 2 3 4 5; do
  galgo send w154 "galgo done --summary \"r$i\"" >/dev/null
  ok=0; for k in $(seq 1 100); do galgo read m154 | tr '\n' ' ' | grep -q "⟦galgo w154 terminó⟧ *│ r$i" && { ok=1; break; }; sleep 0.25; done
  [ $ok = 1 ] || break
done
[ $ok = 1 ]; check "cinco resultados automáticos seguidos llegan al manager" $?
galgo send w154 'galgo done --summary "r6"' >/dev/null; sleep 8
galgo read m154 | tr '\n' ' ' | grep -q "│ r6"; [ $? -ne 0 ]; check "el sexto espera en la bandeja (proyecto en pausa)" $?
galgo inbox --pane m154 | grep -q "r6"; check "el sexto sigue visible en galgo inbox" $?
galgo tasks --pane m154 2>&1 | grep -q "en pausa"; check "galgo tasks avisa de la pausa" $?
galgo vueltas | grep -q "m154 · vuelta 5/5.*EN PAUSA"; check "galgo vueltas: jefe, vuelta 5/5 y en pausa" $?
galgo send m154 "LEER" --no-enter >/dev/null; sleep 0.5
galgo send m154 "" >/dev/null; sleep 8
grep -q "r6" "$TMP/fake154/leido" 2>/dev/null; check "el manager lee su inbox por sí mismo (galgo inbox dentro del panel)" $?
galgo read m154 | tr '\n' ' ' | grep -q "│ r6"; [ $? -ne 0 ]; check "lo que el manager leyó no se vuelve a pegar (confirmado al leerlo él)" $?
galgo inbox --pane m154 | grep -q "r6"; [ $? -ne 0 ]; check "después de leerlo ya no aparece en el inbox" $?
# Otra vez al tope (la persona lo puso a cero al escribir): Seguir reanuda con un solo gesto.
for i in 7 8 9 10 11; do
  galgo send w154 "galgo done --summary \"r$i\"" >/dev/null
  ok=0; for k in $(seq 1 100); do galgo read m154 | tr '\n' ' ' | grep -q "│ r$i" && { ok=1; break; }; sleep 0.25; done
  [ $ok = 1 ] || break
done
galgo send w154 'galgo done --summary "r12"' >/dev/null; sleep 6
galgo read m154 | tr '\n' ' ' | grep -q "│ r12"; [ $? -ne 0 ] && [ $ok = 1 ]; check "tras cinco más, el proyecto vuelve a quedar en pausa" $?
WS154=$(galgo --json vueltas | python3 -c 'import json,sys; print(json.load(sys.stdin)[0]["workspace"] or "")')
galgo vueltas seguir --workspace "$WS154" >/dev/null
ok=0; for k in $(seq 1 60); do galgo read m154 | tr '\n' ' ' | grep -q "│ r12" && { ok=1; break; }; sleep 0.25; done
[ $ok = 1 ]; check "Seguir reanuda: lo que esperaba entra" $?
# Parar: cancela las tareas abiertas del proyecto sin cerrar paneles.
galgo send w154 'galgo delegate m154 "tarea154"' >/dev/null; sleep 1
galgo vueltas parar --workspace "$WS154" | grep -q "tareas canceladas: 1"; check "Parar cancela la tarea abierta" $?
galgo tasks 2>&1 | grep -q "tarea154" && galgo tasks 2>&1 | grep "tarea154" | grep -q "fallida"; check "la tarea queda fallida en el registro" $?
galgo ls | grep -q "m154" && galgo ls | grep -q "w154"; check "Parar no cierra paneles" $?
galgo spawn rec154 -- "$TMP/fake154/rec/claude" >/dev/null; sleep 1
galgo status blocked --pane rec154 >/dev/null
out=$(galgo send rec154 "hola" 2>&1); sleep 1
echo "$out" | grep -q "no se envió el Enter"; check "un agente bloqueado no recibe el Enter diferido, y galgo send lo dice" $?
for k in $(seq 1 20); do [ -s "$TMP/fake154/trozos" ] && break; sleep 0.25; done  # el grabador tarda en arrancar bajo carga
grep -qxF "b'hola'" "$TMP/fake154/trozos" && ! grep -qxF "b'\\r'" "$TMP/fake154/trozos"; check "el texto sí se escribió y el \\r no" $?
for p in m154 w154 rec154; do galgo kill "$p" --remove >/dev/null 2>&1; done
GALGO_SOCKET="$TMP/c154/g.sock" galgo stop >/dev/null 2>&1; unset GALGO_TOPE_VUELTAS
export GALGO_SOCKET="$TMP/galgo.sock"

echo "155. un panel terminado con un resultado sin confirmar no se quita en silencio: kill --remove se niega; con --descartar se quita y lo dice"
export GALGO_SOCKET="$TMP/c155/g.sock"; mkdir -p "$TMP/c155" && chmod 700 "$TMP/c155"
galgo spawn m155 -- cat >/dev/null; galgo spawn w155 --manager m155 -- bash --norc >/dev/null
galgo send w155 'galgo done --summary "lista155"' >/dev/null; sleep 1
galgo kill m155 >/dev/null; sleep 0.3
galgo --json ls | python3 -c 'import json,sys; p=next(p for p in json.load(sys.stdin) if p["name"]=="m155"); sys.exit(0 if p["status"]=="exited" and "lista155" in (p.get("resultado_pendiente") or "") else 1)'; check "el panel terminado informa su resultado pendiente" $?
galgo kill m155 --remove >/dev/null 2>&1; [ $? -ne 0 ]; check "quitarlo sin --descartar se niega (no se pierde el resultado)" $?
galgo --json kill m155 --remove --descartar | grep -q '"descartados": 1'; check "con --descartar se quita y dice cuántos resultados descartó" $?
galgo ls | grep -q m155; [ $? -ne 0 ]; check "ya no está en la lista" $?
galgo kill w155 --remove >/dev/null 2>&1
export GALGO_SOCKET="$TMP/galgo.sock"

echo "156. equipo jefe + worker (la construcción de la paleta): delegan entre sí en una carpeta sin git y en HOME; dos equipos no se mezclan; sin claude no queda nada"
export GALGO_SOCKET="$TMP/c156/g.sock"; mkdir -p "$TMP/c156/casa" "$TMP/c156/home" "$TMP/c156/fb" && chmod 700 "$TMP/c156"
cat > "$TMP/c156/fb/agente.sh" <<'FAKE_EOF'
#!/bin/sh
emite() { echo "{\"hook_event_name\":\"$1\"}" | galgo hook claude >/dev/null 2>&1; }
printf '%s\n' "$@" > "$TMP_ARGS_DIR/$GALGO_PANE_NAME.args" 2>/dev/null
emite Stop
while printf '> '; IFS= read -r linea; do
  case "$linea" in
    *DELEGAR:*)
      to=$(echo "$linea" | sed -n 's/.*DELEGAR:\([A-Za-z0-9_-]*\).*/\1/p')
      galgo delegate "$to" crea x.txt >"$TMP_ARGS_DIR/$GALGO_PANE_NAME.delegate.$to" 2>&1; emite Stop ;;
    *"encargo⟧"*)
      id=$(echo "$linea" | sed -n 's/.*⟦galgo #\([0-9][0-9]*\) .*/\1/p')
      galgo task done "$id" "hecho" >/dev/null 2>&1 ;;
  esac
  emite Stop   # cada entrada (tarea, resultado o aviso) cierra un turno, como en Claude
done
FAKE_EOF
printf '#!/bin/sh\nexec sh "%s" "$@"\n' "$TMP/c156/fb/agente.sh" > "$TMP/c156/fb/claude"; chmod +x "$TMP/c156/fb/agente.sh" "$TMP/c156/fb/claude"
ANTES_PATH="$PATH"; export PATH="$TMP/c156/fb:$PATH" TMP_ARGS_DIR="$TMP/c156"
galgo spawn jefe --orquestador --rol manager --workspace equipo --cwd "$TMP/c156/casa" -- claude >/dev/null
galgo spawn worker --orquestador --rol worker --manager jefe --workspace equipo --cwd "$TMP/c156/casa" -- claude >/dev/null
galgo spawn jefe-2 --orquestador --rol manager --workspace equipo-2 --cwd "$TMP/c156/casa" -- claude >/dev/null
galgo spawn worker-2 --orquestador --rol worker --manager jefe-2 --workspace equipo-2 --cwd "$TMP/c156/casa" -- claude >/dev/null
galgo spawn jefe-3 --orquestador --rol manager --workspace equipo-3 --cwd "$TMP/c156/home" -- claude >/dev/null
galgo spawn worker-3 --orquestador --rol worker --manager jefe-3 --workspace equipo-3 --cwd "$TMP/c156/home" -- claude >/dev/null
for i in $(seq 1 60); do python3 -c 'import json,subprocess,sys
ps=json.loads(subprocess.run(["galgo","--json","ls"],capture_output=True,text=True).stdout)
sys.exit(0 if all(p.get("hooked") for p in ps if p["name"] in ("jefe","worker","jefe-2","worker-2","jefe-3","worker-3")) else 1)' && break; sleep 0.25; done
[ ! -e "$TMP/c156/casa/.git" ] && ! git -C "$TMP/c156/casa" rev-parse >/dev/null 2>&1; check "la carpeta de prueba no es un repo git" $?
galgo send jefe "DELEGAR:worker" >/dev/null
ok=0; for i in $(seq 1 60); do galgo tasks --all | grep "jefe → worker" | grep -q "lista" && { ok=1; break; }; sleep 0.25; done
[ $ok = 1 ]; check "el jefe delega al worker en una carpeta sin git y el resultado vuelve" $?
galgo send worker "DELEGAR:jefe" >/dev/null
ok=0; for i in $(seq 1 60); do galgo tasks --all | grep "worker → jefe" | grep -q "lista" && { ok=1; break; }; sleep 0.25; done
[ $ok = 1 ]; check "el worker delega de vuelta al jefe (la relación va en los dos sentidos)" $?
galgo send jefe-2 "DELEGAR:worker-2" >/dev/null
ok=0; for i in $(seq 1 60); do galgo tasks --all | grep "jefe-2 → worker-2" | grep -q "lista" && { ok=1; break; }; sleep 0.25; done
[ $ok = 1 ]; check "el segundo equipo, en la misma carpeta, delega dentro de sí" $?
galgo send jefe "DELEGAR:worker-2" >/dev/null; sleep 1.5
grep -q "otro proyecto" "$TMP/c156/jefe.delegate.worker-2" 2>/dev/null; check "un equipo no delega en el otro (otro proyecto)" $?
galgo send jefe-3 "DELEGAR:worker-3" >/dev/null
ok=0; for i in $(seq 1 60); do galgo tasks --all | grep "jefe-3 → worker-3" | grep -q "lista" && { ok=1; break; }; sleep 0.25; done
[ $ok = 1 ]; check "el equipo en HOME (sin git) también delega" $?
galgo --json ls | python3 -c 'import json,sys; ps={p["name"]:p for p in json.load(sys.stdin)}; sys.exit(0 if ps["worker-2"].get("workspace")=="equipo-2" and ps["jefe"].get("workspace")=="equipo" else 1)'; check "cada equipo conserva su workspace" $?
galgo spawn sinclaude --orquestador --rol manager --cwd "$TMP/c156/casa" -- /nonexistent/dir/claude >/dev/null 2>&1; [ $? -ne 0 ]; check "sin claude, el lanzamiento falla" $?
galgo ls | grep -q sinclaude; [ $? -ne 0 ]; check "y no queda ningún panel a medias" $?
for p in jefe worker jefe-2 worker-2 jefe-3 worker-3; do galgo kill "$p" --remove >/dev/null 2>&1; done
export PATH="$ANTES_PATH"; unset TMP_ARGS_DIR
export GALGO_SOCKET="$TMP/galgo.sock"

echo "157. el manager orquestado que consulta sus tareas confirma el resultado que ya vio; una lectura humana no confirma (revisión 23, A2)"
export GALGO_SOCKET="$TMP/c157/g.sock"; mkdir -p "$TMP/c157/fb" && chmod 700 "$TMP/c157"
cat > "$TMP/c157/fb/agente.sh" <<'FAKE_EOF'
#!/bin/sh
emite() { echo "{\"hook_event_name\":\"$1\"}" | galgo hook claude >/dev/null 2>&1; }
emite Stop
while printf '> '; IFS= read -r linea; do
  case "$linea" in
    *DELEGAR:worker157*) galgo delegate worker157 "crea x.txt" >/dev/null 2>&1 ;;
    *TAREAS*) galgo tasks > "$TMP_ARGS_DIR/tareas" 2>&1 ;;
  esac
  emite Stop
done
FAKE_EOF
printf '#!/bin/sh\nexec sh "%s" "$@"\n' "$TMP/c157/fb/agente.sh" > "$TMP/c157/fb/claude"; chmod +x "$TMP/c157/fb/agente.sh" "$TMP/c157/fb/claude"
ANTES_PATH="$PATH"; export PATH="$TMP/c157/fb:$PATH" TMP_ARGS_DIR="$TMP/c157"
galgo spawn jefe157 --orquestador --rol manager -- claude >/dev/null
galgo spawn worker157 --manager jefe157 -- bash --norc >/dev/null
sleep 4
galgo send jefe157 "DELEGAR:worker157" >/dev/null; sleep 2
galgo tasks --all | grep -q "jefe157 → worker157"; check "el manager delega al worker" $?
galgo send jefe157 "TAREAS" --no-enter >/dev/null
galgo send worker157 'galgo task done 1 "hecho157"' >/dev/null; sleep 1
galgo tasks --pane jefe157 >/dev/null 2>&1; galgo inbox --pane jefe157 | grep -q "hecho157"; check "una lectura de una persona no confirma el resultado" $?
for i in 1 2 3; do galgo send jefe157 "x" --no-enter >/dev/null; sleep 1; done
galgo send jefe157 "" >/dev/null; sleep 5
grep -q "hecho157" "$TMP/c157/tareas" 2>/dev/null; check "el manager consulta sus tareas y ve el resultado" $?
galgo inbox --pane jefe157 | grep -q "hecho157"; [ $? -ne 0 ]; check "lo que consultó él mismo queda confirmado" $?
galgo read jefe157 | grep -q "hecho157 (viene"; [ $? -ne 0 ]; check "y no se le vuelve a pegar" $?
for p in jefe157 worker157; do galgo kill "$p" --remove >/dev/null 2>&1; done
export PATH="$ANTES_PATH"; unset TMP_ARGS_DIR
export GALGO_SOCKET="$TMP/galgo.sock"

echo "158. manager orquestado con worker: el turno del worker que cierra su tarea no manda una segunda nota; el jefe recibe una sola entrega (revisión 23, A3)"
export GALGO_SOCKET="$TMP/c158/g.sock"; mkdir -p "$TMP/c158/jefe" "$TMP/c158/worker" && chmod 700 "$TMP/c158"
cat > "$TMP/c158/jefe/agente.sh" <<'FAKE_EOF'
#!/bin/sh
emite() { echo "{\"hook_event_name\":\"$1\"}" | galgo hook claude >/dev/null 2>&1; }
emite Stop
while printf '> '; IFS= read -r linea; do
  printf '%s\n' "$linea" >> "$TMP_ARGS_DIR/jefe.recibido"
  case "$linea" in *DELEGAR:worker158*) galgo delegate worker158 "crea x.txt" >/dev/null 2>&1 ;; esac
  emite Stop
done
FAKE_EOF
cat > "$TMP/c158/worker/agente.sh" <<'FAKE_EOF'
#!/bin/sh
emite() { echo "{\"hook_event_name\":\"$1\"}" | galgo hook claude >/dev/null 2>&1; }
echo '{"hook_event_name":"SessionStart","source":"startup"}' | galgo hook claude >/dev/null 2>&1   # arranque: libre, sin turno
while printf '> '; IFS= read -r linea; do
  case "$linea" in
    *"encargo⟧"*) id=$(echo "$linea" | sed -n 's/.*⟦galgo #\([0-9][0-9]*\) .*/\1/p'); galgo task done "$id" "hecho158" >/dev/null 2>&1 ;;
  esac
  emite Stop   # cada entrada cierra un turno, como en Claude; el texto final del turno es el del Stop
done
FAKE_EOF
for d in jefe worker; do printf '#!/bin/sh\nexec sh "%s" "$@"\n' "$TMP/c158/$d/agente.sh" > "$TMP/c158/$d/claude"; chmod +x "$TMP/c158/$d/agente.sh" "$TMP/c158/$d/claude"; done
export TMP_ARGS_DIR="$TMP/c158"
galgo spawn jefe158 --orquestador --rol manager -- "$TMP/c158/jefe/claude" >/dev/null
galgo spawn worker158 --orquestador --rol worker --manager jefe158 -- "$TMP/c158/worker/claude" >/dev/null
sleep 4
galgo send jefe158 "DELEGAR:worker158" >/dev/null
ok=0; for i in $(seq 1 60); do galgo tasks --all | grep "jefe158 → worker158" | grep -q "lista" && { ok=1; break; }; sleep 0.25; done
[ $ok = 1 ]; check "la tarea se entrega al worker y queda cerrada" $?
sleep 8
[ "$(grep -c 'worker158 terminó' "$TMP/c158/jefe.recibido" 2>/dev/null)" = 1 ]; check "el jefe recibe una sola entrega del worker" $?
! grep -q "terminó su turno" "$TMP/c158/jefe.recibido" 2>/dev/null; check "ni la nota del texto final del turno" $?
for p in jefe158 worker158; do galgo kill "$p" --remove >/dev/null 2>&1; done
export GALGO_SOCKET="$TMP/galgo.sock"

echo "159. mover un panel a otro proyecto: cambia su workspace; un nombre vacío se rechaza"
export GALGO_SOCKET="$TMP/c159/g.sock"; mkdir -p "$TMP/c159" && chmod 700 "$TMP/c159"
# en_proyecto PROYECTO PANEL: el panel aparece bajo el encabezado de ese proyecto en `galgo ls`.
en_proyecto() { galgo ls | awk -v p="$1" -v n="$2" 'index($0,"── ")==1 { en = index($0, "── " p " ") == 1; next } en && $2 == n { f = 1 } END { exit !f }'; }
galgo spawn uno159 --workspace plata159 -- bash --norc >/dev/null
galgo spawn dos159 --workspace plata159 -- bash --norc >/dev/null
galgo mover uno159 optica159 >/dev/null; check "mover un panel a otro proyecto" $?
en_proyecto optica159 uno159; check "el panel aparece en su proyecto nuevo" $?
! en_proyecto plata159 uno159; check "el proyecto de origen ya no lo tiene" $?
en_proyecto plata159 dos159; check "el otro panel del origen se queda donde estaba" $?
! galgo mover dos159 "   " >/dev/null 2>&1; check "un proyecto vacío se rechaza" $?
en_proyecto plata159 dos159; check "y el panel sigue en su proyecto" $?
galgo kill uno159 --remove >/dev/null 2>&1; galgo kill dos159 --remove >/dev/null 2>&1
galgo stop >/dev/null 2>&1
export GALGO_SOCKET="$TMP/galgo.sock"

echo "160. programas instalados: se miran en el PATH del daemon (un pi falso en su PATH cuenta; claude sin instalar, no)"
export GALGO_SOCKET="$TMP/c160/g.sock"; mkdir -p "$TMP/c160/bin" && chmod 700 "$TMP/c160"
printf '#!/bin/sh\nexit 0\n' > "$TMP/c160/bin/pi"; chmod +x "$TMP/c160/bin/pi"
GALGO_BIN=$(command -v galgo)
PATH="$TMP/c160/bin:/usr/bin:/bin" "$GALGO_BIN" programas > "$TMP/c160/out" 2>&1
grep -q "^pi: instalado" "$TMP/c160/out"; check "pi aparece instalado en el PATH del daemon" $?
grep -q "^claude: no instalado" "$TMP/c160/out" || grep -q "^claude: instalado" "$TMP/c160/out"; check "claude aparece con su estado" $?
galgo stop >/dev/null 2>&1
export GALGO_SOCKET="$TMP/galgo.sock"

echo "161. zsh con prompt de dos líneas y segmento a la derecha: una ráfaga de redimensionados deja un solo prompt"
if command -v zsh >/dev/null 2>&1; then
  export GALGO_SOCKET="$TMP/c161/g.sock"; mkdir -p "$TMP/c161/z" && chmod 700 "$TMP/c161"
  # Mismo mecanismo que powerlevel10k: la primera línea ocupa todo el ancho (el segmento de la derecha va al final), se
  # recalcula y se redibuja al cambiar el ancho. Con el reflow de la pantalla visible, esto dejaba el prompt partido.
  cat > "$TMP/c161/z/.zshrc" <<'ZSHRC_EOF'
_p10kish() {
  local dcha='reloj'
  local relleno=$(( COLUMNS - 20 - ${#dcha} ))
  (( relleno < 1 )) && relleno=1
  PROMPT="%F{cyan}carpeta%f  %F{green}rama%f${(l:$relleno:: :)}%F{yellow}${dcha}%f"$'\n%# '
}
precmd() { _p10kish }
TRAPWINCH() { _p10kish; zle && zle reset-prompt && zle -R }
ZSHRC_EOF
  galgo spawn zp161 --cwd "$TMP/c161" -- env ZDOTDIR="$TMP/c161/z" zsh -i >/dev/null 2>&1
  sleep 2
  python3 - "$GALGO_SOCKET" zp161 <<'PY_EOF'
import json, socket, sys, time
sock, pane = sys.argv[1], sys.argv[2]
for cols in [150, 140, 130, 120, 110, 100, 96, 110, 130, 150]:
    c = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); c.connect(sock)
    c.sendall((json.dumps({"op": "resize", "pane": pane, "rows": 40, "cols": cols}) + "\n").encode())
    c.recv(65536); c.close()
    time.sleep(0.03)
PY_EOF
  sleep 2
  galgo read zp161 > "$TMP/c161/pantalla" 2>&1
  # Se cuentan ocurrencias, no líneas: el fallo dejaba «carpeta» dos veces en la misma línea.
  [ "$(grep -o 'carpeta' "$TMP/c161/pantalla" | wc -l | tr -d ' ')" = 1 ]; check "un solo prompt tras la ráfaga" $?
  [ "$(grep -o 'reloj' "$TMP/c161/pantalla" | wc -l | tr -d ' ')" = 1 ]; check "el segmento de la derecha aparece una vez" $?
  galgo kill zp161 --remove >/dev/null 2>&1
  galgo stop >/dev/null 2>&1
  export GALGO_SOCKET="$TMP/galgo.sock"
else
  check "zsh con prompt de dos líneas" 77
fi

# Ningún daemon de esta corrida puede quedar vivo: se comprueba (y se para) lo que quede bajo $TMP.
echo "148. cerrar una pestaña quita el panel; kill a secas lo deja como exited"
export GALGO_SOCKET="$TMP/c148/g.sock"; mkdir -p "$TMP/c148" && chmod 700 "$TMP/c148"
galgo spawn queda148 -- bash --norc >/dev/null; galgo spawn fuera148 -- bash --norc >/dev/null
galgo kill queda148 >/dev/null; sleep 0.3
galgo ls | grep queda148 | grep -q exited; check "kill a secas deja el panel como exited" $?
galgo kill queda148 --remove >/dev/null; check "cerrar un panel ya terminado" $?
galgo kill fuera148 --remove >/dev/null; check "cerrar un panel vivo" $?
sleep 0.3; ! galgo ls | grep -qE "queda148|fuera148"; check "ninguno de los dos queda en la lista" $?
galgo stop >/dev/null 2>&1
export GALGO_SOCKET="$TMP/galgo.sock"

echo "162. crear agentes: solo Claude crea, en su proyecto; los rechazos se dicen antes de lanzar nada; no hay galgo_proponer"
galgo ls >/dev/null 2>&1
mkdir -p "$TMP/c162/bin"; printf '#!/bin/sh\nwhile IFS= read -r l; do eval "$l"; done\n' > "$TMP/c162/bin/claude"; chmod +x "$TMP/c162/bin/claude"
galgo spawn shell162 --workspace prop162 -- bash --norc >/dev/null
galgo spawn claude162 --workspace prop162 -- "$TMP/c162/bin/claude" >/dev/null
sleep 2
CREA='{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"galgo_crear_agentes","arguments":{"agentes":[{"nombre":"rev162","papel":"revisa"}]}}}'
AJENO='{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"galgo_crear_agentes","arguments":{"proyecto":"otro162","agentes":[{"nombre":"rev162","papel":"revisa"}]}}}'
MALO='{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"galgo_crear_agentes","arguments":{"agentes":[{"nombre":"../x","papel":"revisa"}]}}}'
LISTA='{"jsonrpc":"2.0","id":5,"method":"tools/list","params":{}}'
INI='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}'
galgo send shell162 "printf '%s\n' '$INI' '$CREA' | GALGO_PANE=shell162 \"$ROOT/target/debug/galgo-mcp\" > $TMP/c162/shell.out" >/dev/null
galgo send claude162 "printf '%s\n' '$INI' '$AJENO' '$MALO' '$LISTA' | GALGO_PANE=claude162 \"$ROOT/target/debug/galgo-mcp\" > $TMP/c162/claude.out" >/dev/null
sleep 4
grep -q "solo Claude" "$TMP/c162/shell.out"; check "un shell no crea agentes: el daemon lo dice" $?
grep -q "proyecto" "$TMP/c162/claude.out" && grep -q "otro162" "$TMP/c162/claude.out"; check "Claude no crea en otro proyecto" $?
grep -q "nombre" "$TMP/c162/claude.out"; check "un nombre inválido se rechaza" $?
grep -q '"galgo_crear_agentes"' "$TMP/c162/claude.out" && ! grep -q '"galgo_proponer"' "$TMP/c162/claude.out"; check "tools/list tiene galgo_crear_agentes y no galgo_proponer" $?
! galgo ls | grep -q "rev162"; check "ningún agente se creó con los rechazos" $?
galgo kill shell162 --remove >/dev/null 2>&1; galgo kill claude162 --remove >/dev/null 2>&1

echo "163. retomar: la sesión de Claude sobrevive a reiniciar el daemon; el panel queda retomable y nada se lanza solo"
mkdir -p "$TMP/c163/bin"; printf '#!/bin/sh\nwhile IFS= read -r l; do eval "$l"; done\n' > "$TMP/c163/bin/claude"; chmod +x "$TMP/c163/bin/claude"
galgo spawn ret163 --orquestador --workspace ret163 -- "$TMP/c163/bin/claude" >/dev/null
sleep 2
echo '{"hook_event_name":"SessionStart","source":"startup","session_id":"0f8c3a1e-2b4d-4c5e-9a7f-1234567890ab"}' | hook ret163
sleep 1
galgo stop >/dev/null 2>&1; sleep 1
galgo ls --json | grep -q '"retomable": *true'; check "tras reiniciar, el panel con sesión de Claude queda retomable" $?
galgo ls --json | grep -q '"retomable": *true' && galgo ls --json | grep -q '"ret163"'; check "el panel retomable es el de la sesión" $?

# El comprobador se niega si el directorio contiene HOME, así que se le da el real.
echo "163b. reinicio: los Claude que crea un agente vuelven retomables aunque no hayan avisado de su sesión (caso «matrimonio»)"
# Su propio daemon, con el Claude falso primero en el PATH: los agentes creados ejecutan `claude` con el PATH del daemon.
export GALGO_SOCKET="$TMP/c163/b.sock"
PATH="$TMP/c163/bin:$PATH" galgo spawn jefe163b --orquestador --workspace boda163b -- "$TMP/c163/bin/claude" >/dev/null
sleep 1
CREA163='{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"galgo_crear_agentes","arguments":{"agentes":[{"nombre":"plan163b","papel":"planifica"},{"nombre":"prog163b","papel":"programa"}]}}}'
INI163='{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}'
en_panel jefe163b "printf '%s\\n' '$INI163' '$CREA163' | GALGO_PANE=jefe163b PATH=\"$TMP/c163/bin:\$PATH\" \"$ROOT/target/debug/galgo-mcp\"" >/dev/null
sleep 2
galgo ls | grep -q plan163b && galgo ls | grep -q prog163b; check "el jefe creó sus dos agentes" $?
galgo stop >/dev/null 2>&1; sleep 1
galgo ls --json | python3 -c 'import json,sys; r={p["name"] for p in json.load(sys.stdin) if p.get("retomable")}; sys.exit(0 if {"plan163b","prog163b"} <= r else 1)'; check "tras galgo stop, planner y programmer siguen ahí, retomables" $?
galgo stop >/dev/null 2>&1
export GALGO_SOCKET="$TMP/galgo.sock"

echo "164. PI: recoge su tarea por petición; el turno cierra la tarea y una segunda petición no devuelve nada"
galgo spawn jefe164 -- bash --norc >/dev/null
mkdir -p "$TMP/bin164"
printf '%s\n' '#!/bin/sh' 'while IFS= read -r l; do eval "$l"; done' > "$TMP/bin164/pi"; chmod +x "$TMP/bin164/pi"
galgo spawn pi164 -- "$TMP/bin164/pi" >/dev/null
sleep 1
salida_hook=$(hook_en pi164 pi <<<'{"type":"session_start","idle":true}' 2>&1)
galgo ls --json | tr -d '\n' | grep -o '"name": *"pi164"[^}]*' | grep -q '"hooked": *true'; check "el hook de PI marca el panel como agente" $?
[ -n "$salida_hook" ] && echo "  (salida del hook: $salida_hook)"
en_panel jefe164 "galgo delegate pi164 'revisa el README' >/dev/null 2>&1" >/dev/null
for i in $(seq 1 40); do galgo tasks --all 2>/dev/null | grep "pi164" | grep -q "pendiente" && break; sleep 0.2; done
galgo tasks --all | grep "pi164" | grep -q "pendiente"; check "la tarea a PI queda pendiente hasta que PI la pida" $?
pedido=$(en_panel pi164 "printf '%s' '{\"type\":\"pull\"}' | galgo hook pi; echo rc=\$?")
echo "$pedido" | grep -q "revisa el README"; check "PI recoge su tarea por petición" $?
[ -z "$pedido" ] || echo "  (petición: $pedido)"
echo "  (ls pi164: $(galgo ls --json | tr -d '\n' | grep -o '"name": *"pi164"[^}]*' | grep -o '"status": *"[a-z]*"\|"hooked": *[a-z]*' | tr '\n' ' '))"
hook_en pi164 pi <<<'{"type":"agent_settled","outcome":"completed","summary":"README revisado: sin errores"}' >/dev/null
galgo tasks --all | grep "pi164" | grep -q "lista"; check "el turno de PI cierra su tarea con su resumen" $?
vacio=$(en_panel pi164 "printf '%s' '{\"type\":\"pull\"}' | galgo hook pi")
[ -z "$vacio" ]; check "tras cerrar, PI no vuelve a recibir la misma tarea" $?

echo "165. atascos: sin avance (sin hooks y pantalla quieta) el jefe se entera; imprimir no es atasco; esperar un permiso avisa «necesita una decisión»; una pregunta a un ocupado entra tras su herramienta (PostToolUse)"
export GALGO_ATASCO_SECS=4 GALGO_ATASCO_REPETIR_SECS=8
export GALGO_SOCKET="$TMP/c165/g.sock"; mkdir -p "$TMP/c165" && chmod 700 "$TMP/c165"
# Un agente falso por comportamiento: al recibir su encargo, se queda quieto, imprime, pide permiso o trabaja con herramientas.
cat > "$TMP/c165/agente.sh" <<'FAKE_EOF'
#!/bin/sh
emite() { echo "{\"hook_event_name\":\"$1\"}" | galgo hook claude >/dev/null 2>&1; }
emite Stop
while printf '> '; IFS= read -r linea; do
  case "$linea" in
    *"encargo⟧"*)
      emite UserPromptSubmit
      case "$MODO" in
        quieto) echo "buscando la herramienta galgo_magia"; sleep 600 ;;
        imprime) i=0; while :; do i=$((i+1)); echo "test modulo_$i ... ok"; sleep 0.5; done ;;
        permiso) echo '{"hook_event_name":"Notification","notification_type":"permission_prompt","message":"Claude needs your permission to use Bash"}' | galgo hook claude >/dev/null 2>&1; sleep 600 ;;
        herramientas) while :; do echo '{"hook_event_name":"PostToolUse"}' | galgo hook claude >> "$SALIDA" 2>/dev/null; sleep 1; done ;;
      esac ;;
  esac
done
FAKE_EOF
chmod +x "$TMP/c165/agente.sh"
galgo spawn jefe165 --workspace e165 -- bash --norc >/dev/null
# Cada falso se llama «claude» (así el daemon lo reconoce como agente en primer plano) y lleva su modo dentro.
for m in quieto imprime permiso herramientas; do
  mkdir -p "$TMP/c165/$m"
  printf '#!/bin/sh\nMODO=%s SALIDA="%s" exec sh "%s"\n' "$m" "$TMP/c165/salida-$m" "$TMP/c165/agente.sh" > "$TMP/c165/$m/claude"
  chmod +x "$TMP/c165/$m/claude"
  galgo spawn "$m"165 --workspace e165 --manager jefe165 -- "$TMP/c165/$m/claude" >/dev/null
done
for i in $(seq 1 60); do python3 -c 'import json,subprocess,sys
ps=json.loads(subprocess.run(["galgo","--json","ls"],capture_output=True,text=True).stdout)
sys.exit(0 if all(p.get("hooked") for p in ps if p["name"].endswith("165") and p["name"]!="jefe165") else 1)' && break; sleep 0.25; done
for m in quieto imprime permiso herramientas; do
  galgo send jefe165 "galgo delegate ${m}165 'haz lo tuyo'" >/dev/null; sleep 0.3
done
t0=$(date +%s)
ok=0; for i in $(seq 1 120); do galgo inbox --pane jefe165 2>/dev/null | grep -q "quieto165 sin avance hace 1 min: buscando la herramienta galgo_magia" && { ok=1; break; }; sleep 0.25; done
t1=$(date +%s)
[ $ok = 1 ]; check "el que no avanza: el jefe recibe «#id quieto165 sin avance hace N min: <última línea>» ($((t1 - t0)) s con tope de 4 s)" $?
n1=$(galgo inbox --pane jefe165 | grep -c "quieto165 sin avance")
[ "$n1" = 1 ]; check "un solo aviso por tarea al principio" $?
ok=0; for i in $(seq 1 80); do [ "$(galgo inbox --pane jefe165 | grep -c 'quieto165 sin avance')" -ge 2 ] && { ok=1; break; }; sleep 0.25; done
t2=$(date +%s)
[ $ok = 1 ] && [ $((t2 - t1)) -ge 6 ]; check "se repite pasado el intervalo, no antes ($((t2 - t1)) s, intervalo 8 s)" $?
galgo inbox --pane jefe165 | grep -q "imprime165 sin avance"; [ $? -ne 0 ]; check "el que imprime (un test largo) no está atascado" $?
galgo inbox --pane jefe165 | grep -q "permiso165 sin avance"; [ $? -ne 0 ]; check "el que espera un permiso no está «atascado»" $?
galgo inbox --pane jefe165 | grep "permiso165" | grep -q "necesita tu permiso"; check "… sino que avisa que necesita una decisión" $?
galgo inbox --pane jefe165 | grep -q "herramientas165 sin avance"; [ $? -ne 0 ]; check "el que usa herramientas (hooks) no está atascado" $?
galgo send jefe165 "galgo ask herramientas165 '¿qué puerto usas?' > $TMP/c165/ask.out 2>&1" >/dev/null
ok=0; for i in $(seq 1 40); do grep -q "additionalContext" "$TMP/c165/salida-herramientas" 2>/dev/null && { ok=1; break; }; sleep 0.25; done
[ $ok = 1 ] && grep -q "pregunta⟧" "$TMP/c165/salida-herramientas" && grep -q "¿qué puerto usas?" "$TMP/c165/salida-herramientas"; check "la pregunta a un agente ocupado le entra tras su herramienta (PostToolUse, additionalContext)" $?
grep -q "ocupado: le llega en su turno" "$TMP/c165/ask.out"; check "quien pregunta sabe que le llega en su turno" $?
galgo send jefe165 "galgo ask imprime165 '¿y tú?' > $TMP/c165/ask2.out 2>&1" >/dev/null; sleep 1
grep -q "imprime165 ocupado, entra al terminar su turno" "$TMP/c165/ask2.out"; check "a un ocupado que no recoge en su turno: «ocupado, entra al terminar su turno»" $?
for p in jefe165 quieto165 imprime165 permiso165 herramientas165; do galgo kill "$p" --remove --descartar >/dev/null 2>&1; done
GALGO_SOCKET="$TMP/c165/g.sock" galgo stop >/dev/null 2>&1; unset GALGO_ATASCO_SECS GALGO_ATASCO_REPETIR_SECS
export GALGO_SOCKET="$TMP/galgo.sock"

echo "166. reanudar: claude, codex, pi y opencode vuelven con SU sesión tras galgo stop y tras un kill -9 del daemon; lanzados por galgo o a mano; sin sesión, nada se abre en silencio"
# Agentes falsos con el formato de sesión de cada uno (en el HOME de la prueba): registran cada arranque y su id.
[ -f "$HOME/.zshrc" ] || echo "PROMPT='%# '" > "$HOME/.zshrc" # zsh sin configuración: sin asistente de primera vez y con un prompt que galgo reconoce como libre
C166="$TMP/c166"; mkdir -p "$C166/bin" "$C166/log" "$C166/trabajo"; chmod 700 "$C166"
W166=$(cd "$C166/trabajo" && pwd -P)
cat > "$C166/agente" <<'FAKE_EOF'
#!/bin/sh
a=$(basename "$0"); n="${GALGO_PANE_NAME:-x}"; LOG="$(dirname "$0")/../log"
uuid() { uuidgen | tr 'A-Z' 'a-z'; }
cwd=$(pwd -P); id=""; prev=""
for x in "$@"; do case "$a:$prev" in claude:--resume|claude:--session-id|pi:--session-id|opencode:--session) id=$x ;; esac; prev=$x; done
case "$a" in
  claude)
    [ -n "$id" ] || id=$(uuid)
    d="$HOME/.claude/projects/$(printf '%s' "$cwd" | sed 's/[^A-Za-z0-9]/-/g')"; mkdir -p "$d" "$HOME/.claude/sessions"
    echo '{"type":"user","message":{"role":"user","content":"hola"}}' >> "$d/$id.jsonl"
    printf '{"pid":%s,"sessionId":"%s","cwd":"%s"}' $$ "$id" "$cwd" > "$HOME/.claude/sessions/$$.json" ;;
  codex)
    [ "$1" = resume ] && id=$2
    [ -n "$id" ] || id=$(uuid)
    f=$(ls "$HOME"/.codex/sessions/*/*/*/rollout-*-"$id".jsonl 2>/dev/null | head -1)
    if [ -z "$f" ]; then
      dd="$HOME/.codex/sessions/$(date +%Y/%m/%d)"; mkdir -p "$dd"; f="$dd/rollout-$(date +%Y-%m-%dT%H-%M-%S)-$id.jsonl"
      printf '{"type":"session_meta","payload":{"id":"%s","cwd":"%s"}}\n' "$id" "$cwd" > "$f"
    fi
    echo '{"type":"response_item"}' >> "$f" ;;
  pi)
    [ -n "$id" ] || id=$(uuid)
    d="$HOME/.pi/agent/sessions/--$(printf '%s' "$cwd" | sed 's#^/##; s#/#-#g')--"; mkdir -p "$d"
    f=$(ls "$d"/*_"$id".jsonl 2>/dev/null | head -1); [ -n "$f" ] || f="$d/$(date -u +%Y-%m-%dT%H-%M-%S-000Z)_$id.jsonl"
    echo '{"type":"message"}' >> "$f" ;;
  opencode)
    # Como el real: no acepta un id inventado; sin --session crea el suyo.
    [ -n "$id" ] || id="ses_$(uuid | tr -d - | cut -c1-26)"
    db="$HOME/.local/share/opencode/opencode.db"; mkdir -p "$(dirname "$db")"
    ms=$(perl -MTime::HiRes=time -e 'printf "%d", time*1000') # como el real, en milisegundos
    sqlite3 -cmd ".timeout 5000" "$db" "create table if not exists session(id text primary key, directory text, title text, parent_id text, time_updated integer, time_created integer); create table if not exists session_v2(id text primary key, directory text, title text, parent_id text, time_updated integer, time_created integer); insert into session values('$id','$cwd','prueba',null,$ms,$ms) on conflict(id) do update set time_updated=excluded.time_updated;" ;;
esac
echo "$a $id | $*" >> "$LOG/$n.log"
while IFS= read -r l; do :; done
FAKE_EOF
chmod +x "$C166/agente"
for a in claude codex pi opencode; do ln -sf "$C166/agente" "$C166/bin/$a"; done
export GALGO_SOCKET="$C166/g.sock"
# Daemon propio con los falsos primero en el PATH (nunca los agentes reales; las órdenes de retomar llevan la ruta
# completa del falso). Su zsh es el del HOME de la prueba, sin configuración de la persona.
d166() { SHELL=/bin/zsh PATH="$C166/bin:$PATH" galgo "$@"; }
id166() { sed -n 's/^[a-z]* \([^ ]*\) |.*/\1/p' "$C166/log/$1.log" | sed -n "${2}p"; }
arranques166() { [ -f "$C166/log/$1.log" ] && wc -l < "$C166/log/$1.log" | tr -d ' ' || echo 0; }
for a in claude codex pi opencode; do d166 spawn "g$a" --cwd "$W166" -- "$C166/bin/$a" >/dev/null; done
d166 spawn manopi --cwd "$W166" -- /bin/sh >/dev/null
d166 spawn manocodex --cwd "$W166" -- /bin/sh >/dev/null
sleep 1
galgo send manopi "pi --model x" >/dev/null
galgo send manocodex "codex -m o3" >/dev/null
# El daemon mira los agentes cada 6 s: se espera a que todos tengan su sesión anotada en el estado guardado.
ESTADO166="$C166/g.state.json"
ok=0; for i in $(seq 1 80); do
  python3 - "$ESTADO166" <<'PY' && { ok=1; break; }
import json,sys
try: ps={p["name"]:p for p in json.load(open(sys.argv[1]))["panes"]}
except Exception: sys.exit(1)
sys.exit(0 if all(ps.get(n,{}).get("session_id") for n in ["gclaude","gcodex","gpi","gopencode","manopi","manocodex"]) else 1)
PY
  sleep 0.5; done
[ $ok = 1 ]; check "las seis sesiones (cuatro lanzadas por galgo, dos escritas a mano) quedan anotadas" $?
for n in gclaude gcodex gpi gopencode manopi manocodex; do eval "ID_$n=\$(id166 $n 1)"; done
python3 - "$ESTADO166" "$ID_gopencode" "$ID_manocodex" <<'PY'; check "el id es el que usa cada agente (OpenCode: el suyo; Codex a mano: el de su rollout)" $?
import json,sys
ps={p["name"]:p for p in json.load(open(sys.argv[1]))["panes"]}
sys.exit(0 if ps["gopencode"]["session_id"]==sys.argv[2] and ps["manocodex"]["session_id"]==sys.argv[3] else 1)
PY
d166 stop >/dev/null 2>&1; sleep 1
d166 ls >/dev/null 2>&1
espera_segundo166() {
  for i in $(seq 1 120); do
    listos=0; for n in gclaude gcodex gpi gopencode manopi manocodex; do [ "$(arranques166 $n)" -ge "$1" ] && listos=$((listos+1)); done
    [ $listos = 6 ] && return 0; sleep 0.25
  done; return 1
}
espera_segundo166 2; check "tras galgo stop, los seis vuelven a arrancar solos" $?
r=0; for n in gclaude gcodex gpi gopencode manopi manocodex; do
  eval "esperado=\$ID_$n"; [ "$(id166 $n 2)" = "$esperado" ] || { echo "  ($n: $(sed -n 2p "$C166/log/$n.log") ≠ $esperado)"; r=1; }
done; check "… cada uno con SU sesión (mismo id)" $r
grep -q "^claude .* | --resume $ID_gclaude" "$C166/log/gclaude.log" && grep -q "^codex .* | resume $ID_manocodex -m o3" "$C166/log/manocodex.log" && grep -q "^pi .* | --model x --session-id $ID_manopi" "$C166/log/manopi.log" && grep -q "^opencode .* | --session $ID_gopencode" "$C166/log/gopencode.log"
check "… con la orden de su agente y sus argumentos (claude --resume, codex resume, pi --session-id, opencode --session)" $?
python3 - <<'PY'; check "ResumenReanudar: 6 de 6, sin fallos" $?
import json,os,socket,sys
s=socket.socket(socket.AF_UNIX); s.connect(os.environ["GALGO_SOCKET"])
s.sendall(b'{"op":"resumen_reanudar"}\n'); r=b""
while not r.endswith(b"\n"): r+=s.recv(65536)
v=json.loads(r); d=v.get("data",v)
sys.exit(0 if d.get("total")==6 and d.get("retomadas")==6 and not d.get("fallos") else 1)
PY
# Caída: kill -9 del daemon (solo el de esta prueba, por su socket). launchd lo relanzaría; aquí, el siguiente galgo.
sleep 7 # que se guarde el estado tras retomar (cada pocos segundos)
pid166=$(lsof -t "$C166/g.sock" 2>/dev/null | head -1)
[ -n "$pid166" ] && kill -9 "$pid166" || echo "  (no encontré el pid del daemon de prueba)"; sleep 1
d166 ls >/dev/null 2>&1
espera_segundo166 3; check "tras un kill -9 del daemon, los seis vuelven otra vez" $?
r=0; for n in gclaude gcodex gpi gopencode manopi manocodex; do eval "esperado=\$ID_$n"; [ "$(id166 $n 3)" = "$esperado" ] || r=1; done
check "… otra vez con su sesión" $r
# Sin sesión: la de OpenCode se borra de su base; tras reiniciar, ese panel no se relanza y lo dice.
sqlite3 "$HOME/.local/share/opencode/opencode.db" "delete from session where id='$ID_gopencode'"
sleep 7; d166 stop >/dev/null 2>&1; sleep 1; d166 ls >/dev/null 2>&1
espera_quinto() { for i in $(seq 1 80); do [ "$(arranques166 gclaude)" -ge 4 ] && return 0; sleep 0.25; done; return 1; }
espera_quinto; sleep 2
[ "$(arranques166 gopencode)" = 3 ]; check "OpenCode sin su sesión no se relanza vacío en silencio" $?
galgo ls --json | python3 -c 'import json,sys
p=[p for p in json.load(sys.stdin) if p["name"]=="gopencode"][0]
sys.exit(0 if p.get("retomable") and "sin sesión para retomar" in (p.get("retomar_motivo") or "") and p.get("retomar_agente")=="opencode" else 1)'
check "… queda «sin sesión para retomar» (retomable, con su motivo) para Abrir nuevo o Elegir sesión" $?
# El plugin de OpenCode avisa de la sesión en uso (`{"type":"sesion"}` por `galgo hook opencode`): queda anotada.
d166 spawn ochook --cwd "$W166" -- /bin/sh >/dev/null; sleep 1
hook_en ochook opencode <<<'{"type":"sesion","sessionID":"ses_0a1b2c3d4e5f60718293a4b5c6"}' >/dev/null
ok=0; for i in $(seq 1 40); do grep -q '"ses_0a1b2c3d4e5f60718293a4b5c6"' "$ESTADO166" && { ok=1; break; }; sleep 0.25; done
[ $ok = 1 ]; check "la sesión que avisa el plugin de OpenCode queda anotada en su panel" $?
for n in gclaude gcodex gpi gopencode manopi manocodex ochook; do galgo kill "$n" --remove --descartar >/dev/null 2>&1; done
d166 stop >/dev/null 2>&1
export GALGO_SOCKET="$TMP/galgo.sock"

HOME="$HOME_REAL" "$ROOT/scripts/comprobar-huerfanos.sh" "$TMP" >"$TMP/huerfanos" 2>&1
rc=$?
check "no queda ningún galgod de esta corrida ($(tail -1 "$TMP/huerfanos"))" "$rc"
echo "resultado: $pass ok, $fail con falla, $skipped omitidos"
[ "$fail" = "0" ]
