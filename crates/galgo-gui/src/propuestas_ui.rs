//! Propuestas de agentes en la GUI: el aviso discreto, el recuadro que muestra todo lo que se creará y la creación al
//! aprobar. Solo la persona decide: el aviso no roba el foco ni abre nada, y el recuadro se abre con clic o desde la paleta.

use super::*;
use galgo_proto::{AgentePropuesto, PropuestaInfo};
use iced::widget::{column, container, row, scrollable, text, Space};
use iced::{Alignment, Length};

/// Alto máximo de la lista de instrucciones dentro del recuadro (se desplaza).
const ALTO_INSTRUCCIONES: f32 = 260.0;

/// Aviso en la barra: «<agente> propone N agente(s)». Sin propuestas, nada.
pub fn aviso(app: &App) -> Option<Element<'_, Message>> {
    let p = app.propuestas.first()?;
    let n = p.agentes.len();
    let etiqueta = format!("«{}» propone {} agente{}", p.proponente, n, if n == 1 { "" } else { "s" });
    let texto = text(etiqueta).size(theme::SMALL_SIZE).color(theme::ACCENT).wrapping(iced::widget::text::Wrapping::None);
    Some(theme::btn(texto).padding([4, 10]).on_press(Message::OpenPropuesta(p.id)).style(theme::row(false)).into())
}

/// Una línea de un agente en el recuadro: nombre, modelo y papel; debajo, sus instrucciones completas (se desplazan).
fn agente_view<'a>(a: &'a AgentePropuesto) -> Element<'a, Message> {
    let modelo = a.modelo.clone().unwrap_or_else(|| "predeterminado".into());
    let cabecera = row![
        text(a.nombre.clone()).size(theme::BODY_SIZE).color(theme::TEXT),
        text(format!("· {modelo}")).size(theme::SMALL_SIZE).color(theme::DIM),
        text(format!("· {}", a.papel)).size(theme::SMALL_SIZE).color(theme::TEXT_SOFT),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let mut bloque = column![cabecera].spacing(6);
    if let Some(i) = &a.instrucciones {
        bloque = bloque.push(
            container(scrollable(text(i.clone()).size(theme::SMALL_SIZE).color(theme::TEXT_SOFT)).height(Length::Shrink))
                .max_height(ALTO_INSTRUCCIONES)
                .padding([6, 8])
                .width(Length::Fill)
                .style(theme::surface(theme::TERM_BG)),
        );
    } else {
        bloque = bloque.push(text("sin instrucciones adicionales").size(theme::SMALL_SIZE).color(theme::DIM));
    }
    container(bloque).padding([8, 10]).width(Length::Fill).into()
}

/// El recuadro: proponente, proyecto, carpeta y cada agente con sus instrucciones completas. «Rechazar» y «Aprobar»;
/// Enter solo no aprueba (⌘Enter sí, en el teclado).
pub fn dialogo(app: &App) -> Option<Element<'_, Message>> {
    let id = app.propuesta_abierta?;
    let p = app.propuestas.iter().find(|p| p.id == id)?;
    let encabezado = column![
        text(format!("«{}» propone crear {} agente{}", p.proponente, p.agentes.len(), if p.agentes.len() == 1 { "" } else { "s" }))
            .size(theme::BODY_SIZE + 2.0)
            .color(theme::TEXT),
        text(format!("Proyecto: {}", p.proyecto)).size(theme::SMALL_SIZE).color(theme::TEXT_SOFT),
        text(format!("Carpeta: {}", p.carpeta)).size(theme::SMALL_SIZE).color(theme::TEXT_SOFT),
        text("Cada uno arranca como Claude en modo orquestador, dentro del proyecto. Lo que pida un agente solo se crea si lo apruebas.")
            .size(theme::SMALL_SIZE)
            .color(theme::DIM),
    ]
    .spacing(4);
    let mut lista = column![].spacing(8);
    for a in &p.agentes {
        lista = lista.push(agente_view(a));
    }
    let acciones = row![
        Space::with_width(Length::Fill),
        theme::btn(text("Rechazar").size(theme::SMALL_SIZE + 1.0).color(theme::TEXT_SOFT))
            .padding([6, 14])
            .on_press(Message::DecidirPropuesta(p.id, false))
            .style(theme::row(false)),
        theme::btn_primary(text("Aprobar  ⌘Enter").size(theme::SMALL_SIZE + 1.0))
            .padding([6, 14])
            .on_press(Message::DecidirPropuesta(p.id, true)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let pista = text("Esc cierra sin decidir").size(theme::SMALL_SIZE).color(theme::DIM);
    let cuerpo = column![
        container(encabezado).padding([14, 16]),
        theme::rule(false),
        container(scrollable(lista).height(Length::Shrink)).max_height(520.0).padding([6, 8]),
        theme::rule(false),
        container(column![acciones, pista].spacing(6)).padding([10, 16]),
    ];
    Some(cuerpo.into())
}

/// Crea los agentes aprobados: uno por uno, en su proyecto, con el mismo arranque que «+ Agregar → Claude». Cada uno que
/// falla se anota con su motivo; los que se crearon siguen (se dice cuáles). Al final informa al daemon.
pub fn crear_agentes(info: &PropuestaInfo, existentes: &[String], rutas: &(String, String, String), rows: u16, cols: u16) -> (Vec<PaneInfo>, Vec<String>, Vec<String>) {
    let (galgo, mcp, sock) = rutas;
    let mut paneles = Vec::new();
    let mut creados = Vec::new();
    let mut fallidos = Vec::new();
    for a in &info.agentes {
        if existentes.iter().any(|n| n == &a.nombre) {
            fallidos.push(format!("{}: ya hay un panel con ese nombre", a.nombre));
            continue;
        }
        let cmd = launch::Agent::Claude.command_with(&login_shell(), a.modelo.as_deref());
        let argv = match galgo_proto::orquestacion::argv_con_extra(&cmd, &a.nombre, "libre", mcp, sock, galgo, a.instrucciones.as_deref()) {
            Ok(v) => v,
            Err(e) => {
                fallidos.push(format!("{}: {e}", a.nombre));
                continue;
            }
        };
        let mut req = launch::orquestado_en_shell(&a.nombre, &login_shell(), &info.carpeta, Some(info.proyecto.clone()), &argv, rows, cols);
        if let Request::Spawn { propuesta, .. } = &mut req {
            *propuesta = Some(info.id);
        }
        match request(req).and_then(|v| serde_json::from_value::<PaneInfo>(v).map_err(|e| e.to_string())) {
            Ok(p) => {
                creados.push(a.nombre.clone());
                paneles.push(p);
            }
            Err(e) => fallidos.push(format!("{}: {e}", a.nombre)),
        }
    }
    let _ = request(Request::ResolverPropuesta { id: info.id, creados: creados.clone(), fallidos: fallidos.clone() });
    (paneles, creados, fallidos)
}

/// Los papeles de los agentes creados, para que la fila muestre «papel · agente».
pub fn papeles(info: &PropuestaInfo) -> Vec<(String, String)> {
    info.agentes.iter().map(|a| (a.nombre.clone(), a.papel.clone())).collect()
}

/// Carga las propuestas pendientes del daemon (la GUI las consulta con el mismo ritmo que la lista de paneles).
pub fn cargar() -> Task<Message> {
    Task::perform(
        async { tokio::task::spawn_blocking(|| request(Request::Propuestas)).await.map_err(|e| e.to_string()).and_then(|r| r) },
        |r| Message::Propuestas(r.and_then(|v| serde_json::from_value::<Vec<PropuestaInfo>>(v).map_err(|e| e.to_string()))),
    )
}

/// Decide una propuesta (la persona). Al aprobar, el resultado trae lo que se crea.
pub fn decidir(id: u64, aprobar: bool, resumen: String) -> Task<Message> {
    Task::perform(
        async move { tokio::task::spawn_blocking(move || request(Request::DecidirPropuesta { id, aprobar, resumen })).await.map_err(|e| e.to_string()).and_then(|r| r) },
        move |r| Message::PropuestaDecidida(id, aprobar, r),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn propuesta(id: u64, n: usize) -> PropuestaInfo {
        let agentes = (0..n)
            .map(|i| AgentePropuesto { nombre: format!("r{i}"), papel: "revisa".into(), instrucciones: Some("## Plan\n- uno".into()), modelo: Some("haiku".into()) })
            .collect();
        PropuestaInfo { id, proponente: "jefe".into(), proyecto: "plataforma".into(), carpeta: "/proyecto".into(), agentes, resumen: String::new() }
    }

    /// Sin propuestas no hay aviso ni recuadro; con una pendiente, el aviso la nombra y el recuadro la muestra.
    #[test]
    fn el_aviso_y_el_recuadro_solo_con_propuestas_pendientes() {
        let mut app = App::default();
        assert!(aviso(&app).is_none() && dialogo(&app).is_none());
        app.propuestas = vec![propuesta(1, 2)];
        assert!(aviso(&app).is_some(), "aviso discreto");
        assert!(dialogo(&app).is_none(), "el recuadro no se abre solo");
        app.propuesta_abierta = Some(1);
        assert!(dialogo(&app).is_some());
    }

    /// Esc cierra sin decidir; Enter solo no cierra ni aprueba (⌘Enter aprueba: lo decide el daemon).
    #[test]
    fn esc_cierra_y_enter_solo_no_decide() {
        let mut app = App { propuestas: vec![propuesta(1, 1)], propuesta_abierta: Some(1), ..Default::default() };
        let enter = Message::Event(Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::Enter),
            modified_key: Key::Named(Named::Enter),
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
        }));
        let _ = super::super::update(&mut app, enter);
        assert_eq!(app.propuesta_abierta, Some(1), "Enter solo: el recuadro sigue");
        assert_eq!(app.propuestas.len(), 1, "y nada se decidió");
        let esc = Message::Event(Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Named(Named::Escape),
            modified_key: Key::Named(Named::Escape),
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
        }));
        let _ = super::super::update(&mut app, esc);
        assert_eq!(app.propuesta_abierta, None, "Esc cierra sin decidir");
        assert_eq!(app.propuestas.len(), 1);
    }

    /// Un nombre que ya existe no crea nada: se anota como fallido con su motivo.
    #[test]
    fn un_nombre_ya_usado_no_crea_el_agente() {
        let info = propuesta(7, 1);
        let rutas = ("/b/galgo".to_string(), "/b/galgo-mcp".to_string(), "/s.sock".to_string());
        let (paneles, creados, fallidos) = crear_agentes(&info, &["r0".to_string()], &rutas, 24, 80);
        assert!(paneles.is_empty() && creados.is_empty());
        assert!(fallidos.iter().any(|f| f.contains("r0") && f.contains("ya hay un panel")), "{fallidos:?}");
    }

    #[test]
    fn los_papeles_salen_de_la_propuesta() {
        assert_eq!(papeles(&propuesta(1, 2)), vec![("r0".to_string(), "revisa".to_string()), ("r1".to_string(), "revisa".to_string())]);
    }
}
