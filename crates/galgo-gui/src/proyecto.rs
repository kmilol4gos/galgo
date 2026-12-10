//! Vista de proyecto (docs/diseno-proyectos.md, paso 1). Un proyecto es un workspace con nombre (`App::explicit`). Cuando
//! el panel enfocado pertenece a uno, el cuerpo muestra:
//!
//! 1. la fila del equipo (una entrada por panel, «papel · agente»; «+N» despliega las demás; se oculta con un panel);
//! 2. una línea de aviso, solo si quien te espera no es el panel que se ve;
//! 3. la terminal del panel enfocado en una columna centrada de como mucho 96 columnas, sin borde ni cabecera.
//!
//! Decisión de los splits: en esta vista se ve un panel cada vez. Los paneles de un proyecto se eligen en la fila del
//! equipo; los splits de su pestaña se conservan y vuelven cuando el panel enfocado no pertenece a un proyecto.

use super::*;
use iced::keyboard::{key::Named, Key};
use iced::widget::{column, container, mouse_area, row, text, Space};
use crate::Menu;
use iced::{Alignment, Length};

/// Tope de columnas de la terminal de un proyecto: alto a propósito, la terminal ocupa todo el ancho como en otras terminales.
pub const COLUMNAS_MAX: f32 = 400.0;
/// Margen mínimo a cada lado de la columna.
pub const MARGEN_COLUMNA: f32 = 10.0;
/// Entradas de la fila del equipo antes de «+N».
pub const MAX_EQUIPO: usize = 5;

/// Estado de un panel como lo ve la persona. Cada uno tiene forma y palabra; la forma no depende del color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Marca {
    /// Espera una decisión tuya (lo primero que mirar).
    Espera,
    /// Falló.
    Fallo,
    /// Terminó y no se ha leído.
    Visto,
    /// Trabaja ahora.
    Trabajando,
    /// Sin nada que decidir.
    Calma,
    /// Sin hooks: no sabemos su estado. Nunca se inventa.
    SinDatos,
}

/// Marca de un panel. `sin_leer` es si su último resultado aún no se ha visto.
pub fn marca(p: &PaneInfo, sin_leer: bool) -> Marca {
    // Un bloqueo manda sobre todo, también sobre un aviso huérfano: quien espera una decisión nunca se ve como terminado.
    if p.status == Status::Blocked {
        return Marca::Espera;
    }
    // Un worker que terminó tras cerrar una tarea de otro agente: su resultado ya va a ese agente. Calma, nunca «terminó».
    if p.resuelto_para_agente && p.status == Status::Done {
        return Marca::Calma;
    }
    // Un aviso huérfano (resultado sin confirmar) se entrega solo: no es algo que pida a la persona. Se mira el estado.
    match attention::badge(p, sin_leer) {
        Some(attention::Badge::Blocked) => Marca::Espera,
        Some(attention::Badge::DoneUnread) => Marca::Visto,
        Some(attention::Badge::Orphan) | None => match p.status {
            Status::Failed => Marca::Fallo,
            Status::Working => Marca::Trabajando,
            Status::Exited => Marca::SinDatos,
            _ if p.hooked => Marca::Calma,
            _ => Marca::SinDatos,
        },
    }
}

/// La palabra que acompaña a la marca («» si no hace falta: en calma la forma basta).
pub fn palabra(m: Marca) -> &'static str {
    match m {
        Marca::Espera => "te pregunta",
        Marca::Fallo => "falló",
        Marca::Visto => "terminó",
        Marca::Trabajando => "trabajando",
        Marca::Calma => "libre",
        Marca::SinDatos => "sin datos",
    }
}

/// Color de la marca: solo como refuerzo de la forma y la palabra.
pub fn color(m: Marca) -> Color {
    match m {
        Marca::Espera => theme::bloqueado(),
        Marca::Fallo => theme::fallido(),
        Marca::Visto => theme::hecho(),
        Marca::Trabajando => theme::trabajando(),
        Marca::Calma => theme::apagado(),
        Marca::SinDatos => theme::apagado(),
    }
}

/// Forma de la marca, dibujada (sin emoji): la forma y el color van juntos y ninguno basta por sí solo.
/// «Sin datos» se explica al pasar el puntero, con su palabra.
pub fn forma(m: Marca) -> Element<'static, Message> {
    let c = color(m);
    let anillo = move |interior: bool| -> Element<'static, Message> {
        let dentro: Element<'static, Message> = if interior {
            container(Space::new(Length::Fixed(4.0), Length::Fixed(4.0)))
                .style(move |_| container::Style { background: Some(iced::Background::Color(c)), border: iced::Border { radius: 2.0.into(), ..Default::default() }, ..Default::default() })
                .into()
        } else {
            Space::new(Length::Fixed(4.0), Length::Fixed(4.0)).into()
        };
        container(dentro)
            .width(Length::Fixed(10.0))
            .height(Length::Fixed(10.0))
            .center_x(Length::Fixed(10.0))
            .center_y(Length::Fixed(10.0))
            .style(move |_| container::Style { border: iced::Border { color: c, width: 1.5, radius: 5.0.into() }, ..Default::default() })
            .into()
    };
    let figura: Element<'static, Message> = match m {
        Marca::Espera => chrome::dot(c, 8.0),
        Marca::Trabajando => anillo(true),
        Marca::Calma | Marca::SinDatos => anillo(false),
        Marca::Fallo => container(text("×").size(15.0).color(c)).width(Length::Fixed(10.0)).center_x(Length::Fixed(10.0)).into(),
        Marca::Visto => container(text("✓").size(12.0).color(c)).width(Length::Fixed(10.0)).center_x(Length::Fixed(10.0)).into(),
    };
    if m == Marca::SinDatos {
        let aviso = container(text(palabra(m)).size(theme::SMALL_SIZE).color(theme::texto())).padding([3, 8]).style(theme::overlay);
        iced::widget::tooltip(figura, aviso, iced::widget::tooltip::Position::Bottom).into()
    } else {
        figura
    }
}

/// Proyecto activo: el workspace con nombre del panel enfocado, si tiene paneles.
pub fn activa(app: &App) -> Option<String> {
    let key = focus_key(app)?;
    let tiene_paneles = app.panes.iter().any(|p| p.workspace.as_deref() == Some(key.as_str()));
    (app.explicit.contains_key(&key) && tiene_paneles).then_some(key)
}

/// Paneles de un proyecto, por número de panel (orden estable).
pub fn paneles_de<'a>(app: &'a App, key: &str) -> Vec<&'a PaneInfo> {
    let mut v: Vec<&PaneInfo> = app.panes.iter().filter(|p| p.workspace.as_deref() == Some(key)).collect();
    v.sort_by_key(|p| p.id);
    v
}

/// Marca del proyecto: la más urgente de sus paneles.
pub fn marca_proyecto(app: &App, key: &str) -> Option<Marca> {
    paneles_de(app, key).into_iter().map(|p| marca(p, app.attention.is_unread(p.id))).min()
}

/// «papel · agente»: el papel es el rol del panel, o su nombre si no tiene; el agente es su proveedor.
pub fn etiqueta_agente(app: &App, p: &PaneInfo) -> String {
    let papel = app.roles.get(&p.name).cloned().unwrap_or_else(|| p.name.clone());
    let agente = sidebar::provider(p);
    // Un shell no se nombra: el panel lleva el nombre del papel, sin «· shell».
    if papel == agente || agente == "shell" {
        papel
    } else {
        format!("{papel} · {agente}")
    }
}

/// Un panel en la fila del equipo, como tarjeta (maqueta): su nombre y, debajo, su estado en palabras con la marca.
/// Clic lo enfoca; clic derecho abre su menú. El enfocado lleva el borde de acento.
fn entrada(app: &App, p: &PaneInfo) -> Element<'static, Message> {
    let m = marca(p, app.attention.is_unread(p.id));
    let seleccionado = app.selected == Some(p.id);
    let nombre = etiqueta_agente(app, p);
    // Nombre largo: se corta con «…» y el entero sale al pasar el puntero.
    let corto = crate::sidebar::recortar(&nombre, 28);
    let texto = text(corto.clone()).size(theme::BODY_SIZE).color(if seleccionado { theme::texto() } else { theme::texto_suave() });
    let nombre_el: Element<'static, Message> = if corto != nombre {
        iced::widget::tooltip(texto, container(text(nombre.clone()).size(theme::SMALL_SIZE)).padding([4, 8]).style(theme::overlay), iced::widget::tooltip::Position::Bottom).into()
    } else {
        texto.into()
    };
    // El estado se lee en palabras, sin color como única señal («sin datos» incluido).
    let estado = row![forma(m), text(palabra(m)).size(theme::SMALL_SIZE).color(color(m))].spacing(6).align_y(Alignment::Center);
    // Una sola línea: nombre y estado juntos, para que la terminal se quede con el alto.
    let caja = row![nombre_el, estado].spacing(10).align_y(Alignment::Center).width(Length::Shrink);
    let tarjeta = container(caja).padding([4, 12]).style(move |_| container::Style {
        background: Some(iced::Background::Color(if seleccionado { theme::seleccion() } else { iced::Color::TRANSPARENT })),
        border: iced::Border { color: if seleccionado { theme::acento() } else { theme::borde() }, width: 1.0, radius: 10.0.into() },
        ..Default::default()
    });
    mouse_area(tarjeta).on_press(Message::Select(p.id)).on_right_press(Message::AbrirMenu(Menu::Contexto(p.id))).into()
}

/// Fila del equipo: una entrada por panel. Con más de `MAX_EQUIPO`, «+N» despliega la lista completa en vertical.
/// Con un solo panel no hay fila.
pub fn fila_equipo(app: &App, key: &str) -> Option<Element<'static, Message>> {
    let paneles = paneles_de(app, key);
    // Siempre visible dentro de un proyecto (también con un solo panel): ahí está «+ Agregar».
    let contenido: Element<'static, Message> = if app.equipo_extra {
        let mut lista = column![].spacing(2);
        for p in &paneles {
            lista = lista.push(entrada(app, p));
        }
        lista.into()
    } else {
        let mut fila = row![].spacing(10).align_y(Alignment::Center);
        for p in paneles.iter().take(MAX_EQUIPO) {
            fila = fila.push(entrada(app, p));
        }
        if paneles.len() > MAX_EQUIPO {
            let mas = paneles.len() - MAX_EQUIPO;
            let boton = theme::btn(text(format!("+{mas}")).size(theme::SMALL_SIZE).color(theme::texto_suave()))
                .padding([5, 10])
                .on_press(Message::ProyectoExtra);
            fila = fila.push(boton);
        }
        fila.push(agregar_boton(app)).into()
    };
    let mut pila = column![contenido].spacing(0);
    if let Some((Menu::Agregar, sel)) = app.menu.filter(|(m, _)| *m == Menu::Agregar) {
        pila = pila.push(menu_lista(app, Menu::Agregar, sel));
    }
    // Alineada con el texto de la terminal: el mismo borde que la columna.
    let fila = container(pila).padding(iced::Padding { top: 4.0, bottom: 4.0, left: 0.0, right: 0.0 }).width(Length::Fill);
    // Plegada y sin menú, mide exactamente TEAM_ROW_H: la terminal empieza donde lo calculan `grid` y `origen`.
    let plegada = !app.equipo_extra && !app.menu.is_some_and(|(m, _)| m == Menu::Agregar);
    Some(if plegada { fila.height(Length::Fixed(TEAM_ROW_H)).center_y(Length::Fixed(TEAM_ROW_H)).into() } else { fila.into() })
}

/// «+ Agregar ▾»: abre el menú de terminal y agentes instalados.
fn agregar_boton(app: &App) -> Element<'static, Message> {
    let abierto = app.menu.is_some_and(|(m, _)| m == Menu::Agregar);
    let etiqueta = text(if abierto { "+ Agregar ▴" } else { "+ Agregar ▾" }).size(theme::BODY_SIZE).color(if abierto { theme::texto() } else { theme::texto_suave() });
    let atajo = text("⌘⇧A").size(theme::SMALL_SIZE).color(theme::apagado());
    // Tarjeta como las de los agentes: la etiqueta y, debajo, el atajo.
    let tarjeta = container(row![etiqueta, atajo].spacing(8).align_y(Alignment::Center)).padding([4, 12]).style(move |_| container::Style {
        border: iced::Border { color: if abierto { theme::acento() } else { theme::borde() }, width: 1.0, radius: 10.0.into() },
        ..Default::default()
    });
    iced::widget::button(tarjeta).on_press(Message::AbrirMenu(Menu::Agregar)).padding(0).style(theme::flat).into()
}

/// La lista de un menú, debajo de la fila: el ítem elegido con el teclado va marcado.
fn menu_lista(app: &App, m: Menu, sel: usize) -> Element<'static, Message> {
    let mut lista = column![].spacing(2);
    for (i, (etiqueta, _)) in crate::items_menu(app, m).into_iter().enumerate() {
        let marcado = i == sel;
        let texto = text(etiqueta).size(theme::BODY_SIZE).color(if marcado { theme::texto() } else { theme::texto_suave() });
        let fila = row![text(if marcado { "›" } else { " " }).size(theme::BODY_SIZE).color(theme::acento()), texto].spacing(8);
        lista = lista.push(mouse_area(container(fila).padding([4, 0])).on_press(Message::MenuElegir(i)));
    }
    container(lista).padding([6, 0]).into()
}

/// Aviso de una línea: solo de quien te espera, si no es el panel que se ve. Con varios, el primero y «+N».
pub fn aviso(app: &App, key: &str) -> Option<Element<'static, Message>> {
    let otros = aviso_otros(app, key);
    match (aviso_visible(app, key), otros) {
        (Some(n), Some(o)) => Some(column![n, o].spacing(0).into()),
        (Some(n), None) => Some(n),
        (None, o) => o,
    }
}

/// El panel que se ve está bloqueado en un diálogo: se avisa encima de la terminal, con lo que hay que hacer. El aviso
/// no contesta por la persona ni roba teclas: Enter, flechas y Esc siguen yendo al agente.
fn aviso_visible(app: &App, key: &str) -> Option<Element<'static, Message>> {
    let p = app.selected.and_then(|id| paneles_de(app, key).into_iter().find(|q| q.id == id))?;
    if marca(p, app.attention.is_unread(p.id)) != Marca::Espera {
        return None;
    }
    // Si el panel no corre un agente reconocible (un shell), se nombra por su papel, nunca por «shell».
    let agente = match crate::sidebar::provider(p) {
        a if a == "shell" => app.roles.get(&p.name).cloned().unwrap_or_else(|| p.name.clone()),
        a => a,
    };
    let linea = row![
        text(format!("{agente} te está preguntando algo.")).size(theme::BODY_SIZE).color(theme::texto()),
        text("Responde aquí abajo con ↑ ↓ y Enter.").size(theme::BODY_SIZE).color(theme::texto_suave()),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    Some(
        container(linea)
            .padding([8, 12])
            .width(Length::Fill)
            .style(|_| container::Style {
                border: iced::Border { color: theme::bloqueado(), width: 1.0, radius: theme::RADIUS.into() },
                ..Default::default()
            })
            .into(),
    )
}

/// Los paneles de este proyecto que esperan una decisión y no se ven: se nombran con un clic para ir a ellos.
fn aviso_otros(app: &App, key: &str) -> Option<Element<'static, Message>> {
    let esperan: Vec<&PaneInfo> = paneles_de(app, key)
        .into_iter()
        .filter(|p| app.selected != Some(p.id) && marca(p, app.attention.is_unread(p.id)) == Marca::Espera)
        .collect();
    let primero = esperan.first()?;
    let resto = esperan.len() - 1;
    let mut texto = format!("{} necesita tu decisión", etiqueta_agente(app, primero));
    if resto > 0 {
        texto.push_str(&format!("  +{resto}"));
    }
    let linea = row![chrome::dot(theme::bloqueado(), 7.0), text(texto).size(theme::BODY_SIZE).color(theme::texto_suave())]
        .spacing(8)
        .align_y(Alignment::Center);
    Some(mouse_area(container(linea).padding(iced::Padding { top: 6.0, bottom: 6.0, left: 0.0, right: 0.0 }).width(Length::Fill)).on_press(Message::Select(primero.id)).into())
}

/// Alto de la cabecera de la vista (fila del equipo y aviso), para dimensionar la terminal.
/// Altura fija de la fila del equipo (lo que ocupa la primera línea de la vista de proyecto).
const TEAM_ROW_H: f32 = 36.0;
/// Hueco fijo bajo la terminal para el pie del encargo (vacío si no hay encargo). Así el tamaño de la terminal no depende
/// de encargos ni de avisos: solo de la ventana y de la fila del equipo.
pub const PIE_H: f32 = 26.0;
/// Aire encima y debajo de la terminal del proyecto: poco, como en otras terminales.
const PAD_TERMINAL: f32 = 6.0;

/// Alto de la fila de la pista de «cd» (terminal recién creada), que va encima de la terminal.
pub const PISTA_H: f32 = 30.0;

pub fn alto_cabecera(app: &App, key: &str) -> f32 {
    // La fila del equipo siempre ocupa su línea; el menú «+ Agregar» abierto añade sus ítems debajo.
    let equipo = TEAM_ROW_H + if app.equipo_extra { paneles_de(app, key).len() as f32 * 26.0 } else { 0.0 };
    let pista = if chrome::pista_en_proyecto(app, key) { PISTA_H } else { 0.0 };
    // Solo el «+ Agregar» ocupa filas; el contextual flota sobre la barra y no mueve nada.
    let menu = match app.menu {
        Some((Menu::Agregar, _)) => 16.0 + crate::items_menu(app, Menu::Agregar).len() as f32 * 26.0,
        _ => 0.0,
    };
    // Los avisos van superpuestos y el pie del encargo en su hueco fijo (PIE_H): ninguno mueve el tamaño de la terminal.
    let aviso = 0.0;
    // El pie del encargo ya tiene su hueco fijo (PIE_H): no se resta otra vez.
    equipo + menu + aviso + pista
}

/// Mover una elección `delta` posiciones dentro de `n`, dando la vuelta (para menús con el teclado).
pub fn mover(actual: usize, delta: isize, n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    (actual as isize + delta).rem_euclid(n as isize) as usize
}

/// Atajos de proyecto. ⌘1…⌘9 eligen el proyecto n-ésimo de la barra lateral (maqueta v2); ⌥1…⌥9 eligen la pestaña
/// n-ésima de la fila (en la ventana, no aquí). ⌘J salta a quien espera; Ctrl+Tab vuelve al panel anterior; ⌘⌥←/→
/// cambian de proyecto.
pub fn atajo(app: &App, key: &Key, mods: iced::keyboard::Modifiers) -> Option<Message> {
    if mods.control() && matches!(key, Key::Named(Named::Tab)) {
        return Some(Message::PanelAnterior);
    }
    if !mods.command() {
        return None;
    }
    match key {
        Key::Character(c) => {
            let letra = c.as_str().to_lowercase();
            if letra == "j" && !mods.alt() && !mods.shift() {
                return Some(Message::SaltarAEspera);
            }
            // ⌘⇧W: cierra el proyecto activo (con confirmación Enter si tiene paneles vivos o resultados sin leer).
            if letra == "w" && mods.shift() && !mods.alt() {
                return activa(app).map(Message::CloseWorkspace);
            }
            // «+ Agregar» (⌘⇧A): abre su menú en el proyecto activo, donde está la fila del equipo.
            if letra == "a" && mods.shift() && !mods.alt() && activa(app).is_some() {
                return Some(Message::AbrirMenu(Menu::Agregar));
            }
            // ⌘1…⌘9: proyecto n-ésimo de la barra lateral (con o sin proyecto activo).
            let n: usize = letra.parse().ok()?;
            (!mods.alt() && (1..=9).contains(&n)).then_some(Message::SelectProyecto(n - 1))
        }
        Key::Named(Named::ArrowLeft) if mods.alt() => Some(Message::ProyectoVecino(-1)),
        Key::Named(Named::ArrowRight) if mods.alt() => Some(Message::ProyectoVecino(1)),
        _ => None,
    }
}

/// Pista de un proyecto recién creado, sobre su primer shell: hasta la primera orden que se escribe en él.
/// El pie del encargo en curso entre agentes del proyecto: la línea de la izquierda y «cuando termine» a la derecha.
fn encargo_pie(app: &App, key: &str) -> Option<Element<'static, Message>> {
    let nombres: Vec<String> = paneles_de(app, key).iter().map(|p| p.name.clone()).collect();
    let Some(t) = encargo::abiertas(&app.tareas, &nombres).into_iter().next() else {
        // Sin encargo abierto: la pregunta pendiente del proyecto, si la hay.
        let q = encargo::pregunta_pendiente(&app.preguntas, &nombres)?;
        let izquierda = text(encargo::linea_pregunta(q)).size(theme::SMALL_SIZE + 1.0).color(theme::texto_suave());
        let derecha = text(format!("La respuesta le llegará a {}", q["de"].as_str().unwrap_or("?"))).size(theme::SMALL_SIZE).color(theme::apagado());
        return Some(container(row![izquierda, Space::with_width(Length::Fill), derecha].spacing(14).align_y(Alignment::Center)).padding([8, 0]).width(Length::Fill).into());
    };
    let izquierda = text(encargo::linea(t)).size(theme::SMALL_SIZE + 1.0).color(theme::texto_suave());
    let derecha = text(encargo::cierre(t)).size(theme::SMALL_SIZE).color(theme::apagado());
    Some(
        container(row![izquierda, Space::with_width(Length::Fill), derecha].spacing(14).align_y(Alignment::Center))
            .padding([8, 0])
            .width(Length::Fill)
            .into(),
    )
}


/// Ancho máximo de la columna en píxeles: 96 columnas de celda más el margen interior.
pub fn ancho_columna() -> f32 {
    COLUMNAS_MAX * cell_w()
}

/// Cuadrícula (filas, columnas) de la terminal de un proyecto: el PTY se dimensiona a la columna, no a la pestaña.
pub fn grid(app: &App, key: &str) -> (u16, u16) {
    let rect = terminal_area(app.window, alto_cabecera(app, key), PIE_H);
    let ancho = (rect.w - 2.0 * MARGEN_COLUMNA).min(ancho_columna()).max(0.0);
    let filas = ((rect.h - 2.0 * PAD_TERMINAL) / line_h()).floor().max(5.0) as u16;
    let cols = (ancho / cell_w()).floor().max(20.0) as u16;
    (filas, cols.saturating_sub(COLS_MARGIN).max(20))
}

/// Origen (x, y) del primer carácter de la terminal del proyecto: el mismo rectángulo que `grid`, así el clic cae en la
/// celda que se ve.
pub fn origen(app: &App, key: &str) -> (f32, f32) {
    let rect = terminal_area(app.window, alto_cabecera(app, key), PIE_H);
    (rect.x + MARGEN_COLUMNA, rect.y + PAD_TERMINAL)
}

/// La terminal del panel enfocado, sin borde ni cabecera: el mismo dibujo que un panel, sin su marco.
fn terminal<'a>(app: &'a App) -> Element<'a, Message> {
    let Some(id) = app.selected else { return chrome::vacio_terminal() };
    if let Some(p) = app.panes.iter().find(|p| p.id == id).filter(|p| p.status == Status::Exited) {
        return chrome::fantasma_view(p);
    }
    match shown(app) {
        Some(snap) => {
            let style = if app.focused { CursorStyle::Blink } else { CursorStyle::Idle };
            let resaltes = resaltes_de(app, snap);
            screen_view(id, snap, app.sel, style, &resaltes)
        }
        None => chrome::vacio_terminal(),
    }
}

/// Cuerpo de la vista de proyecto: fila del equipo, aviso y terminal en la columna centrada.
pub fn vista<'a>(app: &'a App, key: &str) -> Element<'a, Message> {
    let mut pila = column![].spacing(0).height(Length::Fill);
    if let Some(f) = fila_equipo(app, key) {
        pila = pila.push(f);
    }
    // La pista de «cd» de una terminal recién creada va encima de la terminal, que empieza debajo.
    if chrome::pista_en_proyecto(app, key) {
        pila = pila.push(chrome::pista_cd_view());
    }
    // Sin margen horizontal: el texto de la terminal empieza en el mismo borde que la fila y el aviso.
    pila = pila.push(container(terminal(app)).padding(iced::Padding { top: PAD_TERMINAL, bottom: PAD_TERMINAL, left: 0.0, right: 0.0 }).width(Length::Fill).height(Length::Fill));
    // Pie del encargo en un hueco fijo de PIE_H (vacío si no hay encargo abierto): nunca mueve la terminal.
    let pie: Element<'a, Message> = match encargo_pie(app, key) {
        Some(p) => container(p).width(Length::Fill).height(Length::Fixed(PIE_H)).into(),
        None => Space::with_height(PIE_H).into(),
    };
    pila = pila.push(pie);
    let columna: Element<'a, Message> = container(pila).max_width(ancho_columna()).height(Length::Fill).into();
    // Los avisos se superponen bajo la fila del equipo: no empujan nada.
    let columna: Element<'a, Message> = match aviso(app, key) {
        Some(a) => iced::widget::stack(vec![
            columna,
            container(a).width(Length::Fill).height(Length::Fill).padding(iced::Padding { top: TEAM_ROW_H, right: 0.0, bottom: 0.0, left: 0.0 }).into(),
        ])
        .into(),
        None => columna,
    };
    container(columna)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding { top: 0.0, bottom: 0.0, left: MARGEN_COLUMNA, right: MARGEN_COLUMNA })
        .align_x(iced::alignment::Horizontal::Center)
        .style(theme::surface(theme::superficie()))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_bloqueo_con_aviso_huerfano_sigue_siendo_espera() {
        let mut p = panel(1, Status::Blocked, true);
        p.orphan = true;
        assert_eq!(marca(&p, false), Marca::Espera);
    }

    #[test]
    fn un_worker_resuelto_para_agente_cuenta_en_calma_aunque_no_se_haya_visto() {
        let mut p = panel(1, Status::Done, true);
        p.resuelto_para_agente = true;
        assert_eq!(marca(&p, true), Marca::Calma, "su resultado va al agente que lo delegó: no te necesita");
        p.status = Status::Failed;
        assert_eq!(marca(&p, true), Marca::Fallo, "falló: sigue igual");
    }

    fn panel(id: u32, estado: Status, hooked: bool) -> PaneInfo {
        let mut p = crate::tests::pane_info(id, "x", estado);
        p.hooked = hooked;
        p
    }

    /// Un panel con su estado se traduce a una marca; sin hooks, el estado en reposo es «sin datos», nunca «calma».
    #[test]
    fn la_marca_sigue_al_estado_y_nunca_inventa() {
        assert_eq!(marca(&panel(1, Status::Blocked, true), false), Marca::Espera);
        assert_eq!(marca(&panel(2, Status::Failed, true), false), Marca::Fallo);
        assert_eq!(marca(&panel(3, Status::Done, true), true), Marca::Visto, "terminó y sin leer");
        assert_eq!(marca(&panel(4, Status::Done, true), false), Marca::Calma, "terminó y leído");
        assert_eq!(marca(&panel(5, Status::Working, true), false), Marca::Trabajando);
        assert_eq!(marca(&panel(6, Status::Idle, true), false), Marca::Calma);
        assert_eq!(marca(&panel(7, Status::Idle, false), false), Marca::SinDatos, "sin hooks no sabemos");
    }

    /// La marca del proyecto es la más urgente de sus paneles: te espera gana a todo.
    #[test]
    fn el_proyecto_muestra_lo_mas_urgente() {
        assert!(Marca::Espera < Marca::Fallo && Marca::Fallo < Marca::Visto && Marca::Visto < Marca::Trabajando);
        assert!(Marca::Trabajando < Marca::Calma && Marca::Calma < Marca::SinDatos);
    }

    /// Cada estado se lee en palabras, también «libre» y «sin datos» (maqueta: te pregunta, trabajando, libre, terminó).
    #[test]
    fn cada_estado_se_lee_en_palabras() {
        assert_eq!(palabra(Marca::Espera), "te pregunta");
        assert_eq!(palabra(Marca::Fallo), "falló");
        assert_eq!(palabra(Marca::Visto), "terminó");
        assert_eq!(palabra(Marca::Trabajando), "trabajando");
        assert_eq!(palabra(Marca::Calma), "libre");
        assert_eq!(palabra(Marca::SinDatos), "sin datos");
    }

    /// La fila del equipo no aparece con un solo panel.
    /// La fila del equipo está siempre dentro de un proyecto, también con un solo panel: ahí vive «+ Agregar».
    #[test]
    fn la_fila_del_equipo_esta_siempre_con_un_panel() {
        let mut app = App::default();
        let mut p = panel(1, Status::Idle, true);
        p.workspace = Some("plataforma".into());
        app.panes.push(p);
        assert!(fila_equipo(&app, "plataforma").is_some());
        assert!(alto_cabecera(&app, "plataforma") >= 34.0);
    }

    fn con_proyecto(app: &mut App, id: u32, estado: Status) {
        let mut p = crate::tests::pane_info(id, "agente", estado);
        p.hooked = true;
        p.workspace = Some("plataforma".into());
        app.panes.push(p);
    }

    /// ⌘n elige el proyecto n-ésimo de la barra lateral (con o sin proyecto activo). Ya no elige agente.
    #[test]
    fn cmd_numero_elige_proyecto_de_la_barra() {
        use iced::keyboard::Modifiers;
        let mut app = App::default();
        app.explicit.insert("plataforma".into(), "/tmp/p".into());
        con_proyecto(&mut app, 1, Status::Idle);
        con_proyecto(&mut app, 2, Status::Idle);
        app.selected = Some(1);
        app.layouts.new_tab("plataforma", 1);
        app.layouts.new_tab("plataforma", 2);
        let tecla = Key::Character("2".into());
        assert!(matches!(atajo(&app, &tecla, Modifiers::COMMAND), Some(Message::SelectProyecto(1))), "⌘2 es el proyecto 2");
        let sin = App::default();
        assert!(matches!(atajo(&sin, &tecla, Modifiers::COMMAND), Some(Message::SelectProyecto(1))), "también sin proyecto activo"); 
        assert!(atajo(&app, &tecla, Modifiers::ALT).is_none(), "⌥2 (sin ⌘) lo atiende la ventana: pestaña 2"); 
    }

    /// ⌘J salta a quien espera y rota entre varios; Ctrl+Tab vuelve al panel anterior.
    #[test]
    fn cmd_j_rota_entre_quien_espera_y_ctrl_tab_vuelve() {
        let mut app = App::default();
        app.explicit.insert("plataforma".into(), "/tmp/p".into());
        con_proyecto(&mut app, 1, Status::Idle);
        con_proyecto(&mut app, 2, Status::Blocked);
        con_proyecto(&mut app, 3, Status::Blocked);
        app.layouts.new_tab("plataforma", 1);
        app.layouts.new_tab("plataforma", 2);
        app.layouts.new_tab("plataforma", 3);
        let _ = crate::update(&mut app, Message::Select(1));
        let _ = crate::update(&mut app, Message::SaltarAEspera);
        assert_eq!(app.selected, Some(2));
        let _ = crate::update(&mut app, Message::SaltarAEspera);
        assert_eq!(app.selected, Some(3), "rota al siguiente que espera");
        let _ = crate::update(&mut app, Message::SaltarAEspera);
        assert_eq!(app.selected, Some(2), "y vuelve");
        let _ = crate::update(&mut app, Message::PanelAnterior);
        assert_eq!(app.selected, Some(3), "Ctrl+Tab vuelve al anterior");
        assert!(matches!(atajo(&app, &Key::Named(Named::Tab), iced::keyboard::Modifiers::CTRL), Some(Message::PanelAnterior)));
    }

    /// Cerrar un proyecto con un resultado sin leer no lo cierra en silencio: el diálogo lo nombra y ofrece descartarlo.
    /// Cancelar deja todo como estaba; confirmar cierra y descarta (sin diálogo previo, no se pierde nada más).
    #[test]
    fn cerrar_con_resultado_sin_leer_pide_descartarlo() {
        let mut app = App::default();
        app.explicit.insert("plataforma".into(), "/tmp/p".into());
        con_proyecto(&mut app, 1, Status::Exited);
        app.panes[0].resultado_pendiente = Some("revisión lista".into());
        let _ = crate::update(&mut app, Message::CloseWorkspace("plataforma".into()));
        assert!(app.explicit.contains_key("plataforma"), "el proyecto sigue hasta confirmar");
        assert_eq!(app.cerrar_proyecto.as_deref(), Some("plataforma"), "el diálogo pregunta");
        assert!(app.cerrar_proyecto_descarte, "el diálogo ofrece descartar el resultado");
        let _ = crate::update(&mut app, Message::CancelCloseWorkspace);
        assert!(app.explicit.contains_key("plataforma") && !app.cerrar_proyecto_descarte, "cancelar no cambia nada");
        let _ = crate::update(&mut app, Message::CloseWorkspace("plataforma".into()));
        let _ = crate::update(&mut app, Message::ConfirmCloseWorkspace);
        assert!(!app.explicit.contains_key("plataforma"), "confirmar cierra el proyecto");
        assert!(!app.cerrar_proyecto_descarte, "el permiso se gasta al cerrar");
    }

    /// ⌘⇧W cierra el proyecto activo (pasa por el mismo diálogo); sin proyecto activo no hace nada.
    #[test]
    fn cmd_shift_w_cierra_el_proyecto_activo() {
        let mut app = App::default();
        app.explicit.insert("plataforma".into(), "/tmp/p".into());
        con_proyecto(&mut app, 1, Status::Idle);
        app.selected = Some(1);
        app.layouts.sync_nombrado(&crate::pane_nombres(&app));
        let cmd_shift = iced::keyboard::Modifiers::COMMAND | iced::keyboard::Modifiers::SHIFT;
        assert!(matches!(atajo(&app, &Key::Character("W".into()), cmd_shift), Some(Message::CloseWorkspace(k)) if k == "plataforma"));
        let sin_proyecto = App::default();
        assert!(atajo(&sin_proyecto, &Key::Character("W".into()), cmd_shift).is_none());
    }

    /// «+ Agregar» ofrece Terminal y solo los agentes instalados en el PATH del daemon; se elige con el teclado.
    #[test]
    fn agregar_ofrece_terminal_y_los_agentes_instalados() {
        let mut app = App::default();
        app.explicit.insert("plataforma".into(), "/tmp/p".into());
        con_proyecto(&mut app, 1, Status::Idle);
        app.selected = Some(1);
        app.programas = vec!["pi".into()];
        let etiquetas: Vec<String> = crate::items_menu(&app, Menu::Agregar).into_iter().map(|(e, _)| e).collect();
        assert_eq!(etiquetas, vec!["Terminal  ⌘T".to_string(), "PI".to_string()], "claude y opencode no están instalados");
        let _ = crate::update(&mut app, Message::AbrirMenu(Menu::Agregar));
        assert_eq!(app.menu, Some((Menu::Agregar, 0)));
        let _ = crate::update(&mut app, Message::MenuMover(1));
        assert_eq!(app.menu, Some((Menu::Agregar, 1)), "las flechas mueven la elección");
        let _ = crate::update(&mut app, Message::MenuMover(1));
        assert_eq!(app.menu, Some((Menu::Agregar, 0)), "y dan la vuelta");
        let _ = crate::update(&mut app, Message::MenuElegir(0));
        assert!(app.menu.is_none(), "elegir cierra el menú");
    }

    /// El menú contextual de un panel ofrece renombrar, mover a cada OTRO proyecto y cerrar; renombrar cambia el papel
    /// que se muestra. Un panel fuera de su proyecto (pestaña suelta) sigue teniendo el mismo menú.
    #[test]
    fn menu_contextual_de_panel_renombra_mueve_y_cierra() {
        let mut app = App::default();
        app.explicit.insert("plataforma".into(), "/tmp/p".into());
        app.explicit.insert("optica".into(), "/tmp/o".into());
        con_proyecto(&mut app, 1, Status::Idle);
        app.layouts.new_tab("plataforma", 1);
        let etiquetas: Vec<String> = crate::items_menu(&app, Menu::Contexto(1)).into_iter().map(|(e, _)| e).collect();
        assert!(etiquetas.contains(&"Renombrar…".to_string()));
        assert!(etiquetas.contains(&"Mover a «optica»".to_string()));
        assert!(!etiquetas.contains(&"Mover a «plataforma»".to_string()), "no a su propio proyecto");
        assert!(etiquetas.contains(&"Cerrar panel".to_string()));
        let _ = crate::update(&mut app, Message::RenombrarPapel(1));
        assert_eq!(app.papel_en_edicion.as_ref().map(|(id, _)| *id), Some(1));
        app.papel_en_edicion = Some((1, "jefe".into()));
        let _ = crate::update(&mut app, Message::PapelConfirmado);
        assert_eq!(app.roles.get("agente").map(String::as_str), Some("jefe"));
        assert_eq!(etiqueta_agente(&app, &app.panes[0]), "jefe", "el papel nuevo se muestra, sin «· shell»");
        let suelto = App::default();
        assert!(crate::items_menu(&suelto, Menu::Contexto(9)).iter().any(|(e, _)| e == "Cerrar panel"));
    }

    /// Un panel nuevo de un proyecto nace con el tamaño de su columna (no con el de la ventana), y uno sin proyecto con
    /// el de la ventana: así el PTY no se redimensiona enseguida.
    #[test]
    fn el_panel_nuevo_nace_con_el_tamano_de_su_sitio() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        app.explicit.insert("plataforma".into(), "/tmp/p".into());
        assert_eq!(crate::tamano_nuevo(&app, Some("plataforma")), grid(&app, "plataforma"));
        assert_eq!(crate::tamano_nuevo(&app, None), crate::grid_for(app.window));
        assert_eq!(crate::tamano_nuevo(&app, Some("sin-proyecto")), crate::grid_for(app.window), "una clave que no es proyecto cuenta como ventana");
    }

    /// El panel visible bloqueado en un diálogo se avisa encima de la terminal; el aviso ocupa su altura.
    #[test]
    fn el_panel_visible_bloqueado_se_avisa_y_reserva_su_altura() {
        let mut app = App { window: (1100.0, 700.0), ..Default::default() };
        app.explicit.insert("prueba".into(), "/tmp".into());
        let mut p = crate::tests::pane_info(1, "claude", Status::Working);
        p.workspace = Some("prueba".into());
        app.panes.push(p);
        app.selected = Some(1);
        let sin_aviso = alto_cabecera(&app, "prueba");
        let grid_sin_aviso = grid(&app, "prueba");
        assert!(aviso_visible(&app, "prueba").is_none(), "trabajando: sin aviso");
        app.panes[0].status = Status::Blocked;
        assert!(aviso_visible(&app, "prueba").is_some(), "el aviso sale para el panel visible");
        assert_eq!(alto_cabecera(&app, "prueba"), sin_aviso, "el aviso se superpone: no reserva altura a la terminal");
        assert_eq!(grid(&app, "prueba"), grid_sin_aviso, "ni el PTY cambia de filas con el aviso");
    }
}
