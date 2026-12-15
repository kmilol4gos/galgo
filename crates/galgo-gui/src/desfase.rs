//! Desplaza su contenido `dy` píxeles en vertical y lo recorta a su propio alto: el scroll suave por píxel del
//! terminal. El contenido (las filas, con una de más encima) se coloca en `dy` (negativo = hacia arriba) y solo se ve
//! lo que cae dentro de `alto`. Eventos y árbol pasan tal cual, como en `container`.
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Renderer as _};
use iced::advanced::widget::{tree, Operation, Tree, Widget};
use iced::advanced::{mouse, Clipboard, Shell};
use iced::{event, Element, Event, Length, Point, Rectangle, Size};

pub struct Desfase<'a, Message> {
    contenido: Element<'a, Message>,
    dy: f32,
    alto: f32,
}

impl<'a, Message> Desfase<'a, Message> {
    pub fn new(contenido: impl Into<Element<'a, Message>>, dy: f32, alto: f32) -> Self {
        Self { contenido: contenido.into(), dy, alto }
    }
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for Desfase<'_, Message> {
    fn tag(&self) -> tree::Tag {
        self.contenido.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.contenido.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.contenido.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.contenido.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        Size { width: Length::Shrink, height: Length::Fixed(self.alto) }
    }

    fn layout(&self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) -> layout::Node {
        // El contenido mide lo que mide (una fila más alto que la vista): no se le limita el alto.
        let libre = layout::Limits::new(Size::ZERO, Size::new(limits.max().width, f32::INFINITY));
        let hijo = self.contenido.as_widget().layout(tree, renderer, &libre).move_to(Point::new(0.0, self.dy));
        let ancho = hijo.size().width.min(limits.max().width);
        layout::Node::with_children(Size::new(ancho, self.alto), vec![hijo])
    }

    fn operate(&self, tree: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        if let Some(hijo) = layout.children().next() {
            self.contenido.as_widget().operate(tree, hijo, renderer, operation);
        }
    }

    fn on_event(
        &mut self,
        tree: &mut Tree,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) -> event::Status {
        match layout.children().next() {
            Some(hijo) => self.contenido.as_widget_mut().on_event(tree, event, hijo, cursor, renderer, clipboard, shell, viewport),
            None => event::Status::Ignored,
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &iced::Renderer) -> mouse::Interaction {
        match layout.children().next() {
            Some(hijo) => self.contenido.as_widget().mouse_interaction(tree, hijo, cursor, viewport, renderer),
            None => mouse::Interaction::None,
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(hijo) = layout.children().next() else { return };
        let Some(recorte) = layout.bounds().intersection(viewport) else { return };
        // Lo que asoma por arriba o por abajo del alto de la vista no se dibuja.
        renderer.with_layer(recorte, |r| {
            self.contenido.as_widget().draw(tree, r, theme, style, hijo, cursor, &recorte);
        });
    }
}

impl<'a, Message: 'a> From<Desfase<'a, Message>> for Element<'a, Message> {
    fn from(d: Desfase<'a, Message>) -> Self {
        Element::new(d)
    }
}
