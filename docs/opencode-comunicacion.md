# OpenCode 2.2.7: comunicación con galgo

## Veredicto

**Se puede a medias, con una vía concreta que merece implementarse y probarse; hoy no funciona de extremo a extremo.** La opción más simple para paneles nuevos es lanzar **una TUI `opencode --standalone` por panel**, pasarle MCP y un plugin de TUI por configuración efímera, y relacionar sus eventos con la sesión seleccionada. En los experimentos el servidor privado y `galgo-mcp` quedaron en la cadena de procesos de la TUI; esto puede resolver el rechazo de identidad de galgo **sin confiar solo en `GALGO_PANE`**. Aún falta comprobar con galgo real y una tarea de modelo que la ascendencia se conserva hasta `galgo delegate`/`task done`.

OpenCode 2.2.7 expone además una API nativa con cola durable por sesión y eventos de ejecución. Se verificó en un servidor aislado que admite una tarea sintética en la sesión correcta **sin iniciar un modelo**. Esto evita pegar sobre el borrador de la TUI, pero **no se probó** la entrega durante un turno real, en permisos, la obtención de una respuesta real ni cómo acceder desde fuera al transporte `--standalone` por stdio. Para el servicio compartido actual, el servidor no es descendiente de cada panel: ni una variable global ni escuchar todos sus eventos resuelve la identidad del remitente. Ahí se necesita un puente por TUI/sesión con autenticación y ciclo de vida propios, o migrar los paneles al modo privado.

Tamaño orientativo, no compromiso: **mediano** para un piloto aislado de paneles nuevos (lanzador, plugin de TUI, adaptación a eventos, MCP y pruebas); **grande** para servicio compartido, reanudación/attach, múltiples clientes, reconexión, bloqueo y garantías de entrega. No se debe habilitar automáticamente la entrega sobre hipótesis no probadas.

## Alcance y método

Se leyeron `docs/hooks-agents.md`, `docs/agentes-comunicacion.md`, el código relevante de galgo, el plugin de TUI Herdr ya instalado y la documentación de OpenCode. Versión observada: `opencode v2.2.7`. Las pruebas usaron `HOME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME` y `XDG_CACHE_HOME` temporales, sin credenciales reales; los servidores HTTP se ligaron a `127.0.0.1` y puertos propios. Las TUI se ejecutaron en PTY temporales. Se cerraron los procesos iniciados por sus PID/grupos y se borraron los temporales. No se conectó al servicio ni a sesiones del usuario, no se modificó `~/.config/opencode`, y **no se hizo ninguna llamada a modelo**. Se probaron sesiones sintéticas locales.

Hay que distinguir tres evidencias: (1) comportamiento observado en estas pruebas; (2) contrato de ayuda, OpenAPI o documentación; (3) estrategia propuesta aún sin ejecutar. El SDK `@opencode-ai/sdk` instalado bajo `~/.opencode/node_modules` contiene rutas antiguas como `/session/{id}/prompt_async`; **no debe tomarse como contrato de la API nativa V2**. Se consultó además `/openapi.json` del servidor 2.2.7 aislado, con rutas `/api/...`.

## 1. ¿Un servidor por TUI?

**Sí, observado.** `opencode --help` dice `--standalone` («private server instead of the background service») y `--server <URL>`. `opencode serve --help` muestra `--hostname`, `--port`, `--service` y `--stdio`.

En un PTY temporal se arrancó `opencode --standalone <directorio-temporal>`. `ps` mostró:

```text
opencode --standalone <directorio-temporal>
└─ opencode serve --stdio --port 0
```

El hijo heredó los valores de prueba `GALGO_PANE` y `GALGO_SOCKET`. Con `OPENCODE_CONFIG_CONTENT` que declaraba `target/debug/galgo-mcp --orquestador`, el árbol observado fue:

```text
TUI opencode --standalone
└─ opencode serve --stdio --port 0
   └─ galgo-mcp --orquestador
```

Cada uno de servidor y MCP tenía su propio grupo de procesos. **Importa la ascendencia, no el ID de sesión POSIX**: el servidor tenía SID propio, pero seguía siendo hijo de la TUI. `State::panel_de_ascendencia` en `crates/galgo-daemon/src/main.rs` busca el PID líder del panel en la cadena de padres obtenida por `peer::ascendencia`; el comentario de `peer.rs` que habla solo de `getsid` está desactualizado respecto de esa implementación. No se llamó a `galgo_delegate` en esta prueba. Si el líder real del panel es un wrapper, debe permanecer en la cadena; procesos reparentados, PID reciclados y terminación del servidor requieren pruebas específicas. `setsid` también afecta la limpieza de procesos: no asumir que matar solo el grupo de la TUI mata el servidor.

También se inició un `opencode serve --hostname 127.0.0.1 --port <puerto-libre>` temporal y **dos** TUI con `opencode --server http://127.0.0.1:<puerto> <directorio>`. Ambas permanecieron activas y `lsof` mostró conexiones TCP establecidas al mismo servidor. El servidor se lanzó desde el proceso de prueba, no desde ninguna TUI; sus hijos no adquieren automáticamente la identidad de ninguno de esos paneles. `--server` permite escoger un servidor, pero no crea por sí solo uno por panel. No se comprobó cómo OpenCode protege la selección de puertos/credenciales en un producto real.

En otro servidor HTTP privado, `POST /api/session/{id}/shell` ejecutó una orden sintética que registró PID, PPID y variable de prueba: su **PPID era el PID del servidor** y heredó `GALGO_PANE` del servidor. Es el endpoint de shell, no una prueba de la herramienta bash invocada por un modelo. Confirma el riesgo de atribuir por variable de entorno en un servidor compartido; combina con el árbol observado en standalone para una hipótesis comprobable, no una prueba de delegación real.

## 2. Estado y asociación sesión ↔ panel

Un plugin **de servidor** ve sesiones y eventos, pero un proceso compartido no sabe por su entorno qué TUI/panel originó cada sesión. `GALGO_PANE` en el entorno de ese servidor no puede distinguir dos clientes. El plugin de servidor Herdr instalado reconoce esta dificultad y limita su uso para determinados modos; no basta con reenviar todos sus eventos a un panel.

Un plugin **de TUI**, en cambio, corre en el contexto de cada cliente y puede obtener la sesión que el usuario ve. Evidencia: `~/.config/opencode/herdr-tui-session.js` instalado para Herdr contiene una entrada `tui(api)` que observa `api.route.current`, `route.params.sessionID`, `api.event.on(...)`, árbol de sesiones y solicitudes; mantiene generación/secuencia, reconcilia snapshots y vuelve a comprobar la selección antes de emitir. También tiene entrada `setup` para otra API. La documentación de OpenCode indica que los plugins solo de TUI se configuran por separado en `cli.json` y permanecen activos con servidor remoto. **No se ejecutó ese plugin ni se probó un plugin nuevo** en estas TUI temporales; es evidencia de API y patrón, no garantía de compatibilidad o corrección completa. No editar el plugin gestionado por Herdr.

Propuesta: registrar `(identidad del panel, identidad del servidor, sessionID raíz, generación)` desde un plugin de esa TUI; enviar avisos desde un proceso descendiente de la TUI para que galgo compruebe el par y su ascendencia. Invalidar al cambiar de sesión, destruir TUI, reconectar o perder autoridad; al reconectar, reconstruir snapshots antes de volver a permitir entrega. Seguir descendientes de sesiones para permisos y preguntas, sin mezclar sesiones de otros paneles. Si dos TUI muestran la misma sesión, definir explícitamente quién es propietario; no asignar ambas silenciosamente. Un servidor remoto o compartido no puede probar por sí solo qué panel local corresponde a un evento.

El OpenAPI **del servidor 2.2.7 probado** enumera `/api/event` con `session.execution.started`, `session.execution.succeeded`, `session.execution.failed`, `session.execution.interrupted`, `session.inbox.*`, `session.status`, `session.idle`, `permission.asked/replied` y `form.created/replied/cancelled`. El plugin Herdr instalado también observa eventos compatibles como `session.status`, `session.idle`, `session.error`, permisos y preguntas. Mantener por separado «trabajando», «necesita persona», «turno terminado», «falló/interrumpido» y «tarea completada»; no convertir `idle` en éxito. Permisos/formularios simultáneos y sesiones hijas necesitan contadores/IDs, no un solo booleano.

**No verificado:** payloads y orden de esos eventos para un turno de modelo real, todas las preguntas de 2.2.7, retries, compactación, abort, resultado final, sesiones hijas o reconexión. La API de eventos es volátil según su descripción: eventos perdidos durante desconexión o overflow requieren reconciliación, no asumir que no ocurrió nada. Hasta resolverlo, la compuerta debe fallar cerrada y el estado quedar desconocido.

## 3. Enviar y esperar por API, sin pegar

**Sí, API nativa por sesión; ejecución real pendiente.** En el OpenAPI generado por el servidor aislado:

- `POST /api/session/{sessionID}/prompt` acepta `text`, `resume` y `delivery` (`steer` o `queue`). Describe admisión durable; salvo `resume: false`, programa la ejecución. Responde con el elemento de inbox, **no con el resultado**.
- `GET /api/session/{sessionID}/inbox` lista lo pendiente. La API incluye operaciones para actualizar/cancelar entradas pendientes.
- `POST /api/experimental/session/{sessionID}/wait` espera a que el loop deje de ejecutar y devuelve inmediatamente si está idle. Es experimental: idle por sí solo no significa éxito de una tarea concreta.
- `GET /api/session/{sessionID}/message` permite leer mensajes; `GET /api/event` proporciona eventos de inbox y ejecución. Relacionar IDs y el resultado con la tarea requiere diseño y pruebas; no asumir que un `wait` correlaciona una respuesta concreta.

**Experimento sin cuota:** se crearon dos sesiones sintéticas en un servidor temporal. A la primera se envió `{"text":"synthetic test","resume":false,"delivery":"queue"}`. El servidor devolvió HTTP 200 con `delivery: "queue"` y un ID de mensaje; su inbox tenía un elemento y el de la segunda estaba vacío. Una suscripción SSE a `/api/event` recibió `session.inbox.enqueued` con `sessionID` e `inboxID`. En otra sesión sintética `wait` devolvió 204 estando inactiva y la lista de mensajes estaba vacía. Esto prueba selección y encolado **sin ejecutar** la tarea, no que vaya a completarse.

La API por sesión evita modificar directamente los caracteres del editor de la TUI, pero no equivale automáticamente a una entrega segura: se desconoce el efecto sobre borradores visibles, confirmaciones, ejecución ya activa, colas `steer`/`queue`, otros clientes y reconexión. Preferir `queue` como candidato a evaluar; no asumir semántica de orden ni idempotencia. Asociar una entrada de galgo con su ID de inbox, deduplicar y reconciliar tras reinicio; no duplicar al hacer retry tras un timeout. Para devolver resultados, enlazar la ejecución/mensaje final con la tarea y requerir `galgo_task_done` o un contrato explícito, no tratar cualquier `succeeded` como tarea cumplida.

El servidor HTTP de prueba rechazó solicitudes sin autenticación con **401**. Con `OPENCODE_SERVER_PASSWORD` de prueba y Basic auth de prueba respondió; no exponer ese endpoint en una interfaz pública ni registrar la contraseña. El caso `--standalone` observado usa `serve --stdio`: **no se ha demostrado que exista una URL HTTP accesible al daemon**. Para usar esta API habría que explorar un puente desde el plugin TUI/SDK o un servidor HTTP privado iniciado bajo un wrapper del panel, con credenciales y ciclo de vida controlados. No se propone abrir el servicio compartido del usuario a toda la red.

## 4. MCP sin editar la configuración del usuario

**Variable de entorno: sí, observado para un servidor nuevo.** No aparece una opción MCP directa en `opencode --help`. Se probaron simultáneamente `OPENCODE_CONFIG` apuntando a un JSON temporal y `OPENCODE_CONFIG_CONTENT` con JSON en línea, con dos nombres de servidor distintos y deshabilitados: `GET /api/config` mostró ambos documentos/servidores. Después, con la forma V2:

```json
{"mcp":{"servers":{"galgo":{"type":"local","command":["/ruta/galgo-mcp","--orquestador"]}}}}
```

el servidor privado temporal informó `galgo` con estado `connected` en `GET /api/mcp`; en `--standalone` se observó el proceso MCP descendiente del servidor/TUI. Esto comprueba **carga y conexión MCP**, no una invocación de herramienta ni delegación aceptada por el daemon. Las rutas del ejemplo son ilustrativas; configurar también `GALGO_PANE`/`GALGO_SOCKET` apropiados y usar binarios de confianza.

`OPENCODE_CONFIG_CONTENT` se aplica al proceso que crea el servidor. No se probó que una TUI conectada a un servicio ya existente pueda añadirle una configuración propia por exportar esa variable; sería inseguro suponer que sí, y un MCP conectado globalmente con una sola identidad no debe representar a múltiples paneles. La documentación V2 también describe `PUT /api/experimental/mcp/{server}` para añadir/reemplazar un servidor en runtime y un transporte cliente MCP experimental por WebSocket. Su alcance por ubicación/sesión, identidad, permisos y limpieza **no se probaron**; no modificar con ellos el servicio existente sin consentimiento.

Sin archivos persistentes no significa sin riesgo: el JSON en entorno o argumentos puede contener rutas o credenciales, puede reemplazar entradas por nombre y afecta esa sesión. Hay que preservar la configuración habitual, elegir nombres sin colisión y no imprimir secretos. Un plugin de TUI requiere descubrir cómo pasar su configuración efímera para 2.2.7; se conocen `cli.json` y las API por código/documentación, pero no se verificó una variable equivalente ni se debe editar la configuración global sin permiso. También se puede usar un directorio de configuración **temporal** generado por galgo, siempre que se prueben precedencia y conservación de las preferencias/autenticación deseadas; no se probó mezclarlo con la configuración real del usuario.

## 5. Recomendación y etapas

1. **Piloto aislado por panel.** Extender el lanzador para optar por `opencode --standalone`, MCP efímero y un plugin propio de TUI, conservando parámetros del usuario. Con daemon galgo y HOME temporales, verificar que `galgo-mcp` y un hijo de shell son atribuidos al panel correcto incluso con `setsid`, y que nada queda huérfano al cerrar. No debilitar `panel_de_ascendencia` ni aceptar un nombre de panel de una variable como prueba de identidad.
2. **Estado por sesión.** Registrar desde la TUI la selección y su generación; mapear eventos con snapshot/reconciliación y bloqueos múltiples. Dos TUI y dos sesiones, permisos simultáneos, cambios de sesión, attach, hijos y reconexión. `unknown` impide entregar. Mantener aparte `idle` y resultado de tarea. Las pruebas actuales no cubren esto.
3. **Entrega sin PTY.** Probar una cola `delivery: queue` por sesión contra un servidor local simulado o proveedor simulado, incluidos un borrador sin enviar y una pregunta de permiso. Evaluar acceso al API desde la TUI standalone frente a un servidor HTTP privado bajo wrapper. No entregar nada si la correspondencia sesión/panel no es inequívoca. Mantener las comprobaciones de seguridad y la cola de galgo hasta demostrar una alternativa mejor.
4. **Ida y vuelta.** En una prueba aislada, Claude delega a OpenCode; este invoca MCP para delegar a Claude, recibe la respuesta en la **misma sesión**, reanuda y cierra con `task_done`. Probar IDs, acuse, timeout, reinicio y deduplicación. Solo después, con autorización, una prueba real de modelo y presupuesto acotado. Las restricciones actuales de galgo a un mismo workspace siguen vigentes; no se resuelven con OpenCode.
5. **Servicio compartido, si hace falta.** Diseñar puente por TUI con capacidad/identidad ligada a sesión y panel, revocable y con caducidad; servidor y herramientas compartidas no deben poder suplantar paneles. Resolver selección simultánea, attach remoto y separación de permisos. Es más complejo que standalone y no se ha implementado ni probado.

## Referencias

- `opencode --help`, `opencode serve --help`, `opencode api --help`, `opencode run --help`, `opencode --version`, y `/openapi.json` del servidor 2.2.7 temporal.
- [OpenCode: API del servidor](https://opencode.ai/docs/server/), [plugins](https://opencode.ai/docs/plugins/), [servidores MCP](https://opencode.ai/docs/mcp-servers/) y [configuración](https://opencode.ai/docs/config/). La web puede cambiar independientemente del binario instalado.
- Código local de galgo: `crates/galgo-daemon/src/peer.rs`, `src/main.rs`, `crates/galgo-proto/src/orquestacion.rs` y `crates/galgo-mcp/src/lib.rs`; documentos previos citados al inicio.
- Evidencia de patrón de TUI: `~/.config/opencode/herdr-tui-session.js` y `plugins/herdr-agent-state.js`, leídos sin modificarlos. No se usó ni inspeccionó ninguna sesión real de Herdr u OpenCode.
