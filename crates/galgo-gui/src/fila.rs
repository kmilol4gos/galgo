//! Una fila del terminal con su texto ya formado guardado por contenido.
//!
//! Dar forma al texto (cosmic_text/rustybuzz) era lo más caro de la GUI. `rich_text` guarda su párrafo en el estado
//! del árbol, que va por posición: cuando la salida avanza una línea, cada fila pasa a mostrar lo que mostraba la de
//! debajo y todas se volvían a formar. Aquí el párrafo se guarda por la huella de la fila (texto, estilos, cursor,
//! selección, resaltes, letra, tema): la línea que sube una posición reutiliza el suyo. Se dibuja igual que
//! `rich_text` (fondos, subrayado y tachado de cada tramo, y el párrafo) con el mismo camino de texto de iced; no usa
//! canvas (ver e658b6e).
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::text::{Paragraph as _, Renderer as _};
use iced::advanced::widget::{Tree, Widget};
use iced::advanced::{mouse, Text};
use iced::widget::text::{LineHeight, Shaping, Span, Wrapping};
use iced::{alignment, Element, Font, Length, Pixels, Point, Rectangle, Size, Vector};
use std::cell::RefCell;
use std::collections::HashMap;

type Parrafo = <iced::Renderer as iced::advanced::text::Renderer>::Paragraph;

/// Filas formadas que se guardan como mucho (unas 10 pantallas); al llenarse, se olvidan las que no salen en la vista
/// en curso.
const LIMITE: usize = 512;
/// Ancho del párrafo: sin ajuste de línea, basta con que no recorte (la fila se recorta al dibujar).
const ANCHO: f32 = 100_000.0;

struct Entrada {
    parrafo: Parrafo,
    vista: u64,
}

#[derive(Default)]
struct Cache {
    filas: HashMap<u64, Entrada>,
    vista: u64,
    formadas: u64,
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

/// Empieza una vista nueva del terminal (para saber qué filas siguen en uso).
pub fn nueva_vista() {
    CACHE.with(|c| c.borrow_mut().vista += 1);
}

/// Filas que se han tenido que formar desde la última llamada (las demás salieron de la caché).
pub fn formadas() -> u64 {
    CACHE.with(|c| std::mem::take(&mut c.borrow_mut().formadas))
}

#[cfg(test)]
pub fn guardadas() -> usize {
    CACHE.with(|c| c.borrow().filas.len())
}

pub struct Fila<Message> {
    clave: u64,
    spans: Vec<Span<'static, Message, Font>>,
    size: f32,
    line_height: f32,
    font: Font,
}

impl<Message> Fila<Message> {
    /// `clave` identifica todo lo que cambia el aspecto de la fila: dos filas con la misma clave se dibujan igual.
    pub fn new(clave: u64, spans: Vec<Span<'static, Message, Font>>, size: f32, line_height: f32, font: Font) -> Self {
        Self { clave, spans, size, line_height, font }
    }

    fn parrafo(&self) -> Parrafo {
        CACHE.with(|c| {
            let mut c = c.borrow_mut();
            let vista = c.vista;
            if let Some(e) = c.filas.get_mut(&self.clave) {
                e.vista = vista;
                return e.parrafo.clone();
            }
            let parrafo = Parrafo::with_spans(Text {
                content: self.spans.as_slice(),
                bounds: Size::new(ANCHO, self.line_height),
                size: Pixels(self.size),
                line_height: LineHeight::Absolute(Pixels(self.line_height)),
                font: self.font,
                horizontal_alignment: alignment::Horizontal::Left,
                vertical_alignment: alignment::Vertical::Top,
                shaping: Shaping::Advanced,
                wrapping: Wrapping::None,
            });
            c.formadas += 1;
            if c.filas.len() >= LIMITE {
                c.filas.retain(|_, e| e.vista == vista);
            }
            c.filas.insert(self.clave, Entrada { parrafo: parrafo.clone(), vista });
            parrafo
        })
    }
}

impl<Message, Theme> Widget<Message, Theme, iced::Renderer> for Fila<Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&self, _tree: &mut Tree, _renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        let ancho = self.parrafo().min_bounds().width;
        layout::Node::new(limits.resolve(Length::Shrink, Length::Shrink, Size::new(ancho, self.line_height)))
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut iced::Renderer,
        _theme: &Theme,
        defaults: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let parrafo = self.parrafo();
        let origen = layout.position();
        let traslado = origen - Point::ORIGIN;
        // Lo mismo que dibuja `rich_text` bajo y sobre cada tramo.
        for (i, span) in self.spans.iter().enumerate() {
            if span.highlight.is_none() && !span.underline && !span.strikethrough {
                continue;
            }
            let regiones = parrafo.span_bounds(i);
            if let Some(h) = span.highlight {
                for b in &regiones {
                    let b = Rectangle::new(
                        b.position() - Vector::new(span.padding.left, span.padding.top),
                        b.size() + Size::new(span.padding.horizontal(), span.padding.vertical()),
                    );
                    renderer.fill_quad(renderer::Quad { bounds: b + traslado, border: h.border, ..Default::default() }, h.background);
                }
            }
            if span.underline || span.strikethrough {
                let size = span.size.map_or(self.size, |s| s.0);
                let lh = span.line_height.map_or(self.line_height, |l| l.to_absolute(Pixels(size)).0);
                let color = span.color.unwrap_or(defaults.text_color);
                let base = traslado + Vector::new(0.0, size + (lh - size) / 2.0);
                for b in &regiones {
                    if span.underline {
                        let r = Rectangle::new(b.position() + base - Vector::new(0.0, size * 0.08), Size::new(b.width, 1.0));
                        renderer.fill_quad(renderer::Quad { bounds: r, ..Default::default() }, color);
                    }
                    if span.strikethrough {
                        let r = Rectangle::new(b.position() + base - Vector::new(0.0, size / 2.0), Size::new(b.width, 1.0));
                        renderer.fill_quad(renderer::Quad { bounds: r, ..Default::default() }, color);
                    }
                }
            }
        }
        renderer.fill_paragraph(&parrafo, origen, defaults.text_color, *viewport);
    }
}

impl<'a, Message: 'a, Theme: 'a> From<Fila<Message>> for Element<'a, Message, Theme, iced::Renderer> {
    fn from(f: Fila<Message>) -> Self {
        Element::new(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fila(clave: u64, t: &str) -> Fila<()> {
        Fila::new(clave, vec![Span::new(t.to_string())], 13.0, 17.0, Font::MONOSPACE)
    }

    /// La misma fila en otra posición (la salida subió una línea) no se vuelve a formar; una nueva, sí.
    #[test]
    fn una_fila_ya_vista_no_se_vuelve_a_formar() {
        let _ = formadas();
        nueva_vista();
        let a = fila(1, "primera línea").parrafo();
        let _ = fila(2, "segunda línea").parrafo();
        assert_eq!(formadas(), 2);
        nueva_vista();
        let a2 = fila(1, "primera línea").parrafo();
        assert_eq!(formadas(), 0, "la fila 1 sale de la caché");
        assert!(a == a2, "es el mismo párrafo");
        let _ = fila(3, "tercera").parrafo();
        assert_eq!(formadas(), 1);
    }

    /// La caché no crece sin límite: al llenarse olvida las filas que no salen en la vista en curso.
    #[test]
    fn la_cache_tiene_tope() {
        for v in 0..3 {
            nueva_vista();
            for i in 0..(LIMITE as u64 / 2 + 10) {
                let _ = fila(1_000_000 + v * 100_000 + i, "x").parrafo();
            }
        }
        assert!(guardadas() <= LIMITE, "{} filas guardadas", guardadas());
    }
}
