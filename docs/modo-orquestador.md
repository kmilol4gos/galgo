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
