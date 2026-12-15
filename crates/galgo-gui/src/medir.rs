//! Medidas del banco de rendimiento (`scripts/banco.sh`). Solo con `GALGO_GUI_MEDIR=<archivo>`: sin la variable no
//! se cuenta nada (una comprobación por llamada). Pasivo: no cambia lo que hace la GUI, solo cuenta.
//!
//! Cada segundo se añade al archivo una línea JSON con lo de ese segundo:
//!   unix, vistas (llamadas a `view`), updates, lentos (update o view de más de 16 ms), max_update_ms, max_view_ms,
//!   bytes (recibidos de las suscripciones de pantalla), latencias (tecla → primera vista con una pantalla nueva tras
//!   ella, en ms), latido_max_ms (retraso máximo del latido: cuánto tardó el hilo de la UI en atenderlo),
//!   filas_rehechas (filas a las que hubo que dar forma de texto) y bytes_formados (contadores de la vista).
//!   cambios (ms desde enfocar un panel hasta la primera vista con su texto), huecos (ms que la terminal estuvo vacía,
//!   por cada hueco que se cerró) y vacio_ms (lo que lleva vacía ahora mismo; 0 si tiene texto).
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Instant;

static RUTA: OnceLock<Option<std::path::PathBuf>> = OnceLock::new();
/// Bytes leídos de las suscripciones de pantalla (las lee otro hilo).
static BYTES: AtomicU64 = AtomicU64::new(0);

#[derive(Default)]
struct Segundo {
    vistas: u64,
    updates: u64,
    lentos: u64,
    max_update: f64,
    max_view: f64,
    latencias: Vec<f64>,
    latido_max: f64,
    cambios: Vec<f64>,
    huecos: Vec<f64>,
    /// Gesto (rueda) → fotograma: ms desde el evento hasta el primer fotograma que lo pinta.
    gestos: Vec<f64>,
    /// Tecla → píxel: ms desde la tecla hasta el fotograma presentado que ya muestra su eco.
    pixeles: Vec<f64>,
}

#[derive(Default)]
struct Estado {
    seg: Segundo,
    /// Tecla sin vista aún, y si ya llegó una pantalla nueva tras ella.
    tecla: Option<Instant>,
    pantalla_tras_tecla: bool,
    /// Se enfocó un panel y aún no se ha visto su texto.
    cambio: Option<Instant>,
    /// La terminal visible está vacía desde entonces.
    vacia: Option<Instant>,
    /// Muescas de rueda recibidas y aún sin vista; y las que ya tienen vista aplicada (el siguiente fotograma las cierra).
    gesto_pendientes: Vec<Instant>,
    gesto_con_vista: Vec<Instant>,
    /// Teclas sin eco aún; y las que ya tienen su pantalla aplicada (el siguiente fotograma presentado las cierra).
    tecla_pix_pendientes: Vec<Instant>,
    tecla_pix_con_vista: Vec<Instant>,
}

thread_local! {
    static ESTADO: RefCell<Estado> = RefCell::new(Estado::default());
}

pub fn activo() -> bool {
    RUTA.get_or_init(|| std::env::var_os("GALGO_GUI_MEDIR").map(Into::into)).is_some()
}

/// La medida de gesto de rueda con fotogramas (`GALGO_GUI_MEDIR_GESTOS=1`). Aparte, porque pide un mensaje por fotograma.
pub fn gestos_activo() -> bool {
    activo() && std::env::var_os("GALGO_GUI_MEDIR_GESTOS").is_some()
}

fn con(f: impl FnOnce(&mut Estado)) {
    if activo() {
        ESTADO.with(|e| f(&mut e.borrow_mut()));
    }
}

pub fn bytes(n: usize) {
    if activo() {
        BYTES.fetch_add(n as u64, Ordering::Relaxed);
    }
}

pub fn update_hecho(desde: Instant) {
    let ms = desde.elapsed().as_secs_f64() * 1000.0;
    con(|e| {
        e.seg.updates += 1;
        e.seg.max_update = e.seg.max_update.max(ms);
        if ms > 16.0 {
            e.seg.lentos += 1;
        }
    });
}

pub fn vista_hecha(desde: Instant) {
    let ms = desde.elapsed().as_secs_f64() * 1000.0;
    con(|e| {
        e.seg.vistas += 1;
        e.seg.max_view = e.seg.max_view.max(ms);
        if ms > 16.0 {
            e.seg.lentos += 1;
        }
        if e.pantalla_tras_tecla {
            // Más de 2 s no es el eco de esa tecla (una tecla sin eco, y la pantalla de otra cosa después).
            if let Some(ms) = e.tecla.take().map(|t| t.elapsed().as_secs_f64() * 1000.0).filter(|ms| *ms < 2000.0) {
                e.seg.latencias.push(ms);
            }
            e.pantalla_tras_tecla = false;
        }
    });
}

/// Teclas de texto (cualquier hilo) y avisos del daemon recibidos (hilo del `watch`), en orden de llegada.
static TECLAS: std::sync::Mutex<std::collections::VecDeque<Instant>> = std::sync::Mutex::new(std::collections::VecDeque::new());
static AVISOS: std::sync::Mutex<std::collections::VecDeque<Instant>> = std::sync::Mutex::new(std::collections::VecDeque::new());
/// Etapas por aviso: (tecla → aviso del daemon, aviso → mensaje aplicado en la UI), en ms. NaN = aún sin cerrar.
static ETAPAS: std::sync::Mutex<Vec<(f64, f64)>> = std::sync::Mutex::new(Vec::new());

/// Un aviso del daemon (cambio o vista) llega al hilo de la suscripción: se empareja con la última tecla de texto.
pub fn aviso_recibido() {
    if !activo() {
        return;
    }
    let ahora = Instant::now();
    AVISOS.lock().unwrap().push_back(ahora);
    let tecla = TECLAS.lock().unwrap().iter().rev().find(|t| **t <= ahora).copied();
    if let Some(t) = tecla {
        ETAPAS.lock().unwrap().push(((ahora - t).as_secs_f64() * 1000.0, f64::NAN));
    }
}

/// Un mensaje de aviso del daemon se aplica en la UI: cierra el aviso más antiguo sin cerrar.
pub fn aviso_aplicado() {
    if !activo() {
        return;
    }
    let Some(a) = AVISOS.lock().unwrap().pop_front() else { return };
    let ms = a.elapsed().as_secs_f64() * 1000.0;
    if let Some(x) = ETAPAS.lock().unwrap().iter_mut().rev().find(|x| x.1.is_nan()) {
        x.1 = ms;
    }
    if let Some(e) = ENVIADOS.lock().unwrap().pop_front() {
        SEND_A_APLICA.lock().unwrap().push(e.elapsed().as_secs_f64() * 1000.0);
    }
}

/// Qué aviso llegó a la UI: 0 = vista empujada (delta o vista entera), 1 = solo «cambió» (hay que pedir la pantalla).
static AVISOS_TIPO: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];

pub fn aviso_tipo(cambio: bool) {
    if activo() {
        AVISOS_TIPO[usize::from(cambio)].fetch_add(1, Ordering::Relaxed);
    }
}

/// El hilo del `watch` acaba de entregar el aviso a la UI (el envío ha vuelto de `send`).
pub fn aviso_enviado() {
    if activo() {
        ENVIADOS.lock().unwrap().push_back(Instant::now());
    }
}

static ENVIADOS: std::sync::Mutex<std::collections::VecDeque<Instant>> = std::sync::Mutex::new(std::collections::VecDeque::new());
/// Entrega a la UI: envío completado → mensaje aplicado (ms).
static SEND_A_APLICA: std::sync::Mutex<Vec<f64>> = std::sync::Mutex::new(Vec::new());

/// Llegó una tecla que va al terminal.
pub fn tecla() {
    con(|e| {
        e.tecla = Some(Instant::now());
        e.pantalla_tras_tecla = false;
    });
}

/// Se escribió texto (o Enter) en el panel enfocado: su eco debe aparecer en pantalla (tecla → píxel).
pub fn tecla_texto() {
    if activo() {
        TECLAS.lock().unwrap().push_back(Instant::now());
    }
    con(|e| e.tecla_pix_pendientes.push(Instant::now()));
}

/// Se aplicó una pantalla nueva del panel enfocado. Las teclas sin eco que ya llegaron pasan a «con vista»: su píxel es el
/// siguiente fotograma presentado. Una tecla de hace más de 2 s no es el eco de esta pantalla: se descarta.
pub fn pantalla() {
    con(|e| {
        if e.tecla.is_some() {
            e.pantalla_tras_tecla = true;
        }
        e.tecla_pix_pendientes.retain(|t| t.elapsed().as_millis() < 2000);
        let pendientes = std::mem::take(&mut e.tecla_pix_pendientes);
        e.tecla_pix_con_vista.extend(pendientes);
    });
}

/// Se presentó un fotograma en pantalla (gancho de iced_winit): cierra las teclas cuya vista ya se aplicó.
pub fn presentado() {
    con(|e| {
        for t in e.tecla_pix_con_vista.drain(..) {
            e.seg.pixeles.push((t.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0);
        }
    });
}

/// Un latido emitido en `emitido` se atiende ahora: el retraso es lo que el hilo de la UI tardó en llegar a él.
pub fn latido(emitido: Instant) {
    let ms = emitido.elapsed().as_secs_f64() * 1000.0;
    con(|e| e.seg.latido_max = e.seg.latido_max.max(ms));
}

/// Se enfocó otro panel: empieza a contar hasta ver su texto.
pub fn cambio() {
    con(|e| e.cambio = Some(Instant::now()));
}

/// Una vista dibujada: ¿la terminal visible quedó vacía (sin pantalla que pintar)?
pub fn terminal_vacia(vacia: bool) {
    con(|e| {
        let ms = |t: Instant| (t.elapsed().as_secs_f64() * 10000.0).round() / 10.0;
        if vacia {
            e.vacia.get_or_insert_with(Instant::now);
            return;
        }
        if let Some(t) = e.vacia.take() {
            e.seg.huecos.push(ms(t));
        }
        if let Some(t) = e.cambio.take() {
            e.seg.cambios.push(ms(t));
        }
    });
}

/// Añade la línea del último segundo y empieza otro.
pub fn volcar() {
    let Some(Some(ruta)) = RUTA.get() else { return };
    let (seg, vacia) = ESTADO.with(|e| {
        let mut e = e.borrow_mut();
        (std::mem::take(&mut e.seg), e.vacia.map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0))
    });
    let c = crate::contadores();
    crate::reiniciar_solo_contadores();
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let linea = serde_json::json!({
        "unix": unix,
        "vistas": seg.vistas,
        "updates": seg.updates,
        "lentos": seg.lentos,
        "max_update_ms": (seg.max_update * 10.0).round() / 10.0,
        "max_view_ms": (seg.max_view * 10.0).round() / 10.0,
        "bytes": BYTES.swap(0, Ordering::Relaxed),
        "latencias": seg.latencias.iter().map(|l| (l * 10.0).round() / 10.0).collect::<Vec<_>>(),
        "latido_max_ms": (seg.latido_max * 10.0).round() / 10.0,
        "filas_rehechas": crate::fila::formadas(),
        "bytes_formados": c.bytes_formados,
        "cambios": seg.cambios,
        "gestos": seg.gestos,
        "pixeles": seg.pixeles,
        "avisos_vista": AVISOS_TIPO[0].swap(0, Ordering::Relaxed),
        "avisos_cambio": AVISOS_TIPO[1].swap(0, Ordering::Relaxed),
        "send_a_aplica": SEND_A_APLICA.lock().unwrap().drain(..).collect::<Vec<_>>(),
        "etapas": ETAPAS.lock().unwrap().drain(..).filter(|(_, b)| !b.is_nan()).map(|(a, b)| serde_json::json!([a, b])).collect::<Vec<_>>(),
        "huecos": seg.huecos,
        "vacio_ms": vacia.round(),
    });
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(ruta) {
        let _ = writeln!(f, "{linea}");
    }
}

/// Un evento de rueda llega: queda pendiente hasta que su vista se pinte.
pub fn gesto_empieza() {
    con(|e| e.gesto_pendientes.push(Instant::now()));
}

/// Se aplicó una vista: las muescas pendientes ya tienen su vista; el siguiente fotograma las pinta.
pub fn gesto_vista() {
    con(|e| {
        let pendientes = std::mem::take(&mut e.gesto_pendientes);
        e.gesto_con_vista.extend(pendientes);
    });
}

/// Un fotograma: cierra las muescas con vista; cada una mide desde su evento hasta este fotograma.
pub fn fotograma() {
    con(|e| {
        for t in e.gesto_con_vista.drain(..) {
            let ms = (t.elapsed().as_secs_f64() * 1000.0 * 10.0).round() / 10.0;
            e.seg.gestos.push(ms);
        }
    });
}
