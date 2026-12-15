//! Renombrar en el mismo sitio (barra lateral, barra de pestañas y barra ancha): un campo con el alto de la fila, borde
//! de acento y el texto seleccionado al entrar. Un nombre que no sirve se avisa con una línea discreta, sin mover nada.
//! Lo que el teclado escribe lo decide cada sitio (`renombrar_tecla`, `PapelConfirmado`…); aquí solo está cómo se ve y
//! qué nombres valen.

use crate::theme;
use iced::widget::{container, mouse_area, row, text};
use iced::{Alignment, Background, Border, Element, Length};

/// Largo máximo de un nombre de panel (lo que ya cabe en la barra).
pub const LARGO_PAPEL: usize = 24;

/// Nombre de un proyecto: sin espacios sobrantes, no vacío y no repetido entre los proyectos visibles (`otros`).
/// `actual` es el nombre que ya tenía: volver a guardarlo tal cual no es un duplicado.
pub fn validar_proyecto<'a>(nuevo: &str, actual: &str, otros: impl Iterator<Item = &'a str>) -> Result<String, &'static str> {
    let limpio = nuevo.trim().to_string();
    if limpio.is_empty() {
        return Err("Escribe un nombre");
    }
    if limpio != actual && otros.into_iter().any(|o| o == limpio) {
        return Err("Ya hay un proyecto con ese nombre");
    }
    Ok(limpio)
}

/// Nombre de un panel: sin control, sin espacios sobrantes, no vacío y con el largo máximo.
pub fn validar_papel(nuevo: &str) -> Result<String, &'static str> {
    let limpio: String = nuevo.trim().chars().filter(|c| !c.is_control()).take(LARGO_PAPEL).collect();
    if limpio.is_empty() {
        return Err("Escribe un nombre");
    }
    Ok(limpio)
}

/// Campo de edición: el texto con su cursor (o seleccionado, si `seleccion`), dentro de un borde de alto fijo. Con
/// `aviso` (nombre vacío o repetido) el borde y el texto pasan al color de bloqueo; la explicación la da la barra
/// (`proyecto::aviso`), porque dentro de la píldora no cabe sin partirse. `dentro` avisa al entrar y salir del
/// puntero, para que un clic fuera guarde y uno dentro no.
pub fn campo<'a, M: Clone + 'a>(
    texto: &str,
    tam: f32,
    alto: f32,
    seleccion: bool,
    aviso: Option<&str>,
    dentro: M,
    fuera: M,
) -> Element<'a, M> {
    let color = if aviso.is_some() { theme::bloqueado() } else { theme::texto() };
    // Cursor: una barra fina dibujada (un glifo «▏» sale rayado según la fuente).
    let cursor = container("").width(Length::Fixed(1.5)).height(Length::Fixed(tam * 1.2)).style(|_| container::Style { background: Some(Background::Color(theme::acento())), ..Default::default() });
    let cuerpo: Element<'a, M> = if seleccion && !texto.is_empty() {
        container(text(texto.to_string()).size(tam).color(color))
            .padding([0, 2])
            .style(|_| container::Style { background: Some(Background::Color(theme::seleccion())), ..Default::default() })
            .into()
    } else {
        row![text(texto.to_string()).size(tam).color(color).wrapping(iced::widget::text::Wrapping::None), cursor].align_y(Alignment::Center).into()
    };
    let fila = row![cuerpo].spacing(6).align_y(Alignment::Center).width(Length::Fill);
    let borde = if aviso.is_some() { theme::bloqueado() } else { theme::acento() };
    let caja = container(fila)
        .padding([0, 6])
        .height(Length::Fixed(alto))
        .width(Length::Fill)
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(theme::fondo())),
            border: Border { color: borde, width: 1.0, radius: 5.0.into() },
            ..Default::default()
        });
    mouse_area(caja).on_enter(dentro).on_exit(fuera).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_proyecto_no_puede_quedarse_vacio_ni_repetir_otro() {
        assert_eq!(validar_proyecto("  ", "a", std::iter::empty()), Err("Escribe un nombre"));
        assert_eq!(validar_proyecto(" beta ", "alfa", ["beta"].into_iter()), Err("Ya hay un proyecto con ese nombre"));
        assert_eq!(validar_proyecto("alfa", "alfa", ["alfa"].into_iter()), Ok("alfa".into()), "guardar el mismo nombre no es un duplicado");
        assert_eq!(validar_proyecto(" gamma ", "alfa", ["beta"].into_iter()), Ok("gamma".into()));
    }

    #[test]
    fn el_panel_recorta_y_no_admite_vacio() {
        assert_eq!(validar_papel("   "), Err("Escribe un nombre"));
        assert_eq!(validar_papel(" hola\u{7}  ").unwrap(), "hola");
        assert_eq!(validar_papel(&"x".repeat(40)).unwrap().chars().count(), LARGO_PAPEL);
    }
}
