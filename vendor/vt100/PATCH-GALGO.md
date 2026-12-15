# vt100 0.18.1 con parches de galgo

Copia de `vt100` 0.18.1 (MIT/Apache-2.0, ver LICENSE) con parches de galgo. Los dos primeros, atributos que la crate descartaba:

- **Tachado** (SGR 9 / 29): `Cell::strikethrough()`, `Attrs::strikethrough()`, y su código en la salida de `contents_formatted`.
- **Parpadeo** (SGR 5 / 25): `Cell::blink()`, `Attrs::blink()`, y su código en la salida.

Los cambios están en `src/attrs.rs`, `src/term.rs`, `src/screen.rs` y `src/cell.rs`, y se marcan con `galgo`.
Se enlaza desde el `Cargo.toml` raíz con `[patch.crates-io]`. Al actualizar vt100, repetir estos cambios sobre la versión nueva.

## Reflow al cambiar el ancho (solo el historial)

Al cambiar el número de columnas de la pantalla principal, **el historial** se reacomoda al ancho nuevo
(`src/grid.rs`, `Grid::reflow_historial`). La **pantalla visible no se reacomoda**: cada fila se corta o se rellena al
ancho nuevo, como xterm.

Motivo: la pantalla es donde el shell dibuja su prompt. zsh con powerlevel10k, al recibir SIGWINCH, sube el cursor
un número de filas calculado con el ancho anterior y redibuja. Si el parser había reacomodado esas filas, el prompt
quedaba duplicado y desplazado (reproducido con una ráfaga de redimensionados). El historial no lo dibuja el shell,
así que sí puede reacomodarse sin riesgo.

- **Historial**: las filas envueltas se unen en líneas lógicas (quitando el relleno en blanco del final de una fila
  envuelta) y se vuelven a partir al ancho nuevo sin partir un carácter ancho. Se conserva la capacidad (lo más antiguo
  se descarta).
- **Pantalla visible**: cada fila se corta a `cols` o se rellena. El texto de las columnas que ya no caben se pierde
  de la pantalla (no del historial anterior). El cursor se limita a la nueva anchura.
- **Alto**: el cambio de alto sigue el camino de siempre (filas que suben al historial o bajan desde él).
- **Callbacks**: el reflow no notifica las filas que pasan al historial (`on_row`); el daemon no usa esa notificación.

Pruebas: `cargo test -p vt100 reflow` (historial que vuelve igual en todos los anchos, carácter ancho y emoji, historial
lleno, capacidad, SGR, pantalla alternativa sin reacomodo, cambio solo de alto, pantalla visible que no se reacomoda,
y una ráfaga de redibujados de prompt de dos líneas con segmento a la derecha). Rendimiento:
`cargo test --release -p vt100 reflow_rendimiento -- --ignored --nocapture`.

## Símbolos de texto (`⏺`, `⏹`, `⏸`; revisión 23)
Estos caracteres llevan presentación de emoji por defecto (`Emoji_Presentation=Yes`) y `unicode-width` les da 2 columnas,
pero Claude los escribe como texto. `cell::ancho` los cuenta como una celda (`screen.rs` `calculate_width`, `cell.rs` `set`,
`capture.rs`). La lista es una copia de `galgo_proto::presentacion_texto`; el test
`los_simbolos_de_texto_ocupan_una_celda_en_el_parser` de galgo-daemon comprueba que coinciden.

## Historial absoluto (`Screen::historia`)
`ScrollbackState` lleva `total` (filas que entraron al historial menos las que volvieron a la pantalla al crecer de alto)
y `epoca` (sube al reescribirse el historial: reflow y `CSI 3 J`). `total` es el índice absoluto de la fila 0 de la
pantalla principal; con la misma época, la fila `i` del historial es siempre la `total - scrollback_len + i`, aunque lo
más antiguo se descarte. El daemon lo usa para servir tramos del historial por índice y la GUI para guardarlos
(scroll local, ver docs/scroll-local.md). Cambios en `src/grid.rs` (`scroll_up`, `set_size`, `reflow_historial`,
`erase_all_scrollback`, `historia`) y `src/screen.rs` (`historia`). Pruebas: `cargo test -p vt100 historia`.

## Fidelidad (fase 1B: `src/galgo.rs`)
Lo nuevo va en `src/galgo.rs`. `perform.rs` llama primero a `csi_galgo`, `esc_galgo` y `osc_galgo`; si no toman la
secuencia, sigue lo de upstream. El estado propio está en `Screen::extra` (`galgo::Extra`).

- **Respuestas a consultas**: DA1 (`\e[?62;22c`), DA2 (`\e[>1;10;0c`), XTVERSION (`\eP>|galgo\e\\`), DSR 5n, CPR 6n
  y `?6n`, DECRQM (`?Ps$p` y `Ps$p`), XTWINOPS 18t, OSC 10/11/12/4 con `?`. Quedan en una cola
  (`Screen::tomar_respuestas`, como mucho 64). Los colores salen como `Respuesta::Color`: los pone el daemon con el
  tema de la ventana (`galgo-daemon/src/consultas.rs`).
- **Modos**:
  - DECAWM `?7`: sin autowrap, el último carácter se sobrescribe en la última columna;
  - `?1004` (foco) y `?2026` (salida sincronizada), como banderas que lee el daemon;
  - `?1047` y `?1048`.
- **DEC Special Graphics** en G0/G1: `ESC ( 0`, `ESC ) 0`, `ESC ( B`, SO/SI. Se traduce al escribir (`dec_especial`).
- **Tabuladores**: HTS (`ESC H`), TBC (`CSI g`, `CSI 3 g`), CHT (`CSI I`) y CBT (`CSI Z`). Mientras no se toca nada,
  son los de cada 8 columnas.
- **DECSTR** (`CSI ! p`): reinicio suave.
- **Teclado kitty**: `CSI > u`, `CSI < u`, `CSI = u` y `CSI ? u`, con una pila por pantalla (principal y alternativa).
- **SGR**:
  - true color con dos puntos (`38:2::r:g:b`, también 48 y 58);
  - estilos de subrayado `4:0..5` y 21 (doble);
  - color del subrayado 58/59;
  - sobrerrayado 53/55.

  Cada celda pasa de 32 a 37 bytes (`Attrs::ul_color` y `Attrs::extra`), un 16 % más de memoria en el historial.
- **Arreglo de upstream**: DECSTBM lleva el cursor al inicio de la página, o al inicio de la región con DECOM, como
  xterm. Antes se quedaba donde estaba.

Pruebas: `cargo test -p vt100 galgo`. Lo mismo se prueba contra un daemon aislado en `scripts/bateria-terminal.sh`.
