//! Vista «quién me necesita» (docs/diseno-proyectos.md, paso 2). Cubre el área de la terminal y deja las píldoras de
//! proyecto arriba. Tres bloques: TE ESPERAN (bloqueado, falló, terminó sin ver), TRABAJANDO y EN CALMA (solo el recuento).
//! Solo agentes; un agente sin hooks va aparte, como «sin datos», y nunca se cuenta en calma.

use super::*;
use crate::proyecto::{self, Marca};
use iced::Task;
use iced::widget::{column, container, row, text, Space};
use iced::{Alignment, Length};

/// Un agente en la vista: su marca, desde cuándo está así y lo que dijo su último hook.
#[derive(Clone, Debug, PartialEq)]
pub struct Fila {
    pub id: u32,
    pub marca: Marca,
    pub desde: Option<u64>,
    pub texto: Option<String>,
}

/// Los agentes repartidos en bloques, cada bloque ya ordenado. Las filas de «te esperan» y «trabajando» se eligen.
#[derive(Debug, Default, PartialEq)]
pub struct Reparto {
    pub espera: Vec<Fila>,
    pub trabajando: Vec<Fila>,
    pub calma: usize,
    pub sin_datos: usize,
}

/// Dentro de «te esperan»: primero quien pide una decisión, luego lo fallido, luego lo terminado sin ver.
fn rango(m: Marca) -> u8 {
    match m {
        Marca::Espera => 0,
        Marca::Fallo => 1,
        _ => 2,
    }
}

/// Reparte los agentes en bloques. `sin_leer` dice si el último resultado de un panel aún no se ha visto. Los
/// terminados no cuentan; un agente sin hooks no sabe su estado y va a `sin_datos`.
pub fn reparto(panes: &[PaneInfo], sin_leer: impl Fn(u32) -> bool) -> Reparto {
    let mut r = Reparto::default();
    for p in panes.iter().filter(|p| p.agent && p.status != Status::Exited) {
        if !p.hooked {
            r.sin_datos += 1;
            continue;
        }
        let marca = proyecto::marca(p, sin_leer(p.id));
        let fila = Fila { id: p.id, marca, desde: p.estado_desde, texto: p.texto.clone() };
        match marca {
            Marca::Espera | Marca::Fallo | Marca::Visto => r.espera.push(fila),
            Marca::Trabajando => r.trabajando.push(fila),
            Marca::Calma => r.calma += 1,
            Marca::SinDatos => r.sin_datos += 1,
        }
    }
    // Quien lleva más tiempo en su estado va primero; sin hora conocida, al final.
    r.espera.sort_by_key(|f| (rango(f.marca), f.desde.unwrap_or(u64::MAX), f.id));
    r.trabajando.sort_by_key(|f| (f.desde.unwrap_or(u64::MAX), f.id));
    r
}

/// Los agentes que se pueden elegir, en el orden en que se ven: primero «te esperan», luego «trabajando».
pub fn elegibles(r: &Reparto) -> Vec<u32> {
    r.espera.iter().chain(r.trabajando.iter()).map(|f| f.id).collect()
}

/// El reparto de la ventana ahora mismo.
pub fn de_app(app: &App) -> Reparto {
    reparto(&app.panes, |id| app.attention.is_unread(id))
}

/// «hace 4 min», «hace 2 h»… desde `desde` (segundos Unix). Vacío si no se sabe desde cuándo.
pub fn hace(desde: Option<u64>, ahora: u64) -> String {
    let Some(d) = desde else { return String::new() };
    match ahora.saturating_sub(d) {
        0..=59 => "hace un momento".into(),
        s @ 60..=3599 => format!("hace {} min", s / 60),
        s @ 3600..=86399 => format!("hace {} h", s / 3600),
        s => format!("hace {} d", s / 86400),
    }
}

/// Segundos Unix ahora.
fn ahora() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Alto fijo de una fila (dos líneas), de la cabecera de bloque y de un mensaje vacío. Con alturas fijas, la posición
/// de cada fila se calcula y el desplazamiento con teclado la mantiene a la vista.
pub const FILA_H: f32 = 60.0;
pub const CABECERA_H: f32 = 44.0;
pub const MENSAJE_H: f32 = 36.0;
/// Longitud máxima del resumen de una fila (caracteres).
const RESUMEN_MAX: usize = 100;
/// Id del desplazamiento de la vista.
pub fn scroll_id() -> iced::widget::scrollable::Id {
    iced::widget::scrollable::Id::new("quien-me-necesita")
}

/// Primera línea con contenido de un texto del hook, sin marcas de markdown, cortada a `max` con «…». Vacío si no hay.
pub fn linea_resumen(texto: &str, max: usize) -> String {
    let linea = texto.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let sin_marcas: String = linea
        .trim_start_matches(|c: char| matches!(c, '#' | '>' | '-' | '+' | '*' | ' '))
        .replace("**", "")
        .chars()
        .filter(|c| !matches!(c, '*' | '`'))
        .collect();
    let limpio = sin_marcas.split_whitespace().collect::<Vec<_>>().join(" ");
    crate::sidebar::recortar(&limpio, max)
}

/// Desplazamiento nuevo para que una fila de alto `alto` en `y` quede dentro de la ventana [offset, offset+vh), o None
/// si ya lo está.
pub fn desplazamiento_para(y: f32, alto: f32, offset: f32, vh: f32) -> Option<f32> {
    if y < offset {
        Some(y)
    } else if y + alto > offset + vh {
        Some(y + alto - vh)
    } else {
        None
    }
}

/// Alto del bloque «te esperan» (sus filas, o el mensaje si está vacío).
fn alto_espera(r: &Reparto) -> f32 {
    if r.espera.is_empty() { MENSAJE_H } else { r.espera.len() as f32 * FILA_H }
}

/// Posición vertical (dentro del contenido) de la fila `indice` de `elegibles`.
fn y_de(r: &Reparto, indice: usize) -> f32 {
    if indice < r.espera.len() {
        CABECERA_H + indice as f32 * FILA_H
    } else {
        CABECERA_H + alto_espera(r) + CABECERA_H + (indice - r.espera.len()) as f32 * FILA_H
    }
}

/// Lo que hace falta tras mover la selección: el desplazamiento que la deja a la vista (si cambia).
pub fn seguir(app: &App) -> Task<Message> {
    let (Some(c), r) = (app.quien, de_app(app)) else { return Task::none() };
    let n = elegibles(&r).len();
    if c >= n {
        return Task::none();
    }
    let (offset, vh) = app.quien_scroll;
    let vh = if vh > 0.0 { vh } else { (app.window.1 - 160.0).max(FILA_H) };
    match desplazamiento_para(y_de(&r, c), FILA_H, offset, vh) {
        Some(nuevo) => iced::widget::scrollable::scroll_to(scroll_id(), iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: nuevo }),
        None => Task::none(),
    }
}

/// Botón de la barra con cuántos te esperan. Solo aparece si hay alguno.
pub fn indicador(app: &App) -> Option<Element<'_, Message>> {
    let n = de_app(app).espera.len();
    if n == 0 {
        return None;
    }
    let etiqueta = if n == 1 { "1 te espera".to_string() } else { format!("{n} te esperan") };
    // Sin partir la línea: en ventana estrecha la barra la aprieta, y un «te esperan» partido se monta sobre el «+».
    let texto = text(etiqueta).size(theme::SMALL_SIZE).color(theme::bloqueado()).wrapping(iced::widget::text::Wrapping::None);
    Some(theme::btn(texto).padding([4, 10]).on_press(Message::OpenQuien).style(theme::row(false)).into())
}

fn cabecera(etiqueta: &str) -> Element<'_, Message> {
    container(text(etiqueta.to_string()).size(theme::SMALL_SIZE).color(theme::apagado()))
        .height(Length::Fixed(CABECERA_H))
        .padding(iced::Padding { top: 22.0, bottom: 6.0, left: 10.0, right: 10.0 })
        .into()
}

fn mensaje(texto: impl Into<String>, color: iced::Color) -> Element<'static, Message> {
    container(text(texto.into()).size(theme::BODY_SIZE).color(color))
        .height(Length::Fixed(MENSAJE_H))
        .center_y(Length::Fixed(MENSAJE_H))
        .padding([0, 10])
        .into()
}

/// Una fila de alto fijo: marca con forma, «papel · agente», proyecto, palabra y hace cuánto; debajo, una línea de lo
/// que dijo (sin markdown, cortada). Sin resumen, la segunda línea queda vacía: el alto no cambia.
fn fila_view<'a>(app: &'a App, f: &Fila, indice: usize, elegida: bool, ahora: u64) -> Option<Element<'a, Message>> {
    let p = app.panes.iter().find(|p| p.id == f.id)?;
    let proyecto_nombre = p.workspace.as_deref().map(|k| app.alias.get(k).cloned().unwrap_or_else(|| k.to_string()));
    let mut linea = row![proyecto::forma(f.marca), text(proyecto::etiqueta_agente(app, p)).size(theme::BODY_SIZE).color(theme::texto()).wrapping(iced::widget::text::Wrapping::None)]
        .spacing(8)
        .align_y(Alignment::Center);
    if let Some(nombre) = proyecto_nombre {
        linea = linea.push(text(format!("· {nombre}")).size(theme::BODY_SIZE).color(theme::apagado()).wrapping(iced::widget::text::Wrapping::None));
    }
    linea = linea
        .push(text(proyecto::palabra(f.marca)).size(theme::SMALL_SIZE).color(proyecto::color(f.marca)))
        .push(Space::with_width(Length::Fill))
        .push(text(hace(f.desde, ahora)).size(theme::SMALL_SIZE).color(theme::apagado()).wrapping(iced::widget::text::Wrapping::None));
    let resumen = f.texto.as_deref().map(|t| linea_resumen(t, RESUMEN_MAX)).unwrap_or_default();
    let cuerpo = column![linea, row![Space::with_width(18.0), text(resumen).size(theme::SMALL_SIZE).color(theme::apagado()).wrapping(iced::widget::text::Wrapping::None)]].spacing(2);
    Some(
        theme::btn(container(cuerpo).width(Length::Fill).height(Length::Fixed(FILA_H)).padding([8, 10]).clip(true))
            .padding(0)
            .width(Length::Fill)
            .on_press(Message::QuienPick(indice))
            .style(theme::row(elegida))
            .into(),
    )
}

/// La vista completa. `app.quien` es la fila elegida (índice en `elegibles`); el desplazamiento la mantiene a la vista.
pub fn vista(app: &App) -> Element<'_, Message> {
    let r = de_app(app);
    let cursor = app.quien.unwrap_or(0);
    let ahora = ahora();
    let elegibles = elegibles(&r);
    let mut cuerpo = column![].spacing(0);

    if r.espera.is_empty() && r.trabajando.is_empty() && r.calma == 0 && r.sin_datos == 0 {
        cuerpo = cuerpo.push(mensaje("Nadie te espera.", theme::texto_suave()));
    } else {
        cuerpo = cuerpo.push(cabecera("TE ESPERAN"));
        if r.espera.is_empty() {
            cuerpo = cuerpo.push(mensaje("Nadie te espera ahora.", theme::texto_suave()));
        }
        for f in &r.espera {
            let indice = elegibles.iter().position(|&id| id == f.id).unwrap_or(0);
            cuerpo = cuerpo.push(fila_view(app, f, indice, indice == cursor, ahora).unwrap_or_else(|| Space::with_height(0).into()));
        }

        cuerpo = cuerpo.push(cabecera("TRABAJANDO"));
        if r.trabajando.is_empty() {
            cuerpo = cuerpo.push(mensaje("Nada en marcha.", theme::texto_suave()));
        }
        for f in &r.trabajando {
            let indice = elegibles.iter().position(|&id| id == f.id).unwrap_or(0);
            cuerpo = cuerpo.push(fila_view(app, f, indice, indice == cursor, ahora).unwrap_or_else(|| Space::with_height(0).into()));
        }

        cuerpo = cuerpo.push(cabecera("EN CALMA"));
        let calma = match r.calma {
            0 => "Ninguno en calma.".to_string(),
            1 => "1 agente en calma, sin nada que decidir".to_string(),
            n => format!("{n} agentes en calma, sin nada que decidir"),
        };
        cuerpo = cuerpo.push(mensaje(calma, theme::texto_suave()));
        if r.sin_datos > 0 {
            cuerpo = cuerpo.push(container(text(format!("sin datos: {}", r.sin_datos)).size(theme::SMALL_SIZE).color(theme::apagado())).height(Length::Fixed(MENSAJE_H)).center_y(Length::Fixed(MENSAJE_H)).padding([0, 10]));
        }
    }

    let lista = iced::widget::scrollable(cuerpo)
        .id(scroll_id())
        .on_scroll(|v| Message::QuienScroll(v.absolute_offset().y, v.bounds().height))
        .height(Length::Fill);
    let pie = text("↑ ↓ elegir    Enter ir al agente    Esc cerrar").size(theme::SMALL_SIZE).color(theme::apagado());
    let contenido = column![lista, container(pie).padding([0, 10])].spacing(0).height(Length::Fill);
    let centro = container(contenido).max_width(680.0).height(Length::Fill);
    container(centro)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding { top: 28.0, bottom: 20.0, left: 16.0, right: 16.0 })
        .align_x(iced::alignment::Horizontal::Center)
        .style(theme::surface(theme::superficie()))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agente(id: u32, status: Status, hooked: bool, desde: Option<u64>) -> PaneInfo {
        PaneInfo {
            mcp_sin_sesion: vec![], propietario: None, huerfana: false,
            id,
            name: format!("a{id}"),
            status,
            manager: None,
            cmd: vec![],
            unacked: 0,
            oldest_unacked_secs: None,
            orphan: false,
            waiting_on: None,
            waiting_secs: None,
            workspace: None,
            cwd: None,
            programa: None,
            titulo_osc: None,
            usage: None,
            title: None,
            agent: true,
            hooked,
            frenado: false,
            resultado_pendiente: None,
            estado_desde: desde,
            texto: None,
            resuelto_para_agente: false,
            retomable: false, retomar_agente: None, retomar_motivo: None,
        }
    }

    #[test]
    fn te_esperan_pone_primero_la_decision_luego_el_fallo_y_luego_lo_no_visto() {
        let panes = [
            agente(1, Status::Done, true, Some(10)),    // terminó sin ver
            agente(2, Status::Failed, true, Some(50)),  // falló
            agente(3, Status::Blocked, true, Some(90)), // pide una decisión, la más reciente
            agente(4, Status::Blocked, true, Some(20)), // pide una decisión, lleva más
        ];
        let r = reparto(&panes, |id| id == 1);
        assert_eq!(elegibles(&r), vec![4, 3, 2, 1], "decisión antes que fallo antes que no visto; a igualdad, el que más lleva");
    }

    #[test]
    fn trabajando_y_calma_van_aparte_y_calma_solo_cuenta() {
        let panes = [agente(1, Status::Working, true, Some(5)), agente(2, Status::Idle, true, Some(5)), agente(3, Status::Done, true, Some(5))];
        let r = reparto(&panes, |_| false);
        assert_eq!(elegibles(&r), vec![1], "trabajando se elige; calma no");
        assert_eq!(r.calma, 2, "idle y terminado-visto cuentan en calma");
        assert!(r.espera.is_empty());
    }

    #[test]
    fn un_agente_sin_hooks_va_a_sin_datos_y_no_a_calma() {
        let panes = [agente(1, Status::Idle, false, None), agente(2, Status::Working, false, None)];
        let r = reparto(&panes, |_| false);
        assert_eq!((r.sin_datos, r.calma), (2, 0));
        assert!(elegibles(&r).is_empty());
    }

    #[test]
    fn terminales_sueltas_y_terminados_no_cuentan() {
        let mut shell = agente(1, Status::Blocked, true, Some(1));
        shell.agent = false;
        let mut muerto = agente(2, Status::Exited, true, Some(1));
        muerto.resultado_pendiente = None;
        let r = reparto(&[shell, muerto], |_| false);
        assert_eq!(r, Reparto::default());
    }

    #[test]
    fn el_orden_de_trabajando_pone_primero_al_que_lleva_mas() {
        let panes = [agente(1, Status::Working, true, Some(300)), agente(2, Status::Working, true, Some(100))];
        assert_eq!(elegibles(&reparto(&panes, |_| false)), vec![2, 1]);
    }

    #[test]
    fn hace_sin_hora_no_inventa_nada() {
        assert_eq!(hace(None, 1000), "");
        assert_eq!(hace(Some(1000), 1030), "hace un momento");
        assert_eq!(hace(Some(1000), 1000 + 4 * 60), "hace 4 min");
        assert_eq!(hace(Some(0), 2 * 3600), "hace 2 h");
    }

    #[test]
    fn el_resumen_es_una_linea_sin_markdown_y_cortada() {
        assert_eq!(linea_resumen("**Plan** listo\n\nmás texto", 100), "Plan listo");
        assert_eq!(linea_resumen("\n  \n# Título `x`\n- paso", 100), "Título x");
        assert_eq!(linea_resumen("", 100), "");
        let largo = "a".repeat(150);
        let corto = linea_resumen(&largo, 20);
        assert_eq!(corto.chars().count(), 20, "cortado con …");
        assert!(corto.ends_with('…'));
    }

    #[test]
    fn la_seleccion_con_teclado_queda_siempre_a_la_vista() {
        let vh = 480.0;
        let mut offset = 0.0;
        for indice in 0..22 {
            let y = CABECERA_H + indice as f32 * FILA_H;
            if let Some(nuevo) = desplazamiento_para(y, FILA_H, offset, vh) {
                offset = nuevo;
            }
            assert!(y >= offset && y + FILA_H <= offset + vh, "la fila {indice} fuera de [{offset}, {})", offset + vh);
        }
        assert_eq!(desplazamiento_para(100.0, FILA_H, 200.0, vh), Some(100.0), "subir: la fila queda arriba");
        assert_eq!(desplazamiento_para(300.0, FILA_H, 0.0, vh), None, "dentro: no hay que mover nada");
    }
}
