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

### Aprobación (la persona)

- Un aviso discreto en la barra (««claude» propone N agentes»). No roba el foco ni abre nada.
- Al abrirlo (clic o paleta), el recuadro muestra todo lo que se va a crear: proyecto, carpeta, cada agente con su modelo,
  su papel y sus instrucciones completas (desplazables).
- **Aprobar**: botón o ⌘Enter. **Rechazar**: botón. **Esc** cierra sin decidir. Enter solo no aprueba.
- Mientras el recuadro está abierto, nada se escribe en la terminal.
- Solo decide una petición sin panel detrás (la GUI o una terminal fuera de galgo). Un panel no puede aprobar, rechazar,
  resolver ni crear agentes de una propuesta: el daemon lo rechaza.

Al aprobar, cada agente arranca como Claude en modo orquestador, dentro del proyecto (su pastilla aparece aunque el
proyecto sea nuevo), con su papel en la fila. Sus instrucciones van junto a las de rol, marcadas como pedidas por un
agente y aprobadas por la persona. Si algo falla a medias, se dice: qué se creó y qué no, con el motivo. Lo que se creó
se queda; nada se deshace en silencio.

### Limitaciones

- Las propuestas **no sobreviven un reinicio del daemon**: una propuesta pendiente se pierde si se reinicia, y el
  proponente no recibe aviso en ese caso.
- Los agentes aprobados se crean como los de «+ Agregar»: el shell del usuario y el `claude` del PATH.

## Modo de pruebas

`scripts/pruebas-ux.sh`, escenario 7: un `claude` de mentira (un shell que ejecuta lo que le llega), propuestas que salen
del `galgo-mcp` real desde la shell de cada panel, y la GUI con el guion: `propuesta` abre la primera pendiente,
`tecla cmd+enter` la aprueba, `rechazar` la rechaza.
