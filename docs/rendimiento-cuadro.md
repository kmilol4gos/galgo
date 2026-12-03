# Rendimiento del cuadro: perfil y mejora pendiente

Estado: **documentado, no resuelto**. Meta del tester: < 5 % de CPU con un panel que imprime ~20 líneas/s.
Medido por el tester en la build de f9e8bbc: 7 %. Medido en nuestra sesión (release, 20 líneas/s, 10 repintados/s):
unos 3,9 % de un núcleo en el hilo principal.

## Dónde se va el tiempo (perfil con `sample` de macOS, 10 s)

Muestras del hilo principal, por categoría (script: `scratchpad/perf/cats.py`, perfiles crudos `scratchpad/perf/prof-gui2.txt`):

| Parte                                              | Muestras | Parte del total |
|----------------------------------------------------|---------:|----------------:|
| Dar forma al texto (`Paragraph::with_spans`, desde `rich_text::layout` bajo las filas) | 235 | 61 % |
| Layout de iced                                     | 63       | 16 %            |
| malloc / free                                      | 50       | 13 %            |
| Render wgpu / glyphon                              | 36       | 9 %             |
| AppKit                                             | 2        | 1 %             |

Total activo del hilo principal: 386 muestras de 6922.

## Causa

`iced_widget` 0.13 guarda un párrafo por nodo del árbol (`state.paragraph`) y lo vuelve a construir cuando
`state.spans != spans`. Las filas van dentro de `lazy`, y al reconstruirse el árbol el estado de cada fila se
pierde, así que el texto de filas que no cambiaron se vuelve a dar forma en cada repintado.

## Lo que se probó

- Columna con claves por contenido (`keyed_column`): sin mejora medible; descartado.
- Canvas para las filas: se pintaba mal y la GUI de pruebas abortaba (wgpu «Buffer is still mapped»); revertido.

## Mejora pendiente (no hecha)

Un widget propio de fila que conserve su párrafo entre repintados y solo lo rehaga cuando cambie el texto o el
ancho. Es un cambio mayor (no es un arreglo pequeño y seguro), y su efecto hay que medirlo otra vez con
`sample` antes y después, con la misma carga (un panel, 20 líneas/s, 10 repintados/s).
