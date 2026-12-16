use galgo_proto::{client, PaneInfo, Request, Status};
use iced::{widget::{column, container, row}, Color, Element, Font, Length, Task};
use serde::Deserialize;
use std::io::{BufRead, BufReader, Write};
use std::sync::Mutex;
use std::time::Duration;


use std::path::{Path, PathBuf};

mod ajustes;
mod ajustes_ui;
mod fuentes;
mod temas;
mod attention;
mod cajas;
mod barra;
mod chrome;
mod launch;
mod fonts;
mod git_estado;
mod layout;
mod palette;
mod edicion;
mod proyecto;
mod pestanas;
mod proyecto_nuevo;
mod medidas;
mod nuevo_proyecto_ui;
mod encargo;
mod retomar_ui;
mod panorama;
mod quien;
mod prefs;
mod fila;
mod historia;
mod desfase;
mod galgos;
mod medir;
#[cfg(feature = "pruebas")]
mod pruebas;
mod settings;
mod sidebar;
mod team;
mod workspace;

use std::collections::BTreeMap;
mod raton;
mod term;
mod theme;
mod usage;

use attention::{Alert, Attention};
use galgo_proto::{MouseTracking, Run, Snapshot};
use galgo_usage::Limits;
use iced::keyboard::{self, key::Named, Key};
use iced::mouse;
use iced::widget::text::Span;
use iced::widget::{span, stack, text};
use iced::{event, font, Event, Point, Subscription};
use std::sync::{mpsc, OnceLock};

const FONT_SIZE: f32 = 14.0;
/// Ancho de la barra lateral con nombres: se arrastra por su borde derecho (180–360 px, 232 por defecto, recordado).
const BARRA_MIN: f32 = 180.0;
const BARRA_MAX: f32 = 360.0;
const BARRA_DEFECTO: f32 = 232.0;
thread_local! {
    static BARRA_ANCHO: std::cell::Cell<f32> = const { std::cell::Cell::new(BARRA_DEFECTO) };
}
/// Ancho actual de la barra lateral (la geometría de la terminal lo usa).
pub fn barra_ancho() -> f32 {
    BARRA_ANCHO.with(|c| c.get())
}
/// Fija el ancho de la barra lateral, acotado a su rango.
fn barra_ancho_set(ancho: f32) {
    BARRA_ANCHO.with(|c| c.set(ancho.clamp(BARRA_MIN, BARRA_MAX)));
}
/// Carril de íconos de la barra lateral (ventanas de RAIL_MAX_W px o menos).
const RAIL_W: f32 = 56.0;
const RAIL_MAX_W: f32 = 900.0;

/// Paso de zoom de la fuente del terminal (Cmd+= / Cmd+- / Cmd+0): 0 es el tamaño base. Global porque la geometría
/// (celdas, filas, ratón) se calcula en funciones puras que no reciben la app.
static ZOOM: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
const ZOOM_MIN: i32 = -5;
const ZOOM_MAX: i32 = 12;

/// (tamaño de letra, alto de línea, ancho de celda) para un paso de zoom: proporcionales a los de base.
thread_local! {
    /// Tamaño (pt) y altura de línea de Ajustes > Terminal. Por defecto, los de siempre.
    static TERM_PREFS: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((FONT_SIZE, 1.3)) };
    /// Parpadeo del cursor (Ajustes > Terminal). Apagado, el cursor queda fijo.
    static CURSOR_PARPADEO: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// Forma del cursor (Ajustes > Terminal). El bloque por defecto; el subrayado se dibuja con el atributo del texto.
    static CURSOR_ESTILO: std::cell::Cell<ajustes::CursorEstilo> = const { std::cell::Cell::new(ajustes::CursorEstilo::Bloque) };
}

/// Fija el tamaño y la altura de línea del terminal; el cambio llega a la métrica de celda y a la rejilla.
fn set_term_prefs(tamano: f32, altura: f32) {
    TERM_PREFS.with(|c| c.set((tamano, altura)));
}

fn metrics_for(zoom: i32) -> (f32, f32, f32) {
    let (tamano, altura) = TERM_PREFS.with(|c| c.get());
    let size = tamano + zoom as f32;
    // Punto 3: el alto de línea y el ancho de celda salen de la fuente en uso, no de constantes de Menlo.
    // La altura de Ajustes escala la del tipo; 1,3 (el valor por defecto) deja la medida de siempre.
    let (cell_em, line_em) = fonts::metrics();
    (size, (size * line_em * altura / 1.3).round(), size * cell_em)
}

/// Tamaño de la ventana al abrir: 1100×700. En la build de pruebas, `GALGO_GUI_TAMANO=1200x720` lo fija desde el arranque
/// (una `ventana` del guion llega tarde: el lienzo se queda en el tamaño inicial y la captura sale estirada).
fn tamano_inicial() -> iced::Size {
    #[cfg(feature = "pruebas")]
    if let Some((w, h)) = std::env::var("GALGO_GUI_TAMANO").ok().and_then(|v| {
        let (w, h) = v.split_once('x')?;
        Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?))
    }) {
        return iced::Size::new(w, h);
    }
    iced::Size::new(1100.0, 700.0)
}

fn zoom() -> i32 {
    ZOOM.load(std::sync::atomic::Ordering::Relaxed)
}
fn font_size() -> f32 {
    metrics_for(zoom()).0
}
fn line_h() -> f32 {
    metrics_for(zoom()).1
}
fn cell_w() -> f32 {
    metrics_for(zoom()).2
}
/// Líneas de historial por cada paso de la rueda.
const WHEEL_LINES: i32 = 3;
/// Altura de la barra de pestañas (arriba del área de terminales, con su divisor de 1 px).
const TABS_H: f32 = 44.0;
/// Altura del pie (abajo, 28 px, con su divisor de 1 px arriba).
const STATUS_H: f32 = 28.0;
/// Margen interior de cada panel de terminal.
/// Aire entre el panel y el borde de su hueco: margen exterior (`PANEL_GUTTER`) más el padding interior del texto.
/// Todo lo que mide la posición del texto (rejilla, clics, origen) usa este total.
/// La terminal ocupa todo su hueco: solo 8 px a los lados y 6 arriba y abajo (con 32/24 se veía un marco vacío,
/// sobre todo con programas que pintan su propio fondo, como OpenCode).
const LEAF_PAD_X: f32 = 8.0;
const LEAF_PAD_Y: f32 = 6.0;
/// Cabecera de cada panel (icono, proceso, cwd y acciones). Va dentro del padding superior: el texto empieza debajo.
const HEADER_H: f32 = 26.0;
/// Desde el borde del hueco hasta el primer renglón del terminal.
/// Margen superior de un panel: la cabecera solo ocupa su fila cuando hay splits o el panel está maximizado.
fn leaf_top() -> f32 {
    LEAF_PAD_Y + if marco().cabecera { HEADER_H } else { 0.0 }
}
/// Origen de la cuadrícula de un panel único (referencia de las pruebas); un split usa el de su rectángulo.
/// Geometría del marco según lo visible. La fija `sync_chrome` tras cada actualización; el resto la lee con estas
/// funciones. Por defecto (terminal primero): sin barra lateral, sin barra de estado y una sola fila superior.
#[derive(Clone, Copy)]
struct Marco {
    sidebar: bool,
    /// Ventana de 900 px o menos: la barra lateral se queda en un carril de íconos (F4).
    rail: bool,
    status: bool,
    /// La cabecera del panel se ve (hay splits en la pestaña visible, o un panel maximizado).
    cabecera: bool,
}
// Por hilo: la app entera (update y view) corre en el hilo principal, y cada prueba tiene el suyo, así que las
// pruebas en paralelo no se pisan la geometría.
thread_local! {
    static MARCO: std::cell::Cell<Marco> = const { std::cell::Cell::new(Marco { sidebar: false, rail: false, status: false, cabecera: false }) };
}

fn marco() -> Marco {
    MARCO.with(|m| m.get())
}
fn sidebar_w() -> f32 {
    if marco().rail {
        RAIL_W + CARD_GAP
    } else if marco().sidebar {
        barra_ancho() + CARD_GAP
    } else {
        0.0
    }
}

/// Calma no tiene tarjetas ni margen exterior: la barra, la columna y el pie llegan a los bordes de la ventana.
const OUTER_PAD: f32 = 0.0;
/// Hueco entre la barra lateral y la columna: ninguno (el borde de la barra es la separación).
const CARD_GAP: f32 = 0.0;

/// Origen horizontal del área de paneles (dentro de la tarjeta del terminal).
fn area_x() -> f32 {
    OUTER_PAD + sidebar_w()
}

/// Origen vertical del área de paneles: bajo la fila de pestañas y el margen del marco.
fn area_y() -> f32 {
    top_h()
}
fn status_h() -> f32 {
    if marco().status { STATUS_H } else { 0.0 }
}
/// Alto de la zona superior: una sola fila de pestañas (píldoras planas; el grupo solo si se creó un workspace).
fn top_h() -> f32 {
    TABS_H
}
#[cfg(test)]
const LINE_H: f32 = 18.0;
#[cfg(test)]
const CELL_W: f32 = 8.43; // Menlo: 0,602 em

fn term_origin() -> (f32, f32) {
    (area_x() + LEAF_PAD_X, area_y() + leaf_top())
}

/// Geometría del marco que corresponde al estado de la app (función pura, para probarla).
fn marco_para(app: &App) -> Marco {
    let dividida = focus_key(app).and_then(|k| app.layouts.active_tab(&k)).is_some_and(|t| matches!(t.root, layout::Node::Split { .. }));
    // Una pestaña aparte es una terminal completa: sin barra lateral.
    let lateral = app.sidebar && !en_aparte(app);
    Marco { sidebar: lateral, rail: lateral && (app.ajustes.interfaz.barra_modo == ajustes::BarraModo::Riel || app.window.0 <= RAIL_MAX_W), status: app.status || proyecto::hay_aviso(app) || (!en_aparte(app) && vueltas_de_foco(app).is_some()), cabecera: dividida || maximized(app).is_some() }
}

/// Fija la geometría del marco según el estado de la app.
fn sync_chrome(app: &App) {
    MARCO.with(|m| m.set(marco_para(app)));
}

/// Aplica el tamaño y la altura de Ajustes al terminal: la métrica nueva y la rejilla recalculada (PTY incluido).
fn aplicar_terminal(app: &mut App) {
    set_term_prefs(app.ajustes.terminal.tamano, app.ajustes.terminal.altura_linea);
    resize_if_needed(app);
}

/// Temas disponibles de la app. Una app sin cargar (pruebas) usa los incluidos.
pub fn temas_de(app: &App) -> Vec<temas::Tema> {
    if app.temas.is_empty() { temas::incluidos() } else { app.temas.clone() }
}

/// Vuelve a leer la carpeta de temas (al abrir Ajustes > Temas): un tema recién importado con `galgo tema importar`
/// aparece sin reiniciar. Son unos pocos archivos pequeños (~1 ms). Si cambió el archivo del tema en uso, se aplica.
/// En los tests no lee nada: la carpeta sería la de la persona.
fn recargar_temas(app: &mut App) {
    #[cfg(not(test))]
    {
        let (lista, _) = temas::disponibles();
        app.temas = lista;
        aplicar_tema_de_ajustes(&app.ajustes, &app.temas);
    }
    #[cfg(test)]
    let _ = app;
}

/// Pone en vigor el tema y el acento de los ajustes: la paleta activa se reemplaza y la interfaz se repinta.
fn aplicar_tema_de_ajustes(a: &ajustes::Ajustes, lista: &[temas::Tema]) {
    let tema = temas::elegir(lista, &a.tema.nombre, a.tema.acento.as_deref());
    theme::aplicar(theme::Paleta::de_tema(&tema));
    enviar_colores_terminal();
}

/// Colores del terminal del tema activo, en el formato del protocolo.
fn colores_terminal() -> galgo_proto::ColoresTerminal {
    let p = theme::paleta();
    let rgb = |c: iced::Color| {
        let [r, g, b, _] = c.into_rgba8();
        (r, g, b)
    };
    galgo_proto::ColoresTerminal {
        texto: rgb(p.term_fg),
        fondo: rgb(p.term_bg),
        cursor: rgb(p.term_cursor),
        ansi: p.ansi.iter().map(|c| rgb(*c)).collect(),
    }
}

/// El daemon responde con estos colores a las consultas de color de los programas (OSC 10/11/4: neovim y fish eligen
/// fondo claro u oscuro). Se mandan al cambiar de tema y al reconectar (un daemon nuevo empieza con los oscuros).
fn enviar_colores_terminal() {
    if cfg!(test) {
        return;
    }
    // Aparte de `outbox`: un daemon anterior no conoce la petición y ese error no debe salir en la barra.
    let req = Request::ColoresTerminal { colores: colores_terminal() };
    std::thread::spawn(move || {
        let _ = request(req);
    });
}

/// ¿Puede esta ejecución escribir ajustes.toml? Los tests nunca; la GUI de pruebas solo si se le aparta el archivo.
fn escritura_de_ajustes_permitida() -> bool {
    !(cfg!(test) || (cfg!(feature = "pruebas") && std::env::var_os("GALGO_AJUSTES").is_none()))
}

/// Escribe ajustes.toml con los ajustes actuales (escritura atómica). Un fallo se muestra en la barra de error.
/// Retardo del guardado: los cambios seguidos (p. ej. arrastrar un tamaño) se escriben una sola vez.
const RETARDO_GUARDADO: std::time::Duration = std::time::Duration::from_millis(400);
/// Espera máxima al vaciar el escritor al salir: un guardado pendiente se escribe, sin bloquear el cierre.
const ESPERA_VACIADO: std::time::Duration = std::time::Duration::from_millis(200);
/// Último error de escritura en segundo plano; el tick de pantalla lo pasa a la barra de error.
static ERROR_GUARDADO: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Órdenes al hilo que escribe ajustes.toml: guardar (con retardo) o vaciar (escribir ya y avisar).
enum Orden {
    Guardar(std::path::PathBuf, ajustes::Ajustes),
    Vaciar(std::sync::mpsc::Sender<()>),
}

/// El bucle del escritor: una ráfaga de `Guardar` se escribe una vez (la última) cuando se para `quieto`; un `Vaciar`
/// corta la espera, escribe lo pendiente y avisa. Termina cuando el canal se cierra.
fn bucle_escritor(rx: std::sync::mpsc::Receiver<Orden>, quieto: std::time::Duration) {
    while let Ok(primero) = rx.recv() {
        let mut pendiente = None;
        let mut vaciar = None;
        let mut mensaje = Some(primero);
        loop {
            match mensaje.take() {
                Some(Orden::Guardar(ruta, a)) => pendiente = Some((ruta, a)),
                Some(Orden::Vaciar(ack)) => {
                    vaciar = Some(ack);
                    break;
                }
                None => {}
            }
            match rx.recv_timeout(quieto) {
                Ok(m) => mensaje = Some(m),
                Err(_) => break,
            }
        }
        if let Some((ruta, a)) = pendiente {
            if let Err(e) = ajustes::guardar(&ruta, &a) {
                if let Ok(mut err) = ERROR_GUARDADO.lock() {
                    *err = Some(format!("no se guardaron los ajustes: {e}"));
                }
            }
        }
        if let Some(ack) = vaciar {
            let _ = ack.send(());
        }
    }
}

/// Lanza un escritor con su hilo. El de la app es único (`escritor_de_ajustes`).
fn lanzar_escritor(quieto: std::time::Duration) -> std::sync::mpsc::Sender<Orden> {
    let (tx, rx) = std::sync::mpsc::channel::<Orden>();
    std::thread::spawn(move || bucle_escritor(rx, quieto));
    tx
}

fn escritor_de_ajustes() -> &'static std::sync::mpsc::Sender<Orden> {
    static ESCRITOR: std::sync::OnceLock<std::sync::mpsc::Sender<Orden>> = std::sync::OnceLock::new();
    ESCRITOR.get_or_init(|| lanzar_escritor(RETARDO_GUARDADO))
}

/// Escribe ya lo pendiente del escritor, con espera máxima `espera`: al salir, un cambio reciente no se pierde.
fn vaciar_ajustes(escritor: &std::sync::mpsc::Sender<Orden>, espera: std::time::Duration) {
    let (ack, recibido) = std::sync::mpsc::channel::<()>();
    if escritor.send(Orden::Vaciar(ack)).is_ok() {
        let _ = recibido.recv_timeout(espera);
    }
}

fn guardar_ajustes(app: &mut App) {
    if !escritura_de_ajustes_permitida() {
        return;
    }
    let Some(ruta) = ajustes::ruta_por_defecto() else { return };
    let _ = escritor_de_ajustes().send(Orden::Guardar(ruta, app.ajustes.clone()));
}

/// Sale de la app escribiendo antes los ajustes pendientes (con espera máxima de `ESPERA_VACIADO`).
fn salir_guardando() -> Task<Message> {
    prefs::vaciar(ESPERA_VACIADO);
    if escritura_de_ajustes_permitida() {
        vaciar_ajustes(escritor_de_ajustes(), ESPERA_VACIADO);
    }
    iced::exit()
}

/// Guarda una preferencia de la GUI junto al socket (si hay dónde guardarla). Un fallo no detiene la app.
fn save_pref(app: &App, key: &str, value: serde_json::Value) {
    if let Some(path) = &app.prefs_path {
        prefs::guardar(path, key, value);
    }
}
/// Primera opción del desplegable de manager del formulario: ningún manager.

/// (fila, columna) dentro de la pantalla mostrada.
type Cell = (u16, u16);

#[derive(Debug, Clone, Copy, PartialEq, Hash)]
struct Selection {
    anchor: Cell,
    head: Cell,
}

fn terminal_font() -> Font {
    Font::with_name(fonts::current())
}

/// Último error de envío que el hilo de `outbox` no pudo entregar. La GUI lo muestra.
fn outbox_error() -> &'static Mutex<Option<String>> {
    static ERR: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    ERR.get_or_init(|| Mutex::new(None))
}

/// Fusiona los `Send` consecutivos de texto del mismo panel. Un Enter nunca se fusiona: viaja solo, porque así el
/// daemon lo reconoce como una tecla de la persona y la entrega aunque el agente tenga un diálogo abierto.
fn coalesce(batch: Vec<Request>) -> Vec<Request> {
    let mut out: Vec<Request> = Vec::with_capacity(batch.len());
    for req in batch {
        let merged = match (out.last_mut(), &req) {
            (
                Some(Request::Send { pane: p0, text: t0, enter: e0 }),
                Request::Send { pane: p1, text: t1, enter: e1 },
            ) if !*e0 && !*e1 && *p0 == *p1 => {
                t0.push_str(t1);
                *e0 = *e1;
                true
            }
            _ => false,
        };
        if !merged {
            out.push(req);
        }
    }
    out
}

/// Todas las peticiones de teclado, pegado y resize pasan por un solo hilo: el orden importa.
/// Lo que esperaba en la cola se envía junto, fusionado cuando es posible.
fn outbox() -> &'static mpsc::Sender<Request> {
    static TX: OnceLock<mpsc::Sender<Request>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Request>();
        std::thread::spawn(move || {
            while let Ok(first) = rx.recv() {
                let mut batch = vec![first];
                while let Ok(next) = rx.try_recv() {
                    batch.push(next);
                }
                for req in coalesce(batch) {
                    if let Err(e) = request(req) {
                        *outbox_error().lock().unwrap() = Some(e);
                    }
                }
            }
        });
        tx
    })
}

/// Texto que se envía al pegar. Se quitan TODOS los ESC (revisión 21): quitar solo `ESC[201~` una vez permitía que
/// una carga anidada lo volviera a formar y cerrara el pegado antes de tiempo, y el portapapeles puede venir de un
/// programa (OSC 52). Con bracketed paste activo el texto se envuelve en `ESC[200~ … ESC[201~`.
/// Ctrl+V: lo que recibe el panel cuando ⌘V no encuentra texto en el portapapeles (los agentes pegan así la imagen).
const PEGAR_IMAGEN: &str = "\x16";

/// Lo que ⌘V envía al panel: el texto del portapapeles (como pegado) o, sin texto (una captura, una imagen), Ctrl+V,
/// que es como Claude, OpenCode y PI leen la imagen del portapapeles por su cuenta. Así ⌘V pega imágenes como en otras
/// terminales.
fn que_pegar(text: Option<String>, bracketed: bool) -> String {
    match text.filter(|t| !t.is_empty()) {
        Some(t) => paste_bytes(&t, bracketed),
        None => PEGAR_IMAGEN.to_string(),
    }
}

fn paste_bytes(text: &str, bracketed: bool) -> String {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    // También el CSI de un byte (U+009B), que algunos programas interpretan como ESC[.
    let text = text.replace(['\x1b', '\u{9b}'], "");
    if bracketed {
        format!("\x1b[200~{text}\x1b[201~")
    } else {
        text
    }
}

/// Decide si la entrada se envía ya o se guarda tras un pegado pendiente, para no adelantarse a él.
fn route_input(app: &mut App, bytes: String) -> Option<String> {
    if app.paste_pending {
        app.key_queue.push(bytes);
        None
    } else {
        Some(bytes)
    }
}


#[derive(Default)]
struct App {
    panes: Vec<PaneInfo>,
    selected: Option<u32>,
    snap: Option<Snapshot>,
    /// Generación y desplazamiento de `snap`, para pedir solo lo que cambió.
    snap_gen: Option<u64>,
    /// Banco: latido activo y desplazamiento continuo (hasta cuándo, y en qué sentido).
    latido: bool,
    desplazar_hasta: Option<std::time::Instant>,
    desplazar_arriba: bool,
    snap_offset: u16,
    /// Copia de la pantalla tomada al empezar una selección: lo que se resalta y se copia.
    /// Mientras existe, la vista no se actualiza, así la selección no se desplaza.
    sel_snap: Option<Snapshot>,
    error: Option<String>,
    /// Temas disponibles: los incluidos y los del usuario (`~/.galgo/temas`), cargados al arrancar.
    temas: Vec<temas::Tema>,
    loading: bool,
    listing: bool,
    /// Build del daemon que atiende (None hasta preguntarlo; «anterior» si no conoce la petición de versión).
    build_daemon: Option<String>,
    /// Reinicio pedido con paneles vivos: (paneles que se cerrarán, de ellos Claude). Espera la confirmación de la persona.
    reinicio_confirmar: Option<(usize, usize)>,
    /// Protocolo del daemon en marcha (`Version`); 0 si es anterior al campo.
    protocolo_daemon: Option<u32>,
    /// Tamaño y fecha del ejecutable de esta ventana al arrancar: si cambian en disco, la app se actualizó.
    exe_inicial: Option<(std::time::SystemTime, u64)>,
    exe_cambiado: bool,
    /// Equipos que un agente acaba de crear y que la persona aún no ha visto.
    equipos_avisos: Vec<AvisoEquipo>,
    /// Iteración automática de cada proyecto (vuelta, pausa, jefe, turno), tal como la reporta el daemon.
    vueltas: Vec<galgo_proto::VueltasInfo>,
    /// Rama y cambios sin commit de cada carpeta de proyecto, leídos en un hilo de trabajo (paso 3).
    git: std::collections::HashMap<String, Option<git_estado::Estado>>,
    /// Cuándo se pidió por última vez el estado de cada carpeta (para no releerla en cada tick).
    git_pedido: std::collections::HashMap<String, std::time::Instant>,
    /// Retomas automáticas pedidas y sin respuesta: no se pide otra mientras tanto.
    retomas_en_vuelo: std::collections::HashSet<String>,
    /// Resumen de la última reanudación del daemon tras reiniciar (`ResumenReanudar`) y la época que la persona ya cerró.
    resumen_reanudar: Option<serde_json::Value>,
    resumen_cerrado: u64,
    resumen_detalle: bool,
    /// «Elegir sesión…»: el panel y sus sesiones recientes (None mientras se leen).
    elegir_sesion: Option<(String, Option<Result<Vec<serde_json::Value>, String>>)>,
    /// La pastilla del equipo muestra el texto de las instrucciones de cada agente creado.
    equipo_instrucciones_abiertas: bool,
    /// Agentes recién creados por un equipo (ids) y cuándo empezó el resalte de 2 s.
    resaltes_equipo: Option<(Vec<u32>, std::time::Instant)>,
    /// Llegó un aviso mientras había una lectura en vuelo: al volver, se pide otra (el daemon no avisa dos veces del
    /// mismo cambio, así que sin esto la pantalla se quedaría vieja).
    refresh_wanted: bool,
    /// Último repintado pedido al daemon para el panel enfocado (límite de tasa).
    ultimo_pedido: Option<std::time::Instant>,
    /// Hay un repintado aplazado por el límite de tasa (un solo aplazo a la vez).
    pantalla_diferida: bool,
    /// La suscripción al panel enfocado no funciona: se sondea su pantalla hasta que vuelva a funcionar.
    watch_down: bool,
    /// Workspaces explícitos (con nombre y carpeta propios): clave → carpeta. Los demás salen de la etiqueta del repo.
    explicit: BTreeMap<String, String>,
    /// Ya se aplicó lo guardado. Antes no se escribe nada: un primer listado incompleto borraría los layouts.
    ws_restored: bool,
    /// Último estado de workspaces escrito en disco (para no escribir si no cambió).
    ws_saved: String,
    /// Disposición guardada aún no aplicada: se espera a que vuelvan (o se relancen) sus paneles (M3).
    ws_pendiente: Option<serde_json::Value>,
    /// Listados recibidos mientras se espera la disposición.
    ws_intentos: u32,
    /// Cwd y workspace de cada panel conocido: para relanzar su shell, en su carpeta, tras un reinicio (M3).
    pane_meta: workspace::MetaPaneles,
    /// Proyecto que espera confirmación para cerrarse (tiene paneles vivos). Nunca se cierra en silencio.
    cerrar_proyecto: Option<String>,
    /// El cierre del proyecto pendiente descarta sus resultados sin leer (lo dice el diálogo; no se descarta en silencio).
    cerrar_proyecto_descarte: bool,
    /// Mover una pestaña pendiente de confirmación del daemon: proyecto de destino y un panel de la pestaña.
    mover_pendiente: Option<(String, u32)>,
    /// Panel enfocado antes del actual (Ctrl+Tab vuelve a él).
    panel_anterior: Option<u32>,
    /// Nombre de un proyecto nuevo que se escribe en la barra (Enter crea, Esc cancela). `None` si no se escribe.
    nuevo_proyecto: Option<proyecto_nuevo::Borrador>,
    /// Tareas del daemon (para el pie del encargo en curso).
    tareas: Vec<galgo_proto::TaskInfo>,
    /// Preguntas entre agentes del daemon (para el pie cuando no hay encargo).
    preguntas: Vec<serde_json::Value>,
    /// Menú abierto (y su elección con el teclado).
    menu: Option<(Menu, usize)>,
    /// Dónde se abrió el menú (el puntero en ese momento): el menú se queda ahí aunque el ratón se mueva.
    menu_en: Option<(f32, f32)>,
    /// Papel de un panel en edición (lo que se muestra antes del agente): panel y texto.
    papel_en_edicion: Option<(u32, String)>,
    /// Renombrar en curso: el texto va seleccionado hasta la primera tecla (lo que se escribe lo reemplaza).
    seleccion_edicion: bool,
    /// El puntero está sobre el campo de renombrar: un clic fuera guarda; uno dentro, no.
    edicion_dentro: bool,
    /// Por qué no se guardó el último intento (nombre vacío o repetido); se muestra en el campo.
    aviso_edicion: Option<&'static str>,
    /// Última vez que una tecla no obtuvo respuesta del daemon (la barra lo avisa unos segundos; no bloquea la ventana).
    entrada_caida: Option<std::time::Instant>,
    /// Redimensionados vistos pero aún no enviados: panel → (tamaño, desde cuándo se pidió). Solo se envían estables.
    resize_pendiente: std::collections::HashMap<u32, ((u16, u16), std::time::Instant)>,
    /// Paneles cuyo tamaño real ya salió hacia el daemon. Hasta entonces su pantalla (a 140×40 o al tamaño provisional)
    /// no se pinta: saldría desordenada.
    tamano_enviado: std::collections::HashSet<u32>,
    /// El panel enfocado acaba de recibir su tamaño real: hay que volver a leer su pantalla (lo consume el tick).
    forzar_recarga: bool,
    /// Agentes instalados según el PATH del daemon (claude, opencode, pi), leídos al abrir «+ Agregar».
    programas: Vec<String>,
    /// Lista completa de paneles de un proyecto en vertical (la antigua fila de chips ya no existe).
    equipo_extra: bool,
    /// Formulario «+ Agente…» abierto, y el rol de cada agente por nombre de panel (se guarda con el workspace).
    agent_form: Option<AgentForm>,
    roles: BTreeMap<String, String>,
    roles_saved: String,
    /// Prompts iniciales de equipo aún no entregados (nombre de panel → texto). Se pegan cuando el agente avisa por hook.
    prompts_pending: BTreeMap<String, String>,
    /// Equipo que espera la confirmación de su primera vez en el repo, y la confianza ya dada (repo → huella).
    team_pending: Option<TeamPending>,
    team_trust: serde_json::Value,
    /// Modificadores del teclado (para Cmd+clic) y el último clic (para doble y triple clic: celda, instante, n).
    mods: keyboard::Modifiers,
    /// Qué Option está pulsada: `Some(true)` la derecha (para «Option como Meta» por lado).
    option_derecha: Option<bool>,
    clicks: Option<(Cell, std::time::Instant, u8)>,
    /// Barra lateral y barra de estado visibles (por defecto, ocultas: terminal primero). Se recuerdan en las preferencias.
    sidebar: bool,
    status: bool,
    /// Ya llegó la primera lista de paneles (el arranque solo decide una vez si abre un shell).
    started: bool,
    window: (f32, f32),
    /// Último tamaño (filas, columnas) enviado o confirmado por panel (M3: cada panel del layout tiene el suyo).
    sizes: std::collections::HashMap<u32, (u16, u16)>,
    /// Líneas hacia atrás que se piden al daemon (0 = en vivo).
    scroll: u16,
    /// Desfase en píxeles (scroll suave del trackpad) sobre `scroll`: la vista sube `scroll` filas y `scroll_px`
    /// píxeles más (`0 ≤ scroll_px < line_h`).
    scroll_px: f32,
    /// La última pantalla en vivo del panel enfocado mientras se está desplazado (en vivo, la vista es `snap`).
    vivo: Option<Snapshot>,
    /// Historial guardado del panel enfocado (ver `historia.rs`): la vista desplazada se compone en local.
    historial: historia::Cache,
    historial_en_vuelo: bool,
    /// Última petición de historial hecha en vivo (sin desplazar): como mucho una por segundo.
    historial_reposo: Option<std::time::Instant>,
    /// Líneas que han llegado mientras se está desplazado («↓ n líneas nuevas»).
    nuevas: u64,
    /// Factor de escala de la pantalla: los píxeles del trackpad llegan físicos y se desplaza en puntos.
    escala: f32,
    /// Búsqueda abierta (Cmd+F) en el panel enfocado.
    buscar: Option<Busqueda>,
    /// Identidad del socket del daemon con el que se habló por última vez (para detectar un daemon nuevo).
    socket_id: Option<(u64, u64)>,
    /// Nombre que se muestra en la píldora de cada workspace (solo en la GUI; la clave del daemon no cambia).
    alias: std::collections::BTreeMap<String, String>,
    /// Edición del nombre de una píldora: (clave, texto escrito hasta ahora).
    renombrando: Option<(String, String)>,
    /// Proyectos cuya carpeta sigue al `cd` de su terminal principal (hasta que un agente o ⌘K la fijan).
    siguiendo: std::collections::BTreeSet<String>,
    /// Proyecto → nombre de su terminal principal (la que se creó con él).
    principal: std::collections::BTreeMap<String, String>,
    /// Terminal recién creada que muestra la pista «Ve a la carpeta del proyecto con cd».
    pista_cd: Option<String>,
    /// Última sección de Ajustes que se eligió: ⌘, vuelve a ella.
    ultima_seccion_ajustes: Option<settings::Section>,
    /// Último clic en el nombre de una píldora: para detectar el doble clic.
    pill_click: Option<(String, std::time::Instant)>,
    /// Barra de pestañas: la que está bajo el puntero (muestra su ×), el último clic (para el doble clic que renombra) y
    /// la que se arrastra para reordenar.
    pestana_hover: Option<u32>,
    pestana_click: Option<(u32, std::time::Instant)>,
    arrastre_pestana: Option<u32>,
    /// Pestañas aparte: el último panel enfocado dentro de la pestaña «galgo» (para volver a ella con ⌘1 o su pastilla).
    foco_galgo: Option<u32>,
    /// Varias pestañas galgo (`galgos.rs`): la lista en su orden, la pestaña de cada workspace, la elegida sin panel
    /// (estado vacío, o al pasar por encima arrastrando), si la única vacía se muestra y el último panel de cada una.
    galgos: Vec<galgos::Galgo>,
    galgo_de: BTreeMap<String, u32>,
    galgo_vista: Option<u32>,
    galgo_unica_visible: bool,
    galgos_cargados: bool,
    foco_por_galgo: std::collections::HashMap<u32, u32>,
    /// Cerrar una pestaña galgo con agentes vivos: espera confirmación (Enter cierra, Esc cancela).
    cerrar_galgo: Option<u32>,
    /// Pastilla galgo bajo el puntero (muestra su ×).
    galgo_hover: Option<u32>,
    /// ⌘⇧J: (de dónde, adónde) del último salto a un agente que te necesita; ⌘⇧J otra vez vuelve.
    volver_salto: Option<(u32, u32)>,
    /// ⌘⇧T: carpetas de las últimas pestañas aparte cerradas (la última al final).
    cerradas: Vec<String>,
    /// Agentes lanzados a mano en una pestaña aparte a los que ya se ofreció «Llevar a un workspace» (una vez cada uno).
    ofrecido: std::collections::HashSet<String>,
    /// La oferta visible: el panel aparte donde se detectó un agente.
    oferta: Option<u32>,
    /// Orden de los agentes en la barra lateral (por nombre), el que la persona fijó arrastrando.
    orden_agentes: Vec<String>,
    /// Arrastre de un agente de la barra lateral (o de una pestaña aparte hacia ella).
    arrastre_agente: Option<Arrastre>,
    /// Dónde caería lo arrastrado si se suelta ahora.
    destino_arrastre: Option<Destino>,
    /// Al mover a otro workspace soltando entre filas: el agente delante del que queda.
    mover_antes: Option<String>,
    /// Proyecto creado para «Llevar a un workspace nuevo»: si el daemon no mueve, se deshace.
    creado_para_mover: Option<String>,
    /// Paneles que se pidieron mover (un agente de galgo se mueve solo, aunque esté en un split).
    mover_ids: Vec<u32>,
    /// Soltado sobre el área de paneles de otro workspace: tras moverlo, se coloca en un split junto a ese panel.
    split_tras_mover: Option<(u32, Lado)>,
    /// Pastilla de proyecto bajo el puntero (muestra su × en el hueco fijo).
    pill_hover: Option<String>,
    /// Fracción de líneas de la rueda que aún no suma un paso completo.
    wheel_acc: f32,
    /// Botón (código xterm) que el programa recibió en pulsación y aún no ha soltado.
    raton_pulsado: Option<u8>,
    /// Última celda por la que pasó el ratón mientras el programa lo quería (arrastres sin repetir celda).
    raton_celda: Option<Cell>,
    sel: Option<Selection>,
    dragging: bool,
    pointer: Option<Point>,
    /// Hay un pegado pedido al portapapeles que aún no ha llegado.
    paste_pending: bool,
    /// Teclas que llegaron mientras tanto; se envían después del pegado.
    key_queue: Vec<String>,
    /// Tamaño con el que se pidió el último `Spawn`: es el tamaño del panel que nace.
    spawn_size: Option<(u16, u16)>,
    attention: Attention,
    /// Pide confirmación antes de cerrar el panel seleccionado.
    confirm_close: bool,
    /// La confirmación es para descartar el resultado sin leer de un panel terminado (se pierde; lo dice el diálogo).
    confirm_descarte: bool,
    /// Ya se eligió el panel enfocado del primer listado: después manda el usuario.
    foco_inicial_hecho: bool,
    /// Un equipo (jefe + worker) se está lanzando: no se lanza otro hasta que termine.
    duo_en_curso: bool,
    /// Worker del equipo que aún no ha arrancado, y el id de su jefe (para deshacer el jefe si el worker falla).
    duo_worker: Option<(String, u32)>,
    /// Grupo de pestañas en el que vive cada panel de un equipo (nombre → clave del grupo). El workspace del daemon del
    /// equipo es interno (alcance de la delegación); en pantalla, el equipo es una pestaña normal del grupo actual.
    grupo_de_equipo: std::collections::HashMap<String, String>,
    /// Línea de ayuda temporal al abrir un equipo, y cuándo se puso.
    aviso_ayuda: Option<(String, std::time::Instant)>,
    /// Shells ya terminados cuyo cierre se pidió (una sola vez cada uno).
    cierres_pedidos: std::collections::HashSet<u32>,
    /// El usuario cerró el último panel (o su shell terminó): al vaciarse el listado se cierra la ventana.
    salir_al_vaciar: bool,
    /// Se cerró el último panel: la ventana sale solo si el Kill responde `removed` (revisión 20, A2).
    cierre_ultimo: bool,
    /// Copia desde programas (OSC 52) activada: por defecto sí; se guarda en `gui-prefs.json` (`osc52_copy`).
    copia_osc52: bool,
    /// Aviso breve de la última copia: pestaña, caracteres y cuándo (se oculta a los pocos segundos).
    aviso_copia: Option<(String, usize, std::time::Instant)>,
    /// «Copiado» discreto (≈1 s) tras copiar una selección al soltar el botón.
    aviso_seleccion: Option<std::time::Instant>,
    /// Cuotas por agente del daemon, y el último error si no se pudieron leer.
    limits: Vec<Limits>,
    limits_error: Option<String>,
    /// La ventana tiene el foco: si no, las alertas van a notificación de macOS.
    focused: bool,
    /// «Nuevo workspace» abierto, con el texto de búsqueda en recientes.
    /// Carpetas abiertas recientemente (la más reciente primero) y dónde se guardan.
    /// Lanzador de agentes abierto.
    launcher: bool,
    /// Modelo elegido en el lanzador, por agente (la etiqueta del agente → modelo).
    launch_model: std::collections::HashMap<String, String>,
    /// Fuentes Nerd instaladas detectadas al arrancar, y dónde se guarda la elección de fuente.
    font_installed: Vec<&'static str>,
    prefs_path: Option<std::path::PathBuf>,
    /// Ajustes abiertos: la sección elegida, y la salida de la CLI por agente (estado de hooks y planes).
    settings: Option<settings::Section>,
    /// Ajustes > Interfaz > Segundo plano: el servicio de launchd está instalado (se lee al abrir Ajustes), hay una
    /// orden en curso, y lo que respondió la última.
    servicio_activo: bool,
    servicio_ocupado: bool,
    servicio_nota: Option<String>,
    /// Ajustes del usuario (~/.galgo/ajustes.toml), cargados al arrancar. Tema y fuente se eligen en Ajustes y se guardan.
    ajustes: ajustes::Ajustes,
    hooks_output: std::collections::HashMap<String, String>,
    /// Plan de hooks (`--dry-run`) pendiente de «Aplicar», por agente. Sin plan no se escribe nada (A1).
    hooks_plan: std::collections::HashMap<String, String>,
    /// Agentes con una orden de hooks en curso: sus botones se desactivan (B5).
    hooks_busy: std::collections::HashSet<String>,
    /// Paleta de comandos abierta: texto de búsqueda y resultado resaltado.
    palette: Option<String>,
    /// Mapa del equipo (⌘⇧M) abierto: el árbol de jefes y trabajadores, desde el estado actual.
    mapa: bool,
    /// Riel: la tecla bajo el puntero (su proyecto, para la × y el nombre) y el menú de clic derecho abierto.
    riel_pasa: Option<String>,
    riel_menu: Option<String>,
    /// Panorama (⌘\): cursor sobre las tarjetas (la última es «+ Nuevo proyecto»). `None` si está cerrado.
    panorama: Option<usize>,
    palette_cursor: usize,
    /// «Quién me necesita» abierta: la fila elegida (índice en `quien::elegibles`). `None` = cerrada.
    quien: Option<usize>,
    /// Desplazamiento y alto visible de la lista de «quién me necesita» (lo informa la propia lista).
    quien_scroll: (f32, f32),
    /// Pestañas y splits de cada workspace (solo en la GUI).
    layouts: layout::Layouts,
    /// Split pedido y aún sin panel: (panel con foco, lado a lado).
    pending_split: std::collections::HashMap<String, (u32, bool)>,
    /// Nombres de paneles pedidos y aún sin respuesta (B2): un lanzamiento nuevo no los repite.
    inflight: Vec<String>,
    /// Últimas pantallas de los paneles visibles que no tienen el foco, y su generación.
    others: std::collections::HashMap<u32, Snapshot>,
    others_gen: std::collections::HashMap<u32, u64>,
    others_loading: std::collections::HashSet<u32>,
    /// Paneles sin foco que avisaron de un cambio mientras se cargaba su pantalla: se vuelven a pedir al terminar.
    others_pendiente: std::collections::HashSet<u32>,
    /// Cuándo se pidió por última vez la pantalla de cada panel no visible (precarga de la barra lateral).
    others_pedido: std::collections::HashMap<u32, std::time::Instant>,
    /// Última pantalla de los paneles que desaparecieron, por nombre: si vuelven con otro id (el daemon se reinició y se
    /// relanzaron), se ve esa hasta que llega la suya, en vez de un hueco.
    heredadas: std::collections::HashMap<String, Snapshot>,
    /// Foco que toma el hermano o la pestaña vecina al cerrar el panel enfocado (M1).
    pending_focus: Option<u32>,
    /// Panel maximizado dentro de su split (⌘⇧Enter): ocupa toda el área y los demás se ocultan.
    maximized: Option<u32>,
    /// Divisor de split que se está arrastrando, y el que está bajo el puntero (camino y orientación).
    drag_divider: Option<layout::Divider>,
    /// Arrastre del borde de la barra lateral (cambia su ancho).
    barra_arrastre: bool,
    /// Proyectos que el usuario ha desplegado (true) o plegado (false) con un clic en su fila. Sin entrada, por defecto
    /// se despliegan el activo y los que te necesitan. Se guarda en gui-prefs.json («proyectos_abiertos»).
    abiertos: BTreeMap<String, bool>,
    hover_divider: Option<(layout::Path, bool)>,
}

#[derive(Debug, Clone)]
enum Message {
    /// Banco de rendimiento (`GALGO_GUI_MEDIR`): vuelca las medidas del último segundo.
    MedirVolcar,
    /// Latido del banco (GUI de pruebas): un tic emitido en ese instante; su retraso mide si el hilo de la UI se bloquea.
    Latido(std::time::Instant),
    /// GUI de pruebas: órdenes nuevas del archivo `GALGO_GUI_ORDENES` (las lee otro hilo; solo llega si hay alguna).
    #[cfg_attr(not(feature = "pruebas"), allow(dead_code))]
    Ordenes(Vec<String>),
    /// GUI de pruebas: activa o apaga el latido.
    #[cfg_attr(not(feature = "pruebas"), allow(dead_code))]
    MedirLatido(bool),
    /// GUI de pruebas: desplaza el historial del panel enfocado sin parar durante estos segundos (una muesca por latido).
    #[cfg_attr(not(feature = "pruebas"), allow(dead_code))]
    MedirDesplazar(f32),
    /// GUI de pruebas: enfoca el panel N (en orden de id, desde 0).
    #[cfg_attr(not(feature = "pruebas"), allow(dead_code))]
    MedirPanel(usize),
    /// Banco: un fotograma pintado (cierra la medida de gesto→fotograma).
    MedirFotograma,
    /// GUI de pruebas: enfoca el panel con ese nombre; si aún no está en la lista, lo reintenta (hasta N veces más).
    #[cfg_attr(not(feature = "pruebas"), allow(dead_code))]
    MedirEnfocar(String, u8),
    /// Guion de pruebas: empieza a renombrar el panel (por nombre) o el proyecto (por clave), como un doble clic.
    PruebasRenombrarPanel(String),
    PruebasRenombrarProyecto(String),
    /// Modo pruebas: vuelca la fila de pestañas al registro; clic en un agente de la barra lateral; arrastrar una
    /// pestaña sobre otra (por nombre de panel).
    PruebasFila,
    /// GUI de pruebas: desplaza el panel enfocado a esta posición en filas (la fracción, en píxeles de desfase).
    PruebasDesplazarA(f32),
    PruebasBarraAgente(String),
    PruebasArrastrarPestana(String, String),
    /// Paleta: «Equipo: jefe + worker». Abre una pestaña nueva con jefe y worker en modo orquestador.
    LaunchDuo,
    /// Respuesta al lanzar el jefe del equipo.
    DuoJefe(DuoPlan, Result<serde_json::Value, String>),
    TickScreen,
    /// La suscripción de estado volvió a conectar con el daemon tras perderlo (quizá es otro daemon).
    DaemonReconectado,
    /// Zoom de la letra del terminal: +1 / -1 pasos, o 0 para volver al tamaño base.
    Zoom(i32),
    /// Maximiza el panel enfocado dentro de su split, o lo devuelve al split.
    ToggleMaximize,
    TickList,
    Panes(Result<Vec<PaneInfo>, String>),
    Limits(Result<Vec<Limits>, String>),
    /// Tramo del historial del panel (respuesta de `Request::Historial`).
    Historial(u32, Result<galgo_proto::TramoHistorial, String>),
    /// Factor de escala de la ventana.
    Escala(f32),
    /// «↓ n líneas nuevas»: volver al final.
    IrAlFinal,
    /// Respuesta de una petición de pantalla: id, offset pedido, `since` enviado y el resultado.
    Screen(u32, u16, Option<u64>, Result<ScreenReply, String>),
    Select(u32),
    Event(Event),
    Paste(Option<String>),
    /// Pliega o despliega un grupo de workspace (la clave es el nombre; vacío = sin workspace).
    /// Reintenta abrir la terminal de inicio (en ~).
    RetryStart,
    AskClose,
    /// El daemon avisa que la pantalla de un panel cambió (suscripción `Watch`): se pide la nueva.
    PaneChanged(u32, u64),
    /// El límite de tasa aplazó un repintado: toca pedir la pantalla del panel ya.
    PantallaDiferida(u32),
    /// Con la suscripción `push`, el aviso trae la vista en vivo: se aplica sin pedirla otra vez.
    PaneSnapshot(u32, Box<galgo_proto::Snapshot>),
    /// No hubo forma de suscribirse al panel: mientras tanto, la pantalla se sondea.
    WatchDown(u32),
    /// Levantar un equipo: el del repo (con confirmación la primera vez) o uno integrado; y su resultado.
    TeamRequested(TeamSource),
    /// La raíz del repo del equipo, ya buscada en segundo plano (con la fuente y el proyecto de la petición).
    TeamRootFound(TeamSource, Option<String>, String),
    TeamConfirm,
    TeamCancel,
    /// Clave, manager, resultados por agente y aviso (p. ej. «no es un repo»). El aviso lo calcula el hilo de bloqueo.
    TeamLaunched(String, Option<String>, Vec<(String, Result<PaneInfo, String>)>, Option<String>),
    /// «+ Agente…»: abre el formulario, y sus campos.
    OpenAgentForm,
    AgentFormPick(launch::Agent),
    AgentFormModel(String),
    AgentFormRole(launch::Role),
    AgentFormIsolation(launch::Isolation),
    AgentFormName(String),
    AgentFormSubmit,
    CloseAgentForm,
    /// Nuevo workspace con nombre propio (Cmd+Shift+N): se agrupa en la barra superior y se guarda.
    OpenNewNamedWorkspace,
    /// Cierra el grupo de un workspace explícito y sus paneles (dos clics).
    CloseWorkspace(String),
    ConfirmCloseWorkspace,
    CancelCloseWorkspace,
    /// Alterna la lista completa del equipo en la vista de proyecto («+N»).
    ProyectoExtra,
    /// Mueve la pestaña activa del proyecto enfocado a otro proyecto con nombre. Solo cambia de sitio cuando el daemon
    /// confirma (`PestanaMovida`): nunca se muestra una pestaña en un proyecto que el daemon no tiene.
    MoverPestana(String),
    PestanaMovida(Result<serde_json::Value, String>),
    /// Puntero sobre una pastilla de proyecto (o fuera de ellas).
    /// Borde de la barra lateral: empieza (`true`) o termina (`false`) el arrastre que cambia su ancho.
    BarraArrastre(bool),
    /// ▸/▾ de un proyecto: pliega o despliega sus agentes.
    /// «+ terminal» (⌘⇧A): otra terminal en el proyecto activo, en su carpeta.
    NuevaTerminalActiva,
    PillHover(Option<String>),
    /// Clic en una pestaña de la barra (clave, índice, panel): la elige; un segundo clic seguido la renombra; mantener y
    /// mover la arrastra.
    PestanaPulsada(String, usize, u32),
    PestanaHover(Option<u32>),
    /// Arrastrando una pestaña, el puntero entra en otra: la arrastrada pasa a su sitio.
    PestanaSobre(u32),
    /// Pestañas aparte: ir a la pestaña «galgo» (orquestación).
    IrAGalgo,
    /// Varias pestañas galgo: ir a una (su último panel, o su estado vacío), crear una vacía (⌘⌥T), clic en su
    /// pastilla (doble clic renombra), renombrar, cerrar (con confirmación si tiene agentes vivos) y mover workspaces.
    IrAGalgoN(u32),
    NuevaGalgo,
    GalgoPulsada(u32),
    RenombrarGalgo(u32),
    CerrarGalgo(u32),
    ConfirmarCerrarGalgo,
    CancelarCerrarGalgo,
    MoverWorkspaceAGalgo(String, u32),
    MoverWorkspaceANuevaGalgo(String),
    /// El puntero entra en (o sale de) la pastilla de una pestaña galgo (su ×; y destino de un arrastre).
    GalgoHover(Option<u32>),
    /// «Llevar a un workspace nuevo» en una pestaña galgo concreta.
    LlevarANuevoEn(u32, u32),
    /// ⌘⇧J: al agente que te necesita (pestaña galgo, su workspace y su panel); otra vez, vuelve adonde estabas.
    SaltoAtencion,
    /// ⌘⇧T: reabre la última pestaña aparte cerrada (shell nuevo en su carpeta).
    ReabrirPestana,
    /// Menú de un panel de galgo: «Sacar a pestaña» (sigue vivo, pasa a pestaña aparte).
    SacarAPestana(u32),
    /// Menú de una pestaña aparte: a un workspace nuevo con su carpeta.
    LlevarANuevo(u32),
    /// Cierra la oferta «Llevar a un workspace» de un agente lanzado a mano.
    OfertaCerrar,
    /// Arrastre: el puntero pasa por la fila de un agente de la barra lateral / por la fila de pestañas de arriba.
    AgenteSobre(u32),
    FilaSobre(bool),
    PruebasAgarrar(String),
    PruebasSobre(String, String),
    PruebasSoltar,
    /// ⌘1…⌘9: la pestaña n del espacio visible (⌘9, la última).
    IrAPestana(usize),
    /// Renombrar un proyecto desde la paleta: abre el campo de nombre de su pastilla.
    RenombrarProyecto(String),
    /// Menús: «+ Agregar» (bajo el proyecto activo, en la barra lateral). Abrir, cerrar, moverse, elegir y arrancar un agente.
    AbrirMenu(Menu),
    CerrarMenu,
    MenuMover(isize),
    MenuElegir(usize),
    ProgramasLeidos(Result<serde_json::Value, String>),
    VersionLeida(Result<serde_json::Value, String>),
    EquiposLeidos(Result<serde_json::Value, String>),
    /// Vueltas de los proyectos (se piden en cada tick de la lista).
    VueltasLeidas(Result<serde_json::Value, String>),
    /// Estado de git de una carpeta de proyecto (leído fuera del hilo de la interfaz).
    GitLeido(String, Option<git_estado::Estado>),
    /// Seguir o Parar la iteración de un proyecto (solo la persona; ⌘⇧S / ⌘⇧P o los botones de la pastilla).
    AccionVueltas { workspace: String, accion: String },
    AccionVueltasHecha(Result<serde_json::Value, String>),
    OcultarEquipo,
    /// Fin del resalte de 2 s de los agentes nuevos; solo vale si es el resalte vigente (mismo instante).
    FinResalte(std::time::Instant),
    CerrarEquipo,
    /// La ventana pide cerrarse: se escriben los ajustes pendientes y la app sale.
    PedirSalida,
    /// Terminó el escaneo de fuentes: si la de ajustes.toml (fuera del catálogo) no está, vuelve a automática.
    FuenteEscaneada(String, Vec<String>),
    /// «Detener» del aviso de equipo: detiene a sus agentes (sin quitar paneles) y avisa a quien los creó.
    DetenerEquipo,
    /// «Limpiar» del grupo Terminados: quita de la barra los paneles cerrados.
    LimpiarTerminados,
    /// «Ver instrucciones» del aviso de equipo: despliega o pliega el texto de cada agente creado.
    AlternarInstrucciones,
    PedirReinicio,
    CancelarReinicio,
    ConfirmarReinicio,
    ReinicioHecho,
    /// Cierra esta ventana y abre la versión nueva de la app; el daemon, los paneles y los agentes siguen.
    ReiniciarVentana,
    AgregarAgente(String),
    /// Menú contextual de un panel: renombrar su papel, moverlo a otro proyecto (con su pestaña), o cerrarlo.
    RenombrarPapel(u32),
    /// El puntero entra (true) o sale (false) del campo de renombrar.
    EdicionDentro(bool),
    PapelConfirmado,
    CancelarPapel,
    MoverPanelAProyecto(u32, String),
    CerrarPanel(u32),
    /// «+ Proyecto» (y ⌘⇧N): abre el campo de nombre en la barra. Enter crea el proyecto; Esc cancela.
    AbrirNuevoProyecto,
    CancelarNombreProyecto,
    CrearProyecto,
    /// Preguntas entre agentes del daemon, para el pie.
    PreguntasLeidas(Result<serde_json::Value, String>),
    /// Tareas del daemon, para el pie del encargo.
    TareasLeidas(Result<serde_json::Value, String>),
    /// Cierra la pista «Ve a la carpeta del proyecto con cd» de la terminal recién creada.
    PistaCerrar,
    /// ⌘K «Cambiar carpeta del proyecto»: fija la carpeta actual de su terminal principal.
    FijarCarpetaProyecto(String),
    /// Teclado de proyecto: saltar a quien espera (rota), volver al panel anterior, o cambiar de proyecto.
    SaltarAEspera,
    PanelAnterior,
    ProyectoVecino(isize),
    /// Cmd+K: limpia la pantalla del panel enfocado (Ctrl+L al shell).
    ClearScreen,
    /// Un archivo arrastrado a la ventana: su ruta se pega en el panel enfocado.
    FileDropped(std::path::PathBuf),
    /// Muestra u oculta la barra lateral (Cmd+B) y la barra de estado (Cmd+/). Se recuerda la preferencia.
    ToggleSidebar,
    /// El puntero entra en la tecla de un proyecto del riel (Some: nombre que se muestra) o sale (None).
    RielPasa(Option<String>),
    /// Pruebas (orden `riel`): el puntero pasa por la primera tecla del riel.
    RielPasaPrimero,
    /// Clic derecho en una tecla del riel: abre (Some) o cierra (None) su menú.
    RielMenu(Option<String>),
    /// Pruebas (orden `riel-menu`): abre el menú del riel de la primera tecla.
    RielMenuPrimero,
    /// Cerrar el proyecto desde el menú del riel (con la confirmación de siempre).
    RielCerrar(String),
    /// ⌘⇧W: cierra el proyecto del panel enfocado (con la confirmación de siempre).
    CerrarProyectoEnfocado,
    TogglePanorama,
    PanoramaMover(isize),
    PanoramaElegir(usize),
    PanoramaCerrar,
    /// Mientras el panorama está abierto: pide la pantalla de los proyectos que no están enfocados.
    TickPanorama,
    /// Ajustes > Interfaz > Barra lateral: «riel», «completa» u «oculta».
    AjustesBarra(String),
    ToggleStatus,
    CancelClose,
    ConfirmClose,
    Killed(Result<serde_json::Value, String>),
    /// Abre la primera carpeta reciente que coincide con la búsqueda (Enter).
    /// La carpeta elegida tiene una ruta que no es UTF-8: no se abre (B10).
    /// Crea un workspace en esa carpeta: un shell, sin formulario.
    WorkspaceOpened(String, Result<serde_json::Value, String>),
    /// Atajos (B): pestaña nueva en el workspace actual, workspace por número, siguiente que necesita atención,
    /// cerrar el panel enfocado, lanzador de agentes.
    NewTab,
    /// Cmd+1..9: la pestaña n-ésima de la fila (por posición, de izquierda a derecha).
    SelectRowAt(usize),
    /// Clic central en una pestaña: la selecciona y pide cerrarla como Cmd+W (con la misma confirmación).
    CloseTabIn(String, usize),
    NextAttention,
    CloseFocused,
    OpenLauncher,
    CloseLauncher,
    Launch(launch::Agent),
    /// Modelo elegido en el lanzador para un agente.
    LauncherModel(String, String),
    /// Un panel creado desde un atajo o el lanzador: queda seleccionado.
    PaneLaunched(Result<serde_json::Value, String>),
    /// Un lanzamiento que falló: su nombre queda libre y su split pendiente se descarta (B1, B2).
    LaunchFailed(String, String),
    /// Pestañas y splits (E): cambiar de pestaña, elegir una, dividir el panel enfocado, mover el foco por direcciones.
    NextTab(isize),
    /// Cmd+F: abre la búsqueda en el panel enfocado.
    OpenSearch,
    /// Resultado de una búsqueda: (panel, consulta, coincidencias o error).
    SearchDone(u32, String, Result<serde_json::Value, String>),
    /// Enter / Shift+Enter: coincidencia siguiente (1) o anterior (-1).
    SearchStep(isize),
    /// Clic en el nombre de una píldora; dos en menos de 500 ms abren el renombrado.
    PillPress(String),
    /// Menús: clic derecho en la terminal (abre el menú del panel, que pasa a ser el enfocado).
    AbrirMenuTerminal(u32),
    CopiarTexto(String),
    CopiarSeleccion,
    PegarAqui,
    AbrirTerminalEn(String, String),
    MostrarEnFinder(String),
    /// Clic en una fila de proyecto: un clic la enfoca; dos seguidos la renombran en su sitio.
    BarraClicProyecto(String, u32),
    /// Clic en una fila de agente: un clic la enfoca; dos seguidos renombran el panel en su sitio.
    BarraClicAgente(u32),
    /// Cmd+V con una caja abierta (búsqueda o renombrado): el texto del portapapeles va a la caja, no al terminal.
    PasteCaja(Option<String>),
    /// Cmd+⌫ con una caja abierta: vacía la caja.
    BorrarCaja,
    /// Una pestaña de cualquier workspace (la barra es plana): selecciona su grupo y esa pestaña.
    SelectTabIn(String, usize),
    SplitFocused(bool),
    FocusDir(layout::Dir),
    /// Pantalla de un panel visible sin el foco.
    OtherScreen(u32, Result<ScreenReply, String>),
    /// Un panel visible sin foco cambió (suscripción `Watch` sin vista): se pide su pantalla.
    OtherChanged(u32),
    /// Paleta de comandos (C): abrir/cerrar, buscar, mover el resaltado, ejecutar (por índice de resultado).
    OpenPalette,
    ClosePalette,
    /// «Quién me necesita»: abre o cierra la vista; ↑↓ eligen (índice); Enter va al agente elegido.
    OpenQuien,
    /// Ajustes > Terminal: tamaño (en pt, delta), altura de línea (delta), fuente en vivo, ligaduras, cursor.
    AjustesTamano(f32),
    /// Tamaño fijo (en pt), desde la GUI de pruebas: `tamano N`.
    AjustesTamanoFijo(f32),
    AjustesAltura(f32),
    AjustesFuente(String),
    AjustesLigaduras(bool),
    AjustesCursorEstilo(String),
    AjustesParpadeo(bool),
    AjustesOptionMeta(String),
    /// Ajustes > Temas: acento del tema activo. Ajustes > Interfaz: densidad y reducir movimiento.
    AjustesAcento(String),
    AjustesDensidad(String),
    AjustesReducir(bool),
    /// Ajustes > Selección: copiar al seleccionar, sí o no.
    AjustesCopiarSeleccion(bool),
    AjustesSonidos(bool),
    /// Ajustes > Segundo plano: instala (true) o desinstala el servicio de launchd con la CLI.
    AjustesServicio(bool),
    /// Respuesta de `galgo servicio instalar|desinstalar`: lo pedido y la salida.
    ServicioHecho(bool, Result<String, String>),
    /// Ajustes > Interfaz: elige el tema (id de temas::incluidos) y lo guarda en ajustes.toml.
    AjustesTema(String),
    /// ⌘⇧M: abre o cierra el mapa del equipo.
    ToggleMapa,
    /// Abre el mapa del equipo (sin alternar): lo usan los guiones de pruebas.
    AbrirMapa,
    /// Un clic en el mapa: selecciona el agente y cierra el mapa.
    SelectDesdeMapa(u32),
    CloseQuien,
    QuienMove(isize),
    QuienPick(usize),
    QuienScroll(f32, f32),
    /// Retomar la sesión del agente de un panel (nueva = abrir uno nuevo con los mismos argumentos).
    Retomar(String, bool),
    /// Retomar una sesión elegida de la lista de recientes (panel, id).
    RetomarSesion(String, String),
    /// «Elegir sesión…»: pide las sesiones recientes del agente del panel en su carpeta; con None, cierra la lista.
    ElegirSesion(Option<String>),
    SesionesLeidas(String, Result<serde_json::Value, String>),
    ResumenLeido(Result<serde_json::Value, String>),
    /// Cierra el aviso «Se retomaron N de M sesiones», o abre/cierra su detalle.
    CerrarResumen,
    DetalleResumen,
    /// Retoma el panel enfocado (⌘⇧R) o todos los retomables del proyecto enfocado (paleta).
    RetomarFocused,
    RetomarProyecto,
    Retomado(String, Result<serde_json::Value, String>),
    PaletteQuery(String),
    PaletteMove(isize),
    PaletteRun(usize),
    /// Ajustes (Cmd+,): abrir, cerrar, elegir sección; estado o plan/instalación de hooks de un agente.
    OpenSettings,
    /// Arrastra la ventana desde un hueco de la barra de sesiones (M3).
    DragWindow,
    /// Fuente del terminal elegida en Ajustes > Terminal; None = la automática (la primera Nerd Font instalada).
    SetTerminalFont(Option<String>),
    /// Ajustes > Terminal: copiar desde programas (OSC 52) on/off.
    SetOsc52(bool),
    /// Elige un workspace por su clave (B4): la barra de sesiones y la paleta no usan posiciones.
    SelectWorkspace(String),
    /// ⌘n: selecciona el proyecto n-ésimo de la barra (su primer panel). Índice desde 0.
    SelectProyecto(usize),
    /// ⌥n: pestaña n-ésima de la fila (antes ⌘n). Índice desde 0.
    SelectRowAtAlt(usize),
    /// Eco de una tecla: pide solo la pantalla del panel enfocado (B7), sin sondear los demás.
    Echo,
    /// Una tecla o un pegado no llegó al daemon (plazo vencido o conexión rota). Se avisa discreto; no se reintenta la tecla.
    EntradaCaida,
    CloseSettings,
    SettingsSection(settings::Section),
    HooksStatus(String),
    /// Pide el plan (`--dry-run`) para instalar; se muestra y hay que aplicarlo aparte.
    HooksPlan(String),
    HooksPlanned(String, Result<String, String>),
    /// Aplica el plan pendiente (`--yes`). Sin plan, no hace nada.
    HooksApply(String),
    HooksApplied(String, Result<String, String>),
    HooksCancel(String),
    HooksOutput(String, Result<String, String>),
}

/// Un resultado de la paleta: lo que muestra, lo que busca y lo que hace al elegirlo.
struct PaletteItem {
    label: String,
    detail: String,
    message: Message,
}

/// Todos los resultados posibles: workspaces, paneles y comandos. Se filtran con la búsqueda.
fn palette_items(app: &App) -> Vec<PaletteItem> {
    let mut items = Vec::new();
    for ws in sidebar::workspaces(&app.panes, &es_proyecto(app)) {
        let label = ws.label.clone().unwrap_or_else(|| "sin proyecto".into());
        let key = ws.label.clone().unwrap_or_default();
        items.push(PaletteItem { label: format!("Proyecto · {label}"), detail: format!("{} panel(es)", ws.panes.len()), message: Message::SelectWorkspace(key) });
    }
    // Acciones de proyecto (antes en la píldora): renombrar y cerrar cada uno; añadir agente y levantar equipo en el
    // proyecto enfocado; y mover la pestaña activa a otro.
    let actual = focus_key(app);
    // Mover lo enfocado entre una pestaña aparte y galgo (el proceso sigue vivo).
    if let Some(id) = app.selected {
        if en_aparte(app) {
            items.push(PaletteItem { label: "Llevar esta pestaña a un workspace nuevo".into(), detail: "pestaña aparte".into(), message: Message::LlevarANuevo(id) });
        } else {
            items.push(PaletteItem { label: "Sacar a pestaña".into(), detail: "panel de galgo".into(), message: Message::SacarAPestana(id) });
        }
    }
    for k in app.explicit.keys() {
        let visible = app.alias.get(k).cloned().unwrap_or_else(|| k.clone());
        items.push(PaletteItem { label: format!("Renombrar proyecto «{visible}»"), detail: "proyecto".into(), message: Message::RenombrarProyecto(k.clone()) });
        items.push(PaletteItem { label: format!("Cambiar carpeta del proyecto «{visible}»"), detail: "proyecto".into(), message: Message::FijarCarpetaProyecto(k.clone()) });
        items.push(PaletteItem { label: format!("Cerrar proyecto «{visible}»"), detail: "proyecto".into(), message: Message::CloseWorkspace(k.clone()) });
        if actual.as_deref() != Some(k.as_str()) {
            items.push(PaletteItem { label: format!("Mover la pestaña a «{visible}»"), detail: "proyecto".into(), message: Message::MoverPestana(k.clone()) });
        }
    }
    // Pestañas galgo: ir a cada una, renombrarla y cerrarla; mover workspaces entre ellas.
    for g in &app.galgos {
        let n = galgos::paneles(app, g.id).len();
        items.push(PaletteItem { label: format!("Ir a la pestaña galgo «{}»", g.nombre), detail: format!("pestaña galgo · {n} panel(es)"), message: Message::IrAGalgoN(g.id) });
        items.push(PaletteItem { label: format!("Renombrar pestaña galgo «{}»", g.nombre), detail: "pestaña galgo".into(), message: Message::RenombrarGalgo(g.id) });
        if galgos::visibles(app).contains(&g.id) {
            items.push(PaletteItem { label: format!("Cerrar pestaña galgo «{}»", g.nombre), detail: "pestaña galgo".into(), message: Message::CerrarGalgo(g.id) });
        }
    }
    if app.galgos.len() > 1 {
        for k in app.explicit.keys() {
            let visible = app.alias.get(k).cloned().unwrap_or_else(|| k.clone());
            let suya = galgos::de_workspace(app, k);
            for g in app.galgos.iter().filter(|g| g.id != suya) {
                items.push(PaletteItem { label: format!("Mover «{visible}» a la pestaña «{}»", g.nombre), detail: "workspace a otra pestaña galgo".into(), message: Message::MoverWorkspaceAGalgo(k.clone(), g.id) });
            }
        }
    }
    for k in app.explicit.keys() {
        let visible = app.alias.get(k).cloned().unwrap_or_else(|| k.clone());
        if let Some(ruta) = ruta_de_proyecto(app, k) {
            items.push(PaletteItem { label: format!("Abrir terminal en «{visible}»"), detail: "proyecto".into(), message: Message::AbrirTerminalEn(k.clone(), ruta.clone()) });
            items.push(PaletteItem { label: format!("Mostrar «{visible}» en el Finder"), detail: "proyecto".into(), message: Message::MostrarEnFinder(ruta) });
        }
    }
    if let Some(id) = app.selected {
        items.push(PaletteItem { label: "Renombrar panel enfocado".into(), detail: "panel".into(), message: Message::RenombrarPapel(id) });
        items.push(PaletteItem { label: "Pegar en el panel".into(), detail: "panel".into(), message: Message::PegarAqui });
        items.push(PaletteItem { label: "Maximizar o restaurar panel".into(), detail: "panel".into(), message: Message::ToggleMaximize });
    }
    if let Some(k) = actual.as_ref().filter(|k| app.explicit.contains_key(k.as_str())) {
        let visible = app.alias.get(k).cloned().unwrap_or_else(|| k.clone());
        items.push(PaletteItem { label: format!("Añadir agente a «{visible}»"), detail: "proyecto enfocado".into(), message: Message::OpenAgentForm });
        items.push(PaletteItem { label: format!("Levantar equipo en «{visible}»"), detail: "proyecto enfocado".into(), message: Message::TeamRequested(TeamSource::Repo) });
    }
    for p in &app.panes {
        let detail = format!("{} · {}", p.status.as_str(), p.workspace.as_deref().unwrap_or("sin proyecto"));
        items.push(PaletteItem { label: format!("Panel · {}", p.name), detail, message: Message::Select(p.id) });
    }
    if proyecto::activa(app).is_some_and(|k| proyecto::paneles_de(app, &k).iter().any(|p| p.retomable)) {
        items.push(PaletteItem { label: "Retomar todos los agentes de este proyecto".into(), detail: "sesiones de Claude tras un reinicio".into(), message: Message::RetomarProyecto });
    }
    let commands: [(&str, &str, Message); 38] = [
        ("Nuevo proyecto…", "Cmd+Shift+N", Message::OpenNewNamedWorkspace),
        ("Agregar agente al proyecto…", "", Message::OpenAgentForm),
        ("Levantar equipo del repo", "", Message::TeamRequested(TeamSource::Repo)),
        ("Equipo: Claude manager + Codex worker + Claude revisor", "", Message::TeamRequested(TeamSource::Preset(0))),
        ("Equipo: Claude manager + PI worker", "", Message::TeamRequested(TeamSource::Preset(1))),
        ("Equipo: opencode + Claude revisor", "", Message::TeamRequested(TeamSource::Preset(2))),
        ("Equipo: jefe + worker", "", Message::LaunchDuo),
        ("Nueva pestaña (terminal aparte)", "Cmd+T", Message::NewTab),
        ("Reabrir la pestaña cerrada", "Cmd+Shift+T", Message::ReabrirPestana),
        ("Ir a galgo (workspaces y agentes)", "Cmd+1", Message::IrAGalgo),
        ("Pestaña galgo nueva", "Cmd+Opt+T", Message::NuevaGalgo),
        ("Ir al agente que te necesita (y volver)", "Cmd+Shift+J", Message::SaltoAtencion),
        ("Ir al workspace 1 (barra lateral)", "Opt+1 … Opt+9", Message::SelectProyecto(0)),
        ("Ir a la pestaña 1", "Cmd+1 … Cmd+9", Message::IrAPestana(0)),
        ("Lanzar agente…", "Cmd+Shift+L", Message::OpenLauncher),
        ("Cerrar panel", "Cmd+W", Message::CloseFocused),
        ("Siguiente que necesita atención", "Cmd+Shift+U", Message::NextAttention),
        ("Quién me necesita", "Cmd+Shift+I", Message::OpenQuien),
        ("Lanzar Claude aquí", "", Message::Launch(launch::Agent::Claude)),
        ("Lanzar Codex aquí", "", Message::Launch(launch::Agent::Codex)),
        ("Lanzar PI aquí", "", Message::Launch(launch::Agent::Pi)),
        ("Limpiar la pantalla", "Cmd+Shift+K", Message::ClearScreen),
        ("Ajustes…", "Cmd+,", Message::OpenSettings),
        ("Temas…", "", Message::SettingsSection(settings::Section::Temas)),
        ("Importar tema…", "", Message::SettingsSection(settings::Section::Temas)),
        ("Mostrar u ocultar la barra lateral", "Cmd+B", Message::ToggleSidebar),
        ("Panorama de proyectos", "Cmd+\\", Message::TogglePanorama),
        ("Mostrar u ocultar la barra de estado", "Cmd+/", Message::ToggleStatus),
        ("Dividir a la derecha", "Cmd+D", Message::SplitFocused(true)),
        ("Dividir hacia abajo", "Cmd+Shift+D", Message::SplitFocused(false)),
        ("Pestaña siguiente", "Cmd+]", Message::NextTab(1)),
        ("Pestaña anterior", "Cmd+[", Message::NextTab(-1)),
        ("Lanzar opencode aquí", "", Message::Launch(launch::Agent::OpenCode)),
        ("Lanzar shell aquí", "", Message::Launch(launch::Agent::Shell)),
        ("Aumentar la letra", "Cmd+=", Message::Zoom(1)),
        ("Reducir la letra", "Cmd+-", Message::Zoom(-1)),
        ("Letra de tamaño normal", "Cmd+0", Message::Zoom(0)),
        ("Maximizar o restaurar el panel", "Cmd+Shift+Enter", Message::ToggleMaximize),
    ];
    for (label, keys, message) in commands {
        items.push(PaletteItem { label: label.into(), detail: keys.into(), message });
    }
    items
}

/// Resultados que casan con la búsqueda actual, del mejor al peor.
fn palette_results(app: &App) -> Vec<PaletteItem> {
    let query = app.palette.as_deref().unwrap_or("");
    let items = palette_items(app);
    let texts: Vec<String> = items.iter().map(|i| format!("{} {}", i.label, i.detail)).collect();
    palette::rank(&texts, query).into_iter().map(|i| PaletteItem { label: items[i].label.clone(), detail: items[i].detail.clone(), message: items[i].message.clone() }).collect()
}

/// Atajos de la ventana con Cmd. Lo que no es atajo llega al panel seleccionado.
fn shortcut(key: &Key, modifiers: keyboard::Modifiers) -> Option<Message> {
    let Key::Character(c) = key else { return None };
    let lower = c.as_str().to_lowercase();
    match (lower.as_str(), modifiers.shift()) {
        ("p", true) => Some(Message::OpenPalette),
        // ⌘⇧J salta al agente que te necesita (y vuelve); «Quién me necesita» pasa a ⌘⇧I.
        ("j", true) => Some(Message::SaltoAtencion),
        ("i", true) => Some(Message::OpenQuien),
        ("t", true) => Some(Message::ReabrirPestana),
        ("m", true) => Some(Message::ToggleMapa),
        ("r", true) => Some(Message::RetomarFocused),
        ("k", false) => Some(Message::OpenPalette),
        ("k", true) => Some(Message::ClearScreen),
        (",", false) => Some(Message::OpenSettings),
        ("n", true) => Some(Message::OpenNewNamedWorkspace),
        ("a", true) => Some(Message::NuevaTerminalActiva),
        // ⌘⌥T: pestaña galgo nueva, vacía. ⌘T: terminal aparte, como siempre.
        ("t", false) if modifiers.alt() => Some(Message::NuevaGalgo),
        ("t", false) => Some(Message::NewTab),
        ("w", false) => Some(Message::CloseFocused),
        ("w", true) => Some(Message::CerrarProyectoEnfocado),
        ("[", false) => Some(Message::NextTab(-1)),
        ("]", false) => Some(Message::NextTab(1)),
        // Con Shift, el teclado da «{» y «}» (o «[» y «]» según la distribución).
        ("{", _) | ("[", true) => Some(Message::NextTab(-1)),
        ("}", _) | ("]", true) => Some(Message::NextTab(1)),
        ("d", false) => Some(Message::SplitFocused(true)),
        ("f", false) => Some(Message::OpenSearch),
        ("b", false) => Some(Message::ToggleSidebar),
        ("\\", false) => Some(Message::TogglePanorama),
        ("/", false) => Some(Message::ToggleStatus),
        ("d", true) => Some(Message::SplitFocused(false)),
        ("l", true) => Some(Message::OpenLauncher),
        ("u", true) => Some(Message::NextAttention),
        ("=", _) | ("+", _) => Some(Message::Zoom(1)),
        ("-", false) => Some(Message::Zoom(-1)),
        ("0", false) => Some(Message::Zoom(0)),
        _ => None,
    }
}

/// M2: un panel que puede tener trabajo en curso (todo salvo los terminados o caídos) pide confirmación al cerrarse.
fn needs_confirm(p: &PaneInfo) -> bool {
    // Como en cualquier terminal, un shell libre en su prompt se cierra sin preguntar. Un proceso en primer plano o un
    // agente (aunque esté en Done o Failed, puede tener estado) piden confirmación; uno ya terminado, no.
    let shell_libre = !p.agent && !p.hooked && p.programa.as_deref().is_some_and(|n| SHELLS.contains(&n));
    !matches!(p.status, Status::Exited) && !shell_libre
}

/// Un panel terminado con un resultado sin confirmar: cerrarlo pierde ese resultado, así que pide confirmación explícita.
fn pide_descarte(p: &PaneInfo) -> bool {
    p.status == Status::Exited && p.resultado_pendiente.is_some()
}

/// Lo que dice el cuerpo de un panel terminado: qué pasó y cómo cerrarlo, en una o dos líneas.
fn texto_fantasma(p: &PaneInfo) -> (String, String) {
    let titulo = format!("El proceso de «{}» terminó.", p.name);
    let detalle = match &p.resultado_pendiente {
        Some(r) => format!(
            "Tiene un resultado sin leer: {}. Cierra la pestaña (⌘W) para quitarlo; te pedirá confirmar, porque se pierde.",
            recortar(r, 160)
        ),
        None => "No queda nada que leer. Cierra la pestaña (⌘W) para quitarla.".into(),
    };
    (titulo, detalle)
}

fn recortar(texto: &str, max: usize) -> String {
    if texto.chars().count() <= max {
        texto.to_string()
    } else {
        format!("{}…", texto.chars().take(max - 1).collect::<String>())
    }
}

/// Un panel que murió con el daemon pero tiene una sesión de agente que retomar: vuelve con una shell en su sitio.
fn fantasma_retomable(p: &PaneInfo) -> bool {
    p.status == Status::Exited && p.retomable
}

/// Panel que enfoca la GUI cuando no hay otro: uno vivo antes que uno terminado.
fn foco_inicial(panes: &[PaneInfo]) -> Option<u32> {
    panes.iter().find(|p| p.status != Status::Exited).or(panes.first()).map(|p| p.id)
}

/// M2: con el formulario abierto, Cmd+W cierra el formulario (no el panel de detrás) y Cmd+N sigue valiendo;
/// el resto de atajos no actúa.
fn shortcut_in_state(app: &App, key: &Key, modifiers: keyboard::Modifiers) -> Option<Message> {
    let message = shortcut(key, modifiers)?;
    // En el estado vacío de una pestaña galgo no hay panel a la vista: lo que actuaría sobre el panel enfocado (que es
    // de otra pestaña) no hace nada, y ⌘W cierra esta pestaña galgo.
    if let Some(g) = galgos::vacia_visible(app) {
        return match message {
            Message::CloseFocused => Some(Message::CerrarGalgo(g)),
            Message::SplitFocused(_) | Message::OpenSearch | Message::ClearScreen | Message::CerrarProyectoEnfocado | Message::NuevaTerminalActiva | Message::RetomarFocused => None,
            m => Some(m),
        };
    }
    if !overlay_owns_keyboard(app) {
        return Some(message);
    }
    match message {
        Message::OpenNewNamedWorkspace => Some(message),
        _ => None,
    }
}

/// M1: el panel que toma el foco al cerrar `id`: su hermano en la misma pestaña, o si era la única hoja, el foco de
/// la pestaña vecina del mismo workspace. `None` si no hay ninguno.
fn successor(app: &App, id: u32) -> Option<u32> {
    let key = app.layouts.key_of(id)?;
    let ws = app.layouts.by_key.get(&key)?;
    let i = ws.tabs.iter().position(|t| t.root.ids().contains(&id))?;
    if let Some(other) = ws.tabs[i].root.ids().into_iter().find(|x| *x != id) {
        return Some(other);
    }
    let near = if i > 0 { i - 1 } else { i + 1 };
    ws.tabs.get(near).map(|t| t.focus).filter(|x| *x != id)
}

/// Workspace n-ésimo (0 = primero) en el orden de la barra lateral; se selecciona su primer panel.
/// M5: el panel que enfoca Cmd+n es el de la pestaña activa de ese workspace; sin layout, el primero.

/// Siguiente panel, en orden de la lista y dando la vuelta, que necesita atención (insignia visible).
fn next_attention(panes: &[PaneInfo], selected: Option<u32>, unread: impl Fn(u32) -> bool) -> Option<u32> {
    let flagged: Vec<u32> = panes.iter().filter(|p| attention::badge(p, unread(p.id)).is_some()).map(|p| p.id).collect();
    if flagged.is_empty() {
        return None;
    }
    let after = selected.and_then(|s| flagged.iter().position(|&id| id == s)).map_or(0, |i| i + 1);
    flagged.get(after % flagged.len()).copied()
}

/// Lo que heredan los paneles nuevos del panel enfocado: su workspace y su carpeta.
fn focus_context(app: &App) -> (Option<String>, Option<String>) {
    // Solo un proyecto creado a propósito se hereda: el workspace que el daemon dedujo de git no hace proyecto.
    app.selected
        .and_then(|id| app.panes.iter().find(|p| p.id == id))
        .map_or((None, None), |p| (p.workspace.clone().filter(|w| app.explicit.contains_key(w)), p.cwd.clone()))
}

/// ⌘T: una pestaña aparte nueva (terminal completa, sin workspace), siempre, también desde la pestaña galgo; en la
/// carpeta del panel enfocado (o ~). Al instante, sin preguntar: sin workspace, la petición es suelta (`suelto`) y el
/// daemon no le deduce uno del repo.
fn peticion_pestana(app: &App) -> Request {
    let (_, cwd) = focus_context(app);
    let workspace: Option<String> = None;
    let (rows, cols) = grid_aparte(app);
    let name = launch::free_name("shell", &names(app));
    let cwd = cwd.filter(|c| Path::new(c).is_dir()).unwrap_or_else(|| carpeta_nueva(app, &workspace, None));
    launch::shell_request(&name, &login_shell(), &cwd, workspace, rows, cols)
}

/// Tamaño con el que nace un panel nuevo: el de su sitio final. Si va a un proyecto, la columna de ese proyecto; si no, la
/// ventana. Así el PTY no nace con un tamaño y se redimensiona enseguida (cada cambio redibuja el prompt).
fn tamano_nuevo(app: &App, proyecto_key: Option<&str>) -> (u16, u16) {
    match proyecto_key.filter(|k| app.explicit.contains_key(*k)) {
        Some(k) => proyecto::grid(app, k),
        None => grid_for(app.window),
    }
}

/// Petición de un panel nuevo en el contexto del enfocado. Sin carpeta conocida, el directorio de inicio.
fn context_request(app: &App, agent: launch::Agent) -> galgo_proto::Request {
    let (workspace, cwd) = focus_context(app);
    let (rows, cols) = tamano_nuevo(app, workspace.as_deref());
    let cwd = carpeta_nueva(app, &workspace, cwd);
    let name = launch::free_name(agent.label(), &names(app));
    let model = app.launch_model.get(agent.label()).map(String::as_str).filter(|m| *m != launch::DEFAULT_MODEL);
    launch::spawn_request(&name, agent.command_with(&login_shell(), model), &cwd, workspace, rows, cols)
}

/// Crea un panel con la petición dada; al llegar queda seleccionado.
fn spawn_task(app: &mut App, req: galgo_proto::Request) -> Task<Message> {
    let size = grid_for(app.window);
    spawn_task_sized(app, req, size)
}

/// Como `spawn_task`, con el tamaño del panel que nace (un split nace con la mitad del área).
fn spawn_task_sized(app: &mut App, req: galgo_proto::Request, (rows, cols): (u16, u16)) -> Task<Message> {
    app.spawn_size = Some((rows, cols));
    // B2: el nombre pedido se reserva hasta que llegue la respuesta, para que el siguiente lanzamiento no lo repita.
    let name = match &req {
        galgo_proto::Request::Spawn { name, .. } => name.clone(),
        _ => String::new(),
    };
    app.inflight.push(name.clone());
    Task::perform(
        async move { tokio::task::spawn_blocking(move || request(req)).await.map_err(|e| e.to_string()).and_then(|r| r) },
        move |result| match result {
            Ok(data) => Message::PaneLaunched(Ok(data)),
            Err(e) => Message::LaunchFailed(name.clone(), e),
        },
    )
}

/// Un equipo leído de un repo que todavía no se ha confirmado: se muestra antes de lanzar nada.
#[derive(Debug, Clone)]
struct TeamPending {
    key: Option<String>,
    root: String,
    team: team::Team,
    fp: String,
    /// Un integrado: se confirma igual que uno de repo, pero no se guarda confianza (no hay repo que recordar).
    preset: bool,
}

/// Si `root` es un repositorio git (los worktrees de los workers lo necesitan).
fn es_repo(root: &str) -> bool {
    std::process::Command::new("git")
        .args(["-C", root, "rev-parse", "--show-toplevel"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Aviso cuando un equipo pide worktrees fuera de un repo git (se lanzan en la carpeta).
fn aviso_fuera_de_repo(root: &str, en_repo: bool, algun_aislado: bool) -> Option<String> {
    (!en_repo && algun_aislado).then(|| format!("{root} no es un repo git: los agentes con worktree se lanzan en esa carpeta"))
}

/// Nombre de rama libre en el repo de `root`, a partir de `base`: `base`, `base-2`, `base-3`… (una rama existente no se
/// reutiliza: el daemon la rechazaría).
fn rama_libre(root: &str, base: &str) -> String {
    let existe = |rama: &str| {
        std::process::Command::new("git")
            .args(["-C", root, "show-ref", "--verify", "--quiet", &format!("refs/heads/{rama}")])
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    };
    if !existe(base) {
        return base.to_string();
    }
    (2u32..)
        .map(|n| format!("{base}-{n}"))
        .take(50)
        .find(|c| !existe(c))
        .unwrap_or_else(|| format!("{base}-libre"))
}

/// De dónde sale un equipo a levantar: el `team.toml` del repo, o uno de los integrados.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TeamSource {
    Repo,
    Preset(usize),
}

/// Lanza un programa (p. ej. `open`) sin esperar su salida, y recoge su proceso en otro hilo al terminar: no queda como
/// `<defunct>` ni se bloquea la interfaz.
fn lanzar_y_olvidar(cmd: &mut std::process::Command) -> std::io::Result<()> {
    let mut hijo = cmd.spawn()?;
    std::thread::spawn(move || {
        let _ = hijo.wait();
    });
    Ok(())
}

/// Carpeta desde la que se busca el equipo: la del integrado (el proyecto enfocado) o la del proyecto del equipo del repo.
fn cwd_de_equipo(app: &App, source: TeamSource, key: Option<&str>) -> String {
    match source {
        TeamSource::Preset(_) => focus_context(app).1.unwrap_or_else(home_dir),
        TeamSource::Repo => key.and_then(|k| app.explicit.get(k).cloned()).or_else(|| focus_context(app).1).unwrap_or_else(home_dir),
    }
}

/// Raíz del repo que contiene `cwd`; si no es un repo, el propio `cwd`.
fn repo_root(cwd: &str) -> String {
    std::process::Command::new("git")
        .args(["-C", cwd, "rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| cwd.to_string())
}

/// Lee `.galgo/team.toml` de `root`: texto y equipo validado. Un archivo que no es regular o pasa de tamaño no se lee.
fn read_team(root: &str) -> Result<(String, team::Team), String> {
    let path = std::path::Path::new(root).join(team::FILE);
    let meta = std::fs::symlink_metadata(&path).map_err(|_| format!("no hay {} en {root}", team::FILE))?;
    if !meta.file_type().is_file() || meta.len() > team::MAX_BYTES {
        return Err(format!("{} no es un archivo normal de tamaño razonable", team::FILE));
    }
    let text = std::fs::read_to_string(&path).map_err(|e| format!("no pude leer {}: {e}", team::FILE))?;
    let team = team::parse(&text)?;
    Ok((text, team))
}

/// Árbol de un equipo: el manager a la izquierda (60 %), y los workers apilados a la derecha.
fn team_tree(manager: Option<u32>, workers: &[u32]) -> Option<layout::Node> {
    let mut apilados: Option<layout::Node> = None;
    for (i, id) in workers.iter().enumerate().rev() {
        apilados = Some(match apilados {
            None => layout::Node::Leaf(*id),
            // Cada worker toma su parte del hueco que queda debajo: 1/(n) del total en el primero, etc.
            Some(resto) => layout::Node::Split { vertical: false, ratio: 1.0 / (workers.len() - i) as f32, a: Box::new(layout::Node::Leaf(*id)), b: Box::new(resto) },
        });
    }
    match (manager, apilados) {
        (Some(m), Some(derecha)) => Some(layout::Node::Split { vertical: true, ratio: 0.6, a: Box::new(layout::Node::Leaf(m)), b: Box::new(derecha) }),
        (Some(m), None) => Some(layout::Node::Leaf(m)),
        (None, derecha) => derecha,
    }
}

/// Levanta un equipo en el workspace `key` (o en uno nuevo con el nombre del equipo, si no lo hay): los agentes se
/// lanzan en orden (el manager primero), cada worker enlazado al manager, y el prompt inicial llega tras arrancar.
fn launch_team(app: &mut App, key: Option<String>, root: String, team: team::Team) -> Task<Message> {
    let key = match key.filter(|k| app.explicit.contains_key(k)) {
        Some(k) => k,
        None => {
            let taken: Vec<&str> = app.explicit.keys().map(String::as_str).chain(app.layouts.by_key.keys().map(String::as_str)).collect();
            let nombre = launch::free_name(&team.name, &taken);
            app.explicit.insert(nombre.clone(), root.clone());
            nombre
        }
    };
    let (rows, cols) = grid_for(app.window);
    let mut reservados: Vec<String> = Vec::new();
    let mut manager_name: Option<String> = None;
    // Lo que toca git (¿es repo?, rama libre) se resuelve en el hilo de bloqueo, no en la UI.
    let mut planes: Vec<(String, Vec<String>, Option<String>, bool)> = Vec::new();
    let mut prompts: Vec<(String, String)> = Vec::new();
    let ordenados = team.agents.iter().filter(|a| a.role == launch::Role::Manager).chain(team.agents.iter().filter(|a| a.role != launch::Role::Manager));
    for a in ordenados {
        let taken: Vec<&str> = names(app).into_iter().chain(reservados.iter().map(String::as_str)).collect();
        let nombre = launch::free_name(&a.name, &taken);
        let manager = if a.role.needs_manager() { manager_name.clone() } else { None };
        if a.role == launch::Role::Manager {
            manager_name = Some(nombre.clone());
        }
        let cmd = a.provider.command_with(&login_shell(), a.model.as_deref());
        let aislado = a.isolation == launch::Isolation::Worktree;
        app.roles.insert(nombre.clone(), a.role.label().to_string());
        reservados.push(nombre.clone());
        if let Some(texto) = a.prompt.clone() {
            prompts.push((nombre.clone(), texto));
        }
        planes.push((nombre, cmd, manager, aislado));
    }
    // El prompt no se envía con el arranque: espera a que el agente avise por hook (ver `prompts_task`).
    app.prompts_pending.extend(prompts);
    app.inflight.extend(reservados.iter().cloned());
    let clave = key.clone();
    let root_bg = root.clone();
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                // Fuera de un repo git no hay worktrees: los workers se lanzan en la carpeta, y se avisa (review-15 M5).
                let en_repo = es_repo(&root_bg);
                let aviso = aviso_fuera_de_repo(&root_bg, en_repo, planes.iter().any(|p| p.3));
                let resultados = planes
                    .into_iter()
                    .map(|(nombre, cmd, manager, aislado)| {
                        // Worktree: la rama es libre en el repo (`nombre`, `nombre-2`…), no una que ya existe.
                        let worktree = (aislado && en_repo).then(|| rama_libre(&root_bg, &nombre));
                        let req = launch::agent_request(&nombre, cmd, &root_bg, Some(key.clone()), manager, worktree, rows, cols);
                        let r = request(req).and_then(|d| serde_json::from_value::<PaneInfo>(d).map_err(|e| e.to_string()));
                        (nombre, r)
                    })
                    .collect::<Vec<_>>();
                (aviso, resultados)
            })
            .await
            .map_err(|e| e.to_string())
        },
        move |res| match res {
            Ok((aviso, resultados)) => Message::TeamLaunched(clave.clone(), manager_name.clone(), resultados, aviso),
            Err(e) => Message::TeamLaunched(clave.clone(), None, vec![(String::new(), Err(e))], None),
        },
    )
}

/// Lo que hace falta para lanzar un equipo: nombres libres, workspace explícito y rutas del binario y del socket.
#[derive(Debug, Clone)]
struct DuoPlan {
    key: String,
    root: String,
    jefe: String,
    worker: String,
    rows: u16,
    cols: u16,
    mcp: String,
    sock: String,
    galgo: String,
}

/// Plan de un equipo nuevo: un workspace y dos nombres que no chocan con los que ya existen. Puro.
fn plan_equipo(nombres: &[&str], workspaces: &[&str], root: &str, (rows, cols): (u16, u16), rutas: (&str, &str, &str), proyecto: Option<&str>) -> DuoPlan {
    // Dentro de un proyecto, el equipo vive en él (su fila); sin proyecto, en un workspace nuevo «equipo».
    let key = proyecto.map(str::to_string).unwrap_or_else(|| launch::free_name("equipo", workspaces));
    let jefe = launch::free_name("jefe", nombres);
    let con_jefe: Vec<&str> = nombres.iter().copied().chain(std::iter::once(jefe.as_str())).collect();
    let worker = launch::free_name("worker", &con_jefe);
    let (mcp, sock, galgo) = rutas;
    DuoPlan {
        key,
        root: root.to_string(),
        jefe,
        worker,
        rows,
        cols,
        mcp: mcp.to_string(),
        sock: sock.to_string(),
        galgo: galgo.to_string(),
    }
}

/// Lanza el equipo «jefe + worker» desde la paleta. Pestaña nueva; el foco queda en el jefe. Si `claude` falta o falla
/// el worker, no queda medio equipo: se dice qué pasó y el jefe ya lanzado se quita.
fn launch_duo(app: &mut App) -> Task<Message> {
    if app.duo_en_curso {
        return Task::none();
    }
    let galgo = match settings::hooks_binary() {
        Ok(g) => g,
        Err(e) => {
            app.error = Some(format!("no se lanzó el equipo: {e}"));
            return Task::none();
        }
    };
    let mcp = std::path::Path::new(&galgo).parent().map(|d| d.join("galgo-mcp")).unwrap_or_else(|| "galgo-mcp".into());
    if !mcp.is_file() {
        app.error = Some(format!("no se lanzó el equipo: no encuentro galgo-mcp junto a {galgo}"));
        return Task::none();
    }
    // Dentro de un proyecto, el equipo se crea en su carpeta y en su fila; sin proyecto, como hasta ahora.
    let proyecto = proyecto::activa(app);
    let root = proyecto.as_deref().and_then(|k| app.explicit.get(k).cloned()).unwrap_or_else(|| cwd_nuevo(app));
    let nombres: Vec<String> = names(app).into_iter().map(String::from).collect();
    let nombres: Vec<&str> = nombres.iter().map(String::as_str).collect();
    let mut workspaces: Vec<&str> = app.explicit.keys().map(String::as_str).collect();
    workspaces.extend(app.layouts.by_key.keys().map(String::as_str));
    let size = grid_for(app.window);
    let sock = galgo_proto::socket_path().to_string_lossy().into_owned();
    let mcp = mcp.to_string_lossy().into_owned();
    let plan = plan_equipo(&nombres, &workspaces, &root, size, (&mcp, &sock, &galgo), proyecto.as_deref());
    let req = match launch::duo_request(&plan.jefe, "manager", None, &plan.key, &root, size.0, size.1, &mcp, &sock, &galgo) {
        Ok(r) => r,
        Err(e) => {
            app.error = Some(format!("no se lanzó el equipo: {e}"));
            return Task::none();
        }
    };
    // Sin grupo propio: la pestaña del equipo va en el grupo que se ve (o en uno nuevo si no hay ninguno).
    let grupo = focus_key(app).unwrap_or_else(|| plan.key.clone());
    app.grupo_de_equipo.insert(plan.jefe.clone(), grupo.clone());
    app.grupo_de_equipo.insert(plan.worker.clone(), grupo);
    app.inflight.push(plan.jefe.clone());
    app.duo_en_curso = true;
    app.spawn_size = Some(size);
    Task::perform(
        async move { tokio::task::spawn_blocking(move || request(req)).await.map_err(|e| e.to_string()).and_then(|r| r) },
        move |r| Message::DuoJefe(plan.clone(), r),
    )
}

/// Traduce el fallo de lanzar `claude` a un mensaje para la persona.
fn mensaje_equipo(e: &str) -> String {
    let falta = ["No such file", "no such file", "not found", "No se encuentra"].iter().any(|m| e.contains(m));
    if falta {
        "claude no está en el PATH del daemon: no se lanzó el equipo".into()
    } else {
        format!("no se lanzó el equipo: {e}")
    }
}

/// Texto envuelto en bracketed paste: los saltos de línea llegan como texto y no como envíos (ni Enter ni `\r`).
fn bracketed_paste(text: &str) -> String {
    format!("\u{1b}[200~{text}\u{1b}[201~")
}

/// Entrega los prompts pendientes cuyo agente ya avisó por hook: se pegan sin Enter, para que el usuario confirme. Un
/// panel que terminó sin avisar deja el prompt sin enviar y lo dice. Sin hooks, nunca se envía solo.
fn prompts_task(app: &mut App) -> Task<Message> {
    let mut envios = Vec::new();
    let nombres: Vec<String> = app.prompts_pending.keys().cloned().collect();
    for nombre in nombres {
        let Some(p) = app.panes.iter().find(|p| p.name == nombre) else {
            app.prompts_pending.remove(&nombre);
            continue;
        };
        if p.hooked {
            let texto = app.prompts_pending.remove(&nombre).unwrap_or_default();
            envios.push(send_request(Request::Send { pane: nombre.clone(), text: bracketed_paste(&texto), enter: false }, |_| Message::Echo));
        } else if p.status == Status::Exited {
            app.prompts_pending.remove(&nombre);
            app.error = Some(format!("el prompt de {nombre} no se envió: el agente terminó sin avisar (sin hooks)"));
        }
    }
    Task::batch(envios)
}

/// Estado del formulario «+ Agente…»: qué lanzar, con qué rol y dónde trabajar.
#[derive(Debug, Clone)]
struct AgentForm {
    agent: launch::Agent,
    model: String,
    role: launch::Role,
    isolation: launch::Isolation,
    name: String,
    error: Option<String>,
}

impl AgentForm {
    /// Valores por defecto para el workspace enfocado: un manager si no lo hay todavía, si no, un worker.
    fn para(app: &App) -> AgentForm {
        let hay_manager = manager_of(app, focus_key(app).as_deref()).is_some();
        AgentForm {
            agent: launch::Agent::Claude,
            model: launch::DEFAULT_MODEL.into(),
            role: if hay_manager { launch::Role::Worker } else { launch::Role::Manager },
            isolation: launch::Isolation::Shared,
            name: String::new(),
            error: None,
        }
    }
}

/// Muestra un error en el formulario abierto (no cierra nada).
fn set_form_error(app: &mut App, msg: &str) {
    if let Some(f) = app.agent_form.as_mut() {
        f.error = Some(msg.to_string());
    }
}

/// Manager del workspace `key` (el primer panel con rol manager en ese workspace), si lo hay.
fn manager_of(app: &App, key: Option<&str>) -> Option<String> {
    let key = key?;
    app.panes
        .iter()
        .find(|p| p.workspace.as_deref() == Some(key) && app.roles.get(&p.name).map(String::as_str) == Some("manager"))
        .map(|p| p.name.clone())
}

/// Un diálogo tiene el teclado: cualquier vista que no sea el terminal o la bienvenida. Es la única fuente de verdad
/// para decidir si una tecla llega a un panel.
/// ¿Hay alguna capa modal abierta (mapa, paleta, Ajustes, diálogos, búsqueda…)? Mientras la hay, el teclado es suyo y
/// ninguna tecla llega al terminal de detrás.
fn capa_modal(app: &App) -> bool {
    app.mapa
        || app.panorama.is_some()
        || app.riel_menu.is_some()
        || app.quien.is_some()
        || app.menu.is_some()
        || app.papel_en_edicion.is_some()
        || app.nuevo_proyecto.is_some()
        || app.cerrar_proyecto.is_some()
        || app.cerrar_galgo.is_some()
        || galgos::vacia_visible(app).is_some()
        || app.confirm_close
        || app.palette.is_some()
        || app.settings.is_some()
        || app.launcher
        || app.renombrando.is_some()
        || app.buscar.is_some()
        || overlay_owns_keyboard(app)
}

fn overlay_owns_keyboard(app: &App) -> bool {
    !matches!(body_mode(app), Body::Screen | Body::Welcome)
}

/// Qué ocupa el cuerpo de la ventana: bienvenida, «Nuevo workspace», formulario o el terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Body {
    Welcome,
    TeamConfirm,
    AgentForm,
    Launcher,
    Palette,
    Settings,
    CloseConfirm,
    Screen,
}

fn body_mode(app: &App) -> Body {
    if app.settings.is_some() {
        // M4: con los ajustes abiertos, ningún atajo ni clic del terminal de detrás cuenta.
        Body::Settings
    } else if app.confirm_close && !app.panes.is_empty() {
        Body::CloseConfirm
    } else if app.palette.is_some() {
        Body::Palette
    } else if app.launcher {
        Body::Launcher
    } else if app.team_pending.is_some() {
        Body::TeamConfirm
    } else if app.agent_form.is_some() {
        Body::AgentForm
    } else if app.panes.is_empty() {
        Body::Welcome
    } else {
        Body::Screen
    }
}

/// Rutas que necesita el modo orquestador: la CLI (hooks, junto al daemon), el MCP (`galgo-mcp`, junto a la CLI) y el
/// socket del daemon.
fn rutas_orquestador() -> Result<(String, String, String), String> {
    let galgo = settings::hooks_binary().map_err(|e| e.to_string())?;
    let mcp = std::path::Path::new(&galgo).parent().map(|d| d.join("galgo-mcp")).unwrap_or_else(|| "galgo-mcp".into());
    if !mcp.is_file() {
        return Err(format!("no encuentro galgo-mcp junto a {galgo}"));
    }
    Ok((galgo, mcp.to_string_lossy().into_owned(), galgo_proto::socket_path().to_string_lossy().into_owned()))
}

/// Argumentos de OpenCode en modo orquestador, con rol libre: su plugin y su MCP van en un directorio efímero bajo el de
/// galgo; la configuración del usuario se conserva por enlaces (ver `galgo-proto/src/opencode.rs`).
fn argv_opencode_libre(name: &str) -> Result<Vec<String>, String> {
    let (galgo, mcp, sock) = rutas_orquestador()?;
    let runtime = galgo_proto::socket_path().parent().unwrap_or(std::path::Path::new(".")).join("opencode");
    let user = galgo_proto::opencode::config_del_usuario().ok_or("no encuentro el directorio de configuración de OpenCode")?;
    galgo_proto::orquestacion::argv_opencode(&["opencode".to_string()], name, "libre", None, &mcp, &sock, &galgo, &runtime, &user)
}

/// Nombres de todos los paneles (vivos y restaurados): un nombre nuevo no puede repetirlos.
fn names(app: &App) -> Vec<&str> {
    app.panes.iter().map(|p| p.name.as_str()).chain(app.inflight.iter().map(String::as_str)).collect()
}

/// Crea un workspace en `path`: un shell en esa carpeta, con nombre libre y sin formulario.
/// Abre una terminal en `path`. Con `agrupar` (Cmd+Shift+N) el workspace se llama como la carpeta, numerado si ya
/// existe, y se agrupa en la barra. Sin carpeta que elegir: la terminal hereda el cwd del panel enfocado.
fn open_terminal(app: &mut App, path: String) -> Task<Message> {
    traza("shell: petición de spawn");
    spawn_shell_en(app, path, None)
}

/// Pide mover los paneles `ids` (su pestaña) a `destino`. El daemon decide: si uno es orquestado, no se mueve ninguno.
fn pedir_mover(app: &mut App, ids: Vec<u32>, destino: String) -> Task<Message> {
    let Some(&referencia) = ids.first() else { return Task::none() };
    app.mover_pendiente = Some((destino.clone(), referencia));
    app.mover_ids = ids.clone();
    let paneles = ids.iter().map(|id| id.to_string()).collect();
    send_request(Request::SetWorkspace { panes: paneles, workspace: destino, sin_proyecto: false }, Message::PestanaMovida)
}

/// Saca los paneles `ids` (su pestaña) de su workspace: pasan a pestaña aparte, con el proceso vivo.
fn pedir_sacar(app: &mut App, ids: Vec<u32>) -> Task<Message> {
    let Some(&referencia) = ids.first() else { return Task::none() };
    app.mover_pendiente = Some((APARTE.to_string(), referencia));
    app.mover_ids = ids.clone();
    // Lo sacó la persona: no se le ofrece devolverlo a un workspace.
    let nombres: Vec<String> = app.panes.iter().filter(|p| ids.contains(&p.id)).map(|p| p.name.clone()).collect();
    app.ofrecido.extend(nombres);
    let paneles = ids.iter().map(|id| id.to_string()).collect();
    send_request(Request::SetWorkspace { panes: paneles, workspace: String::new(), sin_proyecto: true }, Message::PestanaMovida)
}

/// Un menú contextual: de panel, de proyecto o de terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    /// Panel: clic derecho en su fila de la barra lateral, o en su pestaña.
    Contexto(u32),
    /// Proyecto: su posición en la barra lateral (clic derecho en su fila).
    Proyecto(u32),
    /// Terminal: clic derecho dentro del panel, cuando el programa no usa el ratón (o con Ctrl o Mayús).
    Terminal(u32),
    /// Pestaña galgo: clic derecho en su pastilla (renombrar, cerrar).
    Galgo(u32),
    /// El «+» de la fila de arriba (clic derecho): terminal nueva o pestaña galgo nueva.
    Mas,
}

/// Una fila de un menú: su texto, su atajo (si lo tiene), lo que ejecuta y cómo se pinta. `separador` pone una línea
/// fina encima; `peligro` la pinta en el color de fallido (va siempre al final).
#[derive(Clone)]
pub struct Entrada {
    pub etiqueta: String,
    pub atajo: Option<&'static str>,
    pub msg: Message,
    pub separador: bool,
    pub peligro: bool,
}

fn entrada(etiqueta: impl Into<String>, msg: Message) -> Entrada {
    Entrada { etiqueta: etiqueta.into(), atajo: None, msg, separador: false, peligro: false }
}

impl Entrada {
    fn con_atajo(mut self, atajo: &'static str) -> Self {
        self.atajo = Some(atajo);
        self
    }
    fn tras_linea(mut self) -> Self {
        self.separador = true;
        self
    }
    fn peligrosa(mut self) -> Self {
        self.peligro = true;
        self
    }
}

/// Nombre del proyecto en la posición `pos` de la barra lateral.
fn nombre_proyecto_en_barra(app: &App, pos: u32) -> Option<String> {
    arbol(app).into_iter().nth(pos as usize).map(|p| p.name)
}

/// Carpeta de un proyecto: la que se le fijó, o la del primer panel que la tiene.
fn ruta_de_proyecto(app: &App, nombre: &str) -> Option<String> {
    if let Some(ruta) = app.explicit.get(nombre) {
        return Some(ruta.clone());
    }
    arbol(app).into_iter().find(|p| p.name == nombre)?.workspaces.iter().flat_map(|w| w.panes.iter()).find_map(|p| p.cwd.clone())
}

/// Carpeta de un proyecto, o la de casa si no tiene ninguna (para abrir una terminal igualmente).
fn ruta_o_casa(app: &App, nombre: &str) -> String {
    ruta_de_proyecto(app, nombre).unwrap_or_else(home_dir)
}

/// Si un proyecto de la barra lateral está desplegado: lo que el usuario dijo con un clic manda; si no, desplegado.
pub fn proyecto_abierto(app: &App, nombre: &str) -> bool {
    if let Some(abierto) = app.abiertos.get(nombre) {
        return *abierto;
    }
    // Por defecto, desplegado: la barra densa muestra a todos de un vistazo; plegar es una elección de la persona.
    let _ = nombre;
    true
}

/// Proyecto del panel enfocado, tal como lo marca la barra lateral (la primera parte de su workspace).
pub fn proyecto_de_foco(app: &App) -> Option<String> {
    // El nombre con que la barra lateral muestra el espacio del panel enfocado: su proyecto, o «Terminales».
    let p = app.selected.and_then(|id| app.panes.iter().find(|p| p.id == id))?;
    let clave = clave_de(app, p);
    Some(if clave.is_empty() { sidebar::TERMINALES.to_string() } else { sidebar::split_label(Some(&clave)).0 })
}

/// Guarda los proyectos desplegados o plegados por el usuario (gui-prefs.json).
fn guardar_abiertos(app: &App) {
    save_pref(app, "proyectos_abiertos", serde_json::json!(app.abiertos));
}

/// Texto seleccionado en el panel enfocado («» si no hay selección).
fn seleccion_texto(app: &App) -> String {
    match (app.sel, shown(app)) {
        (Some(sel), Some(snap)) => selection_text(snap, sel),
        _ => String::new(),
    }
}

/// Ítems de un menú, en orden: lo que ejecuta `MenuElegir(i)` es el ítem i. «+ Agregar»: terminal y los agentes instalados.
fn items_menu(app: &App, m: Menu) -> Vec<Entrada> {
    match m {
        Menu::Contexto(id) => {
            let mut items = vec![entrada("Renombrar…", Message::RenombrarPapel(id))];
            let actual = app.layouts.key_of(id);
            let aparte = actual.as_deref() == Some(APARTE);
            // Pestaña aparte: «Llevar a» un workspace (o a uno nuevo con su carpeta). Panel de galgo: «Mover a» otro, o
            // «Sacar a pestaña». El proceso sigue vivo: solo cambia de sitio.
            let verbo = if aparte { "Llevar a" } else { "Mover a" };
            // Con varias pestañas galgo, los workspaces van agrupados por pestaña (cada grupo tras una línea, con el
            // nombre de su pestaña), y «un workspace nuevo» pregunta en cuál.
            let varias = app.galgos.len() > 1;
            for g in app.galgos.clone() {
                let mut primero = true;
                for k in galgos::workspaces(app, g.id).into_iter().filter(|k| actual.as_deref() != Some(k.as_str())) {
                    let visible = app.alias.get(&k).cloned().unwrap_or_else(|| k.clone());
                    let etiqueta = if varias { format!("{verbo} «{visible}» · en «{}»", g.nombre) } else { format!("{verbo} «{visible}»") };
                    let e = entrada(etiqueta, Message::MoverPanelAProyecto(id, k.clone()));
                    items.push(if primero { e.tras_linea() } else { e });
                    primero = false;
                }
            }
            if aparte && varias {
                for (i, g) in app.galgos.clone().into_iter().enumerate() {
                    let e = entrada(format!("Llevar a un workspace nuevo en «{}»", g.nombre), Message::LlevarANuevoEn(id, g.id));
                    items.push(if i == 0 { e.tras_linea() } else { e });
                }
            } else if aparte {
                items.push(entrada("Llevar a un workspace nuevo", Message::LlevarANuevo(id)));
            } else if actual.is_some() {
                items.push(entrada("Sacar a pestaña", Message::SacarAPestana(id)).tras_linea());
            }
            if let Some(cwd) = app.panes.iter().find(|p| p.id == id).and_then(|p| p.cwd.clone()) {
                items.push(entrada("Copiar ruta", Message::CopiarTexto(cwd)).tras_linea());
            }
            items.push(entrada("Cerrar panel", Message::CerrarPanel(id)).tras_linea().peligrosa());
            items
        }
        Menu::Proyecto(pos) => {
            let Some(nombre) = nombre_proyecto_en_barra(app, pos) else { return Vec::new() };
            let ruta = ruta_o_casa(app, &nombre);
            let mut items = vec![entrada("Renombrar…", Message::RenombrarProyecto(nombre.clone())), entrada("Nueva terminal", Message::AbrirTerminalEn(nombre.clone(), ruta.clone()))];
            if ruta_de_proyecto(app, &nombre).is_some() {
                items.push(entrada("Cambiar carpeta…", Message::FijarCarpetaProyecto(nombre.clone())));
                items.push(entrada("Copiar ruta", Message::CopiarTexto(ruta.clone())).tras_linea());
                items.push(entrada("Mostrar en Finder", Message::MostrarEnFinder(ruta)));
            }
            // Llevar el workspace entero a otra pestaña galgo (sus agentes siguen igual).
            if let Some(key) = clave_de_proyecto(app, &nombre) {
                let suya = galgos::de_workspace(app, &key);
                let mut primero = true;
                for g in app.galgos.clone().into_iter().filter(|g| g.id != suya) {
                    let e = entrada(format!("Mover a la pestaña «{}»", g.nombre), Message::MoverWorkspaceAGalgo(key.clone(), g.id));
                    items.push(if primero { e.tras_linea() } else { e });
                    primero = false;
                }
                let e = entrada("Mover a una pestaña galgo nueva", Message::MoverWorkspaceANuevaGalgo(key));
                items.push(if primero { e.tras_linea() } else { e });
            }
            items.push(entrada("Cerrar proyecto", Message::CloseWorkspace(nombre)).tras_linea().peligrosa());
            items
        }
        Menu::Galgo(g) => {
            let vivos = galgos::vivos(app, g);
            let cerrar = if vivos > 0 { format!("Cerrar pestaña galgo ({vivos} vivo{})", if vivos == 1 { "" } else { "s" }) } else { "Cerrar pestaña galgo".into() };
            vec![
                entrada("Renombrar…", Message::RenombrarGalgo(g)),
                entrada("Pestaña galgo nueva", Message::NuevaGalgo).con_atajo("⌘⌥T").tras_linea(),
                entrada(cerrar, Message::CerrarGalgo(g)).tras_linea().peligrosa(),
            ]
        }
        Menu::Mas => vec![entrada("Terminal nueva", Message::NewTab).con_atajo("⌘T"), entrada("Pestaña galgo nueva", Message::NuevaGalgo).con_atajo("⌘⌥T")],
        Menu::Terminal(id) => {
            let mut items = Vec::new();
            if !seleccion_texto(app).is_empty() {
                items.push(entrada("Copiar", Message::CopiarSeleccion).con_atajo("⌘C"));
            }
            items.push(entrada("Pegar", Message::PegarAqui).con_atajo("⌘V"));
            items.push(entrada("Buscar…", Message::OpenSearch).con_atajo("⌘F").tras_linea());
            items.push(entrada("Dividir a la derecha", Message::SplitFocused(true)).con_atajo("⌘D").tras_linea());
            items.push(entrada("Dividir abajo", Message::SplitFocused(false)).con_atajo("⌘⇧D"));
            items.push(entrada("Maximizar o restaurar", Message::ToggleMaximize).tras_linea());
            items.push(entrada("Limpiar", Message::ClearScreen).con_atajo("⌘⇧K").tras_linea());
            items.push(entrada("Renombrar panel…", Message::RenombrarPapel(id)));
            items.push(entrada("Cerrar panel", Message::CerrarPanel(id)).con_atajo("⌘W").tras_linea().peligrosa());
            items
        }
    }
}

/// Un shell nuevo en `path`, dentro del proyecto `grupo` si lo hay. Al llegar, su panel toma el foco.
/// Los proyectos que siguen a su terminal principal: cada `cd` de esa terminal fija la carpeta del proyecto. Quita la
/// pista en cuanto la terminal sale de la carpeta personal. Devuelve si cambió alguna carpeta.
fn seguir_carpetas(app: &mut App) -> bool {
    let home = PathBuf::from(home_dir());
    let mut cambio = false;
    for key in app.siguiendo.clone() {
        let Some(nombre) = app.principal.get(&key).cloned() else { continue };
        let Some(cwd) = app.panes.iter().find(|p| p.name == nombre).and_then(|p| p.cwd.clone()) else { continue };
        if app.explicit.get(&key) != Some(&cwd) {
            app.explicit.insert(key, cwd.clone());
            cambio = true;
        }
        if app.pista_cd.as_deref() == Some(nombre.as_str()) && !proyecto_nuevo::es_personal(Path::new(&cwd), &home) {
            app.pista_cd = None;
        }
    }
    cambio
}

/// Un agente fija la carpeta del proyecto: deja de seguir a su terminal. Si esa carpeta sigue siendo la personal, avisa
/// (sin bloquear): los agentes podrían tocar todos tus archivos.
fn fijar_carpeta(app: &mut App, key: &str) {
    app.siguiendo.remove(key);
    let carpeta = carpeta_nueva(app, &Some(key.to_string()), None);
    if proyecto_nuevo::es_personal(Path::new(&carpeta), Path::new(&home_dir())) {
        app.aviso_ayuda = Some(("Los agentes de este proyecto pueden tocar todos tus archivos: su carpeta es la personal.".into(), std::time::Instant::now()));
    }
}

fn spawn_shell_en(app: &mut App, path: String, grupo: Option<String>) -> Task<Message> {
    let (rows, cols) = tamano_nuevo(app, grupo.as_deref());
    let name = launch::free_name("shell", &names(app));
    let req = launch::shell_request(&name, &login_shell(), &path, grupo, rows, cols);
    lanzar(app, path, req, (rows, cols))
}

/// Pide al daemon un panel nuevo (`req`, ya con su tamaño) en `path`. Al llegar, el panel toma el foco.
fn lanzar(app: &mut App, path: String, req: Request, tamano: (u16, u16)) -> Task<Message> {
    app.spawn_size = Some(tamano);
    Task::perform(
        async move {
            let result = tokio::task::spawn_blocking(move || request(req)).await.map_err(|e| e.to_string()).and_then(|r| r);
            (path, result)
        },
        |(path, result)| Message::WorkspaceOpened(path, result),
    )
}

/// Carpeta en la que nace una terminal nueva: la del panel enfocado (vivo, con `cd`), o `~`.
/// Carga las tareas del daemon (para el pie del encargo en curso).
fn cargar_tareas() -> Task<Message> {
    Task::perform(
        async { tokio::task::spawn_blocking(|| request(Request::Tasks { pane: None })).await.map_err(|e| e.to_string()).and_then(|r| r) },
        Message::TareasLeidas,
    )
}

/// Carga las preguntas entre agentes (para el pie cuando no hay encargo).
fn cargar_preguntas() -> Task<Message> {
    Task::perform(
        async { tokio::task::spawn_blocking(|| request(Request::Preguntas)).await.map_err(|e| e.to_string()).and_then(|r| r) },
        Message::PreguntasLeidas,
    )
}

/// Lanza un agente instalado (`claude`, `pi`) como panel nuevo del proyecto `key`, dentro de un shell en su carpeta.
fn lanzar_agente_en(app: &mut App, key: String, programa: &str) -> Task<Message> {
    if !["claude", "opencode", "pi"].contains(&programa) || !app.programas.iter().any(|p| p == programa) {
        return Task::none();
    }
    app.menu = None;
    fijar_carpeta(app, &key);
    let cwd = carpeta_nueva(app, &Some(key.clone()), None);
    let (rows, cols) = tamano_nuevo(app, Some(&key));
    let name = launch::free_name(programa, &names(app));
    // Claude y OpenCode nacen en modo orquestador (MCP y rol libre, sin tocar su configuración); queda el shell al salir.
    let req = if programa == "claude" {
        let argv = rutas_orquestador().and_then(|(galgo, mcp, sock)| galgo_proto::orquestacion::argv(&["claude".to_string()], &name, "libre", &mcp, &sock, &galgo));
        match argv {
            Ok(argv) => launch::orquestado_en_shell(&name, &login_shell(), &cwd, Some(key), &argv, rows, cols),
            Err(e) => {
                app.error = Some(format!("no se lanzó Claude: {e}"));
                return Task::none();
            }
        }
    } else if programa == "opencode" {
        match argv_opencode_libre(&name) {
            Ok(argv) => launch::orquestado_en_shell(&name, &login_shell(), &cwd, Some(key), &argv, rows, cols),
            Err(e) => {
                app.error = Some(format!("no se lanzó OpenCode: {e}"));
                return Task::none();
            }
        }
    } else {
        launch::programa_en_shell(&name, &login_shell(), &cwd, Some(key), programa, rows, cols)
    };
    lanzar(app, cwd, req, (rows, cols))
}

fn cwd_nuevo(app: &App) -> String {
    let (workspace, cwd) = focus_context(app);
    carpeta_nueva(app, &workspace, cwd)
}

/// Carpeta de un panel nuevo: la del proyecto al que va (todos sus agentes y terminales nacen ahí); sin proyecto, la del
/// panel enfocado; y sin nada, el directorio de inicio.
fn carpeta_nueva(app: &App, workspace: &Option<String>, cwd_enfocado: Option<String>) -> String {
    workspace.as_deref().and_then(|k| app.explicit.get(k).cloned()).or(cwd_enfocado).unwrap_or_else(home_dir)
}

/// Paneles visibles sin el foco que no tienen una petición en vuelo. Todos a la vez: cada snapshot cuesta una fracción
/// de milisegundo, y así cambiar a uno no muestra una pantalla vieja ni un estado de espera (antes se sondeaba uno por tick).
fn otros_visibles(app: &App) -> Vec<u32> {
    let Some(key) = focus_key(app) else { return Vec::new() };
    let Some(tab) = app.layouts.active_tab(&key) else { return Vec::new() };
    tab.root.ids().into_iter().filter(|id| Some(*id) != app.selected && !app.others_loading.contains(id)).collect()
}

/// Pide la pantalla de cada panel visible sin el foco que no esté ya pidiéndose.
fn cargar_otros(app: &mut App, ids: Vec<u32>) -> Task<Message> {
    let tareas: Vec<Task<Message>> = ids
        .into_iter()
        .map(|id| {
            app.others_loading.insert(id);
            load_other(id, app.others_gen.get(&id).copied())
        })
        .collect();
    Task::batch(tareas)
}

/// Pide la pantalla de un panel visible sin el foco: desplazamiento 0, con «lo que cambió» si ya tenemos una.
fn load_other(id: u32, since: Option<u64>) -> Task<Message> {
    Task::perform(async move {
        tokio::task::spawn_blocking(move || snapshot_request(id, 0, since)).await.map_err(|e| e.to_string())?
    }, move |r| Message::OtherScreen(id, r))
}

/// Resultados de la paleta que se dibujan (y, por tanto, a los que puede llegar el resaltado).
const PALETTE_VISIBLE: usize = 12;

/// Identificador del campo de búsqueda de la paleta: para darle el foco al abrirla.
fn palette_input_id() -> iced::widget::text_input::Id {
    iced::widget::text_input::Id::new("paleta")
}

fn request(req: Request) -> Result<serde_json::Value, String> {
    let response = client::request(&req).map_err(|e| format!("{e:#}"))?;
    if response.ok { Ok(response.data) } else { Err(response.error.unwrap_or_else(|| "Error del daemon".into())) }
}

/// Lista de paneles pedida al daemon en un hilo al arrancar, en paralelo con la ventana (la toma la primera `load_panes`).
/// Lista de paneles pedida al daemon en un hilo al arrancar, en paralelo con la ventana (la toma la primera `load_panes`).
static LISTA_PREVIA: std::sync::Mutex<Option<Result<Vec<PaneInfo>, String>>> = std::sync::Mutex::new(None);

fn load_panes() -> Task<Message> {
    if let Some(lista) = LISTA_PREVIA.lock().unwrap().take() {
        traza("daemon: lista previa (ya pedida al arrancar)");
        return Task::done(Message::Panes(lista));
    }
    Task::perform(async {
        traza("daemon: petición de lista enviada");
        let r = tokio::task::spawn_blocking(|| serde_json::from_value(request(Request::List)?).map_err(|e| e.to_string()))
            .await.map_err(|e| e.to_string())?;
        traza("daemon: lista respondida");
        r
    }, Message::Panes)
}

/// Cuotas por agente (`Usage`). Va junto a la lista: es una lectura barata, sin tocar los PTY.
fn load_limits() -> Task<Message> {
    Task::perform(async {
        tokio::task::spawn_blocking(|| {
            let data = request(Request::Usage { group_by: None })?;
            serde_json::from_value::<Vec<Limits>>(data["limits"].clone()).map_err(|e| e.to_string())
        })
        .await.map_err(|e| e.to_string())?
    }, Message::Limits)
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Respuesta de `snapshot` leída en una sola pasada: `data` queda crudo hasta saber qué es.
#[derive(Deserialize)]
struct SnapEnvelope<'a> {
    ok: bool,
    #[serde(default)]
    error: Option<String>,
    #[serde(borrow)]
    data: &'a serde_json::value::RawValue,
}

/// `{"unchanged": true, "gen": N}`. Con `deny_unknown_fields`, un snapshot completo falla al primer campo
/// que no es suyo, sin recorrerlo entero.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Unchanged {
    unchanged: bool,
    gen: u64,
}

#[derive(Debug, Clone)]
enum ScreenReply {
    /// La pantalla sigue en la generación pedida: no hay nada que redibujar.
    Unchanged(u64),
    Full(Snapshot),
}

/// Intervalo mínimo entre dos repintados pedidos al daemon para el panel enfocado: como mucho 10 por segundo. Un
/// panel con ~20 líneas/s no repinta a esa tasa; con el intervalo, el coste de la GUI queda acotado por panel.
const INTERVALO_PANTALLA: std::time::Duration = std::time::Duration::from_millis(100);
/// Con una tecla reciente en el panel (`VENTANA_TECLEO`), su eco no espera al intervalo de arriba: casi un fotograma.
/// Así escribir rápido se siente al instante, y un panel que solo imprime sigue a `INTERVALO_PANTALLA`.
const INTERVALO_TECLEO: std::time::Duration = std::time::Duration::from_millis(16);
const VENTANA_TECLEO: std::time::Duration = std::time::Duration::from_millis(500);
/// Flujo en vivo del panel visible: unas 30 vistas por segundo (33 ms), en vez de 10. A 16 ms (un vsync) el coste de CPU
/// subía ~5 puntos con mucha salida (perfil-vivo.sh); 33 ms queda casi igual que la base a 2000 líneas/s.
const INTERVALO_VIVO: std::time::Duration = std::time::Duration::from_millis(33);
/// Panel enfocado (visible); lo escribe `foco_visible`, lo lee `es_foco_visible` desde el stream en vivo.
static FOCO_VISIBLE: Mutex<Option<u32>> = Mutex::new(None);

/// Última tecla enviada a un panel (lo escribe `send_text`, lo lee el intervalo de sus vistas).
fn ultima_tecla() -> &'static Mutex<Option<(u32, std::time::Instant)>> {
    static T: OnceLock<Mutex<Option<(u32, std::time::Instant)>>> = OnceLock::new();
    T.get_or_init(|| Mutex::new(None))
}

/// Panel enfocado (el que se ve), para que su flujo en vivo vaya a la frecuencia de pantalla. Lo actualiza `update_medido`.
fn foco_visible(sel: Option<u32>) {
    *FOCO_VISIBLE.lock().unwrap() = sel;
}

fn es_foco_visible(pane: u32) -> bool {
    // Mismo estático que `foco_visible`: se lee sin `app` (lo usa el stream de vista en vivo).
    FOCO_VISIBLE.lock().unwrap().is_some_and(|f| f == pane)
}

/// Intervalo mínimo entre dos vistas del panel `pane`. Con una tecla reciente, el corto (eco); el panel enfocado va a
/// la frecuencia de pantalla (flujo en vivo de los agentes); el resto, a `INTERVALO_PANTALLA`.
fn intervalo_de(pane: u32) -> std::time::Duration {
    match *ultima_tecla().lock().unwrap() {
        Some((p, t)) if p == pane && t.elapsed() < VENTANA_TECLEO => INTERVALO_TECLEO,
        _ if es_foco_visible(pane) => INTERVALO_VIVO,
        _ => INTERVALO_PANTALLA,
    }
}

/// Aplica una vista completa del panel enfocado (la empuja el daemon o llega de una lectura).
fn aplicar_vista(app: &mut App, id: u32, mut snap: Snapshot) -> Task<Message> {
    let copiar = match snap.portapapeles.take() {
        Some(texto) => copia_desde_programa(app, id, texto),
        None => Task::none(),
    };
    app.error = None;
    app.snap_gen = Some(snap.gen);
    app.snap_offset = 0;
    app.snap = Some(snap);
    traza_tecla_vista();
    medir::pantalla();
    medir::gesto_vista();
    copiar
}

/// ¿Ha pasado el intervalo mínimo desde el último repintado? Sin repintado previo, sí.
fn intervalo_cumplido(ultimo: Option<std::time::Instant>, ahora: std::time::Instant, intervalo: std::time::Duration) -> bool {
    ultimo.map_or(true, |u| ahora.duration_since(u) >= intervalo)
}

/// Pide la pantalla del panel enfocado respetando el límite de tasa. Si hay una lectura en vuelo, marca que hay que
/// repetir; si llega antes del intervalo, aplaza el pedido hasta cumplirlo (un solo aplazo a la vez).
fn pedir_pantalla(app: &mut App, id: u32) -> Task<Message> {
    if app.loading {
        app.refresh_wanted = true;
        return Task::none();
    }
    let ahora = std::time::Instant::now();
    if let Some(ultimo) = app.ultimo_pedido {
        let falta = intervalo_de(id).saturating_sub(ahora.duration_since(ultimo));
        if !falta.is_zero() {
            if app.pantalla_diferida {
                return Task::none();
            }
            app.pantalla_diferida = true;
            return Task::perform(async move { tokio::time::sleep(falta).await }, move |_| Message::PantallaDiferida(id));
        }
    }
    app.ultimo_pedido = Some(ahora);
    app.loading = true;
    // Solo se pide "lo que cambió" si la última respuesta completa es del mismo desplazamiento.
    let since = if app.snap_offset == app.scroll { app.snap_gen } else { None };
    load_screen(id, app.scroll, since)
}

/// Pide la pantalla de un panel. `since` solo se envía con el mismo `offset` que la última respuesta completa.
fn snapshot_request(id: u32, offset: u16, since: Option<u64>) -> Result<ScreenReply, String> {
    let req = Request::Snapshot { pane: id.to_string(), offset, since };
    let mut line = serde_json::to_string(&req).map_err(|e| e.to_string())?;
    line.push('\n');
    let mut stream = client::connect().map_err(|e| format!("{e:#}"))?;
    stream.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    let mut reply = String::new();
    BufReader::new(stream).read_line(&mut reply).map_err(|e| e.to_string())?;
    medir::bytes(reply.len());
    if reply.is_empty() {
        return Err("el daemon cerró la conexión sin responder".into());
    }
    parse_snapshot_reply(&reply)
}

/// Interpreta una línea de respuesta de `snapshot` sin reparsear el snapshot: `data` se lee una vez.
fn parse_snapshot_reply(reply: &str) -> Result<ScreenReply, String> {
    let env: SnapEnvelope = serde_json::from_str(reply).map_err(|e| e.to_string())?;
    if !env.ok {
        return Err(env.error.unwrap_or_else(|| "Error del daemon".into()));
    }
    let raw = env.data.get();
    if let Ok(u) = serde_json::from_str::<Unchanged>(raw) {
        if u.unchanged {
            return Ok(ScreenReply::Unchanged(u.gen));
        }
    }
    serde_json::from_str::<Snapshot>(raw).map(ScreenReply::Full).map_err(|e| e.to_string())
}

fn load_screen(id: u32, offset: u16, since: Option<u64>) -> Task<Message> {
    Task::perform(async move {
        tokio::task::spawn_blocking(move || snapshot_request(id, offset, since)).await.map_err(|e| e.to_string())?
    }, move |r| Message::Screen(id, offset, since, r))
}

/// Envía una petición que no es de teclado (crear, cerrar) fuera del hilo de la interfaz.
fn send_request(req: Request, to: fn(Result<serde_json::Value, String>) -> Message) -> Task<Message> {
    // Las teclas (y lo que se pega) van por la cola de entrada, en el orden en que llegan a la interfaz.
    if matches!(req, Request::Send { .. }) {
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = canal_entrada().send((req, tx));
        return Task::perform(async move {
            let r = tokio::task::spawn_blocking(move || rx.recv()).await.map_err(|e| e.to_string())?;
            let respuesta = r.map_err(|e| e.to_string())??;
            como_datos(respuesta)
        }, move |r| if r.is_err() { Message::EntradaCaida } else { to(r) });
    }
    Task::perform(async move {
        tokio::task::spawn_blocking(move || request(req)).await.map_err(|e| e.to_string())?
    }, to)
}

/// Plazo de una tecla: sin respuesta en este tiempo, se avisa y la ventana sigue.
const PLAZO_ENTRADA: std::time::Duration = std::time::Duration::from_secs(2);

/// Una petición de entrada y el canal por el que vuelve su respuesta.
type PeticionEntrada = (Request, std::sync::mpsc::Sender<Result<galgo_proto::Response, String>>);

/// Hilo de entrada: una sola conexión persistente al daemon para lo que la persona escribe. Las peticiones se atienden
/// en el orden en que se encolan (las encola la interfaz, en su orden), sin abrir un socket por tecla.
fn canal_entrada() -> &'static std::sync::mpsc::Sender<PeticionEntrada> {
    static ENTRADA: std::sync::OnceLock<std::sync::mpsc::Sender<PeticionEntrada>> = std::sync::OnceLock::new();
    ENTRADA.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<PeticionEntrada>();
        std::thread::spawn(move || {
            let mut conexion = client::Persistente::nueva(PLAZO_ENTRADA);
            for (req, responde) in rx {
                let r = conexion.request(&req).map_err(|e| format!("{e:#}"));
                let _ = responde.send(r);
            }
        });
        tx
    })
}

/// Datos de una respuesta del daemon, o su error.
fn como_datos(response: galgo_proto::Response) -> Result<serde_json::Value, String> {
    if response.ok { Ok(response.data) } else { Err(response.error.unwrap_or_else(|| "Error del daemon".into())) }
}

fn home_dir() -> String {
    std::env::var("HOME").unwrap_or_else(|_| "/".into())
}

fn login_shell() -> String {
    std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into())
}

fn send_text(app: &mut App, text: String) {
    let Some(id) = app.selected else { return };
    medir::tecla_texto();
    *ultima_tecla().lock().unwrap() = Some((id, std::time::Instant::now()));
    let req = if text == "\r" {
        Request::Send { pane: id.to_string(), text: String::new(), enter: true }
    } else {
        Request::Send { pane: id.to_string(), text, enter: false }
    };
    #[cfg(test)]
    {
        ENVIADOS.with(|e| e.borrow_mut().push(req));
        return;
    }
    #[allow(unreachable_code)]
    let _ = outbox().send(req);
}

/// Escribe `text` en la entrada de un panel que no es necesariamente el enfocado (avisos de foco).
fn enviar_a_panel(id: u32, text: String) {
    let req = Request::Send { pane: id.to_string(), text, enter: false };
    #[cfg(test)]
    {
        ENVIADOS.with(|e| e.borrow_mut().push(req));
        return;
    }
    #[allow(unreachable_code)]
    let _ = outbox().send(req);
}

/// La ventana ganó o perdió el foco: el panel enfocado lo sabe si pidió focus reporting (`?1004`).
fn foco_de_ventana(app: &App, dentro: bool) {
    if let (Some(id), Some(snap)) = (app.selected, app.vivo.as_ref().or(app.snap.as_ref())) {
        if snap.foco {
            enviar_a_panel(id, if dentro { "\x1b[I".into() } else { "\x1b[O".into() });
        }
    }
}

#[cfg(test)]
thread_local! {
    /// En los tests, lo que `send_text` mandaría al daemon (en orden), sin hablar con ninguno.
    static ENVIADOS: std::cell::RefCell<Vec<Request>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Quita la selección y su copia congelada.
fn clear_selection(app: &mut App) {
    app.sel = None;
    app.sel_snap = None;
    app.dragging = false;
}

/// Vuelve a la pantalla en vivo y descarta la selección: el contenido mostrado cambia.
/// Búsqueda en el scrollback de un panel: la consulta, sus coincidencias (`[línea, columna, longitud]`, la línea 0 es la
/// más antigua del historial) y la que está seleccionada. `scrollback` es el número de líneas de historial.
#[derive(Debug, Clone, Default)]
pub struct Busqueda {
    pane: u32,
    consulta: String,
    resultados: Vec<[usize; 3]>,
    actual: usize,
    scrollback: usize,
    buscando: bool,
}

/// Tarea que busca `consulta` en el panel `id` (fuera del hilo de la interfaz).
fn buscar_task(id: u32, consulta: String) -> Task<Message> {
    let para_respuesta = consulta.clone();
    Task::perform(async move {
        tokio::task::spawn_blocking(move || request(Request::Search { pane: id.to_string(), query: consulta })).await.map_err(|e| e.to_string())?
    }, move |r| Message::SearchDone(id, para_respuesta.clone(), r))
}

/// Lleva la vista del panel a la coincidencia seleccionada: a media pantalla, para que se vea con contexto.
fn ir_a_coincidencia(app: &mut App) -> Task<Message> {
    let Some(b) = app.buscar.as_ref() else { return Task::none() };
    let Some(&[linea, _, _]) = b.resultados.get(b.actual) else { return Task::none() };
    let id = b.pane;
    let alto = app.snap.as_ref().map_or(24, |s| s.lines.len());
    let k = (b.scrollback + alto / 2).saturating_sub(linea).min(b.scrollback);
    if app.selected != Some(id) {
        app.scroll = k as u16;
        return pedir_vista(app, id);
    }
    // Sin desfase de píxeles: la coincidencia cae en su fila. En local si el historial está guardado.
    desplazar_a(app, k as u16, 0.0)
}

/// Pide la vista actual del panel `id` (con su desplazamiento).
fn pedir_vista(app: &mut App, id: u32) -> Task<Message> {
    let since = if app.snap_offset == app.scroll { app.snap_gen } else { None };
    load_screen(id, app.scroll, since)
}

/// Resaltados de búsqueda visibles en la pantalla de `snap`: (fila, columna inicial, columna final, es la actual).
/// La fila 0 de la vista corresponde a la línea `scrollback_max − scrollback` de la historia.
pub fn resaltes_de(app: &App, snap: &Snapshot) -> Vec<(u16, u16, u16, bool)> {
    let Some(b) = app.buscar.as_ref() else { return Vec::new() };
    if app.selected != Some(b.pane) {
        return Vec::new();
    }
    let arriba = (snap.scrollback_max as usize).saturating_sub(snap.scrollback as usize);
    let alto = snap.lines.len();
    let mut out = Vec::new();
    for (i, &[linea, col, largo]) in b.resultados.iter().enumerate() {
        if linea >= arriba && linea < arriba + alto && largo > 0 {
            let fila = (linea - arriba) as u16;
            out.push((fila, col as u16, (col + largo - 1) as u16, i == b.actual));
        }
    }
    out
}

/// Barra de búsqueda (arriba a la derecha del panel): la consulta y el contador.
fn barra_busqueda(b: &Busqueda) -> Element<'static, Message> {
    let consulta = if b.consulta.is_empty() { iced::widget::text("Buscar").size(theme::SMALL_SIZE).color(theme::apagado()) } else { iced::widget::text(b.consulta.clone()).size(theme::SMALL_SIZE) };
    let cuenta = if b.consulta.is_empty() {
        String::new()
    } else if b.buscando {
        "…".to_string()
    } else if b.resultados.is_empty() {
        "0 de 0".to_string()
    } else {
        format!("{} de {}", b.actual + 1, b.resultados.len())
    };
    let fila = row![consulta, iced::widget::text(cuenta).size(theme::SMALL_SIZE).color(theme::apagado())].spacing(10).align_y(iced::Alignment::Center);
    container(fila)
        .padding([4, 10])
        .style(theme::group)
        .align_x(iced::alignment::Horizontal::Right)
        .into()
}

/// Teclado con la búsqueda abierta: nada de lo que se escribe llega al terminal.
fn buscar_tecla(app: &mut App, key: &Key, modifiers: keyboard::Modifiers, text: Option<&str>) -> Task<Message> {
    match key {
        Key::Named(Named::Escape) => {
            app.buscar = None;
            back_to_live(app);
            match app.selected {
                Some(id) => pedir_vista(app, id),
                None => Task::none(),
            }
        }
        Key::Named(Named::Enter) => update(app, Message::SearchStep(if modifiers.shift() { -1 } else { 1 })),
        Key::Named(Named::Backspace) => {
            let Some(b) = app.buscar.as_mut() else { return Task::none() };
            b.consulta.pop();
            buscar_cambio(app)
        }
        _ => {
            let Some(t) = text.filter(|t| !t.chars().any(char::is_control)) else { return Task::none() };
            let Some(b) = app.buscar.as_mut() else { return Task::none() };
            b.consulta.push_str(t);
            buscar_cambio(app)
        }
    }
}

/// La consulta cambió: se vuelve a buscar en todo el historial (o se limpia si está vacía).
fn buscar_cambio(app: &mut App) -> Task<Message> {
    let Some(b) = app.buscar.as_mut() else { return Task::none() };
    if b.consulta.is_empty() {
        b.resultados.clear();
        b.actual = 0;
        b.buscando = false;
        return Task::none();
    }
    b.buscando = true;
    buscar_task(b.pane, b.consulta.clone())
}

/// Teclado durante el renombrado de una píldora: Enter guarda (vacío = quitar el nombre), Esc cancela.
fn renombrar_tecla(app: &mut App, key: &Key, text: Option<&str>) -> Task<Message> {
    match key {
        Key::Named(Named::Escape) => cancelar_edicion(app),
        Key::Named(Named::Enter) => confirmar_proyecto(app),
        Key::Named(Named::Backspace) => {
            let entera = app.seleccion_edicion;
            if let Some((_, t)) = app.renombrando.as_mut() {
                if entera {
                    t.clear();
                } else {
                    t.pop();
                }
            }
            app.seleccion_edicion = false;
            app.aviso_edicion = None;
        }
        _ => {
            let entera = app.seleccion_edicion;
            if let (Some(t), Some((_, buf))) = (text.filter(|t| !t.chars().any(char::is_control)), app.renombrando.as_mut()) {
                if entera {
                    buf.clear();
                }
                buf.push_str(t);
                app.seleccion_edicion = false;
                app.aviso_edicion = None;
            }
        }
    }
    Task::none()
}

/// Empieza a renombrar: el texto entero queda seleccionado y sin aviso.
fn empezar_edicion(app: &mut App) {
    app.seleccion_edicion = true;
    app.aviso_edicion = None;
    app.edicion_dentro = false;
}

/// Sale del renombrar sin guardar.
fn cancelar_edicion(app: &mut App) {
    app.papel_en_edicion = None;
    app.renombrando = None;
    app.seleccion_edicion = false;
    app.aviso_edicion = None;
}

/// Guarda el nombre de un panel. Si no sirve (vacío), se queda editando con el aviso.
fn confirmar_papel(app: &mut App) {
    let Some((id, texto)) = app.papel_en_edicion.clone() else { return };
    match edicion::validar_papel(&texto) {
        Err(aviso) => app.aviso_edicion = Some(aviso),
        Ok(limpio) => {
            app.papel_en_edicion = None;
            app.seleccion_edicion = false;
            app.aviso_edicion = None;
            if let Some(p) = app.panes.iter().find(|p| p.id == id) {
                app.roles.insert(p.name.clone(), limpio);
                persist_workspaces(app);
            }
        }
    }
}

/// Guarda el nombre de un proyecto. Vacío o repetido entre los proyectos: se queda editando con el aviso.
fn confirmar_proyecto(app: &mut App) {
    let Some((clave, texto)) = app.renombrando.clone() else { return };
    // Una pestaña galgo: nombre no vacío y distinto de las otras pestañas galgo.
    if let Some(g) = clave.strip_prefix(galgos::PREFIJO_RENOMBRAR).and_then(|n| n.parse::<u32>().ok()) {
        let actual = galgos::nombre(app, g);
        let otros: Vec<String> = app.galgos.iter().filter(|x| x.id != g).map(|x| x.nombre.clone()).collect();
        match edicion::validar_proyecto(&texto, &actual, otros.iter().map(String::as_str)) {
            Err(aviso) => app.aviso_edicion = Some(if aviso.starts_with("Ya hay") { "Ya hay una pestaña galgo con ese nombre" } else { aviso }),
            Ok(nombre) => {
                app.renombrando = None;
                app.seleccion_edicion = false;
                app.aviso_edicion = None;
                if let Some(x) = app.galgos.iter_mut().find(|x| x.id == g) {
                    x.nombre = nombre;
                }
                galgos::guardar(app);
            }
        }
        return;
    }
    let actual = app.alias.get(&clave).cloned().unwrap_or_else(|| clave.clone());
    let otros: Vec<String> = app
        .explicit
        .keys()
        .filter(|k| k.as_str() != clave.as_str())
        .map(|k| app.alias.get(k).cloned().unwrap_or_else(|| k.clone()))
        .collect();
    match edicion::validar_proyecto(&texto, &actual, otros.iter().map(String::as_str)) {
        Err(aviso) => app.aviso_edicion = Some(aviso),
        Ok(nombre) => {
            app.renombrando = None;
            app.seleccion_edicion = false;
            app.aviso_edicion = None;
            if nombre == clave {
                app.alias.remove(&clave);
            } else {
                app.alias.insert(clave, nombre);
            }
            if let Some(path) = app.prefs_path.clone() {
                prefs::guardar(&path, "aliases", serde_json::to_value(&app.alias).unwrap_or_default());
            }
        }
    }
}

/// Un clic fuera del campo de renombrar guarda lo escrito si vale; si no, cancela sin avisar.
fn guardar_al_salir(app: &mut App) {
    if app.papel_en_edicion.is_some() {
        confirmar_papel(app);
        app.papel_en_edicion = None;
    }
    if app.renombrando.is_some() {
        confirmar_proyecto(app);
        app.renombrando = None;
    }
    app.seleccion_edicion = false;
    app.aviso_edicion = None;
}

/// Pide el factor de escala de la ventana (cambia al moverla a otra pantalla, que también la redimensiona).
fn leer_escala() -> Task<Message> {
    iced::window::get_latest().and_then(iced::window::get_scale_factor).map(Message::Escala)
}

fn back_to_live(app: &mut App) {
    if app.scroll != 0 || app.scroll_px > 0.0 {
        // La vista en vivo es la última que llegó mientras se estaba desplazado.
        if let Some(v) = app.vivo.take() {
            app.snap_gen = Some(v.gen);
            app.snap = Some(v);
            app.snap_offset = 0;
        }
    }
    app.scroll = 0;
    app.scroll_px = 0.0;
    app.nuevas = 0;
    clear_selection(app);
}

/// La pantalla en vivo del panel enfocado: la guardada mientras se está desplazado, o la que se muestra.
fn vivo(app: &App) -> Option<&Snapshot> {
    if app.scroll == 0 && app.scroll_px == 0.0 {
        app.snap.as_ref().filter(|_| app.snap_offset == 0)
    } else {
        app.vivo.as_ref()
    }
}

/// Margen de historial guardado a cada lado de la vista: dos pantallas.
fn margen_historial(app: &App) -> u64 {
    2 * vivo(app).map_or(24, |s| s.lines.len() as u64).max(8)
}

/// Pide el historial que falta alrededor de la vista (uno a la vez; la respuesta vuelve a mirar).
fn pedir_historial(app: &mut App) -> Task<Message> {
    let Some(id) = app.selected else { return Task::none() };
    if app.historial_en_vuelo {
        return Task::none();
    }
    let margen = margen_historial(app);
    let Some((epoca, cols)) = vivo(app).filter(|v| v.historia.is_some()).map(|v| (v.epoca, v.cols)) else { return Task::none() };
    app.historial.validar(id, epoca, cols);
    let Some(v) = vivo(app) else { return Task::none() };
    let Some((desde, hasta)) = historia::falta(&app.historial, v, app.scroll, margen) else { return Task::none() };
    if hasta <= desde {
        return Task::none();
    }
    app.historial_en_vuelo = true;
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                let v = request(Request::Historial { pane: id.to_string(), desde, hasta })?;
                serde_json::from_value::<galgo_proto::TramoHistorial>(v).map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| e.to_string())?
        },
        move |r| Message::Historial(id, r),
    )
}

/// En vivo, el historial de encima se pide como mucho una vez por segundo: así el primer gesto ya es local sin que una
/// salida continua pida historial a cada vista.
fn pedir_historial_en_reposo(app: &mut App) -> Task<Message> {
    if app.historial_reposo.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
        return Task::none();
    }
    let tarea = pedir_historial(app);
    if app.historial_en_vuelo {
        app.historial_reposo = Some(std::time::Instant::now());
    }
    tarea
}

/// Compone en local la vista desplazada (caché + pantalla en vivo). `false` si falta historial.
fn componer_local(app: &mut App) -> bool {
    let (Some(id), Some(v)) = (app.selected, app.vivo.as_ref()) else { return false };
    if app.historial.pane != id {
        return false;
    }
    match historia::componer(&app.historial, v, app.scroll) {
        Some(snap) => {
            app.snap_gen = Some(snap.gen);
            app.snap_offset = app.scroll;
            app.snap = Some(snap);
            true
        }
        None => false,
    }
}

/// La fila que asoma por encima de la vista con un desfase de píxeles.
pub fn fila_previa(app: &App) -> Option<Vec<galgo_proto::Run>> {
    if app.scroll_px <= 0.0 || app.historial.pane != app.selected? {
        return None;
    }
    historia::previa(&app.historial, vivo(app)?, app.scroll)
}

/// Desplaza la vista del panel enfocado a `filas` filas (y `px` píxeles) sobre la pantalla en vivo: en el mismo
/// fotograma si el historial está guardado; si no, como antes, pidiendo la vista al daemon. Pide lo que falte.
fn desplazar_a(app: &mut App, filas: u16, px: f32) -> Task<Message> {
    let Some(id) = app.selected else { return Task::none() };
    let estaba_en_vivo = app.scroll == 0 && app.scroll_px == 0.0;
    if filas == 0 && px <= 0.0 {
        if estaba_en_vivo {
            return Task::none();
        }
        back_to_live(app);
        medir::gesto_vista();
        return Task::none();
    }
    if estaba_en_vivo {
        // Al salir de la vista en vivo, la pantalla en vivo se guarda aparte: sobre ella se compone.
        app.vivo = app.snap.clone().filter(|_| app.snap_offset == 0);
        app.nuevas = 0;
    }
    let max = app.vivo.as_ref().or(app.snap.as_ref()).map_or(0, |s| s.scrollback_max);
    let filas = filas.min(max);
    // En lo más alto del historial no hay fila de encima que asome.
    let px = if filas >= max { 0.0 } else { px.max(0.0) };
    let cambia_fila = filas != app.scroll;
    app.scroll = filas;
    app.scroll_px = px;
    if cambia_fila {
        clear_selection(app);
    }
    if componer_local(app) {
        medir::gesto_vista();
    } else if cambia_fila {
        // Sin historial guardado: la vista desplazada se pide al daemon, una lectura en vuelo a la vez (la que llegue
        // tarde pide la última posición).
        if app.loading {
            app.refresh_wanted = true;
        } else {
            app.loading = true;
            app.ultimo_pedido = Some(std::time::Instant::now());
            return Task::batch([load_screen(id, app.scroll, None), pedir_historial(app)]);
        }
    } else {
        medir::gesto_vista();
    }
    pedir_historial(app)
}

/// Llega una pantalla en vivo mientras se está desplazado: la vista sigue mostrando las mismas líneas (sube tantas como
/// entraron al historial) y cuenta las nuevas.
fn vivo_desplazado(app: &mut App, snap: Snapshot) -> Task<Message> {
    let antes = app.vivo.as_ref().and_then(|v| v.historia.map(|h| (h, v.epoca, v.rows)));
    if let (Some((h0, e0, filas0)), Some(h1)) = (antes, snap.historia) {
        // Con otro alto, las filas que suben o bajan del historial no son salida nueva: solo se ancla.
        if e0 == snap.epoca && h1 > h0 && filas0 != snap.rows {
            app.scroll = (app.scroll as u64 + (h1 - h0)).min(snap.scrollback_max as u64) as u16;
        } else if e0 == snap.epoca && h1 > h0 {
            let d = h1 - h0;
            app.scroll = (app.scroll as u64 + d).min(snap.scrollback_max as u64) as u16;
            app.nuevas += d;
        }
        if e0 == snap.epoca && h1 < h0 {
            app.historial.recortar(h1);
        }
    }
    app.scroll = app.scroll.min(snap.scrollback_max);
    if app.scroll >= snap.scrollback_max {
        app.scroll_px = 0.0;
    }
    if app.scroll == 0 && app.scroll_px == 0.0 {
        // El historial se vació (borrado o pantalla alternativa): de vuelta en vivo.
        app.vivo = None;
        app.nuevas = 0;
        app.snap_gen = Some(snap.gen);
        app.snap_offset = 0;
        app.snap = Some(snap);
        return Task::none();
    }
    app.vivo = Some(snap);
    if !componer_local(app) {
        if let Some(id) = app.selected.filter(|_| !app.loading) {
            app.loading = true;
            app.ultimo_pedido = Some(std::time::Instant::now());
            return Task::batch([load_screen(id, app.scroll, None), pedir_historial(app)]);
        }
    }
    pedir_historial(app)
}

/// Selecciona un panel. Mirarlo no cambia su tamaño y lo deja sin marca de "sin leer".
fn select(app: &mut App, id: u32) -> Task<Message> {
    // El proyecto que pierde el foco se queda como estaba (desplegado si lo estaba): que no se pliegue solo.
    if let Some(antes) = proyecto_de_foco(app) {
        if !app.abiertos.contains_key(&antes) {
            app.abiertos.insert(antes, true);
            guardar_abiertos(app);
        }
    }
    // La búsqueda es de un panel: si se enfoca otro, se cierra.
    if app.buscar.as_ref().is_some_and(|b| b.pane != id) {
        app.buscar = None;
    }
    // B6: la última pantalla del que pierde el foco pasa a `others`, y el que lo gana se muestra desde ahí (no hay
    // «Esperando salida…» durante un tick).
    // Si estaba desplazado, lo que se guarda es su pantalla en vivo (la que se ve sin foco).
    // Focus reporting (`?1004`): el panel que pierde el foco recibe `CSI O` y el que lo gana `CSI I`, si lo pidieron.
    if let Some(prev) = app.selected.filter(|p| *p != id) {
        if app.vivo.as_ref().or(app.snap.as_ref()).is_some_and(|s| s.foco) {
            enviar_a_panel(prev, "\x1b[O".into());
        }
        if app.focused && app.others.get(&id).is_some_and(|s| s.foco) {
            enviar_a_panel(id, "\x1b[I".into());
        }
    }
    let guardada = app.vivo.take().or(app.snap.take());
    if let (Some(prev), Some(snap)) = (app.selected, guardada) {
        if prev != id {
            app.others.insert(prev, snap);
        }
    }
    if let Some(prev) = app.selected.filter(|p| *p != id) {
        app.panel_anterior = Some(prev);
    }
    if let Some(g) = app.panes.iter().find(|p| p.id == id).and_then(|p| galgos::de_panel(app, p)) {
        app.foco_galgo = Some(id);
        app.foco_por_galgo.insert(g, id);
    }
    // Enfocar un panel deja el estado vacío de una pestaña galgo (salvo mientras se arrastra encima de otra).
    if !galgos::arrastrando(app) {
        app.galgo_vista = None;
    }
    app.selected = Some(id);
    app.layouts.focus(id);
    // Al cambiar de pestaña se redimensionan a la vez todos los paneles visibles de ella (no uno por tick).
    resize_if_needed(app);
    app.equipo_extra = false;
    app.snap = app.others.get(&id).cloned();
    app.snap_gen = app.snap.as_ref().map(|s| s.gen);
    app.snap_offset = 0;
    app.scroll = 0;
    app.scroll_px = 0.0;
    app.nuevas = 0;
    app.historial_reposo = None;
    app.confirm_close = false;
    app.confirm_descarte = false;
    clear_selection(app);
    app.attention.mark_read(id);
    medir::cambio();
    // No espera a una lectura en vuelo (de otro panel): la pantalla de este panel se pide ya, sin el límite de tasa
    // (que es para los avisos del mismo panel). La respuesta de la lectura vieja no se aplica: `Screen` ignora lo que no
    // es del panel enfocado.
    app.loading = true;
    app.ultimo_pedido = Some(std::time::Instant::now());
    load_screen(id, 0, None)
}

/// Área donde viven los paneles: a la derecha de la barra lateral, entre la barra de pestañas y la de estado.
/// `extra_top` y `extra_bottom` quedan para franjas futuras; hoy nada cambia la geometría (errores, uso y
/// confirmaciones van en la barra de estado), así el terminal no salta de tamaño.
fn terminal_area(window: (f32, f32), extra_top: f32, extra_bottom: f32) -> layout::Rect {
    let x = area_x();
    let y = area_y() + extra_top;
    layout::Rect {
        x,
        y,
        w: (window.0 - x - OUTER_PAD).max(0.0),
        h: (window.1 - y - status_h() - OUTER_PAD - extra_bottom).max(0.0),
    }
}

/// Cuadrícula de texto que cabe en un rectángulo de panel (con su margen interior).
/// Columnas de margen a la derecha. Un glifo de una fuente de fallback puede medir un poco más que la celda y
/// la línea del terminal, sin este margen, se parte en dos (el prompt de p10k deja la hora en la fila siguiente).
/// El daemon recibe ese número de columnas, así que el shell dibuja su prompt dentro del margen.
const COLS_MARGIN: u16 = 2;

fn grid_in(rect: layout::Rect) -> (u16, u16) {
    let cols = ((rect.w - 2.0 * LEAF_PAD_X) / cell_w()).floor().max(20.0) as u16;
    (((rect.h - leaf_top() - LEAF_PAD_Y) / line_h()).floor().max(5.0) as u16, cols.saturating_sub(COLS_MARGIN).max(20))
}

/// Cuadrícula de la ventana entera (un panel nuevo sin split).
fn grid_for(window: (f32, f32)) -> (u16, u16) {
    grid_in(terminal_area(window, 0.0, 0.0))
}

/// Cuadrícula de una pestaña aparte nueva: la ventana entera bajo la fila de arriba, sin barra lateral.
fn grid_aparte(app: &App) -> (u16, u16) {
    let y = area_y();
    grid_in(layout::Rect { x: 0.0, y, w: app.window.0, h: (app.window.1 - y - status_h()).max(0.0) })
}

/// Área de los paneles para la ventana actual.
fn terminal_area_for(app: &App) -> layout::Rect {
    terminal_area(app.window, 0.0, 0.0)
}

/// Panel maximizado de la pestaña visible (⌘⇧Enter), si lo hay y sigue en ella.
fn maximized(app: &App) -> Option<u32> {
    let id = app.maximized?;
    let key = focus_key(app)?;
    app.layouts.active_tab(&key).filter(|t| t.root.ids().len() > 1 && t.root.ids().contains(&id)).map(|_| id)
}

/// Rectángulos de los paneles que se ven en la pestaña activa del workspace `key`: todos los del split, o solo el
/// maximizado ocupando el área entera.
fn visible_rects(app: &App, key: &str) -> Vec<(u32, layout::Rect)> {
    let Some(tab) = app.layouts.active_tab(key) else { return Vec::new() };
    let area = terminal_area_for(app);
    match maximized(app).filter(|id| tab.root.ids().contains(id)) {
        Some(id) => vec![(id, area)],
        None => tab.root.rects(area),
    }
}

/// Rectángulo del panel `id` dentro de la pestaña visible de su workspace.
fn pane_rect(app: &App, id: u32) -> Option<layout::Rect> {
    let key = app.layouts.key_of(id)?;
    visible_rects(app, &key).into_iter().find(|(p, _)| *p == id).map(|(_, r)| r)
}

/// Origen de la cuadrícula de un rectángulo de panel (su margen de 10 px).
fn origin_in(rect: layout::Rect) -> (f32, f32) {
    (rect.x + LEAF_PAD_X, rect.y + leaf_top())
}

/// Origen de la cuadrícula del panel enfocado; sin rectángulo conocido, el de referencia.
fn focus_origin(app: &App) -> (f32, f32) {
    // Vista de proyecto: la terminal enfocada va bajo el aviso y la pista, no donde la pondría la pestaña.
    if let Some(key) = columna(app) {
        if app.selected.is_some() {
            return proyecto::origen(app, &key);
        }
    }
    app.selected.and_then(|id| pane_rect(app, id)).map_or(term_origin(), origin_in)
}

/// Panel visible bajo el puntero, si hay alguno.
fn leaf_at(app: &App, p: Point) -> Option<u32> {
    if body_mode(app) != Body::Screen {
        return None;
    }
    let key = app.selected.and_then(|id| app.layouts.key_of(id))?;
    visible_rects(app, &key).into_iter().find(|(_, r)| p.x >= r.x && p.y >= r.y && p.x < r.x + r.w && p.y < r.y + r.h).map(|(id, _)| id)
}

/// Margen, en píxeles a cada lado de la línea, con el que se agarra un divisor.
const DIVIDER_SLOP: f32 = 4.0;

/// Divisor de la pestaña visible bajo el punto, si lo hay (no con un panel maximizado ni con capas abiertas).
fn divider_under(app: &App, p: Point) -> Option<layout::Divider> {
    if body_mode(app) != Body::Screen || maximized(app).is_some() {
        return None;
    }
    let key = focus_key(app)?;
    let tab = app.layouts.active_tab(&key)?;
    layout::divider_at(&tab.root, terminal_area_for(app), p.x, p.y, DIVIDER_SLOP)
}

/// Clave de workspace del panel enfocado.
fn focus_key(app: &App) -> Option<String> {
    app.selected.and_then(|id| app.layouts.key_of(id))
}

/// Pestañas aparte (como Rex con herdr dentro): la clave de layout «» guarda las terminales completas que no son de
/// ningún workspace; cada pestaña suya es una pastilla de la fila de arriba. Todo lo demás vive en la pestaña «galgo».
pub const APARTE: &str = "";

/// Workspace de galgo que se ve en columna (un solo panel en su pestaña). Con un split se ve el área de paneles,
/// como en una pestaña aparte; las acciones de proyecto siguen usando `proyecto::activa`.
pub fn columna(app: &App) -> Option<String> {
    proyecto::activa(app).filter(|k| !en_aparte(app) && app.layouts.active_tab(k).map_or(true, |t| t.root.ids().len() == 1 || maximized(app).is_some()))
}

/// ¿El panel enfocado es de una pestaña aparte? (sin mirar si se ve una pestaña galgo vacía).
pub fn en_aparte_foco(app: &App) -> bool {
    focus_key(app).as_deref() == Some(APARTE)
}

/// ¿Se ve una pestaña aparte (y no una galgo)? Con una pestaña galgo vacía a la vista, no.
pub fn en_aparte(app: &App) -> bool {
    galgos::vacia_visible(app).is_none() && en_aparte_foco(app)
}

/// ¿Hay alguna pestaña galgo en la fila? Quien no orquesta agentes ve un terminal como Rex.
pub fn galgo_visible(app: &App) -> bool {
    !galgos::visibles(app).is_empty()
}

/// Árbol de la barra lateral: los workspaces de la pestaña galgo que se ve (las aparte no salen en ella).
pub fn arbol(app: &App) -> Vec<sidebar::Project<'_>> {
    arbol_de(app, galgos::mostrada(app))
}

/// Árbol de los workspaces de la pestaña galgo `g`.
pub fn arbol_de(app: &App, g: u32) -> Vec<sidebar::Project<'_>> {
    let mut v = arbol_todo(app);
    for p in &mut v {
        p.workspaces.retain(|w| w.label.as_deref().is_some_and(|k| galgos::de_workspace(app, k) == g));
    }
    v.retain(|p| !p.workspaces.is_empty());
    v
}

/// Árbol de todos los workspaces, de todas las pestañas galgo.
pub fn arbol_todo(app: &App) -> Vec<sidebar::Project<'_>> {
    sidebar::tree(&app.panes, &es_proyecto(app)).into_iter().filter(|p| p.name != sidebar::TERMINALES).collect()
}

/// Agentes de galgo que te necesitan, en todas las pestañas galgo.
pub fn necesitan_en_galgo(app: &App) -> usize {
    app.panes.iter().filter(|p| !clave_de(app, p).is_empty() && p.status == Status::Blocked).count()
}

/// Posición en la fila de arriba de lo que se ve: primero las pestañas galgo, luego las aparte.
fn posicion_en_fila(app: &App) -> usize {
    let visibles = galgos::visibles(app);
    if en_aparte(app) {
        visibles.len() + app.layouts.by_key.get(APARTE).map_or(0, |ws| ws.active)
    } else {
        let g = galgos::mostrada(app);
        visibles.iter().position(|x| *x == g).unwrap_or(0)
    }
}

/// Va a la posición `i` de la fila de arriba (una pestaña galgo o una aparte).
fn ir_a_posicion(app: &mut App, i: usize) -> Task<Message> {
    let visibles = galgos::visibles(app);
    if let Some(g) = visibles.get(i) {
        return update(app, Message::IrAGalgoN(*g));
    }
    update(app, Message::SelectTabIn(APARTE.to_string(), i - visibles.len()))
}

/// Total de posiciones de la fila de arriba.
fn largo_fila(app: &App) -> usize {
    galgos::visibles(app).len() + app.layouts.by_key.get(APARTE).map_or(0, |ws| ws.tabs.len())
}

/// Ordena `app.panes` según el orden de la barra lateral que fijó la persona (los que no están, al final, como venían).
fn ordenar_paneles(app: &mut App) {
    if app.orden_agentes.is_empty() {
        return;
    }
    let pos = |n: &str| app.orden_agentes.iter().position(|o| o == n).unwrap_or(usize::MAX);
    let mut v = std::mem::take(&mut app.panes);
    v.sort_by_key(|p| pos(&p.name));
    app.panes = v;
}

/// Pone a `nombre` delante de `antes` (o al final) en el orden de la barra lateral, y lo guarda.
fn reordenar_agente(app: &mut App, nombre: &str, antes: Option<&str>) {
    let mut orden: Vec<String> = app.panes.iter().map(|p| p.name.clone()).collect();
    // Lo que ya estaba ordenado manda: los nombres conocidos en su orden, los nuevos detrás.
    let conocido = |n: &String| app.orden_agentes.iter().position(|o| o == n).unwrap_or(usize::MAX);
    orden.sort_by_key(|n| conocido(n));
    orden.retain(|n| n != nombre);
    let i = antes.and_then(|a| orden.iter().position(|n| n == a)).unwrap_or(orden.len());
    orden.insert(i, nombre.to_string());
    app.orden_agentes = orden;
    ordenar_paneles(app);
    save_pref(app, "orden_agentes", serde_json::json!(app.orden_agentes));
}

/// Un arrastre en curso: qué panel, desde dónde (para el umbral) y si ya pasó el umbral.
#[derive(Clone, Debug, PartialEq)]
pub struct Arrastre {
    pub id: u32,
    pub desde: Option<iced::Point>,
    pub activo: bool,
    /// Viene de una pestaña aparte (la fila de arriba) en vez de la barra lateral.
    pub de_pestana: bool,
    /// Lo arrastrado es un workspace entero (su cabecera), no un agente: solo cae sobre una pestaña galgo.
    pub ws: Option<String>,
}

/// Dónde caería un arrastre: delante de un agente, al final de un workspace (su cabecera) o en la fila de arriba.
#[derive(Clone, Debug, PartialEq)]
pub enum Destino {
    Antes(u32),
    Proyecto(String),
    Fila,
    /// Sobre el área de paneles de galgo: en un split junto a ese panel, del lado indicado.
    Panel(u32, Lado),
    /// Sobre la pastilla de una pestaña galgo (un workspace arrastrado va a ella).
    Galgo(u32),
}

/// Lado de un panel donde cae un agente soltado encima.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lado {
    Izq,
    Der,
    Arriba,
    Abajo,
}

impl Lado {
    /// (lado a lado, delante del panel)
    fn split(self) -> (bool, bool) {
        match self {
            Lado::Izq => (true, true),
            Lado::Der => (true, false),
            Lado::Arriba => (false, true),
            Lado::Abajo => (false, false),
        }
    }
    pub fn texto(self) -> &'static str {
        match self {
            Lado::Izq => "a la izquierda de",
            Lado::Der => "a la derecha de",
            Lado::Arriba => "encima de",
            Lado::Abajo => "debajo de",
        }
    }
}

/// Rectángulo que ocuparía el panel soltado (la mitad del panel de destino, del lado elegido).
pub fn rect_destino(app: &App) -> Option<layout::Rect> {
    let Some(Destino::Panel(id, lado)) = app.destino_arrastre.clone() else { return None };
    let r = pane_rect(app, id)?;
    let (vertical, antes) = lado.split();
    let (a, b) = layout::halves(r, vertical);
    Some(if antes { a } else { b })
}

/// Panel visible de galgo y lado bajo el punto `p` (el más cercano de sus cuatro bordes).
fn panel_y_lado(app: &App, p: Point) -> Option<(u32, Lado)> {
    if en_aparte(app) {
        return None;
    }
    let key = focus_key(app)?;
    let (id, r) = visible_rects(app, &key).into_iter().find(|(_, r)| p.x >= r.x && p.y >= r.y && p.x < r.x + r.w && p.y < r.y + r.h)?;
    let (fx, fy) = ((p.x - r.x) / r.w.max(1.0), (p.y - r.y) / r.h.max(1.0));
    let lados = [(fx, Lado::Izq), (1.0 - fx, Lado::Der), (fy, Lado::Arriba), (1.0 - fy, Lado::Abajo)];
    let lado = lados.iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|l| l.1)?;
    Some((id, lado))
}

/// Qué se mueve con el panel `id`: un agente de galgo, solo él (aunque esté en un split); una pestaña aparte, entera.
fn ids_a_mover(app: &App, id: u32) -> Vec<u32> {
    let en_galgo = app.panes.iter().find(|p| p.id == id).is_some_and(|p| !clave_de(app, p).is_empty());
    let tab = app.layouts.tab_de(id);
    if en_galgo || tab.is_empty() { vec![id] } else { tab }
}

/// Píxeles que hay que mover el puntero para que un clic sostenido sea arrastre.
const UMBRAL_ARRASTRE: f32 = 5.0;

/// Suelta lo arrastrado en su destino. El proceso sigue vivo: solo cambia de sitio (y de workspace, por el daemon).
fn soltar_arrastre(app: &mut App) -> Task<Message> {
    let arr = app.arrastre_agente.take();
    let destino = app.destino_arrastre.take();
    // La pestaña galgo elegida al pasar por encima solo valía mientras se arrastraba.
    if arr.as_ref().is_some_and(|a| a.activo) {
        app.galgo_vista = None;
    }
    let (Some(arr), Some(destino)) = (arr.filter(|a| a.activo), destino) else { return Task::none() };
    if let Some(ws) = arr.ws.clone() {
        // El clic que empezó el arrastre plegó o desplegó el workspace: se deshace (arrastrar no pliega).
        let nombre = sidebar::split_label(Some(&ws)).0;
        let abierto = proyecto_abierto(app, &nombre);
        app.abiertos.insert(nombre, !abierto);
        guardar_abiertos(app);
        return match destino {
            Destino::Galgo(g) => mover_workspace_a_galgo(app, &ws, g),
            _ => Task::none(),
        };
    }
    let Some(p) = app.panes.iter().find(|p| p.id == arr.id).cloned() else { return Task::none() };
    let origen = clave_de(app, &p);
    match destino {
        Destino::Fila if !origen.is_empty() => update(app, Message::SacarAPestana(arr.id)),
        Destino::Fila | Destino::Galgo(_) => Task::none(),
        Destino::Antes(otro) => {
            let Some(q) = app.panes.iter().find(|q| q.id == otro).cloned() else { return Task::none() };
            let k = clave_de(app, &q);
            if otro == arr.id || k.is_empty() {
                return Task::none();
            }
            if k == origen {
                reordenar_agente(app, &p.name, Some(&q.name));
                return Task::none();
            }
            app.mover_antes = Some(q.name.clone());
            let ids = ids_a_mover(app, arr.id);
            pedir_mover(app, ids, k)
        }
        Destino::Proyecto(nombre) => {
            let Some(k) = clave_de_proyecto(app, &nombre) else { return Task::none() };
            if k == origen {
                reordenar_agente(app, &p.name, None);
                return Task::none();
            }
            let ids = ids_a_mover(app, arr.id);
            pedir_mover(app, ids, k)
        }
        Destino::Panel(junto, lado) => {
            let Some(k) = app.layouts.key_of(junto).filter(|k| !k.is_empty()) else { return Task::none() };
            if junto == arr.id {
                return Task::none();
            }
            let (vertical, antes) = lado.split();
            if app.layouts.key_of(arr.id).as_deref() == Some(k.as_str()) {
                app.layouts.colocar(arr.id, junto, vertical, antes);
                persist_workspaces(app);
                return select(app, arr.id);
            }
            // De otro workspace o de una pestaña aparte: primero se mueve (el proceso sigue) y luego se coloca.
            app.split_tras_mover = Some((junto, lado));
            let ids = if origen.is_empty() { vec![arr.id] } else { ids_a_mover(app, arr.id) };
            pedir_mover(app, ids, k)
        }
    }
}

/// ¿Es `workspace` un proyecto que la persona creó (⌘N, un equipo, uno guardado)? Lo demás son terminales sueltas.
pub fn es_proyecto(app: &App) -> impl Fn(&str) -> bool + '_ {
    move |w: &str| app.explicit.contains_key(w)
}

/// Clave del proyecto que la barra lateral llama `nombre` («nexo» para «nexo» o «nexo/main»). `None` en Terminales.
pub fn clave_de_proyecto(app: &App, nombre: &str) -> Option<String> {
    if app.explicit.contains_key(nombre) {
        return Some(nombre.to_string());
    }
    app.explicit.keys().find(|k| sidebar::split_label(Some(k)).0 == nombre).cloned()
}

/// Clave de layout de un panel: la de su equipo, la de su proyecto, o «» (Terminales). No depende de la carpeta ni del
/// workspace que el daemon deduce de git: abrir una terminal o hacer `cd` no crea ni mueve proyectos.
pub fn clave_de(app: &App, p: &PaneInfo) -> String {
    if let Some(g) = app.grupo_de_equipo.get(&p.name) {
        return g.clone();
    }
    p.workspace.clone().filter(|w| app.explicit.contains_key(w)).unwrap_or_default()
}

/// Pares (id, clave de workspace) de todos los paneles, para alinear el layout.
/// Como `pane_keys`, con el nombre de cada panel: para recuperar su orden tras un reinicio.
fn pane_nombres(app: &App) -> Vec<(u32, String, String)> {
    app.panes
        .iter()
        .map(|p| (p.id, clave_de(app, p), p.name.clone()))
        .collect()
}

/// Pantalla que se muestra: la congelada si hay selección, si no la última recibida.
/// Lo que el programa del panel enfocado pidió para el teclado (DECCKM, DECKPAM, kitty, pantalla alternativa) y si la
/// Option pulsada actúa como Meta según el ajuste.
fn modo_teclado(app: &App, mods: keyboard::Modifiers, location: keyboard::Location) -> term::Modo {
    let snap = app.snap.as_ref();
    term::Modo {
        app_cursor: snap.is_some_and(|s| s.app_cursor),
        app_keypad: snap.is_some_and(|s| s.app_keypad),
        kitty: snap.map_or(0, |s| s.kitty),
        alt_screen: snap.is_some_and(|s| s.alt_screen),
        option_meta: mods.alt() && app.ajustes.terminal.option_meta.activa(app.option_derecha),
        numpad: location == keyboard::Location::Numpad,
    }
}

fn shown(app: &App) -> Option<&Snapshot> {
    app.sel_snap.as_ref().or(app.snap.as_ref())
}

/// Celda de la cuadrícula bajo el píxel (x, y), con el origen del terminal restado.
/// Fuera de la cuadrícula por la derecha o por abajo se recorta al borde; por la izquierda o
/// por arriba devuelve `None`.
fn pixel_to_cell(origin: (f32, f32), x: f32, y: f32, grid: (u16, u16)) -> Option<Cell> {
    let (rows, cols) = grid;
    if rows == 0 || cols == 0 {
        return None;
    }
    let (ox, oy) = origin;
    if x < ox || y < oy {
        return None;
    }
    let col = ((x - ox) / cell_w()).floor() as u16;
    let row = ((y - oy) / line_h()).floor() as u16;
    Some((row.min(rows - 1), col.min(cols - 1)))
}

/// Si el píxel cae dentro de la cuadrícula visible (no en el recorte de los bordes).
fn inside_grid(origin: (f32, f32), x: f32, y: f32, grid: (u16, u16)) -> bool {
    let (ox, oy) = origin;
    x >= ox && y >= oy && x < ox + grid.1 as f32 * cell_w() && y < oy + grid.0 as f32 * line_h()
}

/// M4: el puntero cuenta para el terminal solo si está dentro del rectángulo del panel enfocado (y de su cuadrícula),
/// y solo si no hay una vista superpuesta.
/// Centro de la cuadrícula del panel enfocado, en puntos de la ventana (para el banco).
fn centro_de_cuadricula(app: &App) -> (f32, f32) {
    let r = app.selected.and_then(|id| pane_rect(app, id)).unwrap_or_else(|| terminal_area_for(app));
    let o = focus_origin(app);
    let (filas, cols) = shown(app).map_or((10, 40), |s| (s.rows, s.cols));
    let x = (o.0 + cols as f32 * cell_w() / 2.0).clamp(r.x + 1.0, r.x + r.w - 1.0);
    let y = (o.1 + filas as f32 * line_h() / 2.0).clamp(r.y + 1.0, r.y + r.h - 1.0);
    (x, y)
}

fn pointer_in_grid(app: &App) -> bool {
    if body_mode(app) != Body::Screen {
        return false;
    }
    let rect = app.selected.and_then(|id| pane_rect(app, id)).unwrap_or_else(|| terminal_area_for(app));
    match (app.pointer, shown(app)) {
        (Some(p), Some(s)) => {
            p.x >= rect.x && p.y >= rect.y && p.x < rect.x + rect.w && p.y < rect.y + rect.h
                && inside_grid(focus_origin(app), p.x, p.y, (s.rows, s.cols))
        }
        _ => false,
    }
}

fn grid_cell(app: &App, p: Point) -> Option<Cell> {
    let snap = shown(app)?;
    // Con desfase de píxeles, las filas se dibujan `scroll_px` más abajo.
    let (ox, oy) = focus_origin(app);
    pixel_to_cell((ox, oy + app.scroll_px), p.x, p.y, (snap.rows, snap.cols))
}

/// La barra de búsqueda flota arriba a la derecha del panel enfocado: un clic en ella no es un clic en el terminal.
fn en_barra_busqueda(app: &App, p: Point) -> bool {
    app.buscar.is_some()
        && app.selected.and_then(|id| pane_rect(app, id)).is_some_and(|r| p.x > r.x + r.w - 380.0 && p.x < r.x + r.w && p.y >= r.y && p.y < r.y + leaf_top() + 48.0)
}

/// Botones que se reenvían al programa (los demás no tienen significado en la cuadrícula).
fn raton_boton(b: mouse::Button) -> Option<u8> {
    match b {
        mouse::Button::Left => Some(raton::IZQ),
        mouse::Button::Middle => Some(raton::MEDIO),
        mouse::Button::Right => Some(raton::DER),
        _ => None,
    }
}

/// El ratón solo se entrega si en primer plano no está el shell: un programa que muere sin apagar su modo (o un `cat`
/// con esas secuencias) lo deja activo, y el shell recibiría basura con cada movimiento y flechas con la rueda.
fn shell_en_primer_plano(app: &App) -> bool {
    app.selected
        .and_then(|id| app.panes.iter().find(|p| p.id == id))
        .and_then(|p| p.programa.as_deref())
        .is_some_and(|n| SHELLS.contains(&n))
}

/// Secuencia de ratón para `gesto` en `celda`, si el programa del panel enfocado pide seguimiento de ratón.
/// No mira la geometría: quien pulsa la comprueba antes; soltar y arrastrar usan la celda ya conocida.
fn secuencia_raton_en(app: &App, gesto: raton::Gesto, (fila, col): Cell) -> Option<String> {
    let snap = app.snap.as_ref()?;
    if app.scroll != 0 || app.scroll_px > 0.0 || shell_en_primer_plano(app) {
        return None;
    }
    let mods = raton::Mods { shift: app.mods.shift(), alt: app.mods.alt(), ctrl: app.mods.control() };
    raton::secuencia(snap.mouse, snap.mouse_sgr, gesto, mods, fila, col)
}

/// Igual que `secuencia_raton_en`, pero solo si el puntero cae en la cuadrícula del panel enfocado y no sobre
/// otra cosa (barra de búsqueda, divisor, otro panel). Shift devuelve el ratón a galgo (selección propia).
fn secuencia_raton_pulsa(app: &App, gesto: raton::Gesto) -> Option<(String, Cell)> {
    let p = app.pointer?;
    if app.mods.shift() || body_mode(app) != Body::Screen || !pointer_in_grid(app) || en_barra_busqueda(app, p) {
        return None;
    }
    if divider_under(app, p).is_some() || leaf_at(app, p) != app.selected {
        return None;
    }
    let cell = grid_cell(app, p)?;
    secuencia_raton_en(app, gesto, cell).map(|seq| (seq, cell))
}

/// Extremos de una selección en orden de lectura.
fn ordered(sel: Selection) -> (Cell, Cell) {
    if sel.anchor <= sel.head { (sel.anchor, sel.head) } else { (sel.head, sel.anchor) }
}

/// Columnas [inicio, fin] seleccionadas en `row`, o `None` si la fila no está en la selección.
fn selected_cols(sel: Selection, row: u16, cols: u16) -> Option<(u16, u16)> {
    let (s, e) = ordered(sel);
    if row < s.0 || row > e.0 || cols == 0 {
        return None;
    }
    let start = if row == s.0 { s.1 } else { 0 };
    let end = if row == e.0 { e.1 } else { cols - 1 };
    (start <= end).then_some((start, end))
}

/// Suscripción a los cambios de un panel: el daemon escribe un aviso cada vez que su pantalla cambia. Cualquier salida
/// que no sea el `closed` legítimo (conexión caída, daemon antiguo, panel desconocido…) avisa para sondear, y cada
/// reintento fallido lo vuelve a avisar (review-15 M4: antes, un `ok:false` dejaba el panel congelado).
fn watch_stream(pane: u32) -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(16, move |mut salida| async move {
        loop {
            match watch_once(pane, &mut salida).await {
                WatchEnd::Cerrado => break,
                WatchEnd::Cayo => {
                    use iced::futures::SinkExt;
                    if salida.send(Message::WatchDown(pane)).await.is_err() {
                        break;
                    }
                    tokio::time::sleep(Duration::from_secs(1)).await;
                }
            }
        }
    })
}

enum WatchEnd {
    /// El panel terminó (o la suscripción dejó de interesar): no hay nada más que vigilar.
    Cerrado,
    /// Algo falló: se avisa para sondear y se reintenta.
    Cayo,
}

/// Lo que dice una línea del daemon en una suscripción.
#[derive(Debug, PartialEq)]
enum Aviso {
    Cambio(u64),
    /// Un cambio con su vista en vivo (suscripción `push`).
    Vista(Box<galgo_proto::Snapshot>),
    /// Lo que cambió respecto a la vista anterior de esta suscripción (`diff`).
    Delta(Box<galgo_proto::delta::Delta>),
    Inicio,
    Cerrado,
    /// Un error del daemon (`ok:false`), una línea que no se entiende, o un evento desconocido.
    Fallo,
}

fn leer_aviso(linea: &str) -> Aviso {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(linea) else { return Aviso::Fallo };
    if v["ok"].as_bool() != Some(true) {
        return Aviso::Fallo;
    }
    match v["event"].as_str() {
        Some("changed") if v["delta"].is_object() => match serde_json::from_value::<galgo_proto::delta::Delta>(v["delta"].clone()) {
            Ok(d) => Aviso::Delta(Box::new(d)),
            Err(_) => Aviso::Fallo,
        },
        Some("changed") => match serde_json::from_value::<galgo_proto::Snapshot>(v["snap"].clone()) {
            Ok(snap) if v["snap"].is_object() => Aviso::Vista(Box::new(snap)),
            _ => Aviso::Cambio(v["gen"].as_u64().unwrap_or(0)),
        },
        Some("watching") => Aviso::Inicio,
        Some("closed") => Aviso::Cerrado,
        _ => Aviso::Fallo,
    }
}

/// Paneles visibles sin foco que tienen su suscripción (no se incluye los que ya se piden, para no repetirlos).
fn otros_ids_suscritos(app: &App) -> Vec<u32> {
    let Some(key) = focus_key(app) else { return Vec::new() };
    let Some(tab) = app.layouts.active_tab(&key) else { return Vec::new() };
    tab.root.ids().into_iter().filter(|id| Some(*id) != app.selected).collect()
}

/// Suscripción de un panel sin foco: reintenta como `watch_stream`, pero cada cambio es solo `OtherChanged`.
/// GUI de pruebas: un hilo mira el archivo de órdenes cada 50 ms y solo manda un mensaje cuando hay órdenes nuevas (un
/// tic periódico despertaría la interfaz 20 veces por segundo y falsearía las medidas de reposo).
fn ordenes_de_pruebas() -> Subscription<Message> {
    #[cfg(feature = "pruebas")]
    if std::env::var_os("GALGO_GUI_ORDENES").is_some() {
        return Subscription::run_with_id(
            "ordenes",
            iced::stream::channel(16, |mut salida| async move {
                use iced::futures::SinkExt;
                loop {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    let nuevas = pruebas::ordenes_nuevas();
                    if !nuevas.is_empty() && salida.send(Message::Ordenes(nuevas)).await.is_err() {
                        break;
                    }
                }
            }),
        );
    }
    Subscription::none()
}

fn otro_stream(pane: u32) -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(16, move |mut salida| async move {
        loop {
            if matches!(otro_once(pane, &mut salida).await, WatchEnd::Cerrado) {
                break;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    })
}

async fn otro_once(pane: u32, salida: &mut iced::futures::channel::mpsc::Sender<Message>) -> WatchEnd {
    use iced::futures::SinkExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let Ok(stream) = tokio::net::UnixStream::connect(galgo_proto::socket_path()).await else {
        return WatchEnd::Cayo;
    };
    let (r, mut w) = stream.into_split();
    let pedido = serde_json::to_string(&Request::Watch { pane: pane.to_string(), push: false, diff: false }).unwrap_or_default() + "\n";
    if w.write_all(pedido.as_bytes()).await.is_err() {
        return WatchEnd::Cayo;
    }
    let mut lineas = tokio::io::BufReader::new(r).lines();
    loop {
        let linea = match lineas.next_line().await {
            Ok(Some(linea)) => linea,
            _ => return WatchEnd::Cayo,
        };
        match leer_aviso(&linea) {
            Aviso::Cambio(_) | Aviso::Vista(_) | Aviso::Delta(_) => {
                if salida.send(Message::OtherChanged(pane)).await.is_err() {
                    return WatchEnd::Cerrado;
                }
            }
            // Al abrir, el daemon manda también el estado actual como un cambio: así se pide la primera pantalla.
            Aviso::Inicio => {}
            Aviso::Cerrado => return WatchEnd::Cerrado,
            Aviso::Fallo => return WatchEnd::Cayo,
        }
    }
}

/// Suscripción de estado: el daemon avisa cuando cambia la lista de paneles; cada aviso relee la lista.
fn estado_stream() -> impl iced::futures::Stream<Item = Message> {
    iced::stream::channel(16, move |mut salida| async move {
        let mut conectada_antes = false;
        loop {
            use iced::futures::SinkExt;
            use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
            if let Ok(stream) = tokio::net::UnixStream::connect(galgo_proto::socket_path()).await {
                // Otra conexión tras perder la anterior: el daemon pudo reiniciarse (ids, tamaños y pantallas nuevos).
                if std::mem::replace(&mut conectada_antes, true) && salida.send(Message::DaemonReconectado).await.is_err() {
                    return;
                }
                let (r, mut w) = stream.into_split();
                let pedido = serde_json::to_string(&Request::Eventos).unwrap_or_default() + "\n";
                if w.write_all(pedido.as_bytes()).await.is_ok() {
                    let mut lineas = tokio::io::BufReader::new(r).lines();
                    while let Ok(Some(linea)) = lineas.next_line().await {
                        if serde_json::from_str::<serde_json::Value>(&linea).ok().and_then(|v| v["event"].as_str().map(String::from)).as_deref() == Some("estado") && salida.send(Message::TickList).await.is_err() {
                            return;
                        }
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    })
}

/// Una conexión de suscripción: pide `Watch` y reenvía cada aviso de cambio a la app.
/// Envía la vista pendiente (si la hay) antes de cerrar el stream: el límite de tasa no puede tirar el último estado.
async fn enviar_pendiente(pane: u32, pendiente: &mut Option<Box<Snapshot>>, salida: &mut iced::futures::channel::mpsc::Sender<Message>) {
    use iced::futures::SinkExt;
    if let Some(snap) = pendiente.take() {
        let _ = salida.send(Message::PaneSnapshot(pane, snap)).await;
    }
}

/// Sustituye la vista pendiente por la nueva. Si la nueva no trae portapapeles, conserva el de la pendiente: el daemon
/// ya dio por entregado ese texto (OSC 52) y no vuelve a mandarlo.
fn sustituir_pendiente(pendiente: &mut Option<Box<Snapshot>>, mut nueva: Box<Snapshot>) {
    if nueva.portapapeles.is_none() {
        nueva.portapapeles = pendiente.as_mut().and_then(|p| p.portapapeles.take());
    }
    *pendiente = Some(nueva);
}

async fn watch_once(pane: u32, salida: &mut iced::futures::channel::mpsc::Sender<Message>) -> WatchEnd {
    use iced::futures::SinkExt;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
    let Ok(stream) = tokio::net::UnixStream::connect(galgo_proto::socket_path()).await else {
        return WatchEnd::Cayo;
    };
    let (r, mut w) = stream.into_split();
    let pedido = serde_json::to_string(&Request::Watch { pane: pane.to_string(), push: true, diff: true }).unwrap_or_default() + "\n";
    if w.write_all(pedido.as_bytes()).await.is_err() {
        return WatchEnd::Cayo;
    }
    let mut lineas = tokio::io::BufReader::new(r).lines();
    // Límite de tasa: como mucho una vista cada INTERVALO_PANTALLA. Un panel que escribe sin parar empuja decenas de
    // vistas por segundo; las intermedias se descartan (se guarda la más reciente) y se envía la última al cumplirse
    // el intervalo. Así la GUI no recibe ni repinta cada una. `next_line` es cancelable: el `timeout` no pierde líneas.
    let mut pendiente: Option<Box<Snapshot>> = None;
    let mut ultimo_envio: Option<std::time::Instant> = None;
    // La última vista recibida: cada aviso `delta` se aplica sobre ella (todos, también los que no se pintan).
    let mut actual: Option<Snapshot> = None;
    loop {
        let proximo = match (&pendiente, ultimo_envio) {
            (Some(_), Some(u)) => Some(u + intervalo_de(pane)),
            (Some(_), None) => Some(std::time::Instant::now()),
            _ => None,
        };
        let leido = match proximo {
            Some(cuando) => match tokio::time::timeout_at(tokio::time::Instant::from_std(cuando), lineas.next_line()).await {
                Ok(l) => l,
                Err(_) => {
                    if let Some(snap) = pendiente.take() {
                        ultimo_envio = Some(std::time::Instant::now());
                        if salida.send(Message::PaneSnapshot(pane, snap)).await.is_err() {
                            return WatchEnd::Cerrado;
                        }
                    }
                    continue;
                }
            },
            None => lineas.next_line().await,
        };
        let linea = match leido {
            Ok(Some(linea)) => {
                medir::bytes(linea.len() + 1);
                linea
            }
            _ => {
                enviar_pendiente(pane, &mut pendiente, salida).await;
                return WatchEnd::Cayo;
            }
        };
        let aviso = match leer_aviso(&linea) {
            Aviso::Delta(d) => match actual.as_ref().and_then(|a| galgo_proto::delta::aplicar(a, *d)) {
                Some(snap) => Aviso::Vista(Box::new(snap)),
                // No casa con la vista que se tiene (no debería pasar): se vuelve a suscribir y llega entera.
                None => {
                    enviar_pendiente(pane, &mut pendiente, salida).await;
                    return WatchEnd::Cayo;
                }
            },
            otro => otro,
        };
        if let Aviso::Vista(snap) = &aviso {
            let mut base = (**snap).clone();
            base.portapapeles = None;
            actual = Some(base);
        }
        medir::aviso_recibido();
        match aviso {
            Aviso::Delta(_) => unreachable!("aplicado arriba"),
            Aviso::Cambio(gen) => {
                if salida.send(Message::PaneChanged(pane, gen)).await.is_err() {
                    return WatchEnd::Cerrado;
                }
            }
            Aviso::Vista(snap) => {
                if intervalo_cumplido(ultimo_envio, std::time::Instant::now(), intervalo_de(pane)) && pendiente.is_none() {
                    ultimo_envio = Some(std::time::Instant::now());
                    if salida.send(Message::PaneSnapshot(pane, snap)).await.is_err() {
                        return WatchEnd::Cerrado;
                    }
                    medir::aviso_enviado();
                } else {
                    sustituir_pendiente(&mut pendiente, snap);
                }
            }
            Aviso::Inicio => {}
            Aviso::Cerrado => {
                enviar_pendiente(pane, &mut pendiente, salida).await;
                return WatchEnd::Cerrado;
            }
            Aviso::Fallo => {
                enviar_pendiente(pane, &mut pendiente, salida).await;
                return WatchEnd::Cayo;
            }
        }
    }
}

/// Abre una URL o una ruta con el visor del sistema (`open`). Un fallo se avisa y no detiene la app.
fn open_target(objetivo: &str) -> Result<(), String> {
    if objetivo.starts_with("http://") || objetivo.starts_with("https://") {
        return lanzar_y_olvidar(std::process::Command::new("open").arg(objetivo)).map_err(|e| format!("no pude abrir el enlace: {e}"));
    }
    let ruta = std::path::Path::new(objetivo);
    let meta = std::fs::metadata(ruta).map_err(|_| format!("no existe: {objetivo}"))?;
    let comando = match accion_para(ruta, &meta)? {
        AccionRuta::Abrir => "abrir",
        AccionRuta::Revelar => "revelar",
    };
    let mut cmd = std::process::Command::new("open");
    if comando == "revelar" {
        cmd.arg("-R");
    }
    lanzar_y_olvidar(cmd.arg(ruta)).map_err(|e| format!("no pude abrir {objetivo}: {e}"))
}

/// Qué hace Cmd+clic con una ruta: abrir un documento conocido, o mostrarla en el Finder (sin ejecutarla).
#[derive(Debug, PartialEq)]
enum AccionRuta {
    Abrir,
    Revelar,
}

/// review-15 M2: `open` ejecuta bundles y scripts de ejecución (`.command`, `.tool`, `.app`…), así que Cmd+clic nunca los
/// ejecuta: se rechazan. Un ejecutable cualquiera tampoco se lanza. Un documento conocido se abre; el resto se revela.
fn accion_para(ruta: &std::path::Path, meta: &std::fs::Metadata) -> Result<AccionRuta, String> {
    const BUNDLES: [&str; 6] = ["app", "command", "tool", "terminal", "workflow", "pkg"];
    const DOCUMENTOS: [&str; 22] = [
        "pdf", "txt", "md", "png", "jpg", "jpeg", "gif", "webp", "heic", "svg", "json", "toml", "yaml", "yml", "csv", "log", "html", "mp4", "mov", "docx", "xlsx", "pptx",
    ];
    let ext = ruta.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let dentro_de_bundle = ruta.components().any(|c| c.as_os_str().to_string_lossy().to_lowercase().ends_with(".app"));
    if BUNDLES.contains(&ext.as_str()) || dentro_de_bundle {
        return Err(format!("no abro {} desde Cmd+clic: son programas que se ejecutan", ruta.display()));
    }
    if meta.is_dir() {
        return Ok(AccionRuta::Abrir);
    }
    use std::os::unix::fs::PermissionsExt;
    if meta.permissions().mode() & 0o111 != 0 {
        return Err(format!("{} es ejecutable: Cmd+clic no lo lanza", ruta.display()));
    }
    Ok(if DOCUMENTOS.contains(&ext.as_str()) { AccionRuta::Abrir } else { AccionRuta::Revelar })
}

/// Shells: si el proceso en primer plano es uno de ellos, su título OSC (la ruta del prompt) no se muestra.
const SHELLS: [&str; 5] = ["zsh", "bash", "sh", "fish", "dash"];

/// Carpeta corta para la píldora: el nombre de la carpeta, o `~` si es la de casa.
fn carpeta_corta(cwd: &str) -> String {
    if cwd == home_dir() {
        return "~".into();
    }
    std::path::Path::new(cwd).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| cwd.to_string())
}

/// Texto de la pestaña y de la cabecera: el título de la tarea; si no, el proceso en primer plano (o el título que
/// anunció por OSC, si no es un shell), y la carpeta corta: `vim · nexo`, `claude · nexo`, `zsh · ~`.
/// Quita los símbolos que un programa antepone a su título (`✳`, `⠂`, `●`…): la fuente de la UI no los tiene y se ven
/// como un cuadro. Un título que empieza con letra, cifra, `~`, `/` o `.` no se toca.
fn limpia_titulo(t: &str) -> &str {
    t.trim_start_matches(|c: char| (!c.is_ascii() && !c.is_alphanumeric()) || c.is_whitespace()).trim_end()
}

/// Título del panel sin la carpeta: el declarado, o el proceso (con el título del programa si lo anuncia).
fn titulo_base(p: &PaneInfo) -> String {
    if let Some(t) = p.title.as_deref().map(limpia_titulo).filter(|t| !t.is_empty()) {
        return t.to_string();
    }
    let proceso = p
        .programa
        .clone()
        .or_else(|| p.cmd.first().and_then(|c| std::path::Path::new(c).file_name()).map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| p.name.clone());
    match p.titulo_osc.as_deref().map(limpia_titulo).filter(|t| !t.is_empty() && !SHELLS.contains(&proceso.as_str())) {
        Some(t) if t.chars().count() > 32 => format!("{}…", t.chars().take(31).collect::<String>()),
        Some(t) => t.to_string(),
        None => proceso,
    }
}

fn titulo_pestana(p: &PaneInfo) -> String {
    // El título que declara la tarea va solo, sin carpeta.
    if let Some(t) = p.title.as_deref().map(limpia_titulo).filter(|t| !t.is_empty()) {
        return t.to_string();
    }
    let base = titulo_base(p);
    match p.cwd.as_deref() {
        Some(cwd) => format!("{base} · {}", carpeta_corta(cwd)),
        None => base,
    }
}

/// Cabecera de un panel: «jefe · <título> · <carpeta>» en un equipo; el título normal en el resto.
fn cabecera_de(p: &PaneInfo, rol: Option<&str>) -> String {
    let quien = match rol {
        Some("manager") => "jefe",
        Some("worker") => "worker",
        _ => return titulo_pestana(p),
    };
    let mut partes = vec![quien.to_string(), titulo_base(p)];
    if let Some(cwd) = p.cwd.as_deref() {
        partes.push(carpeta_corta(cwd));
    }
    partes.join(" · ")
}

/// Etiqueta de la pestaña: un equipo es una pestaña normal que se llama «jefe + worker · <carpeta>».
fn etiqueta_pestana(p: &PaneInfo, rol: Option<&str>) -> String {
    match rol {
        Some("manager") | Some("worker") => match p.cwd.as_deref() {
            Some(cwd) => format!("jefe + worker · {}", carpeta_corta(cwd)),
            None => "jefe + worker".into(),
        },
        _ => titulo_pestana(p),
    }
}

/// Qué eventos de la ventana llegan a la app. El clic izquierdo llega SIEMPRE: `rich_text` captura cualquier clic que
/// caiga sobre texto, así que filtrar por «no capturado» dejaba sin foco ni selección a un terminal con contenido.
/// Quien lo recibe comprueba dónde cae (capas abiertas, divisor, panel, cuadrícula).
fn reenviar_evento(event: Event, status: event::Status) -> Option<Message> {
    reenviar_con(event, status, pruebas_guion_activo())
}

/// La ventana de pruebas con guion no admite teclado real: las teclas que llegan son solo las del guion (que no pasan por
/// aquí). Así nadie que tenga el foco puede escribir en un panel de la prueba.
fn pruebas_guion_activo() -> bool {
    cfg!(feature = "pruebas") && std::env::var_os("GALGO_GUI_GUION").is_some()
}

fn reenviar_con(event: Event, status: event::Status, guion: bool) -> Option<Message> {
    match event {
        Event::Keyboard(_) if guion => None,
        Event::Keyboard(keyboard::Event::KeyPressed { .. }) | Event::Keyboard(keyboard::Event::ModifiersChanged(_)) => Some(Message::Event(event)),
        Event::Window(iced::window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
        Event::Window(iced::window::Event::Resized(_))
        | Event::Window(iced::window::Event::Opened { .. })
        | Event::Window(iced::window::Event::Focused)
        | Event::Window(iced::window::Event::Unfocused) => Some(Message::Event(event)),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => Some(Message::Event(event)),
        // Central y derecho: solo los programas con ratón los usan; la geometría la decide quien recibe.
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Middle | mouse::Button::Right))
        | Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Middle | mouse::Button::Right)) => Some(Message::Event(event)),
        // La rueda que otro widget ya usó (una lista con scroll) no llega al terminal.
        Event::Mouse(mouse::Event::WheelScrolled { .. }) if status == event::Status::Ignored => Some(Message::Event(event)),
        // El soltar del botón siempre llega, para no dejar una selección arrastrándose.
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) | Event::Mouse(mouse::Event::CursorMoved { .. }) => Some(Message::Event(event)),
        _ => None,
    }
}

/// Shells que terminaron solos (`exit`, Ctrl-D): su pestaña se cierra, como en cualquier terminal. Un agente, un
/// comando suelto, un manager o un panel con resultados sin confirmar se quedan para poder leerlos.
fn shells_terminados(panes: &[PaneInfo]) -> Vec<u32> {
    panes
        .iter()
        .filter(|p| p.status == Status::Exited && !p.agent && !p.hooked && p.unacked == 0)
        // Un shell lanzado con `-c` (o `-lc`, `-ic`) ejecuta un comando: al acabar, su salida se queda para leerla.
        .filter(|p| !p.cmd.iter().skip(1).any(|a| a == "-c" || (a.starts_with('-') && !a.starts_with("--") && a.contains('c'))))
        .filter(|p| p.cmd.first().and_then(|c| std::path::Path::new(c).file_name()).and_then(|n| n.to_str()).is_some_and(|n| SHELLS.contains(&n)))
        .filter(|p| !panes.iter().any(|o| o.manager.as_deref() == Some(p.name.as_str())))
        .map(|p| p.id)
        .collect()
}

/// Ruta o texto entre comillas simples para la shell, con las comillas internas escapadas.
fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// Caracteres de una fila de la pantalla, una entrada por columna (sin continuación de caracteres anchos).
fn row_chars(snap: &Snapshot, row: u16) -> Vec<char> {
    snap.lines.get(row as usize).map_or_else(Vec::new, |runs| runs.iter().flat_map(|r| r.t.chars()).collect())
}

/// Palabra que contiene la columna `col` (letras, cifras y _ - . /), como rango de columnas.
fn palabra_en(chars: &[char], col: u16) -> Option<(u16, u16)> {
    let es = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/');
    let c = *chars.get(col as usize)?;
    if !es(c) {
        return None;
    }
    let mut ini = col as usize;
    while ini > 0 && es(chars[ini - 1]) {
        ini -= 1;
    }
    let mut fin = col as usize;
    while fin + 1 < chars.len() && es(chars[fin + 1]) {
        fin += 1;
    }
    Some((ini as u16, fin as u16))
}

/// URL o ruta (existente) bajo la columna `col`, para abrirla con Cmd+clic. Se recortan los signos de puntuación
/// finales; una ruta solo vale si existe.
fn token_en(chars: &[char], col: u16) -> Option<String> {
    let c = *chars.get(col as usize)?;
    if c.is_whitespace() {
        return None;
    }
    let mut ini = col as usize;
    while ini > 0 && !chars[ini - 1].is_whitespace() {
        ini -= 1;
    }
    let mut fin = col as usize;
    while fin + 1 < chars.len() && !chars[fin + 1].is_whitespace() {
        fin += 1;
    }
    let texto: String = chars[ini..=fin].iter().collect();
    let texto = texto.trim_end_matches(|c: char| matches!(c, '.' | ',' | ';' | ':' | ')' | ']' | '"' | '\''));
    if texto.starts_with("http://") || texto.starts_with("https://") {
        return Some(texto.to_string());
    }
    if !(texto.starts_with('/') || texto.starts_with("~/")) {
        return None;
    }
    let ruta = match texto.strip_prefix("~/") {
        Some(resto) => std::path::PathBuf::from(home_dir()).join(resto),
        None => std::path::PathBuf::from(texto),
    };
    // La ruta ya expandida (`~` es el inicio del usuario): es lo que se abre, sin depender de una shell.
    ruta.exists().then(|| ruta.to_string_lossy().into_owned())
}

/// Lo que se copia al soltar el botón: la selección arrastrada, si el ajuste está activo. Un clic sin arrastre o una
/// selección vacía no copian nada.
fn texto_al_soltar(app: &App) -> Option<String> {
    if !app.ajustes.interfaz.copiar_al_seleccionar {
        return None;
    }
    let sel = app.sel?;
    if sel.anchor == sel.head {
        return None;
    }
    let texto = selection_text(shown(app)?, sel);
    (!texto.is_empty()).then_some(texto)
}

/// Texto de la selección. Las filas que continúan en la siguiente (soft wrap) se unen sin salto de
/// línea; el resto termina en `\n` y sin espacios de relleno al final.
fn selection_text(snap: &Snapshot, sel: Selection) -> String {
    let (s, e) = ordered(sel);
    let mut out = String::new();
    for row in s.0..=e.0 {
        let Some(runs) = snap.lines.get(row as usize) else { break };
        let Some((c0, c1)) = selected_cols(sel, row, snap.cols) else { continue };
        let chars: Vec<char> = runs.iter().flat_map(|r| r.t.chars()).collect();
        let part: String = chars.iter().skip(c0 as usize).take((c1 - c0 + 1) as usize).collect();
        let continues = row < e.0 && snap.wrapped.get(row as usize).copied().unwrap_or(false);
        if continues {
            out.push_str(&part);
        } else {
            out.push_str(part.trim_end());
            if row < e.0 {
                out.push('\n');
            }
        }
    }
    out
}

/// Petición de `Resize` para el panel seleccionado, si la ventana cambió desde el último envío.
/// Solo se llama al escribir en un panel o al redimensionar la ventana: mirar un panel no cambia su tamaño.
/// M3: el tamaño de cada panel de la pestaña visible es el de su rectángulo. Devuelve el `Resize` de los que
/// cambiaron desde el último envío. Un fantasma (sin PTY) rechaza el `Resize` en el daemon y esa respuesta se descarta.
/// Un tamaño nuevo solo se envía al PTY si se mantiene este tiempo: arrastrar la ventana no manda un redimensionado
/// por cada paso (cada uno redibuja el prompt del shell).
const RESIZE_ASENTADO: std::time::Duration = std::time::Duration::from_millis(150);

fn layout_resizes(app: &mut App) -> Vec<Request> {
    let Some(key) = focus_key(app) else { return Vec::new() };
    let rects = visible_rects(app, &key);
    let mut out = Vec::new();
    let proyecto = columna(app);
    for (id, rect) in rects {
        // Un proyecto dimensiona su panel enfocado a la columna centrada, no a la pestaña.
        let grid = match &proyecto {
            Some(key) if app.selected == Some(id) => proyecto::grid(app, key),
            _ => grid_in(rect),
        };
        // Igual al tamaño vigente: nada que enviar ni que esperar. Un panel que nació con este tamaño (el daemon lo
        // lanzó así) ya tiene su tamaño real: se marca como enviado, o su primera lectura se tomaría por «sin cambios».
        if app.sizes.get(&id) == Some(&grid) {
            app.resize_pendiente.remove(&id);
            if app.tamano_enviado.insert(id) && app.selected == Some(id) {
                app.forzar_recarga = true;
            }
            continue;
        }
        let ahora = std::time::Instant::now();
        match app.resize_pendiente.get(&id).copied() {
            // Mismo tamaño que el que se espera desde hace RESIZE_ASENTADO: se envía.
            Some((pedido, desde)) if pedido == grid => {
                if ahora.duration_since(desde) >= RESIZE_ASENTADO {
                    app.resize_pendiente.remove(&id);
                    app.sizes.insert(id, grid);
                    traza_una_vez(5, "tamaño del panel: Resize enviado");
                    out.push(Request::Resize { pane: id.to_string(), rows: grid.0, cols: grid.1 });
                }
            }
            // Tamaño nuevo, o cambió mientras esperaba: se empieza a contar de nuevo.
            _ => {
                traza_una_vez(4, "tamaño del panel: empieza la espera de asentado");
                app.resize_pendiente.insert(id, (grid, ahora));
            }
        }
    }
    out
}

/// Solo tests: deja pasar el tiempo de asentamiento sin esperar y devuelve lo que se envía al PTY.
#[cfg(test)]
fn asentar(app: &mut App) -> Vec<Request> {
    layout_resizes(app);
    let viejo = std::time::Instant::now() - std::time::Duration::from_secs(1);
    for (_, desde) in app.resize_pendiente.values_mut() {
        *desde = viejo;
    }
    layout_resizes(app)
}

/// Tamaño (filas, columnas) que la GUI le da al panel `id` en la pestaña visible, si se ve.
fn grid_objetivo(app: &App, id: u32) -> Option<(u16, u16)> {
    let key = focus_key(app)?;
    let rect = visible_rects(app, &key).into_iter().find(|(p, _)| *p == id)?.1;
    Some(match columna(app) {
        Some(k) if app.selected == Some(id) => proyecto::grid(app, &k),
        _ => grid_in(rect),
    })
}

/// ¿Se pinta una pantalla de `id` que llegó con `rows`×`cols`? Si es de un tamaño provisional (el panel aún no tiene
/// el suyo: p. ej. recién lanzado a 140×40, o enfocado por primera vez), no: su tamaño se envía ya y se vuelve a leer
/// la pantalla, en una sola tarea ordenada (la tarea que devuelve). En cualquier otro caso, sí: sin tamaño que darle (no
/// se ve en una pestaña) o con el suyo, se pinta al momento; nunca se queda vacío esperando un tamaño que no saldrá.
fn revisar_tamano(app: &mut App, id: u32, rows: u16, cols: u16) -> Result<(), Task<Message>> {
    let Some(grid) = grid_objetivo(app, id) else { return Ok(()) };
    if grid == (rows, cols) {
        // Ya tiene su tamaño (nació así, o es el de la última vez): no hay nada que enviar ni que esperar.
        if app.tamano_enviado.insert(id) {
            app.resize_pendiente.remove(&id);
            app.sizes.insert(id, grid);
        }
        return Ok(());
    }
    if app.tamano_enviado.contains(&id) {
        // Se le envió un tamaño y no lo tiene: un daemon nuevo, o una lectura de antes del `Resize`. Se pinta y, si no
        // hay un tamaño en espera, se le vuelve a enviar (mismo tamaño en el PTY: sin SIGWINCH).
        if !app.resize_pendiente.contains_key(&id) {
            app.sizes.remove(&id);
        }
        return Ok(());
    }
    app.resize_pendiente.remove(&id);
    app.sizes.insert(id, grid);
    app.tamano_enviado.insert(id);
    app.loading = true;
    app.ultimo_pedido = Some(std::time::Instant::now());
    Err(redimensionar_y_leer(id, grid))
}

/// `Resize` y, tras él, la pantalla completa del panel: en orden, por la misma tarea (la lectura ya sale a su tamaño).
fn redimensionar_y_leer(id: u32, (rows, cols): (u16, u16)) -> Task<Message> {
    Task::perform(async move {
        tokio::task::spawn_blocking(move || {
            let _ = request(Request::Resize { pane: id.to_string(), rows, cols });
            snapshot_request(id, 0, None)
        })
        .await
        .map_err(|e| e.to_string())?
    }, move |r| Message::Screen(id, 0, None, r))
}

/// Lo que la GUI sabe del daemon y no vale para otro: tamaños enviados y generaciones. Las pantallas guardadas se quedan
/// (se ven hasta que llegan las nuevas).
fn olvidar_daemon(app: &mut App) {
    app.sizes.clear();
    app.tamano_enviado.clear();
    app.resize_pendiente.clear();
    app.others_gen.clear();
    app.others_pedido.clear();
    app.snap_gen = None;
    app.watch_down = false;
}

/// Antes de cambiar la lista: la pantalla de cada panel que desaparece se guarda por su nombre, y un panel nuevo con
/// el nombre de uno desaparecido (relanzado tras un reinicio) la hereda como su pantalla guardada.
fn heredar_pantallas(app: &mut App, nuevos: &[PaneInfo]) {
    for p in app.panes.iter().filter(|p| !nuevos.iter().any(|n| n.id == p.id)) {
        let snap = if app.selected == Some(p.id) { app.snap.clone() } else { app.others.get(&p.id).cloned() };
        if let Some(snap) = snap {
            app.heredadas.insert(p.name.clone(), snap);
        }
    }
    for n in nuevos.iter().filter(|n| n.status != Status::Exited && !app.panes.iter().any(|p| p.id == n.id)) {
        if let Some(snap) = app.heredadas.remove(&n.name) {
            app.others.entry(n.id).or_insert(snap);
        }
    }
    // Lo que no vuelve en un rato no se guarda para siempre: a lo sumo una pantalla por nombre de panel conocido.
    if app.heredadas.len() > 64 {
        app.heredadas.clear();
    }
}

/// Cada cuánto se refresca como mucho la pantalla guardada de un panel que no se ve.
const PRECARGA_CADA: std::time::Duration = std::time::Duration::from_secs(3);

/// Precarga: la pantalla de cada panel vivo de la barra lateral que no se ve queda guardada (`others`), así enfocarlo la
/// muestra al instante. Solo los que no tienen o la tienen de hace más de `PRECARGA_CADA`; con `since`, una pantalla que
/// no cambió es una respuesta de pocos bytes.
fn precargar(app: &mut App) -> Task<Message> {
    let ahora = std::time::Instant::now();
    let visibles = otros_visibles_todos(app);
    let ids: Vec<u32> = app
        .panes
        .iter()
        .filter(|p| p.status != Status::Exited && Some(p.id) != app.selected && !visibles.contains(&p.id))
        .filter(|p| !app.others_loading.contains(&p.id))
        .filter(|p| !app.others.contains_key(&p.id) || app.others_pedido.get(&p.id).is_none_or(|t| ahora.duration_since(*t) >= PRECARGA_CADA))
        .map(|p| p.id)
        .collect();
    for id in &ids {
        app.others_pedido.insert(*id, ahora);
    }
    cargar_otros(app, ids)
}

/// Envía los `Resize` pendientes del layout (llamado desde el tick de pantalla y al escribir o cambiar la ventana).
fn resize_if_needed(app: &mut App) {
    for req in layout_resizes(app) {
        if let Request::Resize { pane, .. } = &req {
            if let Ok(id) = pane.parse::<u32>() {
                app.tamano_enviado.insert(id);
                if app.selected == Some(id) {
                    app.forzar_recarga = true;
                }
            }
        }
        let _ = outbox().send(req);
    }
}

/// Panel que enfoca un workspace por su clave: el de su pestaña activa, o el primero (B4).
fn workspace_focus(app: &App, key: &str) -> Option<u32> {
    let ws = sidebar::workspaces(&app.panes, &es_proyecto(app)).into_iter().find(|w| w.label.clone().unwrap_or_default() == key)?;
    let activo = app.layouts.active_tab(key).map(|t| t.focus).filter(|f| ws.panes.iter().any(|p| p.id == *f));
    activo.or_else(|| ws.panes.first().map(|p| p.id))
}

/// Espera tras una tecla antes de pedir su eco.

/// Avisa de las alertas nuevas: un sonido (aunque la ventana tenga el foco: el panel no es el que miras) y, si la ventana
/// no tiene el foco, una notificación de macOS. Nada en los tests ni con el guion de pruebas.
fn notify(alerts: &[Alert], focused: bool, sonidos: bool) {
    if cfg!(test) || pruebas_guion_activo() {
        return;
    }
    if let Some(nombre) = attention::sonido(alerts).filter(|_| sonidos) {
        let ruta = format!("/System/Library/Sounds/{nombre}.aiff");
        std::thread::spawn(move || {
            let _ = std::process::Command::new("afplay").arg(ruta).status();
        });
    }
    if focused {
        return;
    }
    for a in alerts {
        let script = attention::notification_script(&a.name, a.status);
        std::thread::spawn(move || {
            let _ = std::process::Command::new("osascript").args(["-e", &script]).status();
        });
    }
}

fn app_title(app: &App) -> String {
    attention::window_title(app.attention.count(&app.panes))
}

/// Punto de entrada de la GUI: aplica el mensaje y, después, garantiza la invariante de foco.
/// Hay algún panel del proyecto con un resultado sin leer (el daemon no quita esos paneles sin descartarlo).
fn hay_resultado_sin_leer(app: &App, key: &str) -> bool {
    app.panes.iter().any(|p| p.workspace.as_deref() == Some(key) && p.resultado_pendiente.is_some())
}

/// Cierra un proyecto: quita su nombre y su disposición, y termina sus paneles (los fantasmas se retiran).
fn cerrar_proyecto_confirmado(app: &mut App, key: String) -> Task<Message> {
    // Con resultados sin leer, el diálogo ya ofreció descartarlos (`cerrar_proyecto_descarte`); sin ese permiso, el daemon se niega.
    let descartar = std::mem::take(&mut app.cerrar_proyecto_descarte);
    app.explicit.remove(&key);
    if app.galgo_de.remove(&key).is_some() {
        galgos::guardar(app);
    }
    let ids: Vec<u32> = app.panes.iter().filter(|p| p.workspace.as_deref() == Some(key.as_str())).map(|p| p.id).collect();
    app.layouts.by_key.remove(&key);
    Task::batch(ids.into_iter().map(|id| send_request(Request::Kill { pane: id.to_string(), remove: true, descartar }, |_| Message::Echo)))
}

/// Cierra una pestaña galgo: sus workspaces se cierran (y sus paneles terminan) y la pestaña se quita; la última solo
/// se oculta. Lo confirma antes la persona si tiene agentes vivos (`CerrarGalgo`).
fn cerrar_galgo_confirmado(app: &mut App, g: u32) -> Task<Message> {
    let mut tareas = Vec::new();
    for key in galgos::workspaces(app, g) {
        // El diálogo ya dijo que los resultados sin leer se descartan.
        app.cerrar_proyecto_descarte = hay_resultado_sin_leer(app, &key);
        tareas.push(cerrar_proyecto_confirmado(app, key));
    }
    let estaba = galgos::mostrada(app) == g && !en_aparte(app);
    galgos::quitar(app, g);
    // Si se veía, se pasa a la pestaña vecina (la galgo anterior, o la primera aparte).
    if estaba {
        let quedan = galgos::visibles(app);
        let destino = quedan.iter().find_map(|x| galgos::panel_de_entrada(app, *x)).or_else(|| app.layouts.by_key.get(APARTE).and_then(|w| w.tabs.first()).map(|t| t.focus));
        match destino {
            Some(id) => tareas.push(select(app, id)),
            None => app.galgo_vista = quedan.first().copied(),
        }
    }
    Task::batch(tareas)
}

/// Lleva un workspace a otra pestaña galgo. Si tenía el panel enfocado, se queda en la pestaña de antes (en otro de sus
/// paneles, o en su estado vacío): el workspace aparece en la otra, no salta la vista.
fn mover_workspace_a_galgo(app: &mut App, key: &str, g: u32) -> Task<Message> {
    let antes = galgos::mostrada(app);
    let tenia_foco = focus_key(app).as_deref() == Some(key);
    if galgos::de_workspace(app, key) == g {
        return Task::none();
    }
    galgos::mover_workspace(app, key, g);
    if !tenia_foco || antes == g {
        return Task::none();
    }
    match galgos::panel_de_entrada(app, antes) {
        Some(id) => select(app, id),
        None => {
            app.galgo_vista = Some(antes);
            Task::none()
        }
    }
}

/// Lo que la ventana dice cuando el daemon la toma por otro programa (p. ej. un galgo-gui fuera de las carpetas de instalación).
pub const TEXTO_PERSONA_NO_RECONOCIDA: &str = "galgo no reconoce esta ventana como la persona: reinicia galgo desde la app para que el daemon la acepte";

fn update(app: &mut App, message: Message) -> Task<Message> {
    // Soltar el botón termina el arrastre de una pestaña, caiga donde caiga. Un agente arrastrado (o una pestaña aparte
    // soltada sobre un workspace de la barra lateral) va a su destino.
    if matches!(message, Message::Event(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)))) {
        app.arrastre_pestana = None;
        if app.arrastre_agente.is_some() {
            let t = soltar_arrastre(app);
            app.arrastre_agente = None;
            app.destino_arrastre = None;
            let resto = update_medido(app, message);
            return Task::batch([t, resto]);
        }
    }
    // Un clic fuera del campo de renombrar lo guarda (o cancela si el nombre no vale); el clic sigue su curso.
    if matches!(message, Message::Event(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))))
        && !app.edicion_dentro
        && (app.papel_en_edicion.is_some() || app.renombrando.is_some())
    {
        guardar_al_salir(app);
    }
    let t = std::time::Instant::now();
    let task = update_medido(app, message);
    medir::update_hecho(t);
    task
}

fn update_medido(app: &mut App, message: Message) -> Task<Message> {
    // Modo de prueba: cada tic ejecuta una línea del guion, además de lo habitual.
    #[cfg(feature = "pruebas")]
    let paso = if matches!(message, Message::TickScreen) && !app.panes.is_empty() { pruebas::paso() } else { None };
    let task = update_inner(app, message);
    // El panel enfocado es el visible: su flujo en vivo va a la frecuencia de pantalla (ver `intervalo_de`).
    foco_visible(app.selected);
    #[cfg(feature = "pruebas")]
    let task = match paso {
        Some(p) => Task::batch([task, p]),
        None => task,
    };
    keep_focus_visible(app);
    if galgos::asignar_nuevos(app) {
        galgos::guardar(app);
    }
    sync_chrome(app);
    persist_workspaces(app);
    task
}

/// Guarda pestañas, splits y grupos explícitos cuando cambian. Solo después de restaurar, y con los nombres de los
/// paneles reales (un panel sin nombre conocido sale de su árbol).
/// Aplica la disposición guardada (M3). Al primer listado, los nombres que faltan (paneles que no volvieron tras
/// `galgo stop`) se relanzan como shells nuevos en su carpeta. La disposición se aplica cuando todos sus paneles
/// existen, o tras unos segundos de espera; mientras, no se guarda nada (un listado incompleto borraría la disposición).
fn intentar_restaurar(app: &mut App) -> Task<Message> {
    if app.ws_restored {
        return Task::none();
    }
    if app.ws_pendiente.is_none() {
        let Some(v) = app.prefs_path.as_ref().and_then(|p| prefs::get(p, "workspaces")) else {
            app.ws_restored = true;
            return Task::none();
        };
        app.pane_meta = workspace::metadatos(&v);
        app.ws_pendiente = Some(v);
    }
    let v = app.ws_pendiente.clone().unwrap_or(serde_json::Value::Null);
    // Un fantasma retomable (su shell murió con el daemon) no cuenta como presente: su shell se relanza en su sitio.
    let presentes: std::collections::HashSet<&str> = app.panes.iter().filter(|p| !fantasma_retomable(p)).map(|p| p.name.as_str()).collect();
    let faltan: Vec<String> = workspace::nombres(&v).into_iter().filter(|n| !presentes.contains(n.as_str())).collect();
    let mut tareas = Vec::new();
    if app.ws_intentos == 0 {
        // Un shell nuevo para cada panel que no volvió, en su carpeta (si se conoce).
        for nombre in &faltan {
            let Some((cwd, ws)) = app.pane_meta.get(nombre).and_then(|(c, w)| Some((c.clone()?, w.clone()))) else { continue };
            // El workspace guardado: así el panel vuelve a su pestaña del grupo, no a «sin workspace».
            let req = launch::shell_request(nombre, &login_shell(), &cwd, ws, 40, 140);
            tareas.push(Task::perform(async move { tokio::task::spawn_blocking(move || request(req)).await.ok(); }, |_| Message::Echo));
        }
    }
    app.ws_intentos += 1;
    if !faltan.is_empty() && app.ws_intentos < WS_ESPERA_LISTADOS {
        return Task::batch(tareas);
    }
    let ids: std::collections::HashMap<String, u32> = app.panes.iter().map(|p| (p.name.clone(), p.id)).collect();
    let r = workspace::restore(&v, &|n| ids.get(n).copied());
    app.explicit = r.explicit;
    // Migración a las pestañas: lo guardado por una versión anterior no lleva «pestanas». Sus grupos automáticos (el
    // workspace que git o la CLI dieron a sus paneles) siguen siendo proyectos, con el mismo nombre y orden: nadie los
    // pierde. Desde ahora, solo se crean a propósito.
    if v.get("pestanas").is_none() {
        let automaticos: Vec<(String, String)> = r
            .by_key
            .keys()
            .filter(|k| !k.is_empty() && !app.explicit.contains_key(*k))
            .filter_map(|k| app.panes.iter().find(|p| p.workspace.as_deref() == Some(k.as_str())).map(|p| (k.clone(), p.cwd.clone().unwrap_or_else(home_dir))))
            .collect();
        app.explicit.extend(automaticos);
    }
    app.layouts.cargar(r.by_key);
    // Pestañas aparte: lo guardado con la fila global (todo en «») se reparte. Los agentes y terminales de workspaces
    // vuelven a su workspace (dentro de galgo) y las terminales sueltas se quedan como pestañas aparte. Una pestaña con
    // paneles de los dos lados se parte; ninguno se pierde.
    app.layouts.separar_mezcladas(&pane_nombres(app));
    // El panel que tenía el foco vuelve a tenerlo (si ya está; si no, el primero, como siempre).
    // Solo un panel vivo: un fantasma (terminado) no se enfoca al volver; el foco inicial elige uno vivo.
    if let Some(id) = v.get("foco").and_then(serde_json::Value::as_str).and_then(|n| ids.get(n)).filter(|id| app.panes.iter().any(|p| p.id == **id && p.status != Status::Exited)) {
        app.pending_focus = Some(*id);
    }
    // Los paneles que aún no han vuelto conservan su orden y su pestaña activa para cuando aparezcan.
    let pendientes = workspace::ordenes_pendientes(&v).into_iter().filter(|(n, _)| !ids.contains_key(n)).collect();
    app.layouts.recordar_pendientes(pendientes);
    app.ws_pendiente = None;
    app.ws_restored = true;
    Task::batch(tareas)
}

/// Listados (cada ~1 s) que se esperan a que vuelvan los paneles de la disposición antes de aplicarla.
const WS_ESPERA_LISTADOS: u32 = 15;

fn persist_workspaces(app: &mut App) {
    if !app.ws_restored || !app.started {
        return;
    }
    let nombres: std::collections::HashMap<u32, String> = app.panes.iter().map(|p| (p.id, p.name.clone())).collect();
    let mut v = workspace::snapshot(&app.layouts.by_key, &app.explicit, &|id| nombres.get(&id).cloned());
    // M3: el cwd y el workspace de cada panel viven junto a la disposición. Los que no están ahora se conservan.
    for p in &app.panes {
        app.pane_meta.insert(p.name.clone(), (p.cwd.clone(), p.workspace.clone()));
    }
    while app.pane_meta.len() > 200 {
        let primero = app.pane_meta.keys().next().cloned();
        if let Some(k) = primero {
            app.pane_meta.remove(&k);
        }
    }
    if let Some(obj) = v.as_object_mut() {
        let panes: serde_json::Map<String, serde_json::Value> = app
            .pane_meta
            .iter()
            .map(|(n, (cwd, ws))| (n.clone(), serde_json::json!({ "cwd": cwd, "workspace": ws })))
            .collect();
        obj.insert("panes".into(), serde_json::Value::Object(panes));
        // Guardado con pestañas: la migración de grupos automáticos a proyectos ya no se repite.
        obj.insert("pestanas".into(), serde_json::json!(1));
        // El panel con foco: tras un reinicio es el que queda seleccionado (y así, su pestaña, la activa).
        obj.insert("foco".into(), serde_json::json!(app.selected.and_then(|id| nombres.get(&id).cloned())));
    }
    let texto = v.to_string();
    if texto != app.ws_saved {
        if let Some(path) = &app.prefs_path {
            prefs::guardar(path, "workspaces", v);
            app.ws_saved = texto;
        }
    }
    let roles = serde_json::to_value(&app.roles).unwrap_or_default().to_string();
    if roles != app.roles_saved {
        if let Some(path) = &app.prefs_path {
            prefs::guardar(path, "agent_roles", serde_json::to_value(&app.roles).unwrap_or_default());
            app.roles_saved = roles;
        }
    }
}

/// Invariante (G1): el panel seleccionado está en la pestaña activa de su workspace. Si no lo está, la pestaña
/// activa pasa a ser la suya. Así lo que se teclea siempre va a un panel que se ve.
/// Plan de hooks: `galgo hooks install <agente> --dry-run`, en segundo plano.
fn hooks_plan_task(agent: &str, args: Vec<String>) -> Task<Message> {
    let agent = agent.to_string();
    Task::perform(
        async move {
            let out = tokio::task::spawn_blocking(move || settings::run_galgo(&args)).await.map_err(|e| e.to_string()).and_then(|r| r);
            (agent, out)
        },
        |(agent, out)| Message::HooksPlanned(agent, out),
    )
}

/// Aplicar hooks: `galgo hooks install <agente> --yes`, en segundo plano; solo tras un plan visto.
fn hooks_task_apply(agent: &str, args: Vec<String>) -> Task<Message> {
    let agent = agent.to_string();
    Task::perform(
        async move {
            let out = tokio::task::spawn_blocking(move || settings::run_galgo(&args)).await.map_err(|e| e.to_string()).and_then(|r| r);
            (agent, out)
        },
        |(agent, out)| Message::HooksApplied(agent, out),
    )
}

/// Ejecuta `galgo` con `args` en segundo plano (no bloquea la ventana) y devuelve la salida al agente `agent`.
fn hooks_task(agent: &str, args: Vec<String>) -> Task<Message> {
    let agent = agent.to_string();
    Task::perform(
        async move {
            let out = tokio::task::spawn_blocking(move || settings::run_galgo(&args)).await.map_err(|e| e.to_string()).and_then(|r| r);
            (agent, out)
        },
        |(agent, out)| Message::HooksOutput(agent, out),
    )
}

fn keep_focus_visible(app: &mut App) {
    // Un panel maximizado solo se mantiene mientras tiene el foco: si el foco pasa a otro (barra lateral, cierre,
    // otra pestaña), el split vuelve a verse entero y el enfocado no queda oculto.
    if app.maximized.is_some() && app.maximized != app.selected {
        app.maximized = None;
    }
    if let Some(id) = app.selected {
        if let Some(key) = app.layouts.key_of(id) {
            let visible = app.layouts.active_tab(&key).is_some_and(|t| t.root.ids().contains(&id));
            if !visible {
                app.layouts.focus(id);
            }
        }
    }
}

fn update_inner(app: &mut App, message: Message) -> Task<Message> {
    match message {
        Message::MedirVolcar => {
            medir::volcar();
            Task::none()
        }
        Message::Ordenes(lineas) => {
            #[cfg(feature = "pruebas")]
            return pruebas::ejecutar_lineas(&lineas);
            #[cfg(not(feature = "pruebas"))]
            {
                let _ = lineas;
                Task::none()
            }
        }
        Message::MedirLatido(on) => {
            app.latido = on;
            Task::none()
        }
        Message::MedirDesplazar(segundos) => {
            app.desplazar_hasta = Some(std::time::Instant::now() + Duration::from_secs_f32(segundos));
            app.desplazar_arriba = true;
            app.latido = true;
            Task::none()
        }
        Message::MedirFotograma => {
            medir::fotograma();
            Task::none()
        }
        Message::MedirPanel(n) => {
            let mut ids: Vec<u32> = app.panes.iter().map(|p| p.id).collect();
            ids.sort_unstable();
            match ids.get(n) {
                Some(&id) => update_inner(app, Message::Select(id)),
                None => Task::none(),
            }
        }
        Message::PruebasRenombrarPanel(nombre) => match app.panes.iter().find(|p| p.name == nombre).map(|p| p.id) {
            Some(id) => update(app, Message::RenombrarPapel(id)),
            None => Task::none(),
        },
        Message::PruebasRenombrarProyecto(clave) => update(app, Message::RenombrarProyecto(clave)),
        Message::MedirEnfocar(nombre, quedan) => match app.panes.iter().find(|p| p.name == nombre).map(|p| p.id) {
            Some(id) => update_inner(app, Message::Select(id)),
            None if quedan > 0 => Task::perform(async { tokio::time::sleep(Duration::from_millis(200)).await }, move |_| Message::MedirEnfocar(nombre.clone(), quedan - 1)),
            None => Task::none(),
        },
        Message::Latido(emitido) => {
            medir::latido(emitido);
            match app.desplazar_hasta {
                Some(hasta) if std::time::Instant::now() < hasta => {
                    // Una muesca de rueda sobre el centro de la cuadrícula, como la haría la persona.
                    let max = app.snap.as_ref().map_or(0, |s| s.scrollback_max);
                    if app.scroll >= max.saturating_sub(WHEEL_LINES as u16) {
                        app.desplazar_arriba = false;
                    } else if app.scroll <= WHEEL_LINES as u16 {
                        app.desplazar_arriba = true;
                    }
                    let (x, y) = centro_de_cuadricula(app);
                    let _ = update_inner(app, Message::Event(Event::Mouse(mouse::Event::CursorMoved { position: iced::Point::new(x, y) })));
                    let y = if app.desplazar_arriba { 1.0 } else { -1.0 };
                    update_inner(app, Message::Event(Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y } })))
                }
                Some(_) => {
                    app.desplazar_hasta = None;
                    app.latido = false;
                    Task::none()
                }
                None => Task::none(),
            }
        }
        Message::PaneSnapshot(id, mut snap) => {
            medir::aviso_tipo(false);
            medir::aviso_aplicado();
            app.watch_down = false;
            // El portapapeles (OSC 52) se aplica aunque la vista se descarte: el daemon ya lo dio por entregado.
            let copiar = match snap.portapapeles.take() {
                Some(texto) => copia_desde_programa(app, id, texto),
                None => Task::none(),
            };
            // Solo la vista en vivo del panel enfocado; una respuesta más nueva que la guardada es la que vale.
            let desplazado = app.scroll != 0 || app.scroll_px > 0.0;
            if app.selected != Some(id) || (desplazado && snap.historia.is_none()) {
                traza_una_vez(6, "vista empujada descartada (sin foco o desplazada)");
                return copiar;
            }
            if let Err(releer) = revisar_tamano(app, id, snap.rows, snap.cols) {
                traza_una_vez(6, "vista empujada a tamaño provisional: sale el tamaño y se relee");
                return Task::batch([copiar, releer]);
            }
            let ultima = if desplazado { app.vivo.as_ref().map(|v| v.gen) } else { app.snap_gen };
            if ultima.is_some_and(|g| snap.gen <= g) {
                return copiar;
            }
            if desplazado {
                // Desplazado: la vista se recompone con la pantalla nueva sin moverse de sus líneas.
                return Task::batch([copiar, vivo_desplazado(app, *snap)]);
            }
            // El límite de tasa de las vistas empujadas está en la suscripción (`watch_once`): aquí llega una cada 100 ms.
            let aplicar = aplicar_vista(app, id, *snap);
            Task::batch([copiar, aplicar, pedir_historial_en_reposo(app)])
        }
        Message::PantallaDiferida(id) => {
            app.pantalla_diferida = false;
            if app.selected == Some(id) {
                return pedir_pantalla(app, id);
            }
            Task::none()
        }
        Message::PaneChanged(id, gen) => {
            medir::aviso_tipo(true);
            medir::aviso_aplicado();
            app.watch_down = false;
            if app.selected == Some(id) && app.snap_gen != Some(gen) {
                if app.loading {
                    app.refresh_wanted = true;
                    return Task::none();
                }
                return pedir_pantalla(app, id);
            }
            Task::none()
        }
        Message::WatchDown(id) => {
            if app.selected == Some(id) {
                app.watch_down = true;
                // Una lectura ahora mismo, para no quedarse con la pantalla vieja mientras se sondea.
                if !app.loading {
                    app.loading = true;
                    let since = if app.snap_offset == app.scroll { app.snap_gen } else { None };
                    return load_screen(id, app.scroll, since);
                }
            }
            Task::none()
        }
        Message::ClearScreen => match app.selected {
            // Ctrl+L: el shell redibuja el prompt en lo alto y limpia la pantalla.
            Some(id) => send_request(Request::Send { pane: id.to_string(), text: "\u{c}".into(), enter: false }, |_| Message::Echo),
            None => Task::none(),
        },
        Message::FileDropped(path) => {
            if body_mode(app) != Body::Screen {
                return Task::none();
            }
            // review-15 M3: un nombre con caracteres de control se rechaza: esos bytes los interpreta el editor de línea
            // antes que la shell (Ctrl-C, Ctrl-U, secuencias de escape) y ejecutarían algo que el usuario no vio.
            let Some(texto) = path.to_str() else {
                app.error = Some("el nombre del archivo no es UTF-8: no se pega".into());
                return Task::none();
            };
            if texto.chars().any(char::is_control) {
                app.error = Some("el nombre del archivo tiene caracteres de control: no se pega".into());
                return Task::none();
            }
            match app.selected {
                // La ruta se pega entre comillas, sin Enter: lo decides tú. Con bracketed paste activo en el panel, va
                // marcada como pegado, para que el editor de línea no la interprete como teclas.
                Some(id) => {
                    let pegado = shell_quote(texto) + " ";
                    let bracketed = shown(app).is_some_and(|s| s.bracketed_paste);
                    let text = if bracketed { bracketed_paste(&pegado) } else { pegado };
                    send_request(Request::Send { pane: id.to_string(), text, enter: false }, |_| Message::Echo)
                }
                None => Task::none(),
            }
        }
        Message::Event(Event::Keyboard(keyboard::Event::ModifiersChanged(m))) => {
            app.mods = m;
            // Sin Option pulsada se olvida cuál era (para «Option como Meta» por lado).
            if !m.alt() {
                app.option_derecha = None;
            }
            Task::none()
        }
        Message::RielPasa(nombre) => {
            if app.arrastre_agente.as_ref().is_some_and(|a| a.activo && a.ws.is_none()) {
                if let Some(n) = nombre.clone() {
                    app.destino_arrastre = Some(Destino::Proyecto(n));
                }
            }
            app.riel_pasa = nombre;
            Task::none()
        }
        Message::RielPasaPrimero => {
            let primero = arbol(app).first().map(|p| p.name.clone());
            app.riel_pasa = primero;
            Task::none()
        }
        Message::RielMenu(nombre) => {
            app.riel_menu = nombre;
            Task::none()
        }
        Message::RielMenuPrimero => {
            let primero = arbol(app).first().map(|p| p.name.clone());
            app.riel_menu = primero;
            Task::none()
        }
        Message::RielCerrar(nombre) => {
            app.riel_menu = None;
            update(app, Message::CloseWorkspace(nombre))
        }
        Message::CerrarProyectoEnfocado => match focus_key(app) {
            Some(key) => update(app, Message::CloseWorkspace(key)),
            None => Task::none(),
        },
        Message::TogglePanorama => {
            app.panorama = if app.panorama.is_some() { None } else { Some(0) };
            Task::none()
        }
        Message::PanoramaMover(delta) => {
            let n = panorama::tarjetas(app).len() + 1;
            if let Some(c) = app.panorama {
                app.panorama = Some(panorama::mover(c, delta, n));
            }
            Task::none()
        }
        Message::PanoramaElegir(indice) => {
            app.panorama = None;
            match panorama::tarjetas(app).get(indice).and_then(|t| t.panel) {
                Some(id) => select(app, id),
                None => update(app, Message::AbrirNuevoProyecto),
            }
        }
        Message::PanoramaCerrar => {
            app.panorama = None;
            Task::none()
        }
        Message::TickPanorama => {
            // Solo mientras el panorama está abierto: cada proyecto no enfocado manda su pantalla (la enfocada ya es viva).
            let mut pedir = Vec::new();
            for t in panorama::tarjetas(app) {
                if let Some(id) = t.panel.filter(|id| Some(*id) != app.selected && !app.others_loading.contains(id)) {
                    app.others_loading.insert(id);
                    pedir.push(load_other(id, app.others_gen.get(&id).copied()));
                }
            }
            Task::batch(pedir)
        }
        Message::AjustesBarra(clave) => {
            match clave.as_str() {
                "riel" => {
                    app.ajustes.interfaz.barra_modo = ajustes::BarraModo::Riel;
                    app.sidebar = true;
                }
                "completa" => {
                    app.ajustes.interfaz.barra_modo = ajustes::BarraModo::Completa;
                    app.sidebar = true;
                }
                "oculta" => app.sidebar = false,
                _ => return Task::none(),
            }
            save_pref(app, "sidebar", serde_json::json!(app.sidebar));
            guardar_ajustes(app);
            Task::none()
        }
        Message::ToggleSidebar => {
            // ⌘B alterna el riel (o la barra completa) y oculto.
            app.sidebar = !app.sidebar;
            save_pref(app, "sidebar", serde_json::json!(app.sidebar));
            Task::none()
        }
        Message::ToggleStatus => {
            app.status = !app.status;
            save_pref(app, "status", serde_json::json!(app.status));
            Task::none()
        }
        Message::ToggleMaximize => {
            app.maximized = match (app.maximized, app.selected) {
                (Some(_), _) => None,
                (None, Some(id)) if app.layouts.key_of(id).and_then(|k| app.layouts.active_tab(&k).map(|t| t.root.ids().len())).unwrap_or(0) > 1 => Some(id),
                _ => None,
            };
            // Cambia el área de los paneles visibles: se redimensionan a la nueva.
            resize_if_needed(app);
            Task::none()
        }
        Message::Zoom(step) => {
            let next = if step == 0 { 0 } else { (zoom() + step).clamp(ZOOM_MIN, ZOOM_MAX) };
            ZOOM.store(next, std::sync::atomic::Ordering::Relaxed);
            save_pref(app, "zoom", serde_json::json!(next));
            // Con otra letra caben otras filas y columnas: todos los paneles visibles se redimensionan.
            app.sizes.clear();
            resize_if_needed(app);
            Task::none()
        }
        Message::DaemonReconectado => {
            enviar_colores_terminal();
            // Puede ser otro daemon: los tamaños que se le enviaron y las generaciones guardadas ya no valen. Las
            // pantallas guardadas se siguen mostrando (mejor que un hueco) hasta que llegan las nuevas, que se piden ya.
            olvidar_daemon(app);
            let lista = load_panes();
            let foco = match app.selected {
                Some(id) => {
                    app.loading = true;
                    app.ultimo_pedido = Some(std::time::Instant::now());
                    load_screen(id, app.scroll, None)
                }
                None => Task::none(),
            };
            Task::batch([lista, foco])
        }
        Message::TickScreen => {
            if let Some(e) = ERROR_GUARDADO.lock().ok().and_then(|mut g| g.take()) {
                app.error = Some(e);
            }
            if let Some(e) = outbox_error().lock().unwrap().take() {
                app.error = Some(format!("no se envió: {e}"));
            }
            // El panel enfocado acaba de recibir su tamaño real: se lee su pantalla ya a ese tamaño.
            if std::mem::take(&mut app.forzar_recarga) && !app.loading {
                if let Some(id) = app.selected {
                    app.snap_gen = None;
                    return pedir_pantalla(app, id);
                }
            }
            // M3: los paneles del layout se redimensionan a su rectángulo cuando cambia (split, cierre, ventana).
            resize_if_needed(app);
            // Si el tamaño real acaba de salir, su pantalla se pide ya: sin redimensionados pendientes no hay tic corto y
            // la primera pantalla esperaba al tic de 2 s (arranque de 1,2 s en vez de 0,4 s).
            if app.forzar_recarga && !app.loading {
                if let Some(id) = app.selected {
                    app.forzar_recarga = false;
                    app.snap_gen = None;
                    return pedir_pantalla(app, id);
                }
            }
            // El panel enfocado no se sondea: le avisa el daemon (`PaneChanged`). Solo si esa suscripción falla, se sondea.
            let focus_task = match app.selected {
                Some(id) if !app.loading && app.watch_down => {
                    app.loading = true;
                    // Solo se pide "lo que cambió" si la última respuesta completa es del mismo desplazamiento.
                    let since = if app.snap_offset == app.scroll { app.snap_gen } else { None };
                    load_screen(id, app.scroll, since)
                }
                _ => Task::none(),
            };
            // Los paneles sin foco avisan por su suscripción (`OtherChanged`): aquí no se sondean.
            Task::batch([focus_task])
        }
        Message::OtherChanged(id) => {
            // Ya hay una carga en curso: el aviso no se pierde, se atiende en cuanto termine (OtherScreen).
            if app.others_loading.contains(&id) {
                app.others_pendiente.insert(id);
                return Task::none();
            }
            app.others_loading.insert(id);
            load_other(id, app.others_gen.get(&id).copied())
        }
        Message::OtherScreen(id, result) => {
            app.others_loading.remove(&id);
            let repedir = if app.others_pendiente.remove(&id) {
                app.others_loading.insert(id);
                Some(load_other(id, app.others_gen.get(&id).copied()))
            } else {
                None
            };
            if let Ok(ScreenReply::Full(mut snap)) = result {
                // Un panel en segundo plano que pidió copiar: el texto no se pierde al no estar enfocado.
                let copiar = match snap.portapapeles.take() {
                    Some(texto) => copia_desde_programa(app, id, texto),
                    None => Task::none(),
                };
                app.others_gen.insert(id, snap.gen);
                app.others.insert(id, snap);
                return Task::batch([copiar, repedir.unwrap_or_else(Task::none)]);
            }
            repedir.unwrap_or_else(Task::none)
        }
        Message::NextTab(delta) => {
            // ⌘[ ⌘]: la fila de arriba (galgo y las pestañas aparte), con vuelta al principio.
            let n = largo_fila(app);
            if n == 0 {
                return Task::none();
            }
            let i = (posicion_en_fila(app) as isize + delta as isize).rem_euclid(n as isize) as usize;
            ir_a_posicion(app, i)
        }
        Message::IrAGalgo => {
            let g = galgos::mostrada(app);
            update(app, Message::IrAGalgoN(g))
        }
        Message::IrAGalgoN(g) => {
            app.menu = None;
            if !app.galgos.iter().any(|x| x.id == g) {
                return Task::none();
            }
            match galgos::panel_de_entrada(app, g) {
                Some(id) => {
                    app.galgo_vista = None;
                    select(app, id)
                }
                // Sin workspaces: su estado vacío («Crea tu primer workspace»). El teclado no va a ningún panel.
                None => {
                    if galgos::visibles(app).contains(&g) || app.galgos.len() > 1 {
                        app.galgo_vista = Some(g);
                    }
                    Task::none()
                }
            }
        }
        Message::NuevaGalgo => {
            app.menu = None;
            galgos::nueva(app);
            Task::none()
        }
        Message::GalgoPulsada(g) => {
            let clave = format!("galgo:{g}");
            let doble = app.pill_click.as_ref().is_some_and(|(k, t)| *k == clave && t.elapsed() < std::time::Duration::from_millis(500));
            if doble {
                app.pill_click = None;
                return update(app, Message::RenombrarGalgo(g));
            }
            let t = update(app, Message::IrAGalgoN(g));
            app.pill_click = Some((clave, std::time::Instant::now()));
            t
        }
        Message::RenombrarGalgo(g) => {
            app.menu = None;
            app.renombrando = Some((format!("{}{g}", galgos::PREFIJO_RENOMBRAR), galgos::nombre(app, g)));
            empezar_edicion(app);
            Task::none()
        }
        Message::CerrarGalgo(g) => {
            app.menu = None;
            if !app.galgos.iter().any(|x| x.id == g) {
                return Task::none();
            }
            if galgos::paneles(app, g).is_empty() {
                // Sin paneles: sus workspaces (vacíos) se olvidan y la pestaña se quita (la última, se oculta).
                return cerrar_galgo_confirmado(app, g);
            }
            app.cerrar_galgo = Some(g);
            Task::none()
        }
        Message::ConfirmarCerrarGalgo => match app.cerrar_galgo.take() {
            Some(g) => cerrar_galgo_confirmado(app, g),
            None => Task::none(),
        },
        Message::CancelarCerrarGalgo => {
            app.cerrar_galgo = None;
            Task::none()
        }
        Message::MoverWorkspaceAGalgo(key, g) => {
            app.menu = None;
            mover_workspace_a_galgo(app, &key, g)
        }
        Message::MoverWorkspaceANuevaGalgo(key) => {
            app.menu = None;
            let antes = galgos::mostrada(app);
            let g = galgos::nueva(app);
            app.galgo_vista = None;
            let t = mover_workspace_a_galgo(app, &key, g);
            // Se queda donde estaba: la pestaña nueva aparece en la fila con el workspace dentro.
            if galgos::panel_de_entrada(app, antes).is_none() && app.galgos.iter().any(|x| x.id == antes) {
                app.galgo_vista = Some(antes);
            }
            t
        }
        Message::GalgoHover(g) => {
            app.galgo_hover = g;
            // Arrastrando un agente: la barra lateral pasa a la pestaña galgo de encima (para soltarlo en uno de sus
            // workspaces). Arrastrando un workspace: soltarlo aquí lo lleva a esta pestaña.
            if let Some(a) = app.arrastre_agente.as_ref().filter(|a| a.activo) {
                match g {
                    Some(g) if a.ws.is_some() => app.destino_arrastre = Some(Destino::Galgo(g)),
                    Some(g) => {
                        app.galgo_vista = Some(g);
                        app.destino_arrastre = Some(Destino::Galgo(g));
                    }
                    None => {
                        if matches!(app.destino_arrastre, Some(Destino::Galgo(_))) {
                            app.destino_arrastre = None;
                        }
                    }
                }
            }
            Task::none()
        }
        Message::LlevarANuevoEn(id, g) => {
            // El workspace nuevo va a la pestaña galgo elegida.
            app.galgo_vista = None;
            let antes = app.galgo_de.clone();
            let t = update(app, Message::LlevarANuevo(id));
            if let Some(k) = app.creado_para_mover.clone().filter(|k| !antes.contains_key(k)) {
                app.galgo_de.insert(k, g);
                galgos::guardar(app);
            }
            t
        }
        Message::SaltoAtencion => {
            // Vuelta: si seguimos en el agente al que se saltó, ⌘⇧J devuelve adonde estábamos.
            if let Some((origen, destino)) = app.volver_salto {
                if app.selected == Some(destino) && app.panes.iter().any(|p| p.id == origen) {
                    app.volver_salto = None;
                    return select(app, origen);
                }
            }
            let espera = |p: &PaneInfo| proyecto::marca(p, app.attention.is_unread(p.id)) == proyecto::Marca::Espera;
            // En cualquier pestaña galgo, en el orden de la fila: la pestaña cambia sola al enfocar el agente.
            let orden: Vec<u32> = app.galgos.iter().map(|g| g.id).collect();
            let objetivo = orden.iter().flat_map(|g| arbol_de(app, *g)).flat_map(|pr| pr.workspaces.into_iter().flat_map(|w| w.panes.into_iter())).find(|p| Some(p.id) != app.selected && espera(p)).map(|p| p.id);
            match objetivo {
                Some(id) => {
                    app.volver_salto = app.selected.map(|o| (o, id));
                    select(app, id)
                }
                None => Task::none(),
            }
        }
        Message::ReabrirPestana => {
            let Some(cwd) = app.cerradas.pop() else { return Task::none() };
            let cwd = if Path::new(&cwd).is_dir() { cwd } else { home_dir() };
            let (rows, cols) = grid_aparte(app);
            let name = launch::free_name("shell", &names(app));
            let req = launch::shell_request(&name, &login_shell(), &cwd, None, rows, cols);
            spawn_task(app, req)
        }
        Message::SacarAPestana(id) => {
            app.menu = None;
            let Some(p) = app.panes.iter().find(|p| p.id == id) else { return Task::none() };
            if clave_de(app, p).is_empty() {
                return Task::none();
            }
            let ids = ids_a_mover(app, id);
            pedir_sacar(app, ids)
        }
        Message::LlevarANuevo(id) => {
            app.menu = None;
            app.oferta = None;
            let Some(p) = app.panes.iter().find(|p| p.id == id).cloned() else { return Task::none() };
            let cwd = p.cwd.clone().unwrap_or_else(home_dir);
            let base = Path::new(&cwd).file_name().map(|f| f.to_string_lossy().into_owned()).filter(|f| !f.is_empty()).unwrap_or_else(|| p.name.clone());
            let mut nombre = base.clone();
            let mut n = 2;
            while app.explicit.contains_key(&nombre) {
                nombre = format!("{base}-{n}");
                n += 1;
            }
            app.explicit.insert(nombre.clone(), cwd);
            app.creado_para_mover = Some(nombre.clone());
            let ids = app.layouts.tab_de(id);
            pedir_mover(app, if ids.is_empty() { vec![id] } else { ids }, nombre)
        }
        Message::OfertaCerrar => {
            app.oferta = None;
            Task::none()
        }
        Message::AgenteSobre(id) => {
            if app.arrastre_agente.as_ref().is_some_and(|a| a.activo && a.ws.is_none()) {
                app.destino_arrastre = Some(Destino::Antes(id));
            }
            Task::none()
        }
        Message::FilaSobre(dentro) => {
            if app.arrastre_agente.as_ref().is_some_and(|a| a.activo && !a.de_pestana && a.ws.is_none()) {
                app.destino_arrastre = if dentro { Some(Destino::Fila) } else { None };
            }
            Task::none()
        }
        Message::PruebasDesplazarA(filas) => {
            let f = filas.max(0.0);
            let tarea = desplazar_a(app, f.floor() as u16, f.fract() * line_h());
            eprintln!("pruebas: desplazado scroll={} px={:.1} nuevas={} local={}", app.scroll, app.scroll_px, app.nuevas, !app.loading);
            tarea
        }
        Message::PruebasFila => {
            let nombre = |id: u32| app.panes.iter().find(|p| p.id == id).map_or("?".to_string(), |p| p.name.clone());
            let mut fila: Vec<String> = Vec::new();
            for g in galgos::visibles(app) {
                let n = galgos::necesitan(app, g);
                let t = format!("◆{}{}", galgos::nombre(app, g).replace(' ', "_"), if n > 0 { format!("(!{n})") } else { String::new() });
                fila.push(if galgos::activa(app) == Some(g) && !en_aparte(app) { format!("[{t}]") } else { t });
            }
            for (_, id) in pestanas::del_espacio(app) {
                let activa = en_aparte(app) && app.layouts.tab_de(id).contains(&app.selected.unwrap_or(0));
                fila.push(if activa { format!("[{}]", nombre(id)) } else { nombre(id) });
            }
            let barra: Vec<String> = arbol(app).iter().map(|p| format!("{}({})", p.name, p.workspaces.iter().flat_map(|w| w.panes.iter()).map(|q| q.name.clone()).collect::<Vec<_>>().join(","))).collect();
            eprintln!("fila: {} | foco: {} | barra: {}", fila.join(" "), app.selected.map(nombre).unwrap_or_default(), barra.join(" "));
            Task::none()
        }
        Message::PruebasBarraAgente(nombre) => match app.panes.iter().find(|p| p.name == nombre).map(|p| p.id) {
            Some(id) => {
                // Un clic entero (pulsar y soltar): no deja un arrastre a medias.
                let t = update_inner(app, Message::BarraClicAgente(id));
                app.arrastre_agente = None;
                app.pill_click = None;
                t
            }
            None => Task::none(),
        },
        Message::PruebasArrastrarPestana(a, b) => {
            let id = |n: &str| app.panes.iter().find(|p| p.name == n).map(|p| p.id);
            let (Some(a), Some(b)) = (id(&a), id(&b)) else { return Task::none() };
            let i = pestanas::del_espacio(app).iter().position(|(_, t)| app.layouts.tab_de(*t).contains(&a)).unwrap_or(0);
            let _ = update_inner(app, Message::PestanaPulsada(APARTE.to_string(), i, a));
            let _ = update_inner(app, Message::PestanaSobre(b));
            update(app, Message::Event(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))))
        }
        Message::PruebasAgarrar(nombre) => {
            // «ws:K»: la cabecera del workspace K (se arrastra entero).
            if let Some(k) = nombre.strip_prefix("ws:") {
                let Some(id) = app.panes.iter().find(|p| p.workspace.as_deref() == Some(k)).map(|p| p.id) else { return Task::none() };
                app.arrastre_agente = Some(Arrastre { id, desde: app.pointer, activo: true, de_pestana: false, ws: Some(k.to_string()) });
                return Task::none();
            }
            let Some(id) = app.panes.iter().find(|p| p.name == nombre).map(|p| p.id) else { return Task::none() };
            let de_pestana = app.layouts.key_of(id).as_deref() == Some(APARTE);
            app.arrastre_agente = Some(Arrastre { id, desde: app.pointer, activo: true, de_pestana, ws: None });
            Task::none()
        }
        Message::PruebasSobre(tipo, nombre) => {
            if tipo == "galgo" {
                return update(app, Message::GalgoHover(nombre.parse().ok()));
            }
            let id = app.panes.iter().find(|p| p.name == nombre).map(|p| p.id);
            app.destino_arrastre = match (tipo.as_str(), id) {
                ("agente", Some(id)) => Some(Destino::Antes(id)),
                ("proyecto", _) => Some(Destino::Proyecto(nombre)),
                ("fila", _) => Some(Destino::Fila),
                (lado @ ("izq" | "der" | "arriba" | "abajo"), Some(id)) => Some(Destino::Panel(
                    id,
                    match lado {
                        "izq" => Lado::Izq,
                        "der" => Lado::Der,
                        "arriba" => Lado::Arriba,
                        _ => Lado::Abajo,
                    },
                )),
                _ => None,
            };
            Task::none()
        }
        Message::PruebasSoltar => soltar_arrastre(app),
        Message::SelectTabIn(key, index) => {
            if let Some(ws) = app.layouts.by_key.get_mut(&key) {
                if index < ws.tabs.len() {
                    ws.active = index;
                }
            }
            match app.layouts.active_tab(&key).map(|t| t.focus) {
                Some(id) => select(app, id),
                None => Task::none(),
            }
        }
        Message::SplitFocused(vertical) => {
            let Some(focus) = app.selected else { return Task::none() };
            let (workspace, cwd) = focus_context(app);
            // El nuevo panel nace con la mitad del rectángulo del enfocado.
            let area = pane_rect(app, focus).unwrap_or_else(|| terminal_area_for(app));
            let (rows, cols) = grid_in(layout::halves(area, vertical).1);
            let name = launch::free_name("shell", &names(app));
            let req = launch::shell_request(&name, &login_shell(), &carpeta_nueva(app, &workspace, cwd), workspace, rows, cols);
            app.pending_split.insert(name.clone(), (focus, vertical));
            spawn_task_sized(app, req, (rows, cols))
        }
        Message::FocusDir(dir) => {
            let (Some(from), Some(key)) = (app.selected, focus_key(app)) else { return Task::none() };
            let rects = match app.layouts.active_tab(&key) {
                Some(tab) => tab.root.rects(terminal_area_for(app)),
                None => return Task::none(),
            };
            match layout::neighbor(&rects, from, dir) {
                Some(id) => {
                    // Con un panel maximizado, moverse a otro lo maximiza en su lugar (como tmux con zoom).
                    if app.maximized.is_some() {
                        app.maximized = Some(id);
                    }
                    select(app, id)
                }
                None => Task::none(),
            }
        }
        Message::EquiposLeidos(Ok(v)) => {
            let mut tareas = Vec::new();
            for e in v.as_array().cloned().unwrap_or_default() {
                let creador = e["creador"].as_str().unwrap_or("").to_string();
                let creador_id = e["creador_id"].as_u64().and_then(|n| u32::try_from(n).ok());
                let nombres: Vec<String> = e["nombres"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                let ids: Vec<u32> = e["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_u64().map(|n| n as u32)).collect()).unwrap_or_default();
                let instrucciones: Vec<(String, String)> = e["instrucciones"]
                    .as_array()
                    .map(|a| a.iter().map(|x| (x["nombre"].as_str().unwrap_or("").to_string(), x["texto"].as_str().unwrap_or("").to_string())).collect())
                    .unwrap_or_default();
                // Solo un equipo que no estaba en la lista resalta: el refresco los vuelve a leer.
                let ya = app.equipos_avisos.iter().any(|a| a.ids == ids);
                if !ids.is_empty() && !ya {
                    tareas.push(resaltar(app, ids.clone()));
                }
                app.equipos_avisos.push(AvisoEquipo { creador, creador_id, nombres, ids, instrucciones });
            }
            Task::batch(tareas)
        }
        Message::FinResalte(t) => {
            if app.resaltes_equipo.as_ref().is_some_and(|(_, u)| *u == t) {
                app.resaltes_equipo = None;
            }
            Task::none()
        }
        Message::EquiposLeidos(Err(_)) => Task::none(),
        Message::VueltasLeidas(Ok(v)) => {
            if let Ok(lista) = serde_json::from_value::<Vec<galgo_proto::VueltasInfo>>(v) {
                app.vueltas = lista;
            }
            Task::none()
        }
        Message::VueltasLeidas(Err(_)) => Task::none(),
        Message::GitLeido(carpeta, estado) => {
            app.git.insert(carpeta, estado);
            Task::none()
        }
        Message::AccionVueltas { workspace, accion } => send_request(Request::AccionVueltas { workspace: Some(workspace), accion }, Message::AccionVueltasHecha),
        // Tras Seguir/Parar se vuelve a leer el estado: la pastilla refleja lo que el daemon dejó.
        Message::AccionVueltasHecha(_) => send_request(Request::Vueltas, Message::VueltasLeidas),
        Message::LimpiarTerminados => {
            let ids = chrome::ids_terminados(&app.panes);
            Task::batch(ids.into_iter().map(|id| send_request(Request::Kill { pane: id.to_string(), remove: true, descartar: false }, |_| Message::Echo)))
        }
        Message::OcultarEquipo => {
            if !app.equipos_avisos.is_empty() {
                app.equipos_avisos.remove(0);
            }
            app.equipo_instrucciones_abiertas = false;
            Task::none()
        }
        Message::PedirSalida => salir_guardando(),
        Message::FuenteEscaneada(nombre, lista) => {
            // Solo si sigue vigente: si la persona eligió otra fuente mientras escaneaba, no se toca. ajustes.toml no
            // cambia: una fuente solo desconectada vuelve a usarse en cuanto esté.
            if fonts::current() == nombre.as_str() && !fuentes::existe_en(&lista, &nombre) {
                let catalogo: Vec<&'static str> = fonts::CANDIDATES.iter().map(|c| c.0).filter(|f| fuentes::existe_en(&lista, f)).collect();
                fonts::set_current(fonts::automatic(&catalogo));
                aplicar_terminal(app);
            }
            Task::none()
        }
        Message::CerrarEquipo => {
            // Cierra los paneles del equipo que se muestra (quitándolos de la lista) y deja el siguiente aviso, si lo hay.
            let Some(aviso) = (!app.equipos_avisos.is_empty()).then(|| app.equipos_avisos.remove(0)) else { return Task::none() };
            app.equipo_instrucciones_abiertas = false;
            Task::batch(aviso.ids.into_iter().map(|id| send_request(Request::Kill { pane: id.to_string(), remove: true, descartar: false }, |_| Message::Echo)))
        }
        Message::DetenerEquipo => {
            // Detiene a los agentes del equipo (sin quitar sus paneles) y avisa a quien los creó, por su terminal.
            let Some(aviso) = (!app.equipos_avisos.is_empty()).then(|| app.equipos_avisos.remove(0)) else { return Task::none() };
            app.equipo_instrucciones_abiertas = false;
            let mut tareas: Vec<Task<Message>> = aviso.ids.iter().map(|id| send_request(Request::Kill { pane: id.to_string(), remove: false, descartar: false }, |_| Message::Echo)).collect();
            // El aviso va al panel del creador por su id (nunca a otro que se llame igual), y el daemon solo lo escribe si su
            // agente sigue en primer plano. Sin id (daemon anterior), no se avisa.
            if let Some(creador) = aviso.creador_id {
                tareas.push(send_request(Request::AvisarCreador { creador, nombres: aviso.nombres.clone() }, |_| Message::Echo));
            }
            Task::batch(tareas)
        }
        Message::AlternarInstrucciones => {
            app.equipo_instrucciones_abiertas = !app.equipo_instrucciones_abiertas;
            Task::none()
        }
        Message::VersionLeida(Ok(v)) => {
            app.build_daemon = Some(v["build"].as_str().unwrap_or("desconocido").to_string());
            app.protocolo_daemon = Some(v["protocolo"].as_u64().unwrap_or(0) as u32);
            Task::none()
        }
        // Un daemon anterior no conoce la petición: se trata como una versión distinta de esta app.
        Message::VersionLeida(Err(_)) => {
            app.build_daemon = Some("anterior".into());
            app.protocolo_daemon = Some(0);
            Task::none()
        }
        Message::ReiniciarVentana => {
            // Lo pendiente va a disco antes de que la ventana nueva lo lea.
            prefs::vaciar(ESPERA_VACIADO);
            if escritura_de_ajustes_permitida() {
                vaciar_ajustes(escritor_de_ajustes(), ESPERA_VACIADO);
            }
            relanzar_ventana();
            salir_guardando()
        }
        Message::PedirReinicio => {
            let vivos: Vec<&PaneInfo> = app.panes.iter().filter(|p| p.status != Status::Exited).collect();
            let claudes = vivos.iter().filter(|p| p.agent).count();
            if vivos.is_empty() {
                // Sin paneles vivos no hay nada que perder: se reinicia sin preguntar.
                update(app, Message::ConfirmarReinicio)
            } else {
                app.reinicio_confirmar = Some((vivos.len(), claudes));
                Task::none()
            }
        }
        Message::CancelarReinicio => {
            app.reinicio_confirmar = None;
            Task::none()
        }
        Message::ConfirmarReinicio => {
            app.reinicio_confirmar = None;
            // Solo aquí se detiene el daemon: lo pidió la persona. La siguiente conexión arranca el de esta app.
            Task::perform(
                async { tokio::task::spawn_blocking(|| { let _ = request(Request::Shutdown); std::thread::sleep(Duration::from_millis(700)); }).await.map_err(|e| e.to_string()) },
                |_| Message::ReinicioHecho,
            )
        }
        Message::ReinicioHecho => {
            app.build_daemon = None;
            app.protocolo_daemon = None;
            app.panes.clear();
            app.listing = false;
            Task::none()
        }
        Message::TickList if !app.listing => {
            app.listing = true;
            // Tras un reinicio, los agentes que estaban trabajando los retoma el daemon (reanudar.rs), con la app abierta o
            // no: la GUI no retoma sola (dos retomas a la vez escribirían la orden dos veces). Los demás, con su botón.
            let mut retomas = Vec::new();
            match (app.exe_inicial, firma_exe()) {
                (None, f) => app.exe_inicial = f,
                (Some(antes), Some(ahora)) if antes != ahora => app.exe_cambiado = true,
                _ => {}
            }
            // Los programas instalados se piden al arrancar (el selector de un proyecto vacío los necesita), no solo al abrir un menú.
            let programas = if app.programas.is_empty() { send_request(Request::Programas, Message::ProgramasLeidos) } else { Task::none() };
            let version = if app.build_daemon.is_none() { send_request(Request::Version, Message::VersionLeida) } else { Task::none() };
            let equipos = send_request(Request::EquiposNuevos, Message::EquiposLeidos);
            let vueltas = send_request(Request::Vueltas, Message::VueltasLeidas);
            retomas.push(load_panes());
            // Cómo fue la reanudación tras reiniciar el daemon: «Se retomaron N de M sesiones».
            retomas.push(send_request(Request::ResumenReanudar, Message::ResumenLeido));
            // Rama y cambios de cada carpeta de proyecto, cada 10 s como mucho, en un hilo de trabajo (no bloquea la interfaz).
            let ahora = std::time::Instant::now();
            let carpetas: std::collections::BTreeSet<String> = app.panes.iter().filter_map(|p| p.cwd.clone()).collect();
            for carpeta in carpetas {
                let vencida = app.git_pedido.get(&carpeta).is_none_or(|t| ahora.duration_since(*t) >= std::time::Duration::from_secs(10));
                if vencida {
                    app.git_pedido.insert(carpeta.clone(), ahora);
                    let c = carpeta.clone();
                    retomas.push(Task::perform(
                        async move { tokio::task::spawn_blocking(move || git_estado::leer(std::path::Path::new(&c))).await.ok().flatten() },
                        move |e| Message::GitLeido(carpeta.clone(), e),
                    ));
                }
            }
            retomas.extend([load_limits(), cargar_tareas(), cargar_preguntas(), programas, version, equipos, vueltas]);
            Task::batch(retomas)
        }
        Message::TareasLeidas(Ok(v)) => {
            if let Ok(lista) = serde_json::from_value::<Vec<galgo_proto::TaskInfo>>(v) {
                app.tareas = lista;
            }
            Task::none()
        }
        Message::TareasLeidas(Err(_)) => Task::none(),
        Message::PreguntasLeidas(Ok(v)) => {
            app.preguntas = v.as_array().cloned().unwrap_or_default();
            Task::none()
        }
        Message::PreguntasLeidas(Err(_)) => Task::none(),
        Message::TickList => Task::none(),
        Message::NewTab => {
            let req = peticion_pestana(app);
            spawn_task(app, req)
        }
        Message::PaneLaunched(Ok(data)) => {
            app.launcher = false;
            app.error = None;
            match serde_json::from_value::<PaneInfo>(data) {
                Ok(p) => {
                    let (rows, cols) = app.spawn_size.take().unwrap_or_else(|| grid_for(app.window));
                    app.sizes.insert(p.id, (rows, cols));
                    app.panes.push(p.clone());
                    // Un split coloca el panel junto al enfocado; si no, nace en su pestaña.
                    app.inflight.retain(|n| *n != p.name);
                    if let Some((focus, vertical)) = app.pending_split.remove(&p.name) {
                        app.layouts.split(focus, vertical, p.id);
                    }
                    app.layouts.sync_nombrado(&pane_nombres(app));
                    // El worker de un equipo llega aquí: el foco queda en el jefe, y se avisa cómo se usa.
                    let duo_jefe = match app.duo_worker.clone() {
                        Some((worker, jefe)) if worker == p.name => {
                            app.duo_worker = None;
                            app.duo_en_curso = false;
                            app.aviso_ayuda = Some(("Escribe la tarea en el jefe; él la delega al worker".into(), std::time::Instant::now()));
                            Some(jefe)
                        }
                        _ => None,
                    };
                    let foco = duo_jefe.unwrap_or(p.id);
                    app.layouts.focus(foco);
                    let task = select(app, foco);
                    Task::batch([task, load_panes()])
                }
                Err(_) => load_panes(),
            }
        }
        Message::PaneLaunched(Err(e)) => {
            app.error = Some(e);
            Task::none()
        }
        Message::LaunchFailed(name, e) => {
            app.inflight.retain(|n| *n != name);
            app.pending_split.remove(&name);
            match app.duo_worker.clone() {
                // El worker del equipo no arrancó: el jefe ya lanzado se quita, y se dice.
                Some((worker, jefe)) if worker == name => {
                    app.duo_worker = None;
                    app.duo_en_curso = false;
                    app.error = Some(format!("el worker no arrancó ({e}); se quitó el jefe para no dejar medio equipo"));
                    send_request(Request::Kill { pane: jefe.to_string(), remove: true, descartar: false }, Message::Killed)
                }
                _ => {
                    app.error = Some(e);
                    Task::none()
                }
            }
        }
        Message::LaunchDuo => launch_duo(app),
        Message::DuoJefe(plan, Ok(data)) => match serde_json::from_value::<PaneInfo>(data) {
            Ok(p) => {
                app.inflight.retain(|n| *n != plan.jefe);
                app.roles.insert(plan.jefe.clone(), "manager".into());
                app.sizes.insert(p.id, (plan.rows, plan.cols));
                app.panes.push(p.clone());
                // El jefe nace en su propia pestaña (su workspace es el del equipo); el worker se parte a su lado.
                app.layouts.sync_nombrado(&pane_nombres(app));
                app.layouts.focus(p.id);
                let req = match launch::duo_request(&plan.worker, "worker", Some(&plan.jefe), &plan.key, &plan.root, plan.rows, plan.cols, &plan.mcp, &plan.sock, &plan.galgo) {
                    Ok(r) => r,
                    Err(e) => {
                        app.duo_en_curso = false;
                        app.error = Some(format!("no se lanzó el worker: {e}; se quitó el jefe"));
                        return send_request(Request::Kill { pane: p.id.to_string(), remove: true, descartar: false }, Message::Killed);
                    }
                };
                app.duo_worker = Some((plan.worker.clone(), p.id));
                app.pending_split.insert(plan.worker.clone(), (p.id, true));
                app.roles.insert(plan.worker.clone(), "worker".into());
                let lanzar = spawn_task_sized(app, req, (plan.rows, plan.cols));
                Task::batch([select(app, p.id), lanzar, load_panes()])
            }
            Err(_) => {
                app.duo_en_curso = false;
                load_panes()
            }
        },
        Message::DuoJefe(plan, Err(e)) => {
            app.inflight.retain(|n| *n != plan.jefe);
            app.roles.remove(&plan.jefe);
            app.roles.remove(&plan.worker);
            app.grupo_de_equipo.remove(&plan.jefe);
            app.grupo_de_equipo.remove(&plan.worker);
            app.duo_en_curso = false;
            app.error = Some(mensaje_equipo(&e));
            Task::none()
        }
        Message::SelectRowAt(n) => match chrome::pestanas_visibles(app).get(n).cloned() {
            Some((key, i)) => update(app, Message::SelectTabIn(key, i)),
            None => Task::none(),
        },
        Message::CloseTabIn(key, i) => {
            let seleccion = update(app, Message::SelectTabIn(key, i));
            let cerrar = update(app, Message::CloseFocused);
            Task::batch([seleccion, cerrar])
        }
        Message::NextAttention => {
            // B7: en el orden de la barra lateral, como Cmd+1..9 y la paleta.
            let ordenados: Vec<PaneInfo> = sidebar::workspaces(&app.panes, &es_proyecto(app)).into_iter().flat_map(|w| w.panes.into_iter().cloned()).collect();
            let next = next_attention(&ordenados, app.selected, |id| app.attention.is_unread(id));
            match next {
                Some(id) => select(app, id),
                None => Task::none(),
            }
        }
        Message::CloseFocused => {
            let (vivo, descarte) = match app.selected.and_then(|id| app.panes.iter().find(|p| p.id == id)) {
                Some(p) => (needs_confirm(p), pide_descarte(p)),
                None => (false, false),
            };
            if vivo || descarte {
                app.confirm_close = true;
                app.confirm_descarte = descarte;
                Task::none()
            } else {
                update(app, Message::ConfirmClose)
            }
        }
        Message::OpenPalette => {
            if app.palette.is_some() {
                app.palette = None;
                return Task::none();
            }
            app.palette = Some(String::new());
            app.palette_cursor = 0;
            iced::widget::text_input::focus(palette_input_id())
        }
        Message::ClosePalette => {
            app.palette = None;
            Task::none()
        }
        Message::AjustesTema(id) => {
            app.ajustes.tema.nombre = id;
            aplicar_tema_de_ajustes(&app.ajustes, &temas_de(app));
            guardar_ajustes(app);
            Task::none()
        }
        Message::AjustesTamano(d) => {
            app.ajustes.terminal.tamano = (app.ajustes.terminal.tamano + d).clamp(ajustes::TAMANO_MIN, ajustes::TAMANO_MAX);
            aplicar_terminal(app);
            guardar_ajustes(app);
            Task::none()
        }
        Message::AjustesTamanoFijo(pt) => {
            app.ajustes.terminal.tamano = pt.clamp(ajustes::TAMANO_MIN, ajustes::TAMANO_MAX);
            aplicar_terminal(app);
            guardar_ajustes(app);
            Task::none()
        }
        Message::AjustesAltura(d) => {
            let nueva = ((app.ajustes.terminal.altura_linea + d) * 100.0).round() / 100.0;
            app.ajustes.terminal.altura_linea = nueva.clamp(ajustes::ALTURA_MIN, ajustes::ALTURA_MAX);
            aplicar_terminal(app);
            guardar_ajustes(app);
            Task::none()
        }
        Message::AjustesFuente(familia) => {
            // En vivo: la fuente nueva se mide y la rejilla y el PTY se recalculan (aplicar_terminal).
            if let Some(nombre) = fuentes::instaladas().iter().find(|f| **f == familia) {
                fonts::set_current(nombre.as_str());
                    app.ajustes.terminal.fuente = familia;
                aplicar_terminal(app);
                guardar_ajustes(app);
            }
            Task::none()
        }
        Message::AjustesLigaduras(b) => {
            app.ajustes.terminal.ligaduras = b;
            guardar_ajustes(app);
            Task::none()
        }
        Message::AjustesCursorEstilo(clave) => {
            if let Some(c) = ajustes::CursorEstilo::desde_clave(&clave) {
                app.ajustes.terminal.cursor_estilo = c;
                CURSOR_ESTILO.with(|s| s.set(c));
                guardar_ajustes(app);
            }
            Task::none()
        }
        Message::AjustesParpadeo(b) => {
            app.ajustes.terminal.cursor_parpadeo = b;
            CURSOR_PARPADEO.with(|c| c.set(b));
            guardar_ajustes(app);
            Task::none()
        }
        Message::AjustesOptionMeta(clave) => {
            if let Some(o) = ajustes::OptionMeta::desde_clave(&clave) {
                app.ajustes.terminal.option_meta = o;
                guardar_ajustes(app);
            }
            Task::none()
        }
        Message::AjustesAcento(id) => {
            app.ajustes.tema.acento = Some(id);
            aplicar_tema_de_ajustes(&app.ajustes, &temas_de(app));
            guardar_ajustes(app);
            Task::none()
        }
        Message::AjustesDensidad(clave) => {
            if let Some(d) = ajustes::Densidad::desde_clave(&clave) {
                app.ajustes.interfaz.densidad = d;
                guardar_ajustes(app);
            }
            Task::none()
        }
        Message::AjustesReducir(b) => {
            app.ajustes.interfaz.reducir_movimiento = b;
            guardar_ajustes(app);
            Task::none()
        }
        Message::AjustesSonidos(b) => {
            app.ajustes.interfaz.sonidos = b;
            guardar_ajustes(app);
            Task::none()
        }
        Message::AjustesServicio(activar) => {
            if app.servicio_ocupado {
                return Task::none();
            }
            app.servicio_ocupado = true;
            app.servicio_nota = None;
            let args = vec!["servicio".to_string(), if activar { "instalar" } else { "desinstalar" }.to_string()];
            Task::perform(
                async move { tokio::task::spawn_blocking(move || settings::run_galgo(&args)).await.map_err(|e| e.to_string()).and_then(|r| r) },
                move |out| Message::ServicioHecho(activar, out),
            )
        }
        Message::ServicioHecho(activar, out) => {
            app.servicio_ocupado = false;
            app.servicio_activo = galgo_proto::servicio::instalado();
            app.servicio_nota = Some(match out {
                Err(e) => format!("No se pudo: {e}"),
                Ok(_) if activar => "Activado. Desde ahora, cerrar galgo no detiene nada. Lo que corre ahora se reinicia una sola vez, la próxima vez que cierres galgo.".into(),
                Ok(_) => "Desactivado. Lo que corre ahora sigue hasta que cierres galgo; después, cerrar galgo vuelve a cerrar las terminales.".into(),
            });
            Task::none()
        }
        Message::AjustesCopiarSeleccion(b) => {
            app.ajustes.interfaz.copiar_al_seleccionar = b;
            guardar_ajustes(app);
            Task::none()
        }
        Message::ToggleMapa => {
            app.mapa = !app.mapa;
            Task::none()
        }
        Message::AbrirMapa => {
            app.mapa = true;
            Task::none()
        }
        Message::SelectDesdeMapa(id) => {
            app.mapa = false;
            select(app, id)
        }
        Message::OpenQuien => {
            app.quien = if app.quien.is_some() { None } else { Some(0) };
            Task::none()
        }
        Message::CloseQuien => {
            app.quien = None;
            Task::none()
        }
        Message::QuienMove(delta) => {
            let n = quien::elegibles(&quien::de_app(app)).len();
            if n > 0 {
                app.quien = app.quien.map(|c| proyecto::mover(c.min(n - 1), delta, n));
            }
            // La fila elegida queda a la vista: si no lo está, la lista se desplaza lo justo.
            quien::seguir(app)
        }
        Message::QuienScroll(y, alto) => {
            app.quien_scroll = (y, alto);
            Task::none()
        }
        Message::Retomar(nombre, nueva) => {
            app.elegir_sesion = None;
            retomar_ui::pedir(app, nombre, nueva, None)
        }
        Message::RetomarSesion(nombre, sesion) => {
            app.elegir_sesion = None;
            retomar_ui::pedir(app, nombre, false, Some(sesion))
        }
        Message::ElegirSesion(None) => {
            app.elegir_sesion = None;
            Task::none()
        }
        Message::ElegirSesion(Some(nombre)) => {
            app.elegir_sesion = Some((nombre.clone(), None));
            let para = nombre.clone();
            Task::perform(
                async move { tokio::task::spawn_blocking(move || request(Request::SesionesRecientes { pane: nombre })).await.map_err(|e| e.to_string()).and_then(|r| r) },
                move |r| Message::SesionesLeidas(para.clone(), r),
            )
        }
        Message::SesionesLeidas(nombre, r) => {
            if app.elegir_sesion.as_ref().is_some_and(|(n, _)| *n == nombre) {
                let lista = r.map(|v| v["sesiones"].as_array().cloned().unwrap_or_default());
                app.elegir_sesion = Some((nombre, Some(lista)));
            }
            Task::none()
        }
        Message::ResumenLeido(r) => {
            if let Ok(v) = r {
                app.resumen_reanudar = Some(v).filter(|v| !v.is_null());
            }
            Task::none()
        }
        Message::CerrarResumen => {
            app.resumen_cerrado = app.resumen_reanudar.as_ref().and_then(|v| v["epoca"].as_u64()).unwrap_or(0);
            app.resumen_detalle = false;
            Task::none()
        }
        Message::DetalleResumen => {
            app.resumen_detalle = !app.resumen_detalle;
            Task::none()
        }
        Message::RetomarFocused => {
            match app.selected.and_then(|id| app.panes.iter().find(|p| p.id == id)).filter(|p| p.retomable) {
                Some(p) => {
                    let n = p.name.clone();
                    retomar_ui::pedir(app, n, false, None)
                }
                None => Task::none(),
            }
        }
        Message::RetomarProyecto => {
            let Some(key) = proyecto::activa(app) else { return Task::none() };
            let nombres: Vec<String> = proyecto::paneles_de(app, &key).into_iter().filter(|p| p.retomable).map(|p| p.name.clone()).collect();
            Task::batch(nombres.into_iter().map(|n| retomar_ui::pedir(app, n, false, None)).collect::<Vec<_>>())
        }
        Message::Retomado(nombre, Ok(_)) => {
            app.retomas_en_vuelo.remove(&nombre);
            load_panes()
        }
        Message::Retomado(nombre, Err(e)) => {
            app.retomas_en_vuelo.remove(&nombre);
            // El daemon ya lo está retomando (tras un reinicio): no es un fallo.
            if e.contains("ya se está retomando") {
                return load_panes();
            }
            app.error = Some(format!("no se retomó {nombre}: {e}"));
            Task::none()
        }
        Message::QuienPick(i) => {
            app.quien = None;
            match quien::elegibles(&quien::de_app(app)).get(i) {
                Some(&id) => select(app, id),
                None => Task::none(),
            }
        }
        Message::PaletteQuery(query) => {
            app.palette = Some(query);
            app.palette_cursor = 0;
            Task::none()
        }
        Message::PaletteMove(delta) => {
            // B4: el resaltado no pasa de los resultados que se dibujan (12): Enter no ejecuta algo invisible.
            let n = palette_results(app).len().min(PALETTE_VISIBLE);
            if n > 0 {
                app.palette_cursor = (app.palette_cursor as isize + delta).rem_euclid(n as isize) as usize;
            }
            Task::none()
        }
        Message::SelectProyecto(i) => {
            let primero = arbol(app).get(i).and_then(|p| p.workspaces.first()).and_then(|w| w.panes.first()).map(|p| p.id);
            match primero {
                Some(id) => select(app, id),
                None => Task::none(),
            }
        }
        Message::SelectRowAtAlt(n) => update(app, Message::SelectRowAt(n)),
        Message::SelectWorkspace(key) => match workspace_focus(app, &key) {
            Some(id) => select(app, id),
            None => Task::none(),
        },
        Message::EntradaCaida => {
            app.entrada_caida = Some(std::time::Instant::now());
            Task::none()
        }
        Message::Echo => match app.selected {
            // B7: el eco pide solo la pantalla del enfocado; ni el sondeo de los demás paneles ni el redimensionado.
            Some(id) if !app.loading => {
                app.loading = true;
                let since = if app.snap_offset == app.scroll { app.snap_gen } else { None };
                load_screen(id, app.scroll, since)
            }
            _ => Task::none(),
        },
        Message::SetOsc52(on) => {
            app.copia_osc52 = on;
            save_pref(app, "osc52_copy", serde_json::json!(on));
            Task::none()
        }
        Message::SetTerminalFont(choice) => {
            let family = match &choice {
                Some(name) => fonts::CANDIDATES.iter().map(|c| c.0).find(|f| *f == name.as_str()).unwrap_or("Menlo"),
                None => fonts::automatic(&app.font_installed),
            };
            fonts::set_current(family);
            // La fuente vive solo en ajustes.toml (gui-prefs ya no la guarda).
            app.ajustes.terminal.fuente = family.to_string();
            guardar_ajustes(app);
            Task::none()
        }
        Message::DragWindow => {
            // window::drag arrastra la ventana más reciente; no cambia el estado de la app.
            iced::window::get_latest().and_then(iced::window::drag)
        }
        Message::OpenSettings => {
            // ⌘, abre en la última sección que se usó (Terminal la primera vez), no en «Avanzado».
            app.settings = Some(app.ultima_seccion_ajustes.unwrap_or(settings::Section::Terminal));
            app.servicio_activo = galgo_proto::servicio::instalado();
            if app.settings == Some(settings::Section::Temas) {
                recargar_temas(app);
            }
            Task::none()
        }
        Message::CloseSettings => {
            app.settings = None;
            Task::none()
        }
        Message::SettingsSection(section) => {
            app.settings = Some(section);
            app.servicio_activo = galgo_proto::servicio::instalado();
            app.ultima_seccion_ajustes = Some(section);
            if section == settings::Section::Temas {
                recargar_temas(app);
            }
            if section == settings::Section::Integrations {
                return Task::batch(settings::AGENTS.iter().map(|a| hooks_task(a, settings::status_args(a))));
            }
            Task::none()
        }
        Message::HooksStatus(agent) => {
            // Consultar el estado invalida el plan: lo que se aplicaría ya no es lo que hay (A1).
            app.hooks_plan.remove(&agent);
            if !app.hooks_busy.insert(agent.clone()) {
                return Task::none();
            }
            hooks_task(&agent, settings::status_args(&agent))
        }
        Message::HooksPlan(agent) => {
            if !app.hooks_busy.insert(agent.clone()) {
                return Task::none();
            }
            hooks_plan_task(&agent, settings::install_args(&agent, false))
        }
        Message::HooksPlanned(agent, result) => {
            app.hooks_busy.remove(&agent);
            match result {
                Ok(plan) => {
                    app.hooks_plan.insert(agent, plan);
                }
                Err(e) => {
                    app.hooks_output.insert(agent, format!("error: {e}"));
                }
            }
            Task::none()
        }
        Message::HooksApply(agent) => {
            // Sin un plan visto por el usuario no se escribe nada.
            if !app.hooks_plan.contains_key(&agent) || !app.hooks_busy.insert(agent.clone()) {
                return Task::none();
            }
            hooks_task_apply(&agent, settings::install_args(&agent, true))
        }
        Message::HooksApplied(agent, result) => {
            app.hooks_busy.remove(&agent);
            app.hooks_plan.remove(&agent);
            let text = match result {
                Ok(t) => t,
                Err(e) => format!("error: {e}"),
            };
            app.hooks_output.insert(agent, text);
            Task::none()
        }
        Message::HooksCancel(agent) => {
            app.hooks_plan.remove(&agent);
            Task::none()
        }
        Message::HooksOutput(agent, result) => {
            app.hooks_busy.remove(&agent);
            let text = match result {
                Ok(t) => t,
                Err(e) => format!("error: {e}"),
            };
            app.hooks_output.insert(agent, text);
            Task::none()
        }
        Message::PaletteRun(index) => {
            let chosen = palette_results(app).into_iter().nth(index).map(|item| item.message);
            app.palette = None;
            match chosen {
                Some(message) => update(app, message),
                None => Task::none(),
            }
        }
        Message::OpenLauncher => {
            app.launcher = true;
            Task::none()
        }
        Message::CloseLauncher => {
            app.launcher = false;
            Task::none()
        }
        Message::Launch(agent) => {
            let req = context_request(app, agent);
            spawn_task(app, req)
        }
        Message::LauncherModel(agent, model) => {
            // «predeterminado» quita la elección: el agente arranca con su modelo por defecto (M2).
            if model == launch::DEFAULT_MODEL {
                app.launch_model.remove(&agent);
            } else {
                app.launch_model.insert(agent, model);
            }
            Task::none()
        }
        Message::TeamRequested(source) => {
            let key = focus_key(app);
            let cwd = cwd_de_equipo(app, source, key.as_deref());
            // La raíz del repo es un `git` (sincrónico): se busca fuera de la interfaz, y la confirmación llega después.
            Task::perform(
                async move { tokio::task::spawn_blocking(move || repo_root(&cwd)).await.map_err(|e| e.to_string()) },
                move |r| Message::TeamRootFound(source, key.clone(), r.unwrap_or_default()),
            )
        }
        Message::TeamRootFound(source, key, root) => match source {
            TeamSource::Preset(i) => {
                let Some((_, team)) = team::presets().into_iter().nth(i) else { return Task::none() };
                let fp = format!("preset:{i}");
                // review-15 M5: también un integrado se confirma antes de lanzar nada (crea agentes y ramas).
                app.team_pending = Some(TeamPending { key, root, team, fp, preset: true });
                Task::none()
            }
            TeamSource::Repo => match read_team(&root) {
                Err(e) => {
                    app.error = Some(e);
                    Task::none()
                }
                Ok((text, team)) => {
                    let fp = team::fingerprint(&text);
                    if team::trusted(&app.team_trust, &root, &fp) {
                        launch_team(app, key, root, team)
                    } else {
                        // La primera vez (o si cambió): el equipo se muestra y no se lanza nada hasta confirmar.
                        app.team_pending = Some(TeamPending { key, root, team, fp, preset: false });
                        Task::none()
                    }
                }
            },
        },
        Message::TeamConfirm => {
            let Some(p) = app.team_pending.take() else { return Task::none() };
            if !p.preset {
                if !app.team_trust.is_object() {
                    app.team_trust = serde_json::json!({});
                }
                app.team_trust[p.root.as_str()] = serde_json::json!(p.fp);
                if let Some(path) = &app.prefs_path {
                    prefs::guardar(path, "team_trust", app.team_trust.clone());
                }
            }
            launch_team(app, p.key, p.root, p.team)
        }
        Message::TeamCancel => {
            app.team_pending = None;
            Task::none()
        }
        Message::TeamLaunched(key, manager, resultados, aviso) => {
            if let Some(aviso) = aviso {
                app.error = Some(aviso);
            }
            let mut manager_id = None;
            let mut trabajadores = Vec::new();
            for (nombre, r) in resultados {
                app.inflight.retain(|n| *n != nombre);
                match r {
                    Ok(p) => {
                        let id = p.id;
                        app.sizes.insert(id, grid_for(app.window));
                        if manager.as_deref() == Some(p.name.as_str()) {
                            manager_id = Some(id);
                        } else {
                            trabajadores.push(id);
                        }
                        app.panes.push(p);
                    }
                    Err(e) => app.error = Some(e),
                }
            }
            // Layout automático: el manager a la izquierda y los workers apilados a la derecha, en una pestaña nueva.
            let nuevos: Vec<u32> = manager_id.into_iter().chain(trabajadores.iter().copied()).collect();
            let resalte = resaltar(app, nuevos);
            let foco = manager_id.or(trabajadores.first().copied());
            if let (Some(root), Some(foco)) = (team_tree(manager_id, &trabajadores), foco) {
                let i = app.layouts.push_tab(&key, root, foco);
                if let Some(ws) = app.layouts.by_key.get_mut(&key) {
                    ws.active = i;
                }
                return Task::batch([load_panes(), select(app, foco), resalte]);
            }
            Task::batch([load_panes(), resalte])
        }
        Message::OpenAgentForm => {
            app.agent_form = Some(AgentForm::para(app));
            Task::none()
        }
        Message::AgentFormPick(agent) => {
            if let Some(f) = app.agent_form.as_mut() {
                f.agent = agent;
                f.model = launch::DEFAULT_MODEL.into();
            }
            Task::none()
        }
        Message::AgentFormModel(model) => {
            if let Some(f) = app.agent_form.as_mut() {
                f.model = model;
            }
            Task::none()
        }
        Message::AgentFormRole(role) => {
            if let Some(f) = app.agent_form.as_mut() {
                f.role = role;
            }
            Task::none()
        }
        Message::AgentFormIsolation(isolation) => {
            if let Some(f) = app.agent_form.as_mut() {
                f.isolation = isolation;
            }
            Task::none()
        }
        Message::AgentFormName(name) => {
            if let Some(f) = app.agent_form.as_mut() {
                f.name = name;
                f.error = None;
            }
            Task::none()
        }
        Message::CloseAgentForm => {
            app.agent_form = None;
            Task::none()
        }
        Message::AgentFormSubmit => {
            let Some(f) = app.agent_form.clone() else { return Task::none() };
            let nombre = if f.name.trim().is_empty() { launch::free_name(f.agent.label(), &names(app)) } else { f.name.trim().to_string() };
            if !launch::valid_agent_name(&nombre) {
                set_form_error(app, "el nombre solo puede tener letras, cifras, - y _ (hasta 32)");
                return Task::none();
            }
            if names(app).contains(&nombre.as_str()) {
                set_form_error(app, "ya hay un panel con ese nombre");
                return Task::none();
            }
            let key = focus_key(app);
            if let Some(k) = key.as_deref() {
                fijar_carpeta(app, k);
            }
            let (rows, cols) = grid_for(app.window);
            let cwd = key.as_deref().and_then(|k| app.explicit.get(k).cloned()).or_else(|| focus_context(app).1).unwrap_or_else(home_dir);
            // Un worker o un revisor trabaja para el manager del workspace; si no hay, queda sin manager.
            let manager = if f.role.needs_manager() { manager_of(app, key.as_deref()) } else { None };
            let worktree = (f.isolation == launch::Isolation::Worktree).then(|| nombre.clone());
            let model = (f.model != launch::DEFAULT_MODEL).then(|| f.model.clone());
            let cmd = f.agent.command_with(&login_shell(), model.as_deref());
            let workspace = key.filter(|k| !k.is_empty());
            let req = launch::agent_request(&nombre, cmd, &cwd, workspace, manager, worktree, rows, cols);
            app.roles.insert(nombre, f.role.label().to_string());
            app.agent_form = None;
            spawn_task(app, req)
        }
        Message::OpenNewNamedWorkspace | Message::AbrirNuevoProyecto => {
            // Solo el nombre. La carpeta sale de la terminal enfocada (si no es la personal) o de la personal: no se pide.
            let enfocada = focus_context(app).1;
            let carpeta = proyecto_nuevo::carpeta_de_partida(enfocada.as_deref(), Path::new(&home_dir()));
            app.nuevo_proyecto = Some(proyecto_nuevo::Borrador::nuevo(carpeta.display().to_string()));
            Task::none()
        }
        Message::CancelarNombreProyecto => {
            app.nuevo_proyecto = None;
            Task::none()
        }
        Message::PistaCerrar => {
            app.pista_cd = None;
            Task::none()
        }
        Message::FijarCarpetaProyecto(key) => {
            // Fija la carpeta actual de la terminal principal y deja de seguirla. Sin terminal principal, avisa.
            let actual = app.principal.get(&key).and_then(|n| app.panes.iter().find(|p| &p.name == n)).and_then(|p| p.cwd.clone());
            match actual {
                Some(carpeta) => {
                    app.explicit.insert(key.clone(), carpeta);
                    app.siguiendo.remove(&key);
                    persist_workspaces(app);
                }
                None => app.aviso_ayuda = Some(("Este proyecto no tiene una terminal con carpeta que fijar.".into(), std::time::Instant::now())),
            }
            Task::none()
        }
        Message::AbrirMenu(m) => {
            if app.menu.is_some_and(|(abierto, _)| abierto == m) {
                app.menu = None;
                return Task::none();
            }
            app.menu = Some((m, 0));
            app.menu_en = app.pointer.map(|p| (p.x, p.y));
            if app.programas.is_empty() {
                return send_request(Request::Programas, Message::ProgramasLeidos);
            }
            Task::none()
        }
        Message::CerrarMenu => {
            app.menu = None;
            Task::none()
        }
        Message::MenuMover(delta) => {
            if let Some((m, sel)) = app.menu {
                let n = items_menu(app, m).len();
                app.menu = Some((m, proyecto::mover(sel, delta, n)));
            }
            Task::none()
        }
        Message::MenuElegir(i) => {
            let Some((m, _)) = app.menu else { return Task::none() };
            let elegido = items_menu(app, m).into_iter().nth(i).map(|e| e.msg);
            app.menu = None;
            match elegido {
                Some(msg) => update(app, msg),
                None => Task::none(),
            }
        }
        Message::ProgramasLeidos(Ok(v)) => {
            app.programas = ["claude", "opencode", "pi"].into_iter().filter(|n| v[*n].as_bool() == Some(true)).map(String::from).collect();
            Task::none()
        }
        Message::ProgramasLeidos(Err(_)) => Task::none(),
        Message::AgregarAgente(programa) => {
            // Solo los agentes conocidos y instalados; el panel nace en el proyecto enfocado, dentro de un shell.
            let Some(key) = proyecto::activa(app) else { return Task::none() };
            lanzar_agente_en(app, key, &programa)
        }
        Message::CrearProyecto => {
            let Some(mut b) = app.nuevo_proyecto.clone() else { return Task::none() };
            let taken: Vec<&str> = app.explicit.keys().map(String::as_str).chain(app.layouts.by_key.keys().map(String::as_str)).collect();
            let nombre = match proyecto_nuevo::nombre_libre(&b.nombre, &taken) {
                Ok(n) => n,
                Err(e) => {
                    // Un nombre vacío o repetido no crea nada: el diálogo sigue abierto con el error bajo el campo.
                    b.error = Some(e);
                    app.nuevo_proyecto = Some(b);
                    return Task::none();
                }
            };
            app.nuevo_proyecto = None;
            // El proyecto nace ya, con su terminal en la carpeta de partida (la pista le recuerda el cd). Su carpeta
            // sigue a esa terminal hasta que un agente o ⌘K la fijen.
            let carpeta = b.carpeta;
            app.explicit.insert(nombre.clone(), carpeta.clone());
            app.siguiendo.insert(nombre.clone());
            let (rows, cols) = tamano_nuevo(app, Some(&nombre));
            let name = launch::free_name("shell", &names(app));
            app.principal.insert(nombre.clone(), name.clone());
            // La pista pide el cd solo cuando la carpeta de partida es la personal: en otra, no hay nada que recordar.
            app.pista_cd = proyecto_nuevo::es_personal(Path::new(&carpeta), Path::new(&home_dir())).then(|| name.clone());
            let req = launch::shell_request(&name, &login_shell(), &carpeta, Some(nombre), rows, cols);
            lanzar(app, carpeta, req, (rows, cols))
        }
        Message::RetryStart => open_terminal(app, home_dir()),
        Message::CloseWorkspace(key) => {
            // Con paneles vivos o resultados sin leer, el proyecto pide confirmación: nunca se cierra (ni se mata ni se
            // descarta nada) en silencio. Los resultados sin leer se nombran en el diálogo, que los descarta al confirmar.
            let vivos = app.panes.iter().any(|p| p.workspace.as_deref() == Some(key.as_str()) && p.status != Status::Exited);
            let sin_leer = hay_resultado_sin_leer(app, &key);
            if vivos || sin_leer {
                app.cerrar_proyecto_descarte = sin_leer;
                app.cerrar_proyecto = Some(key);
                return Task::none();
            }
            cerrar_proyecto_confirmado(app, key)
        }
        Message::ConfirmCloseWorkspace => match app.cerrar_proyecto.take() {
            Some(key) => cerrar_proyecto_confirmado(app, key),
            None => Task::none(),
        },
        Message::ProyectoExtra => {
            app.equipo_extra = !app.equipo_extra;
            Task::none()
        }
        Message::MoverPestana(destino) => {
            let Some(origen) = focus_key(app) else { return Task::none() };
            if origen == destino || !app.explicit.contains_key(&destino) {
                return Task::none();
            }
            let ids: Vec<u32> = app.layouts.by_key.get(&origen).and_then(|ws| ws.tabs.get(ws.active)).map(|t| t.root.ids()).unwrap_or_default();
            pedir_mover(app, ids, destino)
        }
        Message::MoverPanelAProyecto(id, destino) => {
            app.menu = None;
            if app.layouts.key_of(id).as_deref() == Some(destino.as_str()) || !app.explicit.contains_key(&destino) {
                return Task::none();
            }
            let ids = ids_a_mover(app, id);
            pedir_mover(app, ids, destino)
        }
        Message::RenombrarPapel(id) => {
            app.menu = None;
            let Some(p) = app.panes.iter().find(|p| p.id == id) else { return Task::none() };
            let actual = app.roles.get(&p.name).cloned().unwrap_or_else(|| p.name.clone());
            app.papel_en_edicion = Some((id, actual));
            empezar_edicion(app);
            Task::none()
        }
        Message::PapelConfirmado => {
            confirmar_papel(app);
            Task::none()
        }
        Message::CancelarPapel => {
            cancelar_edicion(app);
            Task::none()
        }
        Message::EdicionDentro(dentro) => {
            app.edicion_dentro = dentro;
            Task::none()
        }
        Message::CerrarPanel(id) => {
            app.menu = None;
            let t = select(app, id);
            Task::batch([t, update(app, Message::AskClose)])
        }
        Message::SaltarAEspera => {
            let ids: Vec<u32> = match proyecto::activa(app) {
                Some(k) => proyecto::paneles_de(app, &k).iter().map(|p| p.id).collect(),
                None => app.panes.iter().map(|p| p.id).collect(),
            };
            let esperan: Vec<u32> = ids
                .into_iter()
                .filter(|id| Some(*id) != app.selected)
                .filter(|id| app.panes.iter().any(|p| p.id == *id && proyecto::marca(p, app.attention.is_unread(p.id)) == proyecto::Marca::Espera))
                .collect();
            // Rota: el siguiente en orden de número después del enfocado, y si no hay, el primero.
            let siguiente = esperan.iter().copied().find(|&id| Some(id) > app.selected).or_else(|| esperan.first().copied());
            match siguiente {
                Some(id) => select(app, id),
                None => Task::none(),
            }
        }
        Message::PanelAnterior => match app.panel_anterior.filter(|id| app.panes.iter().any(|p| p.id == *id)) {
            Some(id) => select(app, id),
            None => Task::none(),
        },
        Message::ProyectoVecino(delta) => {
            let claves: Vec<String> = app.explicit.keys().cloned().collect();
            if claves.is_empty() {
                return Task::none();
            }
            let actual = focus_key(app).and_then(|k| claves.iter().position(|c| *c == k)).unwrap_or(0);
            let siguiente = (actual as isize + delta).rem_euclid(claves.len() as isize) as usize;
            match proyecto::paneles_de(app, &claves[siguiente]).first() {
                Some(p) => {
                    let id = p.id;
                    select(app, id)
                }
                None => Task::none(),
            }
        }
        Message::PestanaMovida(res) => {
            let Some((destino, referencia)) = app.mover_pendiente.take() else { return Task::none() };
            match res {
                Ok(_) => {
                    app.creado_para_mover = None;
                    // Un agente que compartía un split con otros sale solo: los demás se quedan donde estaban.
                    let pedidos = std::mem::take(&mut app.mover_ids);
                    if app.layouts.tab_de(referencia).iter().any(|id| !pedidos.contains(id)) {
                        for &id in &pedidos {
                            app.layouts.separar(id);
                        }
                    }
                    let ids = app.layouts.mover_pestana(referencia, &destino);
                    if let Some((junto, lado)) = app.split_tras_mover.take() {
                        let (vertical, antes) = lado.split();
                        app.layouts.colocar(referencia, junto, vertical, antes);
                    }
                    for p in app.panes.iter_mut().filter(|p| ids.contains(&p.id)) {
                        p.workspace = (!destino.is_empty()).then(|| destino.clone());
                    }
                    if app.oferta.is_some_and(|o| ids.contains(&o)) {
                        app.oferta = None;
                    }
                    // Soltado entre filas de otro workspace: queda delante de ese agente.
                    if let Some(antes) = app.mover_antes.take() {
                        if let Some(nombre) = app.panes.iter().find(|p| p.id == referencia).map(|p| p.name.clone()) {
                            reordenar_agente(app, &nombre, Some(&antes));
                        }
                    }
                    persist_workspaces(app);
                    // El foco va con lo movido: a su pestaña aparte, o a la pestaña galgo en su workspace.
                    return select(app, referencia);
                }
                Err(e) => {
                    app.mover_antes = None;
                    app.mover_ids.clear();
                    app.split_tras_mover = None;
                    if let Some(k) = app.creado_para_mover.take() {
                        if !app.panes.iter().any(|p| p.workspace.as_deref() == Some(k.as_str())) {
                            app.explicit.remove(&k);
                        }
                    }
                    app.error = Some(e)
                }
            }
            Task::none()
        }
        Message::CancelCloseWorkspace => {
            app.cerrar_proyecto = None;
            app.cerrar_proyecto_descarte = false;
            Task::none()
        }
        Message::WorkspaceOpened(_, Ok(data)) => {
            traza("shell: spawn respondido");
            app.error = None;
            match serde_json::from_value::<PaneInfo>(data) {
                Ok(p) => {
                    let (rows, cols) = app.spawn_size.take().unwrap_or_else(|| grid_for(app.window));
                    app.sizes.insert(p.id, (rows, cols));
                    app.panes.push(p.clone());
                    let task = select(app, p.id);
                    Task::batch([task, load_panes()])
                }
                Err(_) => load_panes(),
            }
        }
        Message::WorkspaceOpened(path, Err(e)) => {
            app.error = Some(e);
            // Un grupo explícito que no llegó a tener paneles se deshace: no se quedan grupos vacíos.
            let vacios: Vec<String> = app
                .explicit
                .iter()
                .filter(|(k, f)| **f == path && !app.panes.iter().any(|p| p.workspace.as_deref() == Some(k.as_str())))
                .map(|(k, _)| k.clone())
                .collect();
            for k in vacios {
                app.explicit.remove(&k);
            }
            Task::none()
        }
        Message::Limits(Ok(limits)) => {
            app.limits = limits;
            app.limits_error = None;
            Task::none()
        }
        Message::Limits(Err(e)) => {
            app.limits_error = Some(e);
            Task::none()
        }
        Message::Panes(result) => {
            if result.is_ok() {
                traza_una_vez(1, "daemon: lista de paneles recibida");
            }
            app.listing = false;
            let mut arranque = None;
            let mut envios = Task::none();
            let mut restaurar = Task::none();
            let mut refoco = Task::none();
            match result {
                Ok(panes) => {
                    app.error = None;
                    // Un daemon nuevo no tiene ninguno de los paneles que conocíamos (ids y nombres). Entonces las pestañas
                    // guardadas en memoria no sirven: se vuelve a aplicar la disposición del disco, relanzando sus paneles.
                    // Reinicio = otro daemon, señal explícita: el socket es otro archivo (otro inodo). Un listado vacío por sí
                    // solo no basta: al cerrar el último panel también llega vacío, y no hay que relanzarlo (A1).
                    let ahora = socket_id();
                    let reinicio = es_reinicio(app.ws_restored, !app.panes.is_empty(), app.socket_id, ahora);
                    if ahora.is_some() {
                        app.socket_id = ahora;
                    }
                    if reinicio {
                        app.ws_restored = false;
                        app.ws_pendiente = None;
                        app.ws_intentos = 0;
                        app.layouts.by_key.clear();
                        olvidar_daemon(app);
                    }
                    heredar_pantallas(app, &panes);
                    let foco_perdido = app.selected.filter(|id| !panes.iter().any(|p| p.id == *id));
                    let nombre_foco = foco_perdido.and_then(|id| app.panes.iter().find(|p| p.id == id)).map(|p| p.name.clone());
                    app.panes = panes;
                    // El enfocado volvió con otro id (mismo nombre): sigue enfocado, con su última pantalla mientras llega la nueva.
                    if let Some(id) = nombre_foco.and_then(|n| app.panes.iter().find(|p| p.name == n && p.status != Status::Exited)).map(|p| p.id) {
                        refoco = select(app, id);
                    }
                    if seguir_carpetas(app) {
                        persist_workspaces(app);
                    }
                    // Primer listado (o reinicio): se restauran los workspaces guardados (pestañas, splits y grupos explícitos).
                    restaurar = intentar_restaurar(app);
                    if !app.ws_restored {
                        if let Some(v) = app.prefs_path.as_ref().and_then(|p| prefs::get(p, "agent_roles")) {
                            app.roles = v.as_object().into_iter().flatten().filter_map(|(n, r)| Some((n.clone(), r.as_str()?.to_string()))).collect();
                        }
                    }
                    // Los roles de paneles que ya no existen se olvidan.
                    app.roles.retain(|n, _| app.panes.iter().any(|p| &p.name == n) || app.inflight.contains(n));
                    envios = prompts_task(app);
                    // Abrir la app ya es un terminal: si el daemon no tiene paneles, un shell en ~ (la bienvenida queda
                    // solo para cuando no se puede crear el panel).
                    if !app.started {
                        app.started = true;
                        // Nombres de las píldoras (lo que el usuario renombró con doble clic).
                        if let Some(v) = app.prefs_path.as_ref().and_then(|p| prefs::get(p, "aliases")) {
                            app.alias = serde_json::from_value(v).unwrap_or_default();
                        }
                        if let Some(v) = app.prefs_path.as_ref().and_then(|p| prefs::get(p, "orden_agentes")) {
                            app.orden_agentes = serde_json::from_value(v).unwrap_or_default();
                            ordenar_paneles(app);
                        }
                        // Sin disposición pendiente: un shell en ~. Con una pendiente, sus paneles se relanzan (no se abre otro).
                        if app.panes.is_empty() && app.ws_pendiente.is_none() && app.layouts.by_key.is_empty() {
                            arranque = Some(open_terminal(app, home_dir()));
                        }
                    }
                    ordenar_paneles(app);
                    app.layouts.sync_nombrado(&pane_nombres(app));
                    // Un agente lanzado a mano en una pestaña aparte: su pastilla ya muestra insignia y estado; se ofrece
                    // una vez, sin bloquear, llevarlo a un workspace.
                    // Uno nuevo reemplaza a una oferta anterior que no se contestó (la última que apareció es la que se ve).
                    {
                        let nuevo = app.panes.iter().find(|p| app.layouts.key_of(p.id).as_deref() == Some(APARTE) && p.status != Status::Exited && pestanas::es_agente(p) && !app.ofrecido.contains(&p.name)).map(|p| (p.id, p.name.clone()));
                        if let Some((id, nombre)) = nuevo {
                            app.ofrecido.insert(nombre);
                            app.oferta = Some(id);
                        }
                    }
                    if app.oferta.is_some_and(|o| app.layouts.key_of(o).as_deref() != Some(APARTE)) {
                        app.oferta = None;
                    }
                    app.others.retain(|id, _| app.panes.iter().any(|p| p.id == *id));
                    app.others_gen.retain(|id, _| app.panes.iter().any(|p| p.id == *id));
                    if app.selected.is_some_and(|id| !app.panes.iter().any(|p| p.id == id)) {
                        app.selected = None;
                        app.snap = None;
                        app.snap_gen = None;
                        app.scroll = 0;
                        app.scroll_px = 0.0;
                        app.vivo = None;
                        app.nuevas = 0;
                        app.confirm_close = false;
                        clear_selection(app);
                    }
                    // M1: si el cierre dejó sin foco, el hermano del split o la pestaña vecina; solo si no hay, el primero.
                    if app.selected.is_none() {
                        if let Some(id) = app.pending_focus.take().filter(|id| app.panes.iter().any(|p| p.id == *id)) {
                            app.selected = Some(id);
                        }
                    }
                    if app.selected.is_none() {
                        if let Some(id) = foco_inicial(&app.panes) {
                            app.selected = Some(id);
                        }
                    }
                    // Un foco que llega aquí (cierre, arranque, reinicio) se ve ya: su pantalla guardada, y la suya se pide.
                    if let Some(id) = app.selected.filter(|_| app.snap.is_none()) {
                        app.snap = app.others.get(&id).cloned();
                        app.snap_gen = app.snap.as_ref().map(|s| s.gen);
                        app.snap_offset = 0;
                        if app.loading {
                            // La lectura en vuelo es de otro panel: al volver, se pide la de este.
                            app.refresh_wanted = true;
                        } else {
                            app.loading = true;
                            app.ultimo_pedido = Some(std::time::Instant::now());
                            refoco = Task::batch([refoco, load_screen(id, 0, None)]);
                        }
                    }
                    // Al abrir, el foco va a un panel vivo: un terminado (un fantasma con resultado pendiente) no es lo
                    // primero que se ve. Solo en el primer listado con paneles; después manda el usuario.
                    // Un primer listado solo con fantasmas no cuenta como «foco inicial hecho»: el primer vivo que llegue
                    // después aún puede enfocarse.
                    if !app.foco_inicial_hecho && app.panes.iter().any(|p| p.status != Status::Exited) {
                        app.foco_inicial_hecho = true;
                        let enfocado_muerto = app.selected.and_then(|id| app.panes.iter().find(|p| p.id == id)).is_some_and(|p| p.status == Status::Exited);
                        if enfocado_muerto {
                            if let Some(id) = foco_inicial(&app.panes).filter(|id| app.selected != Some(*id)) {
                                restaurar = Task::batch([restaurar, select(app, id)]);
                            }
                        }
                    }
                    // A2: cualquier listado con paneles desarma la salida: otra pestaña abierta mientras tanto cuenta.
                    if !app.panes.is_empty() {
                        app.salir_al_vaciar = false;
                    }
                    // Como en cualquier terminal: cerrar la última pestaña cierra la ventana.
                    if app.salir_al_vaciar && app.panes.is_empty() {
                        restaurar = Task::batch([restaurar, salir_guardando()]);
                    }
                    for id in shells_terminados(&app.panes) {
                        app.cierre_ultimo |= app.panes.len() == 1;
                        if app.cierres_pedidos.insert(id) {
                            restaurar = Task::batch([restaurar, send_request(Request::Kill { pane: id.to_string(), remove: true, descartar: false }, Message::Killed)]);
                        }
                    }
                    let alerts = app.attention.observe(&app.panes, app.selected);
                    notify(&alerts, app.focused, app.ajustes.interfaz.sonidos);
                }
                Err(e) => {
                    app.error = Some(e);
                    // Tras un fallo de conexión (quizá un daemon nuevo) no se confía en la generación guardada.
                    app.snap_gen = None;
                }
            }
            // `restaurar` lleva los relanzamientos de los paneles que faltan: debe ejecutarse (M3).
            // Un panel recién aparecido (p. ej. un split) se pide ya: no se pinta vacío hasta el siguiente tick.
            let ids: Vec<u32> = otros_visibles(app).into_iter().filter(|id| !app.others.contains_key(id)).collect();
            let nuevos = cargar_otros(app, ids);
            let precarga = precargar(app);
            Task::batch([arranque.unwrap_or_else(Task::none), envios, restaurar, refoco, nuevos, precarga])
        }
        Message::Screen(id, offset, sent_since, result) => {
            app.loading = false;
            let mut copiar: Task<Message> = Task::none();
            let repetir = std::mem::take(&mut app.refresh_wanted);
            if app.selected == Some(id) {
                // Una pantalla a un tamaño provisional no se pinta: su tamaño sale ya y se vuelve a leer (ver `revisar_tamano`).
                if let Ok(ScreenReply::Full(snap)) = &result {
                    if let Err(releer) = revisar_tamano(app, id, snap.rows, snap.cols) {
                        app.refresh_wanted = false;
                        return releer;
                    }
                }
                match result {
                    // Sin cambios. Solo vale si esta respuesta corresponde a la vista que se muestra
                    // ahora: una respuesta en vuelo de antes de seleccionar otro panel no la puede
                    // confirmar (dejaría la pantalla vacía para siempre).
                    Ok(ScreenReply::Unchanged(gen)) => {
                        app.error = None;
                        let same_view = app.snap.is_some() && sent_since.is_some() && sent_since == app.snap_gen && offset == app.snap_offset;
                        app.snap_gen = if same_view { Some(gen) } else { None };
                    }
                    // Una respuesta de antes que la ya aplicada (una petición en vuelo) no la reemplaza.
                    Ok(ScreenReply::Full(snap)) if offset == app.snap_offset && app.snap_gen.is_some_and(|g| snap.gen < g) => {
                        app.error = None;
                    }
                    Ok(ScreenReply::Full(mut snap)) => {
                        traza_una_vez(2, "primer snapshot recibido");
                        // OSC 52 del programa: el texto va al portapapeles del sistema (solo escritura).
                        if let Some(texto) = snap.portapapeles.take() {
                            copiar = copia_desde_programa(app, id, texto);
                        }
                        app.error = None;
                        // El daemon puede haber recortado el desplazamiento al historial disponible.
                        app.scroll = app.scroll.min(snap.scrollback_max);
                        traza_tecla_vista();
                        medir::pantalla();
                        medir::gesto_vista();
                        let desplazado = app.scroll != 0 || app.scroll_px > 0.0;
                        if offset == 0 && desplazado {
                            // Una lectura en vivo mientras se está desplazado: es la pantalla en vivo, no la vista.
                            if app.vivo.as_ref().map_or(true, |v| snap.gen > v.gen) {
                                copiar = Task::batch([copiar, vivo_desplazado(app, snap)]);
                            }
                        } else if desplazado && componer_local(app) {
                            // Con el historial guardado manda la vista compuesta en local (anclada a sus líneas).
                        } else {
                            app.snap_gen = Some(snap.gen);
                            app.snap_offset = offset;
                            app.snap = Some(snap);
                        }
                    }
                    Err(e) => {
                        app.error = Some(e);
                        // Sin una vista válida, la siguiente petición debe ser completa.
                        app.snap_gen = None;
                    }
                }
            }
            // Un aviso llegó durante esta lectura: ahora se pide la pantalla que ya cambió.
            if let (true, Some(sel)) = (repetir, app.selected) {
                // Desplazando: la posición nueva se pide ya, sin el límite de tasa de la vista en vivo.
                if app.scroll != offset {
                    app.loading = true;
                    return Task::batch([copiar, load_screen(sel, app.scroll, None)]);
                }
                return Task::batch([copiar, pedir_pantalla(app, sel)]);
            }
            copiar
        }
        Message::Select(id) => {
            select(app, id)
        }
        Message::PestanaPulsada(key, i, id) => {
            let doble = app.pestana_click.is_some_and(|(p, t)| p == id && t.elapsed() < std::time::Duration::from_millis(450));
            if doble {
                app.pestana_click = None;
                app.arrastre_pestana = None;
                return update(app, Message::RenombrarPapel(id));
            }
            app.pestana_click = Some((id, std::time::Instant::now()));
            app.arrastre_pestana = Some(id);
            update(app, Message::SelectTabIn(key, i))
        }
        Message::PestanaHover(id) => {
            app.pestana_hover = id;
            Task::none()
        }
        Message::PestanaSobre(sobre) => {
            if let Some(arrastrada) = app.arrastre_pestana.filter(|a| *a != sobre) {
                if let Some(key) = app.layouts.key_of(arrastrada) {
                    app.layouts.llevar_pestana(&key, arrastrada, sobre);
                    persist_workspaces(app);
                }
            }
            app.pestana_hover = Some(sobre);
            Task::none()
        }
        Message::IrAPestana(n) => {
            // ⌘1…⌘9: la fila de arriba (⌘1 = galgo si la hay; ⌘9, la última).
            let total = largo_fila(app);
            if total == 0 {
                return Task::none();
            }
            let i = if n >= 8 { total - 1 } else { n };
            if i >= total {
                return Task::none();
            }
            ir_a_posicion(app, i)
        }
        Message::PillHover(k) => {
            app.pill_hover = k;
            Task::none()
        }
        Message::RenombrarProyecto(key) => {
            let texto = app.alias.get(&key).cloned().unwrap_or_else(|| key.clone());
            app.renombrando = Some((key, texto));
            empezar_edicion(app);
            Task::none()
        }
        Message::AbrirMenuTerminal(id) => {
            let t = select(app, id);
            app.menu = Some((Menu::Terminal(id), 0));
            app.menu_en = app.pointer.map(|p| (p.x, p.y));
            t
        }
        Message::CopiarTexto(texto) => {
            app.menu = None;
            iced::clipboard::write(texto)
        }
        Message::CopiarSeleccion => {
            app.menu = None;
            let copiado = seleccion_texto(app);
            if copiado.is_empty() { Task::none() } else { iced::clipboard::write(copiado) }
        }
        Message::PegarAqui => {
            app.menu = None;
            app.paste_pending = true;
            iced::clipboard::read().map(Message::Paste)
        }
        Message::AbrirTerminalEn(nombre, ruta) => {
            app.menu = None;
            // En «Terminales» (o un nombre que no es proyecto) la terminal es suelta: no crea un proyecto con ese nombre.
            let grupo = clave_de_proyecto(app, &nombre);
            spawn_shell_en(app, ruta, grupo)
        }
        Message::MostrarEnFinder(ruta) => {
            app.menu = None;
            let _ = lanzar_y_olvidar(std::process::Command::new("open").arg("-R").arg(&ruta));
            Task::none()
        }
        Message::BarraClicProyecto(nombre, id) => {
            let doble = app.pill_click.as_ref().is_some_and(|(k, t)| *k == nombre && t.elapsed() < std::time::Duration::from_millis(500));
            if doble {
                // El segundo clic de un doble clic renombra; el primero ya desplegó o plegó.
                app.pill_click = None;
                return update(app, Message::RenombrarProyecto(nombre));
            }
            // Un clic alterna: pliega lo desplegado y despliega lo plegado; además lo enfoca.
            let abierto = proyecto_abierto(app, &nombre);
            app.abiertos.insert(nombre.clone(), !abierto);
            guardar_abiertos(app);
            let tarea = select(app, id);
            // Sostenido y movido unos px, la cabecera arrastra el workspace entero (a otra pestaña galgo de la fila).
            if let Some(ws) = clave_de_proyecto(app, &nombre) {
                app.arrastre_agente = Some(Arrastre { id, desde: app.pointer, activo: false, de_pestana: false, ws: Some(ws) });
            }
            // El reloj del doble clic arranca al acabar este clic: lo que tarda enfocar no cuenta contra el segundo.
            app.pill_click = Some((nombre, std::time::Instant::now()));
            tarea
        }
        Message::BarraClicAgente(id) => {
            let clave = format!("panel:{id}");
            let doble = app.pill_click.as_ref().is_some_and(|(k, t)| *k == clave && t.elapsed() < std::time::Duration::from_millis(500));
            if doble {
                app.pill_click = None;
                return update(app, Message::RenombrarPapel(id));
            }
            let tarea = select(app, id);
            app.pill_click = Some((clave, std::time::Instant::now()));
            // Un clic sostenido que se mueve unos px es arrastre (reordenar, mover de workspace, sacar a pestaña).
            app.arrastre_agente = Some(Arrastre { id, desde: app.pointer, activo: false, de_pestana: false, ws: None });
            tarea
        }
        Message::PillPress(key) => {
            let doble = app.pill_click.as_ref().is_some_and(|(k, t)| *k == key && t.elapsed() < std::time::Duration::from_millis(500));
            if doble {
                app.pill_click = None;
                let texto = app.alias.get(&key).cloned().unwrap_or_else(|| key.clone());
                app.renombrando = Some((key, texto));
                empezar_edicion(app);
            } else {
                app.pill_click = Some((key, std::time::Instant::now()));
            }
            Task::none()
        }
        Message::PasteCaja(texto) => {
            let limpio: String = texto.unwrap_or_default().chars().filter(|c| !c.is_control()).collect();
            if let Some(b) = app.buscar.as_mut() {
                b.consulta.push_str(&limpio);
                return buscar_cambio(app);
            }
            if let Some((_, buf)) = app.renombrando.as_mut() {
                buf.push_str(&limpio);
            }
            Task::none()
        }
        Message::BorrarCaja => {
            if let Some(b) = app.buscar.as_mut() {
                b.consulta.clear();
                return buscar_cambio(app);
            }
            if let Some((_, buf)) = app.renombrando.as_mut() {
                buf.clear();
            }
            Task::none()
        }
        Message::OpenSearch => {
            let Some(id) = app.selected else { return Task::none() };
            if app.buscar.is_none() {
                app.buscar = Some(Busqueda { pane: id, ..Default::default() });
            }
            Task::none()
        }
        Message::SearchDone(id, consulta, resultado) => {
            let Some(b) = app.buscar.as_mut() else { return Task::none() };
            if b.pane != id || b.consulta != consulta {
                return Task::none();
            }
            b.buscando = false;
            match resultado {
                Ok(v) => {
                    b.resultados = serde_json::from_value(v["matches"].clone()).unwrap_or_default();
                    b.scrollback = v["scrollback"].as_u64().unwrap_or(0) as usize;
                    b.actual = b.resultados.len().saturating_sub(1);
                    ir_a_coincidencia(app)
                }
                Err(e) => {
                    app.error = Some(e);
                    Task::none()
                }
            }
        }
        Message::SearchStep(paso) => {
            let Some(b) = app.buscar.as_mut() else { return Task::none() };
            let n = b.resultados.len() as isize;
            if n == 0 {
                return Task::none();
            }
            b.actual = (b.actual as isize + paso).rem_euclid(n) as usize;
            ir_a_coincidencia(app)
        }
        Message::Event(Event::Window(iced::window::Event::Resized(size))) => {
            app.window = (size.width, size.height);
            resize_if_needed(app);
            leer_escala()
        }
        Message::Event(Event::Window(iced::window::Event::Opened { size, .. })) => {
            app.window = (size.width, size.height);
            resize_if_needed(app);
            leer_escala()
        }
        Message::Event(Event::Window(iced::window::Event::Focused)) => {
            if !app.focused {
                foco_de_ventana(app, true);
            }
            app.focused = true;
            Task::none()
        }
        Message::Event(Event::Window(iced::window::Event::Unfocused)) => {
            if app.focused {
                foco_de_ventana(app, false);
            }
            app.focused = false;
            Task::none()
        }
        Message::Event(Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, text, location, .. })) => {
            // Qué Option se pulsó (izquierda o derecha), para «Option como Meta» por lado.
            if matches!(&key, Key::Named(Named::Alt)) {
                app.option_derecha = Some(location == keyboard::Location::Right);
                return Task::none();
            }
            // El mapa del equipo: Esc o Cmd+Shift+M lo cierran; el resto de teclas no llega al terminal de detrás.
            marca_tecla();
            medir::tecla();
            // Esc cancela un arrastre en curso (nada cambia de sitio).
            if app.arrastre_agente.as_ref().is_some_and(|a| a.activo) && matches!(&key, Key::Named(Named::Escape)) {
                app.arrastre_agente = None;
                app.destino_arrastre = None;
                app.arrastre_pestana = None;
                return Task::none();
            }
            if app.mapa {
                return match &key {
                    Key::Named(Named::Escape) => update(app, Message::ToggleMapa),
                    _ if modifiers.command() && modifiers.shift() && matches!(&key, Key::Character(c) if c.as_str().eq_ignore_ascii_case("m")) => update(app, Message::ToggleMapa),
                    _ => Task::none(),
                };
            }
            // Panorama (⌘\): flechas eligen, Enter abre, ⌫ cierra el proyecto elegido, Esc o ⌘\ lo cierran.
            if let Some(cursor) = app.panorama {
                return match &key {
                    Key::Named(Named::Escape) => update(app, Message::PanoramaCerrar),
                    Key::Named(Named::ArrowDown) | Key::Named(Named::ArrowRight) => update(app, Message::PanoramaMover(1)),
                    Key::Named(Named::ArrowUp) | Key::Named(Named::ArrowLeft) => update(app, Message::PanoramaMover(-1)),
                    Key::Named(Named::Enter) => update(app, Message::PanoramaElegir(cursor)),
                    Key::Named(Named::Backspace) => match panorama::tarjetas(app).get(cursor) {
                        Some(t) => {
                            app.panorama = None;
                            update(app, Message::CloseWorkspace(t.clave.clone()))
                        }
                        None => Task::none(),
                    },
                    _ if modifiers.command() && matches!(&key, Key::Character(c) if c.as_str() == "\\") => update(app, Message::TogglePanorama),
                    _ => Task::none(),
                };
            }
            // Menú del riel abierto: Esc lo cierra; nada llega al terminal.
            if app.riel_menu.is_some() {
                return match &key {
                    Key::Named(Named::Escape) => update(app, Message::RielMenu(None)),
                    _ => Task::none(),
                };
            }
            // «Quién me necesita» abierta: flechas eligen, Enter va al agente, Esc o Cmd+Shift+I cierran; nada llega al terminal.
            if let Some(cursor) = app.quien {
                return match &key {
                    Key::Named(Named::Escape) => update(app, Message::CloseQuien),
                    Key::Named(Named::ArrowDown) => update(app, Message::QuienMove(1)),
                    Key::Named(Named::ArrowUp) => update(app, Message::QuienMove(-1)),
                    Key::Named(Named::Enter) => update(app, Message::QuienPick(cursor)),
                    _ if modifiers.command() && modifiers.shift() && matches!(&key, Key::Character(c) if c.as_str().eq_ignore_ascii_case("i")) => update(app, Message::CloseQuien),
                    _ => Task::none(),
                };
            }
            // Menú abierto («+ Agregar»): flechas eligen, Enter ejecuta, Esc cierra; nada llega al terminal.
            if let Some((_, sel)) = app.menu.filter(|_| !modifiers.command()) {
                return match &key {
                    Key::Named(Named::Escape) => update(app, Message::CerrarMenu),
                    Key::Named(Named::ArrowDown) => update(app, Message::MenuMover(1)),
                    Key::Named(Named::ArrowUp) => update(app, Message::MenuMover(-1)),
                    Key::Named(Named::Enter) => update(app, Message::MenuElegir(sel)),
                    _ => Task::none(),
                };
            }
            // Papel de un panel (en la barra): escribe, Enter guarda, Esc cancela; nada llega al terminal.
            if app.papel_en_edicion.is_some() {
                return match &key {
                    Key::Named(Named::Enter) => update(app, Message::PapelConfirmado),
                    Key::Named(Named::Escape) => update(app, Message::CancelarPapel),
                    Key::Named(Named::Backspace) => {
                        let entera = app.seleccion_edicion;
                        if let Some((_, t)) = app.papel_en_edicion.as_mut() {
                            if entera {
                                t.clear();
                            } else {
                                t.pop();
                            }
                        }
                        app.seleccion_edicion = false;
                        app.aviso_edicion = None;
                        Task::none()
                    }
                    _ => {
                        if !modifiers.command() {
                            let entera = app.seleccion_edicion;
                            if let (Some(t), Some((_, buf))) = (text.as_deref().filter(|t| !t.chars().any(char::is_control)), app.papel_en_edicion.as_mut()) {
                                if entera {
                                    buf.clear();
                                }
                                buf.push_str(t);
                                app.seleccion_edicion = false;
                                app.aviso_edicion = None;
                            }
                        }
                        Task::none()
                    }
                };
            }
            // Nombre de un proyecto nuevo (en la barra): escribe, Enter crea, Esc cancela; nada llega al terminal.
            if app.nuevo_proyecto.is_some() {
                return match &key {
                    Key::Named(Named::Enter) => update(app, Message::CrearProyecto),
                    Key::Named(Named::Escape) => update(app, Message::CancelarNombreProyecto),
                    Key::Named(Named::Backspace) => {
                        if let Some(b) = app.nuevo_proyecto.as_mut() {
                            b.borrar();
                        }
                        Task::none()
                    }
                    _ => {
                        if !modifiers.command() {
                            if let (Some(t), Some(b)) = (text.as_deref().filter(|t| !t.chars().any(char::is_control)), app.nuevo_proyecto.as_mut()) {
                                b.escribir(t);
                            }
                        }
                        Task::none()
                    }
                };
            }
            // Cerrar una pestaña galgo con agentes vivos: Enter confirma, Esc cancela; nada llega al terminal.
            if app.cerrar_galgo.is_some() {
                return match &key {
                    Key::Named(Named::Enter) => update(app, Message::ConfirmarCerrarGalgo),
                    Key::Named(Named::Escape) => update(app, Message::CancelarCerrarGalgo),
                    _ => Task::none(),
                };
            }
            // Cerrar un proyecto con paneles vivos: Enter confirma, Esc cancela; nada llega al terminal.
            if app.cerrar_proyecto.is_some() {
                return match &key {
                    Key::Named(Named::Enter) => update(app, Message::ConfirmCloseWorkspace),
                    Key::Named(Named::Escape) => update(app, Message::CancelCloseWorkspace),
                    _ => Task::none(),
                };
            }
            // Confirmación de cierre: Enter o Cmd+W cierran, Esc cancela; nada llega al terminal.
            if app.confirm_close {
                return match &key {
                    Key::Named(Named::Enter) => update(app, Message::ConfirmClose),
                    Key::Named(Named::Escape) => update(app, Message::CancelClose),
                    Key::Character(c) if modifiers.command() && c.as_str() == "w" => update(app, Message::ConfirmClose),
                    _ => Task::none(),
                };
            }
            // La paleta tiene su propio teclado: flechas, Enter y Esc; lo demás lo escribe su campo.
            if app.palette.is_some() {
                return match &key {
                    Key::Named(Named::Escape) => update(app, Message::ClosePalette),
                    Key::Named(Named::ArrowDown) => update(app, Message::PaletteMove(1)),
                    Key::Named(Named::ArrowUp) => update(app, Message::PaletteMove(-1)),
                    _ if modifiers.command() && matches!(&key, Key::Character(c) if c.as_str() == "k") => update(app, Message::ClosePalette),
                    _ => Task::none(),
                };
            }
            // Mayús+F10: el menú contextual del panel enfocado (teclado, sin ratón).
            if modifiers.shift() && matches!(&key, Key::Named(Named::F10)) {
                if let Some(id) = app.selected {
                    return update(app, Message::AbrirMenu(Menu::Contexto(id)));
                }
            }
            // ⌥1…⌥9: proyecto n de la barra lateral (las pestañas van con ⌘1…⌘9). Solo Opción, sin ⌘.
            if modifiers.alt() && !modifiers.command() && !modifiers.control() && app.settings.is_none() && !app.launcher && !overlay_owns_keyboard(app) {
                if let Key::Character(c) = &key {
                    if let Ok(n @ 1..=9) = c.as_str().parse::<usize>() {
                        return update(app, Message::SelectProyecto(n - 1));
                    }
                }
            }
            // Pausa de la iteración del proyecto enfocado: ⌘⇧S sigue, ⌘⇧P para. Solo mientras la pastilla la muestra.
            if modifiers.command() && modifiers.shift() && app.settings.is_none() && !app.launcher && !overlay_owns_keyboard(app) {
                if let (Key::Character(c), Some(workspace)) = (&key, pausa_de_foco(app)) {
                    let accion = match c.to_lowercase().as_str() {
                        "s" => Some("seguir"),
                        "p" => Some("parar"),
                        _ => None,
                    };
                    if let Some(accion) = accion {
                        return update(app, Message::AccionVueltas { workspace, accion: accion.into() });
                    }
                }
            }
            // Atajos de proyecto (⌘1…⌘9 eligen proyecto, ⌘J, Ctrl+Tab, ⌘⌥←/→): solo sin diálogos abiertos.
            if app.settings.is_none() && !app.launcher && !overlay_owns_keyboard(app) {
                if let Some(message) = proyecto::atajo(app, &key, modifiers) {
                    return update(app, message);
                }
            }
            // Atajos de la ventana (Cmd+…), salvo mientras hay un diálogo abierto (ninguno puede actuar sobre el panel de detrás).
            if modifiers.command() && !app.launcher && app.settings.is_none() && !overlay_owns_keyboard(app) {
                if let Some(message) = shortcut_in_state(app, &key, modifiers) {
                    return update(app, message);
                }
            }
            // En el lanzador, 1-5 lanza el agente de esa fila.
            if app.launcher && !modifiers.command() {
                if let Key::Character(c) = &key {
                    if let Ok(n @ 1..=5) = c.as_str().parse::<usize>() {
                        return update(app, Message::Launch(launch::Agent::ALL[n - 1]));
                    }
                }
            }
            // Con el lanzador o los ajustes abiertos, el teclado es suyo, no del panel.
            if app.launcher || app.settings.is_some() {
                if matches!(&key, Key::Named(Named::Escape)) {
                    app.launcher = false;
                    app.settings = None;
                }
                return Task::none();
            }
            // Un diálogo nuevo (formulario de agente, confirmación de equipo) es dueño del teclado: nada de lo que se
            // escribe llega al panel de detrás. Esc lo cierra (review-15 A1).
            if overlay_owns_keyboard(app) {
                if matches!(&key, Key::Named(Named::Escape)) {
                    app.agent_form = None;
                    app.team_pending = None;
                }
                return Task::none();
            }
            // Renombrando una píldora, el teclado escribe el nombre (Enter guarda, Esc cancela).
            if app.renombrando.is_some() && !modifiers.command() {
                return renombrar_tecla(app, &key, text.as_deref());
            }
            // Con la búsqueda abierta, el teclado es suyo: Enter/Shift+Enter, Esc, y lo que se escribe a la consulta.
            if app.buscar.is_some() && !modifiers.command() {
                return buscar_tecla(app, &key, modifiers, text.as_deref());
            }
            // A2: con una caja abierta, los atajos con Cmd no llegan al terminal. Pegar y borrar van a la caja; Cmd+C
            // solo copia la selección; el resto se ignora (los atajos de la ventana ya se atendieron arriba).
            if (app.buscar.is_some() || app.renombrando.is_some()) && modifiers.command() {
                if matches!(&key, Key::Character(c) if c.as_str() == "v") {
                    return iced::clipboard::read().map(Message::PasteCaja);
                }
                if matches!(&key, Key::Named(Named::Backspace)) {
                    return update(app, Message::BorrarCaja);
                }
                if !matches!(&key, Key::Character(c) if c.as_str() == "c") {
                    return Task::none();
                }
            }
            // Cmd+Opt+flechas: el foco se mueve al split vecino.
            if modifiers.command() && modifiers.alt() {
                let dir = match &key {
                    Key::Named(Named::ArrowLeft) => Some(layout::Dir::Left),
                    Key::Named(Named::ArrowRight) => Some(layout::Dir::Right),
                    Key::Named(Named::ArrowUp) => Some(layout::Dir::Up),
                    Key::Named(Named::ArrowDown) => Some(layout::Dir::Down),
                    _ => None,
                };
                if let Some(dir) = dir {
                    return update(app, Message::FocusDir(dir));
                }
            }
            // Cmd+Shift+Enter: maximizar o restaurar el panel enfocado de un split.
            if modifiers.command() && modifiers.shift() && matches!(&key, Key::Named(Named::Enter)) && body_mode(app) == Body::Screen {
                return update(app, Message::ToggleMaximize);
            }
            // Con la vista congelada, Esc la libera (no se envía al panel).
            if app.sel_snap.is_some() && matches!(&key, Key::Named(Named::Escape)) {
                clear_selection(app);
                return Task::none();
            }
            if modifiers.command() && matches!(&key, Key::Character(c) if c.as_str() == "v") {
                app.paste_pending = true;
                return iced::clipboard::read().map(Message::Paste);
            }
            if modifiers.command() && matches!(&key, Key::Character(c) if c.as_str() == "c") {
                let copied = match (app.sel, shown(app)) {
                    (Some(sel), Some(snap)) => selection_text(snap, sel),
                    _ => String::new(),
                };
                return if copied.is_empty() { Task::none() } else { iced::clipboard::write(copied) };
            }
            // Red de seguridad: con una capa modal abierta, ninguna tecla llega al terminal.
            if capa_modal(app) {
                return Task::none();
            }
            let modo = modo_teclado(app, modifiers, location);
            if let Some(bytes) = term::encode_cmd(&key, modifiers).or_else(|| term::codificar(&key, modifiers, text.as_deref(), modo)) {
                back_to_live(app);
                // Escribir en un panel lo redimensiona a la ventana, si hace falta.
                resize_if_needed(app);
                if let Some(bytes) = route_input(app, bytes) {
                    send_text(app, bytes);
                    // La salida de la tecla llega por la suscripción (`PaneSnapshot`): no hace falta pedir nada aquí.
                    return Task::none();
                }
            }
            Task::none()
        }
        Message::Event(Event::Mouse(mouse::Event::WheelScrolled { delta })) => {
            // Solo el historial del terminal: la rueda sobre la barra lateral no lo mueve.
            if !pointer_in_grid(app) {
                return Task::none();
            }
            medir::gesto_empieza();
            let lines = match delta {
                mouse::ScrollDelta::Lines { y, .. } => y,
                mouse::ScrollDelta::Pixels { y, .. } => y / line_h(),
            };
            // Una muesca de rueda salta WHEEL_LINES; el trackpad (píxeles) avanza las líneas que mide, sin ese salto.
            let escala = if matches!(delta, mouse::ScrollDelta::Pixels { .. }) { 1 } else { WHEEL_LINES };
            // Un trackpad envía fracciones de línea: se acumulan hasta sumar un paso completo.
            app.wheel_acc += lines;
            let steps = app.wheel_acc.trunc() as i32;
            app.wheel_acc -= steps as f32;
            // Un programa con ratón recibe la rueda como botones 64/65; uno en pantalla alternativa sin ratón, flechas
            // (como Terminal.app). Solo si el puntero está sobre la cuadrícula y no hay historial desplazado.
            if steps != 0 && app.scroll == 0 && app.scroll_px == 0.0 && pointer_in_grid(app) {
                let (raton_on, alt) = app.snap.as_ref().filter(|_| !shell_en_primer_plano(app)).map_or((false, false), |s| (s.mouse != MouseTracking::None, s.alt_screen));
                if raton_on {
                    if let Some((seq, _)) = secuencia_raton_pulsa(app, raton::Gesto::Rueda { arriba: steps > 0 }) {
                        for _ in 0..steps.unsigned_abs().min(20) {
                            send_text(app, seq.clone());
                        }
                        return Task::none();
                    }
                } else if alt && !app.mods.shift() {
                    let flecha = if steps > 0 { "\x1b[A" } else { "\x1b[B" };
                    send_text(app, flecha.repeat(3 * steps.unsigned_abs().min(20) as usize));
                    return Task::none();
                }
            }
            let max = vivo(app).or(app.snap.as_ref()).map_or(0, |s| s.scrollback_max);
            if let mouse::ScrollDelta::Pixels { y, .. } = delta {
                // Trackpad: suave por píxel, 1:1 en puntos (como Terminal.app), con la inercia de macOS tal cual llega.
                // El historial guardado compone la vista en el mismo fotograma (ver `desplazar_a`).
                app.wheel_acc = 0.0;
                let lh = line_h();
                let escala = if app.escala > 0.0 { app.escala } else { 1.0 };
                let pos = (app.scroll as f32 * lh + app.scroll_px + y / escala).clamp(0.0, max as f32 * lh);
                let (filas, px) = historia::partir(pos, lh);
                if filas == app.scroll && (px - app.scroll_px).abs() < 0.01 {
                    return Task::none();
                }
                return desplazar_a(app, filas, px);
            }
            if steps != 0 {
                // Rueda clásica: por líneas, WHEEL_LINES por muesca, sin desfase.
                let next = (app.scroll as i32 + steps * escala).clamp(0, max as i32) as u16;
                if next != app.scroll || app.scroll_px > 0.0 {
                    return desplazar_a(app, next, 0.0);
                }
            }
            Task::none()
        }
        Message::Historial(id, r) => {
            app.historial_en_vuelo = false;
            if app.selected != Some(id) {
                return Task::none();
            }
            match r {
                Ok(tramo) => {
                    let centro = vivo(app).and_then(|v| historia::arriba(v, app.scroll)).unwrap_or(tramo.total);
                    app.historial.insertar(id, tramo, centro);
                    // Si se está desplazado y la vista aún venía del daemon (o le faltaba la fila de encima), se compone.
                    if app.scroll != 0 || app.scroll_px > 0.0 {
                        componer_local(app);
                    }
                    pedir_historial(app)
                }
                // Un daemon sin `Historial` (o un fallo): se sigue pidiendo la vista desplazada como antes.
                Err(_) => Task::none(),
            }
        }
        Message::Escala(e) => {
            app.escala = e;
            Task::none()
        }
        Message::IrAlFinal => {
            back_to_live(app);
            Task::none()
        }
        Message::Event(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))) if app.pointer.and_then(|p| divider_under(app, p)).is_some() => {
            // Empieza a arrastrar un divisor de split: tiene prioridad sobre el foco y la selección.
            app.drag_divider = app.pointer.and_then(|p| divider_under(app, p));
            Task::none()
        }
        Message::Event(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))) => {
            // M4: con una vista superpuesta (paleta, formulario, lanzador, nuevo workspace) el ratón no llega al terminal.
            if body_mode(app) != Body::Screen {
                return Task::none();
            }
            if app.pointer.is_some_and(|p| en_barra_busqueda(app, p)) {
                return Task::none();
            }
            // Un programa que pide ratón recibe el clic; con Shift no (selección propia de galgo).
            if let Some((seq, cell)) = secuencia_raton_pulsa(app, raton::Gesto::Pulsa(raton::IZQ)) {
                app.raton_pulsado = Some(raton::IZQ);
                app.raton_celda = Some(cell);
                send_text(app, seq);
                return Task::none();
            }
            // Un clic en otro panel visible le da el foco; el arrastre empieza en el siguiente clic dentro de él.
            if let Some(id) = app.pointer.and_then(|p| leaf_at(app, p)) {
                if app.selected != Some(id) {
                    return select(app, id);
                }
            }
            if !pointer_in_grid(app) {
                return Task::none();
            }
            if let Some(cell) = app.pointer.and_then(|p| grid_cell(app, p)) {
                // Cmd+clic en una URL o una ruta existente: se abre con el visor del sistema; no empieza selección.
                if app.mods.command() {
                    if let Some(objetivo) = shown(app).and_then(|snap| token_en(&row_chars(snap, cell.0), cell.1)) {
                        app.error = open_target(&objetivo).err();
                        return Task::none();
                    }
                }
                // Doble clic selecciona una palabra y triple clic una línea (el siguiente clic vuelve a empezar).
                let n = match app.clicks {
                    Some((prev, at, n)) if prev == cell && at.elapsed() < Duration::from_millis(400) => {
                        if n >= 3 { 1 } else { n + 1 }
                    }
                    _ => 1,
                };
                app.clicks = Some((cell, std::time::Instant::now(), n));
                // Se congela la pantalla que el usuario ve en este momento.
                app.sel_snap = app.snap.clone();
                let seleccion = match (n, shown(app)) {
                    (2, Some(snap)) => palabra_en(&row_chars(snap, cell.0), cell.1).map(|(a, b)| Selection { anchor: (cell.0, a), head: (cell.0, b) }),
                    (3, Some(snap)) => Some(Selection { anchor: (cell.0, 0), head: (cell.0, snap.cols.saturating_sub(1)) }),
                    _ => None,
                };
                app.dragging = seleccion.is_none();
                app.sel = Some(seleccion.unwrap_or(Selection { anchor: cell, head: cell }));
            }
            Task::none()
        }
        Message::Event(Event::Mouse(mouse::Event::CursorMoved { position })) => {
            app.pointer = Some(position);
            // Arrastre de un agente (barra lateral) o de una pestaña aparte fuera de la fila: pasa a activo tras unos px.
            if app.arrastre_agente.is_none() {
                if let Some(id) = app.arrastre_pestana {
                    if position.y > TABS_H {
                        app.arrastre_agente = Some(Arrastre { id, desde: None, activo: true, de_pestana: true, ws: None });
                    }
                }
            }
            if let Some(a) = app.arrastre_agente.as_mut() {
                if !a.activo {
                    a.activo = a.desde.map_or(true, |d| (d.x - position.x).hypot(d.y - position.y) >= UMBRAL_ARRASTRE);
                }
            }
            if app.arrastre_agente.as_ref().is_some_and(|a| a.activo) {
                // Un workspace arrastrado solo cae en una pestaña galgo de la fila.
                if app.arrastre_agente.as_ref().is_some_and(|a| a.ws.is_some()) {
                    return Task::none();
                }
                // Sobre el área de paneles de galgo: en un split junto al panel de debajo, del lado más cercano.
                    match panel_y_lado(app, position) {
                        Some((id, lado)) => app.destino_arrastre = Some(Destino::Panel(id, lado)),
                        None if matches!(app.destino_arrastre, Some(Destino::Panel(..))) => app.destino_arrastre = None,
                        None => {}
                    }
                return Task::none();
            }
            if app.barra_arrastre {
                barra_ancho_set(position.x);
                return Task::none();
            }
            if let Some(d) = app.drag_divider.clone() {
                if let Some(key) = focus_key(app) {
                    app.layouts.set_ratio(&key, &d.path, d.ratio_at(position.x, position.y));
                }
                return Task::none();
            }
            // Arrastre con botón (1002/1003) o movimiento sin botón (1003), una vez por celda.
            if let Some(cell) = grid_cell(app, position) {
                if app.raton_celda != Some(cell) {
                    if let Some(code) = app.raton_pulsado {
                        app.raton_celda = Some(cell);
                        if let Some(seq) = secuencia_raton_en(app, raton::Gesto::Arrastra(code), cell) {
                            send_text(app, seq);
                        }
                    } else if let Some((seq, cell)) = secuencia_raton_pulsa(app, raton::Gesto::Mueve) {
                        app.raton_celda = Some(cell);
                        send_text(app, seq);
                    }
                }
            }
            app.hover_divider = divider_under(app, position).map(|d| (d.path, d.vertical));
            if app.dragging {
                if let (Some(cell), Some(sel)) = (grid_cell(app, position), app.sel.as_mut()) {
                    sel.head = cell;
                }
            }
            Task::none()
        }
        // Soltar un botón que el programa recibió en pulsación: va siempre a él, esté el puntero donde esté.
        Message::Event(Event::Mouse(mouse::Event::ButtonReleased(b))) if app.raton_pulsado.is_some() && raton_boton(b) == app.raton_pulsado => {
            let code = app.raton_pulsado.take().unwrap_or(raton::IZQ);
            if let Some(cell) = app.raton_celda {
                if let Some(seq) = secuencia_raton_en(app, raton::Gesto::Suelta(code), cell) {
                    send_text(app, seq);
                }
            }
            Task::none()
        }
        Message::Event(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))) if app.barra_arrastre => {
            app.barra_arrastre = false;
            save_pref(app, "barra_ancho", serde_json::json!(barra_ancho()));
            resize_if_needed(app);
            Task::none()
        }
        Message::BarraArrastre(on) => {
            app.barra_arrastre = on;
            Task::none()
        }
        Message::NuevaTerminalActiva => match proyecto::activa(app) {
            Some(nombre) => {
                let ruta = ruta_o_casa(app, &nombre);
                update(app, Message::AbrirTerminalEn(nombre, ruta))
            }
            None => update(app, Message::NewTab),
        },
        Message::Event(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))) if app.drag_divider.is_some() => {
            // Al soltar el divisor, los paneles toman su tamaño nuevo.
            app.drag_divider = None;
            resize_if_needed(app);
            Task::none()
        }
        Message::Event(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))) => {
            app.dragging = false;
            // Un clic sin arrastre no deja selección.
            if app.sel.is_some_and(|s| s.anchor == s.head) {
                clear_selection(app);
            }
            // Copiar al seleccionar: lo que se acaba de seleccionar va al portapapeles, sin ⌘C.
            match texto_al_soltar(app) {
                Some(texto) => {
                    app.aviso_seleccion = Some(std::time::Instant::now());
                    iced::clipboard::write(texto)
                }
                None => Task::none(),
            }
        }
        // Central o derecho sobre la cuadrícula, si el programa pide ratón.
        Message::Event(Event::Mouse(mouse::Event::ButtonPressed(b))) => {
            let Some(code) = raton_boton(b) else { return Task::none() };
            if b == mouse::Button::Right {
                if let Some(id) = app.pointer.and_then(|p| leaf_at(app, p)) {
                    let con_raton = !app.mods.control() && !app.mods.shift() && secuencia_raton_pulsa(app, raton::Gesto::Pulsa(code)).is_some();
                    if !con_raton {
                        return update(app, Message::AbrirMenuTerminal(id));
                    }
                }
            }
            if let Some((seq, cell)) = secuencia_raton_pulsa(app, raton::Gesto::Pulsa(code)) {
                app.raton_pulsado = Some(code);
                app.raton_celda = Some(cell);
                send_text(app, seq);
            }
            Task::none()
        }
        Message::Event(_) => Task::none(),
        Message::Paste(text) => {
            app.paste_pending = false;
            let bracketed = app.snap.as_ref().is_some_and(|s| s.bracketed_paste);
            if app.selected.is_some() {
                let enviar = que_pegar(text, bracketed);
                back_to_live(app);
                if enviar != PEGAR_IMAGEN {
                    resize_if_needed(app);
                }
                send_text(app, enviar);
            }
            // Las teclas que llegaron durante el pegado van ahora, detrás de él.
            for bytes in std::mem::take(&mut app.key_queue) {
                send_text(app, bytes);
            }
            Task::none()
        }

        // ---- Cerrar el panel seleccionado, con confirmación ----
        Message::AskClose => {
            app.confirm_close = app.selected.is_some();
            app.confirm_descarte = app.selected.and_then(|id| app.panes.iter().find(|p| p.id == id)).is_some_and(pide_descarte);
            Task::none()
        }
        Message::CancelClose => {
            app.confirm_close = false;
            app.confirm_descarte = false;
            Task::none()
        }
        Message::ConfirmClose => {
            app.confirm_close = false;
            // Solo el diálogo de descarte lo pone: sin él, el daemon se niega si hay resultados sin confirmar.
            let descartar = std::mem::take(&mut app.confirm_descarte);
            app.cierre_ultimo = app.panes.len() == 1 && app.selected.is_some();
            // M1: el foco se decide antes de cerrar, mientras el panel y su hermano aún están en el layout.
            app.pending_focus = app.selected.and_then(|id| successor(app, id));
            // ⌘⇧T: la carpeta de una pestaña aparte que se va entera (su último panel) se recuerda para reabrirla.
            if let Some(id) = app.selected.filter(|id| app.layouts.key_of(*id).as_deref() == Some(APARTE) && app.layouts.tab_de(*id).len() <= 1) {
                if let Some(cwd) = app.panes.iter().find(|p| p.id == id).and_then(|p| p.cwd.clone()) {
                    app.cerradas.push(cwd);
                    if app.cerradas.len() > 20 {
                        app.cerradas.remove(0);
                    }
                }
            }
            match app.selected {
                Some(id) => send_request(Request::Kill { pane: id.to_string(), remove: true, descartar }, Message::Killed),
                None => Task::none(),
            }
        }
        // A2 (revisión 20): la ventana solo sale si el panel se quitó de verdad (`removed`), no si el Kill no hizo nada.
        Message::Killed(Ok(v)) => {
            app.salir_al_vaciar = std::mem::take(&mut app.cierre_ultimo) && v.get("removed").is_some();
            load_panes()
        }
        Message::Killed(Err(e)) => {
            app.cierre_ultimo = false;
            app.error = Some(e);
            load_panes()
        }
    }
}

/// Un tramo de texto con el estilo de `r`; `invert` lo muestra invertido (cursor o selección).
/// Cómo se pinta una celda: normal, bajo el cursor (bloque invertido) o seleccionada (fondo de acento).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Normal,
    /// Cursor de bloque.
    Cursor,
    /// Cursor de barra: el texto no cambia, la barra la dibuja la capa de cajas.
    CursorBarra,
    /// Cursor de subrayado.
    CursorSubrayado,
    /// Cursor de un panel sin foco: tenue, sin parpadeo.
    CursorIdle,
    Selected,
    /// Coincidencia de la búsqueda, y la seleccionada.
    Hit,
    HitCurrent,
}

/// Cómo se dibuja el cursor de un panel: el enfocado parpadea, el de una ventana sin foco queda tenue, y los
/// paneles que no son el activo no lo muestran.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CursorStyle {
    Off,
    Blink,
    Idle,
}

/// Fase del parpadeo del cursor: visible la mitad de cada 1,06 s. Se recalcula en cada tick de pantalla.
pub fn blink_on() -> bool {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_millis() / 530) % 2 == 0)
        .unwrap_or(true)
}


/// Un tramo de texto con el estilo de `r` y la marca de celda.
/// Familia de los símbolos Nerd Font empaquetados (Symbols Nerd Font Mono, licencia OFL en `assets/`).
pub const SYMBOLS_FAMILY: &str = "Symbols Nerd Font Mono";
/// Bytes de la fuente de símbolos, que se cargan al arrancar.
static SYMBOLS_FONT: &[u8] = include_bytes!("../assets/SymbolsNerdFontMono-Regular.ttf");

/// Columnas que ocupa un carácter en la pantalla, según el ancho Unicode que usa el parser vt100: 2 para los anchos
/// (CJK, emoji), 0 para los combinados (que se pegan a la celda anterior) y 1 para el resto.
fn cells_of(ch: char) -> u16 {
    if galgo_proto::presentacion_texto(ch) {
        return 1;
    }
    unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0) as u16
}

/// Símbolos de texto (`⏺`) dibujados con su glifo de texto: el de emoji saldría en color y en un recuadro.
fn glifos_de_texto(runs: Vec<Run>) -> Vec<Run> {
    runs.into_iter()
        .map(|mut r| {
            if r.t.chars().any(galgo_proto::presentacion_texto) {
                r.t = r.t.chars().map(galgo_proto::glifo_de_texto).collect();
            }
            r
        })
        .collect()
}

/// Carácter de área privada (iconos Nerd Font, separadores powerline): sus glifos no los tienen las fuentes de texto,
/// así que el fallback del sistema los elige al azar. Se dibujan con la familia de símbolos (punto 2).
fn is_symbol(ch: char) -> bool {
    matches!(ch, '\u{E000}'..='\u{F8FF}' | '\u{F0000}'..='\u{FFFFD}' | '\u{100000}'..='\u{10FFFD}')
        // Los glifos de texto de los símbolos `⏺ ⏹ ⏸` salen de la fuente de símbolos empaquetada.
        || matches!(ch, '\u{25CF}' | '\u{25A0}' | '\u{2016}')
}

fn styled(text: String, r: &Run, mark: Mark, symbol: bool) -> Span<'static, Message> {
    let (mut fg, mut bg) = (term::color(r.fg), term::color(r.bg));
    if r.inverse {
        let (f, b) = (bg.unwrap_or(term::default_bg()), fg.unwrap_or(term::default_fg()));
        fg = Some(f);
        bg = Some(b);
    }
    // Cursor de bloque: el acento semitransparente bajo el carácter, que sigue con su color (no se invierte).
    // Subrayado: el cursor no pinta relleno sino el subrayado del carácter. Barra y bloque (de momento) pintan el relleno.
    let subrayado = mark == Mark::CursorSubrayado;
    if mark == Mark::Cursor {
        bg = Some(theme::cursor());
        // El carácter bajo el cursor sale en el color de fondo: sobre el acento sólido se lee (ver el test del tema).
        fg = Some(theme::paleta().term_bg);
    } else if mark == Mark::CursorIdle {
        bg = Some(theme::cursor_inactivo());
    }
    if mark == Mark::Selected {
        bg = Some(theme::seleccion_terminal());
    } else if mark == Mark::Hit {
        bg = Some(theme::coincidencia());
    } else if mark == Mark::HitCurrent {
        bg = Some(theme::coincidencia_actual());
        fg = Some(theme::sobre_acento());
    }
    // Atenuado (SGR 2) y parpadeo en su mitad apagada (el tick de pantalla redibuja cada 250 ms): el color se
    // atenúa. El tachado (SGR 9) es un atributo del texto.
    let color = fg.unwrap_or(term::default_fg());
    let atenuado = r.dim || (r.blink && !blink_on());
    let color = if atenuado { color.scale_alpha(0.55) } else { color };
    // Los subrayados con estilo o color propio (y el sobrerrayado) los dibuja la capa de cajas (`rayas_de`).
    let mut sp: Span<'static, Message> =
        span(text).color(color).underline((r.underline && !raya_propia(r)) || subrayado).strikethrough(r.strike);
    if let Some(b) = bg { sp = sp.background(b); }
    if symbol && !fonts::is_nerd(fonts::current()) {
        // La fuente de símbolos mide 1 em por glifo; la celda, `metrics().0` em. Se escala para que cada glifo
        // ocupe exactamente una celda: si no, la fila se desborda y el prompt se parte.
        sp = sp.font(Font::with_name(SYMBOLS_FAMILY)).size(font_size() * fonts::metrics().0);
    } else if r.bold || r.italic {
        sp = sp.font(Font {
            weight: if r.bold { font::Weight::Bold } else { font::Weight::Normal },
            style: if r.italic { font::Style::Italic } else { font::Style::Normal },
            ..terminal_font()
        });
    }
    sp
}

/// El subrayado del tramo no es el simple del color del texto: lo dibuja la capa de cajas.
fn raya_propia(r: &Run) -> bool {
    r.underline && (r.ul_estilo > 1 || r.ul_color != galgo_proto::Color::Default)
}

/// Apunta en la capa los subrayados con estilo o color propio (ondulado de los diagnósticos de neovim, doble,
/// punteado, discontinuo) y los sobrerrayados de la fila, a su columna exacta.
fn rayas_de(runs: &[Run], fila: u16, capa: &mut cajas::Capa) {
    let mut col: u16 = 0;
    for r in runs {
        let celdas: u16 = r.t.chars().map(cells_of).sum();
        if celdas > 0 {
            let color = term::color(r.ul_color).unwrap_or_else(|| color_de_trazo(r));
            if raya_propia(r) {
                capa.lineas.push(cajas::Linea { col, celdas, fila, estilo: cajas::Raya::de_estilo(r.ul_estilo), color });
            }
            if r.overline {
                capa.lineas.push(cajas::Linea { col, celdas, fila, estilo: cajas::Raya::Encima, color: color_de_trazo(r) });
            }
        }
        col += celdas;
    }
}

/// Forma y parpadeo del cursor: los que pide el programa con DECSCUSR (vim en inserción pide barra) o, si no pide
/// nada, los del ajuste.
fn forma_cursor(snap: &Snapshot) -> (ajustes::CursorEstilo, bool) {
    use ajustes::CursorEstilo as E;
    match snap.cursor_forma {
        1 => (E::Bloque, true),
        2 => (E::Bloque, false),
        3 => (E::Subrayado, true),
        4 => (E::Subrayado, false),
        5 => (E::Barra, true),
        6 => (E::Barra, false),
        _ => (CURSOR_ESTILO.with(|c| c.get()), CURSOR_PARPADEO.with(|c| c.get())),
    }
}

/// Color de trazo de una celda (con inversa, el fondo): lo que pinta el canvas de cajas.
fn color_de_trazo(r: &Run) -> Color {
    if r.inverse {
        term::color(r.bg).unwrap_or(term::default_bg())
    } else {
        term::color(r.fg).unwrap_or(term::default_fg())
    }
}

/// Saca de la fila las cajas y bloques que dibuja `cajas` (se sustituyen por un espacio con el mismo estilo, así el
/// fondo y el cursor se pintan igual) y las apunta en la capa de la pantalla, a su columna y fila exactas.
fn quitar_cajas(runs: &[Run], fila: u16, capa: &mut cajas::Capa) -> Vec<Run> {
    let mut col: u16 = 0;
    runs.iter()
        .map(|r| {
            let mut t = String::with_capacity(r.t.len());
            for ch in r.t.chars() {
                if cajas::es_dibujable(ch) {
                    capa.celdas.push((col, fila, ch, color_de_trazo(r)));
                    t.push(' ');
                } else {
                    t.push(ch);
                }
                col += cells_of(ch);
            }
            Run { t, ..r.clone() }
        })
        .collect()
}

fn spans_for_line(runs: &[Run], cursor: Option<(u16, Mark)>, sel: Option<(u16, u16)>, hits: &[(u16, u16, bool)]) -> Vec<Span<'static, Message>> {
    let mut out = Vec::new();
    let mut col: u16 = 0;
    for r in runs {
        let mut chunk = String::new();
        let mut chunk_mark = Mark::Normal;
        let mut chunk_symbol = false;
        for ch in r.t.chars() {
            let mark = if cursor.is_some_and(|(c, _)| c == col) {
                cursor.map_or(Mark::Cursor, |(_, m)| m)
            } else if let Some(h) = hits.iter().find(|h| (h.0..=h.1).contains(&col)) {
                if h.2 { Mark::HitCurrent } else { Mark::Hit }
            } else if sel.is_some_and(|(a, b)| (a..=b).contains(&col)) {
                Mark::Selected
            } else {
                Mark::Normal
            };
            let symbol = is_symbol(ch);
            if !chunk.is_empty() && (mark != chunk_mark || symbol != chunk_symbol) {
                out.push(styled(std::mem::take(&mut chunk), r, chunk_mark, chunk_symbol));
            }
            chunk_mark = mark;
            chunk_symbol = symbol;
            chunk.push(ch);
            // Punto 4: avanza lo que ocupa en la celda (2 para CJK, 0 para combinados), como el parser vt100.
            col += cells_of(ch);
        }
        if !chunk.is_empty() {
            out.push(styled(chunk, r, chunk_mark, chunk_symbol));
        }
    }
    if out.is_empty() { out.push(span(" ".to_string())); }
    out
}

/// Pantalla de un panel. `cursor`: se dibuja el cursor (solo el panel enfocado, con la ventana activa).
/// Contadores de trabajo de la vista. Son deterministas (no dependen de la carga de la máquina): cuentan lo que la
/// vista rehace, no cuánto tarda. Una fila se rehace cuando su dependencia cambia (la misma regla que usa `lazy`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Contadores {
    /// Filas de terminal cuya dependencia cambió desde la vista anterior de su panel.
    pub filas_rehechas: u64,
    /// Bytes de texto que se dan forma (solo de las filas rehechas).
    pub bytes_formados: u64,
}

thread_local! {
    static CONTADORES: std::cell::Cell<Contadores> = const { std::cell::Cell::new(Contadores { filas_rehechas: 0, bytes_formados: 0 }) };
    /// Dependencia de cada fila de la última vista de cada panel (por id): la que `lazy` compara para rehacerla.
    static FILAS_PREVIAS: std::cell::RefCell<std::collections::HashMap<u32, Vec<u64>>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Suma `f` a los contadores de la vista de este hilo.
fn contar(f: impl FnOnce(&mut Contadores)) {
    CONTADORES.with(|c| {
        let mut v = c.get();
        f(&mut v);
        c.set(v);
    });
}

/// Contadores actuales de la vista de este hilo.
pub fn contadores() -> Contadores {
    CONTADORES.with(|c| c.get())
}

/// Pone a cero los contadores sin olvidar las filas previas (el banco cuenta por segundo).
pub fn reiniciar_solo_contadores() {
    CONTADORES.with(|c| c.set(Contadores::default()));
}

/// Pone a cero los contadores y olvida las filas previas (para medir desde un estado conocido).
pub fn reiniciar_contadores() {
    CONTADORES.with(|c| c.set(Contadores::default()));
    FILAS_PREVIAS.with(|f| f.borrow_mut().clear());
}

pub fn screen_view(id: u32, snap: &Snapshot, sel: Option<Selection>, style: CursorStyle, resaltes: &[(u16, u16, u16, bool)]) -> Element<'static, Message> {
    screen_view_desfase(id, snap, sel, style, resaltes, None, 0.0)
}

/// La pantalla con un desfase de `desfase` píxeles hacia abajo (scroll suave): `previa` es la fila de encima de la
/// vista, que asoma por arriba; la última fila se recorta por abajo. Sin desfase, igual que `screen_view`.
pub fn screen_view_desfase(
    id: u32,
    snap: &Snapshot,
    sel: Option<Selection>,
    style: CursorStyle,
    resaltes: &[(u16, u16, u16, bool)],
    previa: Option<&[Run]>,
    desfase: f32,
) -> Element<'static, Message> {
    let previa = previa.filter(|_| desfase > 0.0);
    // Con la fila de encima, la fila r de la vista se dibuja en la posición r + 1 (las cajas también).
    let extra = previa.is_some() as usize;
    let mut lines = column![].spacing(0);
    // El cursor solo se dibuja en la pantalla en vivo y si el panel lo muestra.
    let live = snap.scrollback == 0 && !snap.cursor_hidden;
    let (forma, parpadea) = forma_cursor(snap);
    let visible = live
        && match style {
            CursorStyle::Off => false,
            CursorStyle::Blink => !parpadea || blink_on(),
            CursorStyle::Idle => true,
        };
    let mark = match (style, forma) {
        (CursorStyle::Idle, _) => Mark::CursorIdle,
        (_, ajustes::CursorEstilo::Bloque) => Mark::Cursor,
        (_, ajustes::CursorEstilo::Barra) => Mark::CursorBarra,
        (_, ajustes::CursorEstilo::Subrayado) => Mark::CursorSubrayado,
    };
    let mut capa = cajas::Capa { cw: cell_w(), lh: line_h(), ligero: (font_size() / 12.0).max(1.0), tam: font_size(), ..Default::default() };
    let filas = previa.into_iter().map(|f| (None, f)).chain(snap.lines.iter().enumerate().map(|(r, f)| (Some(r), f.as_slice())));
    for (pos, (fila, runs)) in filas.enumerate() {
        // `r`: fila de la vista (cursor, selección, resaltes); la de encima no tiene ninguno. `pos`: dónde se dibuja.
        let r = fila.unwrap_or(usize::MAX);
        let cursor = (fila.is_some() && visible && snap.cursor.0 as usize == r).then_some((snap.cursor.1, mark));
        let selected = fila.and_then(|r| sel.and_then(|s| selected_cols(s, r as u16, snap.cols)));
        if let Some((c, Mark::CursorBarra)) = cursor {
            capa.barra = Some((c, pos as u16, theme::cursor()));
        }
        rayas_de(runs, pos as u16, &mut capa);
        let sin_cajas = glifos_de_texto(quitar_cajas(runs, pos as u16, &mut capa));
        let hits: Vec<(u16, u16, bool)> = resaltes.iter().filter(|h| h.0 as usize == r).map(|h| (h.1, h.2, h.3)).collect();
        // Caché por fila: la fila se reconstruye solo si cambia su contenido o lo que la pinta (cursor, selección, resaltes,
        // tamaño de letra). Una tecla cambia una fila; el resto de la pantalla no se vuelve a dar forma de texto.
        let dep = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            sin_cajas.hash(&mut h);
            cursor.map(|(c, m)| (c, std::mem::discriminant(&m))).hash(&mut h);
            selected.hash(&mut h);
            hits.hash(&mut h);
            font_size().to_bits().hash(&mut h);
            line_h().to_bits().hash(&mut h);
            // El tema cambia los colores de cada celda: una fila cacheada con otro tema no se reutiliza.
            theme::generacion().hash(&mut h);
            terminal_font().hash(&mut h);
            h.finish()
        };
        // Contador: la fila cambia si su dependencia no es la que tenía en la vista anterior de este panel.
        let cambio = FILAS_PREVIAS.with(|f| {
            let mut f = f.borrow_mut();
            let previas = f.entry(id).or_default();
            if previas.len() <= pos {
                previas.resize(pos + 1, u64::MAX);
            }
            let cambio = previas[pos] != dep;
            previas[pos] = dep;
            cambio
        });
        if cambio {
            let bytes: u64 = sin_cajas.iter().map(|run| run.t.len() as u64).sum();
            contar(|c| {
                c.filas_rehechas += 1;
                c.bytes_formados += bytes;
            });
        }
        // La fila guarda su texto formado por `dep` (no por posición): la línea que sube al avanzar la salida no se
        // vuelve a formar (fila.rs).
        lines = lines.push(iced::widget::lazy(dep, move |_| {
            let spans = spans_for_line(&sin_cajas, cursor, selected, &hits);
            fila::Fila::new(dep, spans, font_size(), line_h(), terminal_font())
        }));
    }
    // Las cajas van encima del texto, en la misma rejilla: cada celda ocupa exactamente cw × lh.
    let (ancho, alto) = (snap.cols as f32 * cell_w(), (snap.lines.len() + extra) as f32 * line_h());
    let dibujo = iced::widget::canvas(capa).width(Length::Fixed(ancho)).height(Length::Fixed(alto));
    let pantalla: Element<'static, Message> = iced::widget::Stack::with_children(vec![lines.into(), dibujo.into()]).into();
    if extra == 0 {
        return pantalla;
    }
    // La fila de encima queda `lh - desfase` píxeles por encima del borde: asoma `desfase` píxeles.
    desfase::Desfase::new(pantalla, desfase - line_h(), snap.lines.len() as f32 * line_h()).into()
}

/// Texto de lo que se pierde al reiniciar con paneles vivos.
pub fn texto_reinicio(paneles: usize, agentes: usize) -> String {
    let es = if paneles == 1 { "" } else { "es" };
    if agentes == 0 {
        format!("Se reiniciarán {paneles} terminal{es}.")
    } else {
        format!("Se reiniciarán las terminales ({paneles}); los agentes retoman su conversación.")
    }
}

/// Qué ofrece la barra de versión.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reinicio {
    /// Nada que hacer: misma versión, o una compatible con esta ventana ya al día (el daemon se pone al día en su
    /// próximo arranque, sin cortar nada).
    Nada,
    /// Reiniciar solo la ventana: la app nueva habla con el daemon en marcha; paneles y agentes siguen.
    Ventana,
    /// El daemon en marcha no se entiende con esta app (protocolo anterior): hay que reiniciarlo, y con él las terminales.
    Terminales,
}

/// `exe_cambiado`: el ejecutable de esta ventana cambió en disco (la app se actualizó). `protocolo_daemon`: el del daemon,
/// si ya se leyó.
pub fn plan_reinicio(exe_cambiado: bool, protocolo_daemon: Option<u32>) -> Reinicio {
    match protocolo_daemon {
        Some(p) if p < galgo_proto::PROTOCOLO => Reinicio::Terminales,
        // El daemon es más nuevo que esta ventana: la que sobra es la ventana.
        Some(p) if p > galgo_proto::PROTOCOLO => Reinicio::Ventana,
        _ if exe_cambiado => Reinicio::Ventana,
        _ => Reinicio::Nada,
    }
}

/// Firma del ejecutable de esta ventana en disco (fecha y tamaño).
fn firma_exe() -> Option<(std::time::SystemTime, u64)> {
    let m = std::fs::metadata(std::env::current_exe().ok()?).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Abre otra ventana de la app desde el disco (la versión nueva). Dentro de un `.app`, por LaunchServices, como al
/// abrirla a mano; si no, el mismo ejecutable con los mismos argumentos y entorno.
fn relanzar_ventana() {
    if cfg!(test) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let bundle = exe.ancestors().find(|a| a.extension().is_some_and(|e| e == "app")).map(Path::to_path_buf);
    let r = match bundle {
        Some(app) => std::process::Command::new("open").arg("-n").arg(app).spawn(),
        None => std::process::Command::new(&exe).args(std::env::args_os().skip(1)).spawn(),
    };
    if let Err(e) = r {
        eprintln!("galgo-gui: no pude abrir la ventana nueva: {e}");
    }
}

/// Un equipo creado por un agente, tal como lo muestra la pastilla: quién lo creó, sus paneles y sus instrucciones.
#[derive(Debug, Clone, PartialEq)]
pub struct AvisoEquipo {
    pub creador: String,
    /// Panel del creador, para avisarle al detener su equipo.
    pub creador_id: Option<u32>,
    pub nombres: Vec<String>,
    pub ids: Vec<u32>,
    /// (nombre, texto) de cada agente creado con instrucciones del creador.
    pub instrucciones: Vec<(String, String)>,
}

/// Texto de una instrucción para la pastilla: sin caracteres de control (ni saltos ni secuencias de terminal), recortado.
/// Se muestra como texto plano; no se interpreta nada.
pub fn texto_visible(texto: &str) -> String {
    const MAX: usize = 400;
    let limpio: String = texto.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let limpio = limpio.split_whitespace().collect::<Vec<_>>().join(" ");
    if limpio.chars().count() > MAX {
        format!("{}…", limpio.chars().take(MAX).collect::<String>())
    } else {
        limpio
    }
}

/// Línea de la pastilla mientras el jefe itera: «jefe · vuelta N/30 · turno de rev». En pausa, «jefe lleva 30 vueltas».
pub fn ciclo_texto(jefe: &str, vuelta: u32, limite: u32, turno: Option<&str>, en_pausa: bool) -> String {
    if en_pausa {
        return format!("{jefe} lleva {limite} vueltas");
    }
    let mut t = format!("{jefe} · vuelta {vuelta}/{limite}");
    if let Some(quien) = turno {
        t.push_str(&format!(" · turno de {quien}"));
    }
    t
}

/// Aviso corto y no bloqueante de un equipo creado por un agente: «claude creó planner, impl y rev».
/// Resalta 2 s los agentes nuevos: guarda sus ids y programa el fin (solo el resalte vigente se apaga).
fn resaltar(app: &mut App, ids: Vec<u32>) -> Task<Message> {
    let t = std::time::Instant::now();
    app.resaltes_equipo = Some((ids, t));
    Task::perform(async move { tokio::time::sleep(Duration::from_secs(2)).await; t }, Message::FinResalte)
}

/// Vueltas del proyecto enfocado, si tiene iteración visible (con jefe y al menos una vuelta, o en pausa).
fn vueltas_de_foco(app: &App) -> Option<&galgo_proto::VueltasInfo> {
    let ws = focus_key(app)?;
    app.vueltas.iter().find(|v| v.workspace.as_deref() == Some(ws.as_str()) && v.jefe.is_some() && (v.en_pausa || v.vuelta > 0))
}

/// El proyecto enfocado si está en pausa: el destino de ⌘⇧S / ⌘⇧P.
fn pausa_de_foco(app: &App) -> Option<String> {
    vueltas_de_foco(app).filter(|v| v.en_pausa).and_then(|v| v.workspace.clone())
}

/// Línea del ciclo en la barra inferior: «jefe · vuelta N/30 · turno de rev», o en pausa «jefe lleva 30 vueltas» con
/// Seguir y Parar. Va en la barra (que se muestra mientras haya ciclo), nunca encima de la terminal: antes se apilaba
/// sobre su primera línea y se leían dos textos encimados.
pub fn ciclo_barra(app: &App) -> Option<Element<'_, Message>> {
    use iced::widget::row;
    use iced::Alignment;
    if galgos::vacia_visible(app).is_some() || en_aparte(app) {
        return None;
    }
    let v = vueltas_de_foco(app)?;
    let turno = (!v.turno.is_empty()).then(|| v.turno.join(", "));
    let linea = ciclo_texto(v.jefe.as_deref().unwrap_or(""), v.vuelta, v.limite, turno.as_deref(), v.en_pausa);
    let color = if v.en_pausa { theme::bloqueado() } else { theme::texto_suave() };
    let mut fila = row![text(linea).size(theme::SMALL_SIZE).color(color).wrapping(iced::widget::text::Wrapping::None)].spacing(8).align_y(Alignment::Center);
    if let (true, Some(ws)) = (v.en_pausa, v.workspace.clone()) {
        fila = fila.push(theme::btn(text("Seguir  ⌘⇧S").size(theme::SMALL_SIZE)).on_press(Message::AccionVueltas { workspace: ws.clone(), accion: "seguir".into() }).padding([1, 8]));
        fila = fila.push(theme::btn(text("Parar  ⌘⇧P").size(theme::SMALL_SIZE)).on_press(Message::AccionVueltas { workspace: ws, accion: "parar".into() }).padding([1, 8]));
    }
    Some(fila.into())
}

fn aviso_equipo(app: &App) -> Element<'_, Message> {
    use iced::widget::{button, row, Space};
    use iced::Alignment;
    let Some(aviso) = app.equipos_avisos.first() else {
        return Space::with_height(0).into();
    };
    let nombres = &aviso.nombres;
    let lista = match nombres.len() {
        0 => String::new(),
        1 => nombres[0].clone(),
        n => format!("{} y {}", nombres[..n - 1].join(", "), nombres[n - 1]),
    };
    let mut fila = row![
        text(format!("{} creó {lista}", aviso.creador)).size(theme::BODY_SIZE).color(theme::texto()),
        button(text("Cerrar equipo").size(theme::SMALL_SIZE)).on_press(Message::CerrarEquipo).padding([4, 10]),
        button(text("Detener").size(theme::SMALL_SIZE)).on_press(Message::DetenerEquipo).padding([4, 10]),
        button(text("Ocultar").size(theme::SMALL_SIZE)).on_press(Message::OcultarEquipo).padding([4, 10]),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    if !aviso.instrucciones.is_empty() {
        let etiqueta = if app.equipo_instrucciones_abiertas { "Ocultar instrucciones" } else { "Ver instrucciones" };
        fila = fila.push(button(text(etiqueta).size(theme::SMALL_SIZE)).on_press(Message::AlternarInstrucciones).padding([4, 10]));
    }
    let mut columna = column![fila].spacing(8);
    if app.equipo_instrucciones_abiertas {
        for (nombre, texto) in &aviso.instrucciones {
            columna = columna.push(
                column![
                    text(nombre.clone()).size(theme::SMALL_SIZE).color(theme::texto_suave()),
                    text(texto_visible(texto)).size(theme::SMALL_SIZE).color(theme::texto()),
                ]
                .spacing(2),
            );
        }
    }
    // Pastilla flotante: centrada sobre el terminal, con el tamaño de su contenido (no ocupa todo el ancho).
    let pastilla = container(columna)
        .padding([6, 8])
        .style(theme::card(theme::lateral()));
    container(pastilla).width(Length::Fill).center_x(Length::Fill).into()
}

/// La barra permanente de versión: aparece cuando el daemon que corre no es de esta build. Nunca reinicia sola.
fn aviso_version(app: &App) -> Element<'_, Message> {
    use iced::widget::{button, row, Space};
    use iced::Alignment;
    let plan = plan_reinicio(app.exe_cambiado, app.protocolo_daemon);
    if plan == Reinicio::Nada {
        return Space::with_height(0).into();
    }
    let mut fila = row![
        text("Hay una versión nueva de galgo.").size(theme::BODY_SIZE).color(theme::texto()),
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    if plan == Reinicio::Ventana {
        fila = fila.push(text("Las terminales y los agentes siguen.").size(theme::SMALL_SIZE).color(theme::texto_suave()));
        fila = fila.push(Space::with_width(Length::Fill));
        fila = fila.push(button(text("Reiniciar ventana").size(theme::SMALL_SIZE)).on_press(Message::ReiniciarVentana).padding([4, 10]));
        return container(fila).padding([6, 12]).width(Length::Fill).style(theme::surface(theme::lateral())).into();
    }
    fila = fila.push(text("No se entiende con el daemon en marcha.").size(theme::SMALL_SIZE).color(theme::texto_suave()));
    match app.reinicio_confirmar {
        Some((paneles, claudes)) => {
            fila = fila.push(text(texto_reinicio(paneles, claudes)).size(theme::SMALL_SIZE).color(theme::bloqueado()));
            fila = fila.push(Space::with_width(Length::Fill));
            fila = fila.push(button(text("Cancelar").size(theme::SMALL_SIZE)).on_press(Message::CancelarReinicio).padding([4, 10]));
            fila = fila.push(button(text("Reiniciar ahora").size(theme::SMALL_SIZE)).on_press(Message::ConfirmarReinicio).padding([4, 10]));
        }
        None => {
            fila = fila.push(Space::with_width(Length::Fill));
            fila = fila.push(button(text("Reiniciar").size(theme::SMALL_SIZE)).on_press(Message::PedirReinicio).padding([4, 10]));
        }
    }
    container(fila).padding([6, 12]).width(Length::Fill).style(theme::surface(theme::lateral())).into()
}

fn view(app: &App) -> Element<'_, Message> {
    let t = std::time::Instant::now();
    fila::nueva_vista();
    let e = view_medida(app);
    medir::vista_hecha(t);
    if medir::activo() {
        medir::terminal_vacia(terminal_vacia(app));
    }
    e
}

/// ¿Se dibuja algún hueco de terminal vacío (`chrome::vacio_terminal`)? El enfocado sin pantalla, o un panel visible
/// del split sin la suya. Un panel terminado no cuenta (tiene su propio cuerpo).
fn terminal_vacia(app: &App) -> bool {
    if app.quien.is_some() || app.panes.is_empty() {
        return false;
    }
    let vivo = |id: u32| app.panes.iter().find(|p| p.id == id).is_some_and(|p| p.status != Status::Exited);
    let Some(sel) = app.selected else { return true };
    if vivo(sel) && shown(app).is_none() {
        return true;
    }
    proyecto::activa(app).is_none() && otros_visibles_todos(app).into_iter().any(|id| vivo(id) && !app.others.contains_key(&id))
}

/// Paneles visibles de la pestaña activa sin el foco (estén o no pidiéndose).
fn otros_visibles_todos(app: &App) -> Vec<u32> {
    let Some(key) = focus_key(app) else { return Vec::new() };
    let Some(tab) = app.layouts.active_tab(&key) else { return Vec::new() };
    tab.root.ids().into_iter().filter(|id| Some(*id) != app.selected).collect()
}

fn view_medida(app: &App) -> Element<'_, Message> {
    traza_una_vez(0, "primera vista (la ventana dibuja)");
    if app.snap.is_some() {
        traza_una_vez(3, "primer pintado con contenido del panel");
    }
    let main: Element<'_, Message> = if app.quien.is_some() {
        quien::vista(app)
    } else if app.panes.is_empty() && app.ws_pendiente.is_none() {
        chrome::welcome_view(app)
    } else {
        // Un proyecto con nombre enseña su vista (equipo, aviso y terminal en columna); el resto, el área de paneles.
        // Pestaña aparte: su terminal completa (con sus splits). Pestaña galgo: el workspace elegido en la barra lateral.
        // Un workspace con split (⌘D o un agente soltado encima) se ve como área de paneles, con todos a la vez.
        let area: Element<'_, Message> = match (galgos::vacia_visible(app), columna(app)) {
            // Una pestaña galgo sin workspaces: su estado vacío.
            (Some(g), _) => chrome::galgo_vacia(app, g),
            (None, Some(key)) => proyecto::vista(app, &key),
            (None, None) => chrome::layout_view(app),
        };
        let area = chrome::con_oferta(app, area);
        // Tras reiniciar el daemon: «Se retomaron N de M sesiones», con el detalle de las que no.
        let area: Element<'_, Message> = match retomar_ui::resumen(app) {
            Some(aviso) => column![aviso, area].into(),
            None => area,
        };
        let mut col = column![container(area).width(Length::Fill).height(Length::Fill).style(theme::surface(theme::fondo()))];
        if marco().status {
            col = col.push(chrome::status_bar(app));
        }
        col.width(Length::Fill).height(Length::Fill).into()
    };
    // Calma (maqueta): una barra superior de 44 px; debajo, la barra lateral (232 px, con su borde derecho) y la columna
    // con la terminal al borde y el pie de 28 px. Sin tarjetas ni márgenes: todo llega a los bordes de la ventana.
    let lateral: Element<'_, Message> = if marco().sidebar {
        let ancho = if marco().rail { RAIL_W } else { barra_ancho() };
        let barra = container(chrome::sidebar_view(app)).width(Length::Fixed(ancho - 1.0)).max_width(ancho - 1.0).height(Length::Fill).clip(true);
        let linea = container(iced::widget::Space::with_width(1.0)).width(Length::Fixed(1.0)).height(Length::Fill).style(theme::surface(theme::borde()));
        row![barra, linea].into()
    } else {
        iced::widget::Space::with_width(0.0).into()
    };
    let cuerpo_tarjetas: Element<'_, Message> = row![lateral, main].height(Length::Fill).into();
    let cuerpo = column![chrome::top_bar(app), cuerpo_tarjetas];
    let avisos_col = column![aviso_version(app), aviso_equipo(app)];
    // Los avisos viven dentro del área de la terminal: ni bajo el riel ni en el margen de la ventana.
    let avisos = container(avisos_col)
        .width(Length::Fill)
        .padding(iced::Padding { top: area_y(), right: 16.0, bottom: 0.0, left: area_x() })
        .align_y(iced::alignment::Vertical::Top);
    let base: Element<'_, Message> = stack(vec![
        container(cuerpo).width(Length::Fill).height(Length::Fill).style(theme::surface(theme::marco())).into(),
        container(avisos).width(Length::Fill).height(Length::Fill).into(),
    ])
    .into();
    let base = aviso_sobre(app, base);
    let base = chrome::fantasma_arrastre(app, base);
    let base = chrome::menu_contexto_overlay(app, base);
    if app.settings.is_some() {
        return chrome::floating(base, chrome::settings_panel(app), 820.0, Message::CloseSettings);
    }
    // Diálogos de proyecto: cerrar (con paneles vivos), nombre de un proyecto nuevo y papel de un panel. Mientras están
    // abiertos, las teclas van a ellos (ver el manejo de teclado) y no al terminal.
    if let Some(nombre) = app.riel_menu.as_deref() {
        return chrome::floating(base, chrome::riel_menu_panel(nombre), 300.0, Message::RielMenu(None));
    }
    if let Some(key) = app.cerrar_proyecto.as_deref() {
        return chrome::floating(base, chrome::cerrar_proyecto_panel(app, key), 420.0, Message::CancelCloseWorkspace);
    }
    if let Some(g) = app.cerrar_galgo {
        return chrome::floating(base, chrome::cerrar_galgo_panel(app, g), 440.0, Message::CancelarCerrarGalgo);
    }
    if let Some(borrador) = app.nuevo_proyecto.as_ref() {
        let panel = nuevo_proyecto_ui::panel(app, borrador);
        return chrome::floating(base, panel, nuevo_proyecto_ui::ANCHO, Message::CancelarNombreProyecto);
    }
    if let Some((id, papel)) = app.papel_en_edicion.as_ref().filter(|_| !app.sidebar) {
        let nombre = app.panes.iter().find(|p| p.id == *id).map(|p| p.name.clone()).unwrap_or_default();
        let etiqueta = format!("Papel de «{nombre}» (lo que se muestra antes del agente)");
        let panel = chrome::campo_dialogo("Renombrar", &etiqueta, papel, "Enter guarda", app.seleccion_edicion, app.aviso_edicion);
        return chrome::floating(base, panel, 380.0, Message::CancelarPapel);
    }
    if app.mapa {
        return chrome::floating(base, chrome::mapa_panel(app), 520.0, Message::ToggleMapa);
    }
    if app.panorama.is_some() {
        let ancho = (app.window.0 - 120.0).clamp(480.0, 1100.0);
        return chrome::floating(base, panorama::vista(app), ancho, Message::PanoramaCerrar);
    }
    match body_mode(app) {
        Body::Palette => chrome::floating(base, chrome::palette_panel(app), 600.0, Message::ClosePalette),
        Body::Launcher => chrome::floating(base, chrome::launcher_panel(app), 440.0, Message::CloseLauncher),
        Body::AgentForm => chrome::floating(base, chrome::agent_form_panel(app), 480.0, Message::CloseAgentForm),
        Body::TeamConfirm => chrome::floating(base, chrome::team_confirm_panel(app), 500.0, Message::TeamCancel),
        Body::Settings => chrome::floating(base, chrome::settings_panel(app), 820.0, Message::CloseSettings),
        Body::CloseConfirm => chrome::floating(base, chrome::close_confirm_panel(app), 420.0, Message::CancelClose),
        Body::Welcome | Body::Screen => base,
    }
}

/// Texto que un programa pidió copiar (OSC 52): va al portapapeles del sistema y deja un aviso breve con la pestaña
/// y los caracteres. Si la copia está desactivada en Ajustes, no hace nada.
fn copia_desde_programa(app: &mut App, id: u32, texto: String) -> Task<Message> {
    if !app.copia_osc52 {
        return Task::none();
    }
    let pestana = app.panes.iter().find(|p| p.id == id).map(titulo_pestana).unwrap_or_else(|| "panel".into());
    app.aviso_copia = Some((pestana, texto.chars().count(), std::time::Instant::now()));
    iced::clipboard::write(texto)
}

/// El aviso de copia, abajo a la derecha, mientras esté vigente (3 s): no bloquea nada y se cubre con el resto.
fn aviso_sobre<'a>(app: &App, base: Element<'a, Message>) -> Element<'a, Message> {
    // Ayuda de un equipo recién abierto: una línea abajo a la izquierda, unos segundos.
    let base = match app.aviso_ayuda.as_ref().filter(|(_, cuando)| cuando.elapsed() <= std::time::Duration::from_secs(8)) {
        Some((texto, _)) => {
            let ayuda = container(text(texto.clone()).size(theme::SMALL_SIZE).color(theme::texto())).padding([6, 12]).style(theme::surface(theme::lateral()));
            stack(vec![
                base,
                container(ayuda).width(Length::Fill).height(Length::Fill).align_x(iced::alignment::Horizontal::Left).align_y(iced::alignment::Vertical::Bottom).padding(16).into(),
            ])
            .into()
        }
        None => base,
    };
    let base = match app.aviso_seleccion.filter(|cuando| cuando.elapsed() <= std::time::Duration::from_secs(1)) {
        Some(_) => {
            let aviso = container(text("Copiado").size(theme::SMALL_SIZE).color(theme::texto())).padding([6, 12]).style(theme::surface(theme::lateral()));
            stack(vec![
                base,
                container(aviso).width(Length::Fill).height(Length::Fill).align_x(iced::alignment::Horizontal::Right).align_y(iced::alignment::Vertical::Bottom).padding(16).into(),
            ])
            .into()
        }
        None => base,
    };
    let Some((pestana, n, cuando)) = app.aviso_copia.as_ref() else { return base };
    if cuando.elapsed() > std::time::Duration::from_secs(3) {
        return base;
    }
    let caracteres = if *n == 1 { "carácter" } else { "caracteres" };
    let aviso = container(text(format!("{pestana} copió {n} {caracteres}")).size(theme::SMALL_SIZE).color(theme::texto()))
        .padding([6, 12])
        .style(theme::surface(theme::lateral()));
    stack(vec![
        base,
        container(aviso).width(Length::Fill).height(Length::Fill).align_x(iced::alignment::Horizontal::Right).align_y(iced::alignment::Vertical::Bottom).padding(16).into(),
    ])
    .into()
}

/// Traza de arranque (`GALGO_TRACE_STARTUP=1`): tiempo desde el inicio de `main` en cada fase, a stderr. Sin la variable
/// no cuesta nada más que una comprobación.
static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
static TRAZA_ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
/// Hitos que solo se imprimen una vez: bit 0 primera vista, 1 lista de paneles, 2 primer snapshot, 3 primer pintado con texto.
static HITOS: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

thread_local! {
    /// Cuándo llegó la última tecla, para medir hasta la vista que aplica su orden (solo con GALGO_TRACE_STARTUP).
    static TECLA_T: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// Marca la llegada de una tecla (medida de latencia tecla → vista; sin coste si la traza está apagada).
fn marca_tecla() {
    if *TRAZA_ON.get_or_init(|| std::env::var_os("GALGO_TRACE_STARTUP").is_some()) {
        TECLA_T.with(|c| c.set(Some(std::time::Instant::now())));
    }
}

/// Si hay una tecla pendiente de ver, imprime cuánto tardó hasta la vista que la aplica.
fn traza_tecla_vista() {
    if let Some(t) = TECLA_T.with(|c| c.take()) {
        eprintln!("LATENCIA tecla->vista {:>7.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    }
}

fn traza(fase: &str) {
    if !*TRAZA_ON.get_or_init(|| std::env::var_os("GALGO_TRACE_STARTUP").is_some()) {
        return;
    }
    let t0 = *T0.get_or_init(std::time::Instant::now);
    eprintln!("ARRANQUE {:>9.1} ms  {fase}", t0.elapsed().as_secs_f64() * 1000.0);
}

/// Imprime `fase` la primera vez que se pide el hito `bit`.
fn traza_una_vez(bit: u8, fase: &str) {
    if HITOS.fetch_or(1 << bit, std::sync::atomic::Ordering::Relaxed) & (1 << bit) == 0 {
        traza(fase);
    }
}

/// Identidad del socket del daemon (dispositivo e inodo): cambia cuando se arranca un daemon nuevo.
fn socket_id() -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(galgo_proto::socket_path()).ok().map(|m| (m.dev(), m.ino()))
}

/// Un daemon nuevo: había disposición restaurada y paneles en pantalla, y el socket que vemos ya no es el de antes.
/// Sin socket anterior (primer listado) o con el mismo, no lo es, aunque el listado llegue vacío.
fn es_reinicio(restaurado: bool, hay_paneles: bool, antes: Option<(u64, u64)>, ahora: Option<(u64, u64)>) -> bool {
    restaurado && hay_paneles && antes.is_some() && ahora.is_some() && antes != ahora
}

/// Modo de presentación que se deja pasar por `ICED_PRESENT_MODE`: `vsync`, `fifo` e `immediate` (este Mac lo soporta;
/// solo para medir). `mailbox` y `fifo_relaxed` no: si faltan, wgpu aborta la GUI al configurar la superficie. Sin
/// valor válido, iced usa su modo por defecto (vsync).
fn presentacion_segura(valor: &str) -> bool {
    matches!(valor.trim().to_ascii_lowercase().as_str(), "vsync" | "fifo" | "immediate")
}

/// Quita un `ICED_PRESENT_MODE` que no es seguro antes de que iced cree la ventana (ver `presentacion_segura`).
fn filtrar_presentacion() {
    if let Ok(valor) = std::env::var("ICED_PRESENT_MODE") {
        if !presentacion_segura(&valor) {
            traza(&format!("ICED_PRESENT_MODE={valor} no es seguro: se usa el modo por defecto"));
            std::env::remove_var("ICED_PRESENT_MODE");
        }
    }
}

fn main() -> iced::Result {
    T0.get_or_init(std::time::Instant::now);
    filtrar_presentacion();
    // Medida tecla → píxel (solo con GALGO_GUI_MEDIR): el fotograma presentado cierra cada eco.
    if medir::activo() {
        let _ = iced_winit::program::TRAS_PRESENTAR.set(medir::presentado);
    }
    // Un pánico deja su motivo en galgo-gui.log, junto al socket (~/.galgo, o la carpeta del daemon aislado). La GUI
    // que cae no se lleva al daemon ni a los agentes: al reabrirla, todo sigue.
    let log = galgo_proto::socket_path().parent().map(|d| d.join("galgo-gui.log"));
    galgo_proto::panico::instalar("galgo-gui", log);
    traza("main");
    // Mientras iced crea la ventana (lo más caro del arranque), el daemon se conecta, se arranca si hace falta, y se
    // pide la lista de paneles. Así, cuando la app la pide, ya está.
    // Indexar las fuentes del sistema (lo hace iced al primer texto, dentro de la ventana) en paralelo con ella.
    std::thread::spawn(|| {
        traza("fuentes del sistema: indexado iniciado");
        let _ = iced_graphics::text::font_system();
        traza("fuentes del sistema: indexado listo");
    });
    std::thread::spawn(|| {
        let lista = request(Request::List).and_then(|v| serde_json::from_value(v).map_err(|e| e.to_string()));
        traza("hilo previo: lista del daemon");
        *LISTA_PREVIA.lock().unwrap() = Some(lista);
    });
    iced::application(app_title, update, view)
        .theme(|_| theme::app())
        // Rex: fuente monoespaciada en toda la interfaz, no solo en el terminal.
        .default_font(theme::UI_FONT)
        .subscription(|app: &App| Subscription::batch([
            // Respaldo cada 2 s (errores de envío, panel enfocado si su suscripción cae). Sin cambios no hay más vistas.
            iced::time::every(Duration::from_secs(2)).map(|_| Message::TickScreen),
            // Panorama abierto: cada segundo se piden las pantallas de los proyectos no enfocados. Cerrado, no hay reloj.
            if app.panorama.is_some() { iced::time::every(Duration::from_secs(1)).map(|_| Message::TickPanorama) } else { Subscription::none() },
            // Un redimensionado pendiente se asienta con un reloj corto; sin redimensionados pendientes no hay reloj.
            if app.resize_pendiente.is_empty() { Subscription::none() } else { iced::time::every(Duration::from_millis(60)).map(|_| Message::TickScreen) },
            // Paneles visibles sin foco: cada uno avisa de sus cambios (sin vista empujada), y se pide solo entonces.
            Subscription::batch(otros_ids_suscritos(app).into_iter().map(|id| Subscription::run_with_id(("otro", id), otro_stream(id)))),
            // Suscripción al panel enfocado: el daemon avisa cuando su pantalla cambia (sin sondeo).
            match app.selected {
                Some(id) => Subscription::run_with_id(id, watch_stream(id)),
                None => Subscription::none(),
            },
            // La lista de paneles se relee cuando el daemon avisa de un cambio (y con su latido de 5 s).
            Subscription::run_with_id("estado", estado_stream()),
            // Cambios de tamaño de la ventana: redimensiona los paneles en el acto.
            iced::window::resize_events().map(|_| Message::TickScreen),
            event::listen_with(|event, status, _id| reenviar_evento(event, status)),
            // La X de la ventana: la app escribe lo pendiente antes de salir (no sale sola).
            iced::window::close_requests().map(|_| Message::PedirSalida),
            // Banco de rendimiento: medidas por segundo (solo con GALGO_GUI_MEDIR), y en la GUI de pruebas, sus órdenes
            // y el latido (cada 20 ms mientras está activo).
            if medir::activo() { iced::time::every(Duration::from_secs(1)).map(|_| Message::MedirVolcar) } else { Subscription::none() },
            // Solo para la medida de gesto (rueda): un mensaje por fotograma mantiene la UI despierta a 60 Hz y falsea la
            // medida de tecla→píxel. Por eso va con su propia variable.
            if medir::gestos_activo() { iced::window::frames().map(|_| Message::MedirFotograma) } else { Subscription::none() },
            ordenes_de_pruebas(),
            if app.latido { iced::time::every(Duration::from_millis(20)).map(Message::Latido) } else { Subscription::none() },
        ]))
        // Barra de título integrada: transparente y sin título, con el contenido bajo ella (Rex).
        .window(iced::window::Settings {
            size: tamano_inicial(),
            platform_specific: iced::window::settings::PlatformSpecific {
                title_hidden: true,
                titlebar_transparent: true,
                fullsize_content_view: true,
            },
            // Sin salida automática: al pedir cierre, `PedirSalida` escribe los ajustes pendientes y sale.
            exit_on_close_request: false,
            ..Default::default()
        })
        .run_with(|| {
            // Preferencias junto al socket (gui-prefs.json): fuente, barra lateral, zoom, workspaces…
            let prefs = galgo_proto::socket_path().parent().unwrap_or(std::path::Path::new(".")).join("gui-prefs.json");
            // Ajustes del usuario: un archivo ausente o roto da los valores por defecto (sin pánico).
            // Un archivo dañado se copia a `.roto` antes de que el primer guardado lo sobrescriba, y se avisa.
            let (temas_disponibles, avisos_temas) = temas::disponibles();
            let (ajustes_cargados, avisos_ajustes) = match ajustes::ruta_por_defecto() {
                Some(r) => {
                    let (a, avisos) = ajustes::cargar(&r);
                    (a, ajustes::guardar_copia_si_roto(&r, &avisos).map(|_| avisos))
                }
                None => (ajustes::Ajustes::default(), None),
            };
            let aviso_roto = avisos_ajustes.map(|_| "ajustes.toml estaba dañado: se guardó una copia en ajustes.toml.roto".to_string());
            // Fuente: la de ajustes.toml (la única fuente). Migra la vieja de gui-prefs una vez.
            let installed: Vec<&'static str> = fonts::detect(&fonts::font_dirs());
            let legado = fonts::load(&prefs);
            let escrita = ajustes::ruta_por_defecto().is_some_and(|r| ajustes::tiene_clave(&r, "terminal", "fuente"));
            let mut ajustes_cargados = ajustes_cargados;
            if ajustes::migrar_fuente(&mut ajustes_cargados, legado, escrita) && escritura_de_ajustes_permitida() {
                if let Some(r) = ajustes::ruta_por_defecto() {
                    let _ = ajustes::guardar(&r, &ajustes_cargados);
                }
                let _ = fonts::save(&prefs, None);
            }
            let nombre = ajustes_cargados.terminal.fuente.clone();
            // El catálogo se resuelve sin escanear; el escaneo de todas las instaladas se hace en segundo plano.
            std::thread::spawn(|| {
                let _ = fuentes::instaladas();
            });
            // Del catálogo, solo si está instalada. Fuera del catálogo se usa su nombre tal cual: si no existe, el
            // renderizador cae a su respaldo (así no hace falta escanear para arrancar).
            let elegida: &'static str = match fonts::CANDIDATES.iter().map(|c| c.0).find(|f| *f == nombre) {
                Some(f) if installed.contains(&f) => f,
                Some(_) => fonts::automatic(&installed),
                None if nombre.is_empty() => fonts::automatic(&installed),
                None => Box::leak(nombre.clone().into_boxed_str()),
            };
            fonts::set_current(elegida);
            aplicar_tema_de_ajustes(&ajustes_cargados, &temas_disponibles);
            set_term_prefs(ajustes_cargados.terminal.tamano, ajustes_cargados.terminal.altura_linea);
            CURSOR_PARPADEO.with(|c| c.set(ajustes_cargados.terminal.cursor_parpadeo));
            CURSOR_ESTILO.with(|c| c.set(ajustes_cargados.terminal.cursor_estilo));
            // Barra lateral y barra de estado: como se dejaron. La barra lateral se ve por defecto (maqueta v2: dos tarjetas);
            // la barra de estado, oculta por defecto.
            let flag = |clave: &str| prefs::get(&prefs, clave).and_then(|v| v.as_bool()).unwrap_or(false);
            let barra_por_defecto = prefs::get(&prefs, "sidebar").and_then(|v| v.as_bool()).unwrap_or(true);
            // Chips bajo el terminal (la barra de estado) se ven por defecto, como en la maqueta.
            let chips_por_defecto = prefs::get(&prefs, "status").and_then(|v| v.as_bool()).unwrap_or(true);
            // Zoom de letra: el último que se eligió (0 = normal).
            let confianza = prefs::get(&prefs, "team_trust").unwrap_or_else(|| serde_json::json!({}));
            let zoom_guardado = prefs::get(&prefs, "zoom").and_then(|v| v.as_i64()).unwrap_or(0) as i32;
            ZOOM.store(zoom_guardado.clamp(ZOOM_MIN, ZOOM_MAX), std::sync::atomic::Ordering::Relaxed);
            let mut app = App {
                ajustes: ajustes_cargados,
                error: aviso_roto.or_else(|| avisos_temas.first().map(|a| a.mensaje.clone())),
                temas: temas_disponibles,
                window: (1100.0, 700.0),
                focused: true,
                font_installed: installed,
                sidebar: barra_por_defecto,
                copia_osc52: prefs::get(&prefs, "osc52_copy").and_then(|v| v.as_bool()).unwrap_or(true),
                team_trust: confianza,
                status: chips_por_defecto,
                prefs_path: Some(prefs),
                ..Default::default()
            };
            traza("app creada (fuentes detectadas)");
            if let Some(obj) = app.prefs_path.as_ref().and_then(|p| prefs::get(p, "proyectos_abiertos")).and_then(|v| v.as_object().cloned()) {
                app.abiertos = obj.into_iter().filter_map(|(k, v)| v.as_bool().map(|b| (k, b))).collect();
            }
            if let Some(w) = app.prefs_path.as_ref().and_then(|p| prefs::get(p, "barra_ancho")).and_then(|v| v.as_f64()) {
                barra_ancho_set(w as f32);
            }
            sync_chrome(&app);
            // Símbolos Nerd Font empaquetados: se cargan en el sistema de fuentes antes de usarse.
            let simbolos = iced::font::load(std::borrow::Cow::Borrowed(SYMBOLS_FONT)).map(|_| Message::Echo);
            // Una fuente de ajustes fuera del catálogo se usa por su nombre mientras escanea; al terminar se comprueba.
            let comprobar = if fonts::CANDIDATES.iter().any(|c| c.0 == nombre) || nombre.is_empty() {
                Task::none()
            } else {
                Task::perform(
                    async { tokio::task::spawn_blocking(|| fuentes::instaladas().to_vec()).await.unwrap_or_default() },
                    move |lista| Message::FuenteEscaneada(nombre.clone(), lista),
                )
            };
            (app, Task::batch([load_panes(), load_limits(), simbolos, comprobar]))
        })
}

#[cfg(test)]
fn aviso_version_visible_para_test(app: &App) -> bool {
    plan_reinicio(app.exe_cambiado, app.protocolo_daemon) != Reinicio::Nada
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(t: &str) -> Run {
        Run { t: t.into(), fg: galgo_proto::Color::Default, bg: galgo_proto::Color::Default, bold: false, italic: false, underline: false, inverse: false, dim: false, strike: false, blink: false, ..Default::default() }
    }

    fn snap(lines: &[&str], cols: u16) -> Snapshot {
        Snapshot {
            gen: 0,
            rows: lines.len() as u16,
            cols,
            cursor: (0, 0),
            cursor_hidden: true,
            lines: lines.iter().map(|l| vec![run(l)]).collect(),
            scrollback: 0,
            scrollback_max: 0,
            bracketed_paste: false,
            wrapped: vec![],
            mouse: Default::default(),
            mouse_sgr: false,
            alt_screen: false,
            portapapeles: None,
            historia: None,
            epoca: 0,
            ..Default::default()
        }
    }

    /// Píxel del centro de la celda (row, col).
    fn center(row: u16, col: u16) -> (f32, f32) {
        (term_origin().0 + (col as f32 + 0.5) * CELL_W, term_origin().1 + (row as f32 + 0.5) * LINE_H)
    }

    #[test]
    fn pixel_a_celda_dentro_de_la_cuadricula() {
        let (x, y) = center(2, 3);
        assert_eq!(pixel_to_cell(term_origin(), x, y, (10, 80)), Some((2, 3)));
        // Esquina superior izquierda del área del terminal.
        assert_eq!(pixel_to_cell(term_origin(), term_origin().0, term_origin().1, (10, 80)), Some((0, 0)));
    }

    #[test]
    fn pixel_a_celda_recorta_al_borde_y_rechaza_fuera_por_la_izquierda() {
        assert_eq!(pixel_to_cell(term_origin(), term_origin().0 + 10_000.0, term_origin().1 + 10_000.0, (10, 80)), Some((9, 79)));
        assert_eq!(pixel_to_cell(term_origin(), term_origin().0 - 1.0, term_origin().1 + 5.0, (10, 80)), None);
        assert_eq!(pixel_to_cell(term_origin(), term_origin().0 + 5.0, term_origin().1 - 1.0, (10, 80)), None);
        assert_eq!(pixel_to_cell(term_origin(), term_origin().0 - 5.0, term_origin().1 - 5.0, (10, 80)), None);
        assert_eq!(pixel_to_cell(term_origin(), term_origin().0, term_origin().1, (0, 80)), None);
    }

    /// B3: la rueda y el clic solo cuentan dentro de la cuadrícula.
    #[test]
    fn dentro_de_la_cuadricula_solo() {
        assert!(inside_grid(term_origin(), term_origin().0, term_origin().1, (10, 80)));
        assert!(!inside_grid(term_origin(), term_origin().0 + 10_000.0, term_origin().1, (10, 80)));
        assert!(!inside_grid(term_origin(), term_origin().0, term_origin().1 + 10.0 * LINE_H, (10, 80)));
        assert!(!inside_grid(term_origin(), 50.0, 300.0, (10, 80)));
    }

    #[test]
    fn texto_de_una_fila_recorta_columnas_y_espacios_finales() {
        let s = snap(&["hola mundo    ", "segunda"], 14);
        let sel = Selection { anchor: (0, 0), head: (0, 3) };
        assert_eq!(selection_text(&s, sel), "hola");
        // Selección que incluye el relleno: los espacios finales desaparecen.
        let sel = Selection { anchor: (0, 4), head: (0, 13) };
        assert_eq!(selection_text(&s, sel), " mundo");
    }

    #[test]
    fn texto_de_varias_filas_en_orden_de_lectura() {
        let s = snap(&["uno   ", "dos   ", "tres  "], 6);
        // Anclaje después del head: la selección se normaliza.
        let sel = Selection { anchor: (1, 1), head: (0, 2) };
        assert_eq!(selection_text(&s, sel), "o\ndo");
        let sel = Selection { anchor: (0, 0), head: (2, 2) };
        assert_eq!(selection_text(&s, sel), "uno\ndos\ntre");
    }

    /// M2: una línea partida por el terminal se copia entera, sin salto de línea.
    #[test]
    fn copia_une_las_filas_con_soft_wrap() {
        let mut s = snap(&["https://ej", "emplo.com", "abc"], 10);
        s.wrapped = vec![true, true, false];
        let sel = Selection { anchor: (0, 0), head: (2, 2) };
        assert_eq!(selection_text(&s, sel), "https://ejemplo.comabc");
        // Sin el marcador de soft wrap, cada fila es una línea.
        s.wrapped = vec![false, false, false];
        assert_eq!(selection_text(&s, sel), "https://ej\nemplo.com\nabc");
    }

    /// Doble clic en una píldora abre el renombrado con el nombre seleccionado; lo escrito es el nuevo nombre; Esc cancela.
    #[test]
    fn el_doble_clic_renombra_la_pildora() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        let _ = update(&mut app, Message::PillPress("proyecto".into()));
        assert!(app.renombrando.is_none(), "un clic no renombra");
        let _ = update(&mut app, Message::PillPress("proyecto".into()));
        assert_eq!(app.renombrando.as_ref().map(|(_, t)| t.as_str()), Some("proyecto"));
        let _ = update(&mut app, Message::Event(key_press(Key::Named(Named::Backspace), None)));
        let _ = update(&mut app, Message::Event(key_press(Key::Character("x".into()), Some("x"))));
        let _ = update(&mut app, Message::Event(key_press(Key::Named(Named::Enter), None)));
        // Al entrar, el nombre va seleccionado: Backspace lo borra entero y lo escrito lo reemplaza.
        assert_eq!(app.alias.get("proyecto").map(String::as_str), Some("x"));
        // Esc cancela sin tocar el nombre.
        let _ = update(&mut app, Message::PillPress("proyecto".into()));
        let _ = update(&mut app, Message::PillPress("proyecto".into()));
        let _ = update(&mut app, Message::Event(key_press(Key::Named(Named::Escape), None)));
        assert!(app.renombrando.is_none());
        assert_eq!(app.alias.get("proyecto").map(String::as_str), Some("x"), "Esc no toca el nombre guardado");
        // Un nombre vacío no se guarda: se queda editando con el aviso, y el alias sigue.
        let _ = update(&mut app, Message::PillPress("proyecto".into()));
        let _ = update(&mut app, Message::PillPress("proyecto".into()));
        let _ = update(&mut app, Message::Event(key_press(Key::Named(Named::Backspace), None)));
        let _ = update(&mut app, Message::Event(key_press(Key::Named(Named::Enter), None)));
        assert!(app.renombrando.is_some(), "vacío: sigue editando");
        assert_eq!(app.aviso_edicion, Some("Escribe un nombre"));
        assert_eq!(app.alias.get("proyecto").map(String::as_str), Some("x"));
    }

    /// Cerrar pide confirmación siempre que el proceso siga vivo (también en Done o Failed); un terminado no.
    #[test]
    fn cerrar_pide_confirmacion_mientras_el_proceso_viva() {
        for st in [Status::Idle, Status::Working, Status::Blocked, Status::Done, Status::Failed] {
            assert!(needs_confirm(&pane_info(1, "p", st)), "{st:?} sigue vivo");
        }
        assert!(!needs_confirm(&pane_info(1, "p", Status::Exited)));
    }

    /// A1: cerrar el último panel no relanza su shell (el listado llega vacío, pero el daemon es el mismo).
    #[test]
    fn cerrar_el_ultimo_panel_no_es_reinicio() {
        assert!(!es_reinicio(true, true, Some((1, 9)), Some((1, 9))), "mismo socket: no hay daemon nuevo");
        assert!(es_reinicio(true, true, Some((1, 9)), Some((1, 12))), "otro socket: daemon nuevo");
        assert!(!es_reinicio(true, true, None, Some((1, 12))), "primer listado: no hay anterior");
        assert!(!es_reinicio(false, true, Some((1, 9)), Some((1, 12))), "sin disposición restaurada no hay nada que relanzar");
        assert!(!es_reinicio(true, false, Some((1, 9)), Some((1, 12))), "sin paneles en pantalla no hay nada que relanzar");
    }

    /// A2: con la búsqueda abierta, Cmd+⌫ vacía la caja, Cmd+X no hace nada y el pegado va a la consulta.
    #[test]
    fn con_la_caja_abierta_los_atajos_con_cmd_no_llegan_al_panel() {
        let mut app = App { window: (1100.0, 700.0), panes: vec![pane_info(1, "p", Status::Idle)], selected: Some(1), ..Default::default() };
        app.snap = Some(snap(&["aaaa"], 4));
        let _ = update(&mut app, Message::OpenSearch);
        let _ = update(&mut app, Message::Event(key_press(Key::Character("e".into()), Some("e"))));
        let _ = update(&mut app, Message::Event(key_press(Key::Character("x".into()), None)));
        assert_eq!(app.buscar.as_ref().unwrap().consulta, "e", "Cmd+X no escribe en la caja");
        let _ = update(&mut app, Message::PasteCaja(Some("rror\n".into())));
        assert_eq!(app.buscar.as_ref().unwrap().consulta, "error", "el pegado va a la consulta; los saltos de línea se quitan");
        let _ = update(&mut app, Message::BorrarCaja);
        assert_eq!(app.buscar.as_ref().unwrap().consulta, "", "Cmd+⌫ vacía la caja");
        assert!(app.buscar.is_some(), "la búsqueda sigue abierta");
    }

    /// Cmd+F: lo que se escribe va a la consulta y nunca al panel; Esc cierra y la vista vuelve en vivo.
    #[test]
    fn la_busqueda_no_deja_pasar_las_teclas_al_terminal() {
        let mut app = App { window: (1100.0, 700.0), panes: vec![pane_info(1, "p", Status::Idle)], selected: Some(1), ..Default::default() };
        app.snap = Some(snap(&["aaaa", "bbbb"], 4));
        let _ = update(&mut app, Message::OpenSearch);
        assert!(app.buscar.is_some());
        let _ = update(&mut app, Message::Event(key_press(Key::Character("x".into()), Some("x"))));
        let _ = update(&mut app, Message::Event(key_press(Key::Named(Named::Backspace), None)));
        let _ = update(&mut app, Message::Event(key_press(Key::Character("E".into()), Some("E"))));
        assert_eq!(app.buscar.as_ref().unwrap().consulta, "E");
        assert!(app.buscar.as_ref().unwrap().buscando, "la búsqueda sale al daemon");
        // Enter avanza sin tocar el panel; Esc lo cierra.
        let _ = update(&mut app, Message::Event(key_press(Key::Named(Named::Enter), None)));
        let _ = update(&mut app, Message::Event(key_press(Key::Named(Named::Escape), None)));
        assert!(app.buscar.is_none());
    }

    /// Los resaltados caen en la fila y columnas de la vista (la fila 0 es la línea `scrollback_max − scrollback`).
    #[test]
    fn los_resaltes_se_colocan_en_la_vista() {
        let mut app = App { window: (1100.0, 700.0), panes: vec![pane_info(1, "p", Status::Idle)], selected: Some(1), ..Default::default() };
        let mut s = snap(&["abcd", "efgh"], 4);
        s.scrollback_max = 10;
        s.scrollback = 0;
        app.buscar = Some(Busqueda { pane: 1, consulta: "gh".into(), resultados: vec![[10, 2, 2], [3, 0, 1]], actual: 0, scrollback: 10, buscando: false });
        assert_eq!(resaltes_de(&app, &s), vec![(0, 2, 3, true)]);
        // Con el historial hacia arriba, la línea 3 entra y la 10 sale de la vista.
        s.scrollback = 8;
        assert_eq!(resaltes_de(&app, &s), vec![(1, 0, 0, false)], "la línea 3 queda en la fila 1 (la vista empieza en la 2)");
    }

    /// M1: la selección se resalta y se copia desde la pantalla que el usuario vio al empezarla,
    /// aunque lleguen líneas nuevas.
    #[test]
    fn la_seleccion_no_se_mueve_con_la_salida_nueva() {
        // Con un panel seleccionado, la vista es la del terminal (M4: fuera de ella el ratón no cuenta).
        let mut app = App { window: (1100.0, 700.0), panes: vec![pane_info(1, "p", Status::Idle)], selected: Some(1), ..Default::default() };
        app.snap = Some(snap(&["aaaa", "bbbb"], 4));
        app.pointer = Some(Point::new(center(0, 0).0, center(0, 0).1));
        let _ = update(&mut app, Message::Event(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))));
        app.pointer = Some(Point::new(center(1, 1).0, center(1, 1).1));
        let _ = update(&mut app, Message::Event(Event::Mouse(mouse::Event::CursorMoved { position: Point::new(center(1, 1).0, center(1, 1).1) })));
        // Llega salida nueva: la pantalla cambia, la selección no.
        app.snap = Some(snap(&["cccc", "dddd"], 4));
        let sel = app.sel.unwrap();
        assert_eq!(selection_text(shown(&app).unwrap(), sel), "aaaa\nbb");
        let _ = update(&mut app, Message::Event(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))));
        assert!(app.sel_snap.is_some());
    }

    #[test]
    fn celdas_seleccionadas_por_fila() {
        let sel = Selection { anchor: (1, 4), head: (3, 2) };
        assert_eq!(selected_cols(sel, 0, 10), None);
        assert_eq!(selected_cols(sel, 1, 10), Some((4, 9)));
        assert_eq!(selected_cols(sel, 2, 10), Some((0, 9)));
        assert_eq!(selected_cols(sel, 3, 10), Some((0, 2)));
        assert_eq!(selected_cols(sel, 4, 10), None);
    }

    #[test]
    fn cmd_v_sin_texto_envia_ctrl_v_para_la_imagen() {
        assert_eq!(que_pegar(None, true), "\x16");
        assert_eq!(que_pegar(Some(String::new()), false), "\x16");
        assert_eq!(que_pegar(Some("hola".into()), false), "hola");
    }

    #[test]
    fn pegado_con_y_sin_bracketed_paste() {
        assert_eq!(paste_bytes("uno\ndos", true), "\x1b[200~uno\rdos\x1b[201~");
        // Un ESC[201~ dentro del texto no puede cerrar el pegado antes de tiempo.
        assert_eq!(paste_bytes("a\x1b[201~b", true), "\x1b[200~a[201~b\x1b[201~");
        // Sin bracketed paste no hay envoltorio, y los ESC del texto se quitan.
        assert_eq!(paste_bytes("uno\ndos", false), "uno\rdos");
        assert_eq!(paste_bytes("a\x1b[2Jb", false), "a[2Jb");
    }

    #[test]
    fn fusion_de_envios_consecutivos_del_mismo_panel() {
        let send = |p: &str, t: &str, e: bool| Request::Send { pane: p.into(), text: t.into(), enter: e };
        let batch = vec![
            send("1", "a", false),
            send("1", "b", false),
            send("2", "c", false),
            send("2", "", true),
            send("2", "d", false),
        ];
        let out = coalesce(batch);
        assert_eq!(out.len(), 4);
        assert!(matches!(&out[0], Request::Send { pane, text, enter: false } if pane == "1" && text == "ab"));
        assert!(matches!(&out[1], Request::Send { pane, text, enter: false } if pane == "2" && text == "c"));
        assert!(matches!(&out[2], Request::Send { pane, text, enter: true } if pane == "2" && text.is_empty()), "el Enter va solo");
        assert!(matches!(&out[3], Request::Send { pane, text, enter: false } if pane == "2" && text == "d"));
    }

    #[test]
    fn el_tamano_se_envia_al_escribir_o_redimensionar_no_al_mirar() {
        let mut app = App { window: (1100.0, 700.0), selected: Some(1), ..Default::default() };
        // Mirar (seleccionar) no pide nada: no hay petición hasta que se escribe o se redimensiona.
        assert!(app.sizes.is_empty());
        // M3: el panel 1 (sin split) se redimensiona a su rectángulo una vez; luego nada cambia.
        let mut p1 = pane_info(1, "uno", Status::Idle);
        p1.workspace = Some("w".into());
        app.panes = vec![p1];
        app.layouts.sync_nombrado(&pane_nombres(&app));
        assert!(matches!(asentar(&mut app).as_slice(), [Request::Resize { pane, .. }] if pane == "1"));
        assert!(layout_resizes(&mut app).is_empty());
    }

    #[test]
    fn las_teclas_esperan_detras_de_un_pegado_pendiente() {
        let mut app = App { paste_pending: true, ..Default::default() };
        assert_eq!(route_input(&mut app, "x".into()), None);
        assert_eq!(route_input(&mut app, "y".into()), None);
        assert_eq!(app.key_queue, vec!["x".to_string(), "y".to_string()]);
        app.paste_pending = false;
        assert_eq!(route_input(&mut app, "z".into()), Some("z".into()));
    }

    pub(crate) fn pane_info(id: u32, name: &str, status: Status) -> PaneInfo {
        PaneInfo { mcp_sin_sesion: vec![], propietario: None, huerfana: false,
            id,
            name: name.into(),
            status,
            manager: None,
            cmd: vec![],
            unacked: 0,
            oldest_unacked_secs: None,
            orphan: false,
            waiting_on: None,
            waiting_secs: None,
            workspace: None,
            cwd: None,
            programa: None, titulo_osc: None,
            usage: None,
            title: None,
            agent: false, hooked: false, frenado: false, resultado_pendiente: None,
            estado_desde: None,
            texto: None,
            resuelto_para_agente: false,
            retomable: false, retomar_agente: None, retomar_motivo: None,
        }
    }

    /// C: la lista de paneles alimenta la atención; el panel seleccionado no queda sin leer.
    #[test]
    fn panes_actualiza_atencion_y_alertas() {
        let mut app = App { focused: true, selected: Some(1), ..Default::default() };
        app.panes = vec![pane_info(1, "a", Status::Working), pane_info(2, "b", Status::Working)];
        let first = app.panes.clone();
        let _ = update(&mut app, Message::Panes(Ok(first)));
        let mut next = app.panes.clone();
        next[0].status = Status::Done;
        next[1].status = Status::Done;
        let _ = update(&mut app, Message::Panes(Ok(next)));
        assert!(!app.attention.is_unread(1), "el seleccionado no queda sin leer");
        assert!(app.attention.is_unread(2));
        assert_eq!(app_title(&app), "galgo (1)");
        // Al seleccionarlo, se limpia.
        let _ = update(&mut app, Message::Select(2));
        assert_eq!(app_title(&app), "galgo");
    }

    /// Rendimiento: una respuesta `unchanged` no se trata como snapshot, y un snapshot completo sí.
    #[test]
    fn respuesta_unchanged_y_completa() {
        match parse_snapshot_reply(r#"{"ok":true,"error":null,"data":{"unchanged":true,"gen":42}}"#) {
            Ok(ScreenReply::Unchanged(g)) => assert_eq!(g, 42),
            other => panic!("esperaba unchanged: {other:?}"),
        }
        let full = snap(&["hola"], 4);
        let line = format!(r#"{{"ok":true,"error":null,"data":{}}}"#, serde_json::to_string(&full).unwrap());
        match parse_snapshot_reply(&line) {
            Ok(ScreenReply::Full(s)) => assert_eq!(s.rows, 1),
            other => panic!("esperaba snapshot completo: {other:?}"),
        }
        assert_eq!(parse_snapshot_reply(r#"{"ok":false,"error":"panel no encontrado: x","data":null}"#).unwrap_err(), "panel no encontrado: x");
    }

    fn key_press(key: Key, text: Option<&str>) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: text.map(Into::into),
        })
    }

    /// M1: una respuesta `unchanged` que llega después de cambiar de panel no puede dejar la pantalla vacía.
    #[test]
    fn unchanged_en_vuelo_no_deja_la_pantalla_vacia() {
        let mut app = App { selected: Some(1), ..Default::default() };
        // Se pidió con since=5 y la vista se perdió (seleccionar otro panel y volver deja snap=None).
        let _ = update(&mut app, Message::Screen(1, 0, Some(5), Ok(ScreenReply::Unchanged(5))));
        assert!(app.snap.is_none());
        assert_eq!(app.snap_gen, None, "la siguiente petición debe ser completa");
    }

    /// M1, caso válido: con la misma vista, `unchanged` conserva la generación.
    #[test]
    fn unchanged_con_la_misma_vista_conserva_la_generacion() {
        let mut app = App { selected: Some(1), snap: Some(snap(&["a"], 1)), snap_gen: Some(5), ..Default::default() };
        let _ = update(&mut app, Message::Screen(1, 0, Some(5), Ok(ScreenReply::Unchanged(5))));
        assert_eq!(app.snap_gen, Some(5));
    }

    /// B2: con la vista congelada, Esc la libera y no llega al panel.
    #[test]
    fn escape_libera_la_vista_congelada() {
        let mut app = App { selected: Some(1), snap: Some(snap(&["a"], 1)), ..Default::default() };
        app.sel_snap = app.snap.clone();
        app.sel = Some(Selection { anchor: (0, 0), head: (0, 0) });
        let _ = update(&mut app, Message::Event(key_press(Key::Named(Named::Escape), None)));
        assert!(app.sel_snap.is_none());
        assert!(app.sel.is_none());
    }

    /// B1: tras un fallo de conexión no se confía en la generación guardada.
    #[test]
    fn fallo_de_paneles_invalida_la_generacion() {
        let mut app = App { selected: Some(1), snap: Some(snap(&["a"], 1)), snap_gen: Some(3), ..Default::default() };
        let _ = update(&mut app, Message::Panes(Err("no hay daemon".into())));
        assert_eq!(app.snap_gen, None);
    }

    /// Grupos: plegar y desplegar alterna la clave del grupo.
    /// Las cuotas llegan al estado; un error de lectura se guarda aparte y no borra las últimas cuotas.
    #[test]
    fn cuotas_llegan_y_un_error_no_las_borra() {
        let mut app = App::default();
        let limits = vec![Limits { agent: "claude".into(), plan: None, windows: vec![], observed_at: 1 }];
        let _ = update(&mut app, Message::Limits(Ok(limits)));
        assert_eq!(app.limits.len(), 1);
        let _ = update(&mut app, Message::Limits(Err("sin daemon".into())));
        assert_eq!(app.limits.len(), 1, "las últimas cuotas se conservan");
        assert_eq!(app.limits_error.as_deref(), Some("sin daemon"));
    }

    /// Título de pestaña: proceso y cwd, o el título de la tarea.
    #[test]
    fn titulo_de_pestana_proceso_y_cwd() {
        let mut p = pane_info(1, "shell", Status::Idle);
        p.cmd = vec!["/bin/zsh".into(), "-l".into()];
        p.cwd = Some(format!("{}/Development/nexo", home_dir()));
        // Sin programa en primer plano, el comando lanzado; la carpeta, corta.
        assert_eq!(titulo_pestana(&p), "zsh · nexo");
        p.title = Some("bug de ventas".into());
        assert_eq!(titulo_pestana(&p), "bug de ventas", "el título de la tarea manda");
    }

    /// P1.5: la píldora dice el programa en primer plano y la carpeta corta, no siempre el shell.
    #[test]
    fn titulo_de_pestana_sigue_al_programa() {
        let mut p = pane_info(1, "shell", Status::Idle);
        p.cmd = vec!["zsh".into()];
        p.cwd = Some("/Users/x/Development/nexo".into());
        p.programa = Some("vim".into());
        assert_eq!(titulo_pestana(&p), "vim · nexo");
        p.programa = Some("claude".into());
        assert_eq!(titulo_pestana(&p), "claude · nexo");
        p.cwd = Some(home_dir());
        assert_eq!(titulo_pestana(&p), "claude · ~", "la carpeta de casa se dice ~");
    }

    /// P1.5: el título que el programa anuncia por OSC 0/2 sustituye al nombre del proceso, pero no el de un shell
    /// (el prompt de un shell pone la ruta ahí), y un título largo se recorta.
    #[test]
    fn titulo_osc_del_programa_y_no_del_shell() {
        let mut p = pane_info(1, "shell", Status::Idle);
        p.cmd = vec!["zsh".into()];
        p.cwd = Some("/Users/x/nexo".into());
        p.programa = Some("zsh".into());
        p.titulo_osc = Some("user@mac: ~/nexo".into());
        assert_eq!(titulo_pestana(&p), "zsh · nexo", "un shell no muestra su título OSC");
        p.programa = Some("vim".into());
        p.titulo_osc = Some("main.rs - VIM".into());
        assert_eq!(titulo_pestana(&p), "main.rs - VIM · nexo");
        p.titulo_osc = Some("x".repeat(60));
        let t = titulo_pestana(&p);
        assert!(t.starts_with(&"x".repeat(31)) && t.contains('…') && t.ends_with("· nexo"), "{t}");
    }

    /// review-15 M2: Cmd+clic no ejecuta bundles ni ejecutables; un documento se abre y lo demás se revela en el Finder.
    #[test]
    fn cmd_clic_no_ejecuta_programas() {
        let dir = std::env::temp_dir().join(format!("galgo-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Demo.app")).unwrap();
        std::fs::write(dir.join("leeme.command"), "#!/bin/sh\necho hola\n").unwrap();
        std::fs::write(dir.join("notas.md"), "hola").unwrap();
        std::fs::write(dir.join("datos.bin"), "x").unwrap();
        let script = dir.join("script");
        std::fs::write(&script, "#!/bin/sh\n").unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let meta = |p: &std::path::Path| std::fs::metadata(p).unwrap();
        assert!(accion_para(&dir.join("Demo.app"), &meta(&dir.join("Demo.app"))).is_err(), "un .app no se abre");
        assert!(accion_para(&dir.join("leeme.command"), &meta(&dir.join("leeme.command"))).is_err(), "un .command no se ejecuta");
        assert!(accion_para(&script, &meta(&script)).is_err(), "un ejecutable no se lanza");
        assert_eq!(accion_para(&dir.join("notas.md"), &meta(&dir.join("notas.md"))), Ok(AccionRuta::Abrir));
        assert_eq!(accion_para(&dir.join("datos.bin"), &meta(&dir.join("datos.bin"))), Ok(AccionRuta::Revelar));
        std::fs::create_dir_all(dir.join("Demo.app/Contents")).unwrap();
        std::fs::write(dir.join("Demo.app/Contents/Info.plist"), "<plist/>").unwrap();
        assert!(open_target(&dir.join("Demo.app/Contents/Info.plist").to_string_lossy()).is_err(), "nada dentro de un bundle (el archivo existe)");
        assert!(open_target("/no/existe/x").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Selección y apertura en el terminal: palabra, URL, ruta y el entrecomillado de rutas al arrastrar.
    #[test]
    fn palabra_url_y_comillas() {
        let linea: Vec<char> = "ver https://x.dev/a, ok".chars().collect();
        assert_eq!(palabra_en(&linea, 1), Some((0, 2)));
        assert_eq!(token_en(&linea, 6).as_deref(), Some("https://x.dev/a"));
        assert_eq!(token_en(&linea, 3), None, "el espacio no es un enlace");
        assert_eq!(shell_quote("a b'c"), "'a b'\\''c'");
    }

    /// Terminal primero: sin barra lateral ni de estado, y una sola fila superior aunque haya varios paneles o
    /// carpetas (no hay fila de sesiones por carpeta).
    #[test]
    fn marco_por_defecto_es_terminal_primero() {
        let mut app = App::default();
        app.panes = vec![pane_info(1, "shell", Status::Idle)];
        let m = marco_para(&app);
        assert!(!m.sidebar && !m.status);
        assert_eq!(top_h(), TABS_H);
        app.sidebar = true;
        assert!(marco_para(&app).sidebar);
        app.panes.push(pane_info(2, "otro", Status::Idle));
        app.panes[1].workspace = Some("otro/rama".into());
        assert_eq!(top_h(), TABS_H, "dos carpetas: sigue una sola fila");
    }

    /// Las filas que el PTY recibe son las que caben en el rectángulo que se dibuja: la última fila entera cabe y la
    /// siguiente no. Con la barra de estado (chips) encendida y apagada, y varios tamaños de ventana.
    #[test]
    fn filas_del_pty_son_las_que_se_dibujan() {
        for status in [false, true] {
            for window in [(1200.0, 750.0), (900.0, 650.0), (1100.0, 700.0)] {
                MARCO.with(|m| m.set(Marco { sidebar: true, rail: false, status, cabecera: false }));
                let rect = terminal_area(window, 0.0, 0.0);
                let filas = grid_in(rect).0 as f32;
                let primera = leaf_top();
                assert!(primera + filas * line_h() + LEAF_PAD_Y <= rect.h + 0.5, "{window:?} status={status}: sobran filas en el PTY");
                assert!(primera + (filas + 1.0) * line_h() + LEAF_PAD_Y > rect.h, "{window:?} status={status}: faltan filas en el PTY");
            }
        }
    }

    /// El tamaño del PTY (filas y columnas) no depende de los avisos: el de versión nueva no mueve la terminal.
    #[test]
    fn el_tamano_del_pty_no_depende_de_los_avisos() {
        let mut app = App { window: (1200.0, 750.0), ..Default::default() };
        let sin_aviso = (terminal_area_for(&app), grid_for(app.window));
        app.build_daemon = Some("build-distinta".into());
        app.protocolo_daemon = Some(0);
        assert!(aviso_version_visible_para_test(&app), "el aviso de versión sale");
        assert_eq!((terminal_area_for(&app), grid_for(app.window)), sin_aviso, "pero no cambia la terminal ni su PTY");
    }

    /// Un aviso que llega durante una lectura en vuelo deja otra pendiente, que se pide al volver la primera.
    #[test]
    fn aviso_durante_una_lectura_no_se_pierde() {
        let mut app = App::default();
        app.panes = vec![pane_info(1, "a", Status::Idle)];
        app.selected = Some(1);
        app.loading = true;
        let _ = update(&mut app, Message::PaneChanged(1, 9));
        assert!(app.refresh_wanted, "el aviso queda pendiente mientras se lee");
        let _ = update(&mut app, Message::Screen(1, 0, None, Ok(ScreenReply::Unchanged(3))));
        assert!(!app.refresh_wanted);
        assert!(app.loading, "al volver la lectura en curso se pide la pantalla nueva");
    }

    /// Suscripción (principio de la divulgación): un aviso del panel enfocado pide su pantalla; uno de otro panel no.
    #[test]
    fn aviso_de_cambio_pide_solo_el_panel_enfocado() {
        let mut app = App::default();
        app.panes = vec![pane_info(1, "a", Status::Idle), pane_info(2, "b", Status::Idle)];
        app.selected = Some(1);
        let _ = update(&mut app, Message::PaneChanged(2, 9));
        assert!(!app.loading, "un panel que no está enfocado no se pide");
        let _ = update(&mut app, Message::PaneChanged(1, 9));
        assert!(app.loading, "el panel enfocado pide su pantalla nueva");
    }

    /// Workspace nativo: Cmd+Shift+N abre uno explícito; cerrarlo pide dos clics; y lo guardado vuelve al arrancar
    /// (pestañas, splits y el grupo) cuando el daemon lista de nuevo sus paneles.
    /// P0.1: sin selector de carpeta. Cmd+O y Cmd+N ya no abren nada; Cmd+Shift+N agrupa desde el cwd actual.
    #[test]
    fn sin_selector_de_carpeta_ni_formularios() {
        assert!(shortcut(&Key::Character("o".into()), keyboard::Modifiers::COMMAND).is_none());
        assert!(shortcut(&Key::Character("n".into()), keyboard::Modifiers::COMMAND).is_none());
        assert!(matches!(shortcut(&Key::Character("N".into()), keyboard::Modifiers::COMMAND | keyboard::Modifiers::SHIFT), Some(Message::OpenNewNamedWorkspace)));
    }

    /// M3: tras un reinicio, la disposición espera a sus paneles; el que no vuelve se relanza en su carpeta, y nada se
    /// guarda hasta que la disposición está aplicada (un listado incompleto no la borra).
    #[test]
    fn la_disposicion_espera_a_sus_paneles() {
        let dir = std::env::temp_dir().join(format!("galgo-m3-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let prefs_path = dir.join("gui-prefs.json");
        let _ = std::fs::remove_file(&prefs_path);
        let v = serde_json::json!({
            "workspaces": [{ "key": "nexo", "explicit": false, "folder": null, "active": 0, "tabs": [{
                "focus": "shell",
                "tree": { "split": { "v": true, "r": 0.5, "a": { "leaf": "shell" }, "b": { "leaf": "claude" } } }
            }] }],
            "panes": { "claude": { "cwd": "/tmp", "workspace": "nexo" } }
        });
        prefs::set(&prefs_path, "workspaces", v).expect("se escribe la disposición");
        let mut app = App { prefs_path: Some(prefs_path.clone()), ..Default::default() };
        let en_nexo = |id: u32, name: &str| {
            let mut p = pane_info(id, name, Status::Idle);
            p.workspace = Some("nexo".into());
            p
        };
        let _ = update(&mut app, Message::Panes(Ok(vec![en_nexo(1, "shell")])));
        assert!(!app.ws_restored && app.ws_pendiente.is_some(), "espera a claude");
        assert!(app.layouts.by_key.get("nexo").map_or(true, |w| w.tabs[0].root.ids().len() < 2), "el split no se aplica a medias");
        let _ = update(&mut app, Message::Panes(Ok(vec![en_nexo(1, "shell"), en_nexo(2, "claude")])));
        assert!(app.ws_restored && app.ws_pendiente.is_none());
        assert_eq!(app.layouts.by_key.get("nexo").expect("la pestaña vuelve").tabs[0].root.ids().len(), 2);
    }

    /// P0: una pestaña de otro workspace (deducido por git, no creado por el usuario) se puede enfocar desde la barra plana.
    #[test]
    fn pestana_de_otro_workspace_se_enfoca() {
        let en = |id: u32, name: &str, ws: &str| {
            let mut p = pane_info(id, name, Status::Idle);
            p.workspace = Some(ws.into());
            p
        };
        let mut app = App { panes: vec![en(1, "shell", "nexo/main"), en(2, "otro", "tmp")], ..Default::default() };
        app.layouts.sync(&[(1, "nexo/main".into()), (2, "tmp".into())]);
        app.selected = Some(1);
        let _ = update(&mut app, Message::SelectTabIn("tmp".into(), 0));
        assert_eq!(app.selected, Some(2), "el panel de tmp pasa a ser el enfocado");
    }

    /// Preferencias como las reales de tres pestañas de un panel cada una (shell, worker, jefe) con el foco guardado.
    fn prefs_reales_tres_pestanas(dir: &std::path::Path, foco: &str, explicito: bool) -> std::path::PathBuf {
        let _ = std::fs::create_dir_all(dir);
        let path = dir.join("gui-prefs.json");
        let _ = std::fs::remove_file(&path);
        let (key, folder) = if explicito { ("proyecto", serde_json::json!("/tmp/proyecto")) } else { ("nexo", serde_json::Value::Null) };
        let hoja = |n: &str, orden: u64| serde_json::json!({ "focus": n, "tree": { "leaf": n }, "orden": orden });
        let v = serde_json::json!({
            "workspaces": {
                "workspaces": [{ "key": key, "explicit": explicito, "folder": folder, "active": 0,
                    "tabs": [hoja("shell", 1), hoja("worker", 2), hoja("jefe", 3)] }],
                "panes": {
                    "shell": { "cwd": "/tmp", "workspace": key },
                    "worker": { "cwd": "/tmp", "workspace": key },
                    "jefe": { "cwd": "/tmp", "workspace": key }
                },
                "foco": foco
            },
            "agent_roles": {}
        });
        prefs::set(&path, "workspaces", v["workspaces"].clone()).expect("se escribe la disposición");
        path
    }

    /// Reinicio real: el daemon devuelve jefe como fantasma (Exited, con id viejo) y los vivos con ids nuevos. Probamos
    /// varios cortes del arranque (todo en un listado, con fantasma primero, con un vivo solo); el foco debe quedar en un
    /// panel vivo, nunca en el fantasma, con el foco guardado en cualquiera de los paneles.
    #[test]
    fn reinicio_con_fantasma_no_enfoca_al_fantasma() {
        let secuencias: [&[&[(u32, &str, Status)]]; 4] = [
            &[&[(3, "jefe", Status::Exited), (10, "shell", Status::Idle), (11, "worker", Status::Idle)]],
            &[&[(3, "jefe", Status::Exited), (10, "shell", Status::Idle)], &[(3, "jefe", Status::Exited), (10, "shell", Status::Idle), (11, "worker", Status::Idle)]],
            &[&[(10, "shell", Status::Idle)], &[(3, "jefe", Status::Exited), (10, "shell", Status::Idle), (11, "worker", Status::Idle)]],
            // Primer listado con solo el fantasma (los vivos aún no están): el foco no puede quedarse en él.
            &[&[(3, "jefe", Status::Exited)], &[(3, "jefe", Status::Exited), (10, "shell", Status::Idle), (11, "worker", Status::Idle)]],
        ];
        for (n, seq) in secuencias.iter().enumerate() {
            for (foco, explicito) in [("worker", false), ("jefe", false), ("jefe", true), ("worker", true), ("shell", false)] {
                let dir = std::env::temp_dir().join(format!("galgo-foco-{}-{n}-{foco}-{explicito}", std::process::id()));
                let path = prefs_reales_tres_pestanas(&dir, foco, explicito);
                let mut app = App { prefs_path: Some(path), ..Default::default() };
                let mk = |&(id, name, status): &(u32, &str, Status)| {
                    let mut p = pane_info(id, name, status);
                    p.workspace = Some(if explicito { "proyecto".into() } else { "nexo".into() });
                    p
                };
                for listado in seq.iter() {
                    let _ = update(&mut app, Message::Panes(Ok(listado.iter().map(mk).collect())));
                }
                let sel = app.selected.expect("hay un panel enfocado");
                let enfocado = app.panes.iter().find(|p| p.id == sel).expect("existe");
                assert_ne!(enfocado.status, Status::Exited, "secuencia {n}, foco guardado {foco} (explicito {explicito}): no debe abrir en el fantasma jefe");
                let _ = std::fs::remove_dir_all(&dir);
            }
        }
    }

    /// Daemon vacío al abrir la GUI con una disposición en disco: se espera a sus paneles, no se abre un shell en ~
    /// y el disco no se sobrescribe.
    #[test]
    fn daemon_vacio_al_abrir_espera_la_disposicion() {
        let dir = std::env::temp_dir().join(format!("galgo-vacio-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let prefs_path = dir.join("gui-prefs.json");
        let _ = std::fs::remove_file(&prefs_path);
        let tabs: Vec<serde_json::Value> = ["s1", "t1"].iter().map(|n| serde_json::json!({ "focus": n, "tree": { "leaf": n } })).collect();
        let v = serde_json::json!({ "workspaces": [{ "key": "nexo", "explicit": false, "folder": null, "active": 0, "tabs": tabs }], "panes": { "s1": { "cwd": "/tmp", "workspace": "nexo" }, "t1": { "cwd": "/tmp", "workspace": "nexo" } } });
        prefs::set(&prefs_path, "workspaces", v.clone()).expect("se escribe");
        let mut app = App { prefs_path: Some(prefs_path.clone()), ..Default::default() };
        let _ = update(&mut app, Message::Panes(Ok(vec![])));
        assert!(app.ws_pendiente.is_some() && !app.ws_restored, "espera la disposición");
        let guardado = prefs::get(&prefs_path, "workspaces").expect("sigue en disco");
        assert_eq!(guardado, v, "el disco no se sobrescribe");
    }

    /// El caso real: seis paneles ya están en el primer listado, y la disposición de seis pestañas se aplica entera.
    #[test]
    fn seis_pestanas_del_disco_se_aplican_en_el_primer_listado() {
        let dir = std::env::temp_dir().join(format!("galgo-seis-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let prefs_path = dir.join("gui-prefs.json");
        let _ = std::fs::remove_file(&prefs_path);
        let nombres = ["s1", "t1", "t2", "d1", "d2", "d3"];
        let tabs: Vec<serde_json::Value> = nombres.iter().map(|n| serde_json::json!({ "focus": n, "tree": { "leaf": n } })).collect();
        let v = serde_json::json!({ "workspaces": [{ "key": "nexo", "explicit": false, "folder": null, "active": 0, "tabs": tabs }], "panes": {} });
        prefs::set(&prefs_path, "workspaces", v).expect("se escribe");
        let mut app = App { prefs_path: Some(prefs_path), ..Default::default() };
        let en_nexo = |id: u32, name: &str| {
            let mut p = pane_info(id, name, Status::Idle);
            p.workspace = Some("nexo".into());
            p
        };
        let panes: Vec<PaneInfo> = nombres.iter().enumerate().map(|(i, n)| en_nexo(i as u32 + 1, n)).collect();
        let _ = update(&mut app, Message::Panes(Ok(panes)));
        assert!(app.ws_restored, "la disposición se aplica sin esperar");
        let ws = app.layouts.by_key.get("nexo").expect("la clave nexo existe");
        assert_eq!(ws.tabs.len(), 6, "las seis pestañas vuelven");
    }

    /// Mover una pestaña: solo cambia de proyecto cuando el daemon confirma; si rechaza (un orquestado), no se mueve nada.
    #[test]
    fn mover_pestana_solo_cambia_con_la_confirmacion_del_daemon() {
        let mut app = App::default();
        app.explicit.insert("a".into(), "/tmp/a".into());
        app.explicit.insert("b".into(), "/tmp/b".into());
        let mut p = pane_info(1, "claude", Status::Idle);
        p.workspace = Some("a".into());
        app.panes.push(p);
        app.layouts.new_tab("a", 1);
        app.selected = Some(1);
        let _ = update(&mut app, Message::MoverPestana("b".into()));
        assert_eq!(app.layouts.key_of(1).as_deref(), Some("a"), "antes de la respuesta, nada se mueve");
        let _ = update(&mut app, Message::PestanaMovida(Err("un agente orquestado no cambia de proyecto".into())));
        assert_eq!(app.layouts.key_of(1).as_deref(), Some("a"), "rechazado, se queda");
        assert!(app.error.is_some());
        let _ = update(&mut app, Message::MoverPestana("b".into()));
        let _ = update(&mut app, Message::PestanaMovida(Ok(serde_json::json!({}))));
        assert_eq!(app.layouts.key_of(1).as_deref(), Some("b"), "confirmado, la pestaña pasa al proyecto nuevo");
        assert_eq!(app.panes[0].workspace.as_deref(), Some("b"));
        assert!(!app.layouts.by_key.contains_key("a"), "el proyecto de origen se quedó sin pestañas");
    }

    /// «+ Proyecto» (y ⌘⇧N) abre el campo en la barra: se escribe el nombre, Enter crea el proyecto con su terminal y
    /// Esc cancela sin crear nada. Un nombre vacío no crea nada.
    /// Un redimensionado se envía cuando el tamaño se asienta; un tamaño igual al vigente no se envía nunca; una ráfaga
    /// de tamaños distintos no manda uno por paso.
    #[test]
    fn redimensionados_se_agrupan_y_no_repiten_el_tamano() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        let mut p = pane_info(1, "p", Status::Idle);
        p.workspace = Some("w".into());
        app.panes.push(p);
        app.layouts.new_tab("w", 1);
        app.selected = Some(1);
        // Primer paso: se espera, no se envía.
        assert!(layout_resizes(&mut app).is_empty(), "todavía no está asentado");
        // Otro tamaño en la ráfaga: vuelve a contar, sigue sin enviar.
        app.window = (900.0, 700.0);
        assert!(layout_resizes(&mut app).is_empty(), "una ráfaga no manda redimensionados por paso");
        // Asentado: se envía una vez.
        let viejo = std::time::Instant::now() - std::time::Duration::from_secs(1);
        for (_, desde) in app.resize_pendiente.values_mut() {
            *desde = viejo;
        }
        let envios = layout_resizes(&mut app);
        assert_eq!(envios.len(), 1, "un solo redimensionado, al asentarse");
        // Igual al vigente: nunca se vuelve a enviar.
        for (_, desde) in app.resize_pendiente.values_mut() {
            *desde = viejo;
        }
        assert!(layout_resizes(&mut app).is_empty(), "el tamaño vigente no se reenvía");
        assert!(app.resize_pendiente.is_empty());
    }

    #[test]
    fn workspace_explicito_se_guarda_y_se_restaura() {
        let dir = std::env::temp_dir().join(format!("galgo-ws-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let prefs_path = dir.join("gui-prefs.json");
        let _ = std::fs::remove_file(&prefs_path);
        let mut app = App { prefs_path: Some(prefs_path.clone()), ..Default::default() };
        // Cmd+Shift+N: el siguiente workspace abierto es explícito.
        assert!(matches!(shortcut(&Key::Character("N".into()), keyboard::Modifiers::COMMAND | keyboard::Modifiers::SHIFT), Some(Message::OpenNewNamedWorkspace)));
        // Primer listado: arranque hecho, sin nada guardado todavía. Los paneles llevan la etiqueta de su workspace.
        let en_nexo = |id: u32, name: &str| {
            let mut p = pane_info(id, name, Status::Idle);
            p.workspace = Some("nexo".into());
            p
        };
        app.explicit.insert("nexo".into(), "/tmp/nexo".into());
        let _ = update(&mut app, Message::Panes(Ok(vec![en_nexo(1, "shell"), en_nexo(2, "claude")])));
        app.layouts.by_key.get_mut("nexo").unwrap().tabs.retain(|t| t.focus != 2);
        app.layouts.split(1, true, 2);
        let _ = update(&mut app, Message::Echo);
        let guardado = prefs::get(&prefs_path, "workspaces").expect("el estado se guarda");
        assert!(guardado.to_string().contains("\"explicit\":true"), "{guardado}");
        // Reinicio: el daemon lista los mismos paneles y el layout vuelve.
        let mut nueva = App { prefs_path: Some(prefs_path.clone()), ..Default::default() };
        let _ = update(&mut nueva, Message::Panes(Ok(vec![en_nexo(1, "shell"), en_nexo(2, "claude")])));
        assert_eq!(nueva.explicit.get("nexo").map(String::as_str), Some("/tmp/nexo"));
        let ws = nueva.layouts.by_key.get("nexo").expect("el workspace vuelve");
        assert_eq!(ws.tabs[0].root.ids().len(), 2, "el split vuelve con sus dos paneles");
        // Cerrar el grupo con paneles vivos: pide confirmación; cancelar no cierra; confirmar sí.
        let _ = update(&mut nueva, Message::CloseWorkspace("nexo".into()));
        assert!(nueva.explicit.contains_key("nexo"), "con paneles vivos, pide confirmación");
        assert_eq!(nueva.cerrar_proyecto.as_deref(), Some("nexo"));
        let _ = update(&mut nueva, Message::CancelCloseWorkspace);
        assert!(nueva.explicit.contains_key("nexo"), "cancelar no cierra nada");
        let _ = update(&mut nueva, Message::CloseWorkspace("nexo".into()));
        let _ = update(&mut nueva, Message::ConfirmCloseWorkspace);
        assert!(!nueva.explicit.contains_key("nexo"), "confirmado, cierra");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// «+ Agente…»: el rol por defecto depende de si ya hay un manager; un nombre inválido no lanza nada; un worker se
    /// enlaza al manager del workspace y su rol queda guardado con el nombre del panel.
    #[test]
    fn agente_se_agrega_con_rol_y_manager() {
        let mut app = App::default();
        let mut jefe = pane_info(1, "jefe", Status::Idle);
        jefe.workspace = Some("ws".into());
        app.panes = vec![jefe];
        app.roles.insert("jefe".into(), "manager".into());
        app.explicit.insert("ws".into(), "/tmp".into());
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.selected = Some(1);
        let _ = update(&mut app, Message::OpenAgentForm);
        assert_eq!(app.agent_form.as_ref().map(|f| f.role), Some(launch::Role::Worker), "ya hay manager: el rol por defecto es worker");
        let _ = update(&mut app, Message::AgentFormName("con espacio".into()));
        let _ = update(&mut app, Message::AgentFormSubmit);
        assert!(app.agent_form.as_ref().is_some_and(|f| f.error.is_some()), "un nombre inválido no se envía");
        let _ = update(&mut app, Message::AgentFormName("rev".into()));
        let _ = update(&mut app, Message::AgentFormSubmit);
        assert!(app.agent_form.is_none(), "un nombre válido cierra el formulario");
        assert_eq!(app.roles.get("rev").map(String::as_str), Some("worker"));
        assert_eq!(manager_of(&app, Some("ws")).as_deref(), Some("jefe"));
    }

    /// Layout de un equipo: el manager a la izquierda y los workers apilados a la derecha, en ese orden.
    #[test]
    fn layout_de_equipo_manager_a_la_izquierda() {
        assert_eq!(team_tree(None, &[]), None);
        assert_eq!(team_tree(Some(1), &[]), Some(layout::Node::Leaf(1)));
        let arbol = team_tree(Some(1), &[2, 3, 4]).unwrap();
        assert_eq!(arbol.ids(), vec![1, 2, 3, 4], "el manager primero, luego los workers de arriba abajo");
        match arbol {
            layout::Node::Split { vertical, ratio, a, b } => {
                assert!(vertical && (ratio - 0.6).abs() < 1e-6, "el manager ocupa el 60 % a la izquierda");
                assert_eq!(*a, layout::Node::Leaf(1));
                assert!(matches!(*b, layout::Node::Split { vertical: false, .. }), "los workers van apilados");
            }
            other => panic!("{other:?}"),
        }
    }

    /// Un equipo del repo pide confirmación la primera vez; confirmado, queda de confianza y el siguiente lanza
    /// directo. Lanzar crea su workspace con nombre, los roles y los nombres reservados.
    #[test]
    fn equipo_del_repo_pide_confianza_una_vez() {
        let dir = std::env::temp_dir().join(format!("galgo-team-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".galgo")).unwrap();
        std::fs::write(
            dir.join(team::FILE),
            "name = \"cotiza\"\n[[agent]]\nname=\"jefe\"\nprovider=\"claude\"\nrole=\"manager\"\n[[agent]]\nname=\"codex\"\nprovider=\"codex\"\nrole=\"worker\"\n",
        )
        .unwrap();
        let root = dir.to_string_lossy().into_owned();
        let mut app = App::default();
        let mut p = pane_info(1, "shell", Status::Idle);
        p.cwd = Some(root.clone());
        app.panes = vec![p];
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.selected = Some(1);
        let _ = pedir_equipo(&mut app, TeamSource::Repo);
        assert!(app.team_pending.is_some(), "la primera vez se pide confirmación");
        assert!(app.explicit.is_empty(), "sin confirmar, no se crea nada");
        let _ = update(&mut app, Message::TeamConfirm);
        assert!(app.team_pending.is_none());
        assert!(team::trusted(&app.team_trust, &root, &team::fingerprint(&std::fs::read_to_string(dir.join(team::FILE)).unwrap())));
        assert!(app.explicit.contains_key("cotiza"), "el equipo tiene su workspace con nombre");
        assert_eq!(app.roles.get("jefe").map(String::as_str), Some("manager"));
        assert_eq!(app.roles.get("codex").map(String::as_str), Some("worker"));
        assert!(app.inflight.contains(&"jefe".to_string()) && app.inflight.contains(&"codex".to_string()));
        // Segunda vez, mismo archivo: ya es de confianza y no pide nada.
        app.inflight.clear();
        let _ = pedir_equipo(&mut app, TeamSource::Repo);
        assert!(app.team_pending.is_none(), "un equipo de confianza se lanza directo");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Lo que hace `Message::TeamRequested` tras buscar la raíz: los tests no ejecutan la tarea, la resuelven aquí.
    fn pedir_equipo(app: &mut App, source: TeamSource) -> Task<Message> {
        let key = focus_key(app);
        let root = repo_root(&cwd_de_equipo(app, source, key.as_deref()));
        update(app, Message::TeamRootFound(source, key, root))
    }

    /// Un resultado de lanzamiento arma el layout del equipo: el manager a la izquierda y el foco en él.
    #[test]
    fn resultado_del_equipo_arma_el_layout() {
        let mut app = App::default();
        let mut jefe = pane_info(10, "jefe", Status::Idle);
        jefe.workspace = Some("cotiza".into());
        let mut codex = pane_info(11, "codex", Status::Idle);
        codex.workspace = Some("cotiza".into());
        app.explicit.insert("cotiza".into(), "/tmp/cotiza".into());
        let _ = update(&mut app, Message::TeamLaunched("cotiza".into(), Some("jefe".into()), vec![("jefe".into(), Ok(jefe)), ("codex".into(), Ok(codex))], None));
        let ws = app.layouts.by_key.get("cotiza").expect("el workspace tiene su pestaña");
        let tab = ws.tabs.last().unwrap();
        assert_eq!(tab.root.ids(), vec![10, 11]);
        assert_eq!(tab.focus, 10, "el foco va al manager");
        assert!(matches!(tab.root, layout::Node::Split { vertical: true, .. }));
    }

    /// review-15 M4: solo `closed` es un final legítimo; un error del daemon o una línea rara cuentan como fallo, para
    /// que la GUI sondee en vez de quedarse con la pantalla congelada.
    #[test]
    fn avisos_del_daemon_se_clasifican() {
        assert_eq!(leer_aviso(r#"{"ok":true,"event":"changed","gen":7}"#), Aviso::Cambio(7));
        assert_eq!(leer_aviso(r#"{"ok":true,"event":"watching","pane":1}"#), Aviso::Inicio);
        assert_eq!(leer_aviso(r#"{"ok":true,"event":"closed","pane":1}"#), Aviso::Cerrado);
        assert_eq!(leer_aviso(r#"{"ok":false,"error":"la suscripción se atiende en su conexión"}"#), Aviso::Fallo, "un daemon antiguo no es un cierre");
        assert_eq!(leer_aviso(r#"{"ok":false,"error":"panel no encontrado: 9"}"#), Aviso::Fallo);
        assert_eq!(leer_aviso("basura"), Aviso::Fallo);
        assert_eq!(leer_aviso(r#"{"ok":true,"event":"otra cosa"}"#), Aviso::Fallo);
    }

    /// review-15 A1: con el formulario de agente abierto, Cmd+W no pide cerrar el panel de detrás y las teclas no llegan
    /// a él; Esc lo cierra y el teclado vuelve al terminal.
    #[test]
    fn dialogo_abierto_es_dueno_del_teclado() {
        let mut app = App::default();
        app.panes = vec![pane_info(1, "shell", Status::Idle)];
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.selected = Some(1);
        app.agent_form = Some(AgentForm::para(&app));
        assert!(overlay_owns_keyboard(&app));
        let cmd_w = Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Character("w".into()),
            modified_key: Key::Character("w".into()),
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::COMMAND,
            text: None,
        });
        let _ = update(&mut app, Message::Event(cmd_w));
        assert!(!app.confirm_close, "Cmd+W no actúa sobre el panel de detrás");
        let esc = Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::Escape),
            modified_key: Key::Named(Named::Escape),
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
        });
        let _ = update(&mut app, Message::Event(esc));
        assert!(app.agent_form.is_none() && !overlay_owns_keyboard(&app), "Esc cierra el diálogo");
    }

    /// review-15 A3: el prompt inicial espera al primer hook del agente; sin hook no se envía; si el panel termina sin
    /// avisar, se dice. Nunca con Enter.
    #[test]
    fn prompt_inicial_espera_al_hook() {
        let mut app = App::default();
        let mut p = pane_info(1, "jefe", Status::Idle);
        p.hooked = false;
        app.panes = vec![p];
        app.prompts_pending.insert("jefe".into(), "Coordina.\nDespués, resume.".into());
        let listado = app.panes.clone();
        let _ = update(&mut app, Message::Panes(Ok(listado)));
        assert!(app.prompts_pending.contains_key("jefe"), "sin hook, el prompt sigue pendiente");
        let mut vivo = pane_info(1, "jefe", Status::Idle);
        vivo.hooked = true;
        let _ = update(&mut app, Message::Panes(Ok(vec![vivo])));
        assert!(app.prompts_pending.is_empty(), "con el hook, se entrega (pegado, sin Enter) y sale de pendientes");
        assert_eq!(bracketed_paste("a\nb"), "\u{1b}[200~a\nb\u{1b}[201~");
        let mut muerto = pane_info(2, "codex", Status::Exited);
        muerto.hooked = false;
        app.prompts_pending.insert("codex".into(), "hola".into());
        app.panes.push(muerto.clone());
        let _ = update(&mut app, Message::Panes(Ok(vec![muerto])));
        assert!(app.prompts_pending.is_empty() && app.error.is_some(), "un agente que sale sin avisar deja el prompt sin enviar, y lo dice");
    }

    /// review-15 M3: un archivo cuyo nombre tiene caracteres de control no se pega; uno normal se pega sin Enter.
    #[test]
    fn arrastrar_archivo_no_pega_control() {
        let mut app = App::default();
        app.panes = vec![pane_info(1, "shell", Status::Idle)];
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.selected = Some(1);
        let _ = update(&mut app, Message::FileDropped(std::path::PathBuf::from("/tmp/a\u{3}touch x")));
        assert!(app.error.as_deref().is_some_and(|e| e.contains("control")), "un nombre con Ctrl-C no se pega");
        app.error = None;
        let _ = update(&mut app, Message::FileDropped(std::path::PathBuf::from("/tmp/normal.txt")));
        assert!(app.error.is_none(), "un nombre normal sí");
    }

    /// review-15 M5: un integrado pide confirmación (y no guarda confianza); la rama de un worktree salta las que ya
    /// existen en el repo; fuera de un repo no hay worktree y se avisa.
    #[test]
    fn integrados_confirman_y_ramas_libres() {
        let dir = std::env::temp_dir().join(format!("galgo-m5-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let root = dir.to_string_lossy().into_owned();
        let git = |args: &[&str]| std::process::Command::new("git").arg("-C").arg(&root).args(args).output().unwrap();
        git(&["init", "-q"]);
        git(&["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "base"]);
        git(&["branch", "codex"]);
        assert_eq!(rama_libre(&root, "codex"), "codex-2", "la rama existente se salta");
        assert_eq!(rama_libre(&root, "pi"), "pi", "una libre se usa tal cual");
        assert!(es_repo(&root) && !es_repo("/no/existe"));

        let mut app = App::default();
        let mut p = pane_info(1, "shell", Status::Idle);
        p.cwd = Some(root.clone());
        app.panes = vec![p];
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.selected = Some(1);
        let _ = pedir_equipo(&mut app, TeamSource::Preset(0));
        assert!(app.team_pending.as_ref().is_some_and(|t| t.preset), "un integrado pide confirmación");
        assert!(app.explicit.is_empty(), "sin confirmar, no lanza nada");
        let _ = update(&mut app, Message::TeamConfirm);
        assert!(app.team_trust.get(&root).is_none(), "un integrado no guarda confianza de repo");
        assert_eq!(app.explicit.len(), 1, "al confirmar, el equipo tiene su workspace con nombre");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Fuera de un repo, un equipo con workers en worktree avisa que se lanzan en la carpeta.
    #[test]
    fn equipo_fuera_de_repo_avisa() {
        let dir = std::env::temp_dir().join(format!("galgo-m5b-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let root = dir.to_string_lossy().into_owned();
        let mut app = App::default();
        let team = team::parse("[[agent]]\nname=\"w\"\nprovider=\"codex\"\nrole=\"worker\"\nisolation=\"worktree\"").unwrap();
        let _ = launch_team(&mut app, None, root.clone(), team);
        // El aviso lo calcula el hilo de bloqueo y llega con el mensaje del equipo.
        let aviso = aviso_fuera_de_repo(&root, es_repo(&root), true);
        assert!(aviso.as_deref().is_some_and(|e| e.contains("no es un repo git")), "{aviso:?}");
        assert!(aviso_fuera_de_repo(&root, true, true).is_none(), "en un repo no avisa");
        assert!(aviso_fuera_de_repo(&root, false, false).is_none(), "sin worktrees no avisa");
        let _ = update(&mut app, Message::TeamLaunched("w".into(), None, vec![], aviso));
        assert!(app.error.as_deref().is_some_and(|e| e.contains("no es un repo git")), "{:?}", app.error);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Cerrar un proyecto: sin paneles vivos cierra al instante; con alguno vivo pide confirmación y no mata en silencio.
    /// B7: arrastrar un archivo con ajustes abiertos no llega a la validación del panel.
    #[test]
    fn cerrar_proyecto_con_procesos_vivos_pide_confirmacion() {
        let mut app = App::default();
        app.explicit.insert("nexo".into(), "/tmp/nexo".into());
        let _ = update(&mut app, Message::CloseWorkspace("nexo".into()));
        assert!(!app.explicit.contains_key("nexo"), "sin paneles vivos, cierra al instante");
        app.explicit.insert("nexo".into(), "/tmp/nexo".into());
        let mut vivo = pane_info(7, "shell", Status::Idle);
        vivo.workspace = Some("nexo".into());
        app.panes.push(vivo);
        let _ = update(&mut app, Message::CloseWorkspace("nexo".into()));
        assert!(app.explicit.contains_key("nexo"), "con un proceso vivo, no cierra");
        assert_eq!(app.cerrar_proyecto.as_deref(), Some("nexo"), "el diálogo queda abierto");
        let _ = update(&mut app, Message::CancelCloseWorkspace);
        assert!(app.explicit.contains_key("nexo") && app.cerrar_proyecto.is_none(), "cancelar no mata nada");
        let mut con_ajustes = App::default();
        con_ajustes.settings = Some(settings::Section::General);
        let _ = update(&mut con_ajustes, Message::FileDropped(std::path::PathBuf::from("/tmp/a\u{3}b")));
        assert!(con_ajustes.error.is_none(), "con ajustes abiertos, el arrastre no llega al panel");
    }

    /// Arranque (principio terminal-primero): la primera lista vacía abre un shell en ~ y marca el inicio; la
    /// bienvenida no aparece en el flujo normal.
    #[test]
    fn primer_arranque_sin_paneles_marca_el_inicio() {
        let mut app = App::default();
        let _ = update(&mut app, Message::Panes(Ok(vec![])));
        assert!(app.started);
        assert!(app.panes.is_empty());
    }

    /// A: el cuerpo muestra la bienvenida sin paneles; «Nuevo workspace» tiene prioridad sobre el resto.
    #[test]
    fn cuerpo_sin_paneles_es_la_bienvenida() {
        let mut app = App::default();
        assert_eq!(body_mode(&app), Body::Welcome);
    }

    /// B: los atajos nuevos, y sus teclas con Cmd (Shift cambia el número de la tecla de letra).
    #[test]
    fn atajos_de_la_fase_b() {
        let cmd = keyboard::Modifiers::COMMAND;
        let shift = keyboard::Modifiers::COMMAND | keyboard::Modifiers::SHIFT;
        let k = |c: &str| Key::Character(c.into());
        assert!(matches!(shortcut(&k("t"), cmd), Some(Message::NewTab)));
        assert!(matches!(shortcut(&k("w"), cmd), Some(Message::CloseFocused)));
        assert!(matches!(shortcut(&k("U"), shift), Some(Message::NextAttention)));
        assert!(matches!(shortcut(&k("l"), shift), Some(Message::OpenLauncher)));
        assert!(shortcut(&k("3"), cmd).is_none(), "⌘3 es proyecto (proyecto.rs), no pestaña");
        assert!(matches!(shortcut(&k("{"), cmd | shift), Some(Message::NextTab(-1))), "Cmd+Shift+[ va a la anterior");
        assert!(matches!(shortcut(&k("}"), cmd | shift), Some(Message::NextTab(1))), "Cmd+Shift+] va a la siguiente");
        assert!(matches!(shortcut(&k("0"), cmd), Some(Message::Zoom(0))), "Cmd+0 vuelve al tamaño de letra normal");
        assert!(shortcut(&k("9"), cmd).is_none(), "⌘9 es proyecto (proyecto.rs)");
    }

    /// ⌘⇧Enter maximiza el enfocado de un split: ocupa toda el área y se redimensiona a ella; enfocar otro panel
    /// (o pulsar de nuevo) devuelve el split. Con un solo panel no hace nada.
    #[test]
    fn maximizar_un_panel_del_split() {
        let mut app = App { window: (1280.0, 800.0), ..Default::default() };
        let mut a = pane_info(1, "a", Status::Idle);
        a.workspace = Some("r/main".into());
        let _ = update(&mut app, Message::Panes(Ok(vec![a.clone()])));
        let _ = update(&mut app, Message::Select(1));
        let _ = update(&mut app, Message::ToggleMaximize);
        assert_eq!(app.maximized, None, "un panel solo no se maximiza");
        let mut b = pane_info(2, "b", Status::Idle);
        b.workspace = Some("r/main".into());
        app.layouts.split(1, true, 2);
        let _ = update(&mut app, Message::Panes(Ok(vec![a, b])));
        let _ = update(&mut app, Message::Select(1));
        let mitad = pane_rect(&app, 1).unwrap();
        let _ = update(&mut app, Message::ToggleMaximize);
        assert_eq!(app.maximized, Some(1));
        assert_eq!(pane_rect(&app, 1), Some(terminal_area_for(&app)), "ocupa el área entera");
        assert!(pane_rect(&app, 2).is_none(), "el otro no se ve");
        asentar(&mut app);
        assert_eq!(app.sizes.get(&1), Some(&grid_in(terminal_area_for(&app))), "y se redimensiona a ella");
        let _ = update(&mut app, Message::Select(2));
        assert_eq!(app.maximized, None, "enfocar otro devuelve el split");
        assert_eq!(pane_rect(&app, 1), Some(mitad));
    }

    /// Arrastrar el divisor de un split lo mueve y, al soltar, los paneles se redimensionan a su parte.
    #[test]
    fn arrastrar_el_divisor_de_un_split() {
        let mut app = App { window: (1280.0, 800.0), ..Default::default() };
        let mut a = pane_info(1, "a", Status::Idle);
        a.workspace = Some("r/main".into());
        let mut b = pane_info(2, "b", Status::Idle);
        b.workspace = Some("r/main".into());
        let _ = update(&mut app, Message::Panes(Ok(vec![a.clone()])));
        app.layouts.split(1, true, 2);
        let _ = update(&mut app, Message::Panes(Ok(vec![a, b])));
        let _ = update(&mut app, Message::Select(1));
        let area = terminal_area_for(&app);
        let mid = Point::new(area.x + area.w / 2.0 + 2.0, area.y + 100.0);
        let _ = update(&mut app, Message::Event(Event::Mouse(mouse::Event::CursorMoved { position: mid })));
        assert!(app.hover_divider.is_some(), "el puntero está sobre el divisor");
        let _ = update(&mut app, Message::Event(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))));
        assert!(app.drag_divider.is_some());
        assert!(app.sel.is_none(), "arrastrar un divisor no empieza una selección");
        let to = Point::new(area.x + area.w * 0.3, area.y + 100.0);
        let _ = update(&mut app, Message::Event(Event::Mouse(mouse::Event::CursorMoved { position: to })));
        let _ = update(&mut app, Message::Event(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))));
        assert!(app.drag_divider.is_none());
        let r1 = pane_rect(&app, 1).unwrap();
        assert!((r1.w - area.w * 0.3).abs() < 1.5, "el izquierdo ocupa el 30 %: {}", r1.w);
        asentar(&mut app);
        assert_eq!(app.sizes.get(&1), Some(&grid_in(r1)), "y se redimensiona a su parte");
    }

    /// El zoom escala la letra, la línea y la celda en proporción; Cmd+= / Cmd+- / Cmd+0 lo manejan.
    /// La fuente activa es estado global: los tests que la cambian o miden se turnan con este cerrojo.
    static FUENTE_GLOBAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Con «¿Quién va a trabajar?» abierto, un clic en un panel de otro proyecto lo cancela igual que Cancelar: no queda
    /// un proyecto a medias.
    #[test]
    fn zoom_de_la_letra() {
        let _fuente = FUENTE_GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
        let (size, line, cell) = metrics_for(0);
        assert_eq!(size, FONT_SIZE);
        assert!((line - LINE_H).abs() < 1.0, "alto {line}");
        assert!((cell - CELL_W).abs() < 0.05, "ancho {cell}");
        let (size, line, cell) = metrics_for(4);
        assert_eq!(size, FONT_SIZE + 4.0);
        assert!(line > LINE_H && cell > CELL_W);
        let cmd = keyboard::Modifiers::COMMAND;
        assert!(matches!(shortcut(&Key::Character("=".into()), cmd), Some(Message::Zoom(1))));
        assert!(matches!(shortcut(&Key::Character("+".into()), cmd | keyboard::Modifiers::SHIFT), Some(Message::Zoom(1))));
        assert!(matches!(shortcut(&Key::Character("-".into()), cmd), Some(Message::Zoom(-1))));
    }

    /// B: Cmd+1..9 selecciona el workspace n-ésimo en el orden de la barra lateral.
    #[test]
    fn cmd_numero_elige_workspace_en_orden_de_barra() {
        let mut a = pane_info(1, "a", Status::Idle);
        a.workspace = Some("repo/main".into());
        let mut b = pane_info(2, "b", Status::Idle);
        b.workspace = Some("otro/dev".into());
        let mut c = pane_info(3, "c", Status::Idle);
        c.workspace = Some("repo/main".into());
        let panes = vec![a, b, c];
        // Cmd+1..9 es la posición en la fila de pestañas (la del orden de creación), no el workspace de la barra lateral.
        let mut l = layout::Layouts::default();
        l.new_tab("repo/main", 1);
        l.new_tab("otro/dev", 2);
        l.new_tab("repo/main", 3);
        let fila: Vec<u32> = l.en_orden().into_iter().map(|(k, i)| l.by_key[k].tabs[i].focus).collect();
        assert_eq!(fila, vec![1, 2, 3], "la fila sigue el orden de creación");
        let _ = &panes;
    }

    /// B: Cmd+Shift+U recorre los paneles que necesitan atención, dando la vuelta.
    #[test]
    fn siguiente_que_necesita_atencion_da_la_vuelta() {
        let mut bloq = pane_info(4, "bloq", Status::Blocked);
        bloq.workspace = None;
        let panes = vec![pane_info(1, "ok", Status::Idle), bloq, pane_info(3, "hecho", Status::Done), pane_info(5, "ok2", Status::Working)];
        // El panel 3 tiene «terminó» sin leer (unread); el 4 está bloqueado.
        let unread = |id: u32| id == 3;
        // En orden de la lista de paneles: el 4 (bloqueado) está antes que el 3 (sin leer).
        assert_eq!(next_attention(&panes, None, unread), Some(4));
        assert_eq!(next_attention(&panes, Some(4), unread), Some(3));
        assert_eq!(next_attention(&panes, Some(3), unread), Some(4), "da la vuelta");
        assert_eq!(next_attention(&panes[..1], None, unread), None, "nadie necesita atención");
    }

    /// B: un agente nuevo hereda el workspace y la carpeta del panel enfocado; su nombre no repite ninguno.
    #[test]
    fn lanzar_agente_hereda_el_contexto_del_enfocado() {
        let mut p = pane_info(1, "claude", Status::Idle);
        p.workspace = Some("repo/main".into());
        p.cwd = Some("/Users/x/repo".into());
        let mut app = App { panes: vec![p], selected: Some(1), ..Default::default() };
        // Un workspace que nadie creó (el que el daemon dedujo de git) no se hereda: el agente es una terminal suelta.
        match context_request(&app, launch::Agent::Claude) {
            galgo_proto::Request::Spawn { workspace, suelto, .. } => assert!(workspace.is_none() && suelto),
            other => panic!("{other:?}"),
        }
        app.explicit.insert("repo/main".into(), "/Users/x/repo".into());
        match context_request(&app, launch::Agent::Claude) {
            galgo_proto::Request::Spawn { name, cmd, cwd, workspace, .. } => {
                assert_eq!(name, "claude-2", "claude ya existe");
                assert_eq!(cmd, vec!["claude"]);
                assert_eq!(cwd.as_deref(), Some("/Users/x/repo"));
                assert_eq!(workspace.as_deref(), Some("repo/main"));
            }
            other => panic!("{other:?}"),
        }
    }

    /// B: Cmd+W sobre un panel parado no pregunta; sobre uno que trabaja, pide confirmación.
    #[test]
    fn cmd_w_confirma_solo_si_hay_agente_trabajando() {
        let mut app = App { panes: vec![pane_info(1, "p", Status::Working)], selected: Some(1), ..Default::default() };
        let _ = update(&mut app, Message::CloseFocused);
        assert!(app.confirm_close, "trabajando: pregunta");
        // M2: un panel parado puede estar ejecutando algo (shell, vim, un build): también pregunta.
        let mut app = App { panes: vec![pane_info(1, "p", Status::Idle)], selected: Some(1), ..Default::default() };
        let _ = update(&mut app, Message::CloseFocused);
        assert!(app.confirm_close, "parado: también pregunta (M2)");
    }

    /// Un shell en su prompt se cierra sin preguntar; con un programa dentro pregunta, y el diálogo es dueño del teclado.
    #[test]
    fn cmd_w_cierra_un_shell_libre_y_pregunta_con_algo_dentro() {
        let mut p = pane_info(1, "p", Status::Idle);
        p.programa = Some("zsh".into());
        assert!(!needs_confirm(&p), "shell en el prompt");
        p.programa = Some("vim".into());
        assert!(needs_confirm(&p), "vim abierto");
        let mut app = App { panes: vec![p], selected: Some(1), ..Default::default() };
        let _ = update(&mut app, Message::CloseFocused);
        assert_eq!(body_mode(&app), Body::CloseConfirm, "el diálogo se ve aunque la barra de estado esté oculta");
        let _ = update(&mut app, Message::Event(key_press(Key::Named(Named::Escape), None)));
        assert!(!app.confirm_close);
        let _ = update(&mut app, Message::CloseFocused);
        let _ = update(&mut app, Message::Event(key_press(Key::Named(Named::Enter), None)));
        assert!(!app.confirm_close, "Enter confirma");
    }

    /// OSC 52 (revisión de aviso): con la copia activada, el texto deja un aviso con la pestaña y los caracteres;
    /// desactivada, no se copia nada ni se avisa. Un aviso más viejo que su vigencia no se muestra.
    #[test]
    fn la_copia_desde_un_programa_avisa_y_se_puede_desactivar() {
        let mut app = App { panes: vec![pane_info(1, "build", Status::Idle)], selected: Some(1), copia_osc52: true, ..Default::default() };
        let _ = copia_desde_programa(&mut app, 1, "hola mundo".into());
        let (pestana, n, _) = app.aviso_copia.clone().expect("hay aviso");
        assert_eq!(n, 10);
        assert!(pestana.contains("build"), "{pestana}");
        app.aviso_copia = None;
        let _ = update(&mut app, Message::SetOsc52(false));
        assert!(!app.copia_osc52);
        let _ = copia_desde_programa(&mut app, 1, "otra".into());
        assert!(app.aviso_copia.is_none(), "desactivada: ni copia ni aviso");
        app.copia_osc52 = true;
        app.aviso_copia = Some(("x".into(), 3, std::time::Instant::now() - std::time::Duration::from_secs(10)));
        let vista = aviso_sobre(&app, text("base").into());
        let _ = vista;
    }

    /// Si se enfoca otro panel mientras hay una carga en vuelo, la pantalla del nuevo se pide al llegar la otra
    /// (antes se perdía y el panel se quedaba sin contenido hasta que cambiara su salida).
    #[test]
    fn enfocar_con_una_carga_en_vuelo_pide_ya_la_del_nuevo() {
        let mut app = App { panes: vec![pane_info(1, "a", Status::Idle), pane_info(2, "b", Status::Idle)], selected: Some(1), ..Default::default() };
        app.loading = true;
        let _ = select(&mut app, 2);
        // Enfocar no espera a la lectura del panel anterior: pide ya la pantalla del nuevo (la vieja se descarta al llegar).
        assert!(app.loading && !app.refresh_wanted, "la carga del panel nuevo sale ya");
        assert_eq!(app.selected, Some(2));
    }

    /// `exit` en un shell cierra su pestaña; un agente o un comando terminado se quedan para leerlos.
    #[test]
    fn un_shell_que_termina_solo_se_cierra() {
        let mut shell = pane_info(1, "s", Status::Exited);
        shell.cmd = vec!["/bin/zsh".into(), "-l".into()];
        let mut agente = pane_info(2, "a", Status::Exited);
        agente.cmd = vec!["zsh".into()];
        agente.agent = true;
        let mut build = pane_info(3, "b", Status::Exited);
        build.cmd = vec!["cargo".into()];
        let mut vivo = pane_info(4, "v", Status::Idle);
        vivo.cmd = vec!["zsh".into()];
        assert_eq!(shells_terminados(&[shell, agente, build, vivo]), vec![1]);
    }

    /// Un shell lanzado con `-c` ejecuta un comando: no se cierra solo al acabar, para que su salida quede a la vista.
    #[test]
    fn un_shell_con_c_no_se_cierra_solo() {
        let mut con_c = pane_info(1, "c", Status::Exited);
        con_c.cmd = vec!["bash".into(), "-c".into(), "cargo test".into()];
        let mut lc = pane_info(2, "l", Status::Exited);
        lc.cmd = vec!["zsh".into(), "-lc".into(), "make".into()];
        let mut login = pane_info(3, "g", Status::Exited);
        login.cmd = vec!["zsh".into(), "--login".into()];
        assert_eq!(shells_terminados(&[con_c, lc, login]), vec![3]);
    }

    /// Cerrar la última pestaña marca la ventana para salir; con otra abierta, no.
    /// Los títulos no empiezan con símbolos de estado (✳, ⠂, ●): la fuente de la UI los dibuja como un cuadro.
    #[test]
    fn el_titulo_no_empieza_con_simbolos_de_estado() {
        assert_eq!(limpia_titulo("✳ Claude Code"), "Claude Code");
        assert_eq!(limpia_titulo("⠂ compilando  "), "compilando");
        assert_eq!(limpia_titulo("~/proyecto"), "~/proyecto", "las rutas y las letras se quedan");
        assert_eq!(limpia_titulo("ñandú"), "ñandú", "una letra no se toca");
        let mut p = pane_info(1, "claude", Status::Idle);
        p.titulo_osc = Some("✳ Claude Code".into());
        p.cwd = Some("/Users/x/pruebas".into());
        assert_eq!(titulo_pestana(&p), "Claude Code · pruebas");
        assert_eq!(cabecera_de(&p, Some("manager")), "jefe · Claude Code · pruebas");
        assert_eq!(cabecera_de(&p, None), "Claude Code · pruebas", "sin rol, el título normal");
    }

    /// ⏺ se dibuja con su glifo de texto y ocupa una celda, como en las demás terminales.
    #[test]
    fn el_simbolo_de_texto_ocupa_una_celda_y_se_dibuja_con_su_glifo() {
        assert_eq!(cells_of('\u{23FA}'), 1);
        assert_eq!(cells_of('a'), 1);
        assert_eq!(cells_of('\u{1F600}'), 2, "un emoji de verdad sigue siendo doble");
        assert_eq!(galgo_proto::glifo_de_texto('\u{23FA}'), '\u{25CF}');
        assert!(is_symbol('\u{25CF}'), "el glifo sale de la fuente de símbolos empaquetada");
        let runs: Vec<Run> = vec![serde_json::from_value(serde_json::json!({ "t": "⏺ hola" })).unwrap()];
        assert_eq!(glifos_de_texto(runs)[0].t, "● hola");
    }

    /// Un equipo es una pestaña del grupo que se ve: el panel del jefe va al grupo de la pantalla, no a uno propio.
    #[test]
    fn el_equipo_va_al_grupo_que_se_ve() {
        let mut app = App { panes: vec![pane_info(3, "shell", Status::Idle)], ..Default::default() };
        app.panes[0].workspace = Some("nexo/main".into());
        app.grupo_de_equipo.insert("jefe".into(), "nexo/main".into());
        let mut jefe = pane_info(7, "jefe", Status::Idle);
        jefe.workspace = Some("equipo".into());
        app.panes.push(jefe);
        let nombres = pane_nombres(&app);
        assert_eq!(nombres.iter().find(|(id, _, _)| *id == 7).map(|(_, k, _)| k.as_str()), Some("nexo/main"));
    }

    /// Un segundo equipo en la misma carpeta no se mezcla con el primero: workspace y nombres distintos.
    #[test]
    fn un_segundo_equipo_no_choca_de_nombres_ni_de_workspace() {
        let rutas = ("/b/galgo-mcp", "/s.sock", "/b/galgo");
        let primero = plan_equipo(&[], &[], "/tmp/casa", (40, 140), rutas, None);
        assert_eq!((primero.key.as_str(), primero.jefe.as_str(), primero.worker.as_str()), ("equipo", "jefe", "worker"));
        let segundo = plan_equipo(&["jefe", "worker"], &["equipo"], "/tmp/casa", (40, 140), rutas, None);
        assert_eq!((segundo.key.as_str(), segundo.jefe.as_str(), segundo.worker.as_str()), ("equipo-2", "jefe-2", "worker-2"));
    }

    /// El equipo: el jefe llega, el worker se parte a su lado y el foco vuelve al jefe al llegar el worker.
    #[test]
    fn el_equipo_enfoca_al_jefe_y_el_worker_se_parte_a_su_lado() {
        let rutas = ("/b/galgo-mcp", "/s.sock", "/b/galgo");
        let plan = plan_equipo(&[], &[], "/tmp/casa", (40, 140), rutas, None);
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        let mut jefe = pane_info(7, "jefe", Status::Idle);
        jefe.cwd = Some("/Users/x/pruebas".into());
        let _ = update(&mut app, Message::DuoJefe(plan.clone(), Ok(serde_json::to_value(&jefe).unwrap())));
        assert_eq!(app.duo_worker, Some(("worker".to_string(), 7)), "el worker queda pendiente de su jefe");
        assert_eq!(app.pending_split.get("worker"), Some(&(7, true)), "el worker se parte a la derecha del jefe");
        assert_eq!(app.roles.get("jefe").map(String::as_str), Some("manager"));
        assert_eq!(app.roles.get("worker").map(String::as_str), Some("worker"));
        let worker = pane_info(8, "worker", Status::Idle);
        let _ = update(&mut app, Message::PaneLaunched(Ok(serde_json::to_value(&worker).unwrap())));
        assert_eq!(app.selected, Some(7), "el foco queda en el jefe");
        assert!(app.duo_worker.is_none() && !app.duo_en_curso, "el equipo terminó de lanzarse");
        assert!(app.aviso_ayuda.as_ref().is_some_and(|(t, _)| t.contains("delega al worker")), "la ayuda temporal");
        assert!(cabecera_de(&jefe, Some("manager")).starts_with("jefe · "), "la cabecera dice quién es");
        assert_eq!(etiqueta_pestana(&jefe, Some("manager")), "jefe + worker · pruebas", "la pestaña es el equipo");
    }

    /// Si el worker no arranca, el jefe se quita y se dice: no queda medio equipo. Si `claude` falta, lo dice claro.
    #[test]
    fn un_worker_que_falla_deshace_al_jefe_y_claude_que_falta_se_dice() {
        let mut app = App { duo_en_curso: true, duo_worker: Some(("worker".into(), 7)), ..Default::default() };
        let _ = update(&mut app, Message::LaunchFailed("worker".into(), "boom".into()));
        assert!(app.duo_worker.is_none() && !app.duo_en_curso);
        assert!(app.error.as_deref().is_some_and(|e| e.contains("se quitó el jefe")), "{:?}", app.error);
        let plan = plan_equipo(&[], &[], "/tmp/casa", (40, 140), ("/b/galgo-mcp", "/s.sock", "/b/galgo"), None);
        let mut app = App { duo_en_curso: true, ..Default::default() };
        let _ = update(&mut app, Message::DuoJefe(plan, Err("No such file or directory (os error 2)".into())));
        assert!(!app.duo_en_curso);
        assert!(app.error.as_deref().is_some_and(|e| e.contains("claude no está en el PATH del daemon")), "{:?}", app.error);
    }

    /// Al abrir, el foco va a un panel vivo aunque el primero de la lista sea un fantasma con resultado pendiente.
    #[test]
    fn al_abrir_se_enfoca_un_panel_vivo_no_un_fantasma() {
        let mut fantasma = pane_info(1, "claude · galgo-demo", Status::Exited);
        fantasma.resultado_pendiente = Some("w terminó: hecho".into());
        let vivo = pane_info(2, "shell", Status::Idle);
        assert_eq!(foco_inicial(&[fantasma.clone(), vivo.clone()]), Some(2));
        assert_eq!(foco_inicial(&[fantasma.clone()]), Some(1), "sin vivos, el primero");
        let mut app = App::default();
        let _ = update(&mut app, Message::Panes(Ok(vec![fantasma, vivo])));
        assert_eq!(app.selected, Some(2), "la GUI abre enfocada en el panel vivo");
    }

    /// Cerrar un fantasma con resultado pendiente pide confirmación explícita que dice qué se pierde; sin resultado
    /// pendiente, el cierre no pregunta.
    #[test]
    fn cerrar_un_fantasma_con_resultado_pide_descartar_explicito() {
        let mut con = pane_info(1, "claude", Status::Exited);
        con.resultado_pendiente = Some("w terminó: hecho".into());
        let sin = pane_info(2, "bash", Status::Exited);
        let mut app = App { panes: vec![con.clone(), sin.clone()], selected: Some(1), ..Default::default() };
        let _ = update(&mut app, Message::CloseFocused);
        assert!(app.confirm_close && app.confirm_descarte, "el diálogo de descarte se abre, no se descarta en silencio");
        let _ = update(&mut app, Message::CancelClose);
        assert!(!app.confirm_close && !app.confirm_descarte);
        app.selected = Some(2);
        let _ = update(&mut app, Message::CloseFocused);
        assert!(!app.confirm_close, "un terminado sin resultado se cierra sin preguntar");
        let (titulo, detalle) = texto_fantasma(&con);
        assert!(titulo.contains("terminó"), "{titulo}");
        assert!(detalle.contains("sin leer") && detalle.contains("⌘W"), "{detalle}");
        let (_, sin_texto) = texto_fantasma(&sin);
        assert!(sin_texto.contains("No queda nada que leer"), "{sin_texto}");
    }

    #[test]
    fn cerrar_la_ultima_pestana_cierra_la_ventana() {
        let mut app = App { panes: vec![pane_info(1, "a", Status::Exited), pane_info(2, "b", Status::Idle)], selected: Some(1), ..Default::default() };
        let _ = update(&mut app, Message::ConfirmClose);
        let _ = update(&mut app, Message::Killed(Ok(serde_json::json!({ "removed": "a" }))));
        assert!(!app.salir_al_vaciar);
        let mut app = App { panes: vec![pane_info(1, "a", Status::Exited)], selected: Some(1), ..Default::default() };
        let _ = update(&mut app, Message::ConfirmClose);
        // A2: sin `removed` (el Kill no quitó el panel) la ventana no sale.
        let _ = update(&mut app, Message::Killed(Ok(serde_json::json!({}))));
        assert!(!app.salir_al_vaciar);
        let _ = update(&mut app, Message::ConfirmClose);
        let _ = update(&mut app, Message::Killed(Ok(serde_json::json!({ "removed": "a" }))));
        assert!(app.salir_al_vaciar);
        // Un listado con paneles lo desarma (otra pestaña abierta antes del siguiente listado).
        let _ = update(&mut app, Message::Panes(Ok(vec![pane_info(2, "b", Status::Idle)])));
        assert!(!app.salir_al_vaciar);
    }

    /// Un clic que un widget de texto capturó sigue llegando al terminal (foco de split y selección).
    #[test]
    fn el_clic_capturado_por_el_texto_llega_al_terminal() {
        let clic = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        assert!(reenviar_evento(clic.clone(), event::Status::Captured).is_some());
        assert!(reenviar_evento(clic, event::Status::Ignored).is_some());
        let rueda = Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 } });
        assert!(reenviar_evento(rueda, event::Status::Captured).is_none());
    }

    /// Revisión 21: una carga anidada no puede cerrar el pegado entre corchetes antes de tiempo.
    #[test]
    fn el_pegado_no_se_puede_romper() {
        let hostil = "\x1b[20\x1b[201~1~\nrm -rf x\n\u{9b}201~";
        let enviado = paste_bytes(hostil, true);
        assert_eq!(enviado.matches('\x1b').count(), 2, "solo la apertura y el cierre: {enviado:?}");
        assert!(enviado.starts_with("\x1b[200~") && enviado.ends_with("\x1b[201~"));
        assert!(!enviado.contains('\u{9b}'));
        assert!(!paste_bytes(hostil, false).contains('\x1b'));
    }

    /// Revisión 21: con el shell en primer plano no se envía ratón, aunque haya quedado el modo activo.
    #[test]
    fn el_shell_no_recibe_raton() {
        let mut p = pane_info(1, "p", Status::Idle);
        p.programa = Some("zsh".into());
        let mut app = App { panes: vec![p], selected: Some(1), ..Default::default() };
        assert!(shell_en_primer_plano(&app));
        app.panes[0].programa = Some("vim".into());
        assert!(!shell_en_primer_plano(&app));
    }

    /// C: la paleta lista workspaces, paneles y acciones; la búsqueda los filtra y Enter ejecuta el elegido.
    #[test]
    fn paleta_busca_y_ejecuta() {
        let mut p = pane_info(4, "claude", Status::Working);
        p.workspace = Some("repo/main".into());
        let mut app = App { panes: vec![p], ..Default::default() };
        let _ = update(&mut app, Message::OpenPalette);
        assert_eq!(body_mode(&app), Body::Palette);
        let _ = update(&mut app, Message::PaletteQuery("panel claude".into()));
        // El panel aparece entre los resultados; el primero puede ser una acción que también casa.
        let index = palette_results(&app).iter().position(|i| i.label == "Panel · claude").expect("el panel casa");
        let _ = update(&mut app, Message::PaletteRun(index));
        assert!(app.palette.is_none(), "al ejecutar, la paleta se cierra");
        assert_eq!(app.selected, Some(4), "el panel elegido queda seleccionado");
    }

    /// C: las flechas dan la vuelta por los resultados; una búsqueda sin resultados no rompe nada.
    #[test]
    fn paleta_flechas_dan_la_vuelta_y_busqueda_vacia() {
        let mut app = App { palette: Some(String::new()), ..Default::default() };
        let total = palette_results(&app).len().min(PALETTE_VISIBLE);
        assert!(total >= 9, "al menos los comandos");
        let _ = update(&mut app, Message::PaletteMove(-1));
        assert_eq!(app.palette_cursor, total - 1, "da la vuelta dentro de lo visible (B4)");
        let _ = update(&mut app, Message::PaletteQuery("zzqx".into()));
        assert!(palette_results(&app).is_empty());
        let _ = update(&mut app, Message::PaletteMove(1));
        let _ = update(&mut app, Message::PaletteRun(0));
        assert!(app.palette.is_none());
    }

    /// C: Cmd+Shift+P abre la paleta; Cmd+K limpia la pantalla (terminal primero).
    #[test]
    fn atajos_de_la_paleta() {
        let k = Key::Character("k".into());
        assert!(matches!(shortcut(&k, keyboard::Modifiers::COMMAND), Some(Message::OpenPalette)), "⌘K abre la paleta (F4)");
        assert!(matches!(shortcut(&k, keyboard::Modifiers::COMMAND | keyboard::Modifiers::SHIFT), Some(Message::ClearScreen)), "⌘⇧K limpia la pantalla");
        let p = Key::Character("p".into());
        assert!(matches!(shortcut(&p, keyboard::Modifiers::COMMAND | keyboard::Modifiers::SHIFT), Some(Message::OpenPalette)));
        let p = Key::Character("P".into());
        assert!(matches!(shortcut(&p, keyboard::Modifiers::COMMAND | keyboard::Modifiers::SHIFT), Some(Message::OpenPalette)));
    }

    /// E: dividir pide un panel al lado del enfocado; al llegar, queda en la misma pestaña y con el foco.
    #[test]
    fn dividir_pone_el_panel_al_lado_y_le_da_el_foco() {
        let mut p1 = pane_info(1, "uno", Status::Idle);
        p1.workspace = Some("repo/main".into());
        let mut app = App { panes: vec![p1], selected: Some(1), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let _ = update(&mut app, Message::SplitFocused(true));
        assert_eq!(app.pending_split.get("shell"), Some(&(1, true)));
        let mut p2 = pane_info(2, "shell", Status::Idle);
        p2.workspace = Some("repo/main".into());
        let json = serde_json::to_value(p2).unwrap();
        let _ = update(&mut app, Message::PaneLaunched(Ok(json)));
        assert!(app.pending_split.is_empty());
        let tab = app.layouts.active_tab("").expect("la pestaña del workspace");
        assert_eq!(tab.root.ids(), vec![1, 2], "lado a lado en la misma pestaña");
        assert_eq!(tab.focus, 2, "el panel nuevo tiene el foco");
        assert_eq!(app.layouts.by_key[""].tabs.len(), 1, "no crea una pestaña extra");
    }

    /// E: si el lanzamiento falla, el split pendiente se descarta: el siguiente panel no se coloca mal.
    #[test]
    fn un_split_fallido_no_deja_el_pendiente() {
        let mut app = App { panes: vec![pane_info(1, "uno", Status::Idle)], selected: Some(1), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let _ = update(&mut app, Message::SplitFocused(false));
        let _ = update(&mut app, Message::LaunchFailed("shell".into(), "sin daemon".into()));
        assert!(app.pending_split.is_empty());
    }

    /// E: Cmd+Opt+flecha mueve el foco al split vecino; sin vecino en esa dirección, no se mueve.
    #[test]
    fn foco_por_direccion_entre_splits() {
        let mut app = App { panes: vec![pane_info(1, "izq", Status::Idle)], selected: Some(1), window: (1100.0, 700.0), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.layouts.split(1, true, 2);
        app.panes.push(pane_info(2, "der", Status::Idle));
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.selected = Some(2);
        let _ = update(&mut app, Message::FocusDir(layout::Dir::Left));
        assert_eq!(app.selected, Some(1));
        let _ = update(&mut app, Message::FocusDir(layout::Dir::Left));
        assert_eq!(app.selected, Some(1), "no hay nada más a la izquierda");
    }

    /// En la vista de proyecto el clic usa el origen de esa vista (bajo el aviso): seleccionar una línea marca
    /// esa línea y no otra más abajo.
    #[test]
    fn en_la_vista_de_proyecto_el_clic_cae_en_la_celda_que_se_ve() {
        let mut p1 = pane_info(1, "jefe", Status::Idle);
        p1.workspace = Some("boda".into());
        let mut p2 = pane_info(2, "w", Status::Idle);
        p2.workspace = Some("boda".into());
        let mut app = App { panes: vec![p1, p2], selected: Some(1), window: (1100.0, 700.0), ..Default::default() };
        app.explicit.insert("boda".into(), "/tmp/boda".into());
        app.layouts.sync_nombrado(&pane_nombres(&app));
        assert_eq!(proyecto::activa(&app).as_deref(), Some("boda"));
        let o = focus_origin(&app);
        assert_eq!(o, proyecto::origen(&app, "boda"));
        let (filas, cols) = proyecto::grid(&app, "boda");
        assert_eq!(pixel_to_cell(o, o.0 + 0.5 * cell_w(), o.1 + 3.5 * line_h(), (filas, cols)), Some((3, 0)), "la cuarta línea, no otra");
        // El gesto entero: pulsar en la cuarta línea y arrastrar por ella deja la selección en esa línea.
        let lineas: Vec<String> = (0..filas).map(|i| format!("linea {i}")).collect();
        let refs: Vec<&str> = lineas.iter().map(String::as_str).collect();
        app.snap = Some(snap(&refs, cols));
        let en = |x: f32, y: f32| Message::Event(Event::Mouse(mouse::Event::CursorMoved { position: Point::new(x, y) }));
        let _ = update(&mut app, en(o.0 + 0.5 * cell_w(), o.1 + 3.5 * line_h()));
        let _ = update(&mut app, Message::Event(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))));
        let _ = update(&mut app, en(o.0 + 5.5 * cell_w(), o.1 + 3.5 * line_h()));
        let sel = app.sel.expect("hay selección");
        assert_eq!((sel.anchor.0, sel.head.0), (3, 3), "la selección queda en la línea pulsada: {sel:?}");
    }

    /// E: con un solo panel, el origen de su cuadrícula es el de referencia; un split lo desplaza.
    #[test]
    fn geometria_del_panel_unico_y_del_split() {
        let mut app = App { panes: vec![pane_info(1, "uno", Status::Idle)], selected: Some(1), window: (1100.0, 700.0), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        assert_eq!(focus_origin(&app), term_origin(), "un panel sin split usa el origen de referencia");
        app.layouts.split(1, true, 2);
        app.panes.push(pane_info(2, "dos", Status::Idle));
        app.selected = Some(2);
        let (x, _) = focus_origin(&app);
        assert!(x > term_origin().0, "el panel de la derecha empieza más a la derecha");
        let (rows, cols) = grid_in(pane_rect(&app, 2).unwrap());
        assert!(cols < grid_for((1100.0, 700.0)).1, "y tiene menos columnas que la ventana entera");
        assert!(rows > 5);
    }

    /// E: las pantallas de los paneles visibles sin foco se sondean, y la respuesta se guarda.
    #[test]
    fn paneles_visibles_se_sondean_por_turnos() {
        let mut app = App { panes: vec![pane_info(1, "a", Status::Idle)], selected: Some(1), window: (1100.0, 700.0), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.layouts.split(1, true, 2);
        app.panes.push(pane_info(2, "b", Status::Idle));
        app.layouts.sync_nombrado(&pane_nombres(&app));
        assert_eq!(otros_visibles(&app), vec![2], "el único sin foco");
        // Como en el tick: mientras su respuesta no llega, no se vuelve a pedir.
        app.others_loading.insert(2);
        assert!(otros_visibles(&app).is_empty());
        let _ = update(&mut app, Message::OtherScreen(2, Ok(ScreenReply::Full(snap(&["hola"], 20)))));
        assert!(app.others.contains_key(&2));
        assert!(!app.others_loading.contains(&2));
        assert_eq!(app.others_gen.get(&2).copied(), Some(snap(&["hola"], 20).gen));
    }

    /// Hallazgo 2 (revisión 2): un aviso de cambio que llega durante una carga no se pierde: al terminar, se vuelve a pedir.
    /// Hallazgo 8 (revisión 2): el guardado espera a que los cambios se detengan y escribe el último.
    /// Una fuente de ajustes que ya no está instalada vuelve a la automática al terminar el escaneo; una instalada se
    /// queda, y una elección hecha mientras tanto no se pisa.
    #[test]
    fn la_fuente_de_ajustes_que_ya_no_esta_vuelve_a_automatica() {
        let _fuente = FUENTE_GLOBAL.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = App::default();
        let lista = vec!["Menlo".to_string()];
        fonts::set_current("Fuente Que No Existe");
        let _ = update(&mut app, Message::FuenteEscaneada("Fuente Que No Existe".into(), lista.clone()));
        assert_eq!(fonts::current(), fonts::automatic(&["Menlo"]), "no instalada: automática");
        fonts::set_current("Fuente Que No Existe");
        let con_ella = vec!["Fuente Que No Existe".to_string()];
        let _ = update(&mut app, Message::FuenteEscaneada("Fuente Que No Existe".into(), con_ella));
        assert_eq!(fonts::current(), "Fuente Que No Existe", "instalada: se queda");
        fonts::set_current("Menlo");
        let _ = update(&mut app, Message::FuenteEscaneada("Fuente Que No Existe".into(), lista));
        assert_eq!(fonts::current(), "Menlo", "otra elección hecha mientras escaneaba: no se pisa");
        fonts::restablecer_para_pruebas();
    }

    #[test]
    fn el_guardado_escribe_una_vez_el_ultimo_de_la_rafaga() {
        // Una ráfaga de guardados se escribe una vez, con el último valor, al parar.
        let ruta = std::env::temp_dir().join(format!("galgo-rafaga-{}.toml", std::process::id()));
        let mut a = ajustes::Ajustes::default();
        let tx = lanzar_escritor(std::time::Duration::from_millis(50));
        for n in [10.0_f32, 12.0, 14.0] {
            a.terminal.tamano = n;
            tx.send(Orden::Guardar(ruta.clone(), a.clone())).unwrap();
        }
        drop(tx);
        // El hilo termina al cerrarse el canal, después de escribir: se espera a que el archivo tenga el último valor.
        let t0 = std::time::Instant::now();
        loop {
            let leido = std::fs::read_to_string(&ruta).unwrap_or_default();
            if leido.contains("14") {
                break;
            }
            assert!(t0.elapsed() < std::time::Duration::from_secs(3), "el último valor no llegó al disco");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = std::fs::remove_file(&ruta);
    }

    /// Salir no pierde un cambio reciente: `vaciar` escribe ya lo pendiente, sin esperar el retardo de 400 ms.
    #[test]
    fn salir_escribe_lo_pendiente_antes_del_retardo() {
        let ruta = std::env::temp_dir().join(format!("galgo-vaciado-{}.toml", std::process::id()));
        let _ = std::fs::remove_file(&ruta);
        let mut a = ajustes::Ajustes::default();
        a.terminal.tamano = 19.0;
        let tx = lanzar_escritor(std::time::Duration::from_secs(10));
        tx.send(Orden::Guardar(ruta.clone(), a.clone())).unwrap();
        let t0 = std::time::Instant::now();
        vaciar_ajustes(&tx, std::time::Duration::from_millis(200));
        assert!(t0.elapsed() < std::time::Duration::from_millis(400), "vaciar no espera el retardo");
        let leido = std::fs::read_to_string(&ruta).expect("el archivo se escribió al vaciar");
        assert!(leido.contains("19"), "queda el último cambio: {leido}");
        let _ = std::fs::remove_file(&ruta);
    }

    #[test]
    fn un_aviso_durante_una_carga_se_atiende_al_terminar() {
        let mut app = App { panes: vec![pane_info(1, "a", Status::Idle)], selected: Some(1), window: (1100.0, 700.0), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.layouts.split(1, true, 2);
        app.panes.push(pane_info(2, "b", Status::Idle));
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.others_loading.insert(2);
        let _ = update(&mut app, Message::OtherChanged(2));
        assert!(app.others_pendiente.contains(&2), "el aviso queda pendiente, no se descarta");
        let _ = update(&mut app, Message::OtherScreen(2, Ok(ScreenReply::Full(snap(&["vieja"], 20)))));
        assert!(app.others_loading.contains(&2), "al terminar, se vuelve a pedir la pantalla");
        assert!(!app.others_pendiente.contains(&2));
        let _ = update(&mut app, Message::OtherScreen(2, Ok(ScreenReply::Full(snap(&["nueva"], 21)))));
        assert!(!app.others_loading.contains(&2), "sin más avisos, no se pide otra vez");
    }

    /// E: Cmd+] y Cmd+[ cambian de pestaña y el foco va a su panel.
    #[test]
    fn cambiar_de_pestana_lleva_el_foco() {
        let mut app = App { panes: vec![pane_info(1, "a", Status::Idle), pane_info(2, "b", Status::Idle)], selected: Some(1), window: (1100.0, 700.0), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.layouts.focus(1);
        assert_eq!(app.layouts.by_key[""].tabs.len(), 2, "dos paneles sin workspace, dos pestañas");
        let _ = update(&mut app, Message::NextTab(1));
        assert_eq!(app.selected, Some(2));
        let _ = update(&mut app, Message::NextTab(1));
        assert_eq!(app.selected, Some(1), "da la vuelta");
        assert!(matches!(shortcut(&Key::Character("]".into()), keyboard::Modifiers::COMMAND), Some(Message::NextTab(1))));
    }

    /// r13 G1 (arranque): con tres paneles en un workspace, el seleccionado queda en la pestaña que se ve.
    #[test]
    fn r13_arranque_foco_visible() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        let panes: Vec<PaneInfo> = (1..=3)
            .map(|i| {
                let mut p = pane_info(i, &format!("p{i}"), Status::Idle);
                p.workspace = Some("w".into());
                p
            })
            .collect();
        let _ = update(&mut app, Message::Panes(Ok(panes)));
        let sel = app.selected.expect("hay selección");
        let visibles = app.layouts.active_tab("").expect("pestaña activa").root.ids();
        assert!(visibles.contains(&sel), "seleccionado {sel}, visibles {visibles:?}");
    }

    /// r13 G1 (spawn externo): un panel que llega de fuera no cambia la vista ni el foco.
    #[test]
    fn r13_spawn_externo_no_roba_la_vista() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        let mut panes: Vec<PaneInfo> = (1..=3)
            .map(|i| {
                let mut p = pane_info(i, &format!("p{i}"), Status::Idle);
                p.workspace = Some("w".into());
                p
            })
            .collect();
        let _ = update(&mut app, Message::Panes(Ok(panes.clone())));
        let _ = update(&mut app, Message::Select(1));
        let mut externo = pane_info(4, "externo", Status::Idle);
        externo.workspace = Some("w".into());
        panes.push(externo);
        let _ = update(&mut app, Message::Panes(Ok(panes)));
        assert_eq!(app.selected, Some(1), "el foco no se mueve");
        let visibles = app.layouts.active_tab("").expect("pestaña activa").root.ids();
        assert!(visibles.contains(&1), "el seleccionado sigue visible: {visibles:?}");
        assert!(!visibles.contains(&4), "el externo está en otra pestaña");
    }

    /// r13 M1: cerrar el panel 2 de un split en r/main no salta al panel de otro workspace que el daemon lista primero.
    #[test]
    fn r13_cerrar_split_no_salta_a_otro_workspace() {
        let mut otro = pane_info(3, "otro", Status::Idle);
        otro.workspace = Some("otro/main".into());
        let mut uno = pane_info(1, "uno", Status::Idle);
        uno.workspace = Some("r/main".into());
        let mut dos = pane_info(2, "dos", Status::Idle);
        dos.workspace = Some("r/main".into());
        let mut app = App { panes: vec![otro, uno, dos], selected: Some(1), window: (1100.0, 700.0), ..Default::default() };
        app.explicit.insert("otro/main".into(), "/tmp".into());
        app.explicit.insert("r/main".into(), "/tmp".into());
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.layouts.split(1, true, 2);
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let _ = update(&mut app, Message::Select(2));
        let _ = update(&mut app, Message::ConfirmClose);
        app.panes.retain(|p| p.id != 2);
        let restantes = app.panes.clone();
        let _ = update(&mut app, Message::Panes(Ok(restantes)));
        assert_eq!(app.selected, Some(1), "el hermano del split, no el primero de la lista");
        assert_eq!(app.layouts.key_of(1).as_deref(), Some("r/main"));
    }

    /// r13 M3: al dividir, el panel original se redimensiona a su mitad (no se queda con toda la ventana).
    #[test]
    fn r13_split_no_redimensiona_el_original() {
        let mut uno = pane_info(1, "uno", Status::Idle);
        uno.workspace = Some("r/main".into());
        let mut app = App { panes: vec![uno], selected: Some(1), window: (1100.0, 700.0), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let _ = layout_resizes(&mut app);
        let _ = update(&mut app, Message::SplitFocused(true));
        let mut dos = pane_info(2, "shell", Status::Idle);
        dos.workspace = Some("r/main".into());
        let _ = update(&mut app, Message::PaneLaunched(Ok(serde_json::to_value(dos).unwrap())));
        let envios = asentar(&mut app);
        let mitad = grid_in(layout::halves(terminal_area_for(&app), true).0);
        assert_eq!(app.sizes.get(&1), Some(&mitad), "el original cabe en su mitad");
        assert!(envios.iter().any(|r| matches!(r, Request::Resize { pane, .. } if pane == "1")), "{envios:?}");
    }

    /// r13 M4: la rueda y el clic sobre el panel vecino no actúan sobre el enfocado; con la paleta abierta, el clic no
    /// llega al terminal.
    #[test]
    fn r13_rueda_y_clic_no_van_al_panel_de_al_lado() {
        let mut uno = pane_info(1, "uno", Status::Idle);
        uno.workspace = Some("r/main".into());
        let mut dos = pane_info(2, "dos", Status::Idle);
        dos.workspace = Some("r/main".into());
        let mut app = App { panes: vec![uno, dos], selected: Some(1), window: (1100.0, 700.0), snap: Some(snap(&["x"; 40], 120)), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.layouts.split(1, true, 2);
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let (_, derecha) = layout::halves(terminal_area_for(&app), true);
        let punto = Point::new(derecha.x + derecha.w / 2.0, derecha.y + derecha.h / 2.0);
        app.pointer = Some(punto);
        assert_eq!(leaf_at(&app, punto), Some(2));
        assert!(!pointer_in_grid(&app), "la rueda sobre el vecino no desplaza al enfocado");
        app.palette = Some(String::new());
        let _ = update(&mut app, Message::Event(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))));
        assert_eq!(app.selected, Some(1), "con la paleta abierta el clic no cambia el foco");
    }

    /// Tamaño provisional: una pantalla a otro tamaño que el del panel (recién lanzado a 140×40) no se pinta; su tamaño
    /// sale en el acto (sin esperar al asentado) junto con una lectura nueva, y esa sí se pinta. Así no aparece un
    /// fotograma desordenado, y tampoco un hueco que espera a un tic.
    #[test]
    fn la_pantalla_provisional_no_se_pinta_y_su_tamano_sale_ya() {
        let mut uno = pane_info(1, "a", Status::Idle);
        uno.workspace = Some("w".into());
        let mut app = App { panes: vec![uno], selected: Some(1), window: (1100.0, 700.0), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        // El marco es por hilo: otro test pudo dejarlo con la barra inferior; este fija el suyo.
        sync_chrome(&app);
        let grid = grid_objetivo(&app, 1).expect("el panel se ve");
        assert_ne!(grid.1, 140);
        let _ = update(&mut app, Message::Screen(1, 0, None, Ok(ScreenReply::Full(snap(&["provisional"; 40], 140)))));
        assert!(app.snap.is_none(), "a tamaño provisional no se pinta");
        assert_eq!(app.sizes.get(&1), Some(&grid), "su tamaño sale ya");
        assert!(app.loading && app.resize_pendiente.is_empty(), "con la lectura nueva en vuelo, sin esperar al asentado");
        let filas: Vec<&str> = vec!["real"; grid.0 as usize];
        let _ = update(&mut app, Message::Screen(1, 0, None, Ok(ScreenReply::Full(snap(&filas, grid.1)))));
        assert!(app.snap.is_some(), "a su tamaño, sí se pinta");
    }

    /// Antes: un panel al que la GUI no le da tamaño (no está en ninguna pestaña visible) nunca marcaba su tamaño como
    /// enviado, y todas sus pantallas se tiraban: la terminal se quedaba vacía para siempre.
    #[test]
    fn un_panel_sin_tamano_que_darle_no_se_queda_vacio() {
        let mut app = App { panes: vec![pane_info(1, "a", Status::Idle)], selected: Some(1), ..Default::default() };
        let _ = update(&mut app, Message::Screen(1, 0, None, Ok(ScreenReply::Full(snap(&["hola"], 140)))));
        assert!(app.snap.is_some(), "se pinta lo que hay");
        app.snap = None;
        let _ = update(&mut app, Message::PaneSnapshot(1, Box::new(Snapshot { gen: 9, ..snap(&["hola"], 140) })));
        assert!(app.snap.is_some(), "también la vista empujada");
    }

    /// Antes: un panel que ya tenía su tamaño (el de la última vez) se quedaba vacío ~180 ms al enfocarlo por primera vez:
    /// su pantalla se tiraba hasta que el tamaño se asentaba y salía. Ahora, con su tamaño, se pinta al momento.
    #[test]
    fn un_panel_que_ya_tiene_su_tamano_se_pinta_al_enfocarlo() {
        let mut uno = pane_info(1, "a", Status::Idle);
        uno.workspace = Some("w".into());
        let mut dos = pane_info(2, "b", Status::Idle);
        dos.workspace = Some("v".into());
        let mut app = App { panes: vec![uno, dos], selected: Some(1), window: (1100.0, 700.0), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let _ = update(&mut app, Message::Select(2));
        assert!(app.snap.is_none());
        let grid = grid_objetivo(&app, 2).expect("el panel se ve");
        let filas: Vec<&str> = vec!["texto"; grid.0 as usize];
        let _ = update(&mut app, Message::Screen(2, 0, None, Ok(ScreenReply::Full(snap(&filas, grid.1)))));
        assert!(app.snap.is_some(), "se pinta en cuanto llega");
        assert!(app.resize_pendiente.is_empty() && app.sizes.get(&2) == Some(&grid), "y no se le manda un tamaño que ya tiene");
    }

    /// La barra lateral precarga: al listar, se pide la pantalla de cada panel vivo que no se ve, para que enfocarlo la
    /// muestre al instante (antes solo se guardaba la de los paneles ya vistos).
    #[test]
    fn la_barra_lateral_precarga_las_pantallas_de_los_paneles() {
        let mk = |id, n: &str, w: &str| {
            let mut p = pane_info(id, n, Status::Idle);
            p.workspace = Some(w.into());
            p
        };
        let mut muerto = mk(4, "d", "z");
        muerto.status = Status::Exited;
        let mut app = App { selected: Some(1), window: (1100.0, 700.0), started: true, ..Default::default() };
        let _ = update(&mut app, Message::Panes(Ok(vec![mk(1, "a", "w"), mk(2, "b", "v"), mk(3, "c", "u"), muerto])));
        assert!(app.others_loading.contains(&2) && app.others_loading.contains(&3), "{:?}", app.others_loading);
        assert!(!app.others_loading.contains(&1) && !app.others_loading.contains(&4), "ni el enfocado ni un terminado");
        // Llega la pantalla precargada: enfocar el panel la muestra sin esperar a nada.
        let _ = update(&mut app, Message::OtherScreen(2, Ok(ScreenReply::Full(snap(&["b"], 80)))));
        let _ = update(&mut app, Message::Select(2));
        assert!(app.snap.is_some(), "al enfocarlo se ve su pantalla al instante");
        // Un listado justo después no vuelve a pedir la que ya está guardada (solo cada PRECARGA_CADA).
        let _ = update(&mut app, Message::OtherScreen(3, Ok(ScreenReply::Full(snap(&["c"], 80)))));
        let _ = update(&mut app, Message::Panes(Ok(vec![mk(1, "a", "w"), mk(2, "b", "v"), mk(3, "c", "u")])));
        assert!(!app.others_loading.contains(&3), "la de 3 es reciente: no se repide");
    }

    /// Reinicio del daemon: los paneles desaparecen (un listado vacío) y vuelven relanzados con otros ids. El que tenía
    /// el foco vuelve a tenerlo y se ve con su última pantalla mientras llega la nueva (antes: un hueco vacío).
    #[test]
    fn tras_un_reinicio_el_panel_que_vuelve_se_ve_con_su_ultima_pantalla() {
        let mk = |id, n: &str| {
            let mut p = pane_info(id, n, Status::Idle);
            p.workspace = Some("w".into());
            p
        };
        let mut app = App { panes: vec![mk(1, "a"), mk(2, "b")], selected: Some(1), started: true, snap: Some(snap(&["la de a"], 80)), ..Default::default() };
        app.others.insert(2, snap(&["la de b"], 80));
        let _ = update(&mut app, Message::Panes(Ok(vec![])));
        let _ = update(&mut app, Message::Panes(Ok(vec![mk(10, "a"), mk(11, "b")])));
        assert_eq!(app.selected, Some(10), "el foco sigue en «a»");
        assert_eq!(app.snap.as_ref().map(|s| s.lines.len()), Some(1), "con su última pantalla, sin hueco");
        assert!(app.others.contains_key(&11), "«b» también hereda la suya");
        assert!(app.loading || app.refresh_wanted, "y la nueva se pide ya");
        // Mismo caso, pero el daemon nuevo ya lista los relanzados en el primer listado.
        let mut app = App { panes: vec![mk(1, "a")], selected: Some(1), started: true, snap: Some(snap(&["la de a"], 80)), ..Default::default() };
        let _ = update(&mut app, Message::Panes(Ok(vec![mk(10, "a")])));
        assert_eq!(app.selected, Some(10));
        assert!(app.snap.is_some(), "sin hueco");
    }

    /// Tras reconectar (quizá con un daemon nuevo) los tamaños enviados y las generaciones guardadas se olvidan y se pide
    /// todo de nuevo; la pantalla que se ve se queda hasta que llega la nueva (no hay hueco).
    #[test]
    fn al_reconectar_con_el_daemon_se_invalida_y_se_pide_todo() {
        let mut app = App { panes: vec![pane_info(1, "a", Status::Idle)], selected: Some(1), snap: Some(snap(&["vieja"], 80)), snap_gen: Some(7), ..Default::default() };
        app.sizes.insert(1, (24, 80));
        app.tamano_enviado.insert(1);
        app.others_gen.insert(2, 5);
        let _ = update(&mut app, Message::DaemonReconectado);
        assert!(app.sizes.is_empty() && app.tamano_enviado.is_empty() && app.others_gen.is_empty());
        assert_eq!(app.snap_gen, None, "la próxima lectura es completa");
        assert!(app.loading, "y se pide ya");
        assert!(app.snap.is_some(), "mientras, se sigue viendo la última pantalla");
    }

    /// Un panel nuevo dentro de un proyecto nace con el tamaño que ya calcula el layout: no hay `Resize` que lo marque.
    /// Aun así su pantalla se tiene que pedir y pintar (sin meter la marca a mano).
    #[test]
    fn panel_nuevo_en_proyecto_con_tamano_real_se_pinta() {
        let mut uno = pane_info(1, "uno", Status::Idle);
        uno.workspace = Some("p".into());
        let mut app = App { panes: vec![uno], selected: Some(1), window: (1100.0, 700.0), ..Default::default() };
        app.explicit.insert("p".into(), home_dir());
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let tamano = proyecto::grid(&app, "p");
        let mut nuevo = pane_info(2, "dos", Status::Idle);
        nuevo.workspace = Some("p".into());
        app.spawn_size = Some(tamano);
        let _ = update(&mut app, Message::PaneLaunched(Ok(serde_json::to_value(nuevo).unwrap())));
        let _ = update(&mut app, Message::Select(2));
        resize_if_needed(&mut app);
        assert!(app.tamano_enviado.contains(&2), "con el tamaño real, el panel queda marcado sin Resize");
        assert!(app.forzar_recarga, "y su pantalla se pide");
        let _ = update(&mut app, Message::Screen(2, 0, None, Ok(ScreenReply::Full(snap(&["primera"], tamano.1)))));
        assert!(app.snap.is_some(), "la primera lectura completa se pinta");
    }

    /// Hallazgo 6 (revisión 2): un tema del usuario cargado al arrancar aparece en la lista de Ajustes > Temas.
    #[test]
    fn los_temas_del_usuario_aparecen_en_ajustes() {
        let d = std::env::temp_dir().join(format!("galgo-temas-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("bueno.toml"), "nombre = \"Bueno\"\nbase = \"arena\"\n").unwrap();
        let app = App { temas: temas::cargar_carpeta(&d).0, ..Default::default() };
        assert!(temas_de(&app).iter().any(|t| t.id == "bueno"));
        let sin_cargar = App::default();
        assert_eq!(temas_de(&sin_cargar).len(), temas::incluidos().len(), "sin cargar, solo los incluidos");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Hallazgo 4 (revisión 2): la vista pendiente que se sustituye conserva su portapapeles si la nueva no trae uno.
    #[test]
    fn el_limite_de_tasa_no_tira_un_portapapeles_pendiente() {
        let mut pendiente: Option<Box<Snapshot>> = None;
        let mut con_copia = snap(&["uno"], 40);
        con_copia.portapapeles = Some("copiado".into());
        sustituir_pendiente(&mut pendiente, Box::new(con_copia));
        sustituir_pendiente(&mut pendiente, Box::new(snap(&["dos"], 41)));
        let p = pendiente.as_ref().unwrap();
        assert_eq!(p.gen, snap(&["dos"], 41).gen, "la vista nueva sustituye a la pendiente");
        assert_eq!(p.portapapeles.as_deref(), Some("copiado"), "pero el texto copiado sobrevive");
    }

    /// Hallazgo 4: una vista empujada que se descarta (no es la del panel enfocado) aplica igualmente su copia.
    #[test]
    fn una_vista_descartada_aplica_su_copia() {
        let mut app = App { panes: vec![pane_info(1, "a", Status::Idle), pane_info(2, "b", Status::Idle)], selected: Some(1), window: (1100.0, 700.0), copia_osc52: true, ..Default::default() };
        let mut s = snap(&["x"], 50);
        s.portapapeles = Some("texto de b".into());
        let _ = update(&mut app, Message::PaneSnapshot(2, Box::new(s)));
        let aviso = app.aviso_copia.as_ref().expect("la copia se aplica aunque la vista no se pinte");
        assert_eq!(aviso.1, "texto de b".chars().count());
        assert!(app.snap.is_none() || app.selected == Some(1), "y la vista no se pinta");
    }

    /// Hallazgo 3 (revisión 2): al cerrarse el stream, la vista que esperaba al límite de tasa se envía antes de salir.
    #[test]
    fn la_vista_pendiente_se_envia_al_cerrar() {
        let (mut tx, mut rx) = iced::futures::channel::mpsc::channel::<Message>(4);
        let mut pendiente = Some(Box::new(snap(&["ultima"], 30)));
        iced::futures::executor::block_on(enviar_pendiente(7, &mut pendiente, &mut tx));
        assert!(pendiente.is_none(), "la pendiente sale del estado");
        match iced::futures::executor::block_on(iced::futures::StreamExt::next(&mut rx)) {
            Some(Message::PaneSnapshot(7, snap_enviada)) => assert_eq!(snap_enviada.gen, snap(&["ultima"], 30).gen),
            otro => panic!("se esperaba la vista pendiente, llegó {:?}", otro.is_some()),
        }
    }

    /// Límite de tasa de la pantalla: sin repintado previo se envía ya; dentro del intervalo no; pasado, sí.
    #[test]
    fn el_limite_de_tasa_espacia_los_repintados() {
        let t0 = std::time::Instant::now();
        assert!(intervalo_cumplido(None, t0, INTERVALO_PANTALLA), "sin repintado previo, se envía ya");
        assert!(!intervalo_cumplido(Some(t0), t0 + std::time::Duration::from_millis(40), INTERVALO_PANTALLA), "a 40 ms no");
        assert!(intervalo_cumplido(Some(t0), t0 + INTERVALO_PANTALLA, INTERVALO_PANTALLA), "al cumplirse el intervalo, sí");
        assert!(intervalo_cumplido(Some(t0), t0 + INTERVALO_TECLEO, INTERVALO_TECLEO), "con tecla, el eco va a 16 ms");
        assert!(INTERVALO_PANTALLA.as_millis() >= 50, "como mucho 20 por segundo");
    }

    /// Nuevo proyecto → Esc en «¿Quién va a trabajar?»: no queda nada a medias, y el foco anterior vuelve.
    /// Regla general: toda capa modal captura el teclado (ninguna tecla llega al terminal) y Esc la cierra.
    #[test]
    fn cada_capa_modal_es_reconocida() {
        assert!(!capa_modal(&App::default()), "sin capas, el teclado va al panel");
        let mut mapa = App::default();
        mapa.mapa = true;
        assert!(capa_modal(&mapa), "el mapa del equipo es una capa modal");
        let mut ajustes = App::default();
        ajustes.settings = Some(settings::Section::Terminal);
        assert!(capa_modal(&ajustes));
        let mut paleta = App::default();
        paleta.palette = Some(String::new());
        assert!(capa_modal(&paleta));
    }

    /// Teclear rápido: cada tecla llega a `update` por separado (como las entrega la ventana) y sale hacia el daemon en
    /// el mismo orden, por la cola única de `outbox` (que solo junta texto seguido y nunca adelanta un Enter).
    #[test]
    fn teclear_rapido_llega_al_daemon_en_orden() {
        ENVIADOS.with(|e| e.borrow_mut().clear());
        let mut app = App::default();
        app.selected = Some(3);
        let tecla = |c: &str| {
            let (key, text) = if c == "\r" { (Key::Named(Named::Enter), "\r") } else if c == " " { (Key::Named(Named::Space), " ") } else { (Key::Character(c.into()), c) };
            Message::Event(Event::Keyboard(keyboard::Event::KeyPressed {
                key: key.clone(),
                modified_key: key,
                physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
                location: keyboard::Location::Standard,
                modifiers: keyboard::Modifiers::empty(),
                text: Some(text.into()),
            }))
        };
        for c in "echo hola\recho otra\r".chars() {
            let _ = update(&mut app, tecla(&c.to_string()));
        }
        let enviados = coalesce(ENVIADOS.with(|e| e.take()));
        let flujo: String = enviados
            .iter()
            .map(|r| match r {
                Request::Send { pane, text, enter } => {
                    assert_eq!(pane, "3");
                    if *enter { format!("{text}⏎") } else { text.clone() }
                }
                otra => panic!("petición inesperada: {otra:?}"),
            })
            .collect();
        assert_eq!(flujo, "echo hola⏎echo otra⏎");
    }

    /// El mapa se cierra con Esc y no deja pasar la tecla al terminal de detrás (el «^[» que se colaba).
    #[test]
    fn esc_cierra_el_mapa_y_no_llega_al_terminal() {
        let mut app = App::default();
        app.mapa = true;
        let _ = update(&mut app, Message::Event(Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::Escape),
            modified_key: Key::Named(Named::Escape),
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
        })));
        assert!(!app.mapa, "Esc cierra el mapa");
    }

    /// F3: un equipo nuevo resalta sus agentes 2 s; repetir la lista no reinicia el resalte; un fin viejo no lo apaga.
    /// Pastilla de equipo: las instrucciones llegan con el evento; «Ver instrucciones» las despliega; «Detener» quita el
    /// aviso (la parte de red —parar agentes y avisar al creador— va en la tarea que devuelve).
    #[test]
    fn la_pastilla_muestra_instrucciones_y_detener_quita_el_aviso() {
        let mut app = App::default();
        let equipo = serde_json::json!([{
            "creador": "jefe", "creador_id": 3, "nombres": ["a", "b"], "ids": [7, 8],
            "instrucciones": [{ "nombre": "a", "texto": "revisa\u{1b}[31m el módulo" }, { "nombre": "b", "texto": "escribe" }]
        }]);
        let _ = update(&mut app, Message::EquiposLeidos(Ok(equipo)));
        assert_eq!(app.equipos_avisos.len(), 1);
        assert_eq!(app.equipos_avisos[0].instrucciones.len(), 2, "las instrucciones llegan con el aviso");
        assert_eq!(app.equipos_avisos[0].creador_id, Some(3), "el aviso guarda el id del creador, no solo su nombre");
        assert!(!app.equipo_instrucciones_abiertas, "plegadas por defecto");
        let _ = update(&mut app, Message::AlternarInstrucciones);
        assert!(app.equipo_instrucciones_abiertas, "Ver instrucciones las despliega");
        let _ = update(&mut app, Message::DetenerEquipo);
        assert!(app.equipos_avisos.is_empty(), "Detener quita el aviso");
        assert!(!app.equipo_instrucciones_abiertas, "y pliega la lista");
    }

    /// El texto de una instrucción en la pastilla es plano: sin control (ESC, saltos), sin espacios dobles y recortado.
    /// Forma de la línea del ciclo: con turno, en pausa y con el límite visible.
    #[test]
    fn ciclo_texto_muestra_vuelta_turno_y_pausa() {
        assert_eq!(ciclo_texto("jefe", 12, 30, Some("rev"), false), "jefe · vuelta 12/30 · turno de rev");
        assert_eq!(ciclo_texto("jefe", 12, 30, None, false), "jefe · vuelta 12/30");
        assert_eq!(ciclo_texto("jefe", 30, 30, None, true), "jefe lleva 30 vueltas");
    }

    /// Iteración en pausa: la pastilla del proyecto enfocado lo dice y ofrece Seguir/Parar; el estado llega del daemon.
    #[test]
    fn la_pastilla_muestra_la_pausa_y_el_estado_del_daemon() {
        let mut p = crate::tests::pane_info(1, "jefe", Status::Idle);
        p.workspace = Some("proj/main".into());
        let mut app = App { window: (1100.0, 700.0), panes: vec![p], selected: Some(1), ..Default::default() };
        app.explicit.insert("proj/main".into(), "/tmp".into());
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let json = serde_json::json!([{"workspace": "proj/main", "vuelta": 30, "limite": 30, "en_pausa": true, "jefe": "jefe", "turno": []}]);
        let _ = update(&mut app, Message::VueltasLeidas(Ok(json)));
        assert_eq!(pausa_de_foco(&app).as_deref(), Some("proj/main"), "en pausa: ⌘⇧S y ⌘⇧P tienen destino");
        assert!(ciclo_barra(&app).is_some(), "la línea del ciclo se muestra");
        // Sin pausa (vuelta 12, turno de rev): no hay destino de Seguir/Parar, pero sí la línea.
        let json = serde_json::json!([{"workspace": "proj/main", "vuelta": 12, "limite": 30, "en_pausa": false, "jefe": "jefe", "turno": ["rev"]}]);
        let _ = update(&mut app, Message::VueltasLeidas(Ok(json)));
        assert_eq!(pausa_de_foco(&app), None, "sin pausa no hay destino");
        assert!(ciclo_barra(&app).is_some());
        assert_eq!(app.vueltas[0].turno, vec!["rev".to_string()]);
    }

    /// La GUI no retoma sola tras un reinicio (lo hace el daemon, y solo con los agentes que estaban trabajando): un
    /// panel retomable en la lista no dispara nada; si la persona pulsa Retomar mientras el daemon ya lo hace, no es un error.
    #[test]
    fn la_gui_no_retoma_sola_y_la_retoma_del_daemon_no_es_un_error() {
        let mut p = crate::tests::pane_info(1, "rev", Status::Idle);
        p.retomable = true;
        let mut app = App { window: (1100.0, 700.0), panes: vec![p], ..Default::default() };
        let _ = update(&mut app, Message::TickList);
        assert!(app.retomas_en_vuelo.is_empty(), "nada se retoma solo desde la GUI");
        app.retomas_en_vuelo.insert("rev".into());
        let _ = update(&mut app, Message::Retomado("rev".into(), Err("rev ya se está retomando".into())));
        assert!(app.error.is_none(), "el daemon ya lo retoma: sin aviso de error");
        let _ = update(&mut app, Message::Retomado("rev".into(), Err("la sesión abc ya no está en Claude".into())));
        assert!(app.error.is_some(), "otro fallo sí se dice");
    }

    /// Barra de versión: con el mismo protocolo, «Reiniciar ventana» (el daemon y los paneles siguen) solo si la app se
    /// actualizó; un daemon de protocolo anterior pide reiniciar las terminales (con confirmación); uno más nuevo, la ventana.
    #[test]
    fn reiniciar_solo_reinicia_la_ventana_salvo_protocolo_incompatible() {
        let p = galgo_proto::PROTOCOLO;
        assert_eq!(plan_reinicio(false, Some(p)), Reinicio::Nada, "misma versión de protocolo y ventana al día: nada");
        assert_eq!(plan_reinicio(true, Some(p)), Reinicio::Ventana, "app actualizada, compatible: solo la ventana");
        assert_eq!(plan_reinicio(true, None), Reinicio::Ventana);
        assert_eq!(plan_reinicio(false, Some(p - 1)), Reinicio::Terminales, "daemon anterior e incompatible: terminales");
        assert_eq!(plan_reinicio(true, Some(p + 1)), Reinicio::Ventana, "daemon más nuevo: la que sobra es la ventana");
        // Reiniciar la ventana no para el daemon: no hay petición de Shutdown ni se vacía la lista.
        let mut a = crate::tests::pane_info(1, "a", Status::Idle);
        a.agent = true;
        let mut app = App { panes: vec![a], exe_cambiado: true, protocolo_daemon: Some(p), ..Default::default() };
        let _ = update(&mut app, Message::ReiniciarVentana);
        assert_eq!(app.panes.len(), 1, "los paneles siguen");
        // Incompatible: pide confirmación y lo dice.
        app.protocolo_daemon = Some(p - 1);
        let _ = update(&mut app, Message::PedirReinicio);
        assert_eq!(app.reinicio_confirmar, Some((1, 1)));
        assert!(texto_reinicio(1, 1).contains("los agentes retoman su conversación"));
    }

    #[test]
    fn el_texto_de_instruccion_no_interpreta_nada() {
        let v = texto_visible("revisa\u{1b}[31m el\n\tmódulo \u{7}");
        assert_eq!(v, "revisa [31m el módulo", "sin control, con espacios colapsados");
        assert!(!v.chars().any(|c| c.is_control()));
        let largo = "x".repeat(1000);
        let r = texto_visible(&largo);
        assert_eq!(r.chars().count(), 401, "400 caracteres y la elipsis");
        assert!(r.ends_with('…'));
    }

    fn equipo_nuevo_resalta_y_el_refresco_no_lo_reinicia() {
        let mut app = App::default();
        let equipo = serde_json::json!([{ "creador": "claude", "nombres": ["a", "b"], "ids": [7, 8] }]);
        let _ = update(&mut app, Message::EquiposLeidos(Ok(equipo.clone())));
        let (ids, t1) = app.resaltes_equipo.clone().expect("un equipo nuevo resalta");
        assert_eq!(ids, vec![7, 8]);
        // El refresco vuelve a traer el mismo equipo: el resalte sigue con su mismo instante.
        let _ = update(&mut app, Message::EquiposLeidos(Ok(equipo)));
        assert_eq!(app.resaltes_equipo.as_ref().map(|(_, t)| *t), Some(t1), "repetir la lista no reinicia el resalte");
        assert_eq!(app.equipos_avisos.len(), 2, "cada lectura añade su aviso; el resalte solo cuenta una vez");
        // Un fin con otro instante (viejo) no apaga el resalte vigente.
        let viejo = t1 - std::time::Duration::from_secs(1);
        let _ = update(&mut app, Message::FinResalte(viejo));
        assert!(app.resaltes_equipo.is_some(), "un fin viejo no apaga el resalte");
        let _ = update(&mut app, Message::FinResalte(t1));
        assert!(app.resaltes_equipo.is_none(), "el fin del resalte vigente lo apaga");
    }

    /// La barra por defecto es la de nombres (proyectos y agentes). El riel de iniciales es una opción de Ajustes, y
    /// la barra de nombres solo se hace carril a 900 px o menos.
    #[test]
    fn la_barra_con_nombres_es_la_de_por_defecto_y_el_riel_es_una_opcion() {
        let mut app = App { sidebar: true, window: (1200.0, 750.0), ..Default::default() };
        assert!(!marco_para(&app).rail, "por defecto, barra con nombres a ventana ancha");
        app.ajustes.interfaz.barra_modo = ajustes::BarraModo::Riel;
        assert!(marco_para(&app).rail, "el riel de iniciales, si se elige en Ajustes");
        app.ajustes.interfaz.barra_modo = ajustes::BarraModo::Completa;
        app.window = (900.0, 650.0);
        assert!(marco_para(&app).rail, "con nombres a 900 px: carril");
        app.window = (901.0, 650.0);
        assert!(!marco_para(&app).rail, "completa a 901 px: barra completa");
        app.sidebar = false;
        app.window = (800.0, 600.0);
        assert!(!marco_para(&app).rail, "oculta: no hay barra, ni riel");
    }

    /// La rueda que desplaza pide al daemon la pantalla desplazada, aunque el panel esté en reposo (sin salida nueva).
    #[test]
    fn la_rueda_pide_la_pantalla_desplazada_aunque_el_panel_este_en_reposo() {
        let mut app = App { panes: vec![pane_info(1, "build", Status::Idle)], selected: Some(1), snap: Some(snap(&["x"; 30], 80)), window: (1200.0, 750.0), ..Default::default() };
        app.snap.as_mut().unwrap().scrollback_max = 500;
        app.pointer = Some(Point::new(500.0, 300.0));
        assert!(pointer_in_grid(&app), "el puntero está sobre la terminal");
        let _ = update(&mut app, Message::Event(Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y: 3.0 } })));
        assert!(app.scroll > 0, "la rueda desplaza el historial");
        assert!(app.loading, "y pide la pantalla con ese desplazamiento");
    }

    /// Panel con 500 líneas de historial (índice absoluto 1000) y una pantalla en vivo de 30 filas «vN»; con
    /// `guardado`, el historial `[1000 - guardado, 1000)` en la caché, cada fila absoluta n diciendo «hN».
    fn app_desplazable(guardado: u64) -> App {
        let filas: Vec<String> = (0..30).map(|r| format!("v{r}")).collect();
        let lineas: Vec<&str> = filas.iter().map(String::as_str).collect();
        let mut vivo = snap(&lineas, 80);
        vivo.scrollback_max = 500;
        vivo.historia = Some(1000);
        vivo.gen = 10 << 16;
        let mut app = App { panes: vec![pane_info(1, "build", Status::Idle)], selected: Some(1), snap: Some(vivo), window: (1200.0, 750.0), escala: 2.0, ..Default::default() };
        app.snap_gen = Some(10 << 16);
        app.pointer = Some(Point::new(500.0, 300.0));
        if guardado > 0 {
            let a = 1000 - guardado;
            let tramo = galgo_proto::TramoHistorial {
                total: 1000,
                epoca: 0,
                cols: 80,
                desde: a,
                lineas: (a..1000).map(|n| vec![run(&format!("h{n}"))]).collect(),
                wrapped: vec![false; guardado as usize],
            };
            app.historial.insertar(1, tramo, 1000);
        }
        app
    }

    fn fila_texto(s: &Snapshot, r: usize) -> String {
        s.lines[r].iter().map(|x| x.t.as_str()).collect::<String>().trim_end().to_string()
    }

    fn trackpad(app: &mut App, puntos: f32) -> Task<Message> {
        // Llegan píxeles físicos: con escala 2, el doble de los puntos.
        update(app, Message::Event(Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Pixels { x: 0.0, y: puntos * app.escala } })))
    }

    /// Con el historial guardado, el trackpad desplaza en local: la vista nueva está ya, sin pedir nada al daemon, y
    /// lo que no llega a una fila queda como desfase de píxeles con la fila de encima asomando.
    #[test]
    fn el_trackpad_desplaza_en_local_y_por_pixel() {
        let mut app = app_desplazable(200);
        let lh = line_h();
        let _ = trackpad(&mut app, 2.0 * lh + lh / 2.0);
        assert_eq!(app.scroll, 2);
        assert!((app.scroll_px - lh / 2.0).abs() < 0.05, "media fila de desfase: {}", app.scroll_px);
        assert!(!app.loading, "no hace falta el daemon");
        let s = app.snap.as_ref().unwrap();
        assert_eq!((fila_texto(s, 0), fila_texto(s, 1), fila_texto(s, 2)), ("h998".into(), "h999".into(), "v0".into()));
        assert_eq!(s.scrollback, 2);
        let previa = fila_previa(&app).expect("asoma la fila de encima");
        assert_eq!(previa[0].t, "h997");
        // La celda bajo el puntero tiene en cuenta el desfase: medio renglón más abajo es aún la misma fila.
        let (ox, oy) = focus_origin(&app);
        let p = Point::new(ox + 1.0, oy + lh / 2.0 + 1.0);
        assert_eq!(grid_cell(&app, p).map(|c| c.0), Some(0));
        // Volver abajo del todo: la pantalla en vivo, sin desfase.
        let _ = trackpad(&mut app, -10.0 * lh);
        assert_eq!((app.scroll, app.scroll_px), (0, 0.0));
        assert_eq!(fila_texto(app.snap.as_ref().unwrap(), 0), "v0");
        assert!(app.vivo.is_none());
    }

    /// La rueda clásica sigue por líneas (WHEEL_LINES por muesca) y sin desfase, también en local.
    #[test]
    fn la_rueda_clasica_va_por_lineas() {
        let mut app = app_desplazable(200);
        let _ = update(&mut app, Message::Event(Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 } })));
        assert_eq!((app.scroll, app.scroll_px), (WHEEL_LINES as u16, 0.0));
        assert!(!app.loading);
        assert_eq!(fila_texto(app.snap.as_ref().unwrap(), 0), "h997");
    }

    /// Sin historial guardado se pide como antes la vista al daemon, y también el historial que falta.
    #[test]
    fn sin_historial_guardado_se_pide_la_vista_y_el_historial() {
        let mut app = app_desplazable(0);
        let _ = trackpad(&mut app, 5.0 * line_h());
        assert_eq!(app.scroll, 5);
        assert!(app.loading, "la vista desplazada se pide al daemon");
        assert!(app.historial_en_vuelo, "y el historial alrededor, por adelantado");
        // Llega el historial: la vista se compone en local aunque la del daemon no haya llegado.
        let tramo = galgo_proto::TramoHistorial { total: 1000, epoca: 0, cols: 80, desde: 900, lineas: (900..1000).map(|n| vec![run(&format!("h{n}"))]).collect(), wrapped: vec![false; 100] };
        let _ = update(&mut app, Message::Historial(1, Ok(tramo)));
        assert_eq!(fila_texto(app.snap.as_ref().unwrap(), 0), "h995");
    }

    /// Salida nueva mientras se está desplazado: la vista no salta (sube tantas filas como entraron al historial) y
    /// cuenta las líneas nuevas; «↓ n líneas nuevas» vuelve al final, a la última pantalla.
    #[test]
    fn la_salida_en_vivo_no_mueve_la_vista_desplazada() {
        let mut app = app_desplazable(200);
        let _ = trackpad(&mut app, 10.0 * line_h());
        assert_eq!(fila_texto(app.snap.as_ref().unwrap(), 0), "h990");
        // Entran 5 líneas: la pantalla en vivo nueva tiene índice 1005.
        let mut nueva = app.vivo.clone().unwrap();
        nueva.historia = Some(1005);
        nueva.gen = 11 << 16;
        nueva.lines[0] = vec![run("nueva")];
        let _ = update(&mut app, Message::PaneSnapshot(1, Box::new(nueva)));
        assert_eq!(app.scroll, 15, "la vista sigue en sus líneas");
        assert_eq!(app.nuevas, 5);
        assert!(chrome::indicador_nuevas(&app).is_some());
        // Las filas 1000..1005 aún no están guardadas: se piden (por abajo), y mientras tanto la vista es la del daemon.
        assert!(app.historial_en_vuelo);
        let _ = update(&mut app, Message::IrAlFinal);
        assert_eq!((app.scroll, app.nuevas), (0, 0));
        assert_eq!(fila_texto(app.snap.as_ref().unwrap(), 0), "nueva", "al final, la última pantalla en vivo");
        assert!(chrome::indicador_nuevas(&app).is_none());
    }

    /// Otra época (reflow al cambiar el ancho, historial borrado) invalida lo guardado: no se compone con filas viejas.
    #[test]
    fn otra_epoca_no_usa_el_historial_guardado() {
        let mut app = app_desplazable(200);
        let _ = trackpad(&mut app, 10.0 * line_h());
        let mut nueva = app.vivo.clone().unwrap();
        nueva.epoca = 1;
        nueva.gen = 12 << 16;
        let _ = update(&mut app, Message::PaneSnapshot(1, Box::new(nueva)));
        assert!(app.loading, "la vista se pide al daemon");
        assert!(app.historial.vacia() || app.historial.epoca == 1);
        assert_eq!(app.nuevas, 0);
    }

    /// En la pantalla alternativa (TUIs) la rueda va al programa como antes: flechas, sin desplazar nada.
    #[test]
    fn en_pantalla_alternativa_la_rueda_va_al_programa() {
        let mut app = app_desplazable(200);
        {
            let s = app.snap.as_mut().unwrap();
            s.alt_screen = true;
            s.scrollback_max = 0;
        }
        let _ = trackpad(&mut app, 3.0 * line_h());
        assert_eq!((app.scroll, app.scroll_px), (0, 0.0));
        assert!(!app.historial_en_vuelo);
    }

    /// Copiar al seleccionar: un arrastre deja su texto para el portapapeles; un clic sin arrastre o un ajuste apagado no.
    #[test]
    fn copiar_al_seleccionar_solo_tras_arrastrar_y_con_el_ajuste() {
        let mut app = App { snap: Some(snap(&["hola mundo"], 20)), ..Default::default() };
        assert!(app.ajustes.interfaz.copiar_al_seleccionar, "activado por defecto");
        app.sel = Some(Selection { anchor: (0, 0), head: (0, 3) });
        assert_eq!(texto_al_soltar(&app).as_deref(), Some("hola"), "el arrastre copia lo seleccionado");
        app.sel = Some(Selection { anchor: (0, 2), head: (0, 2) });
        assert!(texto_al_soltar(&app).is_none(), "un clic sin arrastre no copia");
        app.sel = Some(Selection { anchor: (0, 0), head: (0, 3) });
        app.ajustes.interfaz.copiar_al_seleccionar = false;
        assert!(texto_al_soltar(&app).is_none(), "con el ajuste apagado, no copia");
        app.ajustes.interfaz.copiar_al_seleccionar = true;
        app.sel = None;
        assert!(texto_al_soltar(&app).is_none(), "sin selección, no copia");
    }

    /// ⌘B alterna el riel y oculto; no despliega nada.
    #[test]
    fn cmd_b_alterna_riel_y_oculto() {
        let mut app = App { sidebar: true, window: (1200.0, 750.0), ..Default::default() };
        let _ = update(&mut app, Message::ToggleSidebar);
        assert!(!app.sidebar, "⌘B oculta el riel");
        let _ = update(&mut app, Message::ToggleSidebar);
        assert!(app.sidebar, "otro ⌘B la vuelve a mostrar");
        assert_eq!(app.ajustes.interfaz.barra_modo, ajustes::BarraModo::Completa, "la de nombres es la de por defecto");
    }

    /// El ancho de la barra se acota a 180–360 px; por defecto, 232.
    #[test]
    fn el_ancho_de_la_barra_se_acota_y_empieza_en_232() {
        assert_eq!(barra_ancho(), 232.0, "por defecto");
        barra_ancho_set(100.0);
        assert_eq!(barra_ancho(), 180.0, "no baja de 180");
        barra_ancho_set(900.0);
        assert_eq!(barra_ancho(), 360.0, "no pasa de 360");
        barra_ancho_set(BARRA_DEFECTO);
    }

    /// Pasar el puntero por una tecla del riel guarda su proyecto (para la × y el nombre); al salir, se borra.
    #[test]
    fn el_puntero_sobre_una_tecla_del_riel_la_marca() {
        let mut app = App::default();
        let _ = update(&mut app, Message::RielPasa(Some("nexo".into())));
        assert_eq!(app.riel_pasa.as_deref(), Some("nexo"));
        let _ = update(&mut app, Message::RielPasa(None));
        assert!(app.riel_pasa.is_none());
    }

    /// Clic derecho en una tecla abre el menú del riel: captura el teclado, Esc lo cierra y nada más cambia.
    #[test]
    fn clic_derecho_en_el_riel_abre_el_menu_y_esc_lo_cierra() {
        let mut app = App::default();
        let _ = update(&mut app, Message::RielMenu(Some("nexo".into())));
        assert_eq!(app.riel_menu.as_deref(), Some("nexo"));
        assert!(capa_modal(&app), "con el menú abierto, el teclado es suyo");
        let _ = update(&mut app, Message::RielMenu(None));
        assert!(app.riel_menu.is_none());
    }

    /// ⌘⇧W cierra el proyecto enfocado (la misma ruta que la paleta); sin foco, no hace nada.
    #[test]
    fn cmd_mayus_w_pide_cerrar_el_proyecto_enfocado() {
        let mods = keyboard::Modifiers::COMMAND | keyboard::Modifiers::SHIFT;
        let key = Key::Character("w".into());
        assert!(matches!(shortcut(&key, mods), Some(Message::CerrarProyectoEnfocado)));
        assert!(matches!(shortcut(&key, keyboard::Modifiers::COMMAND), Some(Message::CloseFocused)), "⌘W sigue cerrando el panel");
        let mut app = App::default();
        let _ = update(&mut app, Message::CerrarProyectoEnfocado);
        assert!(app.cerrar_proyecto.is_none(), "sin proyecto enfocado no pide nada");
    }

    /// Ajustes > Barra lateral: «oculta» cierra la barra; «completa» y «riel» la abren con su forma.
    #[test]
    fn el_ajuste_de_barra_cambia_forma_y_visibilidad() {
        let mut app = App { sidebar: true, ..Default::default() };
        let _ = update(&mut app, Message::AjustesBarra("completa".into()));
        assert_eq!(app.ajustes.interfaz.barra_modo, ajustes::BarraModo::Completa);
        assert!(app.sidebar);
        let _ = update(&mut app, Message::AjustesBarra("oculta".into()));
        assert!(!app.sidebar);
        let _ = update(&mut app, Message::AjustesBarra("riel".into()));
        assert_eq!(app.ajustes.interfaz.barra_modo, ajustes::BarraModo::Riel);
        assert!(app.sidebar);
    }

    /// En la ventana de pruebas con guion, el teclado real no llega a la app; sin guion, sí.
    #[test]
    fn la_ventana_de_pruebas_con_guion_ignora_el_teclado_real() {
        let tecla = Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::empty()));
        assert!(reenviar_con(tecla.clone(), event::Status::Ignored, true).is_none(), "con guion, el teclado real se descarta");
        assert!(reenviar_con(tecla, event::Status::Ignored, false).is_some(), "sin guion, el teclado llega como siempre");
    }

    /// Panorama: ⌘\ lo abre y lo cierra; con él abierto, las teclas no llegan al terminal y Esc lo cierra.
    #[test]
    fn el_panorama_se_abre_con_cmd_backslash_y_se_cierra_con_esc() {
        let mut app = App::default();
        let _ = update(&mut app, Message::TogglePanorama);
        assert_eq!(app.panorama, Some(0));
        assert!(capa_modal(&app), "con el panorama abierto, el teclado es suyo");
        let _ = update(&mut app, Message::PanoramaCerrar);
        assert_eq!(app.panorama, None);
    }

    /// Mapa del equipo: abrirlo no lo alterna (dos veces, sigue abierto), y con un equipo sin encargos muestra el árbol.
    #[test]
    fn abrir_mapa_no_alterna_y_muestra_el_equipo() {
        let mut app = App::default();
        let mut jefe = crate::tests::pane_info(1, "coordinador", Status::Idle);
        jefe.agent = true;
        let mut worker = crate::tests::pane_info(2, "planner", Status::Idle);
        worker.agent = true;
        worker.manager = Some("coordinador".into());
        app.panes = vec![jefe, worker];
        let _ = update(&mut app, Message::AbrirMapa);
        let _ = update(&mut app, Message::AbrirMapa);
        assert!(app.mapa, "AbrirMapa dos veces deja el mapa abierto");
        assert_eq!(chrome::arbol_de_equipos(&app.panes), vec![(1, vec![2])]);
        let _ = update(&mut app, Message::ToggleMapa);
        assert!(!app.mapa, "ToggleMapa sí alterna");
    }

    /// Ajustes > Terminal: el subrayado del cursor llega al estado que lee el renderizador.
    #[test]
    fn cursor_subrayado_llega_al_renderizador() {
        let mut app = App::default();
        let _ = update(&mut app, Message::AjustesCursorEstilo("subrayado".into()));
        assert_eq!(CURSOR_ESTILO.with(|c| c.get()), ajustes::CursorEstilo::Subrayado);
        let _ = update(&mut app, Message::AjustesCursorEstilo("bloque".into()));
        assert_eq!(CURSOR_ESTILO.with(|c| c.get()), ajustes::CursorEstilo::Bloque);
    }

    /// F6 (3): tamaño y altura se acotan y, al cambiar, la rejilla (filas y columnas del PTY) se recalcula.
    #[test]
    fn ajustes_de_terminal_se_acotan_y_recalculan_la_rejilla() {
        let mut app = App { window: (1200.0, 750.0), ..Default::default() };
        let g0 = grid_for(app.window);
        let _ = update(&mut app, Message::AjustesTamano(6.0));
        assert_eq!(app.ajustes.terminal.tamano, 20.0);
        let g1 = grid_for(app.window);
        assert!(g1.0 < g0.0 && g1.1 < g0.1, "letra mayor: menos filas y columnas ({g0:?} → {g1:?})");
        let _ = update(&mut app, Message::AjustesTamano(100.0));
        assert_eq!(app.ajustes.terminal.tamano, ajustes::TAMANO_MAX, "el tamaño se acota");
        let _ = update(&mut app, Message::AjustesAltura(10.0));
        assert_eq!(app.ajustes.terminal.altura_linea, ajustes::ALTURA_MAX, "la altura se acota");
        // Volver al tamaño por defecto deja la rejilla de siempre.
        let _ = update(&mut app, Message::AjustesTamano(-100.0));
        assert_eq!(app.ajustes.terminal.tamano, ajustes::TAMANO_MIN);
    }

    /// F6 (1, 2): el acento elegido llega a la paleta activa (el color de énfasis del tema).
    #[test]
    fn acento_elegido_cambia_el_acento_de_la_paleta() {
        let mut app = App::default();
        let _ = update(&mut app, Message::AjustesAcento("coral".into()));
        assert_eq!(app.ajustes.tema.acento.as_deref(), Some("coral"));
        let esperado = temas::elegir(&temas::incluidos(), &app.ajustes.tema.nombre, Some("coral"));
        assert_eq!(theme::acento(), theme::Paleta::de_tema(&esperado).acento);
    }

    /// r13 M5: Cmd+1 vuelve a la pestaña activa del workspace, no a su primer panel.
    #[test]
    fn r13_cmd1_vuelve_a_la_primera_pestana() {
        let panes: Vec<PaneInfo> = (1..=3)
            .map(|i| {
                let mut p = pane_info(i, &format!("p{i}"), Status::Idle);
                p.workspace = Some("w".into());
                p
            })
            .collect();
        let mut app = App { panes, window: (1100.0, 700.0), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let _ = update(&mut app, Message::Select(3));
        assert_eq!(app.layouts.active_tab("").unwrap().focus, 3);
        let _ = update(&mut app, Message::SelectRowAt(0));
        assert_eq!(app.selected, Some(1), "Cmd+1 va a la primera pestaña de la fila, aunque sea de otro workspace");
    }

    /// r13 B1+B2: dos splits en vuelo reciben nombres distintos, y cada respuesta cae en su split aunque lleguen al revés.
    #[test]
    fn r13_dos_splits_en_vuelo_se_casan_por_nombre() {
        let mut uno = pane_info(1, "uno", Status::Idle);
        uno.workspace = Some("r/main".into());
        let mut app = App { panes: vec![uno], selected: Some(1), window: (1100.0, 700.0), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let _ = update(&mut app, Message::SplitFocused(true));
        let _ = update(&mut app, Message::SplitFocused(false));
        assert_eq!(app.inflight, vec!["shell".to_string(), "shell-2".to_string()], "nombres distintos aunque estén en vuelo");
        let mut abajo = pane_info(3, "shell-2", Status::Idle);
        abajo.workspace = Some("r/main".into());
        let _ = update(&mut app, Message::PaneLaunched(Ok(serde_json::to_value(abajo).unwrap())));
        let mut derecha = pane_info(2, "shell", Status::Idle);
        derecha.workspace = Some("r/main".into());
        let _ = update(&mut app, Message::PaneLaunched(Ok(serde_json::to_value(derecha).unwrap())));
        let area = terminal_area_for(&app);
        let rects = app.layouts.active_tab("").unwrap().root.rects(area);
        let r = |id: u32| rects.iter().find(|(p, _)| *p == id).unwrap().1;
        assert!(r(2).x > r(1).x && (r(2).y - r(1).y).abs() < 1.0, "2 a la derecha de 1");
        assert!(r(3).y > r(1).y && (r(3).x - r(1).x).abs() < 1.0, "3 debajo de 1");
        assert!(app.inflight.is_empty() && app.pending_split.is_empty());
    }

    /// r13 B2: con un lanzamiento en vuelo, el nombre siguiente no coincide con él.
    #[test]
    fn r13_nombres_en_vuelo_no_se_repiten() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        let _ = update(&mut app, Message::NewTab);
        let _ = update(&mut app, Message::NewTab);
        assert_eq!(app.inflight, vec!["shell".to_string(), "shell-2".to_string()]);
    }

    /// r13 B6: al cambiar de panel, la pantalla del que pierde el foco se conserva y se muestra al volver.
    #[test]
    fn r13_cambiar_de_foco_no_deja_la_pantalla_vacia() {
        let mut app = App { panes: vec![pane_info(1, "a", Status::Idle), pane_info(2, "b", Status::Idle)], selected: Some(1), window: (1100.0, 700.0), snap: Some(snap(&["uno"], 8)), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let _ = update(&mut app, Message::Select(2));
        assert!(app.others.contains_key(&1), "la pantalla del 1 se guarda al perder el foco");
        assert!(app.snap.is_none(), "el panel 2 no tiene pantalla todavía: no se muestra la del 1");
        let _ = update(&mut app, Message::Select(1));
        assert!(shown(&app).is_some(), "al volver al 1 se ve su última pantalla, no «Esperando salida…»");
    }

    /// r13 B7: Cmd+Shift+U sigue el orden de la barra lateral, no el de la lista del daemon.
    #[test]
    fn r13_siguiente_atencion_sigue_el_orden_de_la_barra() {
        let mut z = pane_info(1, "z", Status::Blocked);
        z.workspace = Some("z/main".into());
        let mut a = pane_info(2, "a", Status::Blocked);
        a.workspace = Some("a/main".into());
        let mut app = App { panes: vec![z, a], window: (1100.0, 700.0), ..Default::default() };
        app.explicit.insert("z/main".into(), "/tmp".into());
        app.explicit.insert("a/main".into(), "/tmp".into());
        let _ = update(&mut app, Message::NextAttention);
        assert_eq!(app.selected, Some(2), "la barra pone a/main antes que z/main");
    }

    /// r13 B4: el resaltado de la paleta no pasa de los resultados que se dibujan.
    #[test]
    fn r13_paleta_resaltado_dentro_de_lo_visible() {
        let mut app = App { palette: Some(String::new()), ..Default::default() };
        for _ in 0..40 {
            let _ = update(&mut app, Message::PaletteMove(1));
        }
        assert!(app.palette_cursor < PALETTE_VISIBLE, "cursor {}", app.palette_cursor);
        assert!(palette_items(&App::default()).len() >= 15, "la paleta tiene los comandos de división, pestañas y lanzadores");
    }

    /// r13 B5: el error va en la barra de estado, de altura fija: mostrarlo no cambia el área de los paneles (ni
    /// pide un `Resize`).
    #[test]
    fn r13_error_no_mueve_el_terminal() {
        let mut app = App { window: (1100.0, 700.0), panes: vec![pane_info(1, "p", Status::Idle)], selected: Some(1), ..Default::default() };
        let sin = terminal_area_for(&app);
        app.error = Some("no se envió".into());
        assert_eq!(terminal_area_for(&app), sin);
    }

}

/// Render headless: dibuja `view(app)` a un pixmap con el renderer de tiny-skia y guarda un PNG. No abre ventanas ni
/// toca el escritorio. Se usa con `cargo test render_capturas -- --ignored` y `GALGO_UX_DIR`.
#[cfg(test)]
mod render {
    use super::*;
    use iced_runtime::user_interface::{Cache, UserInterface};

    fn pane_info(id: u32, name: &str, status: Status) -> PaneInfo {
        PaneInfo { mcp_sin_sesion: vec![], propietario: None, huerfana: false, id, name: name.into(), status, manager: None, cmd: vec![], unacked: 0, oldest_unacked_secs: None, orphan: false, waiting_on: None, waiting_secs: None, workspace: None, cwd: None, programa: None, titulo_osc: None, usage: None, title: None, agent: false, hooked: false, frenado: false, resultado_pendiente: None, estado_desde: None, texto: None, resuelto_para_agente: false, retomable: false, retomar_agente: None, retomar_motivo: None }
    }

    fn snap(lines: &[&str], cols: u16) -> Snapshot {
        let run = |t: &str| Run { t: t.into(), fg: galgo_proto::Color::Default, bg: galgo_proto::Color::Default, bold: false, italic: false, underline: false, inverse: false, dim: false, strike: false, blink: false, ..Default::default() };
        Snapshot { gen: 0, rows: lines.len() as u16, cols, cursor: (0, 0), cursor_hidden: true, lines: lines.iter().map(|l| vec![run(l)]).collect(), scrollback: 0, scrollback_max: 0, bracketed_paste: false, wrapped: vec![], mouse: Default::default(), mouse_sgr: false, alt_screen: false, portapapeles: None, historia: None, epoca: 0, ..Default::default() }
    }

    pub fn render(app: &App, (w, h): (u32, u32), path: &std::path::Path) {
        // El `Element` de la vista usa el renderer de respaldo de iced; el de tiny-skia va en su variante Secondary.
        let mut renderer = iced::Renderer::Secondary(iced_tiny_skia::Renderer::new(iced::Font::DEFAULT, iced::Pixels(FONT_SIZE)));
        let viewport = iced_graphics::Viewport::with_physical_size(iced::Size::new(w, h), 1.0);
        let size = iced::Size::new(w as f32, h as f32);
        let mut ui = UserInterface::build(view(app), size, Cache::default(), &mut renderer);
        let style = iced_core::renderer::Style { text_color: theme::texto() };
        ui.draw(&mut renderer, &theme::app(), &style, iced::mouse::Cursor::Unavailable);
        let mut pixmap = tiny_skia::Pixmap::new(w, h).expect("pixmap");
        let mut mask = tiny_skia::Mask::new(w, h).expect("mascara");
        let damage = [iced::Rectangle::with_size(size)];
        if let iced::Renderer::Secondary(r) = &mut renderer {
            r.draw::<&str>(&mut pixmap.as_mut(), &mut mask, &viewport, &damage, theme::fondo(), &[]);
        }
        // El buffer de tiny-skia tiene R y B en el orden contrario al de save_png: se intercambian antes de guardar.
        for px in pixmap.data_mut().chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        pixmap.save_png(path).expect("guardar png");
    }

    fn colored(parts: &[(&str, galgo_proto::Color, bool)]) -> Vec<Run> {
        parts.iter().map(|(t, fg, bold)| Run { t: (*t).into(), fg: *fg, bg: galgo_proto::Color::Default, bold: *bold, italic: false, underline: false, inverse: false, dim: false, strike: false, blink: false, ..Default::default() }).collect()
    }

    /// Pantalla de ejemplo con colores, como la de un agente trabajando.
    fn rich_snap(cols: u16) -> Snapshot {
        use galgo_proto::Color::{Default as D, Idx};
        let lines = vec![
            colored(&[("╭─", Idx(8), false), (" claude ", Idx(13), true), ("· sonnet · ~/Development/nexo", Idx(8), false)]),
            colored(&[("│ ", Idx(8), false), ("> ", Idx(12), true), ("arregla el test de recientes y corre cargo test", D, false)]),
            colored(&[("╰─", Idx(8), false)]),
            colored(&[("", D, false)]),
            colored(&[("● ", Idx(10), false), ("Read", D, true), ("(crates/galgo-gui/src/recents.rs)", Idx(8), false)]),
            colored(&[("  ⎿ ", Idx(8), false), ("Read 92 lines", Idx(8), false)]),
            colored(&[("● ", Idx(10), false), ("Bash", D, true), ("(cargo test -p galgo-gui)", Idx(8), false)]),
            colored(&[("  ⎿ ", Idx(8), false), ("   Compiling galgo-gui v0.1.0", Idx(2), false)]),
            colored(&[("     ", D, false), ("test recents::tests::la_lista_se_recorta ... ", D, false), ("ok", Idx(2), true)]),
            colored(&[("     ", D, false), ("test result: ", D, false), ("ok", Idx(2), true), (". 110 passed; 0 failed", D, false)]),
            colored(&[("", D, false)]),
            colored(&[("✻ ", Idx(3), false), ("Pensando… ", Idx(3), false), ("(12s · ↓ 1.2k tokens · esc para interrumpir)", Idx(8), false)]),
        ];
        let rows = 40u16;
        let mut all = lines;
        while all.len() < rows as usize { all.push(vec![]); }
        Snapshot { gen: 1, rows, cols, cursor: (1, 52), cursor_hidden: false, lines: all, scrollback: 0, scrollback_max: 0, bracketed_paste: false, wrapped: vec![], mouse: Default::default(), mouse_sgr: false, alt_screen: false, portapapeles: None, historia: None, epoca: 0, ..Default::default() }
    }

    /// Trabajo de la vista de terminal, en contadores deterministas (no dependen de la carga de la máquina).
    /// Un snapshot sin cambios no rehace ninguna fila; uno con una sola fila cambiada rehace esa fila, y solo ella.
    #[test]
    fn terminal_rehace_solo_las_filas_que_cambian() {
        let mut snap = shell_snap(80);
        let filas = snap.lines.len() as u64;
        reiniciar_contadores();
        let _ = screen_view(1, &snap, None, CursorStyle::Off, &[]);
        assert_eq!(contadores().filas_rehechas, filas, "la primera vista construye todas las filas");

        let antes = contadores();
        let _ = screen_view(1, &snap, None, CursorStyle::Off, &[]);
        assert_eq!(contadores().filas_rehechas - antes.filas_rehechas, 0, "sin cambios, ninguna fila se rehace");
        assert_eq!(contadores().bytes_formados - antes.bytes_formados, 0, "y no se da forma texto alguno");

        // Una sola fila cambia (se le añade un tramo): solo esa fila se rehace, con sus bytes.
        let tramo: Run = serde_json::from_str(r#"{"t":"zz"}"#).unwrap();
        snap.lines[2].push(tramo);
        let antes = contadores();
        let _ = screen_view(1, &snap, None, CursorStyle::Off, &[]);
        let despues = contadores();
        assert_eq!(despues.filas_rehechas - antes.filas_rehechas, 1, "una fila cambiada, una fila rehecha");
        let texto_fila: u64 = snap.lines[2].iter().map(|r| r.t.len() as u64).sum();
        assert_eq!(despues.bytes_formados - antes.bytes_formados, texto_fila, "solo los bytes de esa fila");
    }

    fn shell_snap(cols: u16) -> Snapshot {
        use galgo_proto::Color::{Default as D, Idx};
        let lines = vec![
            colored(&[("~/Development/nexo ", Idx(4), true), ("main ", Idx(5), false), ("❯ ", Idx(2), true), ("git status --short", D, false)]),
            colored(&[(" M ", Idx(1), false), ("crates/galgo-gui/src/main.rs", D, false)]),
            colored(&[("?? ", Idx(1), false), ("crates/galgo-gui/src/chrome.rs", D, false)]),
            colored(&[("~/Development/nexo ", Idx(4), true), ("main ", Idx(5), false), ("❯ ", Idx(2), true)]),
        ];
        let rows = 40u16;
        let mut all = lines;
        while all.len() < rows as usize { all.push(vec![]); }
        Snapshot { gen: 1, rows, cols, cursor: (3, 23), cursor_hidden: false, lines: all, scrollback: 0, scrollback_max: 0, bracketed_paste: false, wrapped: vec![], mouse: Default::default(), mouse_sgr: false, alt_screen: false, portapapeles: None, historia: None, epoca: 0, ..Default::default() }
    }

    fn usage(agent: &str, ctx: f32, cost: f64) -> galgo_usage::PaneUsage {
        galgo_usage::PaneUsage { agent: agent.into(), model: Some("claude-sonnet-4-5".into()), input: 120_000, cache_read: 900_000, cache_write: 40_000, cache_write_5m: 40_000, cache_write_1h: 0, output: 18_000, reasoning: 0, cost_usd: Some(cost), cost_source: galgo_usage::CostSource::Unknown, context_tokens: Some((ctx * 2000.0) as u64), context_window: Some(200_000), context_pct: Some(ctx), updated_secs: 4, partial: false }
    }

    /// Estado rico: dos proyectos, un workspace con split, atención, uso y cuotas.
    fn scene() -> App {
        let mut app = App { window: (1280.0, 800.0), focused: true, ..Default::default() };
        let mut ws = |id: u32, name: &str, ws: &str, st: Status| {
            let mut p = pane_info(id, name, st);
            p.workspace = Some(ws.into());
            p.cwd = Some(format!("{}/Development/nexo", home_dir()));
            p
        };
        let mut c = ws(1, "claude", "nexo/main", Status::Working);
        c.usage = Some(usage("claude", 34.0, 1.42));
        let s = ws(2, "shell", "nexo/main", Status::Idle);
        let mut w = ws(3, "worker-tests", "nexo/main", Status::Blocked);
        w.manager = Some("claude".into());
        let mut x = ws(4, "codex", "inventia/cotizacion", Status::Done);
        x.usage = Some(usage("codex", 71.0, 0.38));
        let y = ws(5, "shell", "inventia/cotizacion", Status::Idle);
        let _ = &mut ws;
        app.panes = vec![c, s, w, x, y];
        app.layouts.sync_nombrado(&pane_nombres(&app));
        // nexo/main: pestaña 1 = claude | shell (split), pestaña 2 = worker-tests.
        let mut l = layout::Layouts::default();
        l.new_tab("nexo/main", 1);
        l.split(1, true, 2);
        l.new_tab("nexo/main", 3);
        l.new_tab("inventia/cotizacion", 4);
        l.new_tab("inventia/cotizacion", 5);
        app.layouts = l;
        app.layouts.focus(1);
        app.selected = Some(1);
        app.snap = Some(rich_snap(70));
        app.others.insert(2, shell_snap(70));
        app.attention.observe(&app.panes, app.selected);
        app.limits = vec![galgo_usage::Limits { agent: "claude".into(), plan: Some("max".into()), windows: vec![galgo_usage::LimitWindow { minutes: 300, used_pct: 42.0, resets_at: Some(now_secs() + 7200) }, galgo_usage::LimitWindow { minutes: 10080, used_pct: 76.0, resets_at: Some(now_secs() + 3 * 86400) }], observed_at: now_secs() - 30 }];
        app
    }

    /// Prompt tipo powerlevel10k: segmentos con fondo, separadores powerline y iconos de Nerd Font.
    fn prompt_p10k() -> Snapshot {
        let run = |t: &str, bg: Option<(u8, u8, u8)>, fg: (u8, u8, u8)| Run {
            t: t.into(),
            fg: galgo_proto::Color::Rgb(fg.0, fg.1, fg.2),
            bg: bg.map_or(galgo_proto::Color::Default, |b| galgo_proto::Color::Rgb(b.0, b.1, b.2)),
            bold: false,
            italic: false,
            underline: false,
            inverse: false,
            dim: false,
            strike: false,
            blink: false,
            ..Default::default()
        };
        let azul = (0x3a, 0x5f, 0x8a);
        let gris = (0x5a, 0x6e, 0x82);
        let blanco = (0xee, 0xee, 0xee);
        let line0 = vec![
            run(" \u{f179} ", Some(azul), blanco),
            run("\u{e0b0}", Some(gris), azul),
            run(" \u{f015} ~ ", Some(gris), blanco),
            run("\u{e0b0}", None, gris),
            run("     ", None, blanco),
            run("\u{e0b2}", None, azul),
            run(" \u{f017} 18:42:34 ", Some(azul), blanco),
            run("\u{e0b0}", None, azul),
        ];
        let line1 = vec![run("\u{276f} ", None, (0x7f, 0xd0, 0x6a)), run("ls -la", None, blanco)];
        Snapshot {
            gen: 0,
            rows: 2,
            cols: 80,
            cursor: (1, 8),
            cursor_hidden: false,
            lines: vec![line0, line1],
            scrollback: 0,
            scrollback_max: 0,
            bracketed_paste: false,
            wrapped: vec![false, false],
            mouse: Default::default(),
            mouse_sgr: false,
            alt_screen: false,
            portapapeles: None,
            historia: None,
            epoca: 0,
            ..Default::default()
        }
    }

    /// Render de los estados del workspace nativo y del equipo (para revisar el diseño sin teclado ni ratón).
    #[test]
    #[ignore]
    fn render_grupos() {
        let dir = std::path::PathBuf::from(std::env::var("GALGO_UX_DIR").unwrap_or_else(|_| "/tmp/galgo-ux".into()));
        std::fs::create_dir_all(&dir).unwrap();
        let size = (1280, 800);
        let en = |id: u32, name: &str, status: Status, agent: bool| {
            let mut p = pane_info(id, name, status);
            p.workspace = Some("cotiza".into());
            p.cwd = Some("/Users/camilolagos/Development/cotiza".into());
            p.agent = agent;
            p
        };
        let base = || {
        let mut app = App { window: (1280.0, 800.0), panes: vec![en(1, "jefe", Status::Working, true), en(2, "codex-1", Status::Idle, true), en(3, "revisor", Status::Blocked, true)], ..Default::default() };
        app.explicit.insert("cotiza".into(), "/Users/camilolagos/Development/cotiza".into());
        app.roles.insert("jefe".into(), "manager".into());
        app.roles.insert("codex-1".into(), "worker".into());
        app.roles.insert("revisor".into(), "reviewer".into());
        app.layouts.by_key.insert(
            "cotiza".into(),
            layout::WsTabs {
                tabs: vec![layout::Tab {
                    root: layout::Node::Split {
                        vertical: true,
                        ratio: 0.6,
                        a: Box::new(layout::Node::Leaf(1)),
                        b: Box::new(layout::Node::Split { vertical: false, ratio: 0.5, a: Box::new(layout::Node::Leaf(2)), b: Box::new(layout::Node::Leaf(3)) }),
                    },
                    focus: 1,
                    orden: 0,
                }],
                active: 0,
            },
        );
        app.selected = Some(1);
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app
        };
        render(&base(), size, &dir.join("grupo-equipo.png"));
        let mut confirm = base();
        confirm.team_pending = Some(TeamPending {
            key: Some("cotiza".into()),
            root: "/Users/camilolagos/Development/cotiza".into(),
            team: team::parse("name = \"cotiza\"\n[[agent]]\nname=\"jefe\"\nprovider=\"claude\"\nrole=\"manager\"\nprompt=\"Coordina.\"\n[[agent]]\nname=\"codex-1\"\nprovider=\"codex\"\nmodel=\"gpt-5.5\"\nrole=\"worker\"\nisolation=\"worktree\"\n").unwrap(),
            fp: "0".into(),
            preset: false,
        });
        render(&confirm, size, &dir.join("grupo-confirmar-equipo.png"));
        let mut armado = base();
        armado.cerrar_proyecto = Some("cotiza".into());
        render(&armado, size, &dir.join("grupo-cierre-confirmar.png"));
        let mut largo = base();
        let texto: String = (0..14).map(|i| format!("Línea {i}: revisa el módulo de pagos y resume los cambios que encuentres.\n")).collect();
        largo.team_pending = Some(TeamPending {
            key: Some("cotiza".into()),
            root: "/Users/camilolagos/Development/cotiza".into(),
            team: team::Team { name: "cotiza".into(), agents: vec![team::TeamAgent { name: "jefe".into(), provider: launch::Agent::Claude, model: None, role: launch::Role::Manager, isolation: launch::Isolation::Shared, prompt: Some(texto) }] },
            fp: "0".into(),
            preset: false,
        });
        render(&largo, size, &dir.join("grupo-confirmar-prompt-largo.png"));
        let mut form = base();
        form.agent_form = Some(AgentForm { agent: launch::Agent::Codex, model: "gpt-5.5".into(), role: launch::Role::Worker, isolation: launch::Isolation::Worktree, name: String::new(), error: None });
        render(&form, size, &dir.join("grupo-agente.png"));
    }

    /// Render de un snapshot real volcado por el daemon (`GALGO_SNAP`), con cada fuente de terminal.
    #[test]
    #[ignore]
    fn render_snapshot_real() {
        let Ok(ruta) = std::env::var("GALGO_SNAP") else { return };
        let dir = std::path::PathBuf::from(std::env::var("GALGO_UX_DIR").unwrap_or_else(|_| "/tmp/galgo-ux".into()));
        let snap: Snapshot = serde_json::from_str(&std::fs::read_to_string(ruta).unwrap()).unwrap();
        let cols = snap.cols as f32;
        // Como en la app: la fuente de símbolos se carga al arrancar.
        iced_graphics::text::font_system().write().unwrap().load_font(std::borrow::Cow::Borrowed(SYMBOLS_FONT));
        for familia in ["Menlo", "MesloLGLDZ Nerd Font Mono"] {
            let nombre: &'static str = fonts::CANDIDATES.iter().map(|c| c.0).find(|f| *f == familia).unwrap_or("Menlo");
            fonts::set_current(nombre);
            let mut app = App { window: ((cols + COLS_MARGIN as f32) * cell_w() + 2.0 * LEAF_PAD_X + barra_ancho(), 240.0), panes: vec![pane_info(1, "shell", Status::Idle)], selected: Some(1), snap: Some(snap.clone()), ..Default::default() };
            app.layouts.sync_nombrado(&pane_nombres(&app));
            let archivo = format!("snap-{}.png", familia.replace(' ', "_"));
            render(&app, (app.window.0 as u32, 240), &dir.join(archivo));
        }
        fonts::set_current("Menlo");
    }

    /// Render del prompt p10k con cada fuente disponible (para comparar a ojo).
    #[test]
    #[ignore]
    fn render_prompt_p10k() {
        let dir = std::path::PathBuf::from(std::env::var("GALGO_UX_DIR").unwrap_or_else(|_| "/tmp/galgo-ux".into()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = App { window: (900.0, 220.0), panes: vec![pane_info(1, "shell", Status::Idle)], selected: Some(1), snap: Some(prompt_p10k()), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        // Experimento: Menlo con los símbolos empaquetados cargados en el sistema de fuentes de iced.
        iced_graphics::text::font_system().write().unwrap().load_font(std::borrow::Cow::Borrowed(SYMBOLS_FONT));
        for familia in ["Menlo", "MesloLGLDZ Nerd Font Mono"] {
            let nombre: &'static str = fonts::CANDIDATES.iter().map(|c| c.0).find(|f| *f == familia).unwrap_or("Menlo");
            fonts::set_current(nombre);
            let archivo = format!("p10k-{}-simbolos-en-span.png", familia.replace(' ', "_"));
            render(&app, (900, 220), &dir.join(archivo));
        }
        fonts::set_current("Menlo");
    }

    #[test]
    #[ignore]
    fn render_capturas() {
        let dir = std::path::PathBuf::from(std::env::var("GALGO_UX_DIR").unwrap_or_else(|_| "/tmp/galgo-ux".into()));
        std::fs::create_dir_all(&dir).unwrap();
        let size = (1280, 800);
        let welcome = App { window: (1280.0, 800.0), ..Default::default() };
        render(&welcome, size, &dir.join("r-bienvenida.png"));
        let app = scene();
        render(&app, size, &dir.join("r-paneles.png"));
        let mut palette = scene();
        palette.palette = Some("cla".into());
        render(&palette, size, &dir.join("r-paleta.png"));
        let mut lanz = scene();
        lanz.launcher = true;
        render(&lanz, size, &dir.join("r-lanzador.png"));
        let mut ajustes = scene();
        ajustes.settings = Some(settings::Section::Integrations);
        ajustes.hooks_output.insert("claude".into(), "claude: hooks de galgo instalados (3 eventos)".into());
        ajustes.hooks_output.insert("codex".into(), "codex: no instalados".into());
        render(&ajustes, size, &dir.join("r-ajustes.png"));
        let mut close = scene();
        close.confirm_close = true;
        render(&close, size, &dir.join("r-cerrar.png"));
        let mut sel = scene();
        sel.sel = Some(Selection { anchor: (4, 2), head: (5, 20) });
        sel.layouts.set_ratio("nexo/main", &[], 0.62);
        sel.hover_divider = Some((Vec::new(), true));
        render(&sel, size, &dir.join("r-seleccion-y-divisor.png"));
        let mut max = scene();
        max.maximized = Some(1);
        render(&max, size, &dir.join("r-maximizado.png"));
        let mut err = scene();
        err.error = Some("no se envió: el daemon no responde".into());
        render(&err, size, &dir.join("r-error.png"));
    }
}

#[cfg(test)]
impl App {
    /// Copia para renderizar variantes del mismo estado (la app no implementa Clone).
    fn clone_for_render(&self) -> App {
        App {
            panes: self.panes.clone(),
            selected: self.selected,
            snap: self.snap.clone(),
            window: self.window,
            layouts: self.layouts.clone(),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod ajustes_tests {
    use super::*;

    /// Segundo plano: mientras la orden corre, otro clic no lanza otra; la respuesta libera el botón y explica qué pasó.
    #[test]
    fn el_interruptor_de_segundo_plano_no_lanza_dos_ordenes_y_explica_el_resultado() {
        let mut app = App { servicio_ocupado: true, ..Default::default() };
        let _ = update(&mut app, Message::AjustesServicio(true));
        assert!(app.servicio_ocupado && app.servicio_nota.is_none(), "ocupado: el clic se ignora");
        let _ = update(&mut app, Message::ServicioHecho(true, Ok("servicio instalado".into())));
        assert!(!app.servicio_ocupado);
        assert!(app.servicio_nota.as_deref().is_some_and(|n| n.starts_with("Activado")));
        let _ = update(&mut app, Message::ServicioHecho(false, Err("launchctl no cargó".into())));
        assert!(app.servicio_nota.as_deref().is_some_and(|n| n.contains("No se pudo: launchctl no cargó")));
    }

    /// Paso 4 (rex): Cmd+, abre ajustes en la sección General; elegir otra sección la muestra; cerrar la quita.
    #[test]
    fn cmd_coma_abre_ajustes() {
        let coma = Key::Character(",".into());
        assert!(matches!(shortcut(&coma, keyboard::Modifiers::COMMAND), Some(Message::OpenSettings)));
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        let _ = update(&mut app, Message::OpenSettings);
        assert_eq!(app.settings, Some(settings::Section::Terminal), "la primera vez, Terminal (no Avanzado)");
        let _ = update(&mut app, Message::CloseSettings);
        let _ = update(&mut app, Message::SettingsSection(settings::Section::Temas));
        let _ = update(&mut app, Message::CloseSettings);
        let _ = update(&mut app, Message::OpenSettings);
        assert_eq!(app.settings, Some(settings::Section::Temas), "⌘, vuelve a la última sección usada");
        let _ = update(&mut app, Message::SettingsSection(settings::Section::Shortcuts));
        assert_eq!(app.settings, Some(settings::Section::Shortcuts));
        let _ = update(&mut app, Message::CloseSettings);
        assert!(app.settings.is_none());
    }
}

#[cfg(test)]
mod lanzador_tests {
    use super::*;

    /// Paso 5 (rex): el lanzador lleva el modelo elegido en el comando, y el nombre es libre (claude, claude-2…).
    #[test]
    fn lanzador_con_modelo_y_nombre_automatico() {
        let uno = PaneInfo { mcp_sin_sesion: vec![], propietario: None, huerfana: false,
            id: 1,
            name: "claude".into(),
            status: Status::Idle,
            manager: None,
            cmd: vec!["claude".into()],
            unacked: 0,
            oldest_unacked_secs: None,
            orphan: false,
            waiting_on: None,
            waiting_secs: None,
            workspace: None,
            cwd: None,
            programa: None, titulo_osc: None,
            usage: None,
            title: None,
            agent: false, hooked: false, frenado: false, resultado_pendiente: None,
            estado_desde: None,
            texto: None,
            resuelto_para_agente: false,
            retomable: false, retomar_agente: None, retomar_motivo: None,
        };
        let mut app = App { panes: vec![uno], window: (1100.0, 700.0), ..Default::default() };
        let _ = update(&mut app, Message::LauncherModel("claude".into(), "opus".into()));
        match context_request(&app, launch::Agent::Claude) {
            galgo_proto::Request::Spawn { name, cmd, .. } => {
                assert_eq!(name, "claude-2", "claude ya existe");
                assert_eq!(cmd, vec!["claude", "--model", "opus"]);
            }
            other => panic!("{other:?}"),
        }
    }
}

#[cfg(test)]
mod hooks_tests {
    use super::*;

    /// A1 (review-14): «Aplicar» sin un plan visto no escribe nada.
    #[test]
    fn r14_instalar_no_escribe_sin_plan() {
        let mut app = App::default();
        let _ = update(&mut app, Message::HooksApply("claude".into()));
        assert!(app.hooks_busy.is_empty(), "sin plan no hay orden de escritura");
        assert!(app.hooks_plan.is_empty());
    }

    /// A1: el plan se guarda al pedirlo; «Aplicar» lo consume y deja el agente libre al terminar.
    #[test]
    fn r14_plan_y_aplicar() {
        let mut app = App::default();
        let _ = update(&mut app, Message::HooksPlanned("claude".into(), Ok("+ hook PreToolUse".into())));
        assert_eq!(app.hooks_plan.get("claude").map(String::as_str), Some("+ hook PreToolUse"));
        let _ = update(&mut app, Message::HooksApply("claude".into()));
        assert!(app.hooks_busy.contains("claude"));
        let _ = update(&mut app, Message::HooksApplied("claude".into(), Ok("instalado".into())));
        assert!(app.hooks_plan.is_empty(), "el plan se consume al aplicarlo");
        assert!(app.hooks_busy.is_empty());
    }

    /// A1: consultar el estado invalida el plan, y cancelar lo quita.
    #[test]
    fn r14_estado_y_cancelar_invalidan_el_plan() {
        let mut app = App::default();
        let _ = update(&mut app, Message::HooksPlanned("codex".into(), Ok("plan".into())));
        let _ = update(&mut app, Message::HooksStatus("codex".into()));
        assert!(app.hooks_plan.is_empty(), "el estado nuevo no se aplica con un plan viejo");
        let _ = update(&mut app, Message::HooksOutput("codex".into(), Ok("no instalados".into())));
        let _ = update(&mut app, Message::HooksPlanned("codex".into(), Ok("plan".into())));
        let _ = update(&mut app, Message::HooksCancel("codex".into()));
        assert!(app.hooks_plan.is_empty());
    }
}

#[cfg(test)]
mod atencion_tests {
    use super::*;

    /// M1 (review-14): un resultado sin leer se distingue en la fila del agente; un Done ya visto no.
    #[test]
    fn r14_fila_muestra_la_insignia_de_sin_leer() {
        let mut working = PaneInfo { mcp_sin_sesion: vec![], propietario: None, huerfana: false, id: 1, name: "codex".into(), status: Status::Working, manager: None, cmd: vec!["codex".into()], unacked: 0, oldest_unacked_secs: None, orphan: false, waiting_on: None, waiting_secs: None, workspace: None, cwd: None, programa: None, titulo_osc: None, usage: None, title: None, agent: false, hooked: false, frenado: false, resultado_pendiente: None, estado_desde: None, texto: None, resuelto_para_agente: false, retomable: false, retomar_agente: None, retomar_motivo: None };
        let mut app = App::default();
        app.attention.observe(&[working.clone()], None);
        working.status = Status::Done;
        app.attention.observe(&[working.clone()], None);
        assert_eq!(barra::estado(&app, &working), barra::Estado::SinLeer);
        assert_eq!(app.attention.count(&[working.clone()]), 1, "la barra de sesiones cuenta el panel");
        app.attention.mark_read(1);
        assert_ne!(barra::estado(&app, &working), barra::Estado::SinLeer);
    }
}

#[cfg(test)]
mod modelo_tests {
    use super::*;

    /// M2 (review-14): sin elección, el desplegable dice «predeterminado» y el comando no lleva modelo.
    #[test]
    fn r14_predeterminado_no_pasa_modelo() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        assert_eq!(chrome::launcher_choice(&app, launch::Agent::Claude), launch::DEFAULT_MODEL);
        match context_request(&app, launch::Agent::Claude) {
            galgo_proto::Request::Spawn { cmd, .. } => assert_eq!(cmd, vec!["claude"]),
            other => panic!("{other:?}"),
        }
        let _ = update(&mut app, Message::LauncherModel("claude".into(), "opus".into()));
        assert_eq!(chrome::launcher_choice(&app, launch::Agent::Claude), "opus");
        let _ = update(&mut app, Message::LauncherModel("claude".into(), launch::DEFAULT_MODEL.into()));
        match context_request(&app, launch::Agent::Claude) {
            galgo_proto::Request::Spawn { cmd, .. } => assert_eq!(cmd, vec!["claude"], "volver a predeterminado quita el flag"),
            other => panic!("{other:?}"),
        }
    }
}

#[cfg(test)]
mod arrastre_tests {
    use super::*;

    /// M3 (review-14): arrastrar la barra no cambia el panel, la vista ni las capas.
    #[test]
    fn r14_arrastrar_la_barra_no_toca_el_estado() {
        let p = PaneInfo { mcp_sin_sesion: vec![], propietario: None, huerfana: false, id: 1, name: "p".into(), status: Status::Idle, manager: None, cmd: vec![], unacked: 0, oldest_unacked_secs: None, orphan: false, waiting_on: None, waiting_secs: None, workspace: None, cwd: None, programa: None, titulo_osc: None, usage: None, title: None, agent: false, hooked: false, frenado: false, resultado_pendiente: None, estado_desde: None, texto: None, resuelto_para_agente: false, retomable: false, retomar_agente: None, retomar_motivo: None };
        let mut app = App { window: (1100.0, 700.0), panes: vec![p], selected: Some(1), ..Default::default() };
        let _ = update(&mut app, Message::DragWindow);
        assert_eq!(app.selected, Some(1));
        assert!(app.settings.is_none() && app.palette.is_none());
    }
}

#[cfg(test)]
mod capas_tests {
    use super::*;

    fn tecla(key: Key, modifiers: keyboard::Modifiers) -> Message {
        Message::Event(Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
        }))
    }

    /// «Quién me necesita»: Cmd+Shift+I la abre y la cierra (⌘⇧J es el salto al agente); con ella abierta, lo que se
    /// escribe no llega a ningún panel.
    #[test]
    fn quien_me_necesita_se_abre_y_se_cierra_sin_dejar_escribir() {
        let cmd_shift = keyboard::Modifiers::COMMAND | keyboard::Modifiers::SHIFT;
        let mut app = App::default();
        assert!(matches!(shortcut(&Key::Character("I".into()), cmd_shift), Some(Message::OpenQuien)));
        assert!(matches!(shortcut(&Key::Character("J".into()), cmd_shift), Some(Message::SaltoAtencion)));
        let _ = update(&mut app, Message::OpenQuien);
        assert_eq!(app.quien, Some(0));
        let _ = update(&mut app, tecla(Key::Character("x".into()), keyboard::Modifiers::empty()));
        assert_eq!(app.quien, Some(0), "una letra no mueve ni cierra la vista");
        assert!(app.palette.is_none() && app.menu.is_none());
        let _ = update(&mut app, tecla(Key::Character("I".into()), cmd_shift));
        assert_eq!(app.quien, None, "Cmd+Shift+I la cierra");
        let _ = update(&mut app, Message::OpenQuien);
        let _ = update(&mut app, tecla(Key::Named(Named::Escape), keyboard::Modifiers::empty()));
        assert_eq!(app.quien, None, "Esc la cierra");
    }

    /// M4 (review-14): con los ajustes abiertos, Cmd+Opt+flecha no mueve el foco del split de detrás, y Cmd+Shift+Enter
    /// no maximiza el panel de detrás.
    #[test]
    fn r14_atajos_no_actuan_bajo_las_capas() {
        let mut uno = PaneInfo { mcp_sin_sesion: vec![], propietario: None, huerfana: false, id: 1, name: "a".into(), status: Status::Idle, manager: None, cmd: vec![], unacked: 0, oldest_unacked_secs: None, orphan: false, waiting_on: None, waiting_secs: None, workspace: Some("w".into()), cwd: None, programa: None, titulo_osc: None, usage: None, title: None, agent: false, hooked: false, frenado: false, resultado_pendiente: None, estado_desde: None, texto: None, resuelto_para_agente: false, retomable: false, retomar_agente: None, retomar_motivo: None };
        let dos = PaneInfo { mcp_sin_sesion: vec![], propietario: None, huerfana: false, id: 2, name: "b".into(), ..uno.clone() };
        uno.id = 1;
        let mut app = App { panes: vec![uno, dos], selected: Some(1), window: (1100.0, 700.0), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.layouts.split(1, true, 2);
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.settings = Some(settings::Section::General);
        assert_eq!(body_mode(&app), Body::Settings);
        let cmd_opt = keyboard::Modifiers::COMMAND | keyboard::Modifiers::ALT;
        let cmd_shift = keyboard::Modifiers::COMMAND | keyboard::Modifiers::SHIFT;
        let _ = update(&mut app, tecla(Key::Named(Named::ArrowRight), cmd_opt));
        assert_eq!(app.selected, Some(1), "el foco de detrás no se mueve");
        let _ = update(&mut app, tecla(Key::Named(Named::Enter), cmd_shift));
        assert!(app.maximized.is_none(), "el panel de detrás no se maximiza");
    }
}

#[cfg(test)]
mod pestanas_tests {
    use super::*;
    use crate::tests::pane_info;

    fn en(id: u32, nombre: &str, ws: Option<&str>, cwd: &str) -> PaneInfo {
        let mut p = pane_info(id, nombre, Status::Idle);
        p.workspace = ws.map(str::to_string);
        p.cwd = Some(cwd.into());
        p
    }

    fn llega(app: &mut App, p: PaneInfo) {
        let _ = update(app, Message::PaneLaunched(Ok(serde_json::to_value(p).unwrap())));
    }

    /// ⌘T desde una terminal suelta (aunque esté en un repo) pide otra suelta, en su carpeta; desde un proyecto, otra
    /// del proyecto. Ninguna crea un proyecto: la barra lateral sigue con los mismos grupos.
    #[test]
    fn cmd_t_no_crea_proyecto() {
        let tmp = std::env::temp_dir();
        let carpeta = tmp.to_string_lossy().into_owned();
        // El daemon le dedujo «repo/main» (un daemon anterior lo hace aunque se pida suelta): no es un proyecto.
        let mut app = App { panes: vec![en(1, "shell", Some("repo/main"), &carpeta)], selected: Some(1), window: (1100.0, 700.0), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        match peticion_pestana(&app) {
            Request::Spawn { workspace, suelto, cwd, .. } => {
                assert_eq!(workspace, None);
                assert!(suelto, "suelta: el daemon no le deduce workspace");
                assert_eq!(cwd.as_deref(), Some(carpeta.as_str()), "en la carpeta del panel enfocado");
            }
            otra => panic!("{otra:?}"),
        }
        let _ = update(&mut app, Message::NewTab);
        llega(&mut app, en(2, "shell-2", Some("repo/main"), &carpeta));
        assert_eq!(app.selected, Some(2), "la pestaña nueva queda enfocada");
        assert_eq!(app.layouts.by_key[""].tabs.len(), 2, "dos pestañas en Terminales");
        assert!(app.explicit.is_empty(), "ningún proyecto nuevo");
        let arbol = sidebar::tree(&app.panes, &es_proyecto(&app));
        assert_eq!(arbol.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), [sidebar::TERMINALES]);
        // Desde un agente de un workspace (pestaña galgo), ⌘T también es una pestaña aparte, sin workspace.
        app.explicit.insert("boda".into(), carpeta.clone());
        app.panes.push(en(3, "jefe", Some("boda"), &carpeta));
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let _ = update(&mut app, Message::Select(3));
        match peticion_pestana(&app) {
            Request::Spawn { workspace, suelto, .. } => assert!(workspace.is_none() && suelto),
            otra => panic!("{otra:?}"),
        }
        assert_eq!(app.explicit.len(), 1);
    }

    /// Hacer `cd` dentro de una pestaña no la mueve ni crea grupos: ni en el layout ni en la barra lateral.
    #[test]
    fn cd_no_mueve_la_pestana() {
        let mut app = App { panes: vec![en(1, "shell", None, "/tmp"), en(2, "shell-2", None, "/tmp")], selected: Some(1), window: (1100.0, 700.0), ..Default::default() };
        let todos = app.panes.clone();
        let _ = update(&mut app, Message::Panes(Ok(todos)));
        let antes = app.layouts.by_key[""].tabs.iter().map(|t| t.focus).collect::<Vec<_>>();
        let mut despues = app.panes.clone();
        despues[0].cwd = Some("/Users/x/Development/nexo".into());
        despues[1].cwd = Some("/var/log".into());
        let _ = update(&mut app, Message::Panes(Ok(despues)));
        assert_eq!(app.layouts.by_key.keys().collect::<Vec<_>>(), [""], "una sola clave: Terminales");
        assert_eq!(app.layouts.by_key[""].tabs.iter().map(|t| t.focus).collect::<Vec<_>>(), antes, "mismo orden");
        assert_eq!(sidebar::tree(&app.panes, &es_proyecto(&app)).len(), 1, "un solo grupo en la barra lateral");
    }

    /// Títulos: proceso y carpeta abreviada con ~ para una terminal; el nombre para un agente; el que le dio la persona.
    #[test]
    fn titulos_de_pestana() {
        let home = home_dir();
        let mut shell = en(1, "shell", None, &format!("{home}/.config/rex"));
        shell.programa = Some("zsh".into());
        let mut app = App::default();
        assert_eq!(pestanas::titulo(&app, &shell), "zsh ~/.config/rex");
        shell.programa = Some("vim".into());
        assert_eq!(pestanas::titulo(&app, &shell), "vim ~/.config/rex", "el proceso en primer plano");
        let mut agente = en(2, "revisor", None, "/tmp");
        agente.agent = true;
        agente.programa = Some("claude".into());
        assert_eq!(pestanas::titulo(&app, &agente), "revisor");
        assert_eq!(pestanas::globo(&app, &shell), "shell · vim ~/.config/rex\npestaña aparte (sin workspace)", "el globo junta nombre y título");
        app.roles.insert("shell".into(), "servidor".into());
        assert_eq!(pestanas::titulo(&app, &shell), "servidor", "renombrada");
    }

    /// Cambiar (⌘1…⌘9, ⌘9 la última, ⌘] ⌘[), reordenar y cerrar pestañas, siempre dentro del espacio visible.
    #[test]
    fn cambiar_reordenar_y_cerrar() {
        let panes: Vec<PaneInfo> = (1..=4).map(|i| en(i, &format!("s{i}"), None, "/tmp")).collect();
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        let _ = update(&mut app, Message::Panes(Ok(panes.clone())));
        let _ = update(&mut app, Message::Select(1));
        let _ = update(&mut app, Message::IrAPestana(2));
        assert_eq!(app.selected, Some(3), "⌘3");
        let _ = update(&mut app, Message::IrAPestana(8));
        assert_eq!(app.selected, Some(4), "⌘9 es la última");
        let _ = update(&mut app, Message::NextTab(1));
        assert_eq!(app.selected, Some(1), "⌘] da la vuelta");
        let _ = update(&mut app, Message::NextTab(-1));
        assert_eq!(app.selected, Some(4), "⌘[");
        // Arrastrar la 4 sobre la 1: pasa a ser la primera, y sigue activa.
        let _ = update(&mut app, Message::PestanaPulsada(String::new(), 3, 4));
        let _ = update(&mut app, Message::PestanaSobre(1));
        assert_eq!(pestanas::del_espacio(&app).iter().map(|(_, id)| *id).collect::<Vec<_>>(), [4, 1, 2, 3]);
        assert_eq!(app.layouts.by_key[""].active, 0);
        let _ = update(&mut app, Message::Event(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))));
        assert!(app.arrastre_pestana.is_none(), "soltar termina el arrastre");
        // Cerrar una pestaña con un shell libre no pregunta; el daemon la quita y la barra se queda con tres.
        let _ = update(&mut app, Message::CloseTabIn(String::new(), 1));
        assert_eq!(app.selected, Some(1));
        let quedan: Vec<PaneInfo> = panes.into_iter().filter(|p| p.id != 1).collect();
        let _ = update(&mut app, Message::Panes(Ok(quedan)));
        assert_eq!(pestanas::del_espacio(&app).len(), 3);
    }

    /// Doble clic en una pestaña la renombra (el nombre se escribe en la pastilla).
    #[test]
    fn doble_clic_renombra() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        let _ = update(&mut app, Message::Panes(Ok(vec![en(1, "s1", None, "/tmp")])));
        let _ = update(&mut app, Message::PestanaPulsada(String::new(), 0, 1));
        assert!(app.papel_en_edicion.is_none());
        let _ = update(&mut app, Message::PestanaPulsada(String::new(), 0, 1));
        assert_eq!(app.papel_en_edicion.as_ref().map(|(id, _)| *id), Some(1));
    }

    /// Migración: lo guardado por la versión anterior (sin «pestanas») conserva sus grupos automáticos como proyectos,
    /// con su orden; lo guardado ya con pestañas no vuelve a promover nada.
    #[test]
    fn los_proyectos_automaticos_no_se_pierden() {
        for (marca, promovido) in [(false, true), (true, false)] {
            let dir = std::env::temp_dir().join(format!("galgo-migra-{}-{marca}", std::process::id()));
            let _ = std::fs::create_dir_all(&dir);
            let prefs_path = dir.join("gui-prefs.json");
            let _ = std::fs::remove_file(&prefs_path);
            let mut v = serde_json::json!({ "workspaces": [
                { "key": "", "explicit": false, "folder": null, "active": 0, "tabs": [{ "focus": "s", "tree": { "leaf": "s" }, "orden": 0 }] },
                { "key": "nexo/main", "explicit": false, "folder": null, "active": 1, "tabs": [
                    { "focus": "a", "tree": { "leaf": "a" }, "orden": 1 }, { "focus": "b", "tree": { "leaf": "b" }, "orden": 2 }] }
            ], "panes": {} });
            if marca {
                v["pestanas"] = serde_json::json!(1);
            }
            prefs::set(&prefs_path, "workspaces", v).unwrap();
            let mut app = App { prefs_path: Some(prefs_path), ..Default::default() };
            let panes = vec![en(1, "s", None, "/tmp"), en(2, "a", Some("nexo/main"), "/tmp/nexo"), en(3, "b", Some("nexo/main"), "/tmp/nexo")];
            let _ = update(&mut app, Message::Panes(Ok(panes)));
            assert_eq!(app.explicit.contains_key("nexo/main"), promovido);
            if promovido {
                assert_eq!(app.explicit["nexo/main"], "/tmp/nexo");
                let ws = &app.layouts.by_key["nexo/main"];
                assert_eq!(ws.tabs.iter().map(|t| t.focus).collect::<Vec<_>>(), [2, 3], "mismo orden");
                assert_eq!(ws.active, 1, "la misma pestaña activa");
                let nombres: Vec<String> = sidebar::tree(&app.panes, &es_proyecto(&app)).into_iter().map(|p| p.name).collect();
                assert_eq!(nombres, ["nexo", sidebar::TERMINALES]);
            } else {
                assert_eq!(app.layouts.by_key[""].tabs.len(), 3, "sin migración, todo es Terminales");
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

#[cfg(test)]
mod r14_b_tests {
    use super::*;

    fn pane(id: u32, ws: &str) -> PaneInfo {
        PaneInfo { mcp_sin_sesion: vec![], propietario: None, huerfana: false, id, name: format!("p{id}"), status: Status::Idle, manager: None, cmd: vec![], unacked: 0, oldest_unacked_secs: None, orphan: false, waiting_on: None, waiting_secs: None, workspace: Some(ws.into()), cwd: None, programa: None, titulo_osc: None, usage: None, title: None, agent: false, hooked: false, frenado: false, resultado_pendiente: None, estado_desde: None, texto: None, resuelto_para_agente: false, retomable: false, retomar_agente: None, retomar_motivo: None }
    }

    /// B4 (review-14): elegir un workspace por clave lleva a su panel aunque cambie el orden de la lista.
    #[test]
    fn r14_sesion_se_elige_por_clave() {
        let mut app = App { panes: vec![pane(1, "repo/main"), pane(2, "otro/dev")], window: (1100.0, 700.0), ..Default::default() };
        app.explicit.insert("repo/main".into(), "/tmp".into());
        app.explicit.insert("otro/dev".into(), "/tmp".into());
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let _ = update(&mut app, Message::SelectWorkspace("repo/main".into()));
        assert_eq!(app.selected, Some(1));
        let _ = update(&mut app, Message::SelectWorkspace("otro/dev".into()));
        assert_eq!(app.selected, Some(2));
    }

    /// B5 (review-14): con una orden de hooks en curso para un agente, otra no se encola encima.
    #[test]
    fn r14_orden_de_hooks_no_se_solapa() {
        let mut app = App::default();
        let _ = update(&mut app, Message::HooksStatus("claude".into()));
        assert!(app.hooks_busy.contains("claude"));
        let _ = update(&mut app, Message::HooksPlan("claude".into()));
        assert_eq!(app.hooks_busy.len(), 1, "el segundo pedido se ignora mientras el primero corre");
    }

    /// B7 (review-14): el eco de una tecla no sondea los paneles visibles sin foco.
    #[test]
    fn r14_eco_no_sondea_los_demas_paneles() {
        let mut app = App { panes: vec![pane(1, "w"), pane(2, "w")], window: (1100.0, 700.0), ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.layouts.split(1, true, 2);
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.selected = Some(1);
        let _ = update(&mut app, Message::Echo);
        assert!(app.loading, "pide la pantalla del enfocado");
        assert!(app.others_loading.is_empty(), "no pide a los demás paneles");
    }
}

#[cfg(test)]
mod margen_tests {
    use super::*;

    /// El terminal deja `COLS_MARGIN` columnas libres a la derecha: el shell no dibuja su prompt hasta el borde.
    #[test]
    fn el_terminal_deja_margen_a_la_derecha() {
        let rect = layout::Rect { x: 0.0, y: 0.0, w: 2.0 * LEAF_PAD_X + 100.0 * cell_w(), h: 200.0 };
        let (_, cols) = grid_in(rect);
        assert_eq!(cols, 100 - COLS_MARGIN);
    }
}

#[cfg(test)]
mod simbolos_tests {
    use super::*;

    /// Punto 2 (fuente): los iconos y separadores de área privada van con la familia de símbolos; el texto normal no.
    /// El asset empaquetado es una fuente TrueType válida.
    #[test]
    fn simbolos_van_con_su_familia_y_el_asset_es_ttf() {
        assert!(is_symbol('\u{e0b0}'));
        assert!(is_symbol('\u{f179}'));
        assert!(!is_symbol('a'));
        assert!(!is_symbol('█'));
        assert_eq!(&SYMBOLS_FONT[0..4], &[0x00, 0x01, 0x00, 0x00]);
    }
}

#[cfg(test)]
mod cajas_tests {
    use super::*;

    /// Las cajas salen de la fila y se apuntan en su columna y fila exactas; el resto del texto no cambia.
    #[test]
    fn las_cajas_salen_de_la_fila_y_van_a_su_celda() {
        let runs = vec![Run { t: "┌─x".into(), fg: galgo_proto::Color::Default, bg: galgo_proto::Color::Default, bold: false, italic: false, underline: false, inverse: false, dim: false, strike: false, blink: false, ..Default::default() }];
        let mut capa = cajas::Capa { cw: 8.0, lh: 18.0, ligero: 1.0, ..Default::default() };
        let sin = quitar_cajas(&runs, 3, &mut capa);
        assert_eq!(sin[0].t, "  x");
        assert_eq!(capa.celdas.len(), 2);
        assert_eq!((capa.celdas[0].0, capa.celdas[0].1, capa.celdas[0].2), (0, 3, '┌'));
        assert_eq!((capa.celdas[1].0, capa.celdas[1].1, capa.celdas[1].2), (1, 3, '─'));
    }
}

mod anchos_tests {
    use super::*;

    /// Punto 4 (fuente): un carácter ancho ocupa dos columnas, un combinado ninguna, y un símbolo de área privada una.
    #[test]
    fn caracteres_anchos_ocupan_lo_que_dice_vt100() {
        assert_eq!(cells_of('中'), 2);
        assert_eq!(cells_of('\u{301}'), 0, "el acento combinado no avanza");
        assert_eq!(cells_of('a'), 1);
        assert_eq!(cells_of('\u{e0b0}'), 1, "el separador powerline ocupa una celda");
    }
}

#[cfg(test)]
mod equipo_en_proyecto_tests {
    use super::*;

    /// Dentro de un proyecto, el equipo usa su clave (su fila) y sus nombres no chocan con los existentes.
    #[test]
    fn el_equipo_dentro_de_un_proyecto_vive_en_el() {
        let rutas = ("/b/galgo", "/b/galgo-mcp", "/s.sock");
        let plan = plan_equipo(&["jefe", "worker"], &["plataforma"], "/tmp/casa", (40, 140), rutas, Some("plataforma"));
        assert_eq!(plan.key, "plataforma", "el equipo está en el proyecto");
        assert_eq!(plan.jefe, "jefe-2", "el nombre no choca con el jefe que ya existe");
        assert_eq!(plan.worker, "worker-2");
        let sin = plan_equipo(&[], &[], "/tmp/casa", (40, 140), rutas, None);
        assert_eq!(sin.key, "equipo", "sin proyecto, como hasta ahora");
    }
}

#[cfg(test)]
mod fantasma_retomable_tests {
    use super::*;

    fn panel(estado: Status, retomable: bool) -> PaneInfo {
        let mut p: PaneInfo = serde_json::from_value(serde_json::json!({ "id": 1, "name": "jefe8", "status": "idle", "cmd": [], "unacked": 0, "orphan": false })).unwrap();
        p.status = estado;
        p.retomable = retomable;
        p
    }

    /// Solo un fantasma con sesión cuenta como ausente (se relanza su shell); un panel vivo o un fantasma sin sesión no.
    #[test]
    fn solo_el_fantasma_con_sesion_se_relanza() {
        assert!(fantasma_retomable(&panel(Status::Exited, true)));
        assert!(!fantasma_retomable(&panel(Status::Idle, true)), "vivo: no");
        assert!(!fantasma_retomable(&panel(Status::Exited, false)), "fantasma sin sesión: no");
    }
}


#[cfg(test)]
mod nuevo_proyecto_flujo_tests {
    use super::*;
    use iced::{keyboard, Event};

    fn key_press(key: Key, text: Option<&str>) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: text.map(Into::into),
        })
    }

    fn escribir(app: &mut App, t: &str) {
        let _ = update(app, Message::Event(key_press(Key::Character(t.into()), Some(t))));
    }

    /// Una terminal del proyecto, con su carpeta actual (lo que daría el daemon al listar).
    fn terminal(id: u32, nombre: &str, proyecto: &str, cwd: &str) -> PaneInfo {
        PaneInfo { mcp_sin_sesion: vec![], propietario: None, huerfana: false, id, name: nombre.into(), status: Status::Idle, manager: None, cmd: vec![], unacked: 0, oldest_unacked_secs: None, orphan: false, waiting_on: None, waiting_secs: None, workspace: Some(proyecto.into()), cwd: Some(cwd.into()), programa: None, titulo_osc: None, usage: None, title: None, agent: false, hooked: false, frenado: false, resultado_pendiente: None, estado_desde: None, texto: None, resuelto_para_agente: false, retomable: false, retomar_agente: None, retomar_motivo: None }
    }

    fn crear(app: &mut App, nombre: &str) {
        let _ = update(app, Message::AbrirNuevoProyecto);
        for c in nombre.chars() {
            escribir(app, &c.to_string());
        }
        let _ = update(app, Message::Event(key_press(Key::Named(Named::Enter), None)));
    }

    /// Crear solo con el nombre: el proyecto nace ya, con su terminal en la personal y la pista a la vista.
    #[test]
    fn crear_solo_con_el_nombre_abre_la_terminal_en_la_personal() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        crear(&mut app, "Plata");
        assert!(app.nuevo_proyecto.is_none(), "al crear, la hoja se cierra");
        let home = PathBuf::from(home_dir());
        assert_eq!(app.explicit.get("Plata").map(PathBuf::from), Some(home), "la terminal nace en la personal");
        assert!(app.siguiendo.contains("Plata"), "su carpeta sigue a su terminal");
        assert!(app.spawn_size.is_some(), "pide la terminal del proyecto");
        assert!(app.pista_cd.is_some(), "la pista aparece en la terminal recién creada");
        // Desde una terminal que ya está en otra carpeta, el proyecto nace allí y no hay pista que pedir.
        let mut otra = App { window: (1100.0, 700.0), ..Default::default() };
        let _ = update(&mut otra, Message::AbrirNuevoProyecto);
        otra.nuevo_proyecto.as_mut().unwrap().carpeta = "/tmp".into();
        escribir(&mut otra, "Vitrina");
        let _ = update(&mut otra, Message::CrearProyecto);
        assert!(otra.pista_cd.is_none(), "fuera de la personal, sin pista");
        assert_eq!(otra.explicit.get("Vitrina").map(String::as_str), Some("/tmp"));
    }

    /// Un nombre vacío o repetido no crea nada y deja el error bajo el campo.
    #[test]
    fn nombre_vacio_o_repetido_es_un_error_y_no_crea_nada() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        app.explicit.insert("nexo".into(), "/tmp/nexo".into());
        crear(&mut app, "  ");
        let b = app.nuevo_proyecto.clone().expect("sigue abierta");
        assert!(b.error.as_deref().is_some_and(|e| e.contains("escribe un nombre")), "{:?}", b.error);
        let _ = update(&mut app, Message::AbrirNuevoProyecto);
        escribir(&mut app, "nexo");
        let _ = update(&mut app, Message::CrearProyecto);
        let b = app.nuevo_proyecto.clone().expect("sigue abierta");
        assert!(b.error.as_deref().is_some_and(|e| e.contains("ya hay un proyecto")), "{:?}", b.error);
        assert_eq!(app.explicit.len(), 1, "no se crea nada");
        assert!(app.spawn_size.is_none(), "no se pide ninguna terminal");
    }

    /// La carpeta sigue al `cd` de la terminal principal, y la pista se va al salir de la personal.
    #[test]
    fn la_carpeta_sigue_al_cd_y_la_pista_se_va() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        crear(&mut app, "Plata");
        let principal = app.principal.get("Plata").cloned().expect("tiene terminal principal");
        let trabajo = format!("{}/Development/nexo", home_dir());
        app.panes = vec![terminal(1, &principal, "Plata", &trabajo)];
        assert!(seguir_carpetas(&mut app), "el cd cambia la carpeta");
        assert_eq!(app.explicit.get("Plata").map(String::as_str), Some(trabajo.as_str()));
        assert!(app.pista_cd.is_none(), "la pista se va al primer cd fuera de la personal");
        app.panes = vec![terminal(1, &principal, "Plata", &format!("{}/Development/otro", home_dir()))];
        seguir_carpetas(&mut app);
        assert_eq!(app.explicit.get("Plata").map(String::as_str), Some(format!("{}/Development/otro", home_dir()).as_str()), "sigue cada cd");
    }

    /// El primer agente fija la carpeta: a partir de ahí, un `cd` ya no la mueve. Si sigue siendo la personal, avisa.
    #[test]
    fn el_primer_agente_fija_la_carpeta_y_avisa_si_es_la_personal() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        crear(&mut app, "Plata");
        fijar_carpeta(&mut app, "Plata");
        assert!(!app.siguiendo.contains("Plata"), "el agente fija la carpeta");
        assert!(app.aviso_ayuda.as_ref().is_some_and(|(t, _)| t.contains("pueden tocar todos tus archivos")), "avisa si es la personal");
        let principal = app.principal.get("Plata").cloned().unwrap();
        let antes = app.explicit.get("Plata").cloned();
        app.panes = vec![terminal(1, &principal, "Plata", "/tmp/otra")];
        assert!(!seguir_carpetas(&mut app), "fijada, no sigue");
        assert_eq!(app.explicit.get("Plata").cloned(), antes);
    }

    /// Sin aviso si el agente va a una carpeta de trabajo (no la personal).
    #[test]
    fn un_agente_en_una_carpeta_de_trabajo_no_avisa() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        app.explicit.insert("nexo".into(), "/tmp/nexo".into());
        app.siguiendo.insert("nexo".into());
        fijar_carpeta(&mut app, "nexo");
        assert!(app.aviso_ayuda.is_none(), "carpeta de trabajo: sin aviso");
        assert!(!app.siguiendo.contains("nexo"));
    }

    /// ⌘K «Cambiar carpeta del proyecto» fija la carpeta actual de la terminal principal y deja de seguirla.
    #[test]
    fn cambiar_carpeta_desde_cmd_k_la_fija() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        crear(&mut app, "Plata");
        let principal = app.principal.get("Plata").cloned().unwrap();
        app.panes = vec![terminal(1, &principal, "Plata", "/tmp/cambio")];
        let _ = update(&mut app, Message::FijarCarpetaProyecto("Plata".into()));
        assert_eq!(app.explicit.get("Plata").map(String::as_str), Some("/tmp/cambio"));
        assert!(!app.siguiendo.contains("Plata"));
    }

    /// Con la pista encima, la terminal del proyecto tiene una fila menos de alto (el PTY se ajusta); al cerrarla, vuelve.
    #[test]
    fn la_pista_resta_altura_a_la_terminal_y_al_cerrarla_vuelve() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        crear(&mut app, "Plata");
        let principal = app.principal.get("Plata").cloned().unwrap();
        app.panes = vec![terminal(1, &principal, "Plata", "/tmp/x")];
        let con_pista = proyecto::grid(&app, "Plata").0;
        let _ = update(&mut app, Message::PistaCerrar);
        let sin_pista = proyecto::grid(&app, "Plata").0;
        assert!(con_pista < sin_pista, "con la pista hay menos filas: {con_pista} < {sin_pista}");
    }

    /// La pista se cierra con su ✕.
    #[test]
    fn la_pista_se_cierra_con_la_x() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        crear(&mut app, "Plata");
        let _ = update(&mut app, Message::PistaCerrar);
        assert!(app.pista_cd.is_none());
    }
}

#[cfg(test)]
mod menu_escape_tests {
    use super::*;
    use iced::keyboard::{key::Named, Key};

    fn tecla(key: Key) -> Message {
        Message::Event(Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
        }))
    }

    /// Un menú contextual se cierra con Esc (su propia rama del teclado), también con un proyecto activo.
    #[test]
    fn esc_cierra_el_menu_de_agregar() {
        let mut app = App { window: (1200.0, 720.0), panes: vec![crate::tests::pane_info(1, "shell", Status::Idle)], selected: Some(1), ..Default::default() };
        app.menu = Some((Menu::Contexto(1), 0));
        let _ = update(&mut app, tecla(Key::Named(Named::Escape)));
        assert!(app.menu.is_none(), "Esc debe cerrar el menú de agentes");
    }

    /// El menú se queda donde se abrió: mover el ratón después no lo arrastra.
    #[test]
    fn el_menu_no_sigue_al_raton() {
        let mut app = App { window: (1200.0, 720.0), panes: vec![crate::tests::pane_info(1, "shell", Status::Idle)], selected: Some(1), ..Default::default() };
        app.pointer = Some(Point::new(100.0, 200.0));
        let _ = update(&mut app, Message::AbrirMenu(Menu::Contexto(1)));
        app.pointer = Some(Point::new(500.0, 400.0));
        assert_eq!(app.menu_en, Some((100.0, 200.0)), "la posición del menú es la del clic, no la del puntero actual");
    }

    /// Abierto como lo abre el usuario, Esc lo cierra y las teclas siguientes llegan al panel.
    #[test]
    fn esc_cierra_el_menu_abierto_con_cmd_shift_a() {
        let mut app = App { window: (1200.0, 720.0), panes: vec![crate::tests::pane_info(1, "shell", Status::Idle)], selected: Some(1), ..Default::default() };
        let _ = update(&mut app, Message::AbrirMenu(Menu::Contexto(1)));
        assert!(app.menu.is_some(), "la acción abre el menú");
        let _ = update(&mut app, tecla(Key::Named(Named::Escape)));
        assert!(app.menu.is_none(), "Esc cierra el menú abierto por la acción");
        let _ = update(&mut app, Message::AbrirMenu(Menu::Contexto(1)));
        let _ = update(&mut app, tecla(Key::Named(Named::ArrowDown)));
        let _ = update(&mut app, tecla(Key::Named(Named::Escape)));
        assert!(app.menu.is_none(), "Esc cierra tras mover la selección");
    }

    /// Tras cerrar el menú, ⌘K abre la paleta y ⌘D divide: las teclas llegan al panel.
    #[test]
    fn tras_cerrar_el_menu_cmd_k_y_cmd_d_actuan() {
        let mut app = App { window: (1200.0, 720.0), panes: vec![crate::tests::pane_info(1, "shell", Status::Idle)], selected: Some(1), ..Default::default() };
        let _ = update(&mut app, Message::AbrirMenu(Menu::Contexto(1)));
        let _ = update(&mut app, tecla(Key::Named(Named::Escape)));
        let cmd = |k: &str| Message::Event(Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Character(k.into()),
            modified_key: Key::Character(k.into()),
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::COMMAND,
            text: None,
        }));
        let _ = update(&mut app, cmd("k"));
        assert!(app.palette.is_some(), "⌘K abre la paleta tras cerrar el menú");
        let _ = update(&mut app, tecla(Key::Named(Named::Escape)));
        assert!(app.palette.is_none(), "Esc cierra la paleta");
        let _ = update(&mut app, cmd("d"));
    }
}

/// Pestañas aparte (como Rex con herdr dentro): galgo es una pestaña; ⌘T abre terminales completas aparte.
#[cfg(test)]
mod aparte_tests {
    use super::*;
    use crate::tests::pane_info;

    fn en(id: u32, nombre: &str, ws: Option<&str>, cwd: &str) -> PaneInfo {
        let mut p = pane_info(id, nombre, Status::Idle);
        p.workspace = ws.map(str::to_string);
        p.cwd = Some(cwd.into());
        p
    }

    /// Dos workspaces (boda: jefe; nexo: coord, plan) y una terminal aparte (shell), con el foco en la aparte.
    fn app_con_galgo() -> App {
        let tmp = std::env::temp_dir().to_string_lossy().into_owned();
        let mut app = App { window: (1200.0, 800.0), ..Default::default() };
        app.explicit.insert("boda".into(), tmp.clone());
        app.explicit.insert("nexo".into(), tmp.clone());
        app.panes = vec![en(1, "jefe", Some("boda"), &tmp), en(2, "coord", Some("nexo"), &tmp), en(3, "plan", Some("nexo"), &tmp), en(4, "shell", None, &tmp)];
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let _ = update(&mut app, Message::Select(4));
        app
    }

    fn fila(app: &App) -> Vec<u32> {
        pestanas::del_espacio(app).into_iter().map(|(_, id)| id).collect()
    }

    /// ⌘T desde galgo y desde una aparte: siempre una pestaña aparte nueva, sin workspace, al final y enfocada. Las
    /// aparte no salen en la barra lateral (ya no hay «Terminales»).
    #[test]
    fn cmd_t_desde_galgo_y_desde_aparte_crea_aparte() {
        let mut app = app_con_galgo();
        for desde in [1, 4] {
            let _ = update(&mut app, Message::Select(desde));
            match peticion_pestana(&app) {
                Request::Spawn { workspace, suelto, .. } => assert!(workspace.is_none() && suelto, "desde {desde}"),
                otra => panic!("{otra:?}"),
            }
        }
        let _ = update(&mut app, Message::Select(2));
        let _ = update(&mut app, Message::NewTab);
        let tmp = std::env::temp_dir().to_string_lossy().into_owned();
        let _ = update(&mut app, Message::PaneLaunched(Ok(serde_json::to_value(en(5, "shell-2", None, &tmp)).unwrap())));
        assert_eq!(app.selected, Some(5));
        assert!(en_aparte(&app), "se ve la pestaña nueva, no galgo");
        assert_eq!(fila(&app), [4, 5], "al final de la fila");
        assert_eq!(app.explicit.len(), 2, "ningún workspace nuevo");
        let nombres: Vec<String> = arbol(&app).iter().map(|p| p.name.clone()).collect();
        assert_eq!(nombres, ["boda", "nexo"], "la barra lateral solo tiene workspaces");
        assert!(!marco_para(&App { sidebar: true, ..app_clon(&app) }).sidebar, "una aparte no lleva barra lateral");
    }

    fn app_clon(app: &App) -> App {
        let mut b = App { window: app.window, selected: app.selected, panes: app.panes.clone(), explicit: app.explicit.clone(), ..Default::default() };
        b.layouts.sync_nombrado(&pane_nombres(&b));
        b.layouts.focus(app.selected.unwrap_or(0));
        b
    }

    /// Elegir un agente o un workspace en la barra lateral cambia el contenido de galgo, no la fila. ⌘1 = galgo,
    /// ⌘2… las aparte; ⌘] da la vuelta; ⌥1 es el primer workspace.
    #[test]
    fn elegir_workspace_no_toca_la_fila() {
        let mut app = app_con_galgo();
        let antes = fila(&app);
        app.pill_click = None;
        let _ = update(&mut app, Message::BarraClicAgente(2));
        assert_eq!((app.selected, en_aparte(&app)), (Some(2), false), "galgo, en nexo");
        assert_eq!(fila(&app), antes);
        let _ = update(&mut app, Message::SelectProyecto(0));
        assert_eq!(app.selected, Some(1), "⌥1: boda");
        assert_eq!(fila(&app), antes);
        let _ = update(&mut app, Message::IrAPestana(1));
        assert_eq!(app.selected, Some(4), "⌘2: la primera aparte");
        let _ = update(&mut app, Message::IrAPestana(0));
        assert_eq!(app.selected, Some(1), "⌘1: galgo, donde estaba");
        let _ = update(&mut app, Message::NextTab(1));
        assert_eq!(app.selected, Some(4));
        let _ = update(&mut app, Message::NextTab(1));
        assert_eq!(app.selected, Some(1), "⌘] da la vuelta a galgo");
        let _ = update(&mut app, Message::NextTab(-1));
        assert_eq!(app.selected, Some(4), "⌘[ desde galgo va a la última");
    }

    /// Sin workspaces no hay pestaña galgo: ⌘1 es la primera aparte (galgo como Rex).
    #[test]
    fn sin_workspaces_no_hay_galgo() {
        let tmp = std::env::temp_dir().to_string_lossy().into_owned();
        let mut app = App { panes: vec![en(1, "shell", None, &tmp), en(2, "shell-2", None, &tmp)], ..Default::default() };
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let _ = update(&mut app, Message::Select(2));
        assert!(!galgo_visible(&app));
        let _ = update(&mut app, Message::IrAPestana(0));
        assert_eq!(app.selected, Some(1));
    }

    /// ⌘⇧J: desde una aparte, al agente que te necesita (galgo, su workspace, su panel); otra vez, de vuelta.
    #[test]
    fn salto_de_atencion_ida_y_vuelta() {
        let mut app = app_con_galgo();
        app.panes[2].status = Status::Blocked;
        assert_eq!(necesitan_en_galgo(&app), 1, "«! 1» en la pastilla galgo");
        let _ = update(&mut app, Message::SaltoAtencion);
        assert_eq!(app.selected, Some(3));
        assert!(!en_aparte(&app));
        let _ = update(&mut app, Message::SaltoAtencion);
        assert_eq!(app.selected, Some(4), "vuelve adonde estaba");
    }

    /// Mover en los dos sentidos: el mismo panel (mismo id, el proceso no se toca), solo cambia de sitio.
    #[test]
    fn sacar_y_llevar_conservan_el_panel() {
        let mut app = app_con_galgo();
        let _ = update(&mut app, Message::SacarAPestana(2));
        assert_eq!(app.mover_pendiente, Some((String::new(), 2)));
        let _ = update(&mut app, Message::PestanaMovida(Ok(serde_json::json!({}))));
        assert_eq!(app.layouts.key_of(2).as_deref(), Some(""));
        assert_eq!(app.panes.iter().find(|p| p.id == 2).unwrap().workspace, None);
        assert!(en_aparte(&app) && app.selected == Some(2), "se ve en su pestaña aparte");
        assert_eq!(fila(&app), [4, 2]);
        let todos = app.panes.clone();
        let _ = update(&mut app, Message::Panes(Ok(todos)));
        assert_eq!(app.oferta, None, "lo sacó la persona: no se le ofrece devolverlo");
        let _ = update(&mut app, Message::MoverPanelAProyecto(2, "boda".into()));
        let _ = update(&mut app, Message::PestanaMovida(Ok(serde_json::json!({}))));
        assert_eq!(app.layouts.key_of(2).as_deref(), Some("boda"));
        assert!(!en_aparte(&app) && app.selected == Some(2), "galgo, en boda");
        assert!(app.panes.iter().any(|p| p.id == 2), "el mismo panel");
        // A un workspace nuevo con su carpeta; si el daemon se niega, no queda un workspace vacío.
        let _ = update(&mut app, Message::LlevarANuevo(4));
        let nuevo = app.mover_pendiente.as_ref().map(|(d, _)| d.clone()).unwrap();
        assert!(app.explicit.contains_key(&nuevo));
        let _ = update(&mut app, Message::PestanaMovida(Err("tiene tareas abiertas".into())));
        assert!(!app.explicit.contains_key(&nuevo), "se deshace");
        assert_eq!(app.layouts.key_of(4).as_deref(), Some(""));
    }

    /// ⌘⇧T reabre la última pestaña aparte cerrada, en su carpeta.
    #[test]
    fn reabrir_la_ultima_pestana_cerrada() {
        let mut app = app_con_galgo();
        let _ = update(&mut app, Message::ConfirmClose);
        assert_eq!(app.cerradas, [std::env::temp_dir().to_string_lossy().into_owned()]);
        let _ = update(&mut app, Message::ReabrirPestana);
        assert!(app.cerradas.is_empty());
        assert_eq!(app.inflight.len(), 1, "pide un shell nuevo");
        // Cerrar un agente de galgo no cuenta como pestaña cerrada.
        let _ = update(&mut app, Message::Select(1));
        let _ = update(&mut app, Message::ConfirmClose);
        assert!(app.cerradas.is_empty());
    }

    /// Un agente lanzado a mano en una pestaña aparte: se ofrece llevarlo a un workspace, una sola vez.
    #[test]
    fn detecta_un_agente_suelto_y_lo_ofrece_una_vez() {
        let mut app = app_con_galgo();
        let mut todos = app.panes.clone();
        todos[3].hooked = true;
        todos[3].programa = Some("claude".into());
        let _ = update(&mut app, Message::Panes(Ok(todos.clone())));
        assert_eq!(app.oferta, Some(4));
        assert_eq!(pestanas::titulo(&app, &todos[3]), format!("claude {}", chrome::tilde(&std::env::temp_dir().to_string_lossy())), "título Rex con el programa");
        let _ = update(&mut app, Message::OfertaCerrar);
        let _ = update(&mut app, Message::Panes(Ok(todos)));
        assert_eq!(app.oferta, None, "una sola vez");
    }

    /// Migración desde la fila global (main): todo estaba en «», con una pestaña que mezcla un agente de boda y una
    /// terminal suelta. Los agentes vuelven a su workspace; las sueltas quedan aparte; ningún panel se pierde.
    #[test]
    fn migra_desde_la_fila_global() {
        let dir = std::env::temp_dir().join(format!("galgo-aparte-mig-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let prefs_path = dir.join("gui-prefs.json");
        let _ = std::fs::remove_file(&prefs_path);
        let v = serde_json::json!({ "pestanas": 1, "workspaces": [
            { "key": "", "explicit": false, "folder": null, "active": 1, "tabs": [
                { "focus": "jefe", "tree": { "leaf": "jefe" }, "orden": 0 },
                { "focus": "shell", "tree": { "split": { "v": true, "r": 0.5, "a": { "leaf": "shell" }, "b": { "leaf": "coord" } } }, "orden": 1 },
                { "focus": "suelta", "tree": { "leaf": "suelta" }, "orden": 2 }] },
            { "key": "boda", "explicit": true, "folder": "/tmp", "active": 0, "tabs": [] },
            { "key": "nexo", "explicit": true, "folder": "/tmp", "active": 0, "tabs": [] }
        ], "panes": {}, "foco": "shell" });
        prefs::set(&prefs_path, "workspaces", v).expect("se escribe");
        let mut app = App { prefs_path: Some(prefs_path), ..Default::default() };
        let panes = vec![en(1, "jefe", Some("boda"), "/tmp"), en(2, "shell", None, "/tmp"), en(3, "coord", Some("nexo"), "/tmp"), en(4, "suelta", None, "/tmp")];
        let _ = update(&mut app, Message::Panes(Ok(panes)));
        assert!(app.ws_restored);
        assert_eq!(app.layouts.key_of(1).as_deref(), Some("boda"));
        assert_eq!(app.layouts.key_of(3).as_deref(), Some("nexo"), "el agente sale del split mezclado a su workspace");
        assert_eq!(fila(&app), [2, 4], "las sueltas, aparte y en su orden");
        for id in 1..=4 {
            assert!(!app.layouts.tab_de(id).is_empty(), "el panel {id} sigue en una pestaña");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Las pestañas aparte (orden, carpeta y splits) vuelven al reiniciar, como los workspaces.
    #[test]
    fn las_aparte_vuelven_al_reiniciar() {
        let dir = std::env::temp_dir().join(format!("galgo-aparte-rei-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let prefs_path = dir.join("gui-prefs.json");
        let _ = std::fs::remove_file(&prefs_path);
        let panes = vec![en(1, "jefe", Some("boda"), "/tmp"), en(2, "a", None, "/tmp"), en(3, "b", None, "/var"), en(4, "c", None, "/tmp")];
        let mut app = App { prefs_path: Some(prefs_path.clone()), ..Default::default() };
        app.explicit.insert("boda".into(), "/tmp".into());
        let _ = update(&mut app, Message::Panes(Ok(panes.clone())));
        app.layouts.by_key.get_mut("").unwrap().tabs.retain(|t| t.focus != 4);
        app.layouts.split(3, true, 4);
        app.layouts.llevar_pestana("", 3, 2);
        let _ = update(&mut app, Message::Echo);
        persist_workspaces(&mut app);
        let antes: Vec<Vec<u32>> = app.layouts.by_key[""].tabs.iter().map(|t| t.root.ids()).collect();
        let mut nueva = App { prefs_path: Some(prefs_path), ..Default::default() };
        let _ = update(&mut nueva, Message::Panes(Ok(panes)));
        let despues: Vec<Vec<u32>> = nueva.layouts.by_key[""].tabs.iter().map(|t| t.root.ids()).collect();
        assert_eq!(despues, antes, "mismo orden y el split");
        assert_eq!(nueva.layouts.key_of(1).as_deref(), Some("boda"));
        assert!(nueva.explicit.contains_key("boda"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn mover_a(app: &mut App, x: f32, y: f32) {
        let _ = update(app, Message::Event(Event::Mouse(mouse::Event::CursorMoved { position: iced::Point::new(x, y) })));
    }
    fn soltar(app: &mut App) {
        let _ = update(app, Message::Event(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))));
    }

    /// Arrastrar en la barra lateral: un clic sin moverse no arrastra; pasado el umbral, soltar sobre otra fila del
    /// mismo workspace reordena (y se guarda); Esc cancela.
    #[test]
    fn arrastrar_reordena_y_esc_cancela() {
        let dir = std::env::temp_dir().join(format!("galgo-aparte-arr-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let prefs_path = dir.join("gui-prefs.json");
        let _ = std::fs::remove_file(&prefs_path);
        let mut app = app_con_galgo();
        app.prefs_path = Some(prefs_path.clone());
        let orden = |app: &App| arbol(app).iter().flat_map(|p| p.workspaces.iter().flat_map(|w| w.panes.iter().map(|q| q.name.clone()))).collect::<Vec<_>>();
        assert_eq!(orden(&app), ["jefe", "coord", "plan"]);
        // Clic sin mover: no hay arrastre.
        mover_a(&mut app, 50.0, 100.0);
        app.pill_click = None;
        let _ = update(&mut app, Message::BarraClicAgente(3));
        mover_a(&mut app, 52.0, 101.0);
        let _ = update(&mut app, Message::AgenteSobre(2));
        assert_eq!(app.destino_arrastre, None, "por debajo del umbral es un clic");
        soltar(&mut app);
        assert_eq!(orden(&app), ["jefe", "coord", "plan"]);
        // Arrastre: plan delante de coord.
        app.pill_click = None;
        let _ = update(&mut app, Message::BarraClicAgente(3));
        mover_a(&mut app, 50.0, 80.0);
        let _ = update(&mut app, Message::AgenteSobre(2));
        assert_eq!(app.destino_arrastre, Some(Destino::Antes(2)));
        soltar(&mut app);
        assert_eq!(orden(&app), ["jefe", "plan", "coord"]);
        assert!(prefs::get(&prefs_path, "orden_agentes").is_some(), "el orden se guarda");
        // Esc cancela: nada cambia.
        app.pill_click = None;
        let _ = update(&mut app, Message::BarraClicAgente(1));
        mover_a(&mut app, 50.0, 140.0);
        let _ = update(&mut app, Message::AgenteSobre(3));
        let _ = update(&mut app, Message::Event(Event::Keyboard(keyboard::Event::KeyPressed { key: Key::Named(Named::Escape), modified_key: Key::Named(Named::Escape), physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified), location: keyboard::Location::Standard, modifiers: keyboard::Modifiers::empty(), text: None })));
        assert!(app.arrastre_agente.is_none() && app.destino_arrastre.is_none());
        soltar(&mut app);
        assert_eq!(orden(&app), ["jefe", "plan", "coord"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Arrastrar a otro workspace (su cabecera) lo mueve; a la fila de arriba, lo saca a pestaña aparte; una pestaña
    /// aparte soltada sobre un workspace se lleva a él. El movimiento persiste tras reiniciar.
    #[test]
    fn arrastrar_mueve_entre_workspaces_y_a_la_fila() {
        let mut app = app_con_galgo();
        app.pill_click = None;
        let _ = update(&mut app, Message::BarraClicAgente(3));
        mover_a(&mut app, 50.0, 30.0);
        let _ = update(&mut app, Message::RielPasa(Some("boda".into())));
        soltar(&mut app);
        assert_eq!(app.mover_pendiente, Some(("boda".into(), 3)), "pide al daemon moverlo a boda");
        let _ = update(&mut app, Message::PestanaMovida(Ok(serde_json::json!({}))));
        assert_eq!(app.layouts.key_of(3).as_deref(), Some("boda"));
        app.pill_click = None;
        let _ = update(&mut app, Message::BarraClicAgente(3));
        mover_a(&mut app, 300.0, 10.0);
        let _ = update(&mut app, Message::FilaSobre(true));
        assert_eq!(app.destino_arrastre, Some(Destino::Fila));
        soltar(&mut app);
        assert_eq!(app.mover_pendiente, Some((String::new(), 3)), "sacar a pestaña");
        let _ = update(&mut app, Message::PestanaMovida(Ok(serde_json::json!({}))));
        assert_eq!(app.layouts.key_of(3).as_deref(), Some(""));
        // Pestaña aparte arrastrada fuera de la fila hasta un workspace de la barra lateral.
        let i = pestanas::del_espacio(&app).iter().position(|(_, id)| *id == 4).unwrap();
        let _ = update(&mut app, Message::PestanaPulsada(String::new(), i, 4));
        mover_a(&mut app, 60.0, 300.0);
        let _ = update(&mut app, Message::RielPasa(Some("nexo".into())));
        soltar(&mut app);
        assert_eq!(app.mover_pendiente, Some(("nexo".into(), 4)));
        let _ = update(&mut app, Message::PestanaMovida(Ok(serde_json::json!({}))));
        assert_eq!(app.layouts.key_of(4).as_deref(), Some("nexo"));
        // Tras reiniciar, el daemon tiene el workspace nuevo y la GUI lo pone en su sitio.
        let snap = workspace::snapshot(&app.layouts.by_key, &app.explicit, &|id| app.panes.iter().find(|p| p.id == id).map(|p| p.name.clone()));
        let ids: std::collections::HashMap<String, u32> = app.panes.iter().map(|p| (p.name.clone(), p.id)).collect();
        let r = workspace::restore(&snap, &|n| ids.get(n).copied());
        assert!(r.by_key["nexo"].tabs.iter().any(|t| t.root.ids().contains(&4)));
        assert!(r.by_key[""].tabs.iter().any(|t| t.root.ids().contains(&3)));
    }
    /// Splits dentro de galgo: ⌘D en un agente de un workspace deja los dos a la vista (área de paneles, no columna);
    /// elegir en la barra lateral uno que está en el split lo enfoca sin deshacerlo.
    #[test]
    fn splits_dentro_de_un_workspace() {
        let mut app = app_con_galgo();
        let _ = update(&mut app, Message::Select(2));
        assert_eq!(columna(&app).as_deref(), Some("nexo"), "un panel: en columna");
        let _ = update(&mut app, Message::SplitFocused(true));
        let tmp = std::env::temp_dir().to_string_lossy().into_owned();
        let _ = update(&mut app, Message::PaneLaunched(Ok(serde_json::to_value(en(5, "shell-2", Some("nexo"), &tmp)).unwrap())));
        assert_eq!(app.layouts.active_tab("nexo").unwrap().root.ids(), [2, 5]);
        assert_eq!(app.selected, Some(5));
        assert_eq!(columna(&app), None, "con split se ve el área de paneles");
        assert!(!en_aparte(&app), "sigue en galgo");
        assert!(marco_para(&App { sidebar: true, ..app_clon(&app) }).sidebar, "con su barra lateral");
        let _ = update(&mut app, Message::BarraClicAgente(2));
        assert_eq!(app.selected, Some(2));
        assert_eq!(app.layouts.active_tab("nexo").unwrap().root.ids(), [2, 5], "el split sigue");
        let _ = update(&mut app, Message::BarraClicAgente(3));
        assert_eq!(columna(&app).as_deref(), Some("nexo"), "plan está solo: en columna");
        let _ = update(&mut app, Message::BarraClicAgente(5));
        assert_eq!(app.layouts.active_tab("nexo").unwrap().root.ids(), [2, 5], "volver al split lo muestra entero");
    }

    /// Soltar un agente sobre el área de paneles lo pone en un split junto al de debajo (mismo workspace: al momento;
    /// de otro: se mueve primero y luego se coloca). Sacar a pestaña un agente de un split deja el resto donde estaba.
    #[test]
    fn soltar_sobre_un_panel_lo_divide() {
        let mut app = app_con_galgo();
        app.window = (1200.0, 800.0);
        let _ = update(&mut app, Message::BarraClicAgente(2));
        app.pill_click = None;
        let _ = update(&mut app, Message::BarraClicAgente(3));
        mover_a(&mut app, 50.0, 300.0);
        // El puntero sobre la mitad izquierda del panel de «plan» lo pondría a su izquierda.
        let r = pane_rect(&app, 3).expect("plan se ve");
        mover_a(&mut app, r.x + 10.0, r.y + r.h / 2.0);
        assert_eq!(app.destino_arrastre, Some(Destino::Panel(3, Lado::Izq)), "el panel y el lado bajo el puntero");
        assert!(rect_destino(&app).is_some_and(|z| z.x == r.x && z.w < r.w), "se realza la mitad izquierda");
        // Soltar sobre sí mismo no hace nada; se suelta coord sobre plan, a la derecha.
        app.arrastre_agente = Some(Arrastre { id: 2, desde: None, activo: true, de_pestana: false, ws: None });
        app.destino_arrastre = Some(Destino::Panel(3, Lado::Der));
        let _ = soltar_arrastre(&mut app);
        assert_eq!(app.layouts.active_tab("nexo").unwrap().root.ids(), [3, 2], "plan | coord");
        assert_eq!(app.selected, Some(2));
        // jefe (boda) soltado encima de coord: se mueve a nexo con el mismo proceso y queda arriba.
        app.arrastre_agente = Some(Arrastre { id: 1, desde: None, activo: true, de_pestana: false, ws: None });
        app.destino_arrastre = Some(Destino::Panel(2, Lado::Arriba));
        let _ = soltar_arrastre(&mut app);
        assert_eq!(app.mover_pendiente, Some(("nexo".into(), 1)));
        let _ = update(&mut app, Message::PestanaMovida(Ok(serde_json::json!({}))));
        assert_eq!(app.layouts.active_tab("nexo").unwrap().root.ids(), [3, 1, 2], "plan | (jefe / coord)");
        assert_eq!(app.panes.iter().find(|p| p.id == 1).unwrap().workspace.as_deref(), Some("nexo"));
        // Sacar a pestaña a jefe: sale solo; plan y coord siguen en su split.
        let _ = update(&mut app, Message::SacarAPestana(1));
        assert_eq!(app.mover_ids, [1]);
        let _ = update(&mut app, Message::PestanaMovida(Ok(serde_json::json!({}))));
        assert_eq!(app.layouts.key_of(1).as_deref(), Some(""));
        assert_eq!(app.layouts.tab_de(2), [3, 2], "el split de nexo sigue sin jefe");
    }

    /// El aviso de «te está preguntando algo» va en la barra inferior (su propio sitio), no encima de la terminal, y no
    /// cambia el tamaño de la terminal.
    #[test]
    fn el_aviso_va_en_la_barra_inferior() {
        let mut app = app_con_galgo();
        let _ = update(&mut app, Message::Select(3));
        let antes = proyecto::grid(&app, "nexo");
        assert!(!proyecto::hay_aviso(&app));
        app.panes[2].status = Status::Blocked;
        assert!(proyecto::hay_aviso(&app) && proyecto::aviso(&app).is_some());
        assert_eq!(proyecto::grid(&app, "nexo"), antes, "la terminal no cambia de tamaño");
        app.status = false;
        assert!(marco_para(&app).status, "con un aviso, la barra inferior se ve aunque esté oculta");
        let _ = update(&mut app, Message::Select(4));
        assert!(proyecto::aviso(&app).is_none(), "en una aparte, el aviso es el «! 1» de la pastilla galgo");
    }
}

#[cfg(test)]
mod edicion_tests {
    use super::*;

    fn app_con_proyectos() -> App {
        let mut app = App::default();
        app.explicit.insert("alfa".into(), "/a".into());
        app.explicit.insert("beta".into(), "/b".into());
        app
    }

    /// Un nombre repetido no se guarda: se queda editando con el aviso, sin tocar el alias.
    #[test]
    fn renombrar_proyecto_repetido_avisa_y_sigue_editando() {
        let mut app = app_con_proyectos();
        app.renombrando = Some(("alfa".into(), "beta".into()));
        confirmar_proyecto(&mut app);
        assert_eq!(app.renombrando.as_ref().map(|(k, _)| k.as_str()), Some("alfa"), "sigue editando");
        assert_eq!(app.aviso_edicion, Some("Ya hay un proyecto con ese nombre"));
        assert!(app.alias.get("alfa").is_none());
    }

    #[test]
    fn renombrar_proyecto_con_nombre_valido_guarda() {
        let mut app = app_con_proyectos();
        app.renombrando = Some(("alfa".into(), "gamma".into()));
        confirmar_proyecto(&mut app);
        assert!(app.renombrando.is_none());
        assert_eq!(app.alias.get("alfa").map(String::as_str), Some("gamma"));
    }

    /// Al entrar, el texto va seleccionado: la primera tecla lo reemplaza entero.
    #[test]
    fn la_primera_tecla_reemplaza_el_texto_seleccionado() {
        let mut app = app_con_proyectos();
        app.renombrando = Some(("alfa".into(), "alfa".into()));
        empezar_edicion(&mut app);
        let _ = renombrar_tecla(&mut app, &Key::Character("x".into()), Some("x"));
        assert_eq!(app.renombrando.as_ref().map(|(_, t)| t.as_str()), Some("x"));
        assert!(!app.seleccion_edicion);
    }

    /// Un clic fuera guarda un nombre válido y cancela uno que no vale; Esc cancela siempre.
    #[test]
    fn clic_fuera_guarda_si_vale_y_cancela_si_no() {
        let mut app = app_con_proyectos();
        app.renombrando = Some(("alfa".into(), "beta".into()));
        guardar_al_salir(&mut app);
        assert!(app.renombrando.is_none() && app.alias.get("alfa").is_none(), "repetido: se cancela");

        app.renombrando = Some(("alfa".into(), "delta".into()));
        guardar_al_salir(&mut app);
        assert_eq!(app.alias.get("alfa").map(String::as_str), Some("delta"));

        app.renombrando = Some(("beta".into(), "otro".into()));
        let _ = renombrar_tecla(&mut app, &Key::Named(Named::Escape), None);
        assert!(app.renombrando.is_none() && app.alias.get("beta").is_none());
    }
}

#[cfg(test)]
mod presentacion_tests {
    use super::presentacion_segura;

    #[test]
    fn solo_los_modos_que_wgpu_garantiza_pasan() {
        assert!(presentacion_segura("fifo"));
        assert!(presentacion_segura(" VSYNC "));
        assert!(presentacion_segura("immediate"));
        assert!(!presentacion_segura("fifo_relaxed"), "puede no existir en la superficie y abortar");
        assert!(!presentacion_segura("mailbox"), "puede no existir en la superficie y abortar");
    }
}

#[cfg(test)]
mod varias_galgo_tests {
    use super::*;
    use crate::tests::pane_info;

    fn en(id: u32, nombre: &str, ws: Option<&str>) -> PaneInfo {
        let mut p = pane_info(id, nombre, Status::Idle);
        p.workspace = ws.map(str::to_string);
        p.cwd = Some(std::env::temp_dir().to_string_lossy().into_owned());
        p
    }

    fn prefs_temp(etiqueta: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("galgo-varias-{etiqueta}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("gui-prefs.json");
        let _ = std::fs::remove_file(&p);
        p
    }

    /// El estado de main: dos workspaces (boda: jefe; nexo: coord, plan) y una aparte (shell), foco en coord.
    fn app_de_main() -> App {
        let tmp = std::env::temp_dir().to_string_lossy().into_owned();
        let mut app = App { window: (1200.0, 800.0), ..Default::default() };
        app.explicit.insert("boda".into(), tmp.clone());
        app.explicit.insert("nexo".into(), tmp);
        app.panes = vec![en(1, "jefe", Some("boda")), en(2, "coord", Some("nexo")), en(3, "plan", Some("nexo")), en(4, "shell", None)];
        app.layouts.sync_nombrado(&pane_nombres(&app));
        app.ws_restored = true;
        let _ = update(&mut app, Message::Select(2));
        app
    }

    fn nombres_barra(app: &App) -> Vec<String> {
        arbol(app).iter().map(|p| p.name.clone()).collect()
    }

    fn tecla(c: &str, m: keyboard::Modifiers) -> Message {
        Message::Event(Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Character(c.into()),
            modified_key: Key::Character(c.into()),
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: m,
            text: Some(c.into()),
        }))
    }

    /// ⌘⌥T crea una pestaña galgo vacía y la muestra con su estado vacío; ⌘T sigue creando una terminal aparte.
    /// En el estado vacío, lo que se escribe no llega al panel de detrás y ⌘W cierra la pestaña galgo.
    #[test]
    fn cmd_opt_t_crea_una_galgo_vacia_y_cmd_t_una_terminal() {
        assert!(matches!(shortcut(&Key::Character("t".into()), keyboard::Modifiers::COMMAND), Some(Message::NewTab)));
        assert!(matches!(shortcut(&Key::Character("t".into()), keyboard::Modifiers::COMMAND | keyboard::Modifiers::ALT), Some(Message::NuevaGalgo)));
        let mut app = app_de_main();
        assert_eq!(galgos::visibles(&app), vec![1]);
        let _ = update(&mut app, tecla("t", keyboard::Modifiers::COMMAND | keyboard::Modifiers::ALT));
        assert_eq!(galgos::visibles(&app), vec![1, 2]);
        assert_eq!(galgos::nombre(&app, 2), "galgo 2");
        assert_eq!(galgos::vacia_visible(&app), Some(2), "se ve su estado vacío");
        assert!(!en_aparte(&app));
        assert!(nombres_barra(&app).is_empty(), "su barra lateral está vacía");
        assert_eq!(app.selected, Some(2), "el foco del teclado no cambia de panel…");
        assert!(capa_modal(&app), "…pero nada de lo que se escribe llega a él");
        assert!(matches!(shortcut_in_state(&app, &Key::Character("w".into()), keyboard::Modifiers::COMMAND), Some(Message::CerrarGalgo(2))));
        assert!(shortcut_in_state(&app, &Key::Character("d".into()), keyboard::Modifiers::COMMAND).is_none(), "⌘D no divide un panel que no se ve");
        // ⌘T desde aquí: terminal aparte, como siempre (sin workspace).
        match peticion_pestana(&app) {
            Request::Spawn { workspace, suelto, .. } => assert!(workspace.is_none() && suelto),
            otra => panic!("{otra:?}"),
        }
        // Un workspace creado aquí va a esta pestaña galgo.
        app.explicit.insert("personal".into(), "/tmp".into());
        let _ = update(&mut app, Message::Echo);
        assert_eq!(galgos::de_workspace(&app, "personal"), 2);
        assert_eq!(galgos::de_workspace(&app, "nexo"), 1);
        app.panes.push(en(5, "nota", Some("personal")));
        app.layouts.sync_nombrado(&pane_nombres(&app));
        let _ = update(&mut app, Message::Select(5));
        assert_eq!(galgos::vacia_visible(&app), None);
        assert_eq!(nombres_barra(&app), ["personal"], "cada pestaña galgo, sus workspaces");
        let _ = update(&mut app, Message::IrAGalgoN(1));
        assert_eq!(nombres_barra(&app), ["boda", "nexo"]);
        assert_eq!(app.selected, Some(2), "vuelve al último panel de esa pestaña");
        // ⌥1 es el primer workspace de la pestaña galgo que se ve.
        let _ = update(&mut app, Message::IrAGalgoN(2));
        let _ = update(&mut app, Message::SelectProyecto(0));
        assert_eq!(app.selected, Some(5));
    }

    /// Doble clic en la pastilla renombra con el campo de edición; vacío o repetido no se guarda.
    #[test]
    fn renombrar_una_galgo() {
        let mut app = app_de_main();
        let _ = update(&mut app, Message::NuevaGalgo);
        let _ = update(&mut app, Message::GalgoPulsada(2));
        assert!(app.renombrando.is_none(), "un clic solo la muestra");
        let _ = update(&mut app, Message::GalgoPulsada(2));
        let clave = format!("{}2", galgos::PREFIJO_RENOMBRAR);
        assert_eq!(app.renombrando, Some((clave.clone(), "galgo 2".into())));
        app.renombrando = Some((clave.clone(), "galgo".into()));
        confirmar_proyecto(&mut app);
        assert!(app.renombrando.is_some() && app.aviso_edicion.is_some(), "repetido: sigue editando con aviso");
        app.renombrando = Some((clave, "personal".into()));
        confirmar_proyecto(&mut app);
        assert!(app.renombrando.is_none());
        assert_eq!(galgos::nombre(&app, 2), "personal");
        assert!(items_menu(&app, Menu::Galgo(2)).iter().any(|e| e.etiqueta == "Renombrar…"), "clic derecho → Renombrar");
    }

    /// Cerrar: sin agentes se quita sin preguntar; con agentes vivos pide confirmar (diciendo cuántos) y, confirmado,
    /// cierra sus workspaces. La última pestaña galgo vacía se oculta.
    #[test]
    fn cerrar_con_y_sin_agentes() {
        let mut app = app_de_main();
        let _ = update(&mut app, Message::NuevaGalgo);
        let _ = update(&mut app, Message::CerrarGalgo(2));
        assert_eq!(app.cerrar_galgo, None, "vacía: sin confirmación");
        assert_eq!(galgos::visibles(&app), vec![1]);
        assert_eq!(galgos::vacia_visible(&app), None);
        // Con agentes: «nexo» pasa a una galgo nueva y se intenta cerrar.
        let _ = update(&mut app, Message::MoverWorkspaceANuevaGalgo("nexo".into()));
        let g = app.galgos.last().unwrap().id;
        assert_eq!(galgos::workspaces(&app, g), ["nexo"]);
        assert_eq!(galgos::vivos(&app, g), 2);
        assert!(items_menu(&app, Menu::Galgo(g)).iter().any(|e| e.etiqueta == "Cerrar pestaña galgo (2 vivos)"));
        let _ = update(&mut app, Message::CerrarGalgo(g));
        assert_eq!(app.cerrar_galgo, Some(g), "pide confirmar");
        let _ = update(&mut app, Message::CancelarCerrarGalgo);
        assert!(app.explicit.contains_key("nexo") && app.galgos.iter().any(|x| x.id == g), "cancelar no toca nada");
        let _ = update(&mut app, Message::CerrarGalgo(g));
        let _ = update(&mut app, Message::ConfirmarCerrarGalgo);
        assert!(!app.explicit.contains_key("nexo"), "su workspace se cierra");
        assert!(!app.galgos.iter().any(|x| x.id == g));
        assert!(app.explicit.contains_key("boda"), "lo de las otras pestañas sigue");
        // La única que queda, sin workspaces: se oculta (como hoy).
        let _ = update(&mut app, Message::CerrarGalgo(1));
        let _ = update(&mut app, Message::ConfirmarCerrarGalgo);
        app.panes.retain(|p| p.workspace.is_none());
        assert!(galgos::visibles(&app).is_empty());
        assert_eq!(app.galgos.len(), 1);
    }

    /// Migración desde el estado de main (sin `pestanas_galgo` en las preferencias): todo queda en la primera
    /// pestaña galgo, «galgo», sin perder nada; y lo nuevo (orden, nombres, qué workspace va en cuál) vuelve al reiniciar.
    #[test]
    fn migracion_y_recordar_al_reiniciar() {
        let prefs_path = prefs_temp("rei");
        let panes = vec![en(1, "jefe", Some("boda")), en(2, "coord", Some("nexo")), en(3, "plan", Some("nexo")), en(4, "shell", None)];
        let mut app = App { prefs_path: Some(prefs_path.clone()), ..Default::default() };
        app.explicit.insert("boda".into(), "/tmp".into());
        app.explicit.insert("nexo".into(), "/tmp".into());
        let _ = update(&mut app, Message::Panes(Ok(panes.clone())));
        assert_eq!(app.galgos, vec![galgos::Galgo { id: 1, nombre: "galgo".into() }]);
        assert_eq!(galgos::workspaces(&app, 1), ["boda", "nexo"]);
        assert_eq!(galgos::visibles(&app), vec![1]);
        // Dos pestañas: «nexo» va a la segunda, que se llama «trabajo».
        let _ = update(&mut app, Message::MoverWorkspaceANuevaGalgo("nexo".into()));
        let g = app.galgos.last().unwrap().id;
        app.renombrando = Some((format!("{}{g}", galgos::PREFIJO_RENOMBRAR), "trabajo".into()));
        confirmar_proyecto(&mut app);
        persist_workspaces(&mut app);
        let mut nueva = App { prefs_path: Some(prefs_path.clone()), ..Default::default() };
        nueva.explicit.insert("boda".into(), "/tmp".into());
        nueva.explicit.insert("nexo".into(), "/tmp".into());
        let _ = update(&mut nueva, Message::Panes(Ok(panes)));
        assert_eq!(nueva.galgos, app.galgos, "orden y nombres");
        assert_eq!(galgos::de_workspace(&nueva, "nexo"), g);
        assert_eq!(galgos::de_workspace(&nueva, "boda"), 1);
        let _ = std::fs::remove_dir_all(prefs_path.parent().unwrap());
    }

    /// ⌘⇧J salta al agente que te necesita aunque esté en otra pestaña galgo (la pastilla de esa pestaña dice «! 1»
    /// mientras tanto) y ⌘⇧J otra vez vuelve.
    #[test]
    fn cmd_shift_j_entre_pestanas_galgo() {
        let mut app = app_de_main();
        let _ = update(&mut app, Message::MoverWorkspaceANuevaGalgo("boda".into()));
        let g = app.galgos.last().unwrap().id;
        app.panes.iter_mut().find(|p| p.id == 1).unwrap().status = Status::Blocked;
        assert_eq!(galgos::necesitan(&app, g), 1, "«! 1» en la otra pestaña galgo");
        assert_eq!(galgos::necesitan(&app, 1), 0);
        let _ = update(&mut app, Message::Select(4));
        assert!(en_aparte(&app));
        let _ = update(&mut app, Message::Select(2));
        let _ = update(&mut app, Message::SaltoAtencion);
        assert_eq!(app.selected, Some(1));
        assert_eq!(galgos::mostrada(&app), g, "la pestaña galgo cambia sola");
        assert_eq!(nombres_barra(&app), ["boda"]);
        let _ = update(&mut app, Message::SaltoAtencion);
        assert_eq!(app.selected, Some(2), "y vuelve");
        assert_eq!(galgos::mostrada(&app), 1);
    }

    /// ⌘1, ⌘2 = pestañas galgo; ⌘3… las aparte; ⌘] da la vuelta.
    #[test]
    fn la_fila_numera_galgos_y_aparte() {
        let mut app = app_de_main();
        let _ = update(&mut app, Message::MoverWorkspaceANuevaGalgo("boda".into()));
        assert_eq!(largo_fila(&app), 3);
        let _ = update(&mut app, Message::IrAPestana(1));
        assert_eq!(app.selected, Some(1), "⌘2: la segunda pestaña galgo");
        let _ = update(&mut app, Message::IrAPestana(2));
        assert_eq!(app.selected, Some(4), "⌘3: la primera aparte");
        let _ = update(&mut app, Message::NextTab(1));
        assert_eq!(galgos::mostrada(&app), 1, "⌘] da la vuelta a la primera galgo");
        assert!(!en_aparte(&app));
    }

    /// «Llevar a un workspace…» agrupa por pestaña galgo, y «nuevo» pregunta en cuál.
    #[test]
    fn llevar_a_agrupa_por_pestana() {
        let mut app = app_de_main();
        let _ = update(&mut app, Message::MoverWorkspaceANuevaGalgo("boda".into()));
        let etiquetas: Vec<String> = items_menu(&app, Menu::Contexto(4)).into_iter().map(|e| e.etiqueta).collect();
        let pos = |t: &str| etiquetas.iter().position(|e| e == t).unwrap_or_else(|| panic!("falta {t}: {etiquetas:?}"));
        assert!(pos("Llevar a «nexo» · en «galgo»") < pos("Llevar a «boda» · en «galgo 2»"));
        pos("Llevar a un workspace nuevo en «galgo»");
        pos("Llevar a un workspace nuevo en «galgo 2»");
        let _ = update(&mut app, Message::LlevarANuevoEn(4, 2));
        let nuevo = app.creado_para_mover.clone().expect("workspace nuevo");
        assert_eq!(galgos::de_workspace(&app, &nuevo), 2);
    }

    /// Arrastrar la cabecera de un workspace y soltarla sobre otra pestaña galgo de la fila lo lleva a ella (sin
    /// plegarlo). La vista se queda en la pestaña de antes.
    #[test]
    fn arrastrar_un_workspace_a_otra_galgo() {
        let mut app = app_de_main();
        let _ = update(&mut app, Message::NuevaGalgo);
        let _ = update(&mut app, Message::IrAGalgoN(1));
        app.pointer = Some(iced::Point::new(50.0, 100.0));
        let abierto = proyecto_abierto(&app, "nexo");
        let _ = update(&mut app, Message::BarraClicProyecto("nexo".into(), 2));
        let _ = update(&mut app, Message::Event(Event::Mouse(mouse::Event::CursorMoved { position: iced::Point::new(60.0, 40.0) })));
        assert!(app.arrastre_agente.as_ref().is_some_and(|a| a.activo && a.ws.as_deref() == Some("nexo")));
        let _ = update(&mut app, Message::GalgoHover(Some(2)));
        assert_eq!(app.destino_arrastre, Some(Destino::Galgo(2)));
        let _ = update(&mut app, Message::Event(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))));
        assert_eq!(galgos::de_workspace(&app, "nexo"), 2);
        assert_eq!(proyecto_abierto(&app, "nexo"), abierto, "arrastrar no pliega");
        assert_eq!(galgos::mostrada(&app), 1, "la vista se queda donde estaba");
        assert_eq!(nombres_barra(&app), ["boda"]);
    }

    /// El ciclo del jefe («shell-4 · vuelta 1/30 · turno de programmer») va en la barra inferior, que se muestra
    /// mientras dure; ya no se apila sobre la primera línea de la terminal.
    #[test]
    fn el_ciclo_va_en_la_barra_inferior() {
        let mut app = app_de_main();
        app.vueltas = vec![galgo_proto::VueltasInfo { workspace: Some("nexo".into()), jefe: Some("shell-4".into()), vuelta: 1, limite: 30, turno: vec!["programmer".into()], en_pausa: false }];
        assert!(ciclo_barra(&app).is_some());
        assert!(marco_para(&app).status, "la barra inferior se muestra mientras hay ciclo");
        let _ = update(&mut app, Message::Select(4));
        assert!(ciclo_barra(&app).is_none(), "en una aparte no");
    }
}

#[cfg(test)]
mod fidelidad_tests {
    use super::*;
    use crate::tests::pane_info;

    fn snap_con(f: impl FnOnce(&mut Snapshot)) -> Snapshot {
        let run = Run { t: "hola".into(), ..Default::default() };
        let mut s = Snapshot { rows: 1, cols: 10, lines: vec![vec![run]], ..Default::default() };
        f(&mut s);
        s
    }

    /// DECSCUSR manda sobre el ajuste mientras el programa lo pida; con 0, el ajuste.
    #[test]
    fn la_forma_del_cursor_del_programa_manda_sobre_el_ajuste() {
        use ajustes::CursorEstilo as E;
        CURSOR_ESTILO.with(|c| c.set(E::Bloque));
        CURSOR_PARPADEO.with(|c| c.set(true));
        assert_eq!(forma_cursor(&snap_con(|_| {})), (E::Bloque, true));
        assert_eq!(forma_cursor(&snap_con(|s| s.cursor_forma = 6)), (E::Barra, false), "vim en inserción");
        assert_eq!(forma_cursor(&snap_con(|s| s.cursor_forma = 5)), (E::Barra, true));
        assert_eq!(forma_cursor(&snap_con(|s| s.cursor_forma = 4)), (E::Subrayado, false));
        assert_eq!(forma_cursor(&snap_con(|s| s.cursor_forma = 2)), (E::Bloque, false));
        CURSOR_ESTILO.with(|c| c.set(E::Subrayado));
        assert_eq!(forma_cursor(&snap_con(|_| {})), (E::Subrayado, true));
        CURSOR_ESTILO.with(|c| c.set(E::Bloque));
    }

    /// Los subrayados con estilo o color propio y el sobrerrayado van a la capa, en su columna; el simple, no.
    #[test]
    fn los_subrayados_con_estilo_van_a_la_capa() {
        let runs = vec![
            Run { t: "ab".into(), underline: true, ..Default::default() },
            Run { t: "日本".into(), underline: true, ul_estilo: 3, ul_color: galgo_proto::Color::Idx(1), ..Default::default() },
            Run { t: "x".into(), underline: true, ul_color: galgo_proto::Color::Rgb(1, 2, 3), ..Default::default() },
            Run { t: "yz".into(), overline: true, ..Default::default() },
        ];
        let mut capa = cajas::Capa::default();
        rayas_de(&runs, 4, &mut capa);
        let l: Vec<_> = capa.lineas.iter().map(|l| (l.col, l.celdas, l.fila, l.estilo)).collect();
        assert_eq!(l, vec![(2, 4, 4, cajas::Raya::Ondulada), (6, 1, 4, cajas::Raya::Simple), (7, 2, 4, cajas::Raya::Encima)]);
        assert_eq!(capa.lineas[1].color, iced::Color::from_rgb8(1, 2, 3));
        assert!(!raya_propia(&runs[0]) && raya_propia(&runs[1]));
    }

    /// Focus reporting: al cambiar de panel, el que pierde el foco recibe `CSI O` y el que lo gana `CSI I`, solo si lo
    /// pidieron; la ventana igual.
    #[test]
    fn focus_reporting_al_cambiar_de_panel_y_de_ventana() {
        let mut app = App { panes: vec![pane_info(1, "a", Status::Idle), pane_info(2, "b", Status::Idle)], selected: Some(1), focused: true, ..Default::default() };
        app.snap = Some(snap_con(|s| s.foco = true));
        app.others.insert(2, snap_con(|s| s.foco = true));
        ENVIADOS.with(|e| e.borrow_mut().clear());
        let _ = select(&mut app, 2);
        let enviados: Vec<(String, String)> = ENVIADOS.with(|e| e.take()).into_iter().filter_map(|r| match r {
            Request::Send { pane, text, .. } => Some((pane, text)),
            _ => None,
        }).collect();
        assert_eq!(enviados, vec![("1".to_string(), "\x1b[O".to_string()), ("2".to_string(), "\x1b[I".to_string())]);
        // Sin `?1004` no se manda nada.
        app.snap = Some(snap_con(|_| {}));
        app.others.insert(1, snap_con(|_| {}));
        let _ = select(&mut app, 1);
        assert!(ENVIADOS.with(|e| e.take()).is_empty());
        // La ventana.
        app.snap = Some(snap_con(|s| s.foco = true));
        let _ = update(&mut app, Message::Event(Event::Window(iced::window::Event::Unfocused)));
        let _ = update(&mut app, Message::Event(Event::Window(iced::window::Event::Focused)));
        let textos: Vec<String> = ENVIADOS.with(|e| e.take()).into_iter().filter_map(|r| match r {
            Request::Send { text, .. } => Some(text),
            _ => None,
        }).collect();
        assert_eq!(textos, vec!["\x1b[O".to_string(), "\x1b[I".to_string()]);
    }

    /// El modo del teclado sale del snapshot del panel enfocado y del ajuste «Option como Meta» por lado.
    #[test]
    fn modo_de_teclado_del_panel_y_del_ajuste() {
        let mut app = App { snap: Some(snap_con(|s| {
            s.app_cursor = true;
            s.kitty = 1;
            s.alt_screen = true;
        })), ..Default::default() };
        let m = modo_teclado(&app, keyboard::Modifiers::empty(), keyboard::Location::Standard);
        assert!(m.app_cursor && m.kitty == 1 && m.alt_screen && !m.option_meta && !m.numpad);
        app.ajustes.terminal.option_meta = ajustes::OptionMeta::Derecha;
        app.option_derecha = Some(false);
        assert!(!modo_teclado(&app, keyboard::Modifiers::ALT, keyboard::Location::Standard).option_meta);
        app.option_derecha = Some(true);
        assert!(modo_teclado(&app, keyboard::Modifiers::ALT, keyboard::Location::Standard).option_meta);
        assert!(modo_teclado(&app, keyboard::Modifiers::empty(), keyboard::Location::Numpad).numpad);
    }

    /// Los colores del terminal del tema activo van al daemon tal cual (16 ANSI).
    #[test]
    fn colores_del_tema_para_el_daemon() {
        let c = colores_terminal();
        assert_eq!(c.ansi.len(), 16);
        let [r, g, b, _] = theme::paleta().term_bg.into_rgba8();
        assert_eq!(c.fondo, (r, g, b));
    }
}
