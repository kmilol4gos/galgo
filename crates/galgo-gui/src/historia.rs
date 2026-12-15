//! Historial local del panel enfocado: desplazar sin preguntar al daemon.
//!
//! Una fila del historial no cambia nunca mientras no cambie la época (`Snapshot::epoca`): el daemon la identifica por
//! su índice absoluto (`Snapshot::historia` es el de la fila 0 de la pantalla en vivo). La GUI guarda un tramo
//! contiguo de esas filas alrededor de la vista y compone la vista desplazada con él y con la pantalla en vivo, en el
//! mismo fotograma del gesto. Lo que falta se pide por adelantado (`falta`), en segundo plano.
use galgo_proto::{Run, Snapshot, TramoHistorial};
use std::collections::VecDeque;

/// Filas que se guardan como mucho (el historial del daemon guarda 2000).
pub const MAX_FILAS: usize = 4000;

/// Tramo contiguo `[desde, desde + filas.len())` del historial de un panel.
#[derive(Debug, Default, Clone)]
pub struct Cache {
    pub pane: u32,
    pub epoca: u64,
    pub cols: u16,
    pub desde: u64,
    pub filas: VecDeque<(Vec<Run>, bool)>,
}

impl Cache {
    pub fn hasta(&self) -> u64 {
        self.desde + self.filas.len() as u64
    }

    pub fn vacia(&self) -> bool {
        self.filas.is_empty()
    }

    /// Olvida todo si el panel, la época o el ancho no son los de la caché (las filas ya no valen).
    pub fn validar(&mut self, pane: u32, epoca: u64, cols: u16) {
        if self.pane != pane || self.epoca != epoca || self.cols != cols {
            *self = Cache { pane, epoca, cols, ..Default::default() };
        }
    }

    /// El índice de la pantalla en vivo bajó (filas que volvieron del historial al crecer de alto): las que ya no son
    /// historial pueden cambiar y se olvidan.
    pub fn recortar(&mut self, total: u64) {
        while self.hasta() > total && self.filas.pop_back().is_some() {}
        if self.filas.is_empty() {
            self.desde = self.desde.min(total);
        }
    }

    pub fn fila(&self, abs: u64) -> Option<&(Vec<Run>, bool)> {
        abs.checked_sub(self.desde).and_then(|i| self.filas.get(i as usize))
    }

    /// ¿Están todas las filas de `[a, b)`?
    pub fn cubre(&self, a: u64, b: u64) -> bool {
        a >= b || (a >= self.desde && b <= self.hasta())
    }

    /// Añade un tramo del daemon. Si toca o se solapa con el guardado, se unen; si no, sustituye al guardado (la vista
    /// ya está lejos). `centro`: fila que se mira, para descartar lo más lejano si se pasa de `MAX_FILAS`.
    pub fn insertar(&mut self, pane: u32, t: TramoHistorial, centro: u64) {
        self.validar(pane, t.epoca, t.cols);
        self.recortar(t.total);
        let (a, n) = (t.desde, t.lineas.len() as u64);
        let nuevas = t.lineas.into_iter().zip(t.wrapped.into_iter().chain(std::iter::repeat(false)));
        if self.vacia() || a + n < self.desde || a > self.hasta() {
            self.desde = a;
            self.filas = nuevas.collect();
        } else {
            let mut nuevas: Vec<_> = nuevas.collect();
            // Por arriba: lo que va antes de `desde`, en orden inverso.
            let antes = self.desde.saturating_sub(a).min(n) as usize;
            for f in nuevas.drain(..antes).rev() {
                self.filas.push_front(f);
            }
            self.desde = self.desde.min(a);
            // Por abajo: lo que pasa de `hasta` (lo que se solapa ya estaba, y no cambia).
            let inicio = a + antes as u64;
            let salta = self.hasta().saturating_sub(inicio).min(nuevas.len() as u64) as usize;
            self.filas.extend(nuevas.into_iter().skip(salta));
        }
        while self.filas.len() > MAX_FILAS {
            let medio = self.desde + self.filas.len() as u64 / 2;
            if centro < medio {
                self.filas.pop_back();
            } else {
                self.filas.pop_front();
                self.desde += 1;
            }
        }
    }
}

/// Primera fila absoluta de la vista desplazada `scroll` filas sobre la pantalla en vivo.
pub fn arriba(vivo: &Snapshot, scroll: u16) -> Option<u64> {
    vivo.historia.map(|t| t.saturating_sub(scroll as u64))
}

/// La vista desplazada `scroll` filas, compuesta con la caché (historial) y la pantalla en vivo. `None` si falta
/// alguna fila del historial o el daemon no da índices (entonces se pide al daemon como antes).
pub fn componer(cache: &Cache, vivo: &Snapshot, scroll: u16) -> Option<Snapshot> {
    let total = vivo.historia?;
    if vivo.alt_screen || cache.epoca != vivo.epoca || cache.cols != vivo.cols {
        return None;
    }
    let scroll = scroll.min(vivo.scrollback_max);
    let top = total - scroll as u64;
    let filas = vivo.lines.len() as u64;
    if !cache.cubre(top, total.min(top + filas)) {
        return None;
    }
    let mut lines = Vec::with_capacity(filas as usize);
    let mut wrapped = Vec::with_capacity(filas as usize);
    for abs in top..top + filas {
        if abs < total {
            let (f, w) = cache.fila(abs)?;
            lines.push(f.clone());
            wrapped.push(*w);
        } else {
            let r = (abs - total) as usize;
            lines.push(vivo.lines[r].clone());
            wrapped.push(vivo.wrapped.get(r).copied().unwrap_or(false));
        }
    }
    Some(Snapshot { lines, wrapped, scrollback: scroll, gen: vivo.gen, portapapeles: None, ..vivo.clone_sin_lineas() })
}

/// La fila justo encima de la vista (la que asoma con un desfase de píxeles), si está en la caché.
pub fn previa(cache: &Cache, vivo: &Snapshot, scroll: u16) -> Option<Vec<Run>> {
    let top = arriba(vivo, scroll)?;
    if cache.epoca != vivo.epoca || cache.cols != vivo.cols {
        return None;
    }
    cache.fila(top.checked_sub(1)?).map(|(f, _)| f.clone())
}

/// Tramo que conviene pedir para tener `margen` filas guardadas por encima y por debajo de la vista (sin pasar del
/// historial disponible). Pide de una vez hasta `2 × margen` filas por el lado que se queda corto. `None`: no falta nada.
pub fn falta(cache: &Cache, vivo: &Snapshot, scroll: u16, margen: u64) -> Option<(u64, u64)> {
    let total = vivo.historia?;
    if vivo.alt_screen || vivo.scrollback_max == 0 {
        return None;
    }
    let primera = total.saturating_sub(vivo.scrollback_max as u64);
    let top = total.saturating_sub(scroll.min(vivo.scrollback_max) as u64);
    let filas = vivo.lines.len() as u64;
    let valida = cache.pane_epoca_cols(vivo);
    // Lo imprescindible: la vista y la fila de encima, más el margen a cada lado (dentro del historial).
    let a = top.saturating_sub(1 + margen).max(primera);
    let b = (top + filas + margen).min(total);
    if valida && cache.cubre(a, b) {
        return None;
    }
    if !valida || cache.vacia() || b < cache.desde || a > cache.hasta() || !cache.cubre(top.saturating_sub(1).max(primera), (top + filas).min(total)) {
        // Sin nada útil: la vista con margen a los dos lados.
        let a = top.saturating_sub(1 + 2 * margen).max(primera);
        return Some((a, (top + filas + margen).min(total).max(a)));
    }
    if a < cache.desde {
        // Arriba: desde donde falta hacia atrás.
        let hasta = cache.desde;
        return Some((hasta.saturating_sub(2 * margen).max(primera).min(a), hasta));
    }
    // Abajo: lo que entró al historial después de lo guardado.
    let desde = cache.hasta();
    Some((desde, (desde + 2 * margen).min(total).max(b.min(total))))
}

impl Cache {
    fn pane_epoca_cols(&self, vivo: &Snapshot) -> bool {
        self.epoca == vivo.epoca && self.cols == vivo.cols
    }
}

/// Copia de una vista sin sus líneas (para componer otra con las mismas propiedades).
trait SinLineas {
    fn clone_sin_lineas(&self) -> Snapshot;
}

impl SinLineas for Snapshot {
    fn clone_sin_lineas(&self) -> Snapshot {
        Snapshot {
            gen: self.gen,
            rows: self.rows,
            cols: self.cols,
            cursor: self.cursor,
            cursor_hidden: self.cursor_hidden,
            lines: Vec::new(),
            scrollback: self.scrollback,
            scrollback_max: self.scrollback_max,
            bracketed_paste: self.bracketed_paste,
            wrapped: Vec::new(),
            mouse: self.mouse,
            mouse_sgr: self.mouse_sgr,
            alt_screen: self.alt_screen,
            portapapeles: None,
            historia: self.historia,
            epoca: self.epoca,
            app_cursor: self.app_cursor,
            app_keypad: self.app_keypad,
            cursor_forma: self.cursor_forma,
            foco: self.foco,
            kitty: self.kitty,
        }
    }
}

/// Posición de desplazamiento en píxeles (desde el fondo) → (filas enteras, desfase de píxeles en `[0, lh)`).
pub fn partir(px: f32, lh: f32) -> (u16, f32) {
    let px = px.max(0.0);
    let filas = (px / lh).floor();
    let resto = px - filas * lh;
    // Un resto de una millonésima es ruido de coma flotante, no un desfase.
    if resto < 0.01 {
        (filas as u16, 0.0)
    } else if lh - resto < 0.01 {
        (filas as u16 + 1, 0.0)
    } else {
        (filas as u16, resto)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use galgo_proto::Color;

    fn run(t: &str) -> Run {
        Run { t: t.into(), fg: Color::Default, bg: Color::Default, bold: false, italic: false, underline: false, inverse: false, dim: false, strike: false, blink: false, ..Default::default() }
    }

    fn texto(f: &[Run]) -> String {
        f.iter().map(|r| r.t.as_str()).collect()
    }

    /// Pantalla en vivo de `filas` filas con índice `total` y `max` filas de historial; la fila r dice «vR».
    fn vivo(total: u64, max: u16, filas: u16) -> Snapshot {
        Snapshot {
            gen: 1,
            rows: filas,
            cols: 20,
            cursor: (0, 0),
            cursor_hidden: false,
            lines: (0..filas).map(|r| vec![run(&format!("v{r}"))]).collect(),
            scrollback: 0,
            scrollback_max: max,
            bracketed_paste: false,
            wrapped: vec![false; filas as usize],
            mouse: Default::default(),
            mouse_sgr: false,
            alt_screen: false,
            portapapeles: None,
            historia: Some(total),
            epoca: 0,
            ..Default::default()
        }
    }

    /// Tramo del historial `[a, b)`: la fila absoluta n dice «hN».
    fn tramo(a: u64, b: u64, total: u64) -> TramoHistorial {
        TramoHistorial { total, epoca: 0, cols: 20, desde: a, lineas: (a..b).map(|n| vec![run(&format!("h{n}"))]).collect(), wrapped: vec![false; (b - a) as usize] }
    }

    #[test]
    fn compone_la_vista_con_historial_y_pantalla_en_vivo() {
        let v = vivo(100, 100, 4);
        let mut c = Cache::default();
        c.insertar(1, tramo(90, 100, 100), 98);
        // Dos filas arriba: h98, h99 y luego v0, v1.
        let s = componer(&c, &v, 2).expect("está todo");
        assert_eq!(s.lines.iter().map(|f| texto(f)).collect::<Vec<_>>(), ["h98", "h99", "v0", "v1"]);
        assert_eq!((s.scrollback, s.rows), (2, 4));
        // Más arriba que la caché: hay que pedirlo.
        assert!(componer(&c, &v, 11).is_none());
        assert_eq!(texto(&previa(&c, &v, 2).unwrap()), "h97");
        // Otra época u otro ancho: la caché no vale.
        let mut otra = v.clone();
        otra.epoca = 1;
        assert!(componer(&c, &otra, 2).is_none());
    }

    #[test]
    fn insertar_une_tramos_contiguos_o_solapados_y_sustituye_los_lejanos() {
        let mut c = Cache::default();
        c.insertar(1, tramo(50, 60, 100), 55);
        c.insertar(1, tramo(40, 52, 100), 45);
        assert_eq!((c.desde, c.hasta()), (40, 60));
        c.insertar(1, tramo(60, 70, 100), 65);
        assert_eq!((c.desde, c.hasta()), (40, 70));
        for n in 40..70 {
            assert_eq!(texto(&c.fila(n).unwrap().0), format!("h{n}"));
        }
        c.insertar(1, tramo(5, 10, 100), 7);
        assert_eq!((c.desde, c.hasta()), (5, 10), "lejos: se sustituye");
        // Otro panel o época: se empieza de cero.
        let mut t = tramo(5, 10, 100);
        t.epoca = 3;
        c.insertar(1, t, 7);
        assert_eq!(c.epoca, 3);
        c.insertar(2, tramo(1, 2, 100), 1);
        assert_eq!((c.pane, c.desde, c.hasta()), (2, 1, 2));
    }

    #[test]
    fn el_limite_descarta_lo_mas_lejano_de_la_vista() {
        let mut c = Cache::default();
        let n = MAX_FILAS as u64;
        c.insertar(1, tramo(0, n, 2 * n), 0);
        c.insertar(1, tramo(n, n + 10, 2 * n), n + 5);
        assert_eq!(c.filas.len(), MAX_FILAS);
        assert_eq!(c.hasta(), n + 10, "mirando abajo se descarta lo de arriba");
    }

    #[test]
    fn crecer_de_alto_olvida_lo_que_vuelve_a_la_pantalla() {
        let mut c = Cache::default();
        c.insertar(1, tramo(80, 100, 100), 90);
        c.recortar(97);
        assert_eq!(c.hasta(), 97);
    }

    #[test]
    fn falta_pide_el_margen_que_no_esta() {
        let v = vivo(1000, 900, 10);
        let mut c = Cache::default();
        // Sin nada: la vista y dos márgenes por arriba.
        let (a, b) = falta(&c, &v, 0, 30).unwrap();
        assert_eq!((a, b), (1000 - 61, 1000));
        c.insertar(1, tramo(a, b, 1000), 1000);
        assert!(falta(&c, &v, 0, 30).is_none(), "con el margen hecho no se pide nada");
        // Subiendo hasta casi el borde de lo guardado: se pide más hacia arriba, contiguo.
        let (a2, b2) = falta(&c, &v, 40, 30).unwrap();
        assert_eq!(b2, a);
        assert!(a2 < a);
        // Lo más antiguo del historial no se pasa.
        let (a3, _) = falta(&Cache::default(), &v, 900, 30).unwrap();
        assert_eq!(a3, 100);
        // Pantalla alternativa: no hay historial.
        let mut alt = v.clone();
        alt.alt_screen = true;
        assert!(falta(&c, &alt, 0, 30).is_none());
    }

    #[test]
    fn la_salida_nueva_deja_un_hueco_abajo_que_se_pide() {
        let v = vivo(1000, 900, 10);
        let mut c = Cache::default();
        c.insertar(1, tramo(900, 1000, 1000), 990);
        // Llegan 50 líneas: la vista anclada sube 50 (scroll 60) y lo que entró al historial falta por abajo.
        let v2 = vivo(1050, 900, 10);
        let (a, b) = falta(&c, &v2, 60, 30).unwrap();
        assert_eq!(a, 1000);
        assert!(b >= 1000 + 30 && b <= 1050);
    }

    #[test]
    fn partir_en_filas_y_desfase() {
        assert_eq!(partir(0.0, 18.0), (0, 0.0));
        assert_eq!(partir(18.0, 18.0), (1, 0.0));
        let (f, d) = partir(40.0, 18.0);
        assert_eq!(f, 2);
        assert!((d - 4.0).abs() < 1e-4);
        assert_eq!(partir(-3.0, 18.0), (0, 0.0));
    }
}
