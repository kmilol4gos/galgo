//! El diálogo de proyecto nuevo: nombre y carpeta a la vista, editables por teclado. La carpeta avisa si es la personal y
//! marca el error en su campo. Las carpetas recientes son las de los proyectos que ya hay. Lógica en `proyecto_nuevo`.

use super::*;
use iced::widget::{button, column, container, row, text, Space};
use std::collections::BTreeSet;

/// Hasta cuántas carpetas recientes se ofrecen como botones.
const RECIENTES: usize = 4;

fn campo<'a>(valor: &str, enfocado: bool, placeholder: &str) -> Element<'a, Message> {
    let vacio = valor.is_empty();
    let mut fila = row![].spacing(1).align_y(iced::Alignment::Center);
    if vacio {
        fila = fila.push(text(placeholder.to_string()).size(theme::BODY_SIZE + 1.0).color(theme::MUTED));
    } else {
        fila = fila.push(text(valor.to_string()).size(theme::BODY_SIZE + 1.0).color(theme::TEXT));
    }
    if enfocado {
        fila = fila.push(container(Space::new(Length::Fixed(2.0), Length::Fixed(16.0))).style(theme::surface(theme::ACCENT)));
    }
    container(fila)
        .padding([8, 10])
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(theme::BG)),
            border: iced::Border { color: if enfocado { theme::ACCENT } else { theme::BORDER }, width: 1.0, radius: theme::RADIUS.into() },
            ..Default::default()
        })
        .into()
}

/// Carpetas recientes: las de los proyectos que ya existen, sin repetir, con `~` cuando cae en la carpeta personal.
fn recientes(app: &App, home: &std::path::Path) -> Vec<(String, String)> {
    let rutas: BTreeSet<String> = app.explicit.values().cloned().collect();
    rutas.into_iter().take(RECIENTES).map(|r| (proyecto_nuevo::mostrar(std::path::Path::new(&r), home), r)).collect()
}

pub fn panel<'a>(app: &'a App, b: &proyecto_nuevo::Borrador) -> Element<'a, Message> {
    let home = std::path::PathBuf::from(home_dir());
    let nombre = button(column![text("Nombre").size(theme::SMALL_SIZE).color(theme::MUTED), campo(&b.nombre, !b.en_carpeta, "Nombre del proyecto")].spacing(4))
        .on_press(Message::NuevoProyectoFoco(false))
        .padding(0)
        .style(theme::flat);
    let carpeta_campo = campo(&b.carpeta, b.en_carpeta, "Carpeta donde trabajarán los agentes");
    let mut carpeta = column![text("Carpeta donde trabajarán los agentes").size(theme::SMALL_SIZE).color(theme::MUTED), carpeta_campo].spacing(4);
    // Lo que el campo de carpeta dice: el error de crear, o el aviso de la carpeta personal, siempre con texto.
    if let Some(e) = b.error.as_deref() {
        carpeta = carpeta.push(text(format!("✕ {e}")).size(theme::SMALL_SIZE).color(theme::FAILED));
    } else if let Ok(ruta) = proyecto_nuevo::validar(&b.carpeta, &home) {
        if proyecto_nuevo::es_personal(&ruta, &home) {
            carpeta = carpeta.push(text("⚠ Es tu carpeta personal: los agentes podrán tocar todos tus archivos.").size(theme::SMALL_SIZE).color(theme::BLOCKED));
        }
    }
    let chips = recientes(app, &home).into_iter().fold(row![text("Recientes").size(theme::SMALL_SIZE).color(theme::MUTED)].spacing(8).align_y(iced::Alignment::Center), |fila, (etiqueta, ruta)| {
        fila.push(button(text(etiqueta).size(theme::SMALL_SIZE).color(theme::TEXT_SOFT)).on_press(Message::NuevoProyectoCarpeta(ruta)).padding([4, 8]).style(theme::row(false)))
    });
    let ayuda = if b.en_carpeta { "Tab completa la ruta · Shift+Tab vuelve al nombre" } else { "Tab pasa a la carpeta" };
    let pie = row![
        text(ayuda).size(theme::SMALL_SIZE).color(theme::MUTED),
        Space::with_width(Length::Fill),
        text("Esc cancela").size(theme::SMALL_SIZE).color(theme::MUTED),
        theme::btn_primary(text("Crear · Enter").size(theme::BODY_SIZE)).on_press(Message::CrearProyecto).padding([6, 12]),
    ]
    .spacing(10)
    .align_y(iced::Alignment::Center);
    column![
        text("Nuevo proyecto").size(theme::TITLE_SIZE).color(theme::TEXT),
        nombre,
        carpeta,
        chips,
        pie,
    ]
    .spacing(12)
    .padding(18)
    .into()
}
