//! La hoja de proyecto nuevo: solo el nombre, a la vista y editable por teclado. La carpeta no se pide: nace con la
//! terminal (ver `proyecto_nuevo`). Un nombre vacío o repetido marca el error bajo el campo.

use super::*;
use iced::widget::{button, column, container, row, text, Space};

/// Ancho de la hoja, en píxeles.
pub const ANCHO: f32 = 440.0;

/// El campo del nombre: 40 px de alto, con el cursor de acento cuando tiene el foco.
fn campo<'a>(valor: &str) -> Element<'a, Message> {
    let mut fila = row![].spacing(1).align_y(iced::Alignment::Center);
    if valor.is_empty() {
        fila = fila.push(text("Nombre del proyecto").size(theme::BODY_SIZE + 1.0).color(theme::apagado()));
    } else {
        fila = fila.push(text(valor.to_string()).size(theme::BODY_SIZE + 1.0).color(theme::texto()));
    }
    fila = fila.push(container(Space::new(Length::Fixed(2.0), Length::Fixed(16.0))).style(theme::surface(theme::acento())));
    container(fila)
        .padding([0, 12])
        .height(Length::Fixed(40.0))
        .width(Length::Fill)
        .align_y(iced::alignment::Vertical::Center)
        .style(|_| container::Style {
            background: Some(iced::Background::Color(theme::fondo())),
            border: iced::Border { color: theme::acento(), width: 1.0, radius: theme::RADIUS.into() },
            ..Default::default()
        })
        .into()
}

pub fn panel<'a>(_app: &'a App, b: &proyecto_nuevo::Borrador) -> Element<'a, Message> {
    let mut hoja = column![text("Nuevo proyecto").size(theme::TITLE_SIZE).color(theme::texto()), campo(&b.nombre)].spacing(16);
    // Lo que el campo dice: el error de crear, o la ayuda de siempre (la carpeta se elige después, desde la terminal).
    hoja = match b.error.as_deref() {
        Some(e) => hoja.push(text(e.to_string()).size(theme::SMALL_SIZE).color(theme::fallido())),
        None => hoja.push(text("La carpeta la eliges después, desde la terminal.").size(theme::SMALL_SIZE).color(theme::apagado())),
    };
    let acciones = row![
        Space::with_width(Length::Fill),
        button(text("Cancelar").size(theme::BODY_SIZE).color(theme::texto_suave()))
            .on_press(Message::CancelarNombreProyecto)
            .padding([6, 12])
            .style(theme::flat),
        button(text("Crear · Enter").size(theme::BODY_SIZE).color(theme::sobre_acento()))
            .on_press(Message::CrearProyecto)
            .padding([6, 12])
            .style(|_, _| button::Style {
                background: Some(iced::Background::Color(theme::acento())),
                text_color: theme::sobre_acento(),
                border: iced::Border { radius: theme::RADIUS.into(), ..Default::default() },
                ..Default::default()
            }),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center);
    container(hoja.push(acciones))
        .padding(24)
        .width(Length::Fixed(ANCHO))
        .style(|_| container::Style {
            background: Some(iced::Background::Color(theme::superficie())),
            border: iced::Border { color: theme::borde(), width: 1.0, radius: 12.0.into() },
            ..Default::default()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminancia(c: iced::Color) -> f32 {
        let lin = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
    }

    /// El texto del botón «Crear» llega a 4,5:1 sobre su azul (WCAG).
    #[test]
    fn el_texto_de_crear_cumple_4_5_sobre_el_azul() {
        let (a, b) = (luminancia(theme::acento()), luminancia(theme::sobre_acento()));
        let r = (a.max(b) + 0.05) / (a.min(b) + 0.05);
        assert!(r >= 4.5, "Crear: {r:.2}:1");
    }
}
