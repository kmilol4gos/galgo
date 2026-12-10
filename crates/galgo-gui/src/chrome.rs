//! Marco de la ventana: barra lateral, barra de pestañas, barra de estado, bienvenida y capas flotantes (paleta,
//! lanzador, nuevo workspace, formulario). El terminal ocupa todo lo demás, sin márgenes de adorno.
//!
//! Geometría (ver `terminal_area`): barra lateral de `SIDEBAR_W` a la izquierda, pestañas de `TABS_H` arriba y estado
//! de `STATUS_H` abajo. Nada que aparezca o desaparezca (errores, uso, confirmaciones) cambia esa geometría: todo eso
//! vive en la barra de estado, así el terminal no salta de tamaño.

use super::*;
use iced::widget::{button, column, container, lazy, mouse_area, opaque, pick_list, progress_bar, row, scrollable, stack, text, text_input, tooltip, Space};
use iced::{Alignment, Background, Border};

/// Punto de estado dibujado (no un glifo de fuente): un círculo de `size` px.
pub fn dot<'a>(color: Color, size: f32) -> Element<'a, Message> {
    container(Space::new(Length::Fixed(size), Length::Fixed(size)))
        .style(move |_| container::Style {
            background: Some(Background::Color(color)),
            border: Border { radius: (size / 2.0).into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

/// Icono de maximizar: una ventana con la franja de su barra de título marcada (no depende de la fuente).
fn maximize_icon<'a>() -> Element<'a, Message> {
    let barra = container(Space::new(Length::Fill, Length::Fixed(2.0))).style(theme::surface(theme::apagado()));
    container(column![barra, Space::with_height(Length::Fill)])
        .width(Length::Fixed(15.0))
        .height(Length::Fixed(12.0))
        .style(|_| container::Style { border: Border { color: theme::apagado(), width: 1.0, radius: 2.0.into() }, ..Default::default() })
        .into()
}

/// Icono de split dibujado con cajas: un rectángulo con su divisor vertical (`vertical`) u horizontal.
fn split_icon<'a>(vertical: bool) -> Element<'a, Message> {
    let line = container(Space::new(
        if vertical { Length::Fixed(1.0) } else { Length::Fill },
        if vertical { Length::Fill } else { Length::Fixed(1.0) },
    ))
    .style(theme::surface(theme::apagado()));
    let inner: Element<'a, Message> = if vertical {
        row![Space::with_width(Length::Fill), line, Space::with_width(Length::Fill)].into()
    } else {
        column![Space::with_height(Length::Fill), line, Space::with_height(Length::Fill)].into()
    };
    container(inner)
        .width(Length::Fixed(15.0))
        .height(Length::Fixed(12.0))
        .style(|_| container::Style { border: Border { color: theme::apagado(), width: 1.0, radius: 2.0.into() }, ..Default::default() })
        .into()
}

/// Botón de icono de la barra de pestañas, con su explicación al pasar el puntero.
fn icon_button<'a>(icon: Element<'a, Message>, tip: &'a str, message: Message) -> Element<'a, Message> {
    let b = theme::btn(container(icon).center_x(Length::Fixed(28.0)).center_y(Length::Fixed(26.0))).padding(0).on_press(message);
    tooltip(b, container(text(tip).size(theme::SMALL_SIZE)).padding([4, 8]).style(theme::overlay), tooltip::Position::Bottom).into()
}

/// Ruta con `~` en lugar del directorio de inicio.
pub fn tilde(path: &str) -> String {
    let home = home_dir();
    match path.strip_prefix(home.as_str()) {
        Some(rest) if home.len() > 1 && (rest.is_empty() || rest.starts_with('/')) => format!("~{rest}"),
        _ => path.to_string(),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Barra lateral
// ---------------------------------------------------------------------------------------------------------------

/// Etiqueta corta de la insignia de atención, para la columna derecha de una fila.

/// Cabecera de sección en minúsculas, como Rex («machines», «agents»), con un texto opcional a la derecha.
fn lower_section(label: &str, right: Option<&str>) -> Element<'static, Message> {
    let mut r = row![text(label.to_string()).size(theme::SMALL_SIZE + 1.0).color(theme::apagado())].align_y(Alignment::Center);
    if let Some(t) = right {
        r = r.push(Space::with_width(Length::Fill)).push(text(t.to_string()).size(theme::SMALL_SIZE).color(theme::apagado()));
    }
    container(r).padding(iced::Padding { top: 14.0, bottom: 6.0, left: 10.0, right: 10.0 }).into()
}

/// Estado más urgente de un grupo de paneles (el que decide el punto del proyecto).
fn worst(panes: &[&PaneInfo]) -> Status {
    panes.iter().map(|p| p.status).min_by_key(|s| sidebar::priority(*s)).unwrap_or(Status::Idle)
}

/// Fila de un agente en «agents»: punto de estado, nombre, título de la tarea debajo y proveedor·modelo a la derecha.
/// Texto del lado derecho de una fila de agente: la insignia de atención si la hay (M1), o proveedor·modelo.
pub fn agent_side(app: &App, pane: &PaneInfo) -> (String, Color) {
    if let Some(b) = attention::badge(pane, app.attention.is_unread(pane.id)) {
        let (label, color) = match b {
            attention::Badge::Blocked => ("necesita decisión", theme::bloqueado()),
            attention::Badge::DoneUnread => ("sin leer", theme::hecho()),
            attention::Badge::Orphan => ("sin confirmar", theme::fallido()),
        };
        return (label.to_string(), color);
    }
    let provider = sidebar::provider(pane);
    let who = match sidebar::model(pane) {
        Some(m) => format!("{provider} · {m}"),
        None => provider,
    };
    (who, theme::apagado())
}

/// Color del punto de estado de un proyecto: te necesita > trabajando > terminado. Sin punto si nada corre ni espera.
fn punto_de_proyecto(project: &sidebar::Project<'_>) -> Option<iced::Color> {
    let paneles: Vec<&PaneInfo> = project.workspaces.iter().flat_map(|w| w.panes.iter()).copied().collect();
    if paneles.iter().any(|p| p.status == Status::Blocked) {
        Some(theme::status_color(Status::Blocked))
    } else if paneles.iter().any(|p| p.status == Status::Working) {
        Some(theme::status_color(Status::Working))
    } else if paneles.iter().any(|p| p.status == Status::Done) {
        Some(theme::status_color(Status::Done))
    } else {
        None
    }
}

/// Riel de proyectos (56 px): una tecla por proyecto con su punto de estado, «+» para uno nuevo y, abajo, la cuota más
/// alta con su detalle al pasar el puntero. Al pasar sobre una tecla: su nombre (tooltip) y una × para cerrarlo;
/// clic derecho abre el menú «Cerrar proyecto». Sin lista de agentes: viven en la fila de su proyecto.
fn rail_view(app: &App) -> Element<'_, Message> {
    let seleccionado = app.selected.and_then(|id| app.panes.iter().find(|p| p.id == id)).and_then(|p| p.workspace.as_deref()).and_then(|w| w.split('/').next()).map(str::to_string);
    let mut col = column![].spacing(8).align_x(Alignment::Center);
    for project in sidebar::tree(&app.panes) {
        let inicial = project.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        let primero = project.workspaces.first().and_then(|w| w.panes.first()).map(|p| p.id);
        let activo = seleccionado.as_deref() == Some(project.name.as_str());
        let punto: Element<'_, Message> = match punto_de_proyecto(&project) {
            Some(c) => dot(c, 6.0),
            None => Space::with_height(6).into(),
        };
        let celda = column![text(inicial).size(theme::BODY_SIZE).color(theme::texto()), punto].spacing(3).align_x(Alignment::Center);
        let tile = container(celda)
            .width(Length::Fixed(38.0))
            .height(Length::Fixed(38.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| container::Style {
                background: if activo { Some(Background::Color(theme::elevada())) } else { None },
                border: Border { color: if activo { theme::acento() } else { Color::TRANSPARENT }, width: 1.5, radius: theme::RADIUS.into() },
                ..Default::default()
            });
        let mut b = theme::btn(tile).padding(0).style(|_, _| button::Style { background: None, text_color: theme::texto(), ..Default::default() });
        if let Some(id) = primero {
            b = b.on_press(Message::Select(id));
        }
        // La × aparece solo con el puntero encima de la tecla; cerrar pasa por la confirmación de siempre.
        let sobre = app.riel_pasa.as_deref() == Some(project.name.as_str());
        let cruz: Element<'_, Message> = if sobre {
            container(mouse_area(text("×").size(theme::SMALL_SIZE + 2.0).color(theme::texto_suave())).on_press(Message::CloseWorkspace(project.name.clone())))
                .width(Length::Fixed(38.0))
                .height(Length::Fixed(38.0))
                .align_x(Alignment::End)
                .align_y(Alignment::Start)
                .padding([2, 4])
                .into()
        } else {
            Space::new(Length::Fixed(38.0), Length::Fixed(38.0)).into()
        };
        let nombre = project.name.clone();
        let celda = mouse_area(stack![b, cruz])
            .on_enter(Message::RielPasa(Some(nombre.clone())))
            .on_exit(Message::RielPasa(None))
            .on_right_press(Message::RielMenu(Some(nombre.clone())));
        col = col.push(tooltip(celda, container(text(nombre)).padding([4, 8]).style(theme::overlay), tooltip::Position::Right));
    }
    col = col.push(Space::with_height(4));
    let nuevo = theme::btn(container(text("+").size(theme::BODY_SIZE + 2.0).color(theme::texto_suave())).width(Length::Fixed(38.0)).height(Length::Fixed(30.0)).align_x(Alignment::Center).align_y(Alignment::Center))
        .padding(0)
        .style(|_, _| button::Style { background: None, text_color: theme::texto(), ..Default::default() })
        .on_press(Message::AbrirNuevoProyecto);
    col = col.push(nuevo);
    // Cuota: la más alta de las ventanas (5 h / 7 d), con el detalle en el pasaje del puntero.
    let ahora = now_secs();
    let filas: Vec<usage::LimitRow> = app.limits.iter().flat_map(|l| usage::limit_rows(l, ahora)).collect();
    let pie: Element<'_, Message> = match filas.iter().map(|r| r.pct).fold(None, |m: Option<f32>, v| Some(m.map_or(v, |m| m.max(v)))) {
        Some(max) => {
            let detalle = filas.iter().map(|r| format!("{} {:.0}%", r.label, r.pct)).collect::<Vec<_>>().join(" · ");
            let txt = text(format!("{max:.0}%")).size(theme::SMALL_SIZE).color(theme::apagado());
            tooltip(txt, container(text(detalle).size(theme::SMALL_SIZE)).padding([4, 8]).style(theme::overlay), tooltip::Position::Right).into()
        }
        None => Space::with_height(0).into(),
    };
    let cuerpo = column![
        scrollable(container(col).padding([8, 0]).width(Length::Fill)).height(Length::Fill),
        container(pie).width(Length::Fill).align_x(Alignment::Center).padding([6, 0]),
    ];
    let tarjeta = container(cuerpo)
        .width(Length::Fixed(RAIL_W - 1.0))
        .height(Length::Fill)
        .clip(true)
        .style(theme::card(theme::lateral()));
    tarjeta.into()
}

/// Menú del clic derecho en una tecla del riel: cerrar el proyecto (con su confirmación). Esc o clic fuera lo cierran.
pub fn riel_menu_panel(nombre: &str) -> Element<'_, Message> {
    let etiqueta = format!("Cerrar proyecto «{}»", sidebar::recortar(nombre, 24));
    let elegir = theme::btn(container(text(etiqueta).size(theme::BODY_SIZE).color(theme::texto())).padding([6, 8]).width(Length::Fill))
        .padding(0)
        .width(Length::Fill)
        .on_press(Message::RielCerrar(nombre.to_string()));
    container(column![elegir, text("Esc cancela").size(theme::SMALL_SIZE).color(theme::apagado())].spacing(8)).padding(8).into()
}


/// Carpeta bajo el nombre del proyecto: la ruta con ~ si cabe; si es larga, «~/…/carpeta» (solo la final).
pub fn carpeta_de_proyecto(cwd: &str) -> String {
    let corta = tilde(cwd);
    if corta.chars().count() <= 26 {
        return corta;
    }
    let final_ = cwd.trim_end_matches('/').rsplit('/').next().unwrap_or(cwd);
    format!("~/…/{final_}")
}

/// Nombre del programa tal como se lee (maqueta): nunca se parte ni se achica.
pub fn programa_visible(provider: &str) -> &str {
    match provider {
        "claude" => "Claude",
        "pi" => "PI",
        "opencode" => "OpenCode",
        "codex" => "Codex",
        "shell" => "Terminal",
        otro => otro,
    }
}

/// Nombre de una pestaña: el del agente si el panel enfocado lo es; si no, su etiqueta de siempre.
pub fn nombre_de_pestana(p: &PaneInfo, rol: Option<&str>) -> String {
    if p.agent {
        p.name.clone()
    } else if sidebar::provider(p) == "shell" {
        // Una terminal se nombra «terminal» con su nombre, no por el programa del shell («zsh · proyecto»).
        format!("terminal · {}", p.name)
    } else {
        crate::etiqueta_pestana(p, rol)
    }
}

/// Entra en AGENTES de la barra lateral: los agentes y las terminales (shells), que también son paneles del equipo.
pub fn es_en_agentes(p: &PaneInfo) -> bool {
    p.agent || sidebar::provider(p) == "shell"
}

/// Borde de una tarjeta de proyecto: el seleccionado sale del acento del tema/ajuste (no del ámbar de «espera»).
pub fn borde_de_proyecto(activo: bool) -> Color {
    if activo { theme::acento() } else { theme::borde() }
}

/// La línea de vistazo de un proyecto: «trabajan: a, b · vuelta 12/30 · 3 tareas · te necesita · ⎇ main ●».
pub fn linea_de_proyecto(trabajando: &[String], vuelta: Option<(u32, u32)>, tareas: usize, necesita: bool, git: Option<&str>) -> String {
    let mut partes: Vec<String> = Vec::new();
    if necesita {
        partes.push("te necesita".into());
    }
    partes.push(if trabajando.is_empty() { "nadie trabaja".into() } else { format!("trabajan: {}", trabajando.join(", ")) });
    if let Some((v, l)) = vuelta {
        partes.push(format!("vuelta {v}/{l}"));
    }
    if tareas > 0 {
        partes.push(format!("{tareas} tarea{}", if tareas == 1 { "" } else { "s" }));
    }
    if let Some(g) = git {
        partes.push(g.to_string());
    }
    partes.join(" · ")
}

/// Cabecera del grupo «Terminados»: su cuenta y «Limpiar», que quita de la barra los paneles cerrados (un clic).
fn cabecera_terminados(n: usize) -> Element<'static, Message> {
    let limpiar = theme::btn(text("Limpiar").size(theme::SMALL_SIZE).color(theme::texto_suave())).padding([2, 8]).on_press(Message::LimpiarTerminados);
    container(row![text(format!("Terminados · {n}")).size(theme::SMALL_SIZE + 1.0).color(theme::apagado()), Space::with_width(Length::Fill), limpiar].align_y(Alignment::Center))
        .padding(iced::Padding { top: 14.0, bottom: 6.0, left: 10.0, right: 10.0 })
        .into()
}

/// Los paneles cerrados de la barra: lo que «Limpiar» quita.
pub fn ids_terminados(panes: &[PaneInfo]) -> Vec<u32> {
    agentes_vivos_y_cerrados(panes).1.iter().map(|p| p.id).collect()
}

/// Los agentes de la barra partidos en vivos (por prioridad) y cerrados (por prioridad, al final). Los cerrados no
/// cuentan en «AGENTES · N» ni empujan a los vivos.
pub fn agentes_vivos_y_cerrados(panes: &[PaneInfo]) -> (Vec<&PaneInfo>, Vec<&PaneInfo>) {
    let todos: Vec<&PaneInfo> = sidebar::agents_sorted(panes).into_iter().filter(|p| es_en_agentes(p)).collect();
    todos.into_iter().partition(|p| p.status != Status::Exited)
}

/// Tarjeta de un agente: anillo de estado alrededor de la insignia, nombre (recortado con «…»), programa entero,
/// estado en palabras con su color, chip de proyecto y, si hay, una línea: «espera a X» o la tarea.
fn agent_row<'a>(app: &'a App, pane: &'a PaneInfo) -> Element<'a, Message> {
    let selected = app.selected == Some(pane.id);
    let provider = sidebar::provider(pane);
    // Un cerrado se atenúa: su anillo en el tono apagado, no en el rojo de error.
    let color = if pane.status == Status::Exited { theme::apagado() } else { theme::status_color(pane.status) };
    let bloqueado = pane.status == Status::Blocked;
    // Chip: el proyecto del workspace; si el panel no está en un workspace, la carpeta en la que corre.
    let proyecto = pane
        .workspace
        .as_deref()
        .and_then(|w| w.split('/').next())
        .map(str::to_string)
        .or_else(|| pane.cwd.as_deref().and_then(|c| c.rsplit('/').next()).map(str::to_string))
        .unwrap_or_default();
    let tarea = pane.titulo_osc.clone().or_else(|| pane.title.clone()).unwrap_or_default();
    let linea = match pane.waiting_on.as_deref() {
        Some(quien) => Some(format!("espera a {quien}")),
        None => Some(sidebar::recortar(tarea.trim(), 36)).filter(|t| !t.is_empty()),
    };
    // Anillo de estado: la insignia dentro de un círculo del color del estado.
    let anillo = container(badge(&provider))
        .width(Length::Fixed(26.0))
        .height(Length::Fixed(26.0))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            border: Border { color, width: 2.0, radius: 13.0.into() },
            ..Default::default()
        });
    let fila_1 = row![
        anillo,
        text(sidebar::recortar(&pane.name, 18))
            .size(theme::BODY_SIZE)
            .color(if selected { theme::texto() } else { theme::texto_suave() })
            .wrapping(iced::widget::text::Wrapping::None)
            .width(Length::Fill),
        text(programa_visible(&provider).to_string()).size(theme::SMALL_SIZE).color(theme::apagado()).wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let mut fila_2 = row![text(estado_palabras(pane.status)).size(theme::SMALL_SIZE).color(color).wrapping(iced::widget::text::Wrapping::None)]
    .spacing(8)
    .align_y(Alignment::Center);
    if !proyecto.is_empty() {
        fila_2 = fila_2.push(container(text(proyecto).size(10).color(theme::texto_suave()).wrapping(iced::widget::text::Wrapping::None)).padding([1, 6]).style(theme::card(theme::superficie())));
    }
    let mut cuerpo = column![fila_1, fila_2].spacing(4);
    if let Some(l) = linea {
        cuerpo = cuerpo.push(text(l).size(theme::SMALL_SIZE).color(theme::apagado()).wrapping(iced::widget::text::Wrapping::None));
    }
    // Resalte de 2 s de los agentes que acaba de crear un equipo: borde ámbar mientras dura.
    let nuevo = app.resaltes_equipo.as_ref().is_some_and(|(ids, _)| ids.contains(&pane.id));
    let fondo = if selected { theme::seleccion() } else { theme::superficie() };
    let borde = if nuevo || bloqueado { theme::bloqueado() } else { theme::borde() };
    let tarjeta = container(cuerpo)
        .width(Length::Fill)
        .padding([7, 10])
        .clip(true)
        .style(move |_| container::Style {
            background: Some(fondo.into()),
            text_color: Some(theme::texto()),
            border: Border { color: borde, width: if nuevo || bloqueado { 1.5 } else { 1.0 }, radius: 12.0.into() },
            ..Default::default()
        });
    theme::btn(tarjeta)
        .padding(0)
        .width(Length::Fill)
        .style(|_, _| button::Style { background: None, text_color: theme::texto(), ..Default::default() })
        .on_press(Message::Select(pane.id))
        .into()
}

/// La línea de vistazo de un proyecto (quién trabaja, vuelta, tareas, si te necesita, rama) y si alguien te necesita.
/// La usan la barra, el riel desplegable y el panorama.
pub fn vistazo_de(app: &App, project: &sidebar::Project<'_>) -> (String, bool) {
    let necesita = project.workspaces.iter().flat_map(|w| w.panes.iter()).any(|p| p.status == Status::Blocked);
    // Una línea de vistazo (paso 3): quién trabaja, vuelta del jefe, tareas abiertas, si te necesita; y la rama de git.
    let trabajando: Vec<String> = project.workspaces.iter().flat_map(|w| w.panes.iter()).filter(|p| p.status == Status::Working).map(|p| p.name.clone()).collect();
    let nombres: Vec<&str> = project.workspaces.iter().flat_map(|w| w.panes.iter()).map(|p| p.name.as_str()).collect();
    let tareas = app.tareas.iter().filter(|t| t.status.abierta() && (nombres.contains(&t.from.as_str()) || nombres.contains(&t.to.as_str()))).count();
    let vuelta = app
        .vueltas
        .iter()
        .find(|v| v.jefe.is_some() && (v.en_pausa || v.vuelta > 0) && v.workspace.as_deref().and_then(|w| w.split('/').next()) == Some(project.name.as_str()))
        .map(|v| (v.vuelta, v.limite));
    let cwd_completo = project.workspaces.first().and_then(|w| w.panes.first()).and_then(|p| p.cwd.clone()).unwrap_or_default();
    let git = app.git.get(&cwd_completo).cloned().flatten().map(|e| git_estado::etiqueta(&e));
    (linea_de_proyecto(&trabajando, vuelta, tareas, necesita, git.as_deref()), necesita)
}

fn sidebar_list(app: &App) -> Element<'_, Message> {
    let mut list = column![].spacing(2);
    let seleccionado = app.selected.and_then(|id| app.panes.iter().find(|p| p.id == id)).and_then(|p| p.workspace.as_deref()).and_then(|w| w.split('/').next()).map(str::to_string);
    // PROYECTOS: nombre, carpeta, número de agentes y punto ámbar si alguno te necesita.
    list = list.push(lower_section("PROYECTOS", None));
    for project in sidebar::tree(&app.panes) {
        let agentes = project.workspaces.iter().map(|w| w.panes.len()).sum::<usize>();
        let necesita = project.workspaces.iter().flat_map(|w| w.panes.iter()).any(|p| p.status == Status::Blocked);
        let carpeta = project
            .workspaces
            .first()
            .and_then(|w| w.panes.first())
            .and_then(|p| p.cwd.as_deref())
            .map(|c| carpeta_de_proyecto(c))
            .unwrap_or_default();
        let primero = project.workspaces.first().and_then(|w| w.panes.first()).map(|p| p.id);
        let activo = seleccionado.as_deref() == Some(project.name.as_str());
        let (linea, _) = vistazo_de(app, &project);
        let mut numero = row![].spacing(6).align_y(Alignment::Center);
        if necesita {
            numero = numero.push(dot(theme::bloqueado(), 7.0));
        }
        numero = numero.push(text(agentes.to_string()).size(theme::SMALL_SIZE).color(theme::apagado()));
        // La × de la tarjeta: visible siempre (no solo al pasar el puntero). Cierra el proyecto con su confirmación.
        let cerrar = mouse_area(text("×").size(theme::SMALL_SIZE + 3.0).color(theme::texto_suave())).on_press(Message::CloseWorkspace(project.name.clone()));
        let fila = row![
            column![
                text(sidebar::recortar(&project.name, 22)).size(theme::BODY_SIZE).color(theme::texto()).wrapping(iced::widget::text::Wrapping::None),
                text(sidebar::recortar(&carpeta, 26)).size(theme::SMALL_SIZE).color(theme::apagado()).font(theme::MONO).wrapping(iced::widget::text::Wrapping::None),
                text(sidebar::recortar(&linea, 40)).size(theme::SMALL_SIZE).color(if necesita { theme::bloqueado() } else { theme::texto_suave() }).wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(1)
            .width(Length::Fill),
            numero,
            cerrar,
        ]
        .align_y(Alignment::Center)
        .spacing(6);
        let tarjeta = container(fila)
            .width(Length::Fill)
            .padding([7, 10])
            .clip(true)
            .style(move |_| container::Style {
                background: Some((if activo { theme::seleccion() } else { theme::lateral() }).into()),
                border: Border { color: borde_de_proyecto(activo), width: 1.0, radius: 12.0.into() },
                text_color: Some(theme::texto()),
                ..Default::default()
            });
        let mut item = theme::btn(tarjeta).padding(0).width(Length::Fill).style(|_, _| button::Style { background: None, text_color: theme::texto(), ..Default::default() });
        if let Some(id) = primero {
            item = item.on_press(Message::Select(id));
        }
        list = list.push(item);
    }
    // AGENTES: los de todos los proyectos, por prioridad. Programa real, estado en palabras, tarea y «espera a X».
    if app.panes.iter().any(es_en_agentes) {
        let (vivos, cerrados) = agentes_vivos_y_cerrados(&app.panes);
        let pendientes = vivos.iter().filter(|p| p.status == Status::Blocked).count();
        list = list.push(lower_section(&format!("AGENTES · {}", vivos.len()), Some("por prioridad")));
        for pane in vivos {
            list = list.push(agent_row(app, pane));
        }
        if !cerrados.is_empty() {
            list = list.push(cabecera_terminados(cerrados.len()));
            for pane in cerrados {
                list = list.push(agent_row(app, pane));
            }
        }
        // «Atender» abre «Quién me necesita» (⌘⇧J): ahí se resuelve lo pendiente.
        let texto = if pendientes == 0 { "Atender  ⌘⇧J".to_string() } else { format!("Atender ({pendientes})  ⌘⇧J") };
        list = list.push(container(theme::btn(text(texto).size(theme::SMALL_SIZE).color(theme::texto())).padding([6, 10]).on_press(Message::OpenQuien)).padding([6, 4]));
    }
    container(list).padding([0, 6]).into()
}

/// Insignia del programa real: la letra o símbolo de su agente, en el color de su marca.
fn badge(provider: &str) -> Element<'static, Message> {
    let (glifo, color) = match provider {
        "claude" => ("C", theme::MARCA_CLAUDE),
        "pi" => ("π", theme::MARCA_PI),
        "opencode" => (">_", theme::MARCA_OPENCODE),
        _ => ("·", theme::apagado()),
    };
    container(text(glifo).size(theme::SMALL_SIZE).color(theme::SOBRE_MARCA).wrapping(iced::widget::text::Wrapping::None))
        .width(Length::Fixed(18.0))
        .height(Length::Fixed(18.0))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(color.into()),
            border: Border { radius: 9.0.into(), ..Default::default() },
            ..Default::default()
        })
        .into()
}

/// Estado en palabras, como lo lee la persona.
fn estado_palabras(status: Status) -> &'static str {
    match status {
        Status::Blocked => "te necesita",
        Status::Working => "trabajando",
        Status::Idle => "libre",
        Status::Done => "terminado",
        Status::Failed => "falló",
        Status::Exited => "cerrado",
    }
}

/// Pie de la barra lateral: cuotas por agente, compactas (etiqueta, barra fina, porcentaje y reinicio).
fn limits_footer(app: &App) -> Element<'_, Message> {
    let now = now_secs();
    let mut col = column![].spacing(4);
    if app.limits.is_empty() {
        if let Some(e) = &app.limits_error {
            col = col.push(text(format!("cuotas no disponibles: {e}")).size(10).color(theme::apagado()));
        }
    }
    for l in &app.limits {
        col = col.push(text(l.agent.clone()).size(theme::SMALL_SIZE).color(theme::texto_suave()));
        for r in usage::limit_rows(l, now) {
            let color = if r.pct >= 90.0 { theme::fallido() } else if r.pct >= 70.0 { theme::bloqueado() } else { theme::acento() };
            let bar = row![
                text(r.label).size(10).color(theme::apagado()).width(26),
                progress_bar(0.0..=100.0, r.pct).height(4).style(move |_| progress_bar::Style {
                    background: Background::Color(theme::borde()),
                    bar: Background::Color(color),
                    border: Border { radius: 2.0.into(), ..Default::default() },
                }),
                text(format!("{:.0}%", r.pct)).size(10).color(theme::apagado()).width(30).align_x(iced::alignment::Horizontal::Right),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            col = col.push(bar).push(text(r.detail).size(10).color(theme::apagado()));
        }
    }
    column![theme::rule(false), container(col).padding([10, 14])].into()
}

/// Hora local HH:MM, sin dependencias de fecha: `localtime_r` de libc.
pub fn clock_hm() -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as libc::time_t).unwrap_or(0);
    // SAFETY: `tm` es un registro de salida de `localtime_r`, que lo rellena por completo.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&now, &mut tm) };
    format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
}

pub fn sidebar_view(app: &App) -> Element<'_, Message> {
    if marco().rail {
        return rail_view(app);
    }
    let search = theme::btn(
        row![text("Buscar agente o acción").size(theme::SMALL_SIZE + 1.0).color(theme::apagado()), Space::with_width(Length::Fill), theme::keycap("⌘K")]
            .align_y(Alignment::Center),
    )
    .padding([5, 8])
    .width(Length::Fill)
    .on_press(Message::OpenPalette)
    .style(|_, status| {
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hover { theme::hover() } else { theme::superficie() })),
            text_color: theme::texto(),
            border: Border { color: theme::borde(), width: 1.0, radius: theme::RADIUS.into() },
            ..Default::default()
        }
    });
    let body = column![
        container(search).padding(iced::Padding { top: 10.0, bottom: 2.0, left: 10.0, right: 10.0 }),
        scrollable(sidebar_list(app))
            .height(Length::Fill)
            .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(5.0).scroller_width(5.0).margin(2.0)))
            .style(|_, status| {
                // Fina y oculta hasta que el ratón entra en la lista.
                let visible = matches!(status, scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. });
                let color = if visible { theme::borde() } else { Color::TRANSPARENT };
                let riel = scrollable::Rail {
                    background: None,
                    border: Border::default(),
                    scroller: scrollable::Scroller { color, border: Border { radius: 3.0.into(), ..Default::default() } },
                };
                scrollable::Style { container: container::Style::default(), vertical_rail: riel, horizontal_rail: riel, gap: None }
            }),
        // Cuotas: solo cuando hay un agente real que las consume (divulgación progresiva).
        if app.panes.iter().any(|p| p.agent) { limits_footer(app) } else { Space::with_height(0).into() },
    ];
    // Tarjeta flotante: esquinas redondeadas como el terminal; el margen lo da el marco.
    container(body).width(Length::Fixed(SIDEBAR_W - 1.0)).height(Length::Fill).clip(true).style(theme::card(theme::lateral())).into()
}

// ---------------------------------------------------------------------------------------------------------------
// Pestañas y paneles
// ---------------------------------------------------------------------------------------------------------------

/// Barra superior del área de terminales: dónde estás (proyecto / rama), las pestañas del workspace y las acciones.
/// Píldora de un workspace explícito: su nombre, sus pestañas y el cierre del grupo (dos clics: el primero avisa).
fn group_pill<'a>(app: &'a App, key: String, _pestanas: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    // Solo marca y nombre. Cerrar, renombrar, añadir agente y levantar equipo van a la paleta; la × aparece al pasar el
    // puntero, en un hueco fijo, para que nada se mueva.
    let visible = app.alias.get(&key).cloned().unwrap_or_else(|| key.clone());
    let nombre: Element<'_, Message> = match app.renombrando.as_ref().filter(|(k, _)| *k == key) {
        Some((_, texto)) => text(format!("{texto}▏")).size(theme::SMALL_SIZE + 1.0).color(theme::acento()).into(),
        None => {
            // Nombre largo: se corta con «…» y el nombre entero sale al pasar el puntero.
            let corto = crate::sidebar::recortar(&visible, 18);
            let texto = text(corto.clone()).size(theme::SMALL_SIZE + 1.0).color(theme::texto_suave()).wrapping(iced::widget::text::Wrapping::None);
            let con_nombre: Element<'_, Message> = if corto != visible {
                iced::widget::tooltip(texto, container(text(visible.clone()).size(theme::SMALL_SIZE)).padding([4, 8]).style(theme::overlay), iced::widget::tooltip::Position::Bottom).into()
            } else {
                texto.into()
            };
            mouse_area(con_nombre).on_press(Message::PillPress(key.clone())).into()
        }
    };
    let mut fila = row![].spacing(7).align_y(Alignment::Center);
    if let Some(m) = crate::proyecto::marca_proyecto(app, &key) {
        fila = fila.push(crate::proyecto::forma(m));
        // La palabra solo para lo que pide algo: «te espera» y «falló».
        if matches!(m, crate::proyecto::Marca::Espera | crate::proyecto::Marca::Fallo) {
            fila = fila.push(text(crate::proyecto::palabra(m)).size(theme::SMALL_SIZE).color(crate::proyecto::color(m)));
        }
    }
    fila = fila.push(nombre);
    // La × siempre visible (paso 3: nada escondido tras el puntero). Cierra el proyecto con su confirmación; ⌘⇧W hace lo mismo.
    let cruz: Element<'a, Message> = mouse_area(text("×").size(14.0).color(theme::apagado())).on_press(Message::CloseWorkspace(key.clone())).into();
    fila = fila.push(Space::with_width(Length::Fixed(10.0))).push(container(cruz).width(Length::Fixed(12.0)).center_x(Length::Fixed(12.0)));
    // Foco: la pastilla del proyecto del panel enfocado lleva un borde de acento (el foco de teclado sigue al panel).
    let enfocado = focus_key(app).as_deref() == Some(key.as_str());
    let pastilla = container(fila)
        .padding([0, 10])
        .height(Length::Fixed(TABS_H - 14.0))
        .center_y(Length::Fixed(TABS_H - 14.0))
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(theme::hover())),
            text_color: Some(theme::texto()),
            border: iced::Border { color: if enfocado { theme::acento() } else { iced::Color::TRANSPARENT }, width: if enfocado { 1.0 } else { 0.0 }, radius: theme::RADIUS_PANEL.into() },
            ..Default::default()
        });
    mouse_area(pastilla)
        .on_enter(Message::PillHover(Some(key.clone())))
        .on_exit(Message::PillHover(None))
        .into()
}

/// Botón de una pestaña del workspace `key` (en la posición `i`); `active` si es la visible con el foco.
fn boton_pestana<'a>(app: &'a App, key: &str, i: usize, tab: &layout::Tab, active: bool) -> Element<'a, Message> {
    let pane = app.panes.iter().find(|p| p.id == tab.focus);
    let name = pane.map_or("?".to_string(), |p| nombre_de_pestana(p, app.roles.get(&p.name).map(String::as_str)));
    let n = tab.root.ids().len();
    // Un shell normal es solo su nombre. Un agente real (lanzado por galgo o con hooks) suma su estado y, si
    // espera algo de ti, un contador de pendientes.
    let mut label = row![text(name.clone()).size(theme::BODY_SIZE).wrapping(iced::widget::text::Wrapping::None)].spacing(7).align_y(Alignment::Center);
    if let Some(p) = pane.filter(|p| p.agent) {
        label = label.push(dot(theme::status_color(p.status), 6.0));
        let pendientes = p.unacked + usize::from(p.status == Status::Blocked);
        if pendientes > 0 {
            label = label.push(text(pendientes.to_string()).size(10).color(theme::bloqueado()));
        }
    }
    if n > 1 {
        let zoomed = active && maximized(app).is_some();
        label = label.push(text(if zoomed { format!("1/{n}") } else { format!("{n}") }).size(10).color(if zoomed { theme::acento() } else { theme::apagado() }));
    }
    if active {
        // Cerrar el panel enfocado de la pestaña (con confirmación en la barra de estado si sigue vivo).
        label = label.push(theme::btn(text("×").size(13).color(theme::apagado())).padding([0, 4]).on_press(Message::AskClose));
    }
    // Icono de terminal (>_) delante del título: el proceso y el cwd se leen de un vistazo.
    let label = row![text(">_").size(theme::SMALL_SIZE).color(theme::apagado()), label].spacing(6).align_y(Alignment::Center);
    let b = theme::btn(container(label).padding([0, 14]).center_y(Length::Fixed(TABS_H - 14.0)))
        .padding(0)
        .on_press(Message::SelectTabIn(key.to_string(), i))
        .style(theme::tab(active));
    // Clic central: cierra la pestaña como Cmd+W (con su confirmación).
    mouse_area(b).on_middle_press(Message::CloseTabIn(key.to_string(), i)).into()
}

/// «+ Proyecto», siempre visible en la barra. Escribir el nombre ocurre en un diálogo centrado (`campo_dialogo`).
fn proyecto_control(_app: &App) -> Element<'_, Message> {
    let boton = theme::btn(text("+ Proyecto").size(theme::SMALL_SIZE + 1.0).color(theme::texto_suave()))
        .padding([4, 10])
        .on_press(Message::AbrirNuevoProyecto);
    tooltip(boton, container(text("Nuevo proyecto  ⌘⇧N").size(theme::SMALL_SIZE)).padding([4, 8]).style(theme::overlay), tooltip::Position::Bottom).into()
}

/// Diálogo sencillo para escribir un texto: título, campo y «Enter crea · Esc cancela». El cursor es una barra dibujada
/// (no un carácter de fuente), así no se rompe con ninguna tipografía.
pub fn campo_dialogo<'a>(titulo: &str, etiqueta: &str, texto: &str, accion: &str) -> Element<'a, Message> {
    let cursor = container(Space::new(Length::Fixed(2.0), Length::Fixed(16.0))).style(theme::surface(theme::acento()));
    let campo = container(row![text(texto.to_string()).size(theme::BODY_SIZE + 1.0).color(theme::texto()), cursor].spacing(1).align_y(Alignment::Center))
        .padding([8, 10])
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(iced::Background::Color(theme::fondo())),
            border: iced::Border { color: theme::borde(), width: 1.0, radius: theme::RADIUS.into() },
            ..Default::default()
        });
    let panel = column![
        text(titulo.to_string()).size(theme::TITLE_SIZE).color(theme::texto()),
        text(etiqueta.to_string()).size(theme::SMALL_SIZE).color(theme::apagado()),
        campo,
        text(format!("{accion} · Esc cancela")).size(theme::SMALL_SIZE).color(theme::apagado()),
    ]
    .spacing(10)
    .padding(18);
    panel.into()
}

/// Menú contextual: flota bajo la barra, centrado, sin velo. Sus ítems y su elección vienen de `items_menu`.
pub fn menu_contexto_overlay<'a>(app: &'a App, base: Element<'a, Message>) -> Element<'a, Message> {
    let Some((Menu::Contexto(id), sel)) = app.menu else { return base };
    let mut lista = column![].spacing(2);
    for (i, (etiqueta, _)) in items_menu(app, Menu::Contexto(id)).into_iter().enumerate() {
        let marcado = i == sel;
        let texto = text(etiqueta).size(theme::BODY_SIZE).color(if marcado { theme::texto() } else { theme::texto_suave() });
        let fila = row![text(if marcado { "›" } else { " " }).size(theme::BODY_SIZE).color(theme::acento()), texto].spacing(8);
        lista = lista.push(mouse_area(container(fila).padding([5, 8])).on_press(Message::MenuElegir(i)));
    }
    let caja = container(lista).padding(6).width(Length::Fixed(260.0)).style(theme::overlay);
    stack(vec![base, container(caja).width(Length::Fill).height(Length::Fill).align_x(iced::alignment::Horizontal::Center).padding(iced::Padding { top: 56.0, ..Default::default() }).into()]).into()
}

/// Anchura estimada de un carácter de la barra (px). Alta a propósito: la estimación nunca deja que algo se pase.
const ANCHO_CHAR: f32 = 8.0;
/// Separación entre pestañas y anchura de cada marca «‹ N» / «N ›» de lo oculto.
const SEP_PESTANA: f32 = 4.0;
const MARCA_OCULTAS: f32 = 40.0;

/// Una pestaña o pastilla de la barra, con su anchura estimada. `activa` es la que tiene el foco: esa siempre se ve.
struct Item<'a> {
    el: Element<'a, Message>,
    ancho: f32,
    activa: bool,
}

/// Anchura estimada de una pestaña suelta: su nombre más el icono, el contador y la ×.
fn ancho_pestana(app: &App, tab: &layout::Tab) -> f32 {
    let nombre = app.panes.iter().find(|p| p.id == tab.focus).map_or(1, |p| nombre_de_pestana(p, app.roles.get(&p.name).map(String::as_str)).chars().count());
    70.0 + ANCHO_CHAR * nombre.min(40) as f32
}

/// Todas las pestañas y pastillas, en el orden de la barra (sin encajar).
/// Proyecto de una clave de pestaña: lo que va antes de la barra («nexo/agente» → «nexo»).
pub fn proyecto_de_clave(key: &str) -> &str {
    key.split('/').next().unwrap_or(key)
}

/// Las pestañas que se muestran y numeran (⌥1…⌥9): solo las del proyecto enfocado, en su orden. Sin proyecto enfocado,
/// todas. Así la tira no mezcla proyectos ni se desborda con los de otros.
pub fn pestanas_visibles(app: &App) -> Vec<(String, usize)> {
    let proyecto = focus_key(app).map(|k| proyecto_de_clave(&k).to_string());
    app.layouts
        .en_orden()
        .into_iter()
        .filter(|(k, _)| proyecto.as_deref().is_none_or(|p| proyecto_de_clave(k) == p))
        .map(|(k, i)| (k.clone(), i))
        .collect()
}

fn items_de_pestanas(app: &App) -> Vec<Item<'_>> {
    let focus = focus_key(app);
    let mut items = Vec::new();
    let mut agrupados: Vec<&str> = Vec::new();
    let pestanas = pestanas_visibles(app);
    for (key, i) in pestanas.iter() {
        let i = *i;
        let tab = &app.layouts.by_key[key].tabs[i];
        let active = focus.as_deref() == Some(key.as_str()) && i == app.layouts.by_key[key].active;
        if app.explicit.contains_key(key) {
            if agrupados.contains(&key.as_str()) {
                continue;
            }
            agrupados.push(key.as_str());
            // La pastilla solo muestra marca y nombre: la anchura es la de su nombre (cortado a 18).
            let visible = app.alias.get(key).cloned().unwrap_or_else(|| key.clone());
            let ancho = 90.0 + ANCHO_CHAR * visible.chars().count().min(18) as f32;
            items.push(Item { el: group_pill(app, key.clone(), Vec::new()), ancho, activa: focus.as_deref() == Some(key.as_str()) });
        } else {
            // Clic derecho sobre la pestaña: su menú contextual (renombrar, mover a un proyecto, cerrar).
            let el = mouse_area(boton_pestana(app, key, i, tab, active)).on_right_press(Message::AbrirMenu(crate::Menu::Contexto(tab.focus))).into();
            items.push(Item { el, ancho: ancho_pestana(app, tab), activa: active });
        }
    }
    // Un proyecto sin paneles (recién creado) también tiene su píldora: la barra lo muestra aunque no tenga pestañas.
    for key in app.explicit.keys() {
        if agrupados.contains(&key.as_str()) || app.layouts.by_key.get(key).is_some_and(|w| !w.tabs.is_empty()) {
            continue;
        }
        agrupados.push(key.as_str());
        let visible = app.alias.get(key).cloned().unwrap_or_else(|| key.clone());
        let ancho = 90.0 + ANCHO_CHAR * visible.chars().count().min(18) as f32;
        items.push(Item { el: group_pill(app, key.clone(), Vec::new()), ancho, activa: false });
    }
    items
}

/// Qué pestañas caben en `ancho`: la activa y sus vecinas, alternando izquierda y derecha. Devuelve el rango visible
/// (`inicio..fin`) o `None` si todas caben. La anchura es la estimada; con el recorte de la barra no se rompe nada.
pub fn ventana_visible(anchos: &[f32], activa: usize, ancho: f32) -> Option<(usize, usize)> {
    let total: f32 = anchos.iter().map(|a| a + SEP_PESTANA).sum();
    if total <= ancho || anchos.is_empty() {
        return None;
    }
    let (mut l, mut r) = (activa, activa);
    let mut usado = anchos[activa] + SEP_PESTANA + 2.0 * MARCA_OCULTAS;
    loop {
        let mut avanza = false;
        if l > 0 && usado + anchos[l - 1] + SEP_PESTANA <= ancho {
            l -= 1;
            usado += anchos[l] + SEP_PESTANA;
            avanza = true;
        }
        if r + 1 < anchos.len() && usado + anchos[r + 1] + SEP_PESTANA <= ancho {
            r += 1;
            usado += anchos[r] + SEP_PESTANA;
            avanza = true;
        }
        if !avanza {
            return Some((l, r + 1));
        }
    }
}

/// Las pestañas que caben en `ancho`, sin partir ninguna línea. Lo que no cabe se cuenta a los lados.
fn encajar(items: Vec<Item<'_>>, ancho: f32) -> Element<'_, Message> {
    let anchos: Vec<f32> = items.iter().map(|i| i.ancho).collect();
    let activa = items.iter().position(|i| i.activa).unwrap_or(0);
    let (inicio, fin) = ventana_visible(&anchos, activa, ancho).unwrap_or((0, items.len()));
    let mut fila = row![].spacing(SEP_PESTANA as u16).align_y(Alignment::Center);
    if inicio > 0 {
        fila = fila.push(text(format!("‹ {inicio}")).size(theme::SMALL_SIZE).color(theme::apagado()).wrapping(iced::widget::text::Wrapping::None));
    }
    for it in items.into_iter().enumerate().filter(|(i, _)| (inicio..fin).contains(i)).map(|(_, it)| it) {
        fila = fila.push(it.el);
    }
    if fin < anchos.len() {
        fila = fila.push(text(format!("{} ›", anchos.len() - fin)).size(theme::SMALL_SIZE).color(theme::apagado()).wrapping(iced::widget::text::Wrapping::None));
    }
    container(fila).width(Length::Fill).clip(true).into()
}

/// Altura de la fila de píldoras de pestañas, dentro de la tarjeta del terminal (sobre el área de paneles).
pub const PILL_ROW_H: f32 = 40.0;

/// Fila de píldoras de pestañas: encaja las pestañas en su anchura real y arrastra la ventana por el hueco.
pub fn pestanas_fila(app: &App) -> Element<'_, Message> {
    let pestanas = mouse_area(iced::widget::responsive(move |size| encajar(items_de_pestanas(app), size.width)))
        .on_press(Message::DragWindow);
    container(pestanas).width(Length::Fill).height(Length::Fixed(PILL_ROW_H)).align_y(Alignment::Center).padding(iced::Padding { top: 0.0, bottom: 0.0, left: 8.0, right: 8.0 }).into()
}

/// Lo que dice la barra tras «galgo. │»: «proyecto / agente».
pub fn migas_texto(app: &App) -> String {
    let focus_proyecto = focus_key(app).map(|k| k.split('/').next().unwrap_or("").to_string()).unwrap_or_default();
    let agente = app.selected.and_then(|id| app.panes.iter().find(|p| p.id == id)).map(|p| p.name.clone()).unwrap_or_default();
    format!("{focus_proyecto} / {agente}")
}

pub fn tabs_bar(app: &App) -> Element<'_, Message> {
    // Las pestañas ocupan lo que sobra y se encajan con su anchura real (responsive). Los controles de la derecha
    // van fuera de ese hueco: siempre se ven enteros.
    // Las pestañas no van aquí: van en su fila de píldoras, dentro de la tarjeta del terminal (`pestanas_fila`).
    let migas = row![
        text("galgo.").size(theme::BODY_SIZE).color(theme::texto()),
        text("│").size(theme::BODY_SIZE).color(theme::apagado()),
        text(migas_texto(app)).size(theme::SMALL_SIZE).color(theme::texto_suave()).wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let buscar = theme::btn(row![text("Buscar").size(theme::SMALL_SIZE).color(theme::texto()), theme::keycap("⌘K")].spacing(8).align_y(Alignment::Center))
        .padding([4, 10])
        .on_press(Message::OpenPalette);
    let mut bar = row![mouse_area(Space::with_width(78.0)).on_press(Message::DragWindow), migas, mouse_area(Space::with_width(Length::Fill)).on_press(Message::DragWindow)]
        .spacing(4)
        .align_y(Alignment::Center)
        .height(TABS_H);
    // Con un solo panel no hay cabecera en el marco: sus acciones de split van aquí, en la barra superior.
    let focus = focus_key(app);
    let un_panel = focus.as_ref().and_then(|k| app.layouts.active_tab(k)).is_some_and(|t| matches!(t.root, layout::Node::Leaf(_)));
    // En un proyecto se ve un panel cada vez: dividir no mostraría nada.
    if un_panel && crate::proyecto::activa(app).is_none() {
        bar = bar
            .push(icon_button(split_icon(true), "Dividir a la derecha  ⌘D", Message::SplitFocused(true)))
            .push(icon_button(split_icon(false), "Dividir hacia abajo  ⌘⇧D", Message::SplitFocused(false)));
    }
    bar = bar
        .push_maybe(crate::quien::indicador(app))
        .push_maybe(crate::retomar_ui::aviso(app))
        .push(proyecto_control(app))
        // Dentro de un proyecto, «+ Agregar» (en su fila) es el sitio de añadir; el «+» de aquí queda sin proyecto.
        .push_maybe(if crate::proyecto::activa(app).is_none() { Some(icon_button(text("+").size(16).color(theme::apagado()).into(), "Nueva pestaña  ⌘T", Message::NewTab)) } else { None })
        .push(buscar)
        .push(Space::with_width(8));
    column![container(bar).width(Length::Fill).style(theme::surface(theme::lateral())), theme::rule(false)].into()
}

/// El área de paneles: la pestaña visible del workspace enfocado, con sus splits. Sobre un divisor (o arrastrándolo)
/// el puntero muestra la flecha de redimensionar.
pub fn layout_view(app: &App) -> Element<'_, Message> {
    let inner: Element<'_, Message> = match focus_key(app).and_then(|k| app.layouts.active_tab(&k)) {
        Some(tab) => match maximized(app) {
            // Maximizado: solo ese panel, sin marco de split.
            Some(id) => leaf_view(app, id, false),
            None => {
                let split = matches!(tab.root, layout::Node::Split { .. });
                node_view(app, &tab.root, split, &mut Vec::new())
            }
        },
        None => placeholder("Esperando salida…"),
    };
    let active = app.drag_divider.as_ref().map(|d| d.vertical).or(app.hover_divider.as_ref().map(|(_, v)| *v));
    match active {
        Some(vertical) => mouse_area(inner)
            .interaction(if vertical { iced::mouse::Interaction::ResizingHorizontally } else { iced::mouse::Interaction::ResizingVertically })
            .into(),
        None => inner,
    }
}

/// Un panel sin pantalla todavía: fondo del terminal, sin texto de espera. Pasa en una vuelta de milisegundos
/// (la del primer snapshot), y un texto ahí solo parpadea.
pub fn vacio_terminal<'a>() -> Element<'a, Message> {
    container(Space::new(Length::Fill, Length::Fill)).style(theme::surface(theme::superficie())).into()
}

fn placeholder<'a>(msg: &'a str) -> Element<'a, Message> {
    container(text(msg).size(theme::BODY_SIZE).color(theme::apagado())).center(Length::Fill).into()
}

/// Divisor de 1 px; con el puntero encima o arrastrándolo, del color de acento.
fn divider<'a>(app: &App, path: &layout::Path, vertical: bool) -> Element<'a, Message> {
    let hot = app.drag_divider.as_ref().is_some_and(|d| &d.path == path) || app.hover_divider.as_ref().is_some_and(|(p, _)| p == path);
    let (w, h) = if vertical { (Length::Fixed(1.0), Length::Fill) } else { (Length::Fill, Length::Fixed(1.0)) };
    container(Space::new(w, h)).style(theme::surface(if hot { theme::acento() } else { theme::borde() })).into()
}

/// Un nodo del layout: una hoja es un panel; un split reparte su área según su fracción, con un divisor de 1 px.
fn node_view<'a>(app: &'a App, node: &'a layout::Node, split: bool, path: &mut layout::Path) -> Element<'a, Message> {
    match node {
        layout::Node::Leaf(id) => leaf_view(app, *id, split),
        layout::Node::Split { vertical, ratio, a, b } => {
            let pa = (ratio * 1000.0).round().clamp(1.0, 999.0) as u16;
            let pb = 1000 - pa;
            path.push(false);
            let first = node_view(app, a, split, path);
            path.pop();
            path.push(true);
            let second = node_view(app, b, split, path);
            path.pop();
            let line = divider(app, path, *vertical);
            if *vertical {
                row![
                    container(first).width(Length::FillPortion(pa)).height(Length::Fill),
                    line,
                    container(second).width(Length::FillPortion(pb)).height(Length::Fill),
                ]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
            } else {
                column![
                    container(first).height(Length::FillPortion(pa)).width(Length::Fill),
                    line,
                    container(second).height(Length::FillPortion(pb)).width(Length::Fill),
                ]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
            }
        }
    }
}

/// ¿Muestra este panel la pista de «cd» (terminal recién creada de un proyecto en la personal)?
pub fn pista_de(app: &App, id: u32) -> bool {
    app.pista_cd.as_deref().is_some_and(|n| app.panes.iter().any(|p| p.id == id && p.name == n))
}

/// La pista de una terminal recién creada: una tarjeta discreta arriba, con su ×.
pub fn pista_cd_view<'a>() -> Element<'a, Message> {
    let cruz = button(text("×").size(theme::SMALL_SIZE + 1.0).color(theme::apagado())).on_press(Message::PistaCerrar).padding([0, 6]).style(theme::flat);
    let fila = row![
        text("Ve a la carpeta del proyecto con cd: galgo la recuerda para ti y para tus agentes.").size(theme::SMALL_SIZE).color(theme::texto_suave()),
        Space::with_width(Length::Fill),
        cruz,
    ]
    .align_y(iced::Alignment::Center);
    // Arriba a la izquierda, a la altura del texto de la terminal: no tapa nada (la terminal empieza debajo).
    container(fila)
        .padding([0, 10])
        .width(Length::Fill)
        .height(Length::Fixed(proyecto::PISTA_H))
        .align_y(iced::alignment::Vertical::Center)
        .style(theme::surface(theme::lateral()))
        .into()
}

/// ¿La pista de «cd» está en un panel de este proyecto? En la vista de proyecto ocupa su fila encima de la terminal.
pub fn pista_en_proyecto(app: &App, key: &str) -> bool {
    app.pista_cd.as_deref().is_some_and(|n| app.panes.iter().any(|p| p.name == n && p.workspace.as_deref() == Some(key)))
}

/// Un panel: el enfocado con su vista congelada y su cursor; los demás, con la última pantalla que llegó, sin cursor
/// y atenuados (como Ghostty), para que se vea dónde va el teclado. En un split, el enfocado lleva un borde de acento.
fn leaf_view(app: &App, id: u32, split: bool) -> Element<'_, Message> {
    let focused = app.selected == Some(id);
    // El cursor parpadea en el panel enfocado con la ventana activa; sin foco queda tenue; en los demás no aparece.
    let style = match (focused, app.focused) {
        (false, _) => CursorStyle::Off,
        (true, true) => CursorStyle::Blink,
        (true, false) => CursorStyle::Idle,
    };
    // Un panel terminado no tiene pantalla: su cuerpo explica qué pasó y cómo cerrarlo (sin parecer un fallo).
    let inner: Element<'_, Message> = if let Some(p) = app.panes.iter().find(|p| p.id == id).filter(|p| p.status == Status::Exited) {
        fantasma_view(p)
    } else if focused {
        match shown(app) {
            // Con `lazy`, el árbol de la pantalla solo se reconstruye cuando cambia lo que se muestra (y en cada fase del cursor).
            Some(snap) => {
                let buscando = app.buscar.as_ref().map(|b| (b.pane, b.consulta.clone(), b.actual, b.resultados.len()));
                let key = (theme::generacion(), app.selected, app.snap_gen, app.snap_offset, app.sel, app.sel_snap.as_ref().map(|s| s.gen), app.focused, zoom(), blink_on(), buscando);
                let sel = app.sel;
                let resaltes = resaltes_de(app, snap);
                lazy(key, move |_| screen_view(id, snap, sel, style, &resaltes)).into()
            }
            None => vacio_terminal(),
        }
    } else {
        match app.others.get(&id) {
            Some(snap) => screen_view(id, snap, None, CursorStyle::Off, &[]),
            None => vacio_terminal(),
        }
    };
    // Con la búsqueda abierta en este panel, su barra va encima, arriba a la derecha.
    let inner: Element<'_, Message> = match (focused, app.buscar.as_ref()) {
        (true, Some(b)) => {
            let barra = container(barra_busqueda(b)).width(Length::Fill).height(Length::Fill).align_y(iced::alignment::Vertical::Top).padding([8, 12]);
            stack(vec![inner, barra.into()]).into()
        }
        _ => inner,
    };
    // La terminal recién creada de un proyecto enseña cómo fijar su carpeta (con cd); la pista se va sola al primer cd fuera
    // de la personal, o con su ×.
    let inner: Element<'_, Message> = if pista_de(app, id) {
        stack(vec![inner, pista_cd_view()]).into()
    } else {
        inner
    };
    // Cabecera del panel: icono, proceso y cwd tenues; a la derecha, las acciones (solo en el panel enfocado).
    let pane = app.panes.iter().find(|p| p.id == id);
    // Cabecera solo con splits o maximizado: un panel suelto no repite en su marco lo que ya dice la barra superior.
    let cabecera = split || maximized(app).is_some();
    let texto = pane.map(|p| cabecera_de(p, app.roles.get(&p.name).map(String::as_str))).unwrap_or_default();
    let titulo = row![
        text(">_").size(theme::SMALL_SIZE).color(theme::apagado()),
        text(texto).size(theme::SMALL_SIZE + 1.0).color(theme::texto_suave()).wrapping(iced::widget::text::Wrapping::None),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let mut acciones = row![].spacing(2).align_y(Alignment::Center);
    if focused {
        acciones = acciones
            .push(icon_button(split_icon(true), "Dividir a la derecha  ⌘D", Message::SplitFocused(true)))
            .push(icon_button(split_icon(false), "Dividir hacia abajo  ⌘⇧D", Message::SplitFocused(false)))
            .push(icon_button(maximize_icon(), "Maximizar el panel  ⌘⇧Enter", Message::ToggleMaximize))
            .push(icon_button(text("×").size(15).color(theme::apagado()).into(), "Cerrar el panel", Message::AskClose));
    }
    let contenido = container(inner).width(Length::Fill).height(Length::Fill);
    // Panel redondeado con borde sutil y padding generoso: el texto no pega con el marco.
    let body = if cabecera {
        let header = container(row![container(titulo).width(Length::Fill).clip(true), acciones].align_y(Alignment::Center))
            .width(Length::Fill)
            .height(Length::Fixed(HEADER_H));
        container(column![header, contenido]).width(Length::Fill).height(Length::Fill).padding(PANEL_PAD).clip(true)
    } else {
        container(contenido).width(Length::Fill).height(Length::Fill).padding(PANEL_PAD).clip(true)
    };
    let panel = container(body).width(Length::Fill).height(Length::Fill).clip(true).style(move |_| container::Style {
        background: Some(theme::superficie().into()),
        border: Border {
            color: if split && focused { Color { a: 0.55, ..theme::acento() } } else { theme::borde() },
            width: 1.0,
            radius: theme::RADIUS_PANEL.into(),
        },
        ..Default::default()
    });
    let framed = container(panel).padding(PANEL_GUTTER).width(Length::Fill).height(Length::Fill).style(move |_| container::Style {
        background: Some(theme::fondo().into()),
        ..Default::default()
    });
    if split && !focused {
        let veil = container(Space::new(Length::Fill, Length::Fill)).style(theme::surface(Color { a: 0.28, ..theme::superficie() }));
        stack![framed, veil].into()
    } else {
        framed.into()
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Barra de estado
// ---------------------------------------------------------------------------------------------------------------

fn sep<'a>() -> Element<'a, Message> {
    text("·").size(theme::SMALL_SIZE).color(theme::apagado()).into()
}

/// Cuerpo de un panel terminado: una o dos líneas con el estilo de la terminal (texto plano, sin tarjetas).
pub fn fantasma_view(p: &PaneInfo) -> Element<'_, Message> {
    let (titulo, detalle) = texto_fantasma(p);
    container(column![text(titulo).size(theme::BODY_SIZE).color(theme::texto()), text(detalle).size(theme::BODY_SIZE).color(theme::texto_suave())].spacing(6))
        .padding([14, 16])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Diálogo de cierre. Va en una capa propia: la barra de estado está oculta por defecto y ahí no se veía.
pub fn close_confirm_panel(app: &App) -> Element<'_, Message> {
    let panel = app.selected.and_then(|id| app.panes.iter().find(|p| p.id == id));
    let name = panel.map_or("", |p| p.name.as_str());
    // Con un resultado sin leer, el diálogo dice qué se pierde: nunca se descarta en silencio.
    let (titulo, detalle, boton) = match panel.filter(|p| app.confirm_descarte && pide_descarte(p)) {
        Some(p) => (
            format!("¿Cerrar «{name}» y descartar su resultado?"),
            format!("Se pierde sin leer: {}.", recortar(p.resultado_pendiente.as_deref().unwrap_or(""), 160)),
            "Descartar y cerrar  ⏎",
        ),
        None => (format!("¿Cerrar «{name}»?"), "Hay un proceso en marcha y terminará.".to_string(), "Cerrar  ⏎"),
    };
    column![
        text(titulo).size(15.0),
        text(detalle).size(theme::SMALL_SIZE).color(theme::apagado()),
        row![
            Space::with_width(Length::Fill),
            theme::btn(text("Cancelar  esc").size(theme::SMALL_SIZE).color(theme::apagado())).padding([4, 12]).on_press(Message::CancelClose),
            theme::btn(text(boton).size(theme::SMALL_SIZE).color(theme::fallido())).padding([4, 12]).on_press(Message::ConfirmClose),
        ]
        .spacing(8),
    ]
    .spacing(10)
    .padding(18)
    .into()
}

/// Diálogo de cerrar un proyecto con paneles vivos: dice cuántos hay y que sus procesos terminan. Nunca se cierra en silencio.
pub fn cerrar_proyecto_panel<'a>(app: &'a App, key: &str) -> Element<'a, Message> {
    let vivos = app.panes.iter().filter(|p| p.workspace.as_deref() == Some(key) && p.status != Status::Exited).count();
    let nombre = app.alias.get(key).cloned().unwrap_or_else(|| key.to_string());
    let mut detalle = match vivos {
        0 => String::new(),
        1 => "Hay 1 panel en marcha. Al cerrarlo, su proceso termina.".to_string(),
        n => format!("Hay {n} paneles en marcha. Al cerrarlos, sus procesos terminan."),
    };
    if app.cerrar_proyecto_descarte {
        let sin_leer = app.panes.iter().filter(|p| p.workspace.as_deref() == Some(key) && p.resultado_pendiente.is_some()).count();
        let nota = format!("{sin_leer} resultado(s) sin leer se descartan al cerrar.");
        detalle = if detalle.is_empty() { nota } else { format!("{detalle}\n{nota}") };
    }
    column![
        text(format!("¿Cerrar el proyecto «{nombre}»?")).size(15.0),
        text(detalle).size(theme::SMALL_SIZE).color(theme::apagado()),
        row![
            Space::with_width(Length::Fill),
            theme::btn(text("Cancelar  esc").size(theme::SMALL_SIZE).color(theme::apagado())).padding([4, 12]).on_press(Message::CancelCloseWorkspace),
            theme::btn(text(if app.cerrar_proyecto_descarte { "Descartar y cerrar  ⏎" } else { "Cerrar  ⏎" }).size(theme::SMALL_SIZE).color(theme::fallido())).padding([4, 12]).on_press(Message::ConfirmCloseWorkspace),
        ]
        .spacing(8),
    ]
    .spacing(10)
    .padding(18)
    .into()
}

/// Barra inferior: el panel enfocado (estado, carpeta, tamaño), y a la derecha lo pasajero:
/// error, historial, vista congelada y uso. Tiene altura fija: nada de esto mueve el terminal.
pub fn status_bar(app: &App) -> Element<'_, Message> {
    let pane = app.selected.and_then(|id| app.panes.iter().find(|p| p.id == id));
    let mut left = row![].spacing(8).align_y(Alignment::Center);
    if let Some(p) = pane {
        left = left
            .push(dot(theme::status_color(p.status), 6.0))
            .push(text(&p.name).size(theme::SMALL_SIZE).color(theme::texto_suave()))
            .push(text(p.status.as_str()).size(theme::SMALL_SIZE).color(theme::status_color(p.status)));
        if let Some(cwd) = &p.cwd {
            left = left.push(sep()).push(text(tilde(cwd)).size(theme::SMALL_SIZE).color(theme::apagado()).font(theme::MONO).wrapping(iced::widget::text::Wrapping::None));
        }
        if let Some(s) = shown(app) {
            left = left.push(sep()).push(text(format!("{}×{}", s.cols, s.rows)).size(theme::SMALL_SIZE).color(theme::apagado()));
        }
    }
    let mut right = row![].spacing(8).align_y(Alignment::Center);
    {
        if let Some(e) = &app.error {
            right = right.push(text(format!("⚠ {e}")).size(theme::SMALL_SIZE).color(theme::fallido()).wrapping(iced::widget::text::Wrapping::None));
        }
        if let Some(n) = shown(app).map(|s| s.scrollback).filter(|&n| n > 0) {
            right = right.push(text(format!("↑ {n} líneas")).size(theme::SMALL_SIZE).color(theme::bloqueado()));
        }
        if app.sel_snap.is_some() {
            right = right.push(text("vista congelada · esc").size(theme::SMALL_SIZE).color(theme::apagado()));
        }
        if let Some(u) = pane.and_then(|p| p.usage.as_ref()) {
            right = right.push(text(usage::detail_line(u)).size(theme::SMALL_SIZE).color(theme::apagado()).wrapping(iced::widget::text::Wrapping::None));
        }
    }
    right = right.push(text(clock_hm()).size(theme::SMALL_SIZE + 1.0).color(theme::apagado()));
    // Chips: cada grupo es una píldora sobre la tarjeta del terminal.
    let bar = row![chip(left.into()), Space::with_width(Length::Fill), chip(right.into())]
        .spacing(12)
        .align_y(Alignment::Center)
        .padding([0, 12])
        .height(STATUS_H - 1.0);
    column![container(bar).width(Length::Fill).style(theme::surface(theme::superficie()))].into()
}

/// Una píldora de chip: el grupo de la barra de estado sobre el fondo de la tarjeta.
fn chip<'a>(c: Element<'a, Message>) -> Element<'a, Message> {
    container(c).padding([3, 10]).style(theme::card(theme::lateral())).into()
}

// ---------------------------------------------------------------------------------------------------------------
// Bienvenida
// ---------------------------------------------------------------------------------------------------------------

/// Fila de acción de la bienvenida: texto a la izquierda y su atajo a la derecha.
fn action_row<'a>(label: &'a str, keys: Option<&'a str>, message: Message, primary: bool) -> Element<'a, Message> {
    let mut r = row![text(label).size(theme::BODY_SIZE).color(if primary { theme::texto() } else { theme::texto_suave() })].align_y(Alignment::Center);
    r = r.push(Space::with_width(Length::Fill));
    if let Some(k) = keys {
        r = r.push(theme::keycap(k));
    }
    theme::btn(r).padding([9, 12]).width(Length::Fill).on_press(message).style(theme::row(false)).into()
}

pub fn welcome_view(app: &App) -> Element<'_, Message> {
    // Sin paneles: porque falló crear el de inicio, o porque se quitaron desde fuera. Se abre uno nuevo en ~.
    let (mensaje, accion) = match app.error {
        Some(_) => ("No pude abrir una terminal.", "Reintentar"),
        None => ("No hay terminales abiertas.", "Nueva terminal"),
    };
    let col = column![
        text("galgo").size(30).font(Font { weight: font::Weight::Bold, ..terminal_font() }).color(theme::texto()),
        text(mensaje).size(theme::BODY_SIZE).color(theme::apagado()),
        Space::with_height(14),
        action_row(accion, None, Message::RetryStart, true),
        action_row("Paleta de comandos", Some("Cmd+K"), Message::OpenPalette, false),
    ]
    .spacing(2)
    .max_width(460);
    container(col).center(Length::Fill).style(theme::surface(theme::superficie())).into()
}

// ---------------------------------------------------------------------------------------------------------------
// Capas flotantes
// ---------------------------------------------------------------------------------------------------------------

/// Pone `panel` flotando sobre `base`, arriba y centrado, con un velo que cierra la capa al hacer clic.
pub fn floating<'a>(base: Element<'a, Message>, panel: Element<'a, Message>, width: f32, dismiss: Message) -> Element<'a, Message> {
    let scrim = mouse_area(container(Space::new(Length::Fill, Length::Fill)).style(theme::surface(theme::SCRIM))).on_press(dismiss);
    let boxed = container(panel).width(Length::Fixed(width)).style(theme::overlay);
    let placed = container(column![Space::with_height(Length::FillPortion(1)), opaque(boxed), Space::with_height(Length::FillPortion(4))])
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Center);
    stack![base, scrim, placed].into()
}

/// Pie de una capa: las teclas que la manejan.
fn hints<'a>(items: &[(&'a str, &'a str)]) -> Element<'a, Message> {
    let mut r = row![].spacing(14).align_y(Alignment::Center);
    for (k, label) in items {
        r = r.push(row![theme::keycap(k), text(*label).size(theme::SMALL_SIZE).color(theme::apagado())].spacing(6).align_y(Alignment::Center));
    }
    container(r).padding([8, 14]).into()
}

pub fn palette_panel(app: &App) -> Element<'_, Message> {
    let query = app.palette.as_deref().unwrap_or("");
    let results = palette_results(app);
    let mut list = column![].spacing(1);
    for (i, item) in results.iter().enumerate().take(PALETTE_VISIBLE) {
        let cursor = i == app.palette_cursor;
        let (kind, name) = match item.label.split_once(" · ") {
            Some((k, n)) => (k.to_string(), n.to_string()),
            None => ("Acción".to_string(), item.label.clone()),
        };
        let right: Element<'_, Message> = if item.detail.starts_with("Cmd") {
            theme::keycap(&item.detail)
        } else {
            text(item.detail.clone()).size(theme::SMALL_SIZE).color(theme::apagado()).into()
        };
        let line = row![
            text(kind).size(theme::SMALL_SIZE).color(if cursor { theme::acento() } else { theme::apagado() }).width(76),
            text(name).size(theme::BODY_SIZE).color(if cursor { theme::texto() } else { theme::texto_suave() }),
            Space::with_width(Length::Fill),
            right,
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        list = list.push(theme::btn(line).width(Length::Fill).padding([7, 12]).on_press(Message::PaletteRun(i)).style(theme::row(cursor)));
    }
    if results.is_empty() {
        list = list.push(container(text("Sin resultados.").size(theme::SMALL_SIZE).color(theme::apagado())).padding([10, 12]));
    }
    column![
        text_input("Buscar proyecto, panel o acción…", query)
            .id(palette_input_id())
            .on_input(Message::PaletteQuery)
            .on_submit(Message::PaletteRun(app.palette_cursor))
            .size(15)
            .padding([14, 16])
            .style(theme::search_input),
        theme::rule(false),
        container(scrollable(list).height(Length::Shrink)).padding(6).max_height(440),
        theme::rule(false),
        hints(&[("↑↓", "mover"), ("Enter", "ejecutar"), ("Esc", "cerrar")]),
    ]
    .into()
}

/// Modelo que muestra y lanza el desplegable de un agente: el elegido, o «predeterminado» si no hay elección (M2).
pub fn launcher_choice(app: &App, agent: launch::Agent) -> String {
    app.launch_model.get(agent.label()).cloned().unwrap_or_else(|| launch::DEFAULT_MODEL.to_string())
}

pub fn launcher_panel(app: &App) -> Element<'_, Message> {
    let (workspace, cwd) = focus_context(app);
    let target = format!("{} · {}", workspace.as_deref().unwrap_or("sin proyecto"), cwd.as_deref().map(tilde).unwrap_or_else(|| "~".into()));
    let mut list = column![].spacing(1);
    for (i, agent) in launch::Agent::ALL.iter().enumerate() {
        let desc = match agent {
            launch::Agent::Claude => "Claude Code",
            launch::Agent::Codex => "OpenAI Codex",
            launch::Agent::Pi => "PI",
            launch::Agent::OpenCode => "opencode",
            launch::Agent::Shell => "tu shell",
        };
        let line = row![
            theme::keycap(&(i + 1).to_string()),
            text(agent.label()).size(theme::BODY_SIZE).color(theme::texto()),
            text(desc).size(theme::SMALL_SIZE).color(theme::apagado()),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let launch_row = theme::btn(line).width(Length::Fill).padding([8, 12]).on_press(Message::Launch(*agent)).style(theme::row(false));
        // Proveedor y modelo: el desplegable va fuera del botón de lanzar, para que su clic no lance el agente.
        let models = agent.models();
        let mut fila = row![launch_row].spacing(6).align_y(Alignment::Center);
        if !models.is_empty() {
            let label = agent.label().to_string();
            // M2: la primera opción es «predeterminado»; lo que se muestra es lo que se lanza.
            let options: Vec<String> = std::iter::once(launch::DEFAULT_MODEL.to_string()).chain(models.iter().map(|m| m.to_string())).collect();
            let elegido = Some(launcher_choice(app, *agent));
            fila = fila.push(
                pick_list(options, elegido, move |m| Message::LauncherModel(label.clone(), m))
                    .text_size(theme::SMALL_SIZE + 1.0)
                    .padding([3, 8]),
            );
        }
        list = list.push(fila);
    }
    column![
        container(column![text("Lanzar agente").size(theme::TITLE_SIZE).color(theme::texto()), text(target).size(theme::SMALL_SIZE).color(theme::apagado())].spacing(4)).padding([14, 16]),
        theme::rule(false),
        container(list).padding(6),
        theme::rule(false),
        hints(&[("1-5", "lanzar"), ("Esc", "cerrar")]),
    ]
    .into()
}

// ---------------------------------------------------------------------------------------------------------------
// Ajustes (Cmd+,)
// ---------------------------------------------------------------------------------------------------------------

/// Una fila «etiqueta: valor» de la sección de ajustes.
fn kv<'a>(label: String, value: String) -> Element<'a, Message> {
    row![
        container(text(label).size(theme::SMALL_SIZE + 1.0).color(theme::apagado())).width(Length::Fixed(150.0)),
        text(value).size(theme::SMALL_SIZE + 1.0).color(theme::texto()),
    ]
    .spacing(8)
    .into()
}

/// Contenido de una sección de ajustes.
fn settings_content(app: &App, section: settings::Section) -> Element<'_, Message> {
    // Las cuatro secciones principales viven en `ajustes_ui` (F6).
    match section {
        settings::Section::Terminal => return crate::ajustes_ui::terminal(app),
        settings::Section::Temas => return crate::ajustes_ui::temas(app),
        settings::Section::Interface => return crate::ajustes_ui::interfaz(app),
        settings::Section::Shortcuts => return crate::ajustes_ui::atajos(),
        _ => {}
    }
    let mut col = column![text(section.label()).size(theme::BODY_SIZE + 1.0).color(theme::texto())].spacing(8.0);
    match section {
        settings::Section::General => {
            let estado = match &app.error {
                None => "conectado al daemon".to_string(),
                Some(e) => format!("sin conexión: {e}"),
            };
            col = col
                .push(kv("Servidor".into(), estado))
                .push(kv("Socket".into(), galgo_proto::socket_path().display().to_string()))
                .push(kv("Recientes".into(), "junto al socket (gui-recientes.json)".into()));
        }
        settings::Section::Temas | settings::Section::Terminal | settings::Section::Interface | settings::Section::Shortcuts => {}
        settings::Section::Integrations => {
            let destino = match settings::hooks_binary() {
                Ok(bin) => format!("Los hooks apuntarán a: {bin}"),
                Err(e) => format!("No se pueden instalar hooks: {e}"),
            };
            col = col.push(text(destino).size(theme::SMALL_SIZE).color(theme::apagado()));
            col = col.push(text("Instalar muestra el plan (sin escribir nada). Solo «Aplicar» escribe la configuración del agente.").size(theme::SMALL_SIZE).color(theme::apagado()));
            for agent in settings::AGENTS {
                let busy = app.hooks_busy.contains(agent);
                let salida = app.hooks_output.get(agent).cloned().unwrap_or_else(|| "consultando…".into());
                let mut acciones = row![
                    enabled_btn("Estado", !busy, Message::HooksStatus(agent.into())),
                    enabled_btn("Instalar…", !busy, Message::HooksPlan(agent.into())),
                ]
                .spacing(8.0);
                let mut bloque = column![text(agent).size(theme::BODY_SIZE).color(theme::texto()), text(salida).size(theme::SMALL_SIZE).color(theme::apagado())].spacing(4);
                if let Some(plan) = app.hooks_plan.get(agent) {
                    bloque = bloque.push(text(plan.clone()).size(theme::SMALL_SIZE).color(theme::texto_suave()));
                    acciones = acciones
                        .push(enabled_btn("Aplicar", !busy, Message::HooksApply(agent.into())))
                        .push(enabled_btn("Cancelar", true, Message::HooksCancel(agent.into())));
                }
                col = col.push(bloque.push(acciones));
            }
        }
        settings::Section::Usage => {
            let now = now_secs();
            if app.limits.is_empty() {
                col = col.push(text("Sin cuotas observadas. Claude las informa con su statusline.").size(theme::SMALL_SIZE).color(theme::apagado()));
            }
            for l in &app.limits {
                col = col.push(text(l.agent.clone()).size(theme::BODY_SIZE).color(theme::texto()));
                for r in usage::limit_rows(l, now) {
                    col = col.push(kv(r.label.to_string(), format!("{:.0} % · {}", r.pct, r.detail)));
                }
            }
            col = col.push(text("Coste por proveedor (equivalente de lista)").size(theme::SMALL_SIZE).color(theme::apagado()));
            for proveedor in ["claude", "codex", "pi", "opencode", "shell"] {
                let grupo: Vec<&PaneInfo> = app.panes.iter().filter(|p| sidebar::provider(p) == proveedor).collect();
                if grupo.is_empty() {
                    continue;
                }
                let total = usage::group_total(&grupo).unwrap_or_else(|| "sin uso medido".into());
                col = col.push(kv(proveedor.to_string(), format!("{} panel(es) · {total}", grupo.len())));
            }
        }
        settings::Section::Developer => {
            col = col
                .push(kv("Versión de la GUI".into(), env!("CARGO_PKG_VERSION").into()))
                .push(kv("Socket".into(), galgo_proto::socket_path().display().to_string()))
                .push(kv("CLI usada".into(), std::env::var("GALGO_BIN").unwrap_or_else(|_| "galgo (PATH)".into())));
        }
    }
    col.into()
}

/// Botón secundario que solo responde si `enabled` (B5: sin órdenes solapadas para el mismo agente).
fn enabled_btn<'a>(label: &'a str, enabled: bool, message: Message) -> Element<'a, Message> {
    let b = theme::btn_secondary(text(label).size(theme::SMALL_SIZE)).padding([4, 10]);
    if enabled { b.on_press(message).into() } else { b.into() }
}

/// Panel de ajustes: barra de secciones a la izquierda, contenido a la derecha. Cmd+, lo abre; Esc lo cierra.
pub fn settings_panel(app: &App) -> Element<'_, Message> {
    let current = app.settings.unwrap_or(settings::Section::Terminal);
    // Lista lateral (F6): las cuatro secciones principales y, debajo, «Avanzado».
    let item = |s: settings::Section| -> Element<'_, Message> {
        let on = s == current;
        theme::btn(container(text(s.label()).size(theme::BODY_SIZE).color(if on { theme::texto() } else { theme::apagado() })).padding([6, 10]))
            .width(Length::Fill)
            .padding(0)
            .on_press(Message::SettingsSection(s))
            .style(theme::row(on))
            .into()
    };
    let mut nav = column![].spacing(2);
    for s in settings::Section::PRINCIPALES {
        nav = nav.push(item(s));
    }
    nav = nav.push(Space::with_height(10)).push(text("Avanzado").size(theme::SMALL_SIZE).color(theme::apagado()));
    for s in settings::Section::AVANZADO {
        nav = nav.push(item(s));
    }
    let header = row![
        text("Ajustes").size(theme::TITLE_SIZE).color(theme::texto()),
        Space::with_width(Length::Fill),
        theme::btn(text("×").size(16).color(theme::apagado())).padding([0, 6]).on_press(Message::CloseSettings),
    ]
    .align_y(Alignment::Center);
    let body = row![
        container(nav).width(Length::Fixed(170.0)),
        theme::rule(true),
        scrollable(container(settings_content(app, current)).padding([0, 14])).width(Length::Fill).height(Length::Fill),
    ]
    .height(Length::Fill);
    container(column![header, theme::rule(false), body].spacing(10).padding(14))
        .width(Length::Fixed(820.0))
        .height(Length::Fixed(540.0))
        .style(theme::surface(theme::lateral()))
        .into()
}

/// Formulario «+ Agente…»: proveedor y modelo, rol, aislamiento y nombre. Solo lanza los agentes conocidos.
pub fn agent_form_panel(app: &App) -> Element<'_, Message> {
    let Some(f) = app.agent_form.as_ref() else { return column![].into() };
    let target = focus_key(app).filter(|k| !k.is_empty()).unwrap_or_else(|| "sin proyecto".into());
    let chip = |label: &'static str, selected: bool, msg: Message| {
        theme::btn(text(label).size(theme::SMALL_SIZE + 1.0).color(if selected { theme::texto() } else { theme::texto_suave() }))
            .padding([5, 10])
            .on_press(msg)
            .style(theme::tab(selected))
    };
    let proveedores = row(launch::Agent::ALL.iter().filter(|a| **a != launch::Agent::Shell).map(|a| {
        chip(a.label(), f.agent == *a, Message::AgentFormPick(*a)).into()
    }))
    .spacing(6);
    let modelos = f.agent.models();
    let modelo: Element<'_, Message> = if modelos.is_empty() {
        text("predeterminado del agente").size(theme::SMALL_SIZE).color(theme::apagado()).into()
    } else {
        let options: Vec<String> = std::iter::once(launch::DEFAULT_MODEL.to_string()).chain(modelos.iter().map(|m| m.to_string())).collect();
        pick_list(options, Some(f.model.clone()), Message::AgentFormModel)
            .text_size(theme::SMALL_SIZE + 1.0)
            .padding([4, 8])
            .into()
    };
    let roles = row(launch::Role::ALL.iter().map(|r| chip(r.label(), f.role == *r, Message::AgentFormRole(*r)).into())).spacing(6);
    let aislamiento = row(launch::Isolation::ALL.iter().map(|i| chip(i.label(), f.isolation == *i, Message::AgentFormIsolation(*i)).into())).spacing(6);
    let nombre = text_input("nombre (vacío = automático)", &f.name)
        .on_input(Message::AgentFormName)
        .padding([6, 8])
        .size(theme::BODY_SIZE)
        .style(theme::field);
    let mut cuerpo = column![
        text("Proveedor").size(theme::SMALL_SIZE).color(theme::apagado()),
        proveedores,
        row![text("Modelo").size(theme::SMALL_SIZE).color(theme::apagado()), Space::with_width(Length::Fill), modelo].align_y(Alignment::Center),
        text("Rol").size(theme::SMALL_SIZE).color(theme::apagado()),
        roles,
        text("Dónde trabaja").size(theme::SMALL_SIZE).color(theme::apagado()),
        aislamiento,
        text("Nombre").size(theme::SMALL_SIZE).color(theme::apagado()),
        nombre,
    ]
    .spacing(8);
    if let Some(e) = &f.error {
        cuerpo = cuerpo.push(text(e.clone()).size(theme::SMALL_SIZE).color(theme::fallido()));
    }
    let pie = row![
        Space::with_width(Length::Fill),
        theme::btn_secondary(text("Cancelar").size(theme::SMALL_SIZE + 1.0)).padding([5, 12]).on_press(Message::CloseAgentForm),
        theme::btn_primary(text("Agregar").size(theme::SMALL_SIZE + 1.0).color(theme::texto())).padding([5, 14]).on_press(Message::AgentFormSubmit),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    column![
        container(column![text("Agregar agente").size(theme::TITLE_SIZE).color(theme::texto()), text(target).size(theme::SMALL_SIZE).color(theme::apagado())].spacing(4)).padding([14, 16]),
        theme::rule(false),
        container(cuerpo).padding([12, 16]),
        theme::rule(false),
        container(pie).padding([10, 16]),
    ]
    .into()
}

/// Confirmación de un equipo que llega por primera vez (o cambió) desde su repo: qué se lanza y con qué, antes de nada.
pub fn team_confirm_panel(app: &App) -> Element<'_, Message> {
    let Some(p) = app.team_pending.as_ref() else { return column![].into() };
    let mut lista = column![].spacing(6);
    for a in &p.team.agents {
        let modelo = a.model.clone().unwrap_or_else(|| "predeterminado".into());
        lista = lista.push(
            column![
                row![
                    text(a.name.clone()).size(theme::BODY_SIZE).color(theme::texto()),
                    text(format!("{} · {}", a.provider.label(), modelo)).size(theme::SMALL_SIZE).color(theme::apagado()),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(format!("{} · {}", a.role.label(), a.isolation.label())).size(theme::SMALL_SIZE).color(theme::texto_suave()),
                // El prompt inicial entero, con su tamaño: es texto que se entregará al agente, y se revisa antes de confirmar.
                match a.prompt.as_deref() {
                    Some(p) => {
                        let (chars, lineas) = team::prompt_stats(p);
                        Element::from(column![
                            text(format!("prompt · {chars} caracteres · {lineas} líneas")).size(theme::SMALL_SIZE).color(theme::apagado()),
                            container(scrollable(text(p.to_string()).size(theme::SMALL_SIZE).color(theme::texto_suave()).width(Length::Fill)).height(Length::Shrink))
                                .max_height(160.0)
                                .padding([6, 8])
                                .style(theme::surface(theme::superficie())),
                        ]
                        .spacing(4))
                    }
                    None => Element::from(Space::with_height(0)),
                },
            ]
            .spacing(2),
        );
    }
    column![
        container(
            column![
                text(format!("Equipo «{}»", p.team.name)).size(theme::TITLE_SIZE).color(theme::texto()),
                text(p.root.clone()).size(theme::SMALL_SIZE).color(theme::apagado()),
            ]
            .spacing(4),
        )
        .padding([14, 16]),
        theme::rule(false),
        container(column![
            text("Estos agentes se lanzan con tu usuario y pueden modificar archivos del repo. Revísalos antes de confirmar.")
                .size(theme::SMALL_SIZE)
                .color(theme::bloqueado()),
            lista,
        ]
        .spacing(10))
        .padding([12, 16]),
        theme::rule(false),
        container(
            row![
                Space::with_width(Length::Fill),
                theme::btn_secondary(text("Cancelar").size(theme::SMALL_SIZE + 1.0)).padding([5, 12]).on_press(Message::TeamCancel),
                theme::btn_primary(text("Confirmar y levantar").size(theme::SMALL_SIZE + 1.0).color(theme::texto())).padding([5, 14]).on_press(Message::TeamConfirm),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding([10, 16]),
    ]
    .into()
}

#[cfg(test)]
mod barra_tests {
    use super::ventana_visible;

    #[test]
    fn si_todo_cabe_no_se_oculta_nada() {
        assert_eq!(ventana_visible(&[100.0, 100.0], 0, 500.0), None);
    }

    #[test]
    fn la_activa_siempre_queda_dentro_y_lo_visible_cabe() {
        let anchos = [120.0, 120.0, 120.0, 120.0, 120.0, 120.0];
        for act in 0..anchos.len() {
            let (l, r) = ventana_visible(&anchos, act, 480.0).expect("no caben todas");
            assert!(l <= act && act < r, "la activa {act} fuera de {l}..{r}");
            let usado: f32 = anchos[l..r].iter().map(|a| a + 4.0).sum::<f32>() + if l > 0 { 40.0 } else { 0.0 } + if r < anchos.len() { 40.0 } else { 0.0 };
            assert!(usado <= 480.0 + 1e-3, "lo visible ocupa {usado} > 480");
        }
    }

    #[test]
    fn alterna_izquierda_y_derecha_alrededor_de_la_activa() {
        let anchos = [100.0; 9];
        assert_eq!(ventana_visible(&anchos, 4, 400.0), Some((3, 6)), "la activa en medio: vecinas a ambos lados");
    }

    #[test]
    fn una_activa_mas_ancha_que_la_barra_sigue_visible_sola() {
        assert_eq!(ventana_visible(&[900.0, 100.0], 0, 300.0), Some((0, 1)));
    }
}

#[cfg(test)]
mod barra_tests_f8 {
    use super::*;

    /// UX 8: la tira y ⌥N solo tienen las pestañas del proyecto enfocado; sin proyecto enfocado, todas.
    #[test]
    fn la_tira_muestra_solo_las_pestanas_del_proyecto_enfocado() {
        let mut a = crate::tests::pane_info(1, "agente-nexo", Status::Idle);
        a.workspace = Some("nexo".into());
        a.agent = true;
        let mut b = crate::tests::pane_info(2, "agente-otro", Status::Idle);
        b.workspace = Some("otro".into());
        b.agent = true;
        let mut app = App { panes: vec![a, b], selected: Some(1), ..Default::default() };
        app.layouts.sync_nombrado(&crate::pane_nombres(&app));
        let visibles = pestanas_visibles(&app);
        assert!(!visibles.is_empty());
        assert!(visibles.iter().all(|(k, _)| proyecto_de_clave(k) == "nexo"), "solo nexo: {visibles:?}");
        app.selected = None;
        assert!(pestanas_visibles(&app).len() >= visibles.len(), "sin proyecto enfocado, todas");
    }

    /// UX 8: una terminal (shell) se nombra «terminal · nombre», sale en AGENTES y su programa es «Terminal».
    #[test]
    fn las_terminales_se_nombran_y_entran_en_agentes() {
        let mut sh = crate::tests::pane_info(3, "shell-1", Status::Idle);
        sh.cmd = vec!["/bin/zsh".into(), "-l".into()];
        assert_eq!(nombre_de_pestana(&sh, None), "terminal · shell-1", "no «zsh · proyecto»");
        assert!(es_en_agentes(&sh), "la terminal aparece en AGENTES");
        assert_eq!(programa_visible("shell"), "Terminal");
    }
}

mod barra_tests_f2 {
    use super::*;

    /// F2 (captura): el programa se lee entero («OpenCode», nunca «opencod/e»); la pestaña lleva el nombre del agente.
    #[test]
    fn programa_entero_y_pestana_con_nombre_de_agente() {
        assert_eq!(programa_visible("opencode"), "OpenCode");
        assert_eq!(programa_visible("pi"), "PI");
        assert_eq!(programa_visible("claude"), "Claude");
        let mut p = crate::tests::pane_info(1, "coordinador", Status::Idle);
        p.agent = true;
        p.programa = Some("claude".into());
        assert_eq!(nombre_de_pestana(&p, None), "coordinador", "la pestaña de un agente lleva su nombre");
        p.agent = false;
        assert_ne!(nombre_de_pestana(&p, None), "coordinador", "un shell no se confunde con el agente");
    }

    /// F2 (captura): un nombre largo se recorta con «…» y no se parte en dos líneas.
    #[test]
    fn nombre_largo_se_recorta_con_elipsis() {
        let largo = "revisor-accesibilidad-y-contraste";
        let corto = sidebar::recortar(largo, 18);
        assert!(corto.ends_with('…'));
        assert_eq!(corto.chars().count(), 18);
        assert_eq!(sidebar::recortar("coordinador", 18), "coordinador");
    }
}

#[cfg(test)]
mod carpeta_proyecto_tests {
    use super::*;

    /// Un panel cerrado no cuenta en AGENTES y va detrás de los vivos, aunque tenga mejor prioridad que ellos.
    #[test]
    fn el_cerrado_no_cuenta_ni_empuja_a_los_vivos() {
        let mut muerto = crate::tests::pane_info(1, "viejo", Status::Exited);
        muerto.agent = true;
        let mut vivo = crate::tests::pane_info(2, "nuevo", Status::Idle);
        vivo.agent = true;
        let mut bloqueado = crate::tests::pane_info(3, "pide", Status::Blocked);
        bloqueado.agent = true;
        let panes = vec![muerto, vivo, bloqueado];
        let (vivos, cerrados) = agentes_vivos_y_cerrados(&panes);
        let ids_vivos: Vec<u32> = vivos.iter().map(|p| p.id).collect();
        let ids_cerrados: Vec<u32> = cerrados.iter().map(|p| p.id).collect();
        assert_eq!(ids_vivos, vec![3, 2], "solo los vivos, por prioridad");
        assert_eq!(ids_cerrados, vec![1], "el cerrado aparte");
    }

    /// El mapa no dice «aún no hay equipos» cuando la barra sí lista agentes: explica por qué no hay árbol.
    #[test]
    fn el_mapa_explica_por_que_no_hay_equipo() {
        assert!(texto_sin_equipo(0).starts_with("Aún no hay equipos"));
        assert!(texto_sin_equipo(3).starts_with("Hay 3 agentes en la barra"));
        assert!(texto_sin_equipo(1).contains("jefe con trabajadores"));
    }

    /// «Limpiar» quita solo los cerrados; los vivos se quedan.
    #[test]
    fn limpiar_quita_solo_los_cerrados() {
        let mut muerto = crate::tests::pane_info(1, "viejo", Status::Exited);
        muerto.agent = true;
        let mut vivo = crate::tests::pane_info(2, "nuevo", Status::Working);
        vivo.agent = true;
        assert_eq!(ids_terminados(&[muerto, vivo]), vec![1]);
    }

    /// El proyecto seleccionado usa el acento del tema, no el ámbar de «espera».
    #[test]
    fn el_borde_del_proyecto_seleccionado_es_el_acento() {
        assert_eq!(borde_de_proyecto(true), theme::acento());
        assert_ne!(borde_de_proyecto(true), theme::bloqueado(), "miel sería el color de «necesita decisión»");
    }

    /// La línea de vistazo dice quién trabaja, la vuelta, las tareas, si te necesita y la rama.
    #[test]
    fn la_linea_del_proyecto_dice_lo_que_pasa_de_un_vistazo() {
        let trabajan = vec!["rev".to_string(), "impl".to_string()];
        assert_eq!(linea_de_proyecto(&trabajan, Some((12, 30)), 3, true, Some("⎇ main ●")), "te necesita · trabajan: rev, impl · vuelta 12/30 · 3 tareas · ⎇ main ●");
        assert_eq!(linea_de_proyecto(&[], None, 1, false, None), "nadie trabaja · 1 tarea");
    }

    /// Captura: bajo el proyecto no sale la ruta entera (/private/tmp/…), sino la carpeta final.
    #[test]
    fn carpeta_de_proyecto_corta_rutas_largas() {
        assert_eq!(carpeta_de_proyecto("/private/tmp/claude-501/x/scratchpad/f2fix/proy/nexo"), "~/…/nexo");
        assert_eq!(carpeta_de_proyecto("/Users/x/dev/nexo"), "/Users/x/dev/nexo");
    }
}

/// El árbol del equipo: cada agente sin jefe es una raíz; sus trabajadores (los que tienen ese jefe) cuelgan de ella.
pub fn arbol_de_equipos(panes: &[PaneInfo]) -> Vec<(u32, Vec<u32>)> {
    let mut arbol = Vec::new();
    for raiz in panes.iter().filter(|p| p.agent && p.manager.is_none()) {
        let hijos: Vec<u32> = panes.iter().filter(|h| h.agent && h.manager.as_deref() == Some(raiz.name.as_str())).map(|h| h.id).collect();
        if !hijos.is_empty() {
            arbol.push((raiz.id, hijos));
        }
    }
    arbol
}

/// Qué dice el mapa cuando no hay equipo. La barra lista agentes por prioridad, sin árbol: si hay agentes, se dice por
/// qué el mapa está vacío (un equipo necesita un jefe con trabajadores), en vez de un «aún no hay» que contradice la barra.
pub fn texto_sin_equipo(agentes_en_barra: usize) -> String {
    match agentes_en_barra {
        0 => "Aún no hay equipos. Levanta uno desde la paleta (⌘K).".to_string(),
        1 => "Hay 1 agente en la barra, pero ningún equipo: un equipo es un jefe con trabajadores asignados.".to_string(),
        n => format!("Hay {n} agentes en la barra, pero ningún equipo: un equipo es un jefe con trabajadores asignados."),
    }
}

/// Mapa del equipo (⌘⇧M): jefes y trabajadores con su estado en palabras. Un clic selecciona el agente.
pub fn mapa_panel(app: &App) -> Element<'_, Message> {
    let mut col = column![text("Mapa del equipo").size(theme::TITLE_SIZE).color(theme::texto())].spacing(8);
    let arbol = arbol_de_equipos(&app.panes);
    if arbol.is_empty() {
        col = col.push(text(texto_sin_equipo(app.panes.iter().filter(|p| es_en_agentes(p)).count())).size(theme::BODY_SIZE).color(theme::apagado()));
    }
    let fila = |p: &PaneInfo, prefijo: &str| -> Element<'_, Message> {
        let color = theme::status_color(p.status);
        let linea = row![
            text(prefijo.to_string()).size(theme::BODY_SIZE).color(theme::apagado()).font(theme::MONO),
            dot(color, 7.0),
            text(p.name.clone()).size(theme::BODY_SIZE).color(theme::texto()).wrapping(iced::widget::text::Wrapping::None),
            Space::with_width(Length::Fill),
            text(estado_palabras(p.status)).size(theme::SMALL_SIZE).color(color),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        theme::btn(linea).padding([6, 10]).width(Length::Fill).style(theme::row(false)).on_press(Message::SelectDesdeMapa(p.id)).into()
    };
    for (raiz, hijos) in &arbol {
        let Some(jefe) = app.panes.iter().find(|p| p.id == *raiz) else { continue };
        col = col.push(fila(jefe, "◆"));
        for (i, h) in hijos.iter().enumerate() {
            if let Some(trabajador) = app.panes.iter().find(|p| p.id == *h) {
                let rama = if i + 1 == hijos.len() { "  └─ " } else { "  ├─ " };
                col = col.push(fila(trabajador, rama));
            }
        }
    }
    col = col.push(text("⌘⇧M cierra el mapa").size(theme::SMALL_SIZE).color(theme::apagado()));
    container(col).padding(16).into()
}

#[cfg(test)]
mod mapa_tests {
    use super::*;

    /// F5: el mapa agrupa a los trabajadores bajo su jefe; un agente sin jefe ni trabajadores no es un equipo.
    #[test]
    fn el_mapa_agrupa_trabajadores_bajo_su_jefe() {
        let mut jefe = crate::tests::pane_info(1, "jefe", Status::Working);
        jefe.agent = true;
        let mut w1 = crate::tests::pane_info(2, "worker-a", Status::Idle);
        w1.manager = Some("jefe".into());
        w1.agent = true;
        let mut w2 = crate::tests::pane_info(3, "worker-b", Status::Blocked);
        w2.manager = Some("jefe".into());
        w2.agent = true;
        let suelto = crate::tests::pane_info(4, "solo", Status::Idle);
        let panes = vec![jefe, w1, w2, suelto];
        assert_eq!(arbol_de_equipos(&panes), vec![(1, vec![2, 3])], "un equipo: el jefe y sus dos trabajadores");
    }
}

