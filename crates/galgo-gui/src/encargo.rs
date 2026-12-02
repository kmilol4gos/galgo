//! El encargo en curso entre agentes: el pie de la vista del proyecto («claude → pi: «…» · pi está en ello»). Sale de las
//! tareas del daemon y se oculta si no hay ninguna abierta entre los agentes del proyecto. Lógica pura, sin GUI.

use galgo_proto::{TaskInfo, TaskStatus};

/// Cuántos caracteres del texto del encargo se muestran; el resto se corta con «…».
const TEXTO_MAX: usize = 60;

/// Las tareas abiertas (sin terminar) en las que participa algún agente del proyecto, en el orden del daemon.
pub fn abiertas<'a>(tareas: &'a [TaskInfo], nombres_del_proyecto: &[String]) -> Vec<&'a TaskInfo> {
    tareas
        .iter()
        .filter(|t| matches!(t.status, TaskStatus::Pendiente | TaskStatus::Entregada | TaskStatus::EnCurso | TaskStatus::Bloqueada))
        .filter(|t| nombres_del_proyecto.iter().any(|n| n == &t.from || n == &t.to))
        .collect()
}

/// Lo que le pasa al encargo, en palabras (sin color): «está en ello», «espera a que quede libre», «espera una decisión».
pub fn estado(t: &TaskInfo) -> String {
    match t.status {
        TaskStatus::Pendiente => format!("{} todavía no está libre", t.to),
        TaskStatus::Entregada | TaskStatus::EnCurso => format!("{} está en ello", t.to),
        TaskStatus::Bloqueada => format!("{} espera una decisión tuya", t.to),
        TaskStatus::Lista | TaskStatus::Fallida => String::new(),
    }
}

/// El texto del encargo, cortado para la línea del pie.
pub fn resumen(texto: &str) -> String {
    let limpio = texto.split_whitespace().collect::<Vec<_>>().join(" ");
    if limpio.chars().count() <= TEXTO_MAX {
        limpio
    } else {
        format!("{}…", limpio.chars().take(TEXTO_MAX).collect::<String>())
    }
}

/// La línea del pie para una tarea: «claude → pi: «…» · pi está en ello».
pub fn linea(t: &TaskInfo) -> String {
    format!("{} → {}: «{}» · {}", t.from, t.to, resumen(&t.text), estado(t))
}

/// La pregunta pendiente del proyecto, si la hay (la primera sin respuesta en que participa un agente del proyecto).
pub fn pregunta_pendiente<'a>(preguntas: &'a [serde_json::Value], nombres_del_proyecto: &[String]) -> Option<&'a serde_json::Value> {
    preguntas.iter().find(|q| {
        !q["respondida"].as_bool().unwrap_or(true)
            && nombres_del_proyecto.iter().any(|n| Some(n.as_str()) == q["de"].as_str() || Some(n.as_str()) == q["a"].as_str())
    })
}

/// La línea del pie para una pregunta: «claude → pi: «…» · pendiente de respuesta».
pub fn linea_pregunta(q: &serde_json::Value) -> String {
    format!("{} → {}: «{}» · pendiente de respuesta", q["de"].as_str().unwrap_or("?"), q["a"].as_str().unwrap_or("?"), resumen(q["texto"].as_str().unwrap_or("")))
}

/// Lo que se dice a la derecha: cuando termine, quién recibe la respuesta sola.
pub fn cierre(t: &TaskInfo) -> String {
    format!("Cuando termine, {} recibe la respuesta solo", t.from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tarea(status: TaskStatus, from: &str, to: &str, texto: &str) -> TaskInfo {
        TaskInfo {
            iniciando: false,
            id: 1,
            from: from.into(),
            to: to.into(),
            text: texto.into(),
            context: None,
            status,
            summary: None,
            files: vec![],
            depth: 0,
            created_unix: 0,
            aviso: None,
        }
    }

    #[test]
    fn solo_cuentan_las_abiertas_de_los_agentes_del_proyecto() {
        let nombres = vec!["claude".to_string(), "pi".to_string()];
        let tareas = vec![
            tarea(TaskStatus::Entregada, "claude", "pi", "revisa suma.py"),
            tarea(TaskStatus::Lista, "claude", "pi", "ya terminada"),
            tarea(TaskStatus::EnCurso, "otro", "ajeno", "de otro proyecto"),
        ];
        let v = abiertas(&tareas, &nombres);
        assert_eq!(v.len(), 1, "solo la abierta de este proyecto");
        assert_eq!(linea(v[0]), "claude → pi: «revisa suma.py» · pi está en ello");
        assert_eq!(cierre(v[0]), "Cuando termine, claude recibe la respuesta solo");
    }

    #[test]
    fn el_estado_y_el_texto_se_dicen_en_palabras_y_se_cortan() {
        assert_eq!(estado(&tarea(TaskStatus::Pendiente, "a", "b", "x")), "b todavía no está libre");
        assert_eq!(estado(&tarea(TaskStatus::Bloqueada, "a", "b", "x")), "b espera una decisión tuya");
        let largo = "x".repeat(200);
        assert!(resumen(&largo).ends_with('…') && resumen(&largo).chars().count() == TEXTO_MAX + 1);
        assert_eq!(resumen("  varias   palabras\n"), "varias palabras");
    }

    #[test]
    fn sin_tareas_abiertas_no_hay_pie() {
        assert!(abiertas(&[], &["claude".to_string()]).is_empty());
    }
}
