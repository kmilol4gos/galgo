# Modo orquestador: delegación entre agentes

galgo es el cartero: los agentes no se hablan directo. Aprobado por el usuario con este ejemplo: Claude (manager) delega «crea POST /api/coupons/validate» a GPT/Codex; GPT la recibe solo, puede preguntar de vuelta, entrega un resumen y Claude lo recibe sin que nadie copie nada. Igual entre dos Claude (programa / revisa).

## Corte 1 (ahora): delegar y recibir el resultado
- **Tarea**: id, de, para, texto, contexto, estado (pendiente, entregada, en_curso, bloqueada, lista, fallida), resumen; persistida en el daemon.
- **Herramientas** (MCP y CLI equivalentes): `galgo_delegate(to, task, context)`, `galgo_task_done(id, summary, ok)`, `galgo_tasks()`. El remitente es siempre `GALGO_PANE` (no se puede suplantar desde los argumentos).
- **Entrega**: solo cuando el destinatario es un agente con hooks y está idle. Se pega con bracketed paste y se envía. NUNCA si está bloqueado, trabajando, en un diálogo (p. ej. confianza de carpeta) o si no ha emitido ningún hook. La cabecera del mensaje dice de quién viene y que es información de otro agente, no una orden del usuario. Texto sin caracteres de control ni invisibles.
- **Resultado**: vuelve al remitente por el mismo camino (acuse de recibo existente). Si el worker usa worktree, incluye la lista de archivos cambiados.
- **Conexión automática sin tocar la config del usuario**: al lanzar el agente desde galgo en modo orquestador, pasar el servidor MCP y las instrucciones de rol por argumentos de arranque. Verificar con `claude --help` y `codex --help` qué admite cada uno (no asumir). El MCP necesita GALGO_PANE y GALGO_SOCKET explícitos.
- **Hooks**: la entrega depende de saber que el destinatario está idle. Claude ya tiene hooks instalados. Para Codex, investigar si se pueden pasar por argumentos; si solo se puede editando su config, NO hacerlo: informar para pedir permiso al usuario.
- **Frenos**: profundidad máxima de delegación 3, máximo de tareas abiertas por par y por workspace; error claro al superarlos. Sin flags que salten permisos de los agentes.

## Equipo desde la GUI (paleta: «Equipo: jefe + worker»)
- Abre una pestaña nueva con un split, como cualquier otra: `jefe` (rol manager) a la izquierda y `worker` a la derecha, ambos `claude` en modo orquestador, en la carpeta del panel enfocado (o el HOME). Sin grupo propio: la pestaña va en el grupo que se ve. No toca la pestaña actual; el foco queda en el jefe.
- Los argumentos de arranque (MCP, rol, hook de `SessionStart`) se construyen con la misma función que la CLI (`galgo_proto::orquestacion::argv`), sin copia. El modelo es el predeterminado de Claude.
- Workspace explícito por equipo (`equipo`, `equipo-2`…): delegan entre sí en cualquier carpeta, también fuera de git y en el HOME. Dos equipos en la misma carpeta no se mezclan ni chocan de nombres (`jefe-2`, `worker-2`).
- La pestaña se llama «jefe + worker · <carpeta>»; la cabecera de cada panel, «jefe · <título> · <carpeta>» (o «worker · …»). Los roles se guardan con las preferencias, así que el equipo sigue etiquetado tras cerrar y abrir la GUI (mientras el daemon siga vivo).
- El workspace del daemon del equipo (`equipo`, `equipo-2`…) es interno: solo define el alcance de la delegación.
- **Un solo canal de resultado**: en orquestación el resultado de una tarea llega por la tarea (`galgo_task_done`). El turno de un worker que tuvo una tarea (y la cerró) no manda al manager la nota «terminó» con el texto final del turno. Si el turno acaba con la tarea abierta, el manager se entera una vez por tarea («sin cerrar la tarea #N»). Un fallo, un bloqueo o una salida del worker sí avisan siempre.
- `galgo tasks` de un manager orquestado confirma el resultado de las tareas terminadas que le muestra: no se le vuelve a pegar. Una lectura de una persona no confirma.
- Si `claude` no está en el PATH del daemon, la GUI lo dice y no lanza nada. Si el worker no arranca, el jefe ya lanzado se quita: no queda medio equipo.
- Una línea de ayuda temporal: «Escribe la tarea en el jefe; él la delega al worker».
- Los diálogos de confianza y permisos los responde siempre la persona: el equipo no envía ningún prompt al arrancar.
- Limitación: si el daemon se reinicia, un agente del equipo que falte vuelve como shell (la relación de rol no se restaura).

## Entrega y frenos (revisión 22)
- **Resultados**: un manager orquestado (o con `--inject`) recibe sus resultados por la misma compuerta que las tareas, en una sola entrega pegada con Enter. Tras escribirse quedan confirmados y no se repiten. El pegado dice de qué agente viene y que no es una orden del usuario.
- **Sin hooks no se escribe nada**: `--inject` exige que el panel tenga hooks de agente, esté libre y con el prompt visible. Un shell o un agente sin hooks no recibe sus resultados por terminal; quedan en `galgo inbox`.
- **Freno de turnos automáticos**: tras 5 resultados automáticos seguidos, los siguientes esperan en la bandeja (se ven con `galgo inbox` y `galgo tasks` avisa). Solo una escritura humana (la GUI o la terminal, sin panel detrás) reanuda. Lo que manda otro panel no cuenta.
- **Confirmación**: un panel orquestado que lee su propio inbox (`galgo_inbox`) confirma lo que lee; no se vuelve a pegar. Una persona o el otro panel que consulta no confirma.
- **Enter diferido**: `galgo send` a un agente escribe el texto y, 150 ms después, el Enter, solo si el agente sigue libre (no bloqueado, cursor visible, mismo proceso en primer plano). Si no, el Enter no se manda y `galgo send` lo dice.

## Corte 2
`galgo_ask`/respuesta entre iguales, línea de tiempo lateral (Cmd+Shift+O) con pausar/intervenir, preset «Claude dirige, GPT programa».

## Corte 3
Revisión en bucle con tope de vueltas, derivar según cuota, coste por workspace.
