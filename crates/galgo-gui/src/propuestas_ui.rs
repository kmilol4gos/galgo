//! Propuestas de agentes en la GUI: el aviso discreto, el recuadro que muestra todo lo que se creará y la creación al
//! aprobar. Solo la persona decide: el aviso no roba el foco ni abre nada, y el recuadro se abre con clic o desde la paleta.

use super::*;
use galgo_proto::{AgentePropuesto, PropuestaInfo};
use iced::widget::{column, container, row, scrollable, text, Space};
use iced::{Alignment, Length};

/// Alto máximo de la lista de instrucciones dentro del recuadro (se desplaza).
const ALTO_INSTRUCCIONES: f32 = 260.0;
/// Líneas de instrucciones que caben sin desplazar.
const LINEAS_VISIBLES: usize = 8;

/// Aviso en la barra: «<agente> propone N agente(s)». Sin propuestas, nada.
pub fn aviso(app: &App) -> Option<Element<'_, Message>> {
    let p = app.propuestas.first()?;
    let n = p.agentes.len();
    let etiqueta = format!("«{}» propone {} agente{}", p.proponente, n, if n == 1 { "" } else { "s" });
    let texto = text(etiqueta).size(theme::SMALL_SIZE).color(theme::ACCENT).wrapping(iced::widget::text::Wrapping::None);
    Some(theme::btn(texto).padding([4, 10]).on_press(Message::OpenPropuesta(p.id)).style(theme::row(false)).into())
}

/// De dónde sale el proyecto de la propuesta, para que la persona lo vea de un vistazo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origen {
    /// No existe: lo creará esta propuesta.
    Nuevo,
    /// Ya existe y es el del proponente.
    DelProponente,
    /// Ya existe y es de otro (otro equipo): los agentes que entren podrán recibir y delegar tareas ahí.
    Ajeno,
}

/// Dónde cae el proyecto: si no existe, nuevo; si es el del proponente, suyo; si no, ajeno.
pub fn origen(existe: bool, proyecto_del_proponente: Option<&str>, proyecto: &str) -> Origen {
    if !existe {
        Origen::Nuevo
    } else if proyecto_del_proponente == Some(proyecto) {
        Origen::DelProponente
    } else {
        Origen::Ajeno
    }
}

fn etiqueta_origen(o: Origen) -> &'static str {
    match o {
        Origen::Nuevo => "proyecto NUEVO (lo crea esta propuesta)",
        Origen::DelProponente => "del proponente",
        Origen::Ajeno => "proyecto AJENO: ya existe y no es el del proponente",
    }
}

/// Una línea de un agente en el recuadro: nombre, programa y modelo, papel, avisos; debajo, sus instrucciones (se desplazan).
fn agente_view<'a>(a: &'a AgentePropuesto, avisos: Vec<String>) -> Element<'a, Message> {
    let modelo = a.modelo.clone().unwrap_or_else(|| "predeterminado".into());
    let cabecera = row![
        text(a.nombre.clone()).size(theme::BODY_SIZE).color(theme::TEXT),
        text(format!("· {} · {modelo}", programa_de(a))).size(theme::SMALL_SIZE).color(theme::DIM),
        text(format!("· {}", a.papel)).size(theme::SMALL_SIZE).color(theme::TEXT_SOFT),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let mut bloque = column![cabecera].spacing(6);
    for aviso in avisos {
        bloque = bloque.push(text(format!("Aviso · {aviso}")).size(theme::SMALL_SIZE).color(theme::BLOCKED));
    }
    if let Some(i) = &a.instrucciones {
        // Si no caben, se desplazan; y se dice cuánto hay, para que nadie apruebe sin verlo entero.
        let lineas = i.lines().count();
        bloque = bloque.push(
            container(scrollable(text(i.clone()).size(theme::SMALL_SIZE).color(theme::TEXT_SOFT)).height(Length::Shrink))
                .max_height(ALTO_INSTRUCCIONES)
                .padding([6, 8])
                .width(Length::Fill)
                .style(theme::surface(theme::TERM_BG)),
        );
        if lineas > LINEAS_VISIBLES {
            bloque = bloque.push(text(format!("↓ hay más: {lineas} líneas en total, desplaza las instrucciones para verlas todas")).size(theme::SMALL_SIZE).color(theme::ACCENT));
        }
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
        text(format!("Proyecto: {} · {}", p.proyecto, etiqueta_origen(origen_de(app, p)))).size(theme::SMALL_SIZE).color(theme::TEXT_SOFT),
        text(format!("Carpeta: {}", p.carpeta)).size(theme::SMALL_SIZE).color(theme::TEXT_SOFT),
        text("Cada uno arranca con su programa (claude, pi u opencode), dentro del proyecto. Lo que pida un agente solo se crea si lo apruebas.")
            .size(theme::SMALL_SIZE)
            .color(theme::DIM),
    ]
    .spacing(4);
    let mut lista = column![].spacing(8);
    // Lo que se sabe de cada programa ahora: los instalados, y el MCP sin sesión de los OpenCode que ya hay.
    let mcp_opencode: Vec<String> = app.panes.iter().filter(|q| q.cmd.iter().any(|c| c.ends_with("opencode"))).flat_map(|q| q.mcp_sin_sesion.clone()).collect();
    for a in &p.agentes {
        lista = lista.push(agente_view(a, avisos_agente(a, &app.programas, &mcp_opencode)));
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

/// El origen de una propuesta según lo que hay ahora en la GUI (el proyecto existe si tiene paneles o está en la lista).
fn origen_de(app: &App, p: &PropuestaInfo) -> Origen {
    let existe = app.explicit.contains_key(&p.proyecto) || app.panes.iter().any(|q| q.workspace.as_deref() == Some(p.proyecto.as_str()));
    let del_proponente = app.panes.iter().find(|q| q.name == p.proponente).and_then(|q| q.workspace.clone());
    origen(existe, del_proponente.as_deref(), &p.proyecto)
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
        // Cada programa con su arranque: claude y opencode con la integración de galgo (MCP, rol libre); PI con su
        // comando (su extensión le da la conexión, instalada por el usuario).
        let req = match programa_de(a) {
            "claude" => {
                let cmd = launch::Agent::Claude.command_with(&login_shell(), a.modelo.as_deref());
                galgo_proto::orquestacion::argv_con_extra(&cmd, &a.nombre, "libre", mcp, sock, galgo, a.instrucciones.as_deref())
                    .map(|argv| launch::orquestado_en_shell(&a.nombre, &login_shell(), &info.carpeta, Some(info.proyecto.clone()), &argv, rows, cols))
            }
            "opencode" => argv_opencode_para(&a.nombre, a.instrucciones.as_deref(), rutas).map(|argv| {
                launch::orquestado_en_shell(&a.nombre, &login_shell(), &info.carpeta, Some(info.proyecto.clone()), &argv, rows, cols)
            }),
            "pi" => {
                let mut cmd = vec!["pi".to_string()];
                if let Some(m) = &a.modelo {
                    cmd.extend(["--model".to_string(), m.clone()]);
                }
                Ok(launch::comando_en_shell(&a.nombre, &login_shell(), &info.carpeta, Some(info.proyecto.clone()), &cmd, rows, cols))
            }
            otro => Err(format!("programa no admitido: {otro}")),
        };
        let mut req = match req {
            Ok(r) => r,
            Err(e) => {
                fallidos.push(format!("{}: {e}", a.nombre));
                continue;
            }
        };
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


/// Con qué programa arranca un agente propuesto (claude si no se dice).
pub fn programa_de(a: &AgentePropuesto) -> &str {
    a.programa.as_deref().unwrap_or("claude")
}

/// OpenCode en modo orquestador, con sus instrucciones de rol (y las extra aprobadas): ver `orquestacion::argv_opencode`.
fn argv_opencode_para(nombre: &str, instrucciones: Option<&str>, rutas: &(String, String, String)) -> Result<Vec<String>, String> {
    let (galgo, mcp, sock) = rutas;
    let runtime = galgo_proto::socket_path().parent().unwrap_or(std::path::Path::new(".")).join("opencode");
    let user = galgo_proto::opencode::config_del_usuario().ok_or("no encuentro el directorio de configuración de OpenCode")?;
    galgo_proto::orquestacion::argv_opencode(&["opencode".to_string()], nombre, "libre", instrucciones, mcp, sock, galgo, &runtime, &user)
}

/// Lo que el recuadro avisa de un agente propuesto: si su programa no está instalado, si PI no recibe las instrucciones
/// (no tiene dónde ponerlas al arrancar), y si OpenCode tiene MCP sin sesión (solo se sabe por sus paneles que ya existen).
pub fn avisos_agente(a: &AgentePropuesto, instalados: &[String], mcp_sin_sesion_opencode: &[String]) -> Vec<String> {
    let programa = programa_de(a);
    let mut v = Vec::new();
    if !instalados.iter().any(|p| p == programa) {
        v.push(format!("{programa} no está instalado en esta máquina: no arrancará"));
    }
    if programa == "pi" && a.instrucciones.is_some() {
        v.push("PI no recibe las instrucciones al arrancar: no se le aplican".into());
    }
    if programa == "opencode" {
        if mcp_sin_sesion_opencode.is_empty() {
            v.push("OpenCode: sus MCP se verán al arrancarlo (no hay otro panel de OpenCode que lo diga)".into());
        } else {
            v.push(format!("OpenCode tiene MCP sin sesión ({}): lo que los necesite fallará", mcp_sin_sesion_opencode.join(", ")));
        }
    }
    v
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
            .map(|i| AgentePropuesto { nombre: format!("r{i}"), papel: "revisa".into(), instrucciones: Some("## Plan\n- uno".into()), modelo: Some("haiku".into()), programa: None })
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

    /// La fila de un agente creado por propuesta muestra su nombre como papel: «revisor · claude», no el papel largo.
    #[test]
    fn la_fila_muestra_el_nombre_del_agente_no_el_papel_largo() {
        let mut app = App::default();
        let json = serde_json::json!({ "id": 5, "name": "revisor", "status": "idle", "cmd": ["/bin/claude"], "unacked": 0, "orphan": false, "agent": true, "hooked": false, "frenado": false });
        app.panes.push(serde_json::from_value(json).unwrap());
        assert_eq!(crate::proyecto::etiqueta_agente(&app, &app.panes[0]), "revisor · claude");
    }

    #[test]
    fn el_origen_del_proyecto_es_nuevo_propio_o_ajeno() {
        assert_eq!(origen(false, None, "p"), Origen::Nuevo);
        assert_eq!(origen(true, Some("p"), "p"), Origen::DelProponente);
        assert_eq!(origen(true, Some("otro"), "p"), Origen::Ajeno, "existe y es de otro equipo");
        assert_eq!(origen(true, None, "p"), Origen::Ajeno, "el proponente sin proyecto: el existente no es suyo");
    }

    /// El recuadro avisa lo que no arrancará o no recibirá: programa no instalado, instrucciones que PI no puede recibir,
    /// y MCP sin sesión de OpenCode (solo lo que ya se sabe).
    #[test]
    fn los_avisos_del_recuadro_dicen_lo_que_no_arrancara() {
        let con = |programa: &str, instr: Option<&str>| AgentePropuesto {
            nombre: "x".into(),
            papel: "p".into(),
            instrucciones: instr.map(String::from),
            modelo: None,
            programa: Some(programa.into()),
        };
        let instalados = vec!["claude".to_string(), "opencode".to_string()];
        assert!(avisos_agente(&con("pi", None), &instalados, &[]).iter().any(|a| a.contains("pi no está instalado")));
        assert!(avisos_agente(&con("pi", Some("haz X")), &instalados, &[]).iter().any(|a| a.contains("PI no recibe las instrucciones")));
        let mcp = vec!["openseo".to_string()];
        assert!(avisos_agente(&con("opencode", None), &instalados, &mcp).iter().any(|a| a.contains("MCP sin sesión (openseo)")));
        assert!(avisos_agente(&con("claude", None), &instalados, &[]).is_empty(), "claude instalado, sin nada que avisar");
    }
}
