# Pestañas: galgo y pestañas aparte (como Rex con herdr dentro)

## Varias pestañas galgo (diciembre 2026)

La persona: «si hago ⌘T se crea otra terminal, pero quiero allí crear otra cosa como galgo, otro apartado así».

```
● ● ●  [◆ trabajo] [◆ personal ! 1] [>_ zsh ~] [+]
⌘T   → terminal aparte limpia (como antes)
⌘⌥T → pestaña galgo nueva, vacía: «Crea tu primer workspace»
Clic derecho en el «+»:  Terminal nueva ⌘T  /  Pestaña galgo nueva ⌘⌥T
```

- **Cada pestaña galgo tiene sus propios workspaces y agentes**: su barra lateral solo enseña los suyos, ⌥1…⌥9 van a
  los workspaces de la que se ve y lo que se crea estando en ella (⌘⇧N, «Llevar a un workspace nuevo») va a ella. Un
  workspace vive en una sola pestaña galgo (`galgos.rs`, `App::galgo_de`); el daemon no sabe nada de pestañas: solo
  cambia dónde se ve.
- **Fila de arriba**: primero las pestañas galgo, en su orden, y luego las aparte. ⌘1…⌘9 y ⌘[ ⌘] las recorren así.
  Ir a una pestaña galgo vuelve a su último panel enfocado.
- **Crear**: ⌘⌥T, «Pestaña galgo nueva» en el menú del «+» (clic derecho) o en ⌘K. Nace vacía, con un estado claro
  («Crea tu primer workspace», botón ⌘⇧N, y cómo traer uno de otra pestaña). Nombre por defecto «galgo 2», «galgo 3»…
  En el estado vacío no hay panel a la vista: lo que se escribe no llega a ninguno, y ⌘W cierra la pestaña.
- **Renombrar**: doble clic en la pastilla, o clic derecho → Renombrar…, con el mismo campo que los workspaces
  (`edicion.rs`). Vacío o repetido entre pestañas galgo: aviso y sigue editando. Icono ◆ en todas.
- **Cerrar**: × al pasar el puntero, clic derecho → «Cerrar pestaña galgo (n vivos)» o ⌘K. Sin paneles se cierra sin
  preguntar. Con paneles pide confirmar y dice cuántos agentes siguen vivos, qué workspaces se cierran y que para
  conservarlos hay que moverlos antes (Enter cierra, Esc cancela). Elegido frente a «no se puede cerrar con agentes
  vivos» porque es el mismo gesto que cerrar un proyecto con paneles vivos, que ya se conoce, y no obliga a vaciarla a
  mano. La primera pestaña nunca se borra: si es la única y queda sin workspaces, se oculta (como antes, quien no
  orquesta agentes ve un terminal como Rex).
- **Con varias**: «! n» va en la pestaña galgo que tiene al agente que te necesita (no en la que miras). **⌘⇧J** va a
  ese agente en la pestaña galgo que sea, y ⌘⇧J otra vez vuelve. «Llevar a un workspace…» (clic derecho en una aparte o
  en un agente) lista los workspaces agrupados por pestaña galgo («Llevar a «nexo» · en «trabajo»»), y «un workspace
  nuevo» pregunta en cuál («Llevar a un workspace nuevo en «personal»»). ⌘⇧T, sacar a pestaña y los arrastres de
  agentes siguen igual.
- **Mover un workspace entre pestañas galgo**: clic derecho en su cabecera → «Mover a la pestaña «X»» o «Mover a una
  pestaña galgo nueva»; o arrastrar la cabecera y soltarla sobre la pastilla de arriba (se realza; el fantasma dice
  «→ pestaña «X»»). Los agentes siguen igual. Si tenía el foco, la vista se queda en la pestaña de antes. Arrastrando un
  agente, pasar por encima de otra pestaña galgo cambia la barra lateral a la de esa pestaña para soltarlo en uno de sus
  workspaces (barato: la misma barra lateral, con otra pestaña).
- **Recordar al reiniciar**: gui-prefs `pestanas_galgo` guarda el orden y los nombres de las pestañas, qué workspace
  va en cuál y si la única vacía se ve. **Migración**: sin esa clave (estado de main), todo va a la primera pestaña,
  «galgo», sin perder nada.

Pruebas: `galgos::tests::*` (migración, la única vacía, quitar) y `varias_galgo_tests::*` en main.rs (⌘⌥T crea una
vacía y ⌘T sigue creando terminal, renombrar, cerrar con y sin agentes, migración y recordar al reiniciar, ⌘⇧J entre
pestañas, ⌘1… con galgos y aparte, «Llevar a» agrupado, arrastrar un workspace a otra pestaña, ciclo en la barra
inferior). Recorrido y capturas: `scripts/capturas-galgos.sh <salida>`.

### El título del ciclo encima de la terminal (arreglado)

En la captura de la persona se leían dos textos encimados arriba del panel de un claude: la primera línea del terminal
y «shell-4 · vuelta 1/30 · turno de programmer». Era la línea del ciclo del jefe (`aviso_ciclo`), que se apilaba sin
fondo sobre el área del terminal cuando el proyecto enfocado iteraba. Ahora va en la barra inferior, a la derecha (con
Seguir y Parar si está en pausa), y la barra se muestra mientras haya ciclo; nada se dibuja encima de la terminal.
`capturas-galgos.sh` lo reproduce con un jefe y un worker reales del daemon (el worker entrega un resultado y el daemon
cuenta la vuelta) y, con `GUI_ANTES=<galgo-gui de main>`, captura también el antes.

## Pestañas aparte (diciembre 2026, reemplaza a «pestañas globales»)

La persona lo explicó así: ⌘T no debe crear nada dentro del workspace en que está, sino «una terminal nueva completa,
vacía», como cuando usa herdr dentro de Rex y ⌘T abre otra pestaña independiente de herdr. No todo el mundo usa galgo
para orquestar agentes.

```
● ● ●  [◆ galgo  ! 1] [>_ zsh ~/dev] [>_ zsh ~] [+]
```

- **La fila de arriba = pestañas de la ventana.** La primera es **«◆ galgo»**: toda la orquestación tal como era (barra
  lateral de workspaces con sus agentes y el panel del agente elegido). Siempre la primera, ⌘W no la cierra, y **no
  aparece si no hay ningún workspace** (galgo se usa entonces como una terminal sin más). Elegir un workspace o un
  agente en la barra lateral cambia lo que hay dentro de galgo; la fila no se mueve.
- **Pestañas aparte**: terminal completa, sin barra lateral, con sus propios splits (⌘D, ⌘⇧D, ⌘W). No son de ningún
  workspace y no salen en la barra lateral. **Se quitó el grupo «Terminales»** de la barra lateral: las terminales
  sueltas son ahora estas pestañas.
- **Varias «pestañas» dentro de un workspace**: no hay segunda fila. Cada workspace es una lista en la barra lateral
  (como herdr); así nada compite con la fila de arriba, y la barra lateral ya dice el estado de cada agente, cosa que
  una fila de pestañas no cabría.
- **Splits dentro de un workspace**: un agente solo se ve en su columna centrada; con ⌘D (o ⌘⇧D), o soltando un agente
  sobre el área de paneles, el workspace muestra el split con todos a la vez (cada panel con su cabecera; ⌘W cierra
  uno, ⌘⌥flechas mueve el foco). Elegir en la barra lateral un agente que está en un split lo enfoca sin deshacerlo;
  elegir uno que está solo lo muestra en columna, y volver al del split lo muestra entero. Mover a otro workspace o
  sacar a pestaña un agente de un split lo saca solo: los demás se quedan.
- **⌘T / «+»**: pestaña aparte nueva al final, enfocada, vacía, en la carpeta del panel enfocado (o ~). Siempre,
  también desde galgo. Título estilo Rex («zsh ~/ruta», recortado por la izquierda).
- **Atajos**: ⌘1 = galgo, ⌘2… las aparte (⌘9 la última), ⌘[ ⌘] anterior/siguiente (dan la vuelta). Dentro de galgo,
  ⌥1…⌥9 = workspace n. ⌘⇧N y «+ terminal» del workspace siguen creando dentro de galgo.
- **Aviso y salto**: si un agente de galgo te necesita mientras estás en una aparte, la pastilla galgo muestra «! n».
  **⌘⇧J** va a ese agente (galgo + workspace + panel) y ⌘⇧J otra vez vuelve adonde estabas. «Quién me necesita»,
  que usaba ⌘⇧J, pasa a **⌘⇧I**.
- **Mover sin matar el proceso** (el daemon cambia el workspace del mismo panel, `SetWorkspace` con
  `sin_proyecto`): clic derecho en una aparte → «Llevar a «X»» o «Llevar a un workspace nuevo» (con el nombre de su
  carpeta); en un agente de galgo → «Mover a «X»» o «Sacar a pestaña». También en la paleta ⌘K.
- **Arrastrar y soltar**: en la barra lateral (ancha y compacta) un agente se arrastra para reordenarlo (línea de
  inserción) o soltarlo en otro workspace (cabecera realzada); a la fila de arriba = «Sacar a pestaña» (aparece el
  hueco «Sacar a pestaña»); una pestaña aparte arrastrada fuera de la fila hasta un workspace = «Llevar a». Fantasma
  bajo el puntero con el destino («→ nexo», «→ pestaña aparte»), umbral de 5 px para no confundir con un clic, Esc
  cancela. El orden dentro del workspace se guarda (pref `orden_agentes`). Un agente soltado **sobre el área de
  paneles** queda en un split junto al panel de debajo, del lado más cercano (izquierda, derecha, arriba, abajo; la
  mitad donde caería se realza); si era de otro workspace o una pestaña aparte, primero se mueve (el proceso sigue).
- **Aviso «te está preguntando algo»**: va en la barra inferior, en su propio sitio, junto con «X necesita tu
  decisión +n» (clic va a él). Nada se dibuja encima de la terminal y la terminal no cambia de tamaño cuando aparece o
  se va (redibujaría el diálogo del agente). Si la barra inferior está oculta, se muestra mientras haya aviso.
- **Reabrir y recordar**: ⌘⇧T reabre la última aparte cerrada (shell nueva en su carpeta). Las aparte (orden,
  carpeta, splits) vuelven al cerrar y abrir galgo, como los workspaces.
- **Agentes lanzados a mano**: si en una aparte se lanza claude/opencode/pi/codex, la pestaña lleva su insignia y
  estado y se titula por el agente («claude ~/dev»); abajo a la derecha se ofrece, una vez y sin bloquear,
  «Llevar a un workspace…» (× lo descarta). No se ofrece a un agente que la persona acaba de sacar.
- **Migración** desde la fila global: los agentes de proyectos vuelven a su workspace dentro de galgo (también si
  compartían un split con una terminal suelta: `Layouts::separar_mezcladas`); las sueltas quedan como pestañas aparte,
  en su orden. Ningún panel se pierde. Se quitaron la barrita de color de proyecto en las pestañas y la migración a
  la fila global.

Pruebas: `aparte_tests::*` (⌘T desde galgo y desde una aparte, la fila no cambia al elegir workspace, sin workspaces
no hay galgo, ⌘⇧J ida y vuelta, sacar/llevar conserva el panel, ⌘⇧T, oferta una vez, migración, las aparte vuelven
al reiniciar, arrastres, splits dentro de un workspace, soltar sobre un panel, aviso en la barra inferior) y
`layout::tests::colocar_y_separar` y `mover_de_proyecto_cambia_el_workspace` en el daemon. Recorrido y capturas:
`scripts/capturas-aparte.sh <salida>`.

## Historia: pestañas globales (reemplazado)


Antes cada proyecto tenía su propia fila de pestañas y elegir otro proyecto en la barra lateral cambiaba la fila; ⌘T
abría la pestaña en el proyecto del panel enfocado. Ahora, como en Rex:

- **Una sola fila para toda la ventana** (clave de layout `""` para todo). Elegir un proyecto o un agente en la barra
  lateral no cambia la fila: enfoca la pestaña de ese agente. La barra lateral es solo una vista que agrupa.
- **⌘T y «+»**: pestaña nueva al final, enfocada, **sin proyecto** (aunque el foco esté en un agente de un proyecto),
  en la carpeta del panel enfocado o ~. Aparece en «Terminales». La fila se desplaza para mostrarla.
- Los agentes que crea un proyecto (orquestación, «+ terminal», ⌘⇧N) también son pestañas de la fila; solo llevan la
  etiqueta del proyecto. En la pestaña, una **barrita del color del proyecto** (el mismo color que su cabecera en la
  barra lateral; los colores salen de la paleta ANSI del tema) y la insignia de programa + estado de la barra lateral.
  Al pasar el puntero, la × ocupa el sitio de la insignia (el título no pierde ancho).
- **Título de una terminal sin agente, estilo Rex**: programa + ruta con ~ («zsh ~/Development/inventia»), recortada
  por la izquierda por carpetas enteras («zsh …/inventia»); nunca solo el nombre de la carpeta, que se confundiría con
  un proyecto del mismo nombre. Las pestañas sueltas no llevan barrita de color. El globo de cada pestaña junta el
  nombre de la barra lateral y el título («shell-2 · zsh ~/Development/inventia») y dice su proyecto o «sin proyecto
  (Terminales)».
- ⌘D divide dentro de la pestaña; ⌘W cierra el panel y la pestaña si era el último. **⌘1…⌘9** van a la pestaña n de
  la fila global (⌘9 la última); ⌘[ ⌘] anterior/siguiente.
- **⌥1…⌥9 se mantiene**: primera pestaña del proyecto n de la barra lateral. No confunde (⌘ = posición en la fila,
  ⌥ = proyecto) y es la única forma de saltar a un proyecto sin ratón.
- Las acciones de proyecto (⌘⇧W cerrar proyecto, ⌘⇧A agregar agente, retomar, equipo) usan el proyecto del panel
  enfocado (`proyecto::activa` / `ws_de_foco`). Ya no hay vista especial de proyecto.
- **Muchas pestañas (20+)**: se encogen como en Safari hasta 150 px (lo justo para «zsh …/carpeta») y, si aun así no caben, «‹ n» / «n ›» a los lados dicen cuántas quedan fuera; un clic va a la vecina oculta,
  y la activa siempre está a la vista (por eso una pestaña nueva se ve al instante). Elegido frente a un scroll
  horizontal libre porque en una barra de título no hay rueda horizontal cómoda en un ratón normal, el scroll puede
  dejar la activa fuera de la vista, y los contadores dicen cuánto hay sin ocupar espacio; ⌘1…9, ⌘[ ⌘] y la barra
  lateral llegan a cualquiera.
- **Migración**: al restaurar, las filas guardadas por proyecto (versiones anteriores) se unen en la fila global sin
  perder ninguna (`Layouts::unir_en_global`): primero las de cada proyecto, en el orden de la barra lateral, y al final
  las de Terminales; la que tenía el foco queda activa. Los proyectos, que ya no tienen fila propia, se guardan aparte
  (sin pestañas) en gui-prefs, para que no se pierdan al reiniciar.

Pruebas: `pestanas_tests::cmd_t_no_crea_proyecto`, `la_fila_no_cambia_al_elegir_proyecto`,
`los_proyectos_automaticos_no_se_pierden`, `layout::tests::las_pestanas_por_proyecto_pasan_a_la_fila_global`,
`workspace::tests_m3::un_proyecto_sin_fila_propia_se_guarda`. Recorrido y capturas:
`scripts/capturas-globales.sh <salida>` (ya retirado) (18 agentes en 5 proyectos con la disposición antigua por proyecto; vuelca la
fila a cada paso).

Lo que sigue describe el paso anterior (⌘T sin crear proyectos); donde diga «espacio del panel enfocado», hoy es la
fila global.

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
