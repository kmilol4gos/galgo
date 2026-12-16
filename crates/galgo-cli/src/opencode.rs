//! Eventos del plugin de TUI de OpenCode (`galgo-proto/src/opencode-tui.js`) traducidos a estados de galgo. Igual que PI:
//! el plugin informa, y galgo decide. El daemon nunca escribe en la terminal de OpenCode.
use galgo_proto::HookEvent;
use serde_json::Value;

fn texto(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(|s| {
        if s.chars().count() > 600 { format!("{}…", s.chars().take(600).collect::<String>()) } else { s.to_owned() }
    })
}

/// Estado que informa el plugin (`{"type":"estado","mcpSinSesion":[…],"vistaOcupada":bool}`): se guarda en el daemon para
/// avisar a quien delega y para `galgo_equipo`. Siempre sale con 0.
pub fn enviar_estado(value: &Value) -> i32 {
    let mcp: Vec<String> = value.get("mcpSinSesion").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()).unwrap_or_default();
    let vista_ocupada = value.get("vistaOcupada").and_then(Value::as_bool).unwrap_or(false);
    let _ = galgo_proto::client::request(&galgo_proto::Request::EstadoOpenCode { mcp_sin_sesion: mcp, vista_ocupada });
    0
}

/// La sesión que la TUI tiene en uso (la que se retoma tras reiniciar): la avisa el plugin al cambiar de sesión.
pub fn enviar_sesion(value: &Value) -> i32 {
    if let Some(id) = texto(value, "sessionID") {
        let _ = galgo_proto::client::request(&galgo_proto::Request::SesionAgente { agente: "opencode".into(), sesion: id });
    }
    0
}

/// Encargos cancelados que el plugin debe retirar de su cola, por stdout como JSON (`[1,2]`). Cada uno sale una vez.
pub fn retirar() -> i32 {
    let Ok(resp) = galgo_proto::client::request(&galgo_proto::Request::Retirar) else { return 0 };
    if let Some(ids) = resp.data.get("ids") {
        print!("{ids}");
    }
    0
}

pub fn map_event(value: &Value) -> Option<(HookEvent, Option<String>)> {
    match value.get("type")?.as_str()? {
        // La TUI acaba de arrancar: no hay ejecución, así que el panel está libre.
        "ready" => Some((HookEvent::Idle, None)),
        "execution_started" => Some((HookEvent::Working, None)),
        // Fin de la ejecución de la sesión: cierra la tarea que recibió en este turno, como PI.
        // Con el último texto del agente (su resultado), si el plugin lo tiene.
        "execution_succeeded" => Some((HookEvent::TurnEnded, texto(value, "summary"))),
        "execution_failed" => Some((HookEvent::Failed, Some(texto(value, "error").unwrap_or_else(|| "se detuvo con un error".into())))),
        "execution_interrupted" => Some((HookEvent::Failed, Some("se interrumpió".into()))),
        "permission_asked" => Some((HookEvent::Blocked, Some("necesita tu permiso".into()))),
        "permission_replied" => Some((HookEvent::Working, None)),
        // galgo dio la tarea por entregada y la TUI no pudo enviarla: se informa como fallo, no se pierde en silencio.
        "delivery_failed" => Some((HookEvent::Failed, Some(format!("no se pudo entregar la tarea: {}", texto(value, "error").unwrap_or_default())))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn eventos_de_opencode() {
        assert_eq!(map_event(&json!({"type":"ready"})), Some((HookEvent::Idle, None)));
        assert_eq!(map_event(&json!({"type":"execution_started"})), Some((HookEvent::Working, None)));
        assert_eq!(map_event(&json!({"type":"execution_succeeded"})), Some((HookEvent::TurnEnded, None)));
        assert_eq!(map_event(&json!({"type":"execution_failed","error":"cuota agotada"})), Some((HookEvent::Failed, Some("cuota agotada".into()))));
        assert_eq!(map_event(&json!({"type":"execution_failed"})), Some((HookEvent::Failed, Some("se detuvo con un error".into()))));
        assert_eq!(map_event(&json!({"type":"execution_interrupted"})), Some((HookEvent::Failed, Some("se interrumpió".into()))));
        assert_eq!(map_event(&json!({"type":"permission_asked"})), Some((HookEvent::Blocked, Some("necesita tu permiso".into()))));
        assert_eq!(map_event(&json!({"type":"permission_replied"})), Some((HookEvent::Working, None)));
        assert_eq!(map_event(&json!({"type":"delivery_failed","error":"sin sesión"})), Some((HookEvent::Failed, Some("no se pudo entregar la tarea: sin sesión".into()))));
        assert_eq!(map_event(&json!({"type":"desconocido"})), None, "un evento que no conocemos no cambia el estado");
        assert_eq!(map_event(&json!({})), None);
    }
}
