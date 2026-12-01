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
