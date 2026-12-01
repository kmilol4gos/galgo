# Cómo deben comunicarse los agentes: opciones y elección

Borrador del 2026-12-01 para revisión. Fuentes: complementos de herdr instalados en esta máquina; skill y documentación de orquestación de Orca (no se ejecutó); pruebas reales de galgo con Claude 2.1.333, PI 1.5.2 y OpenCode 2.2.7.

## Qué tiene que cumplir

1. Cualquier agente (Claude, PI, OpenCode; después Codex) puede encargar, preguntar, responder y avisar a otro del mismo proyecto.
2. Quien espera se entera solo, sin consultar en bucle.
3. Nunca se pisa lo que la persona está escribiendo ni se contesta un diálogo por ella.
4. Un mensaje de otro agente nunca se toma por una orden de la persona.
5. Nadie queda esperando para siempre.
6. No pueden quedarse conversando solos y gastando cuota.

## Opciones para entregar un mensaje

| | Cómo | A favor | En contra |
|---|---|---|---|
| A. Escribir en la terminal (herdr) | Pegar texto y Enter | Sirve para cualquier programa | Adivina si está libre; puede pisar borradores o contestar diálogos; el que envía no se entera solo |
| B. Buzón con aviso corto (Orca) | Se guarda; se despierta con una línea y el agente lee con una herramienta | Casi nada se escribe en la terminal; el contenido no se confunde con la persona | Exige que el agente obedezca el aviso y tenga la herramienta |
| C. galgo hoy | Pega el contenido cuando su señal dice «libre» | Un paso; probado | Depende del prompt en pantalla; texto largo en el cuadro; Claude a veces lo trata como sospechoso |
| D. Vía propia de cada agente | PI: `sendUserMessage` desde su extensión (en uso). OpenCode: API de sesión con cola (probada sin modelo). Claude: hook `Stop` que devuelve `decision: block` con el mensaje (sin probar aquí) | No toca la terminal; no depende de leer la pantalla | Un adaptador por agente; el hook de Claude solo actúa al terminar un turno, no cuando ya está libre |

## Elección (tras la revisión y una prueba real)

galgo es el cartero y la única fuente de verdad (buzón, estados, topes). Cada agente recibe por su vía propia, sin escribir en su terminal:

- **Claude:** hook `asyncRewake` pasado por `--settings`: un proceso en segundo plano espera en el daemon y, al llegar algo, sale con código 2 y Claude despierta aunque esté libre. **Probado** el 2026-12-01 con Claude 2.1.333: despertó y respondió, y el borrador a medio escribir quedó intacto. Falta probar: llegada a mitad de un turno, rearmado y caducidad del hook. Pegar en la terminal queda solo como último recurso (Codex).
- **PI:** su extensión pide y envía. Funciona.
- **OpenCode:** cola de sesión desde su propio proceso. Sin ella no recibe, y se dice al instante.

Tres tipos: **encargo**, **cierre** (`salió bien` o `falló`) y **mensaje**. Una pregunta es un encargo pequeño cuya respuesta es su cierre.

- Se confirma una entrega solo cuando el agente da señal después (su siguiente evento), no al sacarla del buzón.
- Plazo tanto para lo que no se cierra como para lo que no se logra entregar; quien pidió se entera una vez.
- El texto de otro agente va delimitado como datos, con remitente y tipo puestos por galgo, y sin caracteres invisibles. En Claude llega como recordatorio de sistema: razón de más para no redactarlo como orden.
- El freno de turnos automáticos cuenta encargos, cierres y mensajes, y hay además tope por proyecto.

## Lo que se descarta

- Que un agente escriba en la terminal de otro (`galgo send` entre agentes) como forma de comunicarse.
- La mensajería propia de un solo proveedor: no cruza Claude, PI y OpenCode.
- Que quien espera consulte en bucle.

## Frenos

Mismo proyecto; topes por hora y por par; límite de idas y vueltas sin intervención de la persona; tamaño máximo; sin caracteres de control ni invisibles; destino que no puede recibir => se dice al pedirlo.

## Sin comprobar

`asyncRewake` a mitad de turno y al caducar; la cola de OpenCode con un modelo real y con permisos o borradores; cómo se comportan los modelos con idas y vueltas largas.

## Estado de implementación (2026-12-02)

- Hecho: `asyncRewake` para Claude con reserva hasta la señal, espera única por panel (sustitución), vigilante del padre,
  preguntas/respuestas/mensajes con frenos, cierre obligatorio y aviso una vez a quien pidió.
- Probado con Claude real (2.1.333) en daemon aislado, carpeta de demostración: pregunta de ida y vuelta, despertar por hook.
- Sin probar con Claude real: mitad de turno, caducidad, reinicio con esperas armadas, dos mensajes seguidos, ausencia de procesos
  huérfanos tras parar el daemon.
- OpenCode (2.2.7) conectado a la misma vía que PI: entrega por la cola de la sesión desde su plugin de TUI, mismos frenos y
  cierre. Probado con Claude real como jefe (haiku) y OpenCode con un modelo de prueba local (sin credenciales): encargo,
  pregunta de OpenCode a Claude, respuesta de Claude por `galgo_reply`, entrega de la respuesta y cierre con `galgo_task_done`.
  **No probado con un modelo de OpenCode real** (no se usó la credencial del usuario). Ver `docs/modo-orquestador.md`, OpenCode.
