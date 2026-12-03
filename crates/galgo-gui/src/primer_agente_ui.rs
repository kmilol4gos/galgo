//! Proyecto vacío: en vez de una terminal sola, «¿Quién va a trabajar en X?» con tres tarjetas (Claude, PI, Terminal),
//! solo las instaladas. Se elige con 1 2 3, con flechas y Enter, o con un clic. OpenCode queda en «+ Agregar».

use super::*;
use iced::widget::{button, column, container, row, text, Space};

/// Una tarjeta: lo que hace al elegirla.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eleccion {
    /// Un agente instalado (`claude` o `pi`), lanzado como «+ Agregar».
    Agente(&'static str),
    /// Una terminal sola, en la carpeta del proyecto.
    Terminal,
}

/// Las tarjetas que se ofrecen, en orden: Claude y PI solo si están instalados; Terminal siempre.
pub fn opciones(app: &App) -> Vec<(Eleccion, &'static str, &'static str)> {
    let mut v = Vec::new();
    if app.programas.iter().any(|p| p == "claude") {
        v.push((Eleccion::Agente("claude"), "Claude", "Puede repartir trabajo a los demás y proponer más agentes."));
    }
    if app.programas.iter().any(|p| p == "pi") {
        v.push((Eleccion::Agente("pi"), "PI", "Recibe tareas y responde."));
    }
    v.push((Eleccion::Terminal, "Terminal", "Solo una terminal."));
    v
}

/// La elección de la tarjeta `i` (de 0), si existe.
pub fn eleccion(app: &App, i: usize) -> Option<Eleccion> {
    opciones(app).get(i).map(|(e, _, _)| *e)
}

/// Clave del proyecto que pregunta quién trabaja: el recién creado mientras no tenga paneles vivos, y que no tenga otro
/// proyecto enfocado detrás. `None` en cualquier otro caso.
pub fn clave(app: &App) -> Option<String> {
    let key = app.proyecto_nuevo.clone()?;
    if app.nuevo_proyecto.is_some() {
        return None;
    }
    let hay_paneles = app.panes.iter().any(|p| p.workspace.as_deref() == Some(key.as_str()) && p.status != Status::Exited);
    if hay_paneles {
        return None;
    }
    let enfocado_otro = app.selected.and_then(|id| app.panes.iter().find(|p| p.id == id)).is_some_and(|p| p.workspace.as_deref() != Some(key.as_str()));
    if enfocado_otro { None } else { Some(key) }
}

pub fn panel<'a>(app: &'a App, key: &str) -> Element<'a, Message> {
    let ops = opciones(app);
    let mut tarjetas = row![].spacing(12).width(Length::Fill);
    for (i, (_, titulo, desc)) in ops.iter().enumerate() {
        let elegida = i == app.primer_sel.min(ops.len().saturating_sub(1));
        let tecla = text(format!("{}", i + 1)).size(theme::SMALL_SIZE).color(theme::apagado());
        let cuerpo = column![
            row![container(tecla).padding([1, 6]).style(theme::surface(theme::borde())), text(titulo.to_string()).size(theme::TITLE_SIZE).color(theme::texto())].spacing(8).align_y(iced::Alignment::Center),
            text(desc.to_string()).size(theme::SMALL_SIZE + 1.0).color(theme::texto_suave()),
        ]
        .spacing(8);
        let tarjeta = button(cuerpo)
            .on_press(Message::PrimerAgenteElegir(i))
            .padding(16)
            .width(Length::Fill)
            .style(move |_, status| {
                let borde = if elegida { theme::acento() } else { theme::borde() };
                let fondo = match status {
                    button::Status::Hovered | button::Status::Pressed => theme::hover(),
                    _ => theme::fondo(),
                };
                button::Style {
                    background: Some(iced::Background::Color(fondo)),
                    text_color: theme::texto(),
                    border: iced::Border { color: borde, width: if elegida { 2.0 } else { 1.0 }, radius: theme::RADIUS_PANEL.into() },
                    ..Default::default()
                }
            });
        tarjetas = tarjetas.push(tarjeta);
    }
    let nombre = proyecto::activa(app).unwrap_or_else(|| key.to_string());
    let carpeta = app.proyecto_nuevo_carpeta.as_deref().map(|c| proyecto_nuevo::mostrar(std::path::Path::new(c), std::path::Path::new(&home_dir()))).unwrap_or_default();
    let cancelar = button(text("Cancelar · Esc").size(theme::SMALL_SIZE + 1.0).color(theme::texto()))
        .on_press(Message::CancelarPrimerAgente)
        .padding([6, 12])
        .style(|_, _| button::Style { background: Some(iced::Background::Color(theme::lateral())), text_color: theme::texto(), border: iced::Border { color: theme::borde(), width: 1.0, radius: theme::RADIUS.into() }, ..Default::default() });
    let pie = row![
        text("1 2 3 o ↑ ↓ y Enter · clic para elegir · OpenCode está en «+ Agregar»").size(theme::SMALL_SIZE).color(theme::apagado()),
        Space::with_width(Length::Fill),
        text(carpeta).size(theme::SMALL_SIZE).color(theme::apagado()),
        cancelar,
    ]
    .spacing(12)
    .align_y(iced::Alignment::Center);
    container(
        column![
            text(format!("¿Quién va a trabajar en «{nombre}»?")).size(theme::TITLE_SIZE + 2.0).color(theme::texto()),
            tarjetas,
            pie,
        ]
        .spacing(18)
        .max_width(760.0),
    )
    .padding(28)
    .width(Length::Fill)
    .height(Length::Fill)
    .align_x(iced::alignment::Horizontal::Center)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_se_ofrecen_los_instalados_y_terminal_siempre() {
        let mut app = App::default();
        assert_eq!(opciones(&app).iter().map(|o| o.1).collect::<Vec<_>>(), vec!["Terminal"], "sin agentes, solo terminal");
        app.programas = vec!["pi".into(), "claude".into()];
        assert_eq!(opciones(&app).iter().map(|o| o.1).collect::<Vec<_>>(), vec!["Claude", "PI", "Terminal"]);
        assert_eq!(eleccion(&app, 0), Some(Eleccion::Agente("claude")), "el clic en la primera tarjeta es Claude");
        assert_eq!(eleccion(&app, 2), Some(Eleccion::Terminal));
        assert_eq!(eleccion(&app, 3), None, "no hay una cuarta tarjeta");
    }

    #[test]
    fn el_proyecto_recien_creado_pregunta_hasta_que_tenga_un_panel() {
        let mut app = App::default();
        app.explicit.insert("prueba".into(), "/tmp".into());
        assert_eq!(clave(&app), None, "sin proyecto nuevo, nada que preguntar");
        app.proyecto_nuevo = Some("prueba".into());
        assert_eq!(clave(&app).as_deref(), Some("prueba"));
        let mut p = crate::tests::pane_info(1, "shell", Status::Idle);
        p.workspace = Some("prueba".into());
        app.panes.push(p);
        assert_eq!(clave(&app), None, "con un panel vivo ya no pregunta");
    }
}
