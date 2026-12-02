//! El diálogo de proyecto nuevo: nombre y carpeta a la vista, editables por teclado. La carpeta avisa si es la personal y
//! marca el error en su campo. Las carpetas recientes son las de los proyectos que ya hay. Lógica en `proyecto_nuevo`.

use super::*;
use iced::widget::{button, column, container, row, text, Space};
use std::collections::BTreeSet;

/// Hasta cuántas carpetas recientes se ofrecen como botones.
const RECIENTES: usize = 4;

/// Texto oscuro sobre el azul del botón «Crear» (como la maqueta): el contraste pasa de 4,5:1.
const CREAR_TEXTO: iced::Color = iced::Color::from_rgb(0.110, 0.141, 0.188);

fn campo<'a>(valor: &str, enfocado: bool, placeholder: &str) -> Element<'a, Message> {
    let vacio = valor.is_empty();
    let mut fila = row![].spacing(1).align_y(iced::Alignment::Center);
    if vacio {
        fila = fila.push(text(placeholder.to_string()).size(theme::BODY_SIZE + 1.0).color(theme::apagado()));
    } else {
        fila = fila.push(text(valor.to_string()).size(theme::BODY_SIZE + 1.0).color(theme::texto()));
    }
    if enfocado {
        fila = fila.push(container(Space::new(Length::Fixed(2.0), Length::Fixed(16.0))).style(theme::surface(theme::acento())));
    }
    container(fila)
        .padding([8, 10])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(theme::fondo())),
            border: iced::Border { color: if enfocado { theme::acento() } else { theme::borde() }, width: 1.0, radius: theme::RADIUS.into() },
            ..Default::default()
        })
        .into()
}

/// Carpetas recientes: las de los proyectos que ya existen, sin repetir, con `~` cuando cae en la carpeta personal.
fn recientes(app: &App, home: &std::path::Path) -> Vec<(String, String)> {
    // Los proyectos que ya hay, y si no hay ninguno, la carpeta de la terminal enfocada y la personal.
    let mut rutas: BTreeSet<String> = app.explicit.values().cloned().collect();
    if rutas.is_empty() {
        if let Some(c) = focus_context(app).1 {
            rutas.insert(c);
        }
        rutas.insert(home.display().to_string());
    }
    rutas.into_iter().take(RECIENTES).map(|r| (proyecto_nuevo::mostrar(std::path::Path::new(&r), home), r)).collect()
}

pub fn panel<'a>(app: &'a App, b: &proyecto_nuevo::Borrador) -> Element<'a, Message> {
    let home = std::path::PathBuf::from(home_dir());
    let nombre = button(column![text("Nombre").size(theme::SMALL_SIZE).color(theme::apagado()), campo(&b.nombre, !b.en_carpeta, "Nombre del proyecto")].spacing(4))
        .on_press(Message::NuevoProyectoFoco(false))
        .padding(0)
        .style(theme::flat);
    let carpeta_campo = campo(&b.carpeta, b.en_carpeta, "Carpeta donde trabajarán los agentes");
    let mut carpeta = column![text("Carpeta donde trabajarán los agentes").size(theme::SMALL_SIZE).color(theme::apagado()), carpeta_campo].spacing(4);
    // Lo que el campo de carpeta dice: el error de crear, o el aviso de la carpeta personal, siempre con texto.
    if let Some(e) = b.error.as_deref() {
        carpeta = carpeta.push(text(format!("Error · {e}")).size(theme::SMALL_SIZE).color(theme::fallido()));
    } else if let Ok(ruta) = proyecto_nuevo::validar(&b.carpeta, &home) {
        if proyecto_nuevo::es_personal(&ruta, &home) {
            carpeta = carpeta.push(text("Aviso · Es tu carpeta personal: los agentes podrán tocar todos tus archivos.").size(theme::SMALL_SIZE).color(theme::bloqueado()));
        }
    }
    let lista = recientes(app, &home);
    let chips = lista.into_iter().fold(row![text("Recientes").size(theme::SMALL_SIZE).color(theme::apagado())].spacing(8).align_y(iced::Alignment::Center), |fila, (etiqueta, ruta)| {
        fila.push(
            button(text(etiqueta).size(theme::SMALL_SIZE + 1.0).font(theme::MONO).color(theme::texto_suave()))
                .on_press(Message::NuevoProyectoCarpeta(ruta))
                .padding([4, 10])
                .style(|_, status| button::Style {
                    background: Some(iced::Background::Color(if matches!(status, button::Status::Hovered | button::Status::Pressed) { theme::hover() } else { iced::Color::TRANSPARENT })),
                    text_color: theme::texto_suave(),
                    border: iced::Border { color: theme::borde(), width: 1.0, radius: theme::RADIUS.into() },
                    ..Default::default()
                }),
        )
    });
    let ayuda = if b.en_carpeta { "Tab completa la ruta · Shift+Tab vuelve al nombre" } else { "Tab pasa a la carpeta" };
    let pie = row![
        text(ayuda).size(theme::SMALL_SIZE).color(theme::apagado()),
        Space::with_width(Length::Fill),
        text("Esc cancela").size(theme::SMALL_SIZE).color(theme::apagado()),
        button(text("Crear · Enter").size(theme::BODY_SIZE).color(CREAR_TEXTO)).on_press(Message::CrearProyecto).padding([6, 12]).style(|_, _| button::Style {
            background: Some(iced::Background::Color(theme::acento())),
            text_color: CREAR_TEXTO,
            border: iced::Border { radius: theme::RADIUS.into(), ..Default::default() },
            ..Default::default()
        }),
    ]
    .spacing(10)
    .align_y(iced::Alignment::Center);
    column![
        text("Nuevo proyecto").size(theme::TITLE_SIZE).color(theme::texto()),
        nombre,
        carpeta,
        chips,
        pie,
    ]
    .spacing(12)
    .padding(18)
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
        let (a, b) = (luminancia(theme::acento()), luminancia(CREAR_TEXTO));
        let r = (a.max(b) + 0.05) / (a.min(b) + 0.05);
        assert!(r >= 4.5, "Crear: {r:.2}:1");
    }
}
