//! Reanudación tras reiniciar el daemon (`galgo stop`, una actualización, una caída o un reinicio del Mac con el
//! servicio de launchd): cada panel que tenía un agente en marcha vuelve solo con **su** sesión.
//!
//! Tras un reinicio, los paneles llegan como fantasmas (sin proceso) con su sesión guardada. Aquí se hace lo mismo que el
//! botón «Retomar», sin nadie delante: se abre una shell con el nombre, la carpeta y el proyecto del panel (el `Spawn`
//! absorbe el fantasma y conserva su sesión) y, cuando la terminal está libre, se escribe la orden de retomar de su agente
//! (`claude --resume`, `codex resume`, `pi --session-id`, `opencode --session`).
//!
//! Un panel sin sesión que retomar (no se supo qué id tenía, o ya no está en disco) **no** se relanza: antes se abría en
//! silencio un agente nuevo y vacío con el mismo nombre y la persona creía haber recuperado su sesión. Queda como
//! fantasma con su motivo, y la GUI ofrece «Abrir nuevo» o «Elegir sesión…». El resultado de todo queda en `Resumen`
//! («Se retomaron 14 de 15 sesiones») y en galgod.log.

use crate::{sesiones, Daemon, Request, State};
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
    pub agente: String,
    /// Id de la sesión que se retoma; vacío si no se supo.
    pub session_id: String,
    /// El id lo fijó galgo al lanzar (ver `Retomable::fijada`).
    pub fijada: bool,
}

/// Cómo fue la reanudación (la muestra la GUI tras reiniciar).
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize)]
pub struct Resumen {
    /// Cuándo empezó (segundos Unix): la GUI muestra cada resumen una vez.
    pub epoca: u64,
    pub en_curso: bool,
    pub total: usize,
    pub retomadas: usize,
    pub fallos: Vec<Fallo>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Fallo {
    pub nombre: String,
    pub motivo: String,
}

/// Paneles fantasma cuyo agente seguía en marcha al cerrarse el daemon (con sesión conocida o no).
pub fn pendientes(st: &State) -> Vec<Pendiente> {
    let mut fantasmas: Vec<_> = st.panes.values().filter(|p| p.ghost).collect();
    fantasmas.sort_by_key(|p| p.id);
    fantasmas
        .into_iter()
        .filter_map(|p| {
            let r = p.retomable.as_ref()?;
            // Solo lo que seguía en marcha: un agente que la persona cerró no se relanza solo; queda su botón «Retomar».
            if !p.agente_en_marcha {
                return None;
            }
            Some(Pendiente {
                nombre: p.name.clone(),
                cwd: p.cwd.clone(),
                workspace: p.workspace.clone(),
                manager: p.manager.and_then(|m| st.panes.get(&m)).map(|m| m.name.clone()),
                agente: r.agente.clone(),
                session_id: r.session_id.clone(),
                fijada: r.fijada,
            })
        })
        .collect()
}

/// Por qué un pendiente no se puede retomar sin abrir nada (o None si se puede). `existe`: su sesión sigue en disco.
pub fn motivo_sin_sesion(p: &Pendiente, existe: bool) -> Option<String> {
    let agente = nombre_agente(&p.agente);
    if p.session_id.is_empty() {
        return Some(format!("sin sesión para retomar: no se supo qué sesión de {agente} tenía"));
    }
    // Fijada por galgo y sin escribir: se abre con el mismo id (Claude y PI), no se pierde nada.
    let fijada_sin_escribir = p.fijada && matches!(p.agente.as_str(), "claude" | "pi");
    if !existe && !fijada_sin_escribir {
        return Some(format!("sin sesión para retomar: la sesión de {agente} ya no está"));
    }
    None
}

fn nombre_agente(a: &str) -> &str {
    match a {
        "claude" => "Claude",
        "codex" => "Codex",
        "pi" => "PI",
        "opencode" => "OpenCode",
        otro => otro,
    }
}

/// Intentos de escritura de la orden: la shell tarda un poco en estar lista (≈30 s en total).
const INTENTOS: u32 = 200;
const PAUSA: Duration = Duration::from_millis(150);

/// Reanuda los pendientes a la vez (cada uno espera a su shell). Cada resultado queda en el resumen y en galgod.log.
pub async fn reanudar_tras_reinicio(d: Arc<Daemon>, lista: Vec<Pendiente>) {
    let epoca = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_secs()).unwrap_or(0);
    d.state.lock().unwrap_or_else(|e| e.into_inner()).resumen_reanudar = Some(Resumen { epoca, en_curso: true, total: lista.len(), ..Resumen::default() });
    d.notify.notify_waiters();
    let tareas: Vec<_> = lista
        .into_iter()
        .map(|p| {
            let d = Arc::clone(&d);
            tokio::spawn(async move {
                let resultado = reanudar_uno(&d, &p).await;
                let mut st = d.state.lock().unwrap_or_else(|e| e.into_inner());
                match &resultado {
                    Ok(sesion) => {
                        eprintln!("galgod: {} reanudado tras reiniciar ({} {sesion})", p.nombre, p.agente);
                        if let Some(r) = st.resumen_reanudar.as_mut() {
                            r.retomadas += 1;
                        }
                    }
                    Err(motivo) => {
                        eprintln!("galgod: {}: no se reanudó: {motivo}", p.nombre);
                        if let Some(pane) = st.panes.values_mut().find(|x| x.name == p.nombre && x.ghost) {
                            pane.motivo_sin_sesion = Some(motivo.clone());
                        }
                        if let Some(r) = st.resumen_reanudar.as_mut() {
                            r.fallos.push(Fallo { nombre: p.nombre.clone(), motivo: motivo.clone() });
                        }
                    }
                }
                drop(st);
                d.notify.notify_waiters();
            })
        })
        .collect();
    for t in tareas {
        let _ = t.await;
    }
    let mut st = d.state.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = st.resumen_reanudar.as_mut() {
        r.en_curso = false;
        r.fallos.sort_by(|a, b| a.nombre.cmp(&b.nombre));
        eprintln!("galgod: se retomaron {} de {} sesiones", r.retomadas, r.total);
    }
    drop(st);
    d.notify.notify_waiters();
}

/// Reanuda un panel: comprueba que hay sesión, abre su shell y escribe la orden. Devuelve el id retomado o el motivo.
async fn reanudar_uno(d: &Arc<Daemon>, p: &Pendiente) -> Result<String, String> {
    // ¿Sigue la sesión? Sin sesión, no se abre nada.
    let existe = match sesiones::Agente::de(&p.agente) {
        Some(a) if !p.session_id.is_empty() => {
            let (id, cwd) = (p.session_id.clone(), p.cwd.clone());
            tokio::task::spawn_blocking(move || sesiones::existe(&sesiones::Raices::del_entorno(), a, &id, cwd.as_deref())).await.unwrap_or(false)
        }
        _ => false,
    };
    if let Some(m) = motivo_sin_sesion(p, existe) {
        return Err(m);
    }
    // Carpeta que ya no existe: se abre en el directorio de inicio y se avisa (la sesión se retoma igual).
    let cwd = p.cwd.clone().filter(|c| std::path::Path::new(c).is_dir());
    if p.cwd.is_some() && cwd.is_none() {
        eprintln!("galgod: {}: su carpeta {} ya no existe; se reanuda desde el inicio", p.nombre, p.cwd.clone().unwrap_or_default());
    }
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let spawn = Request::Spawn {
        name: p.nombre.clone(),
        cmd: vec![shell],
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
        (Err(e), _) => return Err(format!("no pude reabrir su terminal: {e:#}")),
        _ => {}
    }
    let mut ultimo = String::new();
    for _ in 0..INTENTOS {
        tokio::time::sleep(PAUSA).await;
        match d.dispatch(Request::Retomar { pane: p.nombre.clone(), nueva: false, sesion: None }, None).await {
            (Ok(v), _) => return Ok(v.get("sesion").and_then(|s| s.as_str()).unwrap_or("-").to_string()),
            // La shell aún no está lista (o algo corre): se vuelve a intentar.
            (Err(e), _) if e.to_string().contains("ocupada") || e.to_string().contains("no tiene una terminal viva") => {
                ultimo = e.to_string();
                continue;
            }
            // La persona lo retomó a mano entretanto: nada más que hacer.
            (Err(e), _) if e.to_string().contains("ya se está retomando") => return Ok(p.session_id.clone()),
            (Err(e), _) => return Err(format!("{e:#}")),
        }
    }
    Err(format!("la terminal no quedó libre a tiempo ({ultimo}); retómalo a mano"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Pane, Retomable};

    fn fantasma(id: u32, name: &str, agente: &str, sesion: &str, manager: Option<u32>) -> Pane {
        let mut p = Pane::ghost(id, name.into(), vec!["/bin/zsh".into()], manager, vec![], Some("/tmp".into()), Some("/tmp".into()));
        p.workspace = Some("proyecto".into());
        p.retomable = Some(Retomable { session_id: sesion.into(), argv: vec![agente.into()], orquestado: false, agente: agente.into(), fijada: false });
        p.agente_en_marcha = true;
        p
    }

    /// Se reanudan los fantasmas con agente en marcha, con sesión o sin ella (estos, para avisar); el manager viaja por
    /// nombre; los vivos no cuentan.
    #[test]
    fn se_reanudan_los_fantasmas_con_agente_en_marcha() {
        let mut st = State::default();
        st.panes.insert(1, Pane::ghost(1, "jefe".into(), vec!["claude".into()], None, vec![], None, None));
        st.panes.insert(2, fantasma(2, "frontend", "claude", "0a1b2c3d-0000-4000-8000-000000000001", Some(1)));
        st.panes.insert(3, fantasma(3, "api", "opencode", "", None));
        let mut vivo = fantasma(4, "vivo", "codex", "0a1b2c3d-0000-4000-8000-000000000002", None);
        vivo.ghost = false;
        st.panes.insert(4, vivo);
        let lista = pendientes(&st);
        assert_eq!(lista.iter().map(|p| p.nombre.as_str()).collect::<Vec<_>>(), vec!["frontend", "api"]);
        assert_eq!(lista[0].manager.as_deref(), Some("jefe"), "el manager viaja por nombre");
        assert_eq!(lista[0].workspace.as_deref(), Some("proyecto"));
        assert_eq!(lista[1].agente, "opencode");
    }

    /// Un agente que la persona cerró (no estaba en marcha al guardar) no se relanza solo tras el reinicio.
    #[test]
    fn un_agente_cerrado_a_proposito_no_vuelve_solo() {
        let mut st = State::default();
        let mut cerrado = fantasma(1, "cerrado", "claude", "0a1b2c3d-0000-4000-8000-000000000003", None);
        cerrado.agente_en_marcha = false;
        st.panes.insert(1, cerrado);
        st.panes.insert(2, fantasma(2, "activo", "pi", "0a1b2c3d-0000-4000-8000-000000000004", None));
        assert_eq!(pendientes(&st).iter().map(|p| p.nombre.as_str()).collect::<Vec<_>>(), vec!["activo"]);
    }

    /// Sin id, o con una sesión que ya no está, no se abre nada (nunca una sesión vacía con el mismo nombre). Una sesión que
    /// galgo fijó (Claude, PI) y que el agente no llegó a escribir sí: se abre con el mismo id.
    #[test]
    fn sin_sesion_no_se_abre_nada() {
        let p = |agente: &str, id: &str, fijada: bool| Pendiente { nombre: "x".into(), cwd: None, workspace: None, manager: None, agente: agente.into(), session_id: id.into(), fijada };
        assert!(motivo_sin_sesion(&p("opencode", "", false), false).is_some_and(|m| m.contains("no se supo qué sesión de OpenCode")));
        assert!(motivo_sin_sesion(&p("codex", "u", false), false).is_some_and(|m| m.contains("ya no está")));
        assert_eq!(motivo_sin_sesion(&p("codex", "u", false), true), None);
        assert_eq!(motivo_sin_sesion(&p("claude", "u", true), false), None, "fijada por galgo y sin escribir: se abre con el mismo id");
        assert_eq!(motivo_sin_sesion(&p("pi", "u", true), false), None);
        assert!(motivo_sin_sesion(&p("opencode", "u", true), false).is_some(), "OpenCode no acepta un id elegido");
    }
}
