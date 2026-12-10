# La terminal vacía («cargando»): causa, arreglo y cifras

Medido con `scripts/pantalla.sh` (daemon y GUI de pruebas aislados; 6 paneles en 3 proyectos, dos de ellos proyectos
con nombre como «Inventia»). «ms» = desde enfocar el panel (o abrir la app) hasta la primera vista con su texto; «hueco»
= el tiempo más largo que se dibujó la terminal vacía (`chrome::vacio_terminal`). Un fotograma a 60 Hz son 16,7 ms.

| Caso | Antes: ms hasta ver texto (máx.) | Después |
|---|---:|---:|
| Abrir la app con paneles existentes | 182 | **13** |
| Cambiar de panel ya visto (mismo proyecto) | 0,4 | 0,6 |
| Cambiar de proyecto | 183 | **0,6** |
| Enfocar por primera vez un panel no mostrado | 183 | **0,2** |
| Panel recién creado y enfocado | 164 (hueco 182) | **0,2** |
| Reiniciar el daemon con la GUI abierta (hueco) | 205 | **0** |
| Cambiar de panel tras el reinicio | 188 | **0,2** |
| Se queda vacía para siempre | no en estos casos; sí si el panel nunca recibía tamaño (test) | nunca |

## Causa

1. Una pantalla completa del panel enfocado se tiraba mientras su tamaño no hubiera «salido» (`tamano_enviado`), para no
   pintar un fotograma a 140×40. El tamaño de un panel no visto espera 150 ms de asentado más un tic: ~180 ms de
   terminal vacía cada vez que se enfocaba un panel que la GUI aún no había mostrado (otro proyecto, panel nuevo, tras un
   reinicio). Si el panel no recibía nunca tamaño (no estaba en la pestaña visible de su clave), **todas** sus pantallas
   se tiraban: vacía para siempre.
2. Solo se guardaba la pantalla de los paneles ya vistos: el primer cambio a cualquier otro pasaba por 1.
3. Tras un reinicio del daemon los paneles vuelven con otros ids: ninguna pantalla guardada, y el foco que llegaba por
   `foco_inicial` no cargaba nada hasta la primera vista empujada.

## Arreglo (`crates/galgo-gui/src/main.rs`)

- `revisar_tamano`: una pantalla solo se descarta si llega a un tamaño distinto del que la GUI le da y ese tamaño aún
  no ha salido; entonces el `Resize` y una lectura nueva salen en la misma tarea, en orden (sin asentado). Sin tamaño que
  darle, o con el suyo, se pinta al momento. Si un panel no tiene el tamaño que se le envió (daemon nuevo), se reenvía.
- `precargar`: en cada listado se pide la pantalla de cada panel vivo de la barra lateral que no se ve (como mucho cada
  3 s por panel, con `since`: si no cambió, la respuesta son unos bytes). Enfocarlo la muestra al instante.
- Reconexión (`DaemonReconectado` de la suscripción de estado, o socket nuevo): se olvidan tamaños y generaciones y se
  pide todo. Los paneles que vuelven con otro id heredan por nombre su última pantalla (`heredar_pantallas`), y el foco
  se queda en el mismo panel.
- Un foco que llega por cierre, arranque o reinicio muestra su pantalla guardada y pide la suya en el acto.

Tests (fallan antes, pasan después): `la_pantalla_provisional_no_se_pinta_y_su_tamano_sale_ya`,
`un_panel_sin_tamano_que_darle_no_se_queda_vacio`, `un_panel_que_ya_tiene_su_tamano_se_pinta_al_enfocarlo`,
`la_barra_lateral_precarga_las_pantallas_de_los_paneles`, `tras_un_reinicio_el_panel_que_vuelve_se_ve_con_su_ultima_pantalla`,
`al_reconectar_con_el_daemon_se_invalida_y_se_pide_todo`.

Tras un reinicio, lo que se ve durante unos milisegundos es la última pantalla del panel anterior (la del shell que
murió), hasta que llega la del relanzado. Es deliberado: mejor que un hueco.
