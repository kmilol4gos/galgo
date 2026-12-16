//! Retomar la sesión del agente de un panel (Claude, Codex, PI u OpenCode) tras un reinicio.
//!
//! El daemon retoma solo, al arrancar, los agentes que estaban en marcha (reanudar.rs). Aquí está lo que ve la persona:
//! el aviso «Se retomaron N de M sesiones» con su detalle; en un panel que no se pudo retomar (sin sesión conocida, o
//! que ya no está), «sin sesión para retomar» con «Abrir nuevo» y «Elegir sesión…» (las recientes de ese agente en esa
//! carpeta); y el aviso de la barra para un panel con sesión que la persona cerró. Nada se abre en silencio.

use super::*;
use iced::widget::{column, scrollable, text, Space};

fn nombre_agente(a: Option<&str>) -> &str {
    match a {
        Some("claude") | None => "Claude",
        Some("codex") => "Codex",
        Some("pi") => "PI",
        Some("opencode") => "OpenCode",
        Some(otro) => otro,
    }
}

fn boton<'a>(etiqueta: &'a str, principal: bool, m: Message) -> Element<'a, Message> {
    let color = if principal { theme::texto() } else { theme::texto_suave() };
    theme::btn(text(etiqueta).size(theme::SMALL_SIZE).color(color)).padding([4, 10]).on_press(m).style(theme::row(false)).into()
}

/// Aviso en la barra para el panel enfocado si tiene una sesión que retomar.
pub fn aviso(app: &App) -> Option<Element<'_, Message>> {
    let p = app.selected.and_then(|id| app.panes.iter().find(|p| p.id == id))?;
    if !p.retomable || p.status == Status::Exited {
        return None;
    }
    let agente = nombre_agente(p.retomar_agente.as_deref());
    let (texto, botones): (String, Vec<Element<'_, Message>>) = match &p.retomar_motivo {
        Some(_) => (
            format!("{} · sin sesión de {agente} para retomar", p.name),
            vec![boton("Abrir nuevo", true, Message::Retomar(p.name.clone(), true)), boton("Elegir sesión…", false, Message::ElegirSesion(Some(p.name.clone())))],
        ),
        None => (
            format!("aquí había un {} · {}", agente.to_lowercase(), p.name),
            vec![
                boton("Retomar", true, Message::Retomar(p.name.clone(), false)),
                boton("Elegir sesión…", false, Message::ElegirSesion(Some(p.name.clone()))),
                boton("Nueva", false, Message::Retomar(p.name.clone(), true)),
            ],
        ),
    };
    let t = text(texto).size(theme::SMALL_SIZE).color(theme::acento()).wrapping(iced::widget::text::Wrapping::None);
    let mut fila = row![t].spacing(6).align_y(iced::Alignment::Center);
    for b in botones {
        fila = fila.push(b);
    }
    Some(fila.into())
}

/// Cuerpo de un panel fantasma con agente: qué había, por qué no volvió solo y qué hacer.
pub fn fantasma<'a>(app: &'a App, p: &'a PaneInfo) -> Element<'a, Message> {
    let agente = nombre_agente(p.retomar_agente.as_deref());
    let mut col = column![].spacing(8);
    match &p.retomar_motivo {
        Some(motivo) => {
            let detalle = primera_mayuscula(motivo.trim_start_matches("sin sesión para retomar: "));
            col = col
                .push(text(format!("{} · sin sesión para retomar", p.name)).size(theme::BODY_SIZE).color(theme::texto()))
                .push(text(format!("Aquí había un {agente}. {detalle}.")).size(theme::BODY_SIZE).color(theme::texto_suave()))
                .push(row![boton("Abrir nuevo", true, Message::Retomar(p.name.clone(), true)), boton("Elegir sesión…", false, Message::ElegirSesion(Some(p.name.clone())))].spacing(8));
        }
        None => {
            col = col
                .push(text(format!("{} · aquí había un {agente}", p.name)).size(theme::BODY_SIZE).color(theme::texto()))
                .push(text("Su sesión sigue guardada.").size(theme::BODY_SIZE).color(theme::texto_suave()))
                .push(
                    row![
                        boton("Retomar", true, Message::Retomar(p.name.clone(), false)),
                        boton("Elegir sesión…", false, Message::ElegirSesion(Some(p.name.clone()))),
                        boton("Abrir nuevo", false, Message::Retomar(p.name.clone(), true))
                    ]
                    .spacing(8),
                );
        }
    }
    if let Some(lista) = lista_sesiones(app, &p.name) {
        col = col.push(lista);
    }
    container(col).padding([14, 16]).width(Length::Fill).height(Length::Fill).into()
}

fn primera_mayuscula(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Lista de sesiones recientes («Elegir sesión…») del panel, si está abierta.
fn lista_sesiones<'a>(app: &'a App, nombre: &str) -> Option<Element<'a, Message>> {
    let (n, estado) = app.elegir_sesion.as_ref()?;
    if n != nombre {
        return None;
    }
    let mut col = column![].spacing(2);
    match estado {
        None => col = col.push(text("leyendo sesiones…").size(theme::SMALL_SIZE).color(theme::apagado())),
        Some(Err(e)) => col = col.push(text(format!("no se pudieron leer: {e}")).size(theme::SMALL_SIZE).color(theme::fallido())),
        Some(Ok(lista)) if lista.is_empty() => col = col.push(text("no hay sesiones de este agente en esta carpeta").size(theme::SMALL_SIZE).color(theme::apagado())),
        Some(Ok(lista)) => {
            for s in lista {
                let Some(id) = s["id"].as_str() else { continue };
                let titulo = s["titulo"].as_str().filter(|t| !t.is_empty()).unwrap_or("(sin título)");
                let cuando = s["cuando"].as_u64().map(hace).unwrap_or_default();
                let fila = row![
                    text(cuando).size(theme::SMALL_SIZE).color(theme::apagado()).width(Length::Fixed(90.0)),
                    text(titulo.to_string()).size(theme::SMALL_SIZE).color(theme::texto()).wrapping(iced::widget::text::Wrapping::None),
                    Space::with_width(Length::Fill),
                    text(corto(id)).size(theme::SMALL_SIZE).color(theme::apagado()).font(theme::MONO),
                ]
                .spacing(10);
                col = col.push(theme::btn(fila).padding([4, 8]).width(Length::Fill).on_press(Message::RetomarSesion(nombre.to_string(), id.to_string())).style(theme::row(false)));
            }
        }
    }
    let cabecera = row![text("Elegir sesión").size(theme::SMALL_SIZE).color(theme::texto_suave()), Space::with_width(Length::Fill), boton("Cerrar", false, Message::ElegirSesion(None))].align_y(iced::Alignment::Center);
    Some(container(column![cabecera, scrollable(col)].spacing(6)).max_width(720.0).padding([10, 0]).into())
}

fn corto(id: &str) -> String {
    id.chars().take(12).collect()
}

/// «hace 5 min» a partir de segundos Unix.
fn hace(t: u64) -> String {
    let ahora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(t);
    let s = ahora.saturating_sub(t);
    match s {
        0..60 => "ahora".into(),
        60..3600 => format!("hace {} min", s / 60),
        3600..86_400 => format!("hace {} h", s / 3600),
        _ => format!("hace {} d", s / 86_400),
    }
}

/// Texto del aviso tras reiniciar: «Se retomaron 14 de 15 sesiones» (o «Retomando…» mientras sigue).
pub fn titulo_resumen(v: &serde_json::Value) -> String {
    let total = v["total"].as_u64().unwrap_or(0);
    let retomadas = v["retomadas"].as_u64().unwrap_or(0);
    if v["en_curso"].as_bool().unwrap_or(false) {
        format!("Retomando sesiones tras reiniciar… {retomadas} de {total}")
    } else if total == 1 {
        format!("Se retomó {retomadas} de 1 sesión")
    } else {
        format!("Se retomaron {retomadas} de {total} sesiones")
    }
}

/// Aviso tras reiniciar el daemon: «Se retomaron 14 de 15 sesiones» y, con «Detalle», las que no y por qué.
pub fn resumen(app: &App) -> Option<Element<'_, Message>> {
    let v = app.resumen_reanudar.as_ref()?;
    let total = v["total"].as_u64().unwrap_or(0);
    let epoca = v["epoca"].as_u64().unwrap_or(0);
    if total == 0 || epoca == app.resumen_cerrado {
        return None;
    }
    let fallos = v["fallos"].as_array().cloned().unwrap_or_default();
    let en_curso = v["en_curso"].as_bool().unwrap_or(false);
    let color = if fallos.is_empty() { theme::acento() } else { theme::bloqueado() };
    let mut fila = row![text(titulo_resumen(v)).size(theme::SMALL_SIZE).color(color)].spacing(10).align_y(iced::Alignment::Center);
    if !fallos.is_empty() {
        let nombres: Vec<&str> = fallos.iter().filter_map(|f| f["nombre"].as_str()).collect();
        fila = fila.push(text(format!("· sin retomar: {}", nombres.join(", "))).size(theme::SMALL_SIZE).color(theme::texto_suave()).wrapping(iced::widget::text::Wrapping::None));
        fila = fila.push(boton(if app.resumen_detalle { "Ocultar detalle" } else { "Detalle" }, false, Message::DetalleResumen));
    }
    fila = fila.push(Space::with_width(Length::Fill));
    if !en_curso {
        fila = fila.push(boton("×", false, Message::CerrarResumen));
    }
    let mut col = column![fila].spacing(4);
    if app.resumen_detalle {
        for f in &fallos {
            let nombre = f["nombre"].as_str().unwrap_or("?").to_string();
            let motivo = f["motivo"].as_str().unwrap_or("");
            col = col.push(text(format!("{nombre}: {motivo}")).size(theme::SMALL_SIZE).color(theme::texto_suave()));
        }
    }
    Some(container(col).width(Length::Fill).padding([6, 16]).style(theme::surface(theme::superficie())).into())
}

/// Pide retomar (o abrir uno nuevo, o la sesión elegida) en el panel. Un fantasma recibe antes su shell (en su carpeta y
/// su proyecto) y se reintenta hasta que la terminal esté libre. El daemon valida y escribe la orden.
pub fn pedir(app: &App, nombre: String, nueva: bool, sesion: Option<String>) -> Task<Message> {
    let fantasma = app.panes.iter().find(|p| p.name == nombre && p.status == Status::Exited).map(|p| (p.cwd.clone(), p.workspace.clone()));
    let para_mensaje = nombre.clone();
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                if let Some((cwd, ws)) = fantasma {
                    let cwd = cwd.filter(|c| std::path::Path::new(c).is_dir()).or_else(|| std::env::var("HOME").ok()).unwrap_or_else(|| "/".into());
                    let req = launch::shell_request(&nombre, &login_shell(), &cwd, ws, 40, 140);
                    if let Err(e) = request(req) {
                        if !e.contains("ya existe un panel llamado") {
                            return Err(e);
                        }
                    }
                }
                let mut ultimo = Err("la terminal no quedó libre a tiempo".to_string());
                for _ in 0..200 {
                    ultimo = request(Request::Retomar { pane: nombre.clone(), nueva, sesion: sesion.clone() });
                    match &ultimo {
                        Err(e) if e.contains("ocupada") || e.contains("no tiene una terminal viva") => std::thread::sleep(std::time::Duration::from_millis(150)),
                        _ => break,
                    }
                }
                ultimo
            })
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r)
        },
        move |r| Message::Retomado(para_mensaje.clone(), r),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// El aviso tras reiniciar dice cuántas se retomaron; mientras sigue, que está en curso.
    #[test]
    fn el_aviso_dice_cuantas_se_retomaron() {
        let v = serde_json::json!({"epoca": 1, "en_curso": false, "total": 15, "retomadas": 14, "fallos": [{"nombre": "web", "motivo": "sin sesión para retomar: la sesión de OpenCode ya no está"}]});
        assert_eq!(titulo_resumen(&v), "Se retomaron 14 de 15 sesiones");
        assert_eq!(titulo_resumen(&serde_json::json!({"total": 1, "retomadas": 1})), "Se retomó 1 de 1 sesión");
        assert_eq!(titulo_resumen(&serde_json::json!({"total": 3, "retomadas": 1, "en_curso": true})), "Retomando sesiones tras reiniciar… 1 de 3");
        assert_eq!(hace(0).starts_with("hace"), true);
        assert_eq!(primera_mayuscula("la sesión ya no está"), "La sesión ya no está");
    }
}
