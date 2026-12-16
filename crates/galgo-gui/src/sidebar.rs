//! Árbol de la barra lateral: Proyecto > Workspace > paneles, y la lista «Te necesitan». Lógica pura.

use galgo_proto::{PaneInfo, Status};
use std::collections::BTreeMap;

/// Un workspace de la barra: su etiqueta completa ("repo/rama", o `None`) y el nombre que se muestra.
pub struct Workspace<'a> {
    pub label: Option<String>,
    pub name: String,
    pub panes: Vec<&'a PaneInfo>,
}

/// Un proyecto: el repo (lo que va antes de la barra en la etiqueta del workspace).
pub struct Project<'a> {
    pub name: String,
    pub workspaces: Vec<Workspace<'a>>,
}

/// "repo/rama" → ("repo", "rama"). Sin barra, el proyecto es la etiqueta y el workspace también. Sin etiqueta, el
/// proyecto se llama «sin proyecto».
pub fn split_label(label: Option<&str>) -> (String, String) {
    match label {
        None => ("sin proyecto".into(), "sin proyecto".into()),
        Some(l) => match l.split_once('/') {
            Some((repo, branch)) => (repo.to_string(), branch.to_string()),
            None => (l.to_string(), l.to_string()),
        },
    }
}

/// Nombre del espacio de las terminales sueltas: las que no están en un proyecto creado a propósito. No hace falta
/// crearlo; no depende de la carpeta (un `cd` no mueve nada) ni del repo git.
pub const TERMINALES: &str = "Terminales";

/// Proyectos por nombre, y dentro de cada uno sus workspaces por etiqueta. Un panel está en un proyecto solo si su
/// workspace es uno que la persona creó (`es_proyecto`); los demás, con o sin workspace, van juntos al final, en
/// «Terminales» (clave de layout vacía).
pub fn tree<'a>(panes: &'a [PaneInfo], es_proyecto: &dyn Fn(&str) -> bool) -> Vec<Project<'a>> {
    let mut by_project: BTreeMap<(bool, String), BTreeMap<String, Workspace<'a>>> = BTreeMap::new();
    for p in panes {
        let proyecto = p.workspace.as_deref().filter(|w| es_proyecto(w));
        let (project, name) = match proyecto {
            Some(w) => split_label(Some(w)),
            None => (TERMINALES.to_string(), TERMINALES.to_string()),
        };
        let sortable = (proyecto.is_none(), project);
        let key = proyecto.unwrap_or_default().to_string();
        let ws = by_project.entry(sortable).or_default().entry(key).or_insert_with(|| Workspace {
            label: proyecto.map(str::to_string),
            name,
            panes: Vec::new(),
        });
        ws.panes.push(p);
    }
    by_project
        .into_iter()
        .map(|((_, name), workspaces)| Project { name, workspaces: workspaces.into_values().collect() })
        .collect()
}

/// Todos los workspaces en el orden en que aparecen en la barra: el orden de los atajos Cmd+1..9.
pub fn workspaces<'a>(panes: &'a [PaneInfo], es_proyecto: &dyn Fn(&str) -> bool) -> Vec<Workspace<'a>> {
    tree(panes, es_proyecto).into_iter().flat_map(|p| p.workspaces).collect()
}


/// Prioridad de un agente en la lista «agents»: bloqueado primero, luego error, trabajando, terminado, inactivo y cerrado.
pub fn priority(status: Status) -> u8 {
    match status {
        Status::Blocked => 0,
        Status::Failed => 1,
        Status::Working => 2,
        Status::Done => 3,
        Status::Idle => 4,
        // Un panel cerrado no compite con los vivos: va al final, en «Terminados».
        Status::Exited => 5,
    }
}

/// Todos los paneles en el orden de «agents»: por prioridad y, a igual prioridad, por id.
pub fn agents_sorted(panes: &[PaneInfo]) -> Vec<&PaneInfo> {
    let mut v: Vec<&PaneInfo> = panes.iter().collect();
    v.sort_by_key(|p| (priority(p.status), p.id));
    v
}

/// Proveedor del agente: el que midió el uso si lo hay; si no, el nombre del programa que lanza el panel.
pub fn provider(p: &PaneInfo) -> String {
    // Una terminal que abrió un agente se dice así, con su dueño (y «huérfana» si el dueño ya no está).
    if let Some(dueno) = &p.propietario {
        return if p.huerfana { format!("terminal · huérfana de {dueno}") } else { format!("terminal · de {dueno}") };
    }
    if let Some(u) = &p.usage {
        return u.agent.clone();
    }
    // Un shell que corre un agente (`claude` dentro de zsh) se nombra por el agente: nunca «shell» mientras corre.
    if let Some(prog) = p.programa.as_deref() {
        if matches!(prog, "claude" | "codex" | "pi" | "opencode") {
            return prog.to_string();
        }
    }
    let program = p.cmd.first().map(String::as_str).unwrap_or("");
    let base = program.rsplit('/').next().unwrap_or("");
    match base {
        "claude" | "codex" | "pi" | "opencode" => base.to_string(),
        _ => "shell".to_string(),
    }
}

/// Recorta `text` a `max` caracteres con «…» al final (B3): un título largo no empuja el resto de la fila.
pub fn recortar(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Modelo del agente, si se conoce (lo da el uso medido).
pub fn model(p: &PaneInfo) -> Option<String> {
    p.usage.as_ref().and_then(|u| u.model.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use galgo_proto::Status;

    fn pane(id: u32, ws: Option<&str>, status: Status) -> PaneInfo {
        PaneInfo { mcp_sin_sesion: vec![], propietario: None, huerfana: false,
            id,
            name: format!("p{id}"),
            status,
            manager: None,
            cmd: vec![],
            unacked: 0,
            oldest_unacked_secs: None,
            orphan: false,
            waiting_on: None,
            waiting_secs: None,
            workspace: ws.map(str::to_string),
            cwd: None,
            programa: None, titulo_osc: None,
            usage: None,
            title: None,
            agent: false, hooked: false, frenado: false, resultado_pendiente: None,
            estado_desde: None,
            texto: None,
            resuelto_para_agente: false,
            retomable: false, retomar_agente: None, retomar_motivo: None,
        }
    }

    #[test]
    fn repo_y_rama() {
        assert_eq!(split_label(Some("inventia/cotizacion")), ("inventia".into(), "cotizacion".into()));
        assert_eq!(split_label(Some("nexo")), ("nexo".into(), "nexo".into()));
        assert_eq!(split_label(None).0, "sin proyecto");
    }

    /// Un proyecto reúne sus workspaces aunque sus nombres de rama se ordenen de otra forma; Terminales al final.
    #[test]
    fn proyectos_agrupan_sus_workspaces_y_sin_proyecto_va_al_final() {
        let panes = vec![
            pane(1, Some("a/main"), Status::Idle),
            pane(2, None, Status::Idle),
            pane(3, Some("a-b/dev"), Status::Idle),
            pane(4, Some("a/feat"), Status::Working),
        ];
        let todos = |_: &str| true;
        let arbol = tree(&panes, &todos);
        let nombres: Vec<&str> = arbol.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(nombres, vec!["a", "a-b", TERMINALES], "un panel sin proyecto");
        let de_a: Vec<&str> = arbol[0].workspaces.iter().map(|w| w.name.as_str()).collect();
        assert_eq!(de_a, vec!["feat", "main"], "dentro del proyecto, por rama");
        // El orden de los atajos es el de la barra.
        let orden: Vec<u32> = workspaces(&panes, &todos).iter().flat_map(|w| w.panes.iter().map(|p| p.id)).collect();
        assert_eq!(orden, vec![4, 1, 3, 2]);
    }


    #[test]
    fn agentes_por_prioridad() {
        let panes = vec![pane(1, None, Status::Idle), pane(2, None, Status::Working), pane(3, None, Status::Blocked), pane(4, None, Status::Done)];
        let ids: Vec<u32> = agents_sorted(&panes).iter().map(|p| p.id).collect();
        assert_eq!(ids, vec![3, 2, 4, 1], "bloqueado, trabajando, terminado, inactivo");
    }

    /// El panel cerrado va al final, después de los inactivos: nunca empuja a un vivo.
    #[test]
    fn cerrados_van_al_final() {
        let panes = vec![pane(1, None, Status::Exited), pane(2, None, Status::Idle), pane(3, None, Status::Failed), pane(4, None, Status::Working)];
        let ids: Vec<u32> = agents_sorted(&panes).iter().map(|p| p.id).collect();
        assert_eq!(ids, vec![3, 4, 2, 1], "error, trabajando, inactivo, cerrado");
    }

    #[test]
    fn proveedor_desde_el_comando_o_el_uso() {
        let mut p = pane(1, None, Status::Idle);
        p.cmd = vec!["/usr/local/bin/codex".into(), "--x".into()];
        assert_eq!(provider(&p), "codex");
        p.cmd = vec!["/bin/zsh".into()];
        assert_eq!(provider(&p), "shell");
        assert_eq!(model(&p), None);
    }


    /// F2: los agentes van por prioridad («te necesita» > «trabajando» > «libre»), y dentro de cada grupo, en orden
    /// estable (por id). Cruza proyectos: el orden no depende de la rama.
    #[test]
    fn agentes_por_prioridad_y_orden_estable() {
        let mut v = vec![
            pane(1, Some("a/main"), Status::Idle),
            pane(2, Some("b/dev"), Status::Working),
            pane(3, Some("a/main"), Status::Blocked),
            pane(4, Some("b/dev"), Status::Idle),
            pane(5, Some("a/main"), Status::Working),
            pane(6, Some("c/x"), Status::Blocked),
        ];
        for p in v.iter_mut() {
            p.agent = true;
        }
        let orden: Vec<u32> = agents_sorted(&v).into_iter().map(|p| p.id).collect();
        assert_eq!(orden, vec![3, 6, 2, 5, 1, 4], "te necesita, luego trabajando, luego libre; cada grupo por id");
        // Estable: volver a ordenar la misma lista da lo mismo.
        let otra: Vec<u32> = agents_sorted(&v).into_iter().map(|p| p.id).collect();
        assert_eq!(orden, otra);
    }

    /// F2: el programa que se muestra es el que se detectó (el proceso real o su marca), no el comando escrito, y nunca
    /// aparece mezclado («pi · claude») ni repetido.
    #[test]
    fn programa_real_detectado_y_sin_repetir() {
        // Un shell que ejecuta `pi`: el programa detectado es pi, aunque el comando escrito sea el shell.
        let mut p = pane(1, Some("a/main"), Status::Working);
        p.cmd = vec!["/bin/zsh".into()];
        p.programa = Some("pi".into());
        p.agent = true;
        assert_eq!(provider(&p), "pi");
        // Sin programa detectado, el comando dice claude: se muestra claude, una sola vez.
        let mut q = pane(2, Some("a/main"), Status::Idle);
        q.cmd = vec!["/usr/local/bin/claude".into()];
        q.agent = true;
        assert_eq!(provider(&q), "claude");
        assert!(!provider(&q).contains('·') && !provider(&p).contains('·'), "nunca «pi · claude» en el proveedor");
        assert_ne!(provider(&q), q.name, "el proveedor no repite el nombre del agente");
    }
}

#[cfg(test)]
mod carpeta_tests {
    use super::*;

    /// Pestañas: un panel sin proyecto va a «Terminales» esté donde esté (un `cd` no lo mueve), y un workspace que la
    /// persona no creó (el que el daemon deduce de git) tampoco hace proyecto.
    #[test]
    fn sin_proyecto_todo_va_a_terminales_y_un_cd_no_mueve() {
        let mut p = PaneInfo { mcp_sin_sesion: vec![], propietario: None, huerfana: false, id: 1, name: "shell".into(), status: Status::Idle, manager: None, cmd: vec![], unacked: 0, oldest_unacked_secs: None, orphan: false, waiting_on: None, waiting_secs: None, workspace: None, cwd: Some("/Users/x".into()), programa: None, titulo_osc: None, usage: None, title: None, agent: false, hooked: false, frenado: false, resultado_pendiente: None, estado_desde: None, texto: None, resuelto_para_agente: false, retomable: false, retomar_agente: None, retomar_motivo: None };
        let ninguno = |_: &str| false;
        assert_eq!(tree(std::slice::from_ref(&p), &ninguno)[0].name, TERMINALES);
        p.cwd = Some("/Users/x/nexo".into());
        assert_eq!(tree(std::slice::from_ref(&p), &ninguno)[0].name, TERMINALES, "el cd no lo mueve");
        let mut q = p.clone();
        q.id = 2;
        q.workspace = Some("nexo/main".into());
        let dos = [p.clone(), q.clone()];
        let arbol = tree(&dos, &ninguno);
        assert_eq!(arbol.len(), 1, "un workspace deducido de git no es proyecto");
        assert_eq!(arbol[0].workspaces[0].label, None);
        let solo_nexo = |w: &str| w == "nexo/main";
        let arbol = tree(&dos, &solo_nexo);
        assert_eq!(arbol.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["nexo", TERMINALES], "los proyectos primero");
    }
}

#[cfg(test)]
mod recorte_tests {
    use super::*;

    /// B3 (review-14): un título largo se recorta con «…» y no pasa del máximo.
    #[test]
    fn r14_titulo_largo_se_recorta() {
        assert_eq!(recortar("corto", 10), "corto");
        assert_eq!(recortar("abcdefghij", 5), "abcd…");
        assert_eq!(recortar("abcdefghij", 5).chars().count(), 5);
    }
}
