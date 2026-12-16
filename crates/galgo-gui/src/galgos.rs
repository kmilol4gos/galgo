//! Varias pestañas galgo (docs/pestanas.md): cada una con sus propios workspaces y agentes. La fila de arriba muestra
//! una pastilla ◆ por pestaña galgo, delante de las pestañas aparte. Un workspace vive en una sola pestaña galgo
//! (`App::galgo_de`); uno que aún no tiene (recién creado, o de antes de esta versión) va a la que se está viendo, o a
//! la primera. Así el estado de main (una sola «galgo») pasa entero a la primera pestaña sin perder nada.
//!
//! Lo que se guarda en gui-prefs (`pestanas_galgo`): el orden y el nombre de cada pestaña, qué workspace va en cuál y
//! si la única pestaña vacía se muestra.

use crate::{clave_de, en_aparte_foco, App};
use galgo_proto::{PaneInfo, Status};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Una pestaña galgo: su id (estable, no su posición) y el nombre que se ve en su pastilla.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Galgo {
    pub id: u32,
    pub nombre: String,
}

/// Prefijo de `App::renombrando` cuando lo que se renombra es una pestaña galgo (y no un workspace).
pub const PREFIJO_RENOMBRAR: &str = "\u{1}galgo:";

/// Lo guardado en gui-prefs.
#[derive(Default, Serialize, Deserialize)]
struct Guardado {
    #[serde(default)]
    lista: Vec<Galgo>,
    #[serde(default)]
    de: BTreeMap<String, u32>,
    #[serde(default)]
    unica_visible: bool,
}

/// Nombre de la primera pestaña (la de siempre).
pub const NOMBRE_PRIMERA: &str = "galgo";

/// La lista nunca queda vacía: la primera pestaña («galgo») siempre existe, aunque se oculte.
pub fn asegurar(app: &mut App) {
    if !app.galgos_cargados {
        app.galgos_cargados = true;
        if let Some(v) = app.prefs_path.as_ref().and_then(|p| crate::prefs::get(p, "pestanas_galgo")) {
            if let Ok(g) = serde_json::from_value::<Guardado>(v) {
                app.galgos = g.lista;
                app.galgo_de = g.de;
                app.galgo_unica_visible = g.unica_visible;
            }
        }
    }
    if app.galgos.is_empty() {
        app.galgos.push(Galgo { id: 1, nombre: NOMBRE_PRIMERA.into() });
    }
}

/// Guarda la lista, el reparto de workspaces y la marca de la única vacía.
pub fn guardar(app: &App) {
    let g = Guardado { lista: app.galgos.clone(), de: app.galgo_de.clone(), unica_visible: app.galgo_unica_visible };
    crate::save_pref(app, "pestanas_galgo", serde_json::to_value(&g).unwrap_or_default());
}

/// Primera pestaña galgo (la de siempre).
pub fn primera(app: &App) -> u32 {
    app.galgos.first().map_or(1, |g| g.id)
}

/// Pestaña galgo de un workspace: la asignada, o la primera si no tiene (o si la suya ya no existe).
pub fn de_workspace(app: &App, key: &str) -> u32 {
    app.galgo_de.get(key).copied().filter(|g| app.galgos.iter().any(|x| x.id == *g)).unwrap_or_else(|| primera(app))
}

/// Pestaña galgo de un panel (`None` si es una pestaña aparte).
pub fn de_panel(app: &App, p: &PaneInfo) -> Option<u32> {
    let k = clave_de(app, p);
    (!k.is_empty()).then(|| de_workspace(app, &k))
}

/// La pestaña galgo que se ve (o la que se vería con ⌘1): la elegida sin panel (estado vacío o al arrastrar encima), la
/// del panel enfocado, la del último panel de galgo enfocado o la primera.
pub fn mostrada(app: &App) -> u32 {
    if let Some(g) = app.galgo_vista {
        return g;
    }
    let de = |id: u32| app.panes.iter().find(|p| p.id == id).and_then(|p| de_panel(app, p));
    app.selected.and_then(de).or_else(|| app.foco_galgo.and_then(de)).unwrap_or_else(|| primera(app))
}

/// ¿Se está viendo una pestaña galgo (y no una aparte)? `Some(id)` con la que se ve.
pub fn activa(app: &App) -> Option<u32> {
    if app.galgo_vista.is_some() && !arrastrando(app) {
        return app.galgo_vista;
    }
    (!en_aparte_foco(app)).then(|| mostrada(app)).filter(|_| app.selected.is_some())
}

/// Hay un arrastre en curso (un agente o un workspace): una pestaña galgo elegida al pasar por encima no cambia el
/// área de paneles, solo la barra lateral.
pub fn arrastrando(app: &App) -> bool {
    app.arrastre_agente.as_ref().is_some_and(|a| a.activo)
}

/// ¿Se ve el estado vacío de una pestaña galgo (sin workspaces)? Entonces el teclado no llega a ningún panel.
pub fn vacia_visible(app: &App) -> Option<u32> {
    app.galgo_vista.filter(|_| !arrastrando(app))
}

/// Paneles de los workspaces de una pestaña galgo.
pub fn paneles(app: &App, g: u32) -> Vec<&PaneInfo> {
    app.panes.iter().filter(|p| de_panel(app, p) == Some(g)).collect()
}

/// Workspaces (con nombre) de una pestaña galgo, en el orden de la barra lateral.
pub fn workspaces(app: &App, g: u32) -> Vec<String> {
    app.explicit.keys().filter(|k| de_workspace(app, k) == g).cloned().collect()
}

/// Agentes vivos de una pestaña galgo (los que se perderían al cerrarla).
pub fn vivos(app: &App, g: u32) -> usize {
    paneles(app, g).iter().filter(|p| p.status != Status::Exited).count()
}

/// Pestañas galgo de la fila de arriba, en su orden. Con una sola, solo si tiene algún panel (quien no orquesta ve
/// un terminal como Rex) o si la persona la abrió vacía (⌘⌥T). Con varias, todas.
pub fn visibles(app: &App) -> Vec<u32> {
    if app.galgos.len() > 1 {
        return app.galgos.iter().map(|g| g.id).collect();
    }
    let g = primera(app);
    if app.galgo_unica_visible || app.galgo_vista == Some(g) || !paneles(app, g).is_empty() {
        vec![g]
    } else {
        Vec::new()
    }
}

/// Nombre de una pestaña galgo.
pub fn nombre(app: &App, g: u32) -> String {
    app.galgos.iter().find(|x| x.id == g).map_or_else(|| NOMBRE_PRIMERA.to_string(), |x| x.nombre.clone())
}

/// Agentes de una pestaña galgo que te necesitan (el «! n» de su pastilla).
pub fn necesitan(app: &App, g: u32) -> usize {
    paneles(app, g).iter().filter(|p| p.status == Status::Blocked).count()
}

/// Nombre libre para una pestaña nueva: «galgo 2», «galgo 3»…
pub fn nombre_libre(app: &App) -> String {
    (2..).map(|n| format!("{NOMBRE_PRIMERA} {n}")).find(|n| !app.galgos.iter().any(|g| &g.nombre == n)).unwrap_or_default()
}

/// Crea una pestaña galgo vacía al final de las galgo y la muestra (estado vacío). Con una sola pestaña, oculta y sin
/// workspaces, se muestra esa en vez de crear otra.
pub fn nueva(app: &mut App) -> u32 {
    let unica = primera(app);
    let g = if app.galgos.len() == 1 && visibles(app).is_empty() {
        app.galgo_unica_visible = true;
        unica
    } else {
        let id = app.galgos.iter().map(|g| g.id).max().unwrap_or(0) + 1;
        let nombre = nombre_libre(app);
        app.galgos.push(Galgo { id, nombre });
        id
    };
    app.galgo_vista = Some(g);
    guardar(app);
    g
}

/// Workspaces que aún no tienen pestaña galgo: van a la que se ve (o a la primera). Devuelve si asignó alguno.
pub fn asignar_nuevos(app: &mut App) -> bool {
    asegurar(app);
    let sin: Vec<String> = app.explicit.keys().filter(|k| !app.galgo_de.contains_key(*k)).cloned().collect();
    if sin.is_empty() {
        return false;
    }
    // Al restaurar (primer arranque de esta versión), todo va a la primera: es la migración desde una sola «galgo».
    let destino = if app.ws_restored { mostrada(app) } else { primera(app) };
    for k in sin {
        app.galgo_de.insert(k, destino);
    }
    true
}

/// Mueve un workspace a otra pestaña galgo (sus paneles no se tocan: solo cambia dónde se ven).
pub fn mover_workspace(app: &mut App, key: &str, g: u32) {
    if !app.galgos.iter().any(|x| x.id == g) {
        return;
    }
    app.galgo_de.insert(key.to_string(), g);
    guardar(app);
}

/// Quita una pestaña galgo (ya sin workspaces). La última no se quita: se oculta.
pub fn quitar(app: &mut App, g: u32) {
    if app.galgos.len() <= 1 {
        app.galgo_unica_visible = false;
    } else {
        app.galgos.retain(|x| x.id != g);
        app.galgo_de.retain(|_, v| *v != g);
    }
    if app.galgo_vista == Some(g) {
        app.galgo_vista = None;
    }
    guardar(app);
}

/// Panel al que ir dentro de una pestaña galgo: el último enfocado en ella, si no el primero de su barra lateral.
pub fn panel_de_entrada(app: &App, g: u32) -> Option<u32> {
    let recordado = app.foco_por_galgo.get(&g).copied().filter(|id| app.panes.iter().any(|p| p.id == *id && de_panel(app, p) == Some(g)));
    recordado.or_else(|| {
        crate::arbol_de(app, g).first().and_then(|p| p.workspaces.first()).and_then(|w| w.panes.first()).map(|p| p.id)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(id: u32, ws: Option<&str>) -> PaneInfo {
        PaneInfo { mcp_sin_sesion: vec![], propietario: None, huerfana: false, id, name: format!("p{id}"), status: Status::Idle, manager: None, cmd: vec![], unacked: 0, oldest_unacked_secs: None, orphan: false, waiting_on: None, waiting_secs: None, workspace: ws.map(str::to_string), cwd: None, programa: None, titulo_osc: None, usage: None, title: None, agent: false, hooked: false, frenado: false, resultado_pendiente: None, estado_desde: None, texto: None, resuelto_para_agente: false, retomable: false, retomar_agente: None, retomar_motivo: None }
    }

    fn app_con(paneles: Vec<PaneInfo>, ws: &[&str]) -> App {
        let mut app = App { panes: paneles, ..Default::default() };
        for w in ws {
            app.explicit.insert(w.to_string(), "/tmp".into());
        }
        asegurar(&mut app);
        app
    }

    /// Migración: el estado de main (sin `pestanas_galgo`) queda entero en la primera pestaña, «galgo».
    #[test]
    fn la_migracion_deja_todo_en_la_primera() {
        let mut app = app_con(vec![panel(1, Some("nexo")), panel(2, Some("otro")), panel(3, None)], &["nexo", "otro"]);
        assert!(asignar_nuevos(&mut app));
        assert_eq!(app.galgos, vec![Galgo { id: 1, nombre: "galgo".into() }]);
        assert_eq!(workspaces(&app, 1), vec!["nexo".to_string(), "otro".to_string()]);
        assert_eq!(visibles(&app), vec![1]);
        assert_eq!(paneles(&app, 1).len(), 2, "la pestaña aparte no es de ninguna galgo");
    }

    /// Una sola pestaña sin workspaces no se ve (como hoy); ⌘⌥T la muestra vacía en vez de crear otra.
    #[test]
    fn la_unica_vacia_se_oculta_y_nueva_la_muestra() {
        let mut app = app_con(vec![panel(1, None)], &[]);
        assert!(visibles(&app).is_empty());
        let g = nueva(&mut app);
        assert_eq!(g, 1);
        assert_eq!(visibles(&app), vec![1]);
        assert_eq!(vacia_visible(&app), Some(1));
        // Con workspaces, ⌘⌥T crea otra, con nombre libre.
        app.explicit.insert("nexo".into(), "/tmp".into());
        app.panes.push(panel(2, Some("nexo")));
        app.galgo_vista = None;
        asignar_nuevos(&mut app);
        let g2 = nueva(&mut app);
        assert_eq!(g2, 2);
        assert_eq!(nombre(&app, 2), "galgo 2");
        assert_eq!(visibles(&app), vec![1, 2]);
        // Lo creado mientras se ve la nueva va en ella.
        app.ws_restored = true;
        app.explicit.insert("personal".into(), "/tmp".into());
        asignar_nuevos(&mut app);
        assert_eq!(de_workspace(&app, "personal"), 2);
        assert_eq!(de_workspace(&app, "nexo"), 1);
    }

    #[test]
    fn quitar_la_ultima_la_oculta() {
        let mut app = app_con(vec![], &[]);
        let g = nueva(&mut app);
        quitar(&mut app, g);
        assert_eq!(app.galgos.len(), 1, "la primera nunca se borra");
        assert!(visibles(&app).is_empty());
        let a = nueva(&mut app);
        app.explicit.insert("w".into(), "/tmp".into());
        app.panes.push(panel(5, Some("w")));
        app.galgo_vista = None;
        let b = nueva(&mut app);
        mover_workspace(&mut app, "w", b);
        assert_eq!(vivos(&app, b), 1);
        quitar(&mut app, b);
        assert_eq!(visibles(&app), vec![a]);
        assert_eq!(de_workspace(&app, "w"), a, "sin su pestaña, el workspace vuelve a la primera");
    }
}
