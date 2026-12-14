# Barra lateral densa y riel compacto

Lo que fallaba (capturas de la persona, 5 proyectos y ~18 agentes): cada fila repetía el programa («shell-2 · claude» y
«claude» a la derecha), los nombres se cortaban por la mitad, todos los puntos eran grises, la barra de desplazamiento
tapaba el texto y cabía menos de la mitad. El riel de 56 px solo tenía iniciales (dos «I» indistinguibles) y ningún
agente: con la barra pequeña no se podía trabajar.

## Ancha (`barra::fila_agente`, `barra::cabecera`)

- Una fila por agente: insignia redonda de su programa (✳ claude, π pi, {} opencode, ◎ codex, >_ terminal) con la marca
  de su estado en la esquina, y el nombre entero (con «…» solo si de verdad no cabe). El programa sale una sola vez.
- Estado por forma, no solo por color: ! te necesita, ● trabajando, ✓ terminó, × falló, ? sin datos (agente sin hooks:
  no se inventa), sin marca = libre. Sale de `proyecto::marca`, la misma que usa el resto de la app.
- Segunda línea tenue «estado · tarea» (`galgo title`): siempre en las urgentes (te necesita, falló) y en la enfocada
  con tarea; en todas si caben (`barra::holgado`). Tooltip con nombre, programa, estado, tarea y carpeta.
- Cabecera de proyecto ligera: ▾, nombre, conteo tenue y «! n» si alguien te necesita. «+» (otra terminal en su
  carpeta) aparece al pasar el puntero; ya no ocupa una fila. Los proyectos nacen desplegados; plegar es elección tuya.
- Barra de desplazamiento de 4 px que solo aparece con el puntero, con 6 px de hueco: no tapa texto.
- 18 agentes en 5 proyectos caben en una ventana de 900 px de alto (test `dieciocho_agentes_caben_a_900`).

## Compacta (`barra::riel`, ventanas de ≤ 900 px de ancho o Ajustes > Riel)

- Por proyecto, siglas distintas entre sí (`barra::siglas`: «inv-stock» → IS, «nexo» → Ne, «inventia» e «infra» → In e
  If; Terminales → ›_), con «!» si alguien espera. Plegado: el conteo en la esquina.
- Debajo, una insignia por agente con la marca de su estado; la enfocada con anillo del acento. Clic va al agente, clic
  derecho abre su menú, tooltip con nombre, estado y tarea.
- Se mantiene: clic en el proyecto pliega/enfoca, clic derecho «Cerrar proyecto», «+» nuevo proyecto y la cuota.

Capturas: `scripts/capturas-barra.sh <salida>` (18 agentes falsos con hooks, ancha y compacta, tema por defecto y claro).
