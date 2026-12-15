//! Barra de pestañas arriba, en la franja de la ventana junto a los semáforos (como Rex o Safari), con los tonos del tema.
//!
//! Las pestañas son las del espacio del panel enfocado: las de su proyecto, o las de «Terminales» (todas las terminales
//! que no están en un proyecto creado a propósito). Cada una es una pastilla con un icono de terminal y un título vivo:
//! el proceso en primer plano y la carpeta abreviada con `~`, o el nombre del agente con su punto de estado. Clic para
//! cambiar, × al pasar el puntero, arrastrar para reordenar y doble clic para renombrar. Con muchas pestañas se
//! encogen; si ni así caben, se ven las vecinas de la activa y el resto se cuenta a los lados.

use super::*;
use iced::widget::{container, mouse_area, row, text, Space};
use iced::{Alignment, Background, Border, Color, Length};

/// Alto de una pastilla (la franja mide `TABS_H`).
const ALTO: f32 = 28.0;
/// Ancho de una pastilla: el que reparte el hueco, entre estos límites.
pub const ANCHO_MIN: f32 = 150.0;
pub const ANCHO_MAX: f32 = 230.0;
const SEP: f32 = 4.0;
/// Lo que ocupa una pastilla además del título: márgenes, marca del proyecto e insignia (la × va en su sitio).
const FIJO: f32 = 8.0 + 3.0 + 7.0 + 18.0 + 7.0 + 6.0;
/// Ancho medio de un carácter del título (SF Pro a 12,5 px).
const ANCHO_CHAR: f32 = 5.9;

/// Clave del espacio que se ve: la del panel enfocado, o «Terminales» («») sin foco.
pub fn espacio(app: &App) -> String {
    focus_key(app).unwrap_or_default()
}

/// Pestañas del espacio visible, en su orden, con el panel que enseña cada una (el enfocado dentro de la pestaña).
pub fn del_espacio(app: &App) -> Vec<(usize, u32)> {
    app.layouts.by_key.get(&espacio(app)).map(|ws| ws.tabs.iter().enumerate().map(|(i, t)| (i, t.focus)).collect()).unwrap_or_default()
}

/// `~/a/b/c` recortado por la izquierda a `max` caracteres, por carpetas enteras: «…/b/c». Lo último de la ruta es lo
/// que distingue. Si ni la última carpeta cabe, se corta por caracteres.
pub fn recortar_izquierda(texto: &str, max: usize) -> String {
    if texto.chars().count() <= max {
        return texto.to_string();
    }
    let partes: Vec<&str> = texto.split('/').collect();
    for i in 1..partes.len() {
        let resto = format!("…/{}", partes[i..].join("/"));
        if resto.chars().count() <= max {
            return resto;
        }
    }
    let n = texto.chars().count();
    let resto: String = texto.chars().skip(n - max.saturating_sub(1)).collect();
    format!("…{resto}")
}

/// ¿Es un agente (se nombra por su nombre y lleva su punto de estado)?
pub fn es_agente(p: &PaneInfo) -> bool {
    p.agent || p.hooked || sidebar::provider(p) != "shell"
}

/// Título de la pestaña de un panel: el nombre que le dio la persona; si no, el del agente; si no, el proceso en primer
/// plano y la carpeta («zsh ~/.config/rex»).
pub fn titulo(app: &App, p: &PaneInfo) -> String {
    if let Some(rol) = app.roles.get(&p.name) {
        return rol.clone();
    }
    if es_agente(p) {
        return p.name.clone();
    }
    let programa = p
        .programa
        .clone()
        .or_else(|| p.cmd.first().map(|c| c.rsplit('/').next().unwrap_or(c).to_string()))
        .unwrap_or_else(|| "shell".into());
    match p.cwd.as_deref() {
        Some(cwd) => format!("{programa} {}", chrome::tilde(cwd)),
        None => programa,
    }
}

/// Texto del globo de una pestaña: el nombre del panel (el que se ve en la barra lateral, p. ej. «shell-2»), el título
/// completo si es otro, y el proyecto si tiene. Así la barra lateral y la pestaña nunca se contradicen.
pub fn globo(app: &App, p: &PaneInfo) -> String {
    let t = titulo(app, p);
    let mut g = if t == p.name { t } else { format!("{} · {t}", p.name) };
    if let Some(w) = p.workspace.as_deref().filter(|w| app.explicit.contains_key(*w)) {
        g.push_str(&format!("\nproyecto {}", sidebar::split_label(Some(w)).0));
    } else if !es_agente(p) {
        g.push_str("\nsin proyecto (Terminales)");
    }
    g
}

/// Título recortado a `max` caracteres: la carpeta se recorta por la izquierda por carpetas enteras (su final es lo
/// que distingue) y el programa se queda siempre: una terminal nunca se titula solo con el nombre de su carpeta, que se
/// confundiría con un proyecto del mismo nombre. Un nombre, por la derecha.
fn titulo_recortado(titulo: &str, max: usize) -> String {
    if titulo.chars().count() <= max {
        return titulo.to_string();
    }
    match titulo.split_once(' ') {
        Some((programa, carpeta)) if carpeta.starts_with('~') || carpeta.starts_with('/') => {
            let queda = max.saturating_sub(programa.chars().count() + 1);
            let r = recortar_izquierda(carpeta, queda);
            if r.starts_with("…/") || r == carpeta {
                format!("{programa} {r}")
            } else {
                // Ni la última carpeta entera cabe: «…/» y su comienzo, recortado por la derecha.
                let ultima = carpeta.rsplit('/').next().unwrap_or(carpeta);
                format!("{programa} …/{}", sidebar::recortar(ultima, queda.saturating_sub(2).max(2)))
            }
        }
        _ => sidebar::recortar(titulo, max),
    }
}

/// Ancho de cada pastilla para `n` pestañas en `hueco` px: se encogen hasta `ANCHO_MIN` (como en Safari).
pub fn ancho_de(n: usize, hueco: f32) -> f32 {
    if n == 0 {
        return ANCHO_MAX;
    }
    // `chrome::ventana_visible` cuenta un separador por pestaña.
    (hueco / n as f32 - SEP).clamp(ANCHO_MIN, ANCHO_MAX)
}

/// Icono de terminal: un cuadradito con «>_» en el verde del tema.
fn icono<'a>() -> Element<'a, Message> {
    let p = theme::paleta();
    container(text(">_").size(8.5).font(theme::MONO).color(p.ansi[2]))
        .width(Length::Fixed(18.0))
        .height(Length::Fixed(16.0))
        .center_x(Length::Fixed(18.0))
        .center_y(Length::Fixed(16.0))
        .style(move |_| container::Style {
            background: Some(Background::Color(p.term_bg)),
            border: Border { color: theme::borde(), width: 1.0, radius: 4.0.into() },
            ..Default::default()
        })
        .into()
}

fn pastilla<'a>(app: &'a App, key: &str, i: usize, id: u32, activa: bool, ancho: f32) -> Element<'a, Message> {
    let pane = app.panes.iter().find(|p| p.id == id);
    let max = ((ancho - FIJO) / ANCHO_CHAR).max(3.0) as usize;
    let encima = app.pestana_hover == Some(id);
    let editando = app.papel_en_edicion.as_ref().filter(|(e, _)| *e == id).map(|(_, t)| t.clone());
    let (nombre, color) = match (&editando, pane) {
        (Some(t), _) => (format!("{t}▏"), theme::acento()),
        (None, Some(p)) => {
            (titulo_recortado(&titulo(app, p), max), if activa { theme::texto() } else { theme::texto_suave() })
        }
        (None, None) => ("…".into(), theme::apagado()),
    };
    let mut fila = row![].spacing(7).align_y(Alignment::Center);
    // Pestañas globales: la de un agente de un proyecto lleva la marca de color de su proyecto (como en la barra
    // lateral); su programa y estado, en la misma insignia que la barra lateral.
    match pane.and_then(|p| p.workspace.as_deref()).filter(|w| app.explicit.contains_key(*w)) {
        Some(w) => fila = fila.push(crate::barra::marca_proyecto(&sidebar::split_label(Some(w)).0, 14.0)),
        None => fila = fila.push(Space::with_width(Length::Fixed(3.0))),
    }
    // Al pasar el puntero, la × ocupa el sitio de la insignia (como Safari con el icono): el título no pierde ancho.
    fila = fila.push(if encima {
        mouse_area(container(text("×").size(14.0).color(theme::texto_suave())).width(Length::Fixed(18.0)).height(Length::Fixed(18.0)).center_x(Length::Fixed(18.0)).center_y(Length::Fixed(18.0)))
            .on_press(Message::CloseTabIn(key.to_string(), i))
            .into()
    } else {
        match pane {
            Some(p) => crate::barra::insignia(&crate::barra::programa(p), crate::barra::estado(app, p), 15.0),
            None => icono(),
        }
    });
    fila = fila.push(text(nombre).size(12.5).color(color).wrapping(iced::widget::text::Wrapping::None).width(Length::Fill));
    let fondo = if activa {
        Some(Background::Color(theme::superficie()))
    } else if encima {
        Some(Background::Color(theme::hover()))
    } else {
        None
    };
    let borde = if activa { theme::borde() } else { Color::TRANSPARENT };
    let caja = container(fila)
        .padding(iced::Padding { top: 0.0, right: 6.0, bottom: 0.0, left: 8.0 })
        .width(Length::Fixed(ancho))
        .height(Length::Fixed(ALTO))
        .center_y(Length::Fixed(ALTO))
        .clip(true)
        .style(move |_| container::Style { background: fondo, border: Border { color: borde, width: 1.0, radius: 8.0.into() }, ..Default::default() });
    let mut area = mouse_area(caja)
        .on_press(Message::PestanaPulsada(key.to_string(), i, id))
        .on_middle_press(Message::CloseTabIn(key.to_string(), i))
        .on_right_press(Message::AbrirMenu(crate::Menu::Contexto(id)))
        .on_enter(Message::PestanaHover(Some(id)))
        .on_exit(Message::PestanaHover(None));
    if app.arrastre_pestana.is_some_and(|a| a != id) {
        area = area.on_enter(Message::PestanaSobre(id));
    }
    match pane.filter(|_| editando.is_none() && app.arrastre_pestana.is_none()) {
        Some(p) => iced::widget::tooltip(area, container(text(globo(app, p)).size(theme::SMALL_SIZE)).padding([4, 8]).style(theme::overlay), iced::widget::tooltip::Position::Bottom)
            .gap(4)
            .into(),
        None => area.into(),
    }
}

/// Las pastillas del espacio visible que caben en `hueco` px, y el «+» de pestaña nueva.
fn fila(app: &App, hueco: f32) -> Element<'_, Message> {
    let key = espacio(app);
    let pestanas = del_espacio(app);
    let activa_i = app.layouts.by_key.get(&key).map_or(0, |ws| ws.active);
    let mas = 30.0;
    let ancho = ancho_de(pestanas.len(), hueco - mas);
    let anchos = vec![ancho; pestanas.len()];
    let (inicio, fin) = chrome::ventana_visible(&anchos, activa_i.min(pestanas.len().saturating_sub(1)), hueco - mas).unwrap_or((0, pestanas.len()));
    let mut r = row![].spacing(SEP).align_y(Alignment::Center);
    // Con más pestañas de las que caben: «‹ n» y «n ›» dicen cuántas quedan fuera a cada lado; un clic va a la vecina
    // oculta (la fila se desplaza para mostrarla), igual que ⌘[ ⌘].
    let flecha = |t: String, destino: usize| -> Element<'_, Message> {
        let key = key.clone();
        mouse_area(container(text(t).size(theme::SMALL_SIZE).color(theme::texto_suave()).wrapping(iced::widget::text::Wrapping::None)).padding([4, 4]))
            .on_press(Message::SelectTabIn(key.clone(), destino))
            .into()
    };
    if inicio > 0 {
        r = r.push(flecha(format!("‹ {inicio}"), inicio - 1));
    }
    for &(i, id) in &pestanas[inicio..fin] {
        r = r.push(pastilla(app, &key, i, id, i == activa_i && app.selected.is_some(), ancho));
    }
    if fin < pestanas.len() {
        r = r.push(flecha(format!("{} ›", pestanas.len() - fin), fin));
    }
    let nueva = theme::btn(container(text("+").size(16.0).color(theme::apagado())).width(Length::Fixed(26.0)).height(Length::Fixed(ALTO)).center_x(Length::Fixed(26.0)).center_y(Length::Fixed(ALTO)))
        .padding(0)
        .on_press(Message::NewTab);
    r = r.push(iced::widget::tooltip(nueva, container(text("Nueva pestaña  ⌘T").size(theme::SMALL_SIZE)).padding([4, 8]).style(theme::overlay), iced::widget::tooltip::Position::Bottom));
    r.into()
}

/// Las pestañas en la franja superior: ocupan el hueco que queda y arrastran la ventana por lo que no es pastilla.
pub fn barra(app: &App) -> Element<'_, Message> {
    let tira = iced::widget::responsive(move |size| fila(app, size.width));
    mouse_area(container(tira).width(Length::Fill).height(Length::Fixed(ALTO)).clip(true)).on_press(Message::DragWindow).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_carpeta_se_recorta_por_la_izquierda() {
        assert_eq!(recortar_izquierda("~/Development/nexo", 30), "~/Development/nexo");
        assert_eq!(recortar_izquierda("~/Development/nexo", 10), "…/nexo", "por carpetas enteras");
        assert_eq!(recortar_izquierda("~/a/Development/nexo", 18), "…/Development/nexo");
        assert_eq!(recortar_izquierda("~/una-carpeta-larguisima", 8).chars().count(), 8, "sin carpeta que quepa, por caracteres");
        assert_eq!(titulo_recortado("bash ~/Development/inventia/cotizador/servicios/facturacion", 30), "bash …/servicios/facturacion");
        assert_eq!(titulo_recortado("revisor-de-codigo", 8), "revisor…");
        // Una terminal nunca queda solo con el nombre de su carpeta (se confundiría con el proyecto «inventia»).
        for max in 6..40 {
            let t = titulo_recortado("zsh ~/Development/inventia", max);
            assert!(t.starts_with("zsh "), "{max}: {t}");
            assert_ne!(t, "inventia");
        }
        assert_eq!(titulo_recortado("zsh ~/Development/inventia", 16), "zsh …/inventia", "por carpetas enteras");
        assert_eq!(titulo_recortado("zsh ~/Development/plataforma-sii", 14), "zsh …/platafo…");
        assert_eq!(titulo_recortado("zsh ~", 10), "zsh ~");
    }

    /// Con muchas pestañas se encogen, sin bajar del mínimo ni pasar del máximo.
    #[test]
    fn las_pestanas_se_encogen_entre_limites() {
        assert_eq!(ancho_de(1, 1000.0), ANCHO_MAX);
        assert!((ancho_de(5, 1000.0) - (1000.0 / 5.0 - SEP)).abs() < 0.01);
        let anchos = vec![ancho_de(4, 840.0); 4];
        assert_eq!(chrome::ventana_visible(&anchos, 0, 840.0), None, "cuatro caben en 840 px");
        assert_eq!(ancho_de(40, 1000.0), ANCHO_MIN);
    }
}
