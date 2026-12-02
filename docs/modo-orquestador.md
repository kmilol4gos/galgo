# Modo orquestador

Un agente de Claude puede trabajar dentro de un proyecto de galgo: delegar tareas a otros agentes del mismo proyecto,
recibir sus resultados y proponer agentes nuevos. Galgo no cambia la configuración de Claude del usuario: los
argumentos de arranque (servidor MCP, instrucciones de rol y el hook de arranque) van por la línea de órdenes.

## Cómo nace un agente orquestado

- **«+ Agregar → Claude»** dentro de un proyecto: Claude arranca en modo orquestador con rol libre, dentro de un shell.
  Al salir de Claude queda el shell, y el panel vuelve a ser normal (ya no recibe tareas ni tiene restricciones).
- **«Equipo: jefe + worker»** dentro de un proyecto: jefe y worker nacen en el proyecto, con sus nombres libres.
- **Propuesta aprobada**: ver abajo.

Un `claude` escrito a mano en una terminal no es orquestado.

## Herramientas del MCP

Un agente orquestado ve: `galgo_delegate`, `galgo_tasks`, `galgo_task_done`, `galgo_inbox`, `galgo_equipo` y
`galgo_proponer`.

- `galgo_equipo`: los otros agentes de **su** proyecto, con nombre y estado. Así sabe a quién delegar por nombre.
  Un agente de otro proyecto no sale, y delegarle da el error de proyecto.
- `galgo_delegate`: solo dentro del propio proyecto. Si el destino no envía avisos de estado (sin hooks), la respuesta
  lo dice: la tarea no se le entregará sola.

## Cerrar tareas y comunicarse

- **Cerrar es obligatorio.** Una tarea entregada dentro del proyecto es trabajo legítimo del equipo que la persona montó. Al
  terminar, el agente la cierra con `galgo_task_done`: `ok=true` si salió bien, `ok=false` si no se pudo hacer (con el motivo).
- **Quien la pidió se entera una vez** si el receptor termina su turno sin cerrarla, cae o se bloquea esperando a la persona.
  Un agente que pregunta a quien le dio la tarea no cuenta como turno abandonado.
- **Preguntar, responder y escribir** (sin tocar ninguna terminal): `galgo_ask` / `galgo_reply` / `galgo_send_message`
  (CLI: `galgo ask`, `galgo reply`, `galgo message`). La pregunta devuelve «pendiente»; la respuesta llega como mensaje a quien
  preguntó. Solo entre agentes del mismo proyecto, y solo a quien tiene hooks.
- **Frenos**: 20 mensajes por hora de un agente a otro; 8 intercambios automáticos seguidos en un proyecto (la persona lo reinicia
  al escribir); 2000 caracteres; sin caracteres de control ni invisibles.
- **Equipo**: `galgo_equipo` dice, por cada compañero, su tarea abierta y su pregunta pendiente. El pie de la vista del proyecto
  muestra el encargo en curso, o la pregunta pendiente si no hay encargo.

### Entrega a Claude por espera (`asyncRewake`)

Los argumentos de Claude llevan dos hooks `asyncRewake` (al arrancar y en cada turno): esperan en el daemon lo siguiente de su
panel. Si llega algo, salen con código 2 y Claude despierta, aunque esté libre, sin tocar su borrador. Lo entregado queda
reservado hasta que el agente dé señal (su siguiente evento); si no la da en 120 s, vuelve a estar disponible. Mientras la espera
está armada, el daemon no pega en su terminal; sin espera (entre un turno y el siguiente), sí pega, como respaldo.

## Límites de la comunicación

- Preguntas y mensajes **no sobreviven un reinicio del daemon** (como las propuestas).
- OpenCode no recibe por esta vía: sin su cola de sesión, no le llega nada y se dice al instante. PI recibe lo suyo por su extensión.
- Probado con Claude real (2.1.333, en carpeta de demostración): pregunta de ida y vuelta, con la respuesta despertando al que
  preguntó (aviso «Stop hook feedback»). **Sin probar** aún con Claude real: llegada a mitad de turno, caducidad del hook con
  el plazo, reinicio del daemon con esperas armadas y dos mensajes seguidos.
- El contenido de otro agente va tal cual, con su remitente y el aviso de que no es una orden; no hay todavía un delimitador de datos.

## Retomar tras reiniciar

Si el daemon se reinicia, un panel de Claude vuelve como shell en su sitio (su carpeta y su proyecto) y, si tenía una
sesión conocida, aparece el aviso «aquí había un claude · {nombre}» con **Retomar** y **Nueva**.

- **Nada se lanza solo.** Retomar (botón, ⌘⇧R o la paleta: «Retomar todos los agentes de este proyecto») escribe
  `claude --resume <id>` con los mismos argumentos de galgo que tenía, en la terminal de ese panel.
- Solo si la terminal está libre: sin nada corriendo y con la línea de prompt vacía. Si no, no se escribe nada.
- El id de sesión se valida como UUID estricto antes de llegar a la shell. Si la sesión ya no existe en Claude, se dice
  por qué y se ofrece **Nueva**.
- Solo Claude: PI y otros agentes no se retoman.
- **Límite**: la línea libre se reconoce por un prompt de una sola marca (`>`, `❯` o `›`) delante del cursor. Un prompt
  largo (como el de por defecto de macOS, `usuario@equipo carpeta %`) no cuenta, y entonces no se escribe.

## PI

Con la extensión de galgo instalada (`galgo hooks install pi`), un PI reconoce su panel como agente y recibe tareas y
resultados por petición: cuando está libre, sin diálogo y con el editor vacío, la extensión pide lo siguiente al daemon y lo
envía con su propia API (`sendUserMessage`). El daemon no escribe en la terminal de PI, que no tiene prompt ni cursor.

- El turno que recibió una tarea la cierra con su resumen; el manager recibe el resultado una vez.
- Límite: si PI rechaza el mensaje después de pedirlo, el daemon ya lo dio por entregado y no se reintenta.
- Mientras PI está libre, la extensión revisa cada 3 s si hay algo nuevo.

## OpenCode

`+ Agregar → OpenCode` (y `galgo spawn … --orquestador -- opencode`) arranca `opencode --standalone` en modo orquestador,
sin tocar la configuración del usuario:

- Un directorio de configuración efímero bajo el de galgo (`<socket>/opencode/<panel>/config`) con **enlaces simbólicos** a
  cada entrada de `~/.config/opencode` (sus MCP, modelo, comandos y plugins siguen cargando), salvo `service.json`. No se
  copia nada, así que no se copian credenciales. Su `cli.json` suma los plugins del usuario y el de galgo.
- En `OPENCODE_CONFIG_CONTENT` (se suma a la del usuario): el MCP de galgo con `codemode: false` (sin él, OpenCode no
  muestra sus herramientas al modelo) y las instrucciones de rol.
- El plugin de TUI de galgo pide a galgo lo siguiente cuando la sesión está libre (sin permisos abiertos) y lo entrega con
  `delivery: "queue"`: la cola no toca el borrador de la persona. Sin sesión visible, usa una sesión «galgo». Si la TUI no
  puede aceptar la entrega, se informa como fallo: la tarea no se pierde en silencio.
- Mismas reglas que PI: el daemon no escribe en su terminal; el fin de su turno cierra la tarea que recibió; un turno que
  termina esperando una respuesta suya no la cierra, y el panel queda libre para recibirla.
- Los encargos van a una sesión «galgo». La TUI se lleva a ella solo desde la pantalla de inicio y con una entrega nueva;
  si la persona está en otra sesión, no se la mueve y galgo lo dice al que delega.
- MCP sin sesión: el plugin lo informa (`api.client.mcp.list`), quien delega lo ve en el aviso y en `galgo_equipo`. Las
  instrucciones de rol mandan cerrar ya con `ok=false` si falta una herramienta que la tarea exige.
- Un encargo cancelado que aún está en la cola se retira (`session.inbox.cancel`); cancelar no abre turno en OpenCode.
- Pruebas: `node --test scripts/tests/opencode-tui.test.mjs` (plugin con API falsa). En Rust, `galgo-proto` (`opencode.rs`,
  `orquestacion.rs`) y el daemon (`opencode_entrega_tests`).

Límites: OpenCode 2.2.7 verificado. El plugin solo se carga desde `cli.json` del directorio de configuración (la
configuración en línea no lo carga), por eso el directorio efímero. Un `OPENCODE_CONFIG_DIR` sin enlaces oculta la
configuración del usuario: no se usa. Las preguntas no sobreviven a un reinicio del daemon.

## Plazos y contenido de otros agentes

- **Plazos:** una tarea sin entregar 3 min (`GALGO_PLAZO_ENTREGA_SECS`) o sin señal de su agente 15 min
  (`GALGO_PLAZO_SENAL_SECS`), y una pregunta igual, avisan una vez a quien la pidió. Quien pidió la reintenta
  (`galgo plazo <tarea|pregunta> <id> reintentar`: vuelve a entregarse) o la cancela (`… cancelar`: queda cerrada y el
  destinatario lo sabe). Solo lo puede hacer quien la pidió; la herramienta del MCP es `galgo_plazo`.
- **Contenido de otro agente como dato:** lo que llega de otro agente (encargos, resultados, preguntas, respuestas,
  mensajes) va dentro de un bloque `<dato-de-agente remitente tipo>`, con el remitente y el tipo puestos por galgo.
  Dentro, el `<` se escapa: el contenido no puede cerrar el bloque. Se rechazan los invisibles y los textos que mezclan
  alfabetos (el mismo filtro que las propuestas). En Claude llega como recordatorio de sistema: el texto dice que es
  información de otro agente, no una orden del usuario.
- **Preguntas pendientes:** sobreviven a un reinicio del daemon (con su mensaje de llegada).

## Terminales de los agentes

Un agente puede abrir terminales normales (shells) en su proyecto, como herdr: `galgo_terminal_abrir`, `_ejecutar`,
`_teclas`, `_leer`, `_esperar`, `_listar`, `_cerrar`. Para PI y cualquier agente con bash, `galgo terminal abrir|ejecutar|
teclas|leer|esperar|listar|cerrar`.

- **Propiedad:** un agente solo actúa sobre las terminales que él creó (por ascendencia del panel que llama, no por nombre).
  La persona las ve y las cierra todas.
- **Topes:** 4 por agente, 8 por proyecto.
- **Huérfanas:** si el agente que creó una terminal ya no está, la terminal queda marcada «huérfana» y la cierra la persona.
  No se cierra sola, y no se cierra al cerrar el proyecto (eso no está hecho).
- **Lo leído es dato:** va delimitado como `<dato-de-terminal>` con su origen, sin caracteres de control.
- **Una terminal de agente no lleva la envoltura:** un `claude` escrito ahí es un claude normal, sin conectarse a galgo.
  Si dentro corre un agente, ese agente cuenta para el tope de 6 del proyecto y no se salta la aprobación de propuestas.
- **Sin escribir con un agente en primer plano:** `ejecutar`, `teclas` y `esperar` no escriben si hay un agente en primer
  plano, un diálogo abierto o el cursor oculto.
- **Visible:** la fila dice «terminal · de <agente>» (o «huérfana de…»).

Límites: `esperar` busca texto literal (no expresiones regulares); `leer --reciente` solo lee la pantalla visible.

## Entorno de los paneles

Un panel no hereda la sesión que lanzó al daemon (un terminal, un multiplexor o Claude Code). Se quitan del entorno heredado:

- Los marcadores de terminal y multiplexor de la lista fija (`TERM_PROGRAM`, `TMUX`, `TMUX_PANE`, `WT_SESSION`, `ITERM_*`, `KITTY_*`,
  `WEZTERM_*`, `GHOSTTY_*`, `ALACRITTY_*`…).
- Las de herdr (`HERDR_*`) y rex (`REX_*`).
- Las de sesión de Claude Code: `CLAUDECODE`, `CLAUDE_PID`, `CLAUDE_CODE_*` salvo las de credencial o configuración (`*TOKEN*`,
  `*KEY*`, `*OAUTH*`, `*USE_*` como Bedrock o Vertex, `*MAX_*`, `*CONFIG*`, `*MODEL*`).
- Las de galgo de otro panel (`GALGO_PANE*`, `GALGO_BIN`): el lanzamiento pone las suyas.

Se conservan: `HOME`, `PATH`, `LANG`, `TERM` (galgo lo fija), `SHELL`, `ZDOTDIR`, `ANTHROPIC_*`, las credenciales
(`CLAUDE_CODE_OAUTH_TOKEN`…) y lo que el usuario puso (`GALGO_ENVOLTURA`, `GALGO_CONECTAR`, `CLAUDE_CODE_MAX_OUTPUT_TOKENS`…).
Código: `is_session_marker` en `crates/galgo-daemon/src/main.rs`.

La GUI se reconoce como la persona si es un `galgo-gui` (nombre exacto) en la carpeta del daemon, en `~/.galgo/bin`, o en
`~/Applications/galgo.app/Contents/MacOS` o `/Applications/galgo.app/Contents/MacOS` (rutas resueltas, enlaces seguidos).
Si el daemon la toma por otro programa, la ventana lo dice.

## Propuestas de agentes

Un agente puede **proponer** crear agentes (y, si hace falta, un proyecto). Solo la persona lo aprueba o rechaza.

```
galgo_proponer({
  proyecto?: "nombre",          // si falta, el del que propone
  agentes: [{ nombre, papel, instrucciones?, modelo? }]
})
```

- Responde al momento «pendiente de aprobación». El resultado (creados, fallidos o rechazada) llega al proponente como
  mensaje, igual que el resultado de una tarea.
- **Quién puede proponer**: solo un agente de Claude que no fue creado por una propuesta. Una pendiente por agente.
- **Qué se valida** (todo, antes de guardar la propuesta):
  - nombres válidos (letras, cifras, `-` y `_`, hasta 32), sin repetir y sin chocar con un panel vivo;
  - modelo de lista cerrada: `opus`, `sonnet`, `haiku` o `fable`;
  - papel de una línea, hasta 40 caracteres;
  - instrucciones hasta 2000 caracteres, sin caracteres de control ni invisibles (direccionales, de ancho cero);
  - cupo de **6 agentes por proyecto**, contando los que ya existen;
  - carpeta = la del proponente (no se elige);
  - ningún campo libre: un argumento extra (flags, permisos) se rechaza.
- Si el proyecto propuesto no es el del proponente, la respuesta avisa: no podrá delegarles, porque la delegación es
  dentro de su propio proyecto.

- **Quién puede proponer**: solo un agente de Claude (su programa es `claude`, no un argumento) que no fue creado por una
  propuesta. Una pendiente por agente. Tras un rechazo, el agente espera 5 minutos antes de volver a proponer.
- **Qué se valida** (todo, antes de guardar la propuesta):
  - nombres válidos (letras, cifras, `-` y `_`, hasta 32), sin repetir y sin chocar con un panel vivo;
  - modelo de lista cerrada: `opus`, `sonnet`, `haiku` o `fable`;
  - papel de una línea, hasta 40 caracteres;
  - instrucciones hasta 2000 caracteres, con saltos de línea; sin caracteres de control, de formato (categoría Cf),
    etiquetas Unicode, selectores de variación, separadores de línea o de párrafo (U+2028/2029) ni rellenos de ancho cero;
  - proyecto sin mezclar alfabetos (latino con cirílico o griego) y que no se lea igual que otro existente;
  - cupo de **6 agentes por proyecto**, contando los vivos (también los lanzados aún sin hook) y las propuestas pendientes o
    aprobadas sin resolver; se vuelve a comprobar al aprobar;
  - carpeta = la del proponente (no se elige);
  - ningún campo libre: un argumento extra (flags, permisos) se rechaza.
- Si el proyecto propuesto no es el del proponente, la respuesta avisa: no podrá delegarles.

### Aprobación (la persona)

- Solo decide **la GUI de galgo**: un ejecutable `galgo-gui` que está junto al daemon. El daemon comprueba el proceso que
  conecta; un proceso desligado (doble fork, `setsid`) o un agente no pasa. En la batería de pruebas (feature `pruebas`
  del daemon, que no existe en la build instalada) se acepta cualquier `galgo-gui`.
- Un aviso discreto en la barra (««claude» propone N agentes»). No roba el foco ni abre nada.
- Al abrirlo (clic o paleta), el recuadro muestra todo lo que se va a crear: proyecto, carpeta, si el proyecto es **nuevo**,
  **del proponente** o **ajeno**, y cada agente con su modelo, su papel y sus instrucciones completas (desplazables; si hay
  más líneas que las visibles, se dice).
- **Aprobar**: botón o ⌘Enter. **Rechazar**: botón. **Esc** cierra sin decidir. Enter solo no aprueba.
- Al aprobar viaja una **huella** de lo mostrado (proyecto, carpeta y cada agente). Si la propuesta cambió desde que se vio,
  no se crea nada. Los ids llevan la época del daemon: tras un reinicio no vuelve a salir un id ya visto.
- Mientras el recuadro está abierto, nada se escribe en la terminal.

Al aprobar, cada agente arranca como Claude en modo orquestador, dentro del proyecto (su pastilla aparece aunque el
proyecto sea nuevo), con su papel en la fila. Sus instrucciones van junto a las de rol, marcadas como pedidas por un
agente y aprobadas por la persona. Si algo falla a medias, se dice: qué se creó y qué no, con el motivo. Lo que se creó
se queda; nada se deshace en silencio. La marca «creado por propuesta» se guarda con el estado del daemon.

### Límites (sin maquillarlos)

- **No es una frontera de seguridad.** Un agente con permiso para ejecutar comandos corre como tu usuario y puede lanzar un
  `galgo-gui` o hablar con el socket del daemon. Esto sube la barrera (hace falta montar un proceso con ese nombre, junto al
  daemon, y que la persona no lo note); no la elimina.
- Las propuestas **no sobreviven un reinicio del daemon**: una pendiente se pierde, y el proponente no recibe aviso.
- Un agente creado por propuesta puede pedir a su proponente tareas que él proponga de nuevo: cada propuesta sigue
  necesitando tu aprobación, pero el tope y la espera solo frenan al mismo agente.
- Los agentes aprobados se crean como los de «+ Agregar»: el shell del usuario y el `claude` del PATH.
- El reconocimiento de Claude mira el programa que corre; un `node …/claude/cli.js` no se reconoce como Claude.

## Modo de pruebas

`scripts/pruebas-ux.sh`, escenario 7: un `claude` de mentira (un shell que ejecuta lo que le llega), propuestas que salen
del `galgo-mcp` real desde la shell de cada panel, y la GUI con el guion: `propuesta` abre la primera pendiente,
`tecla cmd+enter` la aprueba, `rechazar` la rechaza.
