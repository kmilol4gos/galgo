//! Piezas de la barra lateral: la fila de un agente (insignia de su programa con la marca de su estado, nombre entero
//! y, si cabe, una segunda línea tenue con el estado y la tarea), la cabecera ligera de un proyecto (conteo, aviso de
//! atención y «+» al pasar el puntero) y el riel compacto (siglas por proyecto y una insignia por agente).
//!
//! El estado nunca va solo por color: cada uno tiene su forma en la esquina de la insignia (! te necesita, ● trabajando,
//! ✓ terminó, × falló; libre sin marca) y su palabra en la segunda línea o en el tooltip.

use super::*;
use iced::widget::{column, container, mouse_area, row, scrollable, stack, text, tooltip, Space};
use iced::{Alignment, Background, Border};

/// Color de marca de Codex (no hay constante en el tema: los otros tres sí).
const MARCA_CODEX: Color = Color { r: 0.56, g: 0.66, b: 0.80, a: 1.0 };
/// Alto de una fila de agente de una línea y de dos.
pub const FILA_1: f32 = 26.0;
pub const FILA_2: f32 = 40.0;
/// Alto de la cabecera de un proyecto y aire entre proyectos.
pub const CABECERA: f32 = 28.0;
pub const ENTRE: f32 = 6.0;
/// Ancho medio de un carácter en proporción al tamaño de letra (SF Pro, medido en las capturas: 12,5 px ≈ 5,3 px por
/// carácter): para recortar con «…» en vez de cortar la letra. Un poco por encima, para no pasarse.
const ANCHO_CHAR: f32 = 0.47;

/// Estado de un agente tal como lo lee la persona.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estado {
    TeNecesita,
    Trabajando,
    SinLeer,
    Termino,
    Fallo,
    Libre,
    /// Un agente sin hooks: no sabemos su estado (nunca se inventa).
    SinDatos,
    Cerrado,
}

impl Estado {
    pub fn palabra(self) -> &'static str {
        match self {
            Estado::TeNecesita => "te necesita",
            Estado::Trabajando => "trabajando",
            Estado::SinLeer => "terminó, sin leer",
            Estado::Termino => "terminó",
            Estado::Fallo => "falló",
            Estado::Libre => "libre",
            Estado::SinDatos => "sin datos",
            Estado::Cerrado => "cerrado",
        }
    }
    /// La forma de su marca: distinta para cada estado que pide algo (no depende del color).
    pub fn marca(self) -> Option<&'static str> {
        match self {
            Estado::TeNecesita => Some("!"),
            Estado::Trabajando => Some("●"),
            Estado::SinLeer | Estado::Termino => Some("✓"),
            Estado::Fallo => Some("×"),
            Estado::SinDatos => Some("?"),
            Estado::Libre | Estado::Cerrado => None,
        }
    }
    pub fn color(self) -> Color {
        match self {
            Estado::TeNecesita => theme::bloqueado(),
            Estado::Trabajando => theme::trabajando(),
            Estado::SinLeer => theme::acento(),
            Estado::Termino => theme::hecho(),
            Estado::Fallo => theme::fallido(),
            Estado::Libre | Estado::SinDatos | Estado::Cerrado => theme::apagado(),
        }
    }
    /// Pide la mirada de la persona: su segunda línea se muestra siempre.
    pub fn urgente(self) -> bool {
        matches!(self, Estado::TeNecesita | Estado::Fallo)
    }
}

/// El estado de la fila, de la misma marca que usa el resto de la app (`proyecto::marca`): un bloqueo manda, un
/// resultado ya encaminado a otro agente es calma, y un agente sin hooks es «sin datos». Una terminal sin hooks, libre.
pub fn estado(app: &App, p: &PaneInfo) -> Estado {
    use crate::proyecto::Marca;
    match crate::proyecto::marca(p, app.attention.is_unread(p.id)) {
        Marca::Espera => Estado::TeNecesita,
        Marca::Fallo => Estado::Fallo,
        Marca::Visto => Estado::SinLeer,
        Marca::Trabajando => Estado::Trabajando,
        Marca::Calma if p.status == Status::Done => Estado::Termino,
        Marca::Calma => Estado::Libre,
        Marca::SinDatos if p.status == Status::Exited => Estado::Cerrado,
        Marca::SinDatos if programa(p) == "shell" => Estado::Libre,
        Marca::SinDatos => Estado::SinDatos,
    }
}

/// Programa del panel en una palabra (la insignia lo muestra una sola vez): claude, codex, pi, opencode o shell.
pub fn programa(p: &PaneInfo) -> String {
    let prov = sidebar::provider(p);
    if prov.starts_with("terminal") { "shell".into() } else { prov }
}

/// Glifo y color de la insignia de un programa.
pub fn glifo(programa: &str) -> (&'static str, Option<Color>) {
    match programa {
        "claude" => ("✳", Some(theme::MARCA_CLAUDE)),
        "pi" => ("π", Some(theme::MARCA_PI)),
        "opencode" => ("{}", Some(theme::MARCA_OPENCODE)),
        "codex" => ("◎", Some(MARCA_CODEX)),
        _ => (">_", None),
    }
}

/// Insignia redonda del programa (`lado` px) con la marca del estado en la esquina inferior derecha.
pub fn insignia<'a>(prog: &str, est: Estado, lado: f32) -> Element<'a, Message> {
    let (g, marca) = glifo(prog);
    let (fondo, letra) = match marca {
        Some(c) => (c, theme::SOBRE_MARCA),
        None => (theme::paleta().term_bg, theme::paleta().ansi[2]),
    };
    let tam = if g.chars().count() > 1 { lado * 0.45 } else { lado * 0.68 };
    let circulo = container(text(g).size(tam).color(letra).font(theme::MONO))
        .width(Length::Fixed(lado))
        .height(Length::Fixed(lado))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: Some(Background::Color(fondo)),
            border: Border { color: theme::borde(), width: if marca.is_none() { 1.0 } else { 0.0 }, radius: (lado / 2.0).into() },
            ..Default::default()
        });
    let esquina: Element<'a, Message> = match est.marca() {
        Some(m) => {
            let d = (lado * 0.5).max(10.0);
            let c = est.color();
            let sobre = if est == Estado::Trabajando { c } else { theme::lateral() };
            let punto = container(text(m).size(d * 0.72).color(sobre).font(iced::Font { weight: iced::font::Weight::Bold, ..theme::UI_FONT }))
                .width(Length::Fixed(d))
                .height(Length::Fixed(d))
                .align_x(Alignment::Center)
                .align_y(Alignment::Center)
                .style(move |_| container::Style {
                    // Trabajando: un punto lleno (el glifo del mismo color lo rellena); el resto, su signo sobre el color.
                    background: Some(Background::Color(c)),
                    border: Border { color: theme::lateral(), width: 1.5, radius: (d / 2.0).into() },
                    ..Default::default()
                });
            container(punto).width(Length::Fixed(lado + 3.0)).height(Length::Fixed(lado + 3.0)).align_x(Alignment::End).align_y(Alignment::End).into()
        }
        None => Space::new(Length::Fixed(lado + 3.0), Length::Fixed(lado + 3.0)).into(),
    };
    stack![container(circulo).width(Length::Fixed(lado + 3.0)).height(Length::Fixed(lado + 3.0)), esquina].into()
}

/// Texto del tooltip de un agente: nombre, programa y estado, la tarea y la carpeta.
pub fn tooltip_texto(app: &App, p: &PaneInfo) -> String {
    let nombre = app.roles.get(&p.name).cloned().unwrap_or_else(|| p.name.clone());
    let mut t = format!("{nombre}\n{} · {}", programa(p), estado(app, p).palabra());
    if let Some(titulo) = p.title.as_deref().filter(|s| !s.trim().is_empty()) {
        t.push('\n');
        t.push_str(titulo);
    }
    if let Some(c) = p.cwd.as_deref() {
        t.push('\n');
        t.push_str(&chrome::tilde(c));
    }
    t
}

/// La segunda línea de una fila: «te necesita · tarea», o la tarea, o el estado.
pub fn segunda_linea(app: &App, p: &PaneInfo) -> String {
    let est = estado(app, p);
    let titulo = p.title.as_deref().map(str::trim).filter(|s| !s.is_empty());
    match titulo {
        Some(t) if est == Estado::Libre => t.to_string(),
        Some(t) => format!("{} · {t}", est.palabra()),
        None => est.palabra().to_string(),
    }
}

/// ¿Caben todas las filas con su segunda línea? Si no, solo la llevan las urgentes y la enfocada con tarea.
pub fn holgado(alto: f32, agentes: usize, proyectos: usize) -> bool {
    agentes as f32 * FILA_2 + proyectos as f32 * (CABECERA + ENTRE) <= alto
}

/// Lleva segunda línea esta fila.
pub fn con_segunda(app: &App, p: &PaneInfo, holgado: bool) -> bool {
    holgado || estado(app, p).urgente() || (app.selected == Some(p.id) && p.title.as_deref().is_some_and(|t| !t.trim().is_empty()))
}

/// Recorta a `px` de ancho con «…», para letra de `tam` px.
pub fn recortar_px(s: &str, px: f32, tam: f32) -> String {
    sidebar::recortar(s, ((px / (tam * ANCHO_CHAR)).floor() as usize).max(3))
}

/// Alto que tiene la lista de la barra para filas (la ventana menos la barra de arriba, el título, el pie y márgenes).
pub fn alto_lista(app: &App) -> f32 {
    (app.window.1 - 44.0 - 24.0 - 30.0 - 40.0 - 36.0).max(0.0)
}

/// Fila de un agente en la barra ancha.
pub fn fila_agente<'a>(app: &'a App, p: &PaneInfo, holgado: bool) -> Element<'a, Message> {
    let enfocado = app.selected == Some(p.id);
    let est = estado(app, p);
    let dos = con_segunda(app, p, holgado);
    let ancho_texto = barra_ancho() - 16.0 - 18.0 - 23.0 - 8.0 - 10.0;
    let nombre: Element<'a, Message> = match app.papel_en_edicion.as_ref().filter(|(id, _)| *id == p.id) {
        Some((_, texto)) => crate::edicion::campo(texto, 12.5, 20.0, app.seleccion_edicion, app.aviso_edicion, Message::EdicionDentro(true), Message::EdicionDentro(false)),
        None => {
            let n = app.roles.get(&p.name).cloned().unwrap_or_else(|| p.name.clone());
            let peso = if enfocado { iced::font::Weight::Semibold } else { iced::font::Weight::Normal };
            text(recortar_px(&n, ancho_texto, 12.5))
                .size(12.5)
                .font(iced::Font { weight: peso, ..theme::UI_FONT })
                .color(if enfocado || est.urgente() { theme::texto() } else { theme::texto_suave() })
                .wrapping(iced::widget::text::Wrapping::None)
                .into()
        }
    };
    let mut textos = column![nombre].spacing(1);
    if dos {
        let linea = segunda_linea(app, p);
        let color = if est == Estado::Libre { theme::apagado() } else { est.color() };
        textos = textos.push(text(recortar_px(&linea, ancho_texto, 11.0)).size(11.0).color(color).wrapping(iced::widget::text::Wrapping::None));
    }
    let fila = row![insignia(&programa(p), est, 18.0), textos.width(Length::Fill)].spacing(8).align_y(Alignment::Center);
    let celda = container(fila)
        .padding(iced::Padding { top: 0.0, bottom: 0.0, left: 18.0, right: 10.0 })
        .height(Length::Fixed(if dos { FILA_2 } else { FILA_1 }))
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            background: if enfocado { Some(Background::Color(theme::seleccion())) } else { None },
            border: Border { radius: 6.0.into(), ..Default::default() },
            ..Default::default()
        });
    let fila = mouse_area(celda).on_press(Message::BarraClicAgente(p.id)).on_enter(Message::AgenteSobre(p.id)).on_right_press(Message::AbrirMenu(crate::Menu::Contexto(p.id)));
    let fila: Element<'a, Message> = tooltip(fila, container(text(tooltip_texto(app, p)).size(theme::SMALL_SIZE)).padding([4, 8]).style(theme::overlay), tooltip::Position::Right).into();
    con_insercion(app, p.id, fila)
}

/// Arrastrando: la línea de inserción encima de la fila delante de la que caería lo arrastrado.
pub fn con_insercion<'a>(app: &App, id: u32, fila: Element<'a, Message>) -> Element<'a, Message> {
    if app.destino_arrastre != Some(crate::Destino::Antes(id)) {
        return fila;
    }
    let linea = container(Space::new(Length::Fill, Length::Fixed(2.0))).style(|_| container::Style { background: Some(Background::Color(theme::acento())), border: Border { radius: 1.0.into(), ..Default::default() }, ..Default::default() });
    column![linea, fila].into()
}

/// Cabecera ligera de un proyecto: flecha, nombre, cuántos agentes tiene, aviso «! n» si alguien te necesita y, al
/// pasar el puntero, «+» para otra terminal en su carpeta.
pub fn cabecera<'a>(app: &'a App, nombre: &str, pos: usize, agentes: &[&PaneInfo], plegado: bool) -> Element<'a, Message> {
    let activo = crate::proyecto_de_foco(app).as_deref() == Some(nombre);
    let necesitan = agentes.iter().filter(|p| p.status == Status::Blocked).count();
    let sobre = app.riel_pasa.as_deref() == Some(nombre);
    // Destino de un arrastre: al soltar aquí, lo arrastrado va al final de este workspace.
    let destino = app.destino_arrastre == Some(crate::Destino::Proyecto(nombre.to_string()));
    let flecha = container(text(if plegado { "▸" } else { "▾" }).size(9.0).color(theme::apagado())).width(Length::Fixed(10.0));
    let etiqueta: Element<'a, Message> = match app.renombrando.as_ref().filter(|(k, _)| *k == nombre) {
        Some((_, texto)) => crate::edicion::campo(texto, 12.5, 22.0, app.seleccion_edicion, app.aviso_edicion, Message::EdicionDentro(true), Message::EdicionDentro(false)),
        None => text(recortar_px(nombre, barra_ancho() - 16.0 - 24.0 - 10.0 - 70.0, 12.5))
            .size(12.5)
            .font(iced::Font { weight: iced::font::Weight::Semibold, ..theme::UI_FONT })
            .color(if activo { theme::texto() } else { theme::texto_suave() })
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    };
    let mut fila = row![flecha, etiqueta, text(agentes.len().to_string()).size(11.0).color(theme::apagado()), Space::with_width(Length::Fill)].spacing(6).align_y(Alignment::Center);
    if necesitan > 0 {
        let aviso = container(text(format!("! {necesitan}")).size(10.5).color(theme::lateral()).font(iced::Font { weight: iced::font::Weight::Bold, ..theme::UI_FONT }))
            .padding([1, 6])
            .style(|_| container::Style { background: Some(Background::Color(theme::bloqueado())), border: Border { radius: 8.0.into(), ..Default::default() }, ..Default::default() });
        fila = fila.push(aviso);
    }
    let primero = agentes.first().map(|p| p.id);
    if sobre {
        let ruta = crate::ruta_o_casa(app, nombre);
        let mas = mouse_area(container(text("+").size(14.0).color(theme::texto_suave())).padding([0, 4])).on_press(Message::AbrirTerminalEn(nombre.to_string(), ruta));
        fila = fila.push(tooltip(mas, container(text("Otra terminal aquí").size(theme::SMALL_SIZE)).padding([4, 8]).style(theme::overlay), tooltip::Position::Bottom));
    }
    let celda = container(fila).padding(iced::Padding { top: 0.0, bottom: 0.0, left: 8.0, right: 8.0 }).height(Length::Fixed(CABECERA)).width(Length::Fill).align_y(Alignment::Center).style(move |_| container::Style {
        background: if sobre || destino { Some(Background::Color(theme::hover())) } else { None },
        border: Border { color: if destino { theme::acento() } else { Color::TRANSPARENT }, width: if destino { 1.5 } else { 0.0 }, radius: 6.0.into() },
        ..Default::default()
    });
    let mut area = mouse_area(celda)
        .on_enter(Message::RielPasa(Some(nombre.to_string())))
        .on_exit(Message::RielPasa(None))
        .on_right_press(Message::AbrirMenu(crate::Menu::Proyecto(pos as u32)));
    if let Some(id) = primero {
        area = area.on_press(Message::BarraClicProyecto(nombre.to_string(), id));
    }
    area.into()
}

/// Barra de desplazamiento fina (4 px) que solo se ve con el puntero encima; la lista deja su hueco a la derecha.
pub fn desplazable<'a>(contenido: impl Into<Element<'a, Message>>) -> scrollable::Scrollable<'a, Message> {
    scrollable(contenido)
        .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(4).scroller_width(4).margin(1)))
        .style(|_, status| {
            let visible = !matches!(status, scrollable::Status::Active);
            let rail = scrollable::Rail {
                background: None,
                border: Border::default(),
                scroller: scrollable::Scroller {
                    color: if visible { theme::borde() } else { Color::TRANSPARENT },
                    border: Border { radius: 2.0.into(), ..Default::default() },
                },
            };
            scrollable::Style { container: container::Style::default(), vertical_rail: rail, horizontal_rail: rail, gap: None }
        })
}

/// Siglas de cada proyecto, distintas entre sí: iniciales de dos palabras («inv-stock» → IS) o las dos primeras letras
/// («nexo» → Ne); si chocan, la primera con otra letra del nombre («inventia», «infra» → In, If). Terminales: «›_».
pub fn siglas(nombres: &[String]) -> Vec<String> {
    let mut usadas: Vec<String> = Vec::new();
    nombres
        .iter()
        .map(|n| {
            let s = if n == sidebar::TERMINALES {
                "›_".to_string()
            } else {
                candidatas(n).into_iter().find(|c| !usadas.contains(c)).unwrap_or_else(|| n.chars().take(2).collect())
            };
            usadas.push(s.clone());
            s
        })
        .collect()
}

fn candidatas(n: &str) -> Vec<String> {
    let up = |c: char| c.to_uppercase().collect::<String>();
    let low = |c: char| c.to_lowercase().collect::<String>();
    let palabras: Vec<&str> = n.split(|c: char| "-_/. ".contains(c)).filter(|w| !w.is_empty()).collect();
    let letras: Vec<char> = n.chars().filter(|c| c.is_alphanumeric()).collect();
    let mut v = Vec::new();
    let Some(&c0) = letras.first() else { return vec!["·".into()] };
    if palabras.len() >= 2 {
        for w in &palabras[1..] {
            if let Some(c) = w.chars().next() {
                v.push(format!("{}{}", up(c0), up(c)));
            }
        }
    }
    for &c in letras.iter().skip(1) {
        v.push(format!("{}{}", up(c0), low(c)));
    }
    for d in 2..10 {
        v.push(format!("{}{d}", up(c0)));
    }
    v
}

/// Riel compacto: por proyecto, sus siglas (con conteo y aviso si está plegado) y debajo una insignia por agente con
/// su estado; clic va al agente y el tooltip dice nombre, estado y tarea.
pub fn riel<'a>(app: &'a App) -> Element<'a, Message> {
    let arbol = crate::arbol(app);
    let nombres: Vec<String> = arbol.iter().map(|p| p.name.clone()).collect();
    let sig = siglas(&nombres);
    let foco_proyecto = crate::proyecto_de_foco(app);
    let mut col = column![].spacing(4).align_x(Alignment::Center);
    for (pos, project) in arbol.iter().enumerate() {
        let agentes: Vec<&PaneInfo> = project.workspaces.iter().flat_map(|w| w.panes.iter().copied()).collect();
        let necesitan = agentes.iter().filter(|p| p.status == Status::Blocked).count();
        let plegado = !crate::proyecto_abierto(app, &project.name);
        let activo = foco_proyecto.as_deref() == Some(project.name.as_str());
        if pos > 0 {
            col = col.push(container(Space::new(Length::Fixed(24.0), Length::Fixed(1.0))).style(|_| container::Style { background: Some(Background::Color(theme::borde())), ..Default::default() }));
        }
        let etiqueta = text(sig[pos].clone()).size(12.0).font(iced::Font { weight: iced::font::Weight::Semibold, ..theme::UI_FONT }).color(if activo { theme::texto() } else { theme::texto_suave() });
        let destino = app.destino_arrastre == Some(crate::Destino::Proyecto(project.name.clone()));
        let tecla = container(etiqueta).width(Length::Fixed(38.0)).height(Length::Fixed(24.0)).align_x(Alignment::Center).align_y(Alignment::Center).style(move |_| container::Style {
            background: if activo || destino { Some(Background::Color(theme::elevada())) } else { None },
            border: Border { color: if destino { theme::acento() } else if activo { theme::borde() } else { Color::TRANSPARENT }, width: if destino { 1.5 } else { 1.0 }, radius: 6.0.into() },
            ..Default::default()
        });
        // Plegado: el conteo abajo a la derecha. Alguien espera: punto arriba a la derecha (y «!» en el tooltip).
        let conteo: Element<'a, Message> = if plegado {
            container(text(agentes.len().to_string()).size(9.0).color(theme::apagado())).width(Length::Fixed(38.0)).height(Length::Fixed(24.0)).align_x(Alignment::End).align_y(Alignment::End).padding([0, 2]).into()
        } else {
            Space::new(Length::Fixed(38.0), Length::Fixed(24.0)).into()
        };
        let aviso: Element<'a, Message> = if necesitan > 0 {
            container(container(text("!").size(8.0).color(theme::lateral())).width(Length::Fixed(11.0)).height(Length::Fixed(11.0)).align_x(Alignment::Center).align_y(Alignment::Center).style(|_| container::Style {
                background: Some(Background::Color(theme::bloqueado())),
                border: Border { radius: 6.0.into(), ..Default::default() },
                ..Default::default()
            }))
            .width(Length::Fixed(38.0))
            .height(Length::Fixed(24.0))
            .align_x(Alignment::End)
            .align_y(Alignment::Start)
            .into()
        } else {
            Space::new(Length::Fixed(38.0), Length::Fixed(24.0)).into()
        };
        let mut area = mouse_area(stack![tecla, conteo, aviso])
            .on_enter(Message::RielPasa(Some(project.name.clone())))
            .on_exit(Message::RielPasa(None))
            .on_right_press(Message::RielMenu(Some(project.name.clone())));
        if let Some(id) = agentes.first().map(|p| p.id) {
            area = area.on_press(Message::BarraClicProyecto(project.name.clone(), id));
        }
        let mut tip = format!("{} · {} agentes", project.name, agentes.len());
        if necesitan > 0 {
            tip.push_str(&format!(" · ! {necesitan} te necesita{}", if necesitan > 1 { "n" } else { "" }));
        }
        col = col.push(tooltip(area, container(text(tip).size(theme::SMALL_SIZE)).padding([4, 8]).style(theme::overlay), tooltip::Position::Right));
        if plegado {
            continue;
        }
        for p in &agentes {
            let enfocado = app.selected == Some(p.id);
            let ins = container(insignia(&programa(p), estado(app, p), 22.0)).padding(2).style(move |_| container::Style {
                border: Border { color: if enfocado { theme::acento() } else { Color::TRANSPARENT }, width: 1.5, radius: 15.0.into() },
                ..Default::default()
            });
            let area = mouse_area(ins).on_press(Message::BarraClicAgente(p.id)).on_enter(Message::AgenteSobre(p.id)).on_right_press(Message::AbrirMenu(crate::Menu::Contexto(p.id)));
            if app.destino_arrastre == Some(crate::Destino::Antes(p.id)) {
                col = col.push(container(Space::new(Length::Fixed(30.0), Length::Fixed(2.0))).style(|_| container::Style { background: Some(Background::Color(theme::acento())), ..Default::default() }));
            }
            col = col.push(tooltip(area, container(text(tooltip_texto(app, p)).size(theme::SMALL_SIZE)).padding([4, 8]).style(theme::overlay), tooltip::Position::Right));
        }
    }
    col = col.push(Space::with_height(4));
    let nuevo = mouse_area(container(text("+").size(theme::BODY_SIZE + 2.0).color(theme::texto_suave())).width(Length::Fixed(38.0)).height(Length::Fixed(26.0)).align_x(Alignment::Center).align_y(Alignment::Center))
        .on_press(Message::AbrirNuevoProyecto);
    col = col.push(tooltip(nuevo, container(text("Nuevo proyecto ⌘⇧N").size(theme::SMALL_SIZE)).padding([4, 8]).style(theme::overlay), tooltip::Position::Right));
    // Cuota: la más alta de las ventanas (5 h / 7 d), con el detalle en el pasaje del puntero.
    let ahora = now_secs();
    let filas: Vec<usage::LimitRow> = app.limits.iter().flat_map(|l| usage::limit_rows(l, ahora)).collect();
    let pie: Element<'a, Message> = match filas.iter().map(|r| r.pct).fold(None, |m: Option<f32>, v| Some(m.map_or(v, |m| m.max(v)))) {
        Some(max) => {
            let detalle = filas.iter().map(|r| format!("{} {:.0}%", r.label, r.pct)).collect::<Vec<_>>().join(" · ");
            let txt = text(format!("{max:.0}%")).size(theme::SMALL_SIZE).color(theme::apagado());
            tooltip(txt, container(text(detalle).size(theme::SMALL_SIZE)).padding([4, 8]).style(theme::overlay), tooltip::Position::Right).into()
        }
        None => Space::with_height(0).into(),
    };
    let cuerpo = column![
        desplazable(container(col).padding([8, 0]).width(Length::Fill)).height(Length::Fill),
        container(pie).width(Length::Fill).align_x(Alignment::Center).padding([6, 0]),
    ];
    container(cuerpo).width(Length::Fixed(RAIL_W - 1.0)).height(Length::Fill).clip(true).style(theme::card(theme::lateral())).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn siglas_distintas() {
        let n = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(siglas(&n(&["nexo", "inv-stock-planner", "inventia", "infra", "Terminales"])), ["Ne", "IS", "In", "If", "›_"]);
        assert_eq!(siglas(&n(&["inventia", "inventario"])), ["In", "Iv"], "misma inicial: no se confunden");
        let muchas = siglas(&n(&["a", "a", "a"]));
        assert_eq!(muchas.len(), 3);
        assert!(muchas[0] != muchas[1] && muchas[1] != muchas[2]);
    }

    #[test]
    fn cada_estado_tiene_su_forma() {
        use Estado::*;
        let formas: Vec<_> = [TeNecesita, Trabajando, Termino, Fallo, SinDatos].iter().map(|e| e.marca().unwrap()).collect();
        let mut unicas = formas.clone();
        unicas.sort();
        unicas.dedup();
        assert_eq!(formas.len(), unicas.len(), "te necesita, trabajando, terminó y falló se distinguen sin color");
        assert!(Libre.marca().is_none());
        assert!(TeNecesita.urgente() && Fallo.urgente() && !Trabajando.urgente());
    }

    /// 18 agentes en 5 proyectos a 900 px de alto: caben de un vistazo con una línea, no con dos.
    #[test]
    fn dieciocho_agentes_caben_a_900() {
        let mut app = App { window: (1200.0, 900.0), ..Default::default() };
        let alto = alto_lista(&app);
        assert!(!holgado(alto, 18, 5), "con dos líneas no caben");
        let una = 18.0 * FILA_1 + 5.0 * (CABECERA + ENTRE) + 3.0 * (FILA_2 - FILA_1);
        assert!(una <= alto, "con una línea (y tres urgentes con dos) sí: {una} ≤ {alto}");
        app.window.1 = 1400.0;
        assert!(holgado(alto_lista(&app), 18, 5), "en una ventana alta, todas llevan su segunda línea");
    }

    #[test]
    fn segunda_linea_y_programa() {
        let mut p = crate::tests::pane_info(1, "inv-stock-planner", Status::Blocked);
        p.hooked = true;
        p.title = Some("Aprobar la migración".into());
        p.cmd = vec!["claude".into()];
        let app = App::default();
        assert_eq!(segunda_linea(&app, &p), "te necesita · Aprobar la migración");
        assert_eq!(programa(&p), "claude");
        p.status = Status::Idle;
        assert_eq!(segunda_linea(&app, &p), "Aprobar la migración");
        p.title = None;
        assert_eq!(segunda_linea(&app, &p), "libre");
        assert!(tooltip_texto(&app, &p).starts_with("inv-stock-planner\nclaude · libre"));
        p.hooked = false;
        assert_eq!(estado(&app, &p), Estado::SinDatos, "un agente sin hooks no se inventa un estado");
        p.cmd = vec!["zsh".into()];
        assert_eq!(estado(&app, &p), Estado::Libre, "una terminal sin hooks está libre");
        assert_eq!(recortar_px("inv-stock-planner", 157.0, 12.5), "inv-stock-planner", "a 232 px el nombre entra entero");
        assert!(recortar_px("auditor-facturacion-electronica-del-sii", 157.0, 12.5).ends_with('…'));
    }
}
