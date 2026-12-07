# Rendimiento: banco, cifras antes/después y lo que queda

Medido con `scripts/banco.sh` (daemon y GUI aislados, release, GUI de pruebas; una ventana para todo y dos aperturas
para el arranque). «Antes»: rama `rendimiento` con solo la instrumentación (= main 37d08c1). «Después»: rama
`rendimiento` completa. Mismo Mac, mismas cargas. CPU = % de un núcleo (tiempo de CPU / tiempo real).

```
scripts/banco.sh /tmp/banco.json          # compila y mide (≈ 4 min; abre la ventana de pruebas)
scripts/resistencia.sh 300 /tmp/r.txt     # 8 agentes falsos 5 min (CI); 3600 para la de 1 h
```

## Cifras

| Medida | Antes | Después |
|---|---:|---:|
| **1. Reposo, 1 panel**: CPU GUI / daemon | 1,1 % / 0,0 % | 1,1 % / 0,0 % |
| RSS GUI / daemon | 95,7 / 3,8 MB | 86,5 / 3,3 MB |
| **Reposo, 8 paneles**: CPU GUI / daemon | 1,1 % / 0,0 % | 0,8 % / 0,0 % |
| RSS GUI / daemon | 95,6 / 3,9 MB | 86,2 / 4,4 MB |
| **2. Un panel a 20 líneas/s**: CPU GUI | 6,0 % | **3,4 %** |
| filas formadas (texto) por segundo | 308 | **20** |
| **a 200 líneas/s**: CPU GUI / daemon | 9,7 % / 2,3 % | **7,3 %** / 2,0 % |
| filas formadas por segundo | 308 | 201 |
| **a 2000 líneas/s**: CPU GUI / daemon | 8,6 % / 2,9 % | 9,2 % / 2,8 % (sin cambio: cada vista es entera nueva) |
| **3. Latencia tecla → vista con su eco** (p50 / p95) | 25,9 / 26,4 ms | 26,1 / 26,6 ms |
| **4. Arranque con 8 paneles, primer pintado con contenido** | 1257 / 1193 ms | **554 / 347 ms** |
| **5. Desplazamiento por 10.000 líneas** | la rueda no movía la vista hasta el tic de 2 s (0 bytes, 0 filas nuevas) | **60 vistas/s**, la vista se mueve en el acto |
| CPU GUI desplazando sin parar | 11,4 % (sin hacer el trabajo) | 20,6 % (haciéndolo) |
| **6. Bytes/s daemon → GUI, panel a 20 líneas/s** | 74 KB/s | **15,8 KB/s** |
| a 200 líneas/s | 263 KB/s | **62 KB/s** |
| a 2000 líneas/s | 263 KB/s | 246 KB/s |
| eco de teclas (30 teclas en 11 s) | 10,1 KB/s | **1,8 KB/s** |
| **Cambio de panel entre 8** (latido del hilo de la UI, máx.) | 41 ms | 38 ms (sin mejora) |
| filas formadas al cambiar de panel | 27/s | 0/s |
| update/view > 16 ms (todas las cargas) | 0 | 0 |

Arranque: la cifra de la primera apertura incluye que el daemon aún no haya redimensionado; las dos aperturas son
independientes.

## Qué cambió

1. **Texto formado por contenido** (`crates/galgo-gui/src/fila.rs`). Antes, el 61 % del hilo principal era dar
   forma al texto (cosmic_text/rustybuzz): `rich_text` guarda su párrafo por posición en el árbol, y cuando la salida
   avanza una línea cada fila «cambia». Ahora un widget de fila guarda el párrafo por la huella de la fila (texto,
   estilos, cursor, selección, resaltes, letra, tema) en una caché acotada (512 filas) y dibuja igual que
   `rich_text`, por el mismo camino de texto de iced. No usa canvas: el intento anterior (e658b6e) abortaba en wgpu
   con «Buffer still mapped»; aquí no se toca ningún búfer de wgpu, solo se reutiliza el `Paragraph` de iced.
2. **Diferencias daemon → GUI** (`crates/galgo-proto/src/delta.rs`). La suscripción `Watch` acepta `diff`: el
   daemon manda la primera vista entera y luego solo las filas que cambian y cuántas filas subió la pantalla
   (detecta el desplazamiento por huellas de fila). Agrupado a 60 Hz como máximo (16 ms, antes 12 ms). El lector de
   la GUI reconstruye la vista completa; un daemon antiguo ignora `diff`.
3. **Desplazamiento**: la rueda pide en el acto la vista desplazada (antes no se pedía y la vista esperaba al tic de
   respaldo de 2 s); una sola lectura en vuelo, la última posición siempre llega.
4. **Arranque**: la primera pantalla se pide en cuanto sale el tamaño real del panel (antes esperaba al tic de 2 s).
5. **Disco fuera del hilo de la UI**: `gui-prefs.json` (disposición, foco, alias, roles) se escribía con `fsync`
   en el hilo de la interfaz a cada cambio de foco; ahora lo escribe un hilo aparte (los valores pendientes ya
   cuentan al leer; al salir se espera a que estén en disco).

## Lo que no se ganó

- **2000 líneas/s**: cada vista (10/s) es una pantalla entera nueva; ni la caché ni el diff ayudan. Sigue en ~9 %.
- **Latencia de tecla**: 26 ms, igual. Es el viaje tecla → daemon → PTY → eco → aviso agrupado → vista; el diff
  reduce los bytes pero no el tiempo.
- **Latido al cambiar de panel / desplazar** (~38–40 ms de máximo): no viene de `update` ni de `view` (ninguno
  pasa de 16 ms; máx. 1–3 ms) ni de dar forma al texto (0 filas formadas al cambiar de panel). Un perfil con
  `sample` (8 s cambiando de panel cada 250 ms) muestra el hilo principal casi siempre esperando eventos: no hay un
  trabajo propio caro. Lo más probable es la espera de presentación del cuadro (no verificado). Queda medido para
  otra vuelta.
- Desplazar cuesta más CPU que antes porque antes no hacía el trabajo (la vista no se movía).

## Estabilidad

- **Resistencia** (`scripts/resistencia.sh`): 8 agentes falsos orquestados imprimiendo ~20 líneas/s cada uno y
  encargándose tareas en corro (delegar y cerrar, repartido para no chocar con el tope de 20 delegaciones por hora),
  con la GUI abierta. Falla si algo se cae, el daemon tarda > 3 s, las tareas dejan de circular o la memoria crece.

  | | 5 min (CI) | 1 h |
  |---|---:|---:|
  | RSS daemon, primer → último tercio | 9,9 → 13,3 MB | 11,8 → 20,6 MB (oscila 9–27 MB; termina en 9,3) |
  | RSS GUI, primer → último tercio | 105,3 → 106,8 MB | 105,4 → 91,5 MB |
  | CPU media daemon / GUI | 0,8 % / 2,9 % | 0,6 % / 2,3 % |
  | Respuesta del daemon, máx. | 54 ms | 346 ms |
  | Tareas creadas y cerradas | 149 | 132 |
  | Caídas / cuelgues | 0 | 0 |

  La memoria del daemon en la de 1 h sube y vuelve a bajar (no crece de forma sostenida); el pico de 346 ms es un
  caso aislado (el resto, < 80 ms).
- **Pánicos**: hook común (`galgo-proto/src/panico.rs`) en daemon y GUI: motivo, hilo y hora en `galgod.log` y en
  `galgo-gui.log` junto al socket. Probado con la orden de pruebas `panico`: la GUI cae, deja su línea, el daemon y
  los paneles siguen, y al reabrirla está todo.
- **Reinicio («matrimonio»)**: no fue cosa de la persona. Un panel vivo sin tareas abiertas, sin mensajes y sin
  sesión conocida no se restaura, y los Claude creados por un agente (`galgo_crear_agentes`) solo conocían su sesión
  por el hook de Claude: un agente recién creado que aún esperaba su primer encargo se perdía con `galgo stop`
  (planner y programmer); el jefe volvía retomable y la GUI relanzaba una shell en su sitio (⌘⇧R lo retoma). Ahora
  esos Claude llevan `--session-id` desde el arranque (como PI y OpenCode) y vuelven retomables. e2e 163b.
