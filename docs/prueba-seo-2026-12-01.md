# Prueba del equipo SEO (2026-12-01)

Equipo en `~/Development/Inventia-landing`: manager (Claude Sonnet), planner (PI), programmer (OpenCode), reviewer (Claude Opus). Un solo encargo al manager, sin decirle cómo repartir. Daemon aislado, agentes reales, solo análisis.

## Línea de tiempo (de las tareas del daemon y de los avisos de estado)

| Hora | Qué pasó |
|---|---|
| 18:31:00 | La persona le da el encargo al manager |
| 18:31:10 | El manager delega en programmer (openseo) y planner (código); ambos pasan a «trabajando» en menos de 15 s |
| ~18:35:50 | planner cierra su tarea; el manager despierta |
| 18:35:59 | El manager delega en reviewer **con el contenido del informe de planner** |
| ~18:38:30 | reviewer cierra; el manager despierta |
| 18:46:21 | A los 15 min sin señal de programmer, galgo avisa al manager; este reintenta |
| ~18:49 | El manager cancela la tarea y entrega el informe diciendo qué faltó |

## Qué se comunicó bien

- **Entrega de encargos:** los tres llegaron en segundos y los agentes pasaron a «trabajando» (PI y OpenCode por sus complementos, Claude por su aviso).
- **Cierre:** PI y reviewer cerraron con un resumen y su estado; galgo se lo entregó al manager y este despertó solo (aviso `asyncRewake`, «Stop hook feedback»).
- **Lectura por los demás:** hay cuatro pruebas de que leyeron lo que otro entregó. (1) El encargo a reviewer contiene lo de planner. (2) El resumen de reviewer enumera las 9 afirmaciones de planner. (3) El informe final incorpora los hallazgos nuevos de reviewer (canibalización, favicon 404, ciudades duplicadas). (4) El manager reaccionó al aviso de plazo.
- **Honestidad:** con una parte sin hacer, el manager lo dijo en la primera línea, dio la causa probable y no inventó datos.
- **Plazos:** el aviso por falta de señal llegó solo y el manager pudo reintentar y cancelar.

## Qué no salió bien

- **OpenCode no cerró ni falló:** su sesión de openseo estaba vencida y estuvo 20 minutos improvisando en vez de decirlo. Para galgo estaba «trabajando» todo ese tiempo, así que no podía distinguir un agente ocupado de uno atascado. 15 minutos hasta el aviso es mucho.
- **Todo pasó por el manager (estrella).** No hubo preguntas ni mensajes directos entre agentes; esta prueba no ejercitó `galgo_ask` ni `galgo_send_message` entre ellos.
- **La pantalla de OpenCode no mostraba su trabajo:** se quedó en el inicio mientras trabajaba en otra sesión.
- **Cancelar no retiró el encargo ya encolado,** y el aviso de cancelación abrió otro turno.

## Conclusión

La comunicación por encargo y cierre funciona entre Claude, PI y OpenCode (este último al recibir y señalar estado); falta que OpenCode falle rápido cuando le falta una herramienta, y falta probar la comunicación horizontal (preguntas y mensajes entre pares) en una tarea que la exija.

# Ronda 2: preguntas entre pares (2026-12-01 19:12 a 20:30)

Mismo equipo, con una regla privada para cada uno que obliga a preguntarse: planner no estima esfuerzo y debe pedírselo a programmer; programmer consulta a reviewer si una corrección toca lo que se promete; reviewer repregunta si la consulta es ambigua. El manager recibe solo el encargo (plan priorizado, con esfuerzo y validado contra `pricing.ts`).

## Qué funcionó
- **Primera comunicación horizontal real:** planner (PI) usó `galgo ask programmer` tres veces (hallazgos, estimación por corrección, ampliación). Las preguntas llegaron a OpenCode como dato delimitado, con remitente y tipo, y con la instrucción de responder con `galgo_reply`.
- **Aviso de turno sin cerrar:** reviewer terminó un turno sin cerrar la tarea #3; el manager se enteró, esperó y la tarea se cerró después.
- **Validación cruzada:** reviewer corrigió citas del plan de planner (`FAQ.tsx:44` a `:42`, movió `seo-pages.ts:969` de C6 a C1) y el manager integró esos cambios.
- **Honestidad:** el manager dijo qué estimaciones eran suyas y no de programmer.

## Qué falló
1. **Cierre falso de OpenCode:** la tarea #1 se cerró con el resumen literal «placeholder», sin resultado. Parece un cierre automático del complemento al terminar el turno. Hay que cerrarla solo con el resultado real o como fallida.
2. **Las preguntas no se contestaron:** OpenCode seguía en un turno de más de una hora; los mensajes encolados esperan a que termine. Una pregunta a un agente ocupado no sirve si solo entra al final.
3. **planner cerró su tarea con preguntas sin respuesta** («esfuerzo pendiente de programmer») en vez de esperar la respuesta. El plan salió sin las estimaciones que pedía la regla.
4. **Falso positivo del filtro de invisibles:** el contexto de la tarea al reviewer, con saltos de línea, fue rechazado por «caracteres invisibles». Los saltos de línea normales deben pasar.
5. **El manager le pidió ayuda a la persona** cuando un compañero tardaba en cargar, en vez de esperar con el plazo.
6. **OpenCode tardó unos 3 minutos en cargar** y durante ese tiempo los demás solo veían «pendiente».
7. El manager recibió el aviso de plazo, pero no lo reintentó ni canceló; eligió esperar.

## Conclusión
La vía de preguntas funciona en la entrega y en el formato. No funciona bien cuando el destinatario está en un turno largo y cuando quien pregunta no espera la respuesta. Arreglos propuestos: entrega con `steer` para preguntas a agentes ocupados, cierre honesto de OpenCode, no cerrar con preguntas abiertas, y aceptar saltos de línea en el contexto.
