# Diseño: proyectos y vista de conversación

Aprobado por el usuario sobre la maqueta V3 (rama `maqueta-vista`, captura `7-v3-real-normal.png`). Reglas de la guía UX (skill ui-ux-pro-max) aplicadas a galgo. Se mantiene el tema cálido; sigue mandando [terminal primero](principio-terminal-primero.md).

## Qué es un proyecto

Un frente de trabajo con nombre. No es una carpeta ni un repo: varios proyectos pueden usar la misma carpeta. Crear uno pide solo el nombre; se abre en la carpeta del panel enfocado. Sin proyectos, galgo es una terminal normal y nada de esto aparece.

## Estructura, de arriba abajo

1. **Píldoras de proyecto** (alto 40): nombre y marca de estado (el más urgente de sus agentes).
2. **Fila del equipo** (alto 36): una entrada por agente, «papel · agente» (el agente más pequeño). Alineada con la columna. Se oculta si el proyecto tiene un solo panel.
3. **Aviso** (una línea): solo si quien te espera NO es el que estás viendo. Si son varios: el primero y «+2». Nunca se apilan.
4. **Terminal** en columna centrada de 96 columnas como máximo, margen mínimo 24, sin borde ni cabecera. Ventana estrecha: usa todo el ancho disponible. El PTY toma el tamaño de la columna y lo recupera al salir.

Sin caja de mensaje: se escribe en el campo del propio agente.

## Contraste (medido sobre BG, SIDEBAR y SELECTED)

- Todo texto de interfaz ≥ 4,5:1, también sobre la entrada seleccionada. Hoy fallan `DIM` (2,2), `MUTED` (3,5) y `FAILED` sobre selección (3,0).
- Marcas de estado (no texto) ≥ 3:1. Hoy falla `IDLE` (1,8).
- Texto secundario: `TEXT_SOFT`. Si hace falta un tercer nivel, aclarar `MUTED` hasta cumplir.
- Un test comprueba las razones de los tokens.

## El estado nunca solo por color

| Estado | Marca (dibujada, sin emoji) | Palabra |
|---|---|---|
| te espera | punto lleno | «te espera» |
| falló | aspa | «falló» |
| terminó, sin ver | visto | «terminó» |
| trabajando | anillo con punto | «trabajando» |
| en calma | anillo | (sin palabra) |
| sin datos | anillo punteado | «sin datos» al pasar el puntero |

Nunca se inventa un estado: sin hooks, «sin datos».

## Teclado

- ⌘1…⌘9: pestaña n-ésima de la barra de arriba (⌘9 la última), como en Rex y Safari. ⌥1…⌥9: proyecto n-ésimo de la barra lateral. Ver docs/pestanas.md.
- ⌘⇧N: nuevo proyecto (escribe el nombre en la barra). ⌘⇧A: menú «+ Agregar». Mayús+F10: menú contextual del panel enfocado.
- ⌘J: ir a quien te espera (rota si hay varios).
- Ctrl+Tab: volver al agente anterior. No usar ⌘0 (restablece el zoom).
- Cambiar de proyecto: ⌘⌥← / ⌘⌥→, y desde la paleta por nombre.
- Foco de teclado visible en píldoras y fila. Todo lo que hace el ratón se puede sin él.
- Después de cambiar de agente o proyecto, el teclado va a la terminal.

## Espacio y movimiento

Escala 4/8/12/16/24. Separación mínima de 8 entre elementos pulsables y alto pulsable ≥ 28. Sin animaciones salvo el cambio de color al pasar el puntero.

## Desbordes y vacíos

- Píldoras y fila del equipo: una sola línea. Lo que no cabe va a «+N», que abre la lista; el seleccionado y quien te espera siempre visibles.
- Nombre largo: se corta con «…» y se ve entero al pasar el puntero.
- Proyecto recién creado: una línea sobre el shell, «Escribe claude, opencode o pi para sumar un agente», que desaparece con la primera orden.

## Orden de construcción

1. Proyectos con nombre y esta vista, con agentes reales. ← ahora
2. Estados fiables y «quién me necesita». Pide permiso antes de tocar la configuración de cada agente.
3. Mosaico con resumen de las últimas líneas útiles.
4. Tareas entre agentes, dentro del proyecto.

## Cómo se usa (sin leer nada)

- **Crear un proyecto:** botón «+ Proyecto» en la barra (o ⌘⇧N). Se escribe el nombre ahí mismo; Enter crea el proyecto con una terminal en la carpeta del panel enfocado, y el foco va a ella. Esc cancela.
- **Añadir una terminal o un agente a un proyecto:** «+ Agregar ▾» al final de la fila del equipo (o ⌘⇧A). Ofrece Terminal (⌘T), y Claude, OpenCode y PI solo si están instalados según el PATH del daemon (`galgo programas`). El agente arranca dentro de un shell: al salir, queda la terminal. Nunca se responden diálogos de confianza ni de permisos: los responde la persona.
- **Menú contextual** (clic derecho en una entrada del equipo o en una pestaña, o Mayús+F10 sobre el panel enfocado): Renombrar (cambia el papel que se muestra), Mover a un proyecto (mueve su pestaña), Cerrar panel.
- **«+» de la barra:** nueva pestaña solo cuando no hay proyecto. Dentro de un proyecto, lo sustituye «+ Agregar».

## Decisiones tomadas al construirlo

- La fila del equipo se ve siempre dentro de un proyecto, también con un solo panel.
- En la vista de proyecto se ve un panel cada vez: los splits de cada pestaña se conservan, y vuelven al salir del proyecto.
- Un agente orquestado no cambia de proyecto (su delegación es de su proyecto); el daemon lo rechaza y no se mueve nada del lote.
- Un proyecto con resultados sin leer no se cierra: se avisa, porque el daemon no quita esos paneles sin descartarlos.
- «Renombrar» de un panel cambia su papel (`papel · agente`), no el nombre del programa ni el del panel del daemon.
- Foco de teclado: el panel enfocado recibe las teclas; el proyecto y el panel enfocados llevan borde o línea de acento. No hay navegación con Tab entre píldoras.
