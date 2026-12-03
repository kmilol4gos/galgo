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

/// Proyectos por nombre, y dentro de cada uno sus workspaces por etiqueta. «sin proyecto» va al final.
/// Nombre de un panel sin workspace a partir de su carpeta: el nombre de la carpeta, o `~` en el inicio (punto 5).
pub fn folder_label(cwd: Option<&str>, home: &str) -> String {
    let Some(cwd) = cwd.map(|c| c.trim_end_matches('/')).filter(|c| !c.is_empty()) else {
        return "sin proyecto".into();
    };
    if cwd == home.trim_end_matches('/') {
        return "~".into();
    }
    cwd.rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or("/").to_string()
}

/// Árbol con el inicio del usuario (para mostrar `~`).
pub fn tree(panes: &[PaneInfo]) -> Vec<Project<'_>> {
    let home = std::env::var("HOME").unwrap_or_default();
    tree_with_home(panes, &home)
}

pub fn tree_with_home<'a>(panes: &'a [PaneInfo], home: &str) -> Vec<Project<'a>> {
    let mut by_project: BTreeMap<(bool, String), BTreeMap<String, Workspace<'a>>> = BTreeMap::new();
    for p in panes {
        // Punto 5: un panel sin workspace se nombra por su carpeta, no como «sin proyecto / sin workspace».
        let (project, name) = match p.workspace.as_deref() {
            Some(_) => split_label(p.workspace.as_deref()),
            None => {
                let l = folder_label(p.cwd.as_deref(), home);
                (l.clone(), l)
            }
        };
        let sortable = (p.workspace.is_none(), project);
        let key = p.workspace.clone().unwrap_or_default();
        let ws = by_project.entry(sortable).or_default().entry(key).or_insert_with(|| Workspace {
            label: p.workspace.clone(),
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
pub fn workspaces(panes: &[PaneInfo]) -> Vec<Workspace<'_>> {
    tree(panes).into_iter().flat_map(|p| p.workspaces).collect()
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
            retomable: false,
        }
    }

    #[test]
    fn repo_y_rama() {
        assert_eq!(split_label(Some("inventia/cotizacion")), ("inventia".into(), "cotizacion".into()));
        assert_eq!(split_label(Some("nexo")), ("nexo".into(), "nexo".into()));
        assert_eq!(split_label(None).0, "sin proyecto");
    }

    /// Un proyecto reúne sus workspaces aunque sus nombres de rama se ordenen de otra forma; «sin proyecto» al final.
    #[test]
    fn proyectos_agrupan_sus_workspaces_y_sin_proyecto_va_al_final() {
        let panes = vec![
            pane(1, Some("a/main"), Status::Idle),
            pane(2, None, Status::Idle),
            pane(3, Some("a-b/dev"), Status::Idle),
            pane(4, Some("a/feat"), Status::Working),
        ];
        let arbol = tree(&panes);
        let nombres: Vec<&str> = arbol.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(nombres, vec!["a", "a-b", "sin proyecto"], "un panel sin workspace ni carpeta");
        let de_a: Vec<&str> = arbol[0].workspaces.iter().map(|w| w.name.as_str()).collect();
        assert_eq!(de_a, vec!["feat", "main"], "dentro del proyecto, por rama");
        // El orden de los atajos es el de la barra.
        let orden: Vec<u32> = workspaces(&panes).iter().flat_map(|w| w.panes.iter().map(|p| p.id)).collect();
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

    /// Punto 5 (review-14 del usuario): un panel sin workspace se llama como su carpeta, o `~` en el inicio.
    #[test]
    fn panel_sin_workspace_usa_el_nombre_de_su_carpeta() {
        assert_eq!(folder_label(Some("/Users/x/proyecto"), "/Users/x"), "proyecto");
        assert_eq!(folder_label(Some("/Users/x"), "/Users/x"), "~");
        assert_eq!(folder_label(None, "/Users/x"), "sin proyecto");
        let mut p = PaneInfo { mcp_sin_sesion: vec![], propietario: None, huerfana: false, id: 1, name: "shell".into(), status: Status::Idle, manager: None, cmd: vec![], unacked: 0, oldest_unacked_secs: None, orphan: false, waiting_on: None, waiting_secs: None, workspace: None, cwd: Some("/Users/x".into()), programa: None, titulo_osc: None, usage: None, title: None, agent: false, hooked: false, frenado: false, resultado_pendiente: None, estado_desde: None, texto: None, resuelto_para_agente: false, retomable: false };
        let arbol = tree_with_home(std::slice::from_ref(&p), "/Users/x");
        assert_eq!(arbol[0].name, "~");
        p.cwd = Some("/Users/x/nexo".into());
        let arbol = tree_with_home(std::slice::from_ref(&p), "/Users/x");
        assert_eq!(arbol[0].name, "nexo");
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
