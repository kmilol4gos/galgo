//! Vista «quién me necesita» (docs/diseno-proyectos.md, paso 2). Cubre el área de la terminal y deja las píldoras de
//! proyecto arriba. Tres bloques: TE ESPERAN (bloqueado, falló, terminó sin ver), TRABAJANDO y EN CALMA (solo el recuento).
//! Solo agentes; un agente sin hooks va aparte, como «sin datos», y nunca se cuenta en calma.

use super::*;
use crate::proyecto::{self, Marca};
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

/// Botón de la barra con cuántos te esperan. Solo aparece si hay alguno.
pub fn indicador(app: &App) -> Option<Element<'_, Message>> {
    let n = de_app(app).espera.len();
    if n == 0 {
        return None;
    }
    let etiqueta = if n == 1 { "1 te espera".to_string() } else { format!("{n} te esperan") };
    // Sin partir la línea: en ventana estrecha la barra la aprieta, y un «te esperan» partido se monta sobre el «+».
    let texto = text(etiqueta).size(theme::SMALL_SIZE).color(theme::BLOCKED).wrapping(iced::widget::text::Wrapping::None);
    Some(theme::btn(texto).padding([4, 10]).on_press(Message::OpenQuien).style(theme::row(false)).into())
}

fn cabecera(etiqueta: &str) -> Element<'_, Message> {
    container(text(etiqueta.to_string()).size(theme::SMALL_SIZE).color(theme::DIM)).padding(iced::Padding { top: 22.0, bottom: 6.0, left: 10.0, right: 10.0 }).into()
}

/// Una fila: marca con forma, «papel · agente», proyecto, palabra de su estado y hace cuánto; debajo, lo que dijo.
fn fila_view<'a>(app: &'a App, f: &Fila, indice: usize, elegida: bool, ahora: u64) -> Option<Element<'a, Message>> {
    let p = app.panes.iter().find(|p| p.id == f.id)?;
    let proyecto_nombre = p.workspace.as_deref().map(|k| app.alias.get(k).cloned().unwrap_or_else(|| k.to_string()));
    let mut linea = row![proyecto::forma(f.marca), text(proyecto::etiqueta_agente(app, p)).size(theme::BODY_SIZE).color(theme::TEXT)]
        .spacing(8)
        .align_y(Alignment::Center);
    if let Some(nombre) = proyecto_nombre {
        linea = linea.push(text(format!("· {nombre}")).size(theme::BODY_SIZE).color(theme::DIM));
    }
    linea = linea
        .push(text(proyecto::palabra(f.marca)).size(theme::SMALL_SIZE).color(proyecto::color(f.marca)))
        .push(Space::with_width(Length::Fill))
        .push(text(hace(f.desde, ahora)).size(theme::SMALL_SIZE).color(theme::DIM));
    let mut cuerpo = column![linea].spacing(2);
    if let Some(t) = &f.texto {
        cuerpo = cuerpo.push(row![Space::with_width(18.0), text(t.clone()).size(theme::SMALL_SIZE).color(theme::DIM)]);
    }
    Some(
        theme::btn(container(cuerpo).width(Length::Fill).padding([8, 10]).clip(true))
            .padding(0)
            .width(Length::Fill)
            .on_press(Message::QuienPick(indice))
            .style(theme::row(elegida))
            .into(),
    )
}

/// La vista completa. `app.quien` es la fila elegida (índice en `elegibles`).
pub fn vista(app: &App) -> Element<'_, Message> {
    let r = de_app(app);
    let cursor = app.quien.unwrap_or(0);
    let ahora = ahora();
    let elegibles = elegibles(&r);
    let mut cuerpo = column![].spacing(0);

    if r.espera.is_empty() && r.trabajando.is_empty() && r.calma == 0 && r.sin_datos == 0 {
        cuerpo = cuerpo.push(container(text("Nadie te espera.").size(theme::BODY_SIZE).color(theme::TEXT_SOFT)).padding([24, 10]));
    } else {
        cuerpo = cuerpo.push(cabecera("TE ESPERAN"));
        if r.espera.is_empty() {
            cuerpo = cuerpo.push(container(text("Nadie te espera ahora.").size(theme::BODY_SIZE).color(theme::TEXT_SOFT)).padding([6, 10]));
        }
        for f in &r.espera {
            let indice = elegibles.iter().position(|&id| id == f.id).unwrap_or(0);
            cuerpo = cuerpo.push(fila_view(app, f, indice, indice == cursor, ahora).unwrap_or_else(|| Space::with_height(0).into()));
        }

        cuerpo = cuerpo.push(cabecera("TRABAJANDO"));
        if r.trabajando.is_empty() {
            cuerpo = cuerpo.push(container(text("Nada en marcha.").size(theme::BODY_SIZE).color(theme::TEXT_SOFT)).padding([6, 10]));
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
        cuerpo = cuerpo.push(container(text(calma).size(theme::BODY_SIZE).color(theme::TEXT_SOFT)).padding([6, 10]));
        if r.sin_datos > 0 {
            cuerpo = cuerpo.push(container(text(format!("sin datos: {}", r.sin_datos)).size(theme::SMALL_SIZE).color(theme::DIM)).padding([10, 10]));
        }
    }

    let pie = text("↑ ↓ elegir    Enter ir al agente    Esc cerrar").size(theme::SMALL_SIZE).color(theme::DIM);
    let contenido = column![cuerpo, Space::with_height(Length::Fill), container(pie).padding([0, 10])].spacing(0).height(Length::Fill);
    let centro = container(contenido).max_width(680.0).height(Length::Fill);
    container(centro)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding { top: 28.0, bottom: 20.0, left: 16.0, right: 16.0 })
        .align_x(iced::alignment::Horizontal::Center)
        .style(theme::surface(theme::TERM_BG))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agente(id: u32, status: Status, hooked: bool, desde: Option<u64>) -> PaneInfo {
        PaneInfo {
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
}
