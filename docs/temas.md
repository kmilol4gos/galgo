# Temas de galgo

galgo trae cuatro temas y lee los tuyos de `~/.galgo/temas/*.toml`. Se elige en Ajustes (o en
`~/.galgo/ajustes.toml`, sección `[tema]`, con `nombre = "<id>"` y opcionalmente `acento = "<acento>"`).

| id | Nombre | Tipo | Acento propio |
|---|---|---|---|
| `calido-ambar` | Cálido ámbar (por defecto) | oscuro | miel |
| `grafito` | Grafito | oscuro | azul |
| `medianoche` | Medianoche OLED | oscuro, negro puro | lavanda |
| `arena` | Arena claro | claro | miel oscurecido |

Acentos elegibles para cualquier tema: `miel`, `azul`, `salvia`, `coral`, `lavanda` (cada uno tiene una variante
para temas oscuros y otra para claros), o un color `"#rrggbb"`. Al cambiar el acento, el texto sobre el acento y el
cursor del terminal se ajustan solos.

## Contrato del archivo

- El **id** del tema es el nombre del archivo sin `.toml` (`bosque.toml` → `bosque`). No puede coincidir con un tema
  incluido: ese archivo se ignora con un aviso.
- Todos los campos son opcionales. **Lo que falta se hereda del tema `base`** (por defecto `calido-ambar`). La base
  puede ser un tema incluido u otro tuyo cuyo archivo vaya antes en orden alfabético.
- Colores siempre como `"#rrggbb"`.
- Un archivo con TOML inválido se ignora entero, con un aviso; los demás temas se cargan igual.
- Un valor inválido (color mal escrito, `ansi` sin 16 colores, clave desconocida) se ignora con un aviso y se
  hereda el de la base.
- galgo comprueba el contraste WCAG y avisa si no se cumple, pero carga el tema igual:
  - texto ≥ 4,5:1: `texto` y `apagado` sobre `fondo`, `marco`, `lateral`, `superficie`, `elevada` y `seleccion`;
    `sobre_acento` sobre `acento`; `terminal.texto`, `ansi[7]` y `ansi[15]` sobre `terminal.fondo`.
  - gráficos ≥ 3:1: `acento` y los cinco estados sobre `superficie` y `lateral`; el cursor sobre `terminal.fondo`.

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
