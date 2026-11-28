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

- ⌘1…⌘9: agente del proyecto (si no hay proyectos, conservan su función actual).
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
