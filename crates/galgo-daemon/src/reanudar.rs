//! Reanudación tras reiniciar el daemon: cada panel que tenía un agente con sesión vuelve solo.
//!
//! Tras un reinicio, los paneles llegan como fantasmas (sin proceso) con su sesión guardada. Sin esta reanudación, la
//! persona tenía que pulsar «retomar» en cada uno. Aquí se hace lo mismo que ese botón, sin nadie delante: se abre una
//! shell con el nombre, la carpeta y el proyecto del panel (el `Spawn` absorbe el fantasma y conserva su sesión) y,
//! cuando la terminal está libre, se escribe la orden de retomar. Los paneles sin id de sesión no se tocan: siguen como
//! fantasmas y la persona los retoma a mano (con aviso), porque no hay nada que retomar.

use crate::{Daemon, Request, State};
use std::sync::Arc;
use std::time::Duration;

/// Un panel que se reanuda solo: lo mínimo para volver a abrirlo con el mismo nombre, carpeta y proyecto.
#[derive(Debug, Clone, PartialEq)]
pub struct Pendiente {
    pub nombre: String,
    pub cwd: Option<String>,
    pub workspace: Option<String>,
    /// Nombre (no id) del manager: el `Spawn` los referencia por nombre y así el fantasma entrega su bandeja.
    pub manager: Option<String>,
    /// Id de sesión con el que se retoma (ya validado como de los agentes conocidos).
    pub session_id: String,
}

/// Paneles fantasma que se reanudan solos (los que tienen id de sesión). El resto se devuelve aparte para avisar.
pub fn pendientes(st: &State) -> (Vec<Pendiente>, Vec<String>) {
    let mut listos = Vec::new();
    let mut sin_id = Vec::new();
    let mut fantasmas: Vec<_> = st.panes.values().filter(|p| p.ghost).collect();
    fantasmas.sort_by_key(|p| p.id);
    for p in fantasmas {
        let Some(r) = p.retomable.as_ref() else { continue };
        // Solo lo que seguía en marcha al cerrarse el daemon: un agente que la persona cerró (o que ya era un fantasma
        // sin retomar) no se relanza solo; queda su botón «Retomar».
        if !p.agente_en_marcha {
            continue;
        }
        if r.session_id.is_empty() {
            sin_id.push(p.name.clone());
            continue;
        }
        let manager = p.manager.and_then(|m| st.panes.get(&m)).map(|m| m.name.clone());
        listos.push(Pendiente {
            nombre: p.name.clone(),
            cwd: p.cwd.clone(),
            workspace: p.workspace.clone(),
            manager,
            session_id: r.session_id.clone(),
        });
    }
    (listos, sin_id)
}

/// Intentos de escritura de la orden: la shell tarda un poco en estar lista (≈30 s en total).
const INTENTOS: u32 = 200;
const PAUSA: Duration = Duration::from_millis(150);

/// Reanuda cada panel pendiente, uno tras otro. Cada resultado (o fallo) queda en galgod.log.
pub async fn reanudar_tras_reinicio(d: Arc<Daemon>, lista: Vec<Pendiente>) {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    for p in lista {
        // Carpeta que ya no existe: se abre en el directorio de inicio y se avisa (la sesión se retoma igual).
        let cwd = p.cwd.clone().filter(|c| std::path::Path::new(c).is_dir());
        if p.cwd.is_some() && cwd.is_none() {
            eprintln!("galgod: {}: su carpeta {} ya no existe; se reanuda desde el inicio", p.nombre, p.cwd.clone().unwrap_or_default());
        }
        let spawn = Request::Spawn {
            name: p.nombre.clone(),
            cmd: vec![shell.clone()],
            cwd,
            manager: p.manager.clone(),
            inject: false,
            rows: 24,
            cols: 80,
            workspace: p.workspace.clone(),
            worktree: None,
            orquestador: false,
            propuesta: None,
            claude_argv: None,
            suelto: false,
        };
        match d.dispatch(spawn, None).await {
            // La GUI pudo abrir antes la shell del panel (relanza los de su disposición): se retoma en esa.
            (Err(e), _) if e.to_string().contains("ya existe un panel llamado") => {}
            (Err(e), _) => {
                eprintln!("galgod: no pude reabrir {}: {e:#}", p.nombre);
                continue;
            }
            _ => {}
        }
        let mut resultado = None;
        for _ in 0..INTENTOS {
            tokio::time::sleep(PAUSA).await;
            match d.dispatch(Request::Retomar { pane: p.nombre.clone(), nueva: false }, None).await {
                (Ok(v), _) => {
                    resultado = Some(Ok(v));
                    break;
                }
                // La shell aún no está lista (o algo corre): se vuelve a intentar.
                (Err(e), _) if e.to_string().contains("ocupada") || e.to_string().contains("no tiene una terminal viva") => continue,
                // La persona lo retomó a mano entretanto: nada más que hacer.
                (Err(e), _) if e.to_string().contains("ya se está retomando") => {
                    resultado = Some(Ok(serde_json::json!({})));
                    break;
                }
                (Err(e), _) => {
                    resultado = Some(Err(e));
                    break;
                }
            }
        }
        match resultado {
            Some(Ok(v)) => eprintln!("galgod: {} reanudado tras reiniciar (sesión {})", p.nombre, v.get("sesion").and_then(|s| s.as_str()).unwrap_or("-")),
            Some(Err(e)) => eprintln!("galgod: {}: no se reanudó: {e:#}", p.nombre),
            None => eprintln!("galgod: {}: la terminal no quedó libre a tiempo; retómalo a mano", p.nombre),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Pane, Retomable};

    fn fantasma(id: u32, name: &str, sesion: &str, manager: Option<u32>) -> Pane {
        let mut p = Pane::ghost(id, name.into(), vec!["claude".into()], manager, vec![], Some("/tmp".into()), Some("/tmp".into()));
        p.workspace = Some("proyecto".into());
        p.retomable = Some(Retomable { session_id: sesion.into(), argv: vec!["claude".into()], orquestado: false, agente: "claude".into() });
        p.agente_en_marcha = true;
        p
    }

    /// Solo se reanudan los fantasmas con id de sesión; el manager viaja por nombre; los vivos no cuentan.
    #[test]
    fn solo_se_reanudan_los_fantasmas_con_sesion() {
        let mut st = State::default();
        st.panes.insert(1, Pane::ghost(1, "jefe".into(), vec!["claude".into()], None, vec![], None, None));
        st.panes.insert(2, fantasma(2, "frontend", "0a1b2c3d-0000-4000-8000-000000000001", Some(1)));
        st.panes.insert(3, fantasma(3, "api", "", None));
        let mut vivo = fantasma(4, "vivo", "0a1b2c3d-0000-4000-8000-000000000002", None);
        vivo.ghost = false;
        st.panes.insert(4, vivo);
        let (listos, sin_id) = pendientes(&st);
        assert_eq!(listos.len(), 1, "solo frontend: jefe no tiene sesión y el vivo no es fantasma");
        assert_eq!(listos[0].nombre, "frontend");
        assert_eq!(listos[0].manager.as_deref(), Some("jefe"), "el manager viaja por nombre");
        assert_eq!(listos[0].workspace.as_deref(), Some("proyecto"));
        assert_eq!(sin_id, vec!["api".to_string()], "sin id, no se reanuda: se avisa aparte");
    }

    /// Un agente que la persona cerró (no estaba en marcha al guardar) no se relanza solo tras el reinicio.
    #[test]
    fn un_agente_cerrado_a_proposito_no_vuelve_solo() {
        let mut st = State::default();
        let mut cerrado = fantasma(1, "cerrado", "0a1b2c3d-0000-4000-8000-000000000003", None);
        cerrado.agente_en_marcha = false;
        st.panes.insert(1, cerrado);
        st.panes.insert(2, fantasma(2, "activo", "0a1b2c3d-0000-4000-8000-000000000004", None));
        let (listos, _) = pendientes(&st);
        assert_eq!(listos.iter().map(|p| p.nombre.as_str()).collect::<Vec<_>>(), vec!["activo"]);
    }
}
