#!/bin/bash
# Prueba de persistencia con un daemon aislado: el servicio de launchd sobrevive al cierre de la app, y un agente con
# sesión vuelve solo tras reiniciar el daemon. No toca tu daemon, tu ~/.galgo ni tu servicio: todo va a una carpeta
# temporal, con otra etiqueta de launchd y otra carpeta de LaunchAgents. Un `claude` falso registra cómo se le llama.
# Uso: scripts/prueba-servicio.sh
set -u
ROOT=$(cd "$(dirname "$0")/.." && pwd)
(cd "$ROOT" && cargo build -q -p galgo-cli -p galgo-daemon) || { echo "FALLA: no compila"; exit 1; }
G="$ROOT/target/debug/galgo"
E=$(mktemp -d /tmp/galgo-servicio.XXXXXX)
ETIQUETA="dev.galgo.daemon.pruebas.$$"
SOCK="$E/galgo.sock"
UUID="0a1b2c3d-1111-4222-8333-444455556666"
fallos=0

mkdir -p "$E/home" "$E/bin" "$E/agentes" "$E/zdot" "$E/claude/projects/proyecto-x"
# Prompt que galgo reconoce como libre (termina en > ❯ ›): sin él, la terminal nunca queda libre para retomar.
printf '%s\n' "PROMPT='❯ '" > "$E/zdot/.zshrc"
# Un claude falso: anota sus argumentos y se queda corriendo como un agente.
cat > "$E/bin/claude" <<EOF
#!/bin/sh
echo "\$*" >> "$E/claude-args.log"
exec sleep 100000
EOF
chmod +x "$E/bin/claude"
# La sesión existe en su transcripción (la retoma la comprueba).
: > "$E/claude/projects/proyecto-x/$UUID.jsonl"
# Estado guardado de un arranque anterior: un agente con sesión, como lo deja un cierre con el daemon en marcha.
cat > "$E/galgo.state.json" <<EOF
{"version":1,"epoch":1,"next_pane":3,"next_msg":1,"panes":[
 {"id":2,"name":"agente","cmd":["claude"],"manager":null,"workspace":"proyecto-x","cwd":"$E/home",
  "session_id":"$UUID","claude_argv":["claude"],"session_agente":"claude","alive":true,"inbox":[]}
],"tasks":[],"next_task":1,"preguntas":[],"next_pregunta":1}
EOF

entorno() {
  env HOME="$E/home" GALGO_SOCKET="$SOCK" GALGO_LAUNCHAGENTS_DIR="$E/agentes" GALGO_SERVICIO_ETIQUETA="$ETIQUETA" \
    CLAUDE_CONFIG_DIR="$E/claude" PATH="$E/bin:/usr/bin:/bin:/usr/sbin:/sbin" SHELL=/bin/zsh ZDOTDIR="$E/zdot" "$@"
}
g() { entorno "$G" "$@"; }
prueba() { # prueba <descripción> <orden...>: cuenta el fallo sin parar la batería
  local d="$1"; shift
  if "$@"; then echo "ok:    $d"; else echo "FALLA: $d"; fallos=$((fallos+1)); fi
}
# Solo cuenta un galgod con NUESTRO socket en su entorno: el daemon real de la persona nunca entra aquí.
pid_daemon() { for p in $(pgrep -x galgod 2>/dev/null); do
  if ps -E -o command= -p "$p" 2>/dev/null | grep -q "GALGO_SOCKET=$SOCK "; then echo "$p"; fi; done | head -1; }
vivo() { [ -n "$(pid_daemon)" ]; }
espera() { # espera <segundos> <orden...>
  local s=$1; shift
  for _ in $(seq 1 $((s*10))); do "$@" && return 0; sleep 0.1; done; return 1
}
sin_vivo() { ! vivo; }
reanudado() { grep -q -- "--resume $UUID" "$E/claude-args.log" 2>/dev/null; }
panel_vivo() { g ls --json 2>/dev/null | grep -q '"name": *"agente"' && ! g ls --json 2>/dev/null | grep -q '"status": *"exited"'; }
reanudados() { grep -c -- "--resume $UUID" "$E/claude-args.log" 2>/dev/null || echo 0; }
limpiar() {
  g servicio desinstalar >/dev/null 2>&1
  local p; p=$(pid_daemon); [ -n "$p" ] && kill "$p" 2>/dev/null
  [ -n "${APP:-}" ] && kill -TERM -"$APP" 2>/dev/null
  if [ "$fallos" -gt 0 ]; then
    echo "diagnóstico conservado en $E (galgod.log, claude-args.log, galgo.state.json):"; tail -20 "$E/galgod.log" 2>/dev/null
    echo "-- estado guardado:"; cat "$E/galgo.state.json" 2>/dev/null; echo
    [ -f "$E/claude-args.log" ] && cat "$E/claude-args.log"
  else
    rm -rf "$E"
  fi
}
trap limpiar EXIT

echo "== 1. servicio instalado: el daemon lo arranca launchd, no quien lo pidió"
prueba "servicio instalado (plist escrito)" g servicio instalar
prueba "el daemon responde" espera 10 g ls
prueba "el servicio está cargado en launchd" g servicio estado | grep -q "launchd:    cargado"
PID1=$(pid_daemon)
prueba "el daemon es hijo de launchd (ppid 1)" [ "$(ps -o ppid= -p "$PID1" | tr -d ' ')" = "1" ]
prueba "el agente con sesión vuelve solo (claude --resume)" espera 30 reanudado

echo "== 2. cerrar la app no mata el daemon ni los paneles"
# La app: un proceso padre que habla con el daemon, con su propio grupo; al cerrarla, el grupo recibe SIGTERM.
set -m
( entorno "$G" ls >/dev/null 2>&1; exec sleep 100000 ) &
APP=$!
set +m
sleep 1
kill -TERM -"$APP" 2>/dev/null; wait "$APP" 2>/dev/null
sleep 2
prueba "el daemon sigue vivo tras cerrar la app" vivo
prueba "es el mismo proceso (no se reinició)" [ "$(pid_daemon)" = "$PID1" ]
prueba "el agente sigue en su panel" panel_vivo
APP=""

echo "== 3. galgo stop no revive: el servicio solo revive ante un fallo"
g stop >/dev/null 2>&1
prueba "el daemon se para" espera 5 sin_vivo
sleep 8
prueba "launchd no lo revive tras galgo stop" sin_vivo
ANTES=$(reanudados)
g ls >/dev/null 2>&1
prueba "la siguiente orden de galgo lo arranca por launchd" espera 10 vivo
prueba "y el agente vuelve a retomarse tras el reinicio" espera 30 bash -c "[ \$(grep -c -- '--resume $UUID' '$E/claude-args.log') -gt $ANTES ]"

echo "== 4. un fallo (SIGKILL) sí lo revive launchd, y el agente vuelve"
PID2=$(pid_daemon)
kill -9 "$PID2" 2>/dev/null
revivido() { local p; p=$(pid_daemon); [ -n "$p" ] && [ "$p" != "$PID2" ]; }
prueba "launchd lo revive tras un fallo (pid nuevo)" espera 20 revivido
prueba "el agente vuelve tras el fallo" espera 30 bash -c "[ \$(grep -c -- '--resume $UUID' '$E/claude-args.log') -gt $((ANTES+1)) ]"

echo
if [ "$fallos" -eq 0 ]; then echo "PERSISTENCIA: todo ok"; else echo "PERSISTENCIA: $fallos fallo(s)"; fi
exit "$fallos"
