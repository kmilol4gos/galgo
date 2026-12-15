# Decisión sobre el parser de la terminal (diciembre 2026)

Tras la fase 1B («terminal sólida», rama `fase1-terminal`), ¿seguimos con el fork de `vt100` (vendor/vt100) o migramos a
`alacritty_terminal` o `wezterm-term`? **No se migra en esta fase**: aquí solo se decide.

## Dónde estamos

`vt100` 0.18.1 (MIT) con parches de galgo (vendor/vt100/PATCH-GALGO.md): tachado y parpadeo, reflow del historial,
historial con índice absoluto (scroll local), símbolos de texto de Claude y, desde la fase 1B, respuestas a consultas
(DA1/DA2, DSR/CPR, DECRQM, XTVERSION, OSC 10/11/12/4, XTWINOPS 18), teclado kitty (pila por pantalla), DECAWM,
`?1004`, `?2026`, DEC Special Graphics con G0/G1, tabuladores, DECSTR, true color con dos puntos y subrayados con
estilo y color (SGR 4:x, 21, 58/59, 53). El parser deja las respuestas en una cola y el daemon las escribe en el PTY.

Lo que **sigue faltando** con el fork:

- **Grafemas**: una celda guarda un carácter y sus combinantes (hasta 22 bytes), pero el ancho se calcula por
  carácter, no por grafema. Banderas, emoji con ZWJ (👨‍👩‍👧) o con selector de variación ocupan columnas de más o se
  parten.
- **OSC 8** (enlaces): no se guardan en la celda.
- **OSC 133** (zonas de prompt y de salida): `cwd.rs` lee OSC 7 aparte del parser; las marcas 133 podrían leerse igual,
  pero no quedan unidas a las filas del historial.
- **Historial compacto y configurable**: 2000 filas fijas. Cada celda ocupa 37 bytes (32 + 5 del subrayado) y cada fila
  es un `Vec` propio: unos 9 MB por panel lleno a 120 columnas.
- **Reflow de la pantalla visible**: se dejó fuera adrede (zsh/p10k redibujan con el ancho anterior), pero un
  terminal moderno sí lo hace con la pantalla principal.
- **Mantenimiento**: upstream cambia poco y cada parche nuestro es una divergencia más al actualizar.

## Las alternativas

| | fork de vt100 | alacritty_terminal 0.26 | wezterm-term |
|---|---|---|---|
| Licencia | MIT | Apache-2.0 (compatible) | MIT |
| Publicado en crates.io | sí (0.18.1) | sí (0.26.0, Rust 1.85) | **no** (dependencia git del repo de wezterm, con termwiz) |
| Quién lo usa | nosotros | Alacritty, Zed | WezTerm |
| Grafemas | por carácter | combinantes en `zerowidth`, ancho por carácter | sí (clusters) |
| OSC 8 | no | sí (`hyperlink` en la celda) | sí |
| OSC 133 | no | no | sí (zonas semánticas) |
| Teclado kitty | flags y pila (fase 1B) | sí (`KeyboardModes`) | sí |
| `?2026` | sí (en el daemon, 150 ms) | sí (en `vte::ansi`, con su plazo) | sí |
| Subrayados con estilo | sí (fase 1B) | sí (undercurl, punteado, discontinuo, doble, color) | sí |
| Respuestas | cola propia | eventos `PtyWrite`, `ColorRequest`, `TextAreaSizeRequest` | escritura al PTY |
| Celda | 37 B | 24 B (lo raro va aparte, en `extra`) | `Line` por línea lógica, con clusters |
| Historial | 2000 filas, `Vec` por fila | anillo con `max_scroll_limit` configurable | configurable |
| Reflow | solo el historial | historial y pantalla (opcional) | sí (líneas lógicas) |
| Extras | — | modo vi, búsqueda por regex, selección | imágenes kitty, sixel e iTerm, más secuencias |

## Coste de migrar (cualquiera de las dos)

- **Daemon**: `snapshot()`, `tramo_historial`, `prompt_libre_de`, atascos (lee el texto de la pantalla), persistencia
  y los tests que usan `vt100::Parser` directamente: todo lee celdas de `vt100::Screen`. Habría que hacer una capa
  `Pantalla` con lo que el daemon usa (celdas por fila, cursor, modos, historial por índice absoluto) y escribirla para
  el parser nuevo.
- **Protocolo**: `Snapshot`/`Run` no cambian: son nuestros, no de vt100. Sí cambian `historia`/`epoca`: en alacritty
  el índice absoluto no existe (el anillo se recorre por `Line` relativa a la pantalla) y habría que llevar la cuenta
  fuera (filas que suben al historial). El scroll local de la GUI no cambia si el daemon sirve lo mismo.
- **Reflow**: alacritty reacomoda también la pantalla visible. Sería el comportamiento normal, pero hay que volver a
  probar el prompt de zsh/p10k con ráfagas de redimensionado: el problema que nos llevó a no hacerlo.
- **Parches que se tiran**: casi todo vendor/vt100 (lo de la fase 1B ya lo trae alacritty). Lo que no trae: los
  símbolos de texto de Claude (`⏺` a una celda; se ajusta su tabla de anchos) y el índice absoluto.
- **Estimación**: alacritty_terminal, 1–2 semanas con pruebas (capa `Pantalla`, historial absoluto, persistencia y
  e2e). wezterm-term, más: dependencia git grande (termwiz y más crates), API menos pensada para usarla fuera de WezTerm
  y menos estable entre versiones.

## Recomendación

**Seguir con el fork de vt100 ahora y planificar la migración a `alacritty_terminal`, no a wezterm-term, cuando haga
falta lo que el fork no da.**

- Con la fase 1B el fork cubre lo que hacía fallar a programas reales: Codex/crossterm (dibuja en 0,05–0,10 s en
  lugar de 0,3–0,5 s: ya no espera respuestas), fish/reedline/neovim (DA, CPR, OSC 11), vim (DECCKM, cursor de
  barra), ncurses (líneas DEC), los diagnósticos de neovim (subrayado ondulado) y Claude Code (`?2026`, `?1004`). Migrar
  ahora no arregla nada que se vea y arriesga el scroll local recién hecho.
- La migración se justifica cuando pidamos grafemas bien medidos, enlaces OSC 8, un historial grande y configurable,
  o el reflow de la pantalla. Esas cuatro cosas las da `alacritty_terminal` a la vez. Está publicado en crates.io con
  Apache-2.0, lo mantiene un proyecto activo y lo usa Zed en producción, con un modelo parecido al nuestro (el parser en
  un proceso, el dibujo en otro). Además ya trae teclado kitty, `?2026`, subrayados y las consultas como eventos.
- wezterm-term es el más completo (clusters, OSC 133, imágenes), pero no está en crates.io y arrastra termwiz.
  Integrarlo es más caro y menos estable para lo que ganaríamos. OSC 133 se puede leer fuera del parser, como OSC 7.
- Mientras tanto: no añadir al fork nada grande (grafemas, OSC 8, historial nuevo). Si hace falta, ese es el momento de
  migrar. La capa `Pantalla` del daemon se puede hacer antes, sobre vt100, para que el cambio de parser sea local.
