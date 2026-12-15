# Pruebas de UX/UI antes de instalar

Se pasa **entera** tras cualquier cambio, no solo la parte tocada. En daemon aislado y ventana real, con el shell y el prompt de uso diario (zsh con powerlevel10k). Se mira cada captura. Si un punto no se puede probar, se anota y no se da por hecho. Si uno falla, no se instala.

## El terminal (lo primero)
- [ ] Abrir galgo: un solo prompt, limpio, sin líneas duplicadas.
- [ ] Terminal nueva (⌘T, «+», «+ Agregar»): igual.
- [ ] Cambiar el ancho de la ventana varias veces seguidas: un solo prompt; el historial no se pierde ni se repite.
- [ ] Pantalla completa y volver.
- [ ] Split a la derecha y abajo; cerrar uno.
- [ ] Salida larga (`ls -la`, `git log`): se lee, se desplaza, se selecciona y se copia.
- [ ] vim, less: abrir, redimensionar, salir.
- [ ] claude: abrir, preguntar, redimensionar, salir.
- [ ] Acentos y ñ; pegar varias líneas.

## Pestañas
- [ ] ⌘T desde galgo y desde una aparte: pestaña aparte nueva, vacía, sin barra lateral; ⌘1 vuelve a galgo; ⌘⇧T reabre la cerrada.
- [ ] «! n» en galgo estando en una aparte; ⌘⇧J ida y vuelta.
- [ ] Llevar una aparte a un workspace y sacar un agente a pestaña (menú y arrastre): el proceso sigue.
- [ ] Cambiar, renombrar, cerrar (⌘W y ✕), cerrar la última.
- [ ] Cerrar y abrir galgo; `galgo stop` y abrir: vuelve a lo mismo y el foco queda en algo vivo.

## Proyectos
- [ ] Crear (botón y ⌘⇧N), cancelar con Esc, nombre vacío, nombre largo.
- [ ] Agregar Terminal, Claude, OpenCode y PI.
- [ ] Cambiar de proyecto y de agente (ratón y teclado).
- [ ] Renombrar papel, mover pestaña, cerrar agente, cerrar proyecto.
- [ ] Ventana estrecha: nada se corta ni se solapa.

## Quién me necesita
- [ ] Cmd+Shift+I abre la vista (Cmd+Shift+J va directo al agente que te necesita y vuelve); la paleta y el indicador «N te esperan» la abren también (el indicador solo sale si N > 0).
- [ ] TE ESPERAN: primero quien pide una decisión, luego el que falló, luego el que terminó sin ver; cada fila con su forma, su palabra, proyecto y «hace N min».
- [ ] TRABAJANDO aparte; EN CALMA solo como recuento; «sin datos: N» para los agentes sin hooks.
- [ ] ↑ ↓ eligen, Enter va a ese agente (cambia de proyecto si hace falta), clic igual, Esc cierra; mientras está abierta nada se escribe en el terminal.
- [ ] Ventana estrecha: nada se corta ni se solapa.
- [ ] Sin proyectos creados: funciona; sin nadie que espere: «Nadie te espera.».

## Aspecto
- [ ] Alineación y márgenes en ventana normal, estrecha y a pantalla completa.
- [ ] Ningún carácter roto en la interfaz.
- [ ] Textos legibles, sin jerga; cada botón se entiende sin explicación.
