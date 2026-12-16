#!/bin/bash
# Retomar tras reiniciar: capturas con la GUI de pruebas aislada (ignora el teclado real; roba el foco mientras dura).
# Cinco agentes falsos (claude, codex, pi y dos opencode) con el formato de sesión de cada uno; `galgo stop`; a uno de
# los OpenCode se le borra su sesión; al volver, el daemon retoma los demás con su sesión y ese queda «sin sesión para
# retomar» con «Abrir nuevo» y «Elegir sesión…». Capturas: el aviso «Se retomaron 4 de 5 sesiones», su detalle, el
# panel sin sesión y la lista de sesiones recientes de ese agente en esa carpeta.
# Daemon con socket corto en /tmp y HOME temporal: nada toca ~/.galgo ni las sesiones reales de los agentes.
#
# Uso: scripts/capturas-reanudar.sh <carpeta de salida> [--sin-compilar]
set -u
SALIDA="${1:?uso: capturas-reanudar.sh <salida> [--sin-compilar]}"; mkdir -p "$SALIDA"; SALIDA=$(cd "$SALIDA" && pwd)
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TD="${CARGO_TARGET_DIR:-$ROOT/target}"; TG="${GALGO_BANCO_GUI_TARGET:-/tmp/galgo-banco-gui}"
if [ "${2:-}" != "--sin-compilar" ]; then
  (cd "$ROOT" && cargo build --release -q -p galgo-cli -p galgo-daemon) || exit 1
  (cd "$ROOT/crates/galgo-gui" && CARGO_TARGET_DIR="$TG" cargo build --release -q --features pruebas) || exit 1
fi
G="$TD/release/galgo"; GUI="$TG/release/galgo-gui"
T=$(mktemp -d /tmp/grn.XXXXXX); chmod 700 "$T"
H="$T/h"; W="$H/Development/nexo"
mkdir -p "$W" "$H/.galgo" "$T/bin"
W=$(cd "$W" && pwd -P)
echo "PROMPT='%# '" > "$H/.zshrc"
export GALGO_SOCKET="$T/g.sock" HOME="$H" SHELL=/bin/zsh PATH="$T/bin:$PATH"
unset GALGO_PANE
P=""
parar() { [ -n "$P" ] && kill "$P" 2>/dev/null; "$G" stop >/dev/null 2>&1; rm -rf "$T"; }
trap parar EXIT INT TERM HUP
cat > "$T/ventana.swift" <<'SWIFT'
import CoreGraphics
let pid = Int(CommandLine.arguments[1])!
// Todas las ventanas, no solo las visibles (la de pruebas puede abrirse en otro escritorio): la más grande del proceso.
let lista = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
var mejor: (Int, Double)? = nil
for w in lista where (w[kCGWindowOwnerPID as String] as? Int) == pid && (w[kCGWindowLayer as String] as? Int) == 0 {
  let b = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
  let area = (b["Width"] as? Double ?? 0) * (b["Height"] as? Double ?? 0)
  if area > (mejor?.1 ?? 0) { mejor = (w[kCGWindowNumber as String] as! Int, area) }
}
if let m = mejor { print(m.0) }
SWIFT
swiftc -o "$T/ventana" "$T/ventana.swift" 2>/dev/null || exit 1
foto() {
  sleep "${2:-1.5}"
  local w; w=$("$T/ventana" "$P")
  [ -n "$w" ] && screencapture -x -o -l "$w" "$SALIDA/$1.png" && echo "  captura $SALIDA/$1.png"
}
orden() { echo "$*" >> "$T/ordenes"; }
ln -s "$G" "$T/bin/galgo"
mkdir -p "$T/log"
cat > "$T/agente" <<'FAKE_EOF'
#!/bin/sh
a=$(basename "$0"); n="${GALGO_PANE_NAME:-x}"; LOG="$(dirname "$0")/../../log"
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
for a in claude codex pi opencode; do mkdir -p "$T/a/$a"; ln -s "$T/agente" "$T/a/$a/$a"; done
chmod +x "$T/agente"
for a in claude codex pi; do "$G" spawn "$a-rev" --workspace nexo --cwd "$W" -- "$T/a/$a/$a" >/dev/null; done
"$G" spawn opencode-plan --workspace nexo --cwd "$W" -- "$T/a/opencode/opencode" >/dev/null
# Sin aviso del agente, dos iguales en la misma carpeta se emparejan por orden de arranque y de creación de su sesión:
# a la vez exacta es ambiguo (el plugin de OpenCode, con su aviso, lo resuelve en el uso real).
sleep 1
"$G" spawn opencode-web --workspace nexo --cwd "$W" -- "$T/a/opencode/opencode" >/dev/null
echo "== esperando a que el daemon anote las cinco sesiones"
for i in $(seq 1 80); do
  python3 - "$T/g.state.json" <<'PY' && break
import json,sys
try: ps=json.load(open(sys.argv[1]))["panes"]
except Exception: sys.exit(1)
sys.exit(0 if sum(1 for p in ps if p.get("session_id")) >= 5 else 1)
PY
  sleep 0.5
done
"$G" stop >/dev/null 2>&1; sleep 1
# La sesión de opencode-web ya no está; quedan otras dos de OpenCode en esa carpeta para «Elegir sesión…».
ID_WEB=$(sed -n 's/^opencode \([^ ]*\) |.*/\1/p' "$T/log/opencode-web.log" | head -1)
DB="$H/.local/share/opencode/opencode.db"
AHORA=$(date +%s)
sqlite3 "$DB" "delete from session where id='$ID_WEB';
  insert into session values('ses_0b7e5a9c1d2f3a4b5c6d7e8f90','$W','Landing de la boda: formulario de invitados',null,$(( (AHORA-1500) * 1000 )),$(( (AHORA-7200) * 1000 )));
  insert into session values('ses_0a1f2e3d4c5b6a79881726354a','$W','Migrar estilos a Tailwind 4',null,$(( (AHORA-86400*2) * 1000 )),$(( (AHORA-86400*3) * 1000 )));"
# El daemon vuelve (como lo haría launchd) y retoma solo; la GUI se abre a la vez.
"$G" ls >/dev/null 2>&1
: > "$T/ordenes"
GALGO_BIN="$G" GALGO_GUI_ORDENES="$T/ordenes" "$GUI" > "$T/gui.log" 2>&1 & P=$!
sleep 4
orden "ventana 1200 800"; orden "enfocar claude-rev"
echo "== el daemon retoma (cada agente, con su orden)"
for i in $(seq 1 120); do [ "$(wc -l < "$T/log/claude-rev.log")" -ge 2 ] && [ "$(wc -l < "$T/log/pi-rev.log")" -ge 2 ] && break; sleep 0.25; done
for n in claude-rev codex-rev pi-rev opencode-plan opencode-web; do echo "  $n: $(tail -1 "$T/log/$n.log")"; done
foto 1-aviso-reanudar 4
orden "detalle-reanudar"; foto 2-aviso-detalle 3
orden "enfocar opencode-web"; foto 3-panel-sin-sesion 2
orden "elegir-sesion opencode-web"; foto 4-elegir-sesion 2
