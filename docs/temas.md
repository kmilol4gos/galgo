# Temas de galgo

galgo trae quince temas (los cuatro suyos y once populares) y lee los tuyos de `~/.galgo/temas/*.toml`. Se elige en
Ajustes > Temas (o en `~/.galgo/ajustes.toml`, sección `[tema]`, con `nombre = "<id>"` y opcionalmente
`acento = "<acento>"`). Un tema de Ghostty, iTerm2 o Alacritty se convierte con `galgo tema importar` (abajo).

| id | Nombre | Tipo | Acento propio |
|---|---|---|---|
| `calido-ambar` | Cálido ámbar (por defecto) | oscuro | miel |
| `grafito` | Grafito | oscuro | azul |
| `medianoche` | Medianoche OLED | oscuro, negro puro | lavanda |
| `arena` | Arena claro | claro | miel oscurecido |
| `one-dark-pro` | One Dark Pro | oscuro | azul `#61afef` |
| `dracula` | Dracula | oscuro | morado `#bd93f9` |
| `tokyo-night` | Tokyo Night | oscuro | azul `#7aa2f7` |
| `catppuccin-mocha` | Catppuccin Mocha | oscuro | mauve `#cba6f7` |
| `nord` | Nord | oscuro | frost `#88c0d0` |
| `gruvbox-dark` | Gruvbox Dark | oscuro | naranja `#fe8019` |
| `solarized-dark` | Solarized Dark | oscuro | azul `#268bd2` |
| `github-dark` | GitHub Dark | oscuro | azul `#4493f8` |
| `rose-pine` | Rosé Pine | oscuro | rose `#ebbcba` |
| `catppuccin-latte` | Catppuccin Latte | claro | mauve `#8839ef` |
| `solarized-light` | Solarized Light | claro | azul `#268bd2` |

Un panel solo se pinta con el fondo del terminal del tema (`terminal.fondo`), de borde a borde; con splits, cada panel
es una tarjeta sobre `superficie`. En cálido ámbar los dos fondos coinciden.

Elegir un tema en Ajustes > Temas es instantáneo: aplicar la paleta y reconstruir la vista con las 15 tarjetas tarda
0,04 ms en release (0,12 ms en debug), medido por `elegir_tema_cabe_en_un_fotograma` (un fotograma son 16,7 ms).

## Los temas populares: de dónde salen sus colores

Son los colores **oficiales** de cada proyecto, no aproximaciones (`temas::populares_oficiales`, con la fuente de cada
uno). La interfaz (marco, barra lateral, tarjeta del terminal, capas, selección, borde, texto secundario) usa los
tonos del tema de VS Code de cada proyecto (o su paleta y guía de estilo); el terminal, su tema de terminal oficial
(texto, fondo, cursor y los 16 ANSI); los estados, sus colores ANSI (cian, amarillo, verde, rojo). Las selecciones
con transparencia de VS Code van compuestas sobre su fondo.

- One Dark Pro: extensión `zhuangtongfa.material-theme` 3.20.7, `themes/OneDark-Pro.json`.
- Dracula: extensión `dracula-theme.theme-dracula` 2.25.1, `theme/dracula.json`.
- Tokyo Night: `enkia/tokyo-night-vscode-theme`, `themes/tokyo-night-color-theme.json`.
- Catppuccin Mocha y Latte: `catppuccin/palette` (`palette.json`) y la guía de estilo; terminal de `catppuccin/ghostty`.
- Nord: `nordtheme/visual-studio-code`, `themes/nord-color-theme.json`.
- Gruvbox Dark: `morhetz/gruvbox` (`colors/gruvbox.vim`); terminal de `morhetz/gruvbox-contrib`.
- Solarized Dark y Light: `altercation/solarized` (los 16 colores y su asignación ANSI).
- GitHub Dark: extensión `GitHub.github-vscode-theme` 6.6.1, `themes/dark-default.json` (GitHub Dark Default).
- Rosé Pine: `rose-pine/vscode`; terminal de `rose-pine/ghostty`.

### Colores oficiales ajustados al contraste

Cuando un color oficial no llega al contraste del contrato, galgo lo ajusta **lo mínimo**: lo mezcla hacia el blanco
o el negro (lo que antes lo resuelva) en pasos del 1 % hasta que cumple (`temas::alejar`). Todo lo demás es el color
oficial tal cual. La lista la comprueba un test (`los_ajustes_de_los_populares_estan_documentados`):

| Tema | Campo | Oficial | En galgo |
|---|---|---|---|
| `one-dark-pro` | `terminal.cursor` | `#528bff` | `#5990ff` |
| `dracula` | `colores.apagado` | `#6272a4` | `#adb6d0` |
| `dracula` | `colores.fallido` | `#ff5555` | `#ff5c5c` |
| `dracula` | `colores.libre` | `#6272a4` | `#8894ba` |
| `tokyo-night` | `colores.apagado` | `#787c99` | `#8689a3` |
| `tokyo-night` | `terminal.texto` | `#787c99` | `#7b7f9b` |
| `tokyo-night` | `terminal.ansi[7]` | `#787c99` | `#7b7f9b` |
| `catppuccin-mocha` | `colores.apagado` | `#a6adc8` | `#b0b6ce` |
| `nord` | `colores.fallido` | `#bf616a` | `#ce858c` |
| `gruvbox-dark` | `colores.apagado` | `#a89984` | `#c2b8a9` |
| `gruvbox-dark` | `colores.fallido` | `#fb4934` | `#fc6654` |
| `gruvbox-dark` | `colores.libre` | `#928374` | `#a29689` |
| `solarized-dark` | `colores.apagado` | `#839496` | `#8c9b9d` |
| `solarized-dark` | `colores.fallido` | `#dc322f` | `#de3e3b` |
| `rose-pine` | `colores.apagado` | `#908caa` | `#aba8be` |
| `rose-pine` | `colores.hecho` | `#31748f` | `#5c91a7` |
| `catppuccin-latte` | `colores.apagado` | `#6c6f85` | `#555869` |
| `catppuccin-latte` | `colores.trabajando` | `#209fb5` | `#1a7f91` |
| `catppuccin-latte` | `colores.bloqueado` | `#df8e1d` | `#a16615` |
| `catppuccin-latte` | `colores.hecho` | `#40a02b` | `#358524` |
| `catppuccin-latte` | `colores.libre` | `#7c7f93` | `#707284` |
| `catppuccin-latte` | `terminal.ansi[7]` | `#acb0be` | `#6b6d76` |
| `catppuccin-latte` | `terminal.ansi[15]` | `#bcc0cc` | `#6b6d74` |
| `catppuccin-latte` | `terminal.cursor` | `#dc8a78` | `#985f53` |
| `solarized-light` | `colores.texto` | `#586e75` | `#566c73` |
| `solarized-light` | `colores.apagado` | `#657b83` | `#586b72` |
| `solarized-light` | `colores.trabajando` | `#2aa198` | `#27948c` |
| `solarized-light` | `colores.bloqueado` | `#b58900` | `#a87f00` |
| `solarized-light` | `colores.hecho` | `#859900` | `#7a8d00` |
| `solarized-light` | `terminal.texto` | `#657b83` | `#5f747b` |
| `solarized-light` | `terminal.ansi[7]` | `#eee8d5` | `#726f66` |
| `solarized-light` | `terminal.ansi[15]` | `#fdf6e3` | `#747168` |

Los cambios grandes son de diseño del propio tema: el texto secundario de Dracula es su color de comentario
(`#6272a4`, 3,0:1 sobre su fondo), y los temas claros usan blancos ANSI casi del color del fondo (en Solarized Light,
`ansi[15]` es el mismo `#fdf6e3`): un programa que escribe en «blanco» sería invisible. Con el ajuste se lee.

Dos colores que la GUI deriva tampoco tapan nunca el texto: la selección del terminal (el fondo teñido del acento, como
mucho un 35 %) y las coincidencias de ⌘F (teñido del amarillo ANSI, como mucho un 40 %) se tiñen menos si hace falta
para que el texto del terminal siga a 4,5:1 (con acentos claros como el de One Dark Pro o Nord).

Acentos elegibles para cualquier tema: `miel`, `azul`, `salvia`, `coral`, `lavanda` (cada uno tiene una variante
para temas oscuros y otra para claros), o un color `"#rrggbb"`. Al cambiar el acento, el texto sobre el acento y el
cursor del terminal se ajustan solos (el acento y el cursor, lo mínimo para cumplir el contraste sobre ese tema).

## Contrato del archivo

- El **id** del tema es el nombre del archivo sin `.toml` (`bosque.toml` → `bosque`). Si coincide con el de un tema
  incluido, **el tuyo lo sustituye** (con un aviso): quien ya tenía, por ejemplo, un `dracula.toml` propio antes de
  que Dracula viniera de serie sigue viendo el suyo, y nadie pierde su tema al actualizar. Su `base = "dracula"`
  resuelve al incluido. Para tener los dos, cambia el nombre del archivo.
- Todos los campos son opcionales. **Lo que falta se hereda del tema `base`** (por defecto `calido-ambar`). La base
  puede ser un tema incluido u otro tuyo cuyo archivo vaya antes en orden alfabético.
- Colores siempre como `"#rrggbb"`.
- Un archivo con TOML inválido se ignora entero, con un aviso; los demás temas se cargan igual.
- Un valor inválido (color mal escrito, `ansi` sin 16 colores, clave desconocida) se ignora con un aviso y se
  hereda el de la base.
- galgo comprueba el contraste WCAG y avisa si no se cumple, pero carga el tema igual:
  - texto ≥ 4,5:1: `texto` y `apagado` sobre `fondo`, `marco`, `lateral`, `superficie`, `elevada` y `seleccion`;
    `sobre_acento` sobre `acento`; `terminal.texto`, `ansi[7]` y `ansi[15]` sobre `terminal.fondo`.
  - `terminal.cursor` sobre `terminal.fondo` ≥ 4,5:1: el cursor de bloque tapa una letra que se dibuja con el
    fondo del terminal.
  - gráficos ≥ 3:1: `acento` y los cinco estados sobre `superficie`, `lateral` y `seleccion`.

### Campos

| Campo | Qué es |
|---|---|
| `nombre` | Nombre visible. Por defecto, el id. |
| `base` | Tema del que se heredan los campos que faltan. |
| `claro` | `true` si es un tema claro (elige la variante oscura de los acentos). |
| `acento` | Acento elegible (`miel`…) o `"#rrggbb"`. Se aplica al final y ajusta `sobre_acento` y el cursor. |
| `[colores]` | `fondo` (detrás del marco), `marco`, `lateral` (barra lateral), `superficie` (tarjeta del terminal), `elevada` (paleta y diálogos), `seleccion`, `borde`, `control` (iconos secundarios), `texto`, `apagado` (texto secundario), `acento`, `sobre_acento`, y los estados `trabajando`, `bloqueado`, `hecho`, `fallido`, `libre`. |
| `[terminal]` | `fondo`, `texto`, `cursor` y `ansi`: lista de exactamente 16 colores (0-7 normales, 8-15 brillantes: negro, rojo, verde, amarillo, azul, magenta, cian, blanco). Los índices 16-255 son los xterm estándar. |

## Ejemplo completo

`~/.galgo/temas/bosque.toml`:

```toml
nombre = "Bosque"
base = "grafito"
claro = false
acento = "salvia"

[colores]
fondo = "#111513"
marco = "#171c19"
lateral = "#1d231f"
superficie = "#202723"
elevada = "#27302a"
seleccion = "#2f3a33"
borde = "#3f4b43"
control = "#86948b"
texto = "#e4ebe6"
apagado = "#aebbb2"
trabajando = "#8fc7d1"
bloqueado = "#e5b45c"
hecho = "#9fd18f"
fallido = "#f0a29b"
libre = "#a5b0a9"

[terminal]
fondo = "#1a201c"
texto = "#dde5df"
ansi = [
  "#252c27", "#e0787a", "#9cc98a", "#e2c27a", "#7aa7e6", "#c49ae0", "#7cc4c9", "#c5cec8",
  "#56625a", "#f0989a", "#b6dca6", "#f0d69a", "#9cc0f2", "#d8b8f0", "#9edadd", "#f0f4f1",
]
```

Un tema mínimo solo cambia lo que quiere:

```toml
base = "medianoche"
acento = "coral"
```

## Importar un tema

```
galgo tema importar <archivo> [--nombre "Mi tema"] [--forzar]
```

Convierte un tema de terminal en `~/.galgo/temas/<id>.toml` (`GALGO_TEMAS` en pruebas). Sin red: solo lee el archivo.
Hay miles en [iterm2colorschemes.com](https://iterm2colorschemes.com), en todos estos formatos:

- **Ghostty** (sin extensión): `palette = N=#rrggbb`, `background`, `foreground`, `cursor-color`,
  `selection-background`.
- **iTerm2** (`.itermcolors`): plist XML, componentes de 0 a 1 (se toman como sRGB).
- **Alacritty** (`.toml`, y el `.yml` de antes de 0.13): `colors.primary`, `colors.normal`, `colors.bright`,
  `colors.cursor.cursor`, `colors.selection.background`.

El formato sale de la extensión y, si no la hay, del contenido. El id sale de `--nombre` o del nombre del archivo
(minúsculas sin acentos y guiones: «Rosé Pine» → `rose-pine`). Si ya hay un tema con ese id, no lo sobrescribe sin
`--forzar`; si es el id de uno incluido, avisa de que el tuyo lo sustituirá. La GUI lo ve al abrir Ajustes > Temas,
sin reiniciar. Hacen falta el fondo, el texto y los ANSI 0-7 (los 8-15 copian los 0-7 si faltan).

Un tema de terminal solo trae fondo, texto, cursor, selección y los 16 ANSI. La interfaz se deriva así
(`B` fondo, `F` texto; «claro» si `B` es más luminoso que `F`):

| Campo | Oscuro | Claro |
|---|---|---|
| `superficie`, `terminal.fondo` | `B` | `B` |
| `marco`, `lateral` | `B` un 15 % hacia el negro | `B` un 4 % hacia el negro |
| `fondo` | `B` un 30 % hacia el negro | `B` un 8 % hacia el negro |
| `elevada` | `B` un 7 % hacia `F` | `B` un 60 % hacia el blanco |
| `seleccion` | la del tema si `F` se lee encima (4,5:1); si no, `B` un 15 % hacia `F` | ídem, 12 % |
| `borde` | `B` un 20 % hacia `F` | `B` un 18 % hacia `F` |
| `texto`, `terminal.texto` | `F` | `F` |
| `apagado`, `libre` | `F` un 30 % hacia `B` | ídem |
| `control` | `F` un 35 % hacia `B` | ídem |
| `acento`, `terminal.cursor` | el cursor si tiene color; si es gris o falta, el azul ANSI 12 | ídem, ANSI 4 |
| `trabajando`, `bloqueado`, `hecho`, `fallido` | ANSI 14, 11, 10, 9 | ANSI 6, 3, 2, 1 |
| `sobre_acento` | casi negro o casi blanco, el que más contraste dé sobre el acento | ídem |

Después, todo se ajusta al contraste del contrato con el mismo método que los temas incluidos, y lo ajustado queda
anotado en comentarios al principio del archivo. El resultado es un tema completo (sin `base`), que se puede editar a
mano como cualquier otro.

