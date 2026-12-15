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
}

thread_local! {
    static ESTADO: RefCell<Estado> = RefCell::new(Estado::default());
}

pub fn activo() -> bool {
    RUTA.get_or_init(|| std::env::var_os("GALGO_GUI_MEDIR").map(Into::into)).is_some()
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

/// Llegó una tecla que va al terminal.
pub fn tecla() {
    con(|e| {
        e.tecla = Some(Instant::now());
        e.pantalla_tras_tecla = false;
    });
}

/// Se aplicó una pantalla nueva del panel enfocado.
pub fn pantalla() {
    con(|e| {
        if e.tecla.is_some() {
            e.pantalla_tras_tecla = true;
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
