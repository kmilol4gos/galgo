# Pestañas como Rex: ⌘T no crea proyectos

## Qué pasaba

Antes, el grupo de un panel salía de dos sitios, y ninguno era «lo que la persona eligió»:

1. **El daemon** (`workspace_for`): si un `Spawn` llegaba sin workspace, lo deducía del repo git del cwd
   («repo/rama»). ⌘T desde una terminal dentro de un repo pedía la terminal sin workspace y el daemon le ponía
   «nexo/main»: un proyecto nuevo en la barra lateral.
2. **La barra lateral** (`sidebar::tree`): los paneles sin workspace se agrupaban por el nombre de su carpeta actual.
   Con un `cd` la terminal se mudaba a otro «proyecto», o creaba uno.

Y no había barra de pestañas visible: la barra de arriba solo mostraba proyecto y agente. Reproducido en modo pruebas
(⌘T desde ~ → «h»; `cd ~/repo` y ⌘T → «repo»; `cd ~/suelta` → «suelta»).

## Qué hay ahora

- **Proyecto = solo el que se crea a propósito** (⌘N / «+ Nuevo proyecto» / el menú de la barra lateral). Todo lo
  demás vive en **«Terminales»**, un espacio por defecto que siempre existe (clave de layout `""`), al final de la barra
  lateral. Un `cd` no mueve nada.
- **⌘T**: pestaña nueva en el espacio del panel enfocado (su proyecto, o Terminales), en la carpeta de ese panel (o ~).
  Al instante, sin hoja ni preguntas. Fuera de un proyecto la pide `suelto: true` y el daemon no le deduce workspace.
- **Barra de pestañas arriba**, junto a los semáforos: una pastilla por pestaña del espacio actual, con icono `>_` y un
  título vivo (proceso en primer plano + carpeta con ~, recortada por carpetas enteras por la izquierda; o el nombre del
  agente con su punto de estado; o el nombre que le dio la persona). Activa con la superficie del tema; × al pasar el
  puntero; clic central cierra; clic derecho, menú del panel. Se encogen entre 96 y 230 px; por debajo de 150 px van
  sin icono y con la última carpeta. Si no caben, «‹ n» / «n ›» y la activa siempre a la vista. «+» = ⌘T.
- **Teclado**: ⌘1…⌘9 pestaña (⌘9 la última), ⌘[ ⌘] anterior/siguiente, ⌘W cierra el panel enfocado (la pestaña si
  tiene uno). ⌥1…⌥9 proyecto de la barra lateral (antes era al revés).
- **Arrastrar** una pestaña sobre otra la reordena; **doble clic** la renombra.
- Quien nunca crea un proyecto usa galgo como Rex: ⌘B esconde la barra lateral y no se pierde nada, porque todo está en
  las pestañas de arriba.

## Migración

La primera vez que se abre esta versión (gui-prefs sin la marca `"pestanas": 1`), cada grupo automático guardado que
aún tiene paneles vivos se convierte en proyecto explícito con la carpeta de uno de ellos: mismas pestañas, mismo
orden, misma activa. Nadie pierde nada ni ve cosas reordenadas. Luego se guarda la marca y no vuelve a promover nada.
Los grupos automáticos sin paneles vivos no se promueven (no había nada que ver). Las terminales sueltas siguen en
Terminales.

Un panel creado por CLI con `galgo spawn --workspace X` (sin crear el proyecto en la GUI) aparece en Terminales.
`galgo spawn` sin `--workspace` sigue deduciendo el repo en el daemon, como antes; la GUI lo muestra igual en
Terminales.

## Propuesta (no implementada): ⌘N = ventana nueva, «Nuevo proyecto» en ⌘⇧N

Estado real hoy: «Nuevo proyecto» ya es ⌘⇧N y ⌘N no hace nada (`shortcut` lo deja libre a propósito, P0.1), pero la
barra lateral y Ajustes > Atajos lo rotulan «⌘N». Hay que corregir ese rótulo en cualquier caso (no lo toqué: es vista
de la barra lateral, zona de `remotas`).

A favor de ⌘N = ventana: es lo que hacen Rex, Terminal, iTerm y Safari (⌘N ventana, ⌘T pestaña); la memoria muscular
de quien viene de ahí no crea proyectos por error; separa «otra terminal» de «organizar trabajo».
En contra: galgo es de una sola ventana (iced 0.13 con estado global; varias ventanas implican estado y foco por
ventana, y decidir qué espacio muestra cada una); trabajo grande para algo que ⌘T instantáneo ya resuelve casi entero.
Recomendación: rotular bien ⌘⇧N ya, y asignar ⌘N a ventana nueva solo cuando haya multiventana.

## Pruebas

`pestanas_tests` en main.rs (⌘T no crea proyecto, `cd` no mueve, títulos, cambiar/reordenar/cerrar, doble clic,
migración), `pestanas::tests`, `sidebar::tests`, `layout::tests::una_pestana_sigue_la_clave_de_sus_paneles` y en el
daemon `una_terminal_suelta_no_toma_el_workspace_del_repo`. Capturas: `scripts/capturas-pestanas.sh <salida>`.
