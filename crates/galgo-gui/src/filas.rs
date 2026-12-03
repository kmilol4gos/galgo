//! Filas del terminal como lienzos con caché de geometría **por contenido**.
//!
//! `rich_text` da forma al texto de cada fila en cada cuadro: su caché va por posición, y al hacer scroll cada fila
//! cambia de contenido (la de abajo pasa a ser la de arriba), así que todo el terminal se volvía a dar forma (medido:
//! 85 % del trabajo de la vista). Aquí la geometría de cada fila se guarda por su contenido: una fila que sube de
//! posición reutiliza lo ya dado de forma, y solo se da forma el contenido nuevo.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use iced::widget::canvas::{self, Frame, Geometry, Text as TextoLienzo};
use iced::widget::text::Shaping;
use iced::{alignment, mouse, Color, Element, Font, Point, Rectangle, Renderer, Size, Theme};

use crate::Message;

/// Un tramo de una fila con un mismo estilo, en su columna: `x` y `ancho` en píxeles de la rejilla.
#[derive(Debug, Clone, PartialEq)]
pub struct Pieza {
    pub x: f32,
    pub ancho: f32,
    pub texto: String,
    pub color: Color,
    pub fondo: Option<Color>,
    pub fuente: Font,
    pub tamano: f32,
    pub subrayado: bool,
    pub tachado: bool,
}

/// Lo que se da de forma una vez: la geometría de la fila y sus piezas (para rehacerla si la caché se vacía).
struct Entrada {
    cache: canvas::Cache,
    piezas: Vec<Pieza>,
    alto: f32,
    uso: Cell<u64>,
}

/// Cuántas filas se guardan antes de podar las que no se usan desde hace tiempo.
const LIMITE: usize = 4096;
/// Vistas sin usarse antes de que una fila se pode al pasar el límite.
const VENTANA: u64 = 64;

thread_local! {
    static FILAS: RefCell<HashMap<u64, Rc<Entrada>>> = RefCell::new(HashMap::new());
    static VISTA: Cell<u64> = const { Cell::new(0) };
}

fn hash_color(c: Color, h: &mut impl Hasher) {
    for v in [c.r, c.g, c.b, c.a] {
        v.to_bits().hash(h);
    }
}

fn clave(piezas: &[Pieza], ancho: f32, alto: f32) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    ancho.to_bits().hash(&mut h);
    alto.to_bits().hash(&mut h);
    for p in piezas {
        p.x.to_bits().hash(&mut h);
        p.ancho.to_bits().hash(&mut h);
        p.texto.hash(&mut h);
        hash_color(p.color, &mut h);
        match p.fondo {
            Some(f) => {
                true.hash(&mut h);
                hash_color(f, &mut h);
            }
            None => false.hash(&mut h),
        }
        p.fuente.hash(&mut h);
        p.tamano.to_bits().hash(&mut h);
        p.subrayado.hash(&mut h);
        p.tachado.hash(&mut h);
    }
    h.finish()
}

/// Marca el comienzo de una vista de terminal (para podar las filas que dejan de usarse).
pub fn inicio_vista() {
    VISTA.with(|v| v.set(v.get() + 1));
}

/// Marca el fin de una vista: si la caché pasa del límite, se quedan las filas usadas hace poco.
pub fn fin_vista() {
    let vista = VISTA.with(|v| v.get());
    FILAS.with(|m| {
        let mut m = m.borrow_mut();
        if m.len() > LIMITE {
            m.retain(|_, e| e.uso.get() + VENTANA >= vista);
        }
    });
}

/// Olvida todas las filas dadas de forma (para medir desde un estado conocido).
pub fn vaciar() {
    FILAS.with(|m| m.borrow_mut().clear());
}

/// Elemento de una fila para estas piezas. El segundo valor es `true` si el contenido no estaba en la caché: solo
/// entonces se da forma el texto.
pub fn fila(piezas: Vec<Pieza>, ancho: f32, alto: f32) -> (Element<'static, Message>, bool) {
    let vista = VISTA.with(|v| v.get());
    let k = clave(&piezas, ancho, alto);
    let (entrada, nueva) = FILAS.with(|m| {
        let mut m = m.borrow_mut();
        if let Some(e) = m.get(&k) {
            e.uso.set(vista);
            return (e.clone(), false);
        }
        let e = Rc::new(Entrada { cache: canvas::Cache::new(), piezas, alto, uso: Cell::new(vista) });
        m.insert(k, e.clone());
        (e, true)
    });
    let el = canvas::Canvas::new(Lienzo { entrada }).width(ancho).height(alto);
    (el.into(), nueva)
}

struct Lienzo {
    entrada: Rc<Entrada>,
}

impl<M> canvas::Program<M> for Lienzo {
    type State = ();

    fn draw(&self, _estado: &(), renderer: &Renderer, _tema: &Theme, bounds: Rectangle, _cursor: mouse::Cursor) -> Vec<Geometry> {
        let e = &self.entrada;
        // La geometría se da de forma solo la primera vez (o tras vaciar la caché): después, se reusa tal cual.
        vec![e.cache.draw(renderer, bounds.size(), |frame: &mut Frame| dibujar(frame, &e.piezas, e.alto))]
    }
}

fn dibujar(frame: &mut Frame, piezas: &[Pieza], alto: f32) {
    for p in piezas {
        if let Some(f) = p.fondo {
            frame.fill_rectangle(Point::new(p.x, 0.0), Size::new(p.ancho, alto), f);
        }
        frame.fill_text(TextoLienzo {
            content: p.texto.clone(),
            position: Point::new(p.x, 0.0),
            color: p.color,
            size: p.tamano.into(),
            line_height: iced::widget::text::LineHeight::Absolute(alto.into()),
            font: p.fuente,
            horizontal_alignment: alignment::Horizontal::Left,
            vertical_alignment: alignment::Vertical::Top,
            shaping: Shaping::Advanced,
        });
        // Grosores y posiciones como los de `rich_text`: subrayado bajo la línea base, tachado a media altura.
        let grosor = (p.tamano / 14.0).max(1.0);
        if p.subrayado {
            frame.fill_rectangle(Point::new(p.x, alto - grosor * 1.5), Size::new(p.ancho, grosor), p.color);
        }
        if p.tachado {
            frame.fill_rectangle(Point::new(p.x, alto * 0.5 - grosor / 2.0), Size::new(p.ancho, grosor), p.color);
        }
    }
}
