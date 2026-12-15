# Scroll local y suave

Antes, cada muesca o gesto pedía al daemon la vista desplazada y la pintaba cuando llegaba: gesto→fotograma p50 33 /
p95 50 ms (el daemon responde en 0,1 ms; el resto era esperar el vsync y un fotograma más). El trackpad, además, se
convertía a líneas enteras: el movimiento saltaba de línea en línea.

## Cómo funciona

- **Índice absoluto del historial** (`vendor/vt100`, ver PATCH-GALGO.md): el parser cuenta las filas que entran al
  historial (`Screen::historia() = (total, época)`). `total` es el índice de la fila 0 de la pantalla; con la misma
  época, una fila del historial no cambia nunca. La época cambia cuando el historial se reescribe (reflow al cambiar
  el ancho, `CSI 3 J`).
- **Protocolo** (compatible hacia atrás, sin subir `PROTOCOLO`): cada `Snapshot` lleva `historia` y `epoca`, y
  `Request::Historial { pane, desde, hasta }` devuelve un `TramoHistorial` (como mucho `MAX_HISTORIAL` = 1000 filas).
  Un daemon antiguo no manda `historia`: la GUI desplaza entonces como antes, pidiendo la vista.
- **Caché en la GUI** (`crates/galgo-gui/src/historia.rs`): un tramo contiguo de filas por índice absoluto, del panel
  enfocado. La vista desplazada se **compone en local** (historial guardado + pantalla en vivo) en el mismo `update`
  del gesto: no hay ida y vuelta. Se guardan dos pantallas de margen a cada lado de la vista; cuando el margen no
  llega se piden cuatro pantallas más por ese lado, en segundo plano y de una en una. En vivo (sin desplazar) se
  prepara el historial de encima como mucho una vez por segundo, así el primer gesto ya es local.
- **Suave por píxel**: el trackpad (deltas en píxeles, ya con la inercia de macOS) mueve la posición 1:1 en puntos
  (los píxeles físicos se dividen por el factor de escala), como Terminal.app. La posición es `scroll` filas más
  `scroll_px` píxeles: la terminal se dibuja `scroll_px` más abajo, con la fila de encima asomando y la de abajo
  recortada (`desfase.rs`). Las filas ya formadas se reutilizan (caché por contenido de `fila.rs`). La rueda clásica
  sigue por líneas (3 por muesca), sin desfase. Selección, clic y ratón tienen en cuenta el desfase.
- **Salida en vivo mientras se está desplazado**: la vista se queda en sus líneas (sube tantas filas como entraron al
  historial) y aparece «↓ n líneas nuevas» abajo a la derecha; un clic (o escribir) vuelve al final.
- **Pantalla alternativa** (claude, vim, less…): no hay historial; la rueda va al programa como antes.
- La búsqueda (⌘F) salta a la coincidencia con el mismo mecanismo (local si está guardada).

## Cifras

Mismo Mac (pantalla de 60 Hz), release, GUI de pruebas, daemon aislado. «Antes» = main 1baf0cd.

| Medida | Antes | Después |
|---|---:|---:|
| Gesto→fotograma, rueda por 10.000 líneas (`perfil-scroll.sh`, 3 × 348 muescas) p50 | 32,8 ms | **16,6 ms** |
| ídem p95 | 50,4 ms | **17,8 ms** |
| ídem máximo | 52 ms | 19–50 ms (un caso suelto) |
| CPU GUI desplazando sin parar (`perfil-scroll.sh`) | 16,6 % | 16,6 % |
| CPU daemon desplazando (`banco.sh`) | 2,5 % | 0,1 % |
| Bytes/s de vistas daemon → GUI desplazando (`banco.sh`) | 237 KB/s | 0,8 KB/s (+ tramos de historial) |
| CPU GUI con flujo en vivo 200 líneas/s (`perfil-vivo.sh`, media de 4) | 18,8 % | 18,9 % |
| ídem 2000 líneas/s | 16,3 % | 16,0 % |
| CPU GUI en reposo, 8 paneles con historial, sin instrumentación (3 tandas) | 0,9–1,1 % | 0,8–1,0 % |

Gesto→fotograma mide desde el evento hasta el siguiente fotograma presentado: con el gesto compuesto en local es un
vsync (16,7 ms); p95 queda ~1 ms por encima por el temblor del vsync. Antes eran dos o tres fotogramas (la ida y
vuelta al daemon más el fotograma extra). En `banco.sh` el reposo con el latido de medida activo (60 vistas/s) dio
12,8 → 13,5 % (1 panel) y 11,5 → 13,4 % (8): es ruido de esa medida; sin instrumentación, igual que antes.

## Pruebas

- `cargo test -p vt100 historia`: índice absoluto con el historial lleno, filas que vuelven al crecer de alto, época
  con reflow y borrado.
- `cargo test -p galgo-daemon historial_tests`: tramos por índice, recorte a lo guardado, pantalla alternativa.
- GUI (`historia::tests` y `tests` de `main.rs`): composición, unión de tramos, límite, margen que falta, desfase;
  trackpad local y por píxel, rueda por líneas, sin caché (se pide al daemon y luego se compone), salida en vivo
  anclada con «↓ n líneas nuevas», otra época, pantalla alternativa.
- `scripts/perfil-scroll.sh`, `scripts/perfil-vivo.sh`, `scripts/banco.sh`: medidas.
- `scripts/capturas-scroll.sh <salida>`: capturas a fila entera y a media fila (oscuro y claro) y con salida en vivo.
