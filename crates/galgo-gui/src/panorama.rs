//! Panorama (⌘\): una tarjeta por proyecto con las últimas líneas de su panel enfocado, su línea de vistazo y su ×.
//! Es una capa sobre la ventana, como las demás: el teclado es suyo (ver el manejo de teclas en `main.rs`). Solo pide
//! pantallas mientras está abierto (`TickPanorama`); cerrado, no cuesta nada.

use super::*;
use iced::widget::{column, container, mouse_area, row, text, Space};
use iced::{Alignment, Border, Length};

/// Lo que muestra una tarjeta. `clave` es el nombre del proyecto (la clave que usa `CloseWorkspace`).
pub struct Tarjeta {
    pub clave: String,
    pub nombre: String,
    /// Panel cuyas líneas se muestran (el enfocado del proyecto, o el que trabaja o espera).
    pub panel: Option<u32>,
    pub linea: String,
    pub necesita: bool,
    /// Últimas líneas con texto de la pantalla del panel.
    pub lineas: Vec<String>,
}

/// Cuántas líneas de la pantalla caben en la mini pantalla de una tarjeta.
const LINEAS_MINI: usize = 8;

/// Las tarjetas del panorama, en el orden de la barra (un proyecto por tarjeta).
pub fn tarjetas(app: &App) -> Vec<Tarjeta> {
    sidebar::tree(&app.panes, &es_proyecto(app))
        .into_iter()
        .map(|project| {
            let paneles: Vec<&PaneInfo> = project.workspaces.iter().flat_map(|w| w.panes.iter()).copied().collect();
            let panel = representante(app, &paneles);
            let lineas = match panel {
                Some(id) => {
                    let snap = if app.selected == Some(id) { app.snap.as_ref() } else { app.others.get(&id) };
                    snap.map(|s| lineas_del_snap(&s.lines, LINEAS_MINI)).unwrap_or_default()
                }
                None => Vec::new(),
            };
            let (linea, necesita) = chrome::vistazo_de(app, &project);
            Tarjeta { clave: project.name.clone(), nombre: project.name.clone(), panel, linea, necesita, lineas }
        })
        .collect()
}

/// El panel que muestra la tarjeta: el enfocado si está en el proyecto; si no, el primero que trabaja o espera; si no, el primero.
fn representante(app: &App, paneles: &[&PaneInfo]) -> Option<u32> {
    if let Some(sel) = app.selected.filter(|sel| paneles.iter().any(|p| p.id == *sel)) {
        return Some(sel);
    }
    paneles
        .iter()
        .find(|p| matches!(p.status, Status::Blocked | Status::Working))
        .or_else(|| paneles.first())
        .map(|p| p.id)
}

/// Las últimas `n` líneas con texto de una pantalla (sin las vacías), sin espacios sobrantes. Son lo último que se
/// escribió en el panel: el final de la pantalla, no el principio.
pub fn lineas_del_snap(lineas: &[Vec<galgo_proto::Run>], n: usize) -> Vec<String> {
    let filas: Vec<String> = lineas
        .iter()
        .map(|fila| fila.iter().map(|r| r.t.as_str()).collect::<String>().trim_end().to_string())
        .filter(|l| !l.is_empty())
        .collect();
    let desde = filas.len().saturating_sub(n);
    filas[desde..].to_vec()
}

/// Mueve el cursor `delta` posiciones dentro de `n` elementos, dando la vuelta (como la paleta).
pub fn mover(cursor: usize, delta: isize, n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    (cursor as isize + delta).rem_euclid(n as isize) as usize
}

/// Panel del panorama: título, cuadrícula de tarjetas («+ Nuevo proyecto» al final) y las teclas.
pub fn vista(app: &App) -> Element<'_, Message> {
    let lista = tarjetas(app);
    let cursor = app.panorama.unwrap_or(0);
    let total = lista.len() + 1;
    let n = lista.len();
    let mut celdas: Vec<Element<'static, Message>> = Vec::new();
    for (i, t) in lista.into_iter().enumerate() {
        celdas.push(tarjeta(i, t, i == cursor));
    }
    celdas.push(nuevo(n, n == cursor));
    let mut filas = column![].spacing(12);
    let mut fila = row![].spacing(12);
    let mut en_fila = 0;
    for celda in celdas {
        fila = fila.push(celda);
        en_fila += 1;
        if en_fila == 3 {
            filas = filas.push(fila);
            fila = row![].spacing(12);
            en_fila = 0;
        }
    }
    if en_fila > 0 {
        for _ in en_fila..3 {
            fila = fila.push(Space::with_width(Length::FillPortion(1)));
        }
        filas = filas.push(fila);
    }
    let titulo = row![
        text("Panorama").size(theme::BODY_SIZE + 2.0).color(theme::texto()),
        text(format!("{n} proyecto{}", if n == 1 { "" } else { "s" })).size(theme::SMALL_SIZE).color(theme::apagado()),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let teclas = text(format!("← → elegir ({total})   Enter abrir   ⌫ cerrar proyecto   Esc volver"))
        .size(theme::SMALL_SIZE)
        .color(theme::apagado());
    column![titulo, filas, teclas].spacing(16).padding(18).into()
}

fn tarjeta(indice: usize, t: Tarjeta, activa: bool) -> Element<'static, Message> {
    let cerrar = mouse_area(text("×").size(theme::SMALL_SIZE + 4.0).color(theme::texto_suave())).on_press(Message::CloseWorkspace(t.clave.clone()));
    let cabecera = row![text(sidebar::recortar(&t.nombre, 26)).size(theme::BODY_SIZE).color(theme::texto()), Space::with_width(Length::Fill), cerrar]
        .align_y(Alignment::Center);
    let mut cuerpo_mini = column![].spacing(0);
    if t.lineas.is_empty() {
        cuerpo_mini = cuerpo_mini.push(text("sin pantalla").size(10.0).color(theme::apagado()));
    }
    for l in &t.lineas {
        cuerpo_mini = cuerpo_mini.push(text(sidebar::recortar(l, 44)).size(10.0).color(theme::texto_suave()).font(theme::MONO).wrapping(iced::widget::text::Wrapping::None));
    }
    let mini = container(cuerpo_mini)
        .width(Length::Fill)
        .height(Length::Fixed(150.0))
        .padding(8)
        .clip(true)
        .style(theme::card(theme::superficie()));
    let linea = text(sidebar::recortar(&t.linea, 44)).size(theme::SMALL_SIZE).color(if t.necesita { theme::bloqueado() } else { theme::apagado() }).wrapping(iced::widget::text::Wrapping::None);
    let caja = container(column![cabecera, mini, linea].spacing(8))
        .padding(10)
        .width(Length::FillPortion(1))
        .style(move |_| container::Style {
            background: Some(iced::Background::Color(theme::elevada())),
            border: Border { color: if activa { theme::acento() } else { theme::borde() }, width: if activa { 1.5 } else { 1.0 }, radius: theme::RADIUS.into() },
            ..Default::default()
        });
    mouse_area(caja).on_press(Message::PanoramaElegir(indice)).into()
}

fn nuevo(indice: usize, activa: bool) -> Element<'static, Message> {
    let caja = container(text("+ Nuevo proyecto").size(theme::BODY_SIZE).color(theme::texto_suave()))
        .width(Length::FillPortion(1))
        .height(Length::Fixed(206.0))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .style(move |_| container::Style {
            border: Border { color: if activa { theme::acento() } else { theme::borde() }, width: if activa { 1.5 } else { 1.0 }, radius: theme::RADIUS.into() },
            ..Default::default()
        });
    mouse_area(caja).on_press(Message::PanoramaElegir(indice)).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_cursor_da_la_vuelta_entre_tarjetas_y_nuevo() {
        assert_eq!(mover(0, -1, 4), 3, "subir desde la primera va a «+ Nuevo»");
        assert_eq!(mover(3, 1, 4), 0, "bajar desde «+ Nuevo» vuelve a la primera");
        assert_eq!(mover(1, 1, 4), 2);
        assert_eq!(mover(0, 1, 0), 0, "sin nada, el cursor no se mueve");
    }

    /// Una pantalla de 34 filas con la salida al principio y el prompt al final: la mini muestra el final, no el principio.
    #[test]
    fn la_mini_pantalla_muestra_el_final_de_una_pantalla_llena() {
        use galgo_proto::{Color, Run};
        let run = |t: &str| Run { t: t.to_string(), fg: Color::Default, bg: Color::Default, bold: false, italic: false, underline: false, inverse: false, dim: false, strike: false, blink: false, ..Default::default() };
        let mut filas: Vec<Vec<Run>> = (1..=30).map(|i| vec![run(&format!("linea {i}"))]).collect();
        filas.push(vec![run("RESPUESTA FINAL")]);
        filas.push(vec![run("bash-3.2$")]);
        filas.extend((0..2).map(|_| vec![run("")]));
        let mostradas = lineas_del_snap(&filas, 8);
        assert_eq!(mostradas.first().map(String::as_str), Some("linea 25"));
        assert_eq!(mostradas.last().map(String::as_str), Some("bash-3.2$"));
        assert!(mostradas.iter().any(|l| l == "RESPUESTA FINAL"), "lo último que dijo el agente está en la mini");
        assert_eq!(mostradas.len(), 8);
    }

    #[test]
    fn la_mini_pantalla_muestra_las_ultimas_lineas_con_texto() {
        use galgo_proto::{Color, Run};
        let run = |t: &str| Run { t: t.to_string(), fg: Color::Default, bg: Color::Default, bold: false, italic: false, underline: false, inverse: false, dim: false, strike: false, blink: false, ..Default::default() };
        let filas: Vec<Vec<Run>> = ["uno", "dos", "tres   ", "", "cuatro", ""].iter().map(|t| vec![run(t)]).collect();
        assert_eq!(lineas_del_snap(&filas, 2), vec!["tres", "cuatro"].into_iter().map(String::from).collect::<Vec<_>>(), "las dos últimas no vacías");
        assert_eq!(lineas_del_snap(&filas, 10), vec!["uno", "dos", "tres", "cuatro"].into_iter().map(String::from).collect::<Vec<_>>(), "las vacías no cuentan");
        assert!(lineas_del_snap(&[], 8).is_empty(), "sin pantalla, nada");
    }
}
