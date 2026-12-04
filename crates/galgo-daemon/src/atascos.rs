//! Atascos: un agente con una tarea en curso que lleva un rato sin avanzar (sin hooks y con la pantalla igual) no se
//! queda en silencio: quien le pidió la tarea recibe «#id agente sin avance hace N min: <última línea visible>», una vez y
//! luego como mucho cada `ATASCO_REPETIR_SECS`. Un agente bloqueado (espera a la persona) no cuenta: ese aviso ya lo da el
//! hook de bloqueo («necesita una decisión»). Se cambian con `GALGO_ATASCO_SECS` y `GALGO_ATASCO_REPETIR_SECS`.
use super::*;
use std::hash::{Hash, Hasher};

/// Sin avance: ni un hook ni un cambio de pantalla en este tiempo.
pub const ATASCO_SECS: u64 = 180;
/// Entre dos avisos de la misma tarea.
pub const ATASCO_REPETIR_SECS: u64 = 300;
/// Largo máximo de la línea visible que va en el aviso.
const MAX_LINEA: usize = 160;

/// Lo último que se vio de la pantalla de un panel: su huella, desde cuándo es esa, y su última línea con texto.
#[derive(Default)]
pub struct Pantalla {
    huella: u64,
    desde: u64,
    pub ultima: String,
}

/// Una palabra que solo mide el paso del tiempo o el gasto: «57s», «2m», «1h», «(3m», «336», «1.2k» delante de
/// «tokens», y la propia «tokens». Claude pone relojes en la línea de la herramienta y en la del spinner.
fn es_reloj(palabra: &str, siguiente: Option<&str>) -> bool {
    let p = palabra.trim_matches(|c: char| !c.is_alphanumeric() && c != '.');
    if p.is_empty() {
        return false;
    }
    if p == "tokens" {
        return true;
    }
    let cifras = p.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let unidad = &p[cifras.len()..];
    let numero = !cifras.is_empty() && cifras.chars().all(|c| c.is_ascii_digit() || c == '.');
    numero && (matches!(unidad, "s" | "m" | "h" | "ms" | "min") || (matches!(unidad, "" | "k") && siguiente.is_some_and(|s| s.starts_with("tokens"))))
}

/// Líneas de la interfaz del agente que no dicen qué hace (barra de estado, atajos, consejos, el spinner).
fn es_interfaz(l: &str) -> bool {
    let t = l.trim();
    ["interrupt", "shift+tab", "for shortcuts", "ctrl+", "Tip:", "tokens)", "/effort"].iter().any(|m| t.contains(m)) || t.starts_with('❯')
}

/// La huella de una pantalla ignora lo que se mueve sin que haya avance: las líneas de la interfaz (la que ofrece
/// interrumpir, el spinner, los consejos que van y vienen), relojes y cuentas de tokens (en cualquier línea) y los
/// símbolos (spinners). Letras y demás cifras cuentan: un test que imprime,
/// o un contador «[12/300]», es avance. Devuelve también la última línea que dice algo (no la barra de estado), sin
/// controles.
pub fn huella_pantalla(contenido: &str) -> (u64, String) {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut ultima = "";
    for l in contenido.lines() {
        if l.chars().filter(|c| c.is_alphanumeric()).count() >= 3 && !es_interfaz(l) {
            ultima = l.trim();
        }
        // La interfaz (barra de estado, atajos, consejos que aparecen y desaparecen, el spinner) no es avance.
        if es_interfaz(l) || l.to_lowercase().contains("interrupt") {
            continue;
        }
        let palabras: Vec<&str> = l.split_whitespace().collect();
        for (i, w) in palabras.iter().enumerate() {
            // Un símbolo suelto (el «⏺» que parpadea, un spinner) no cuenta, ni como separador.
            if es_reloj(w, palabras.get(i + 1).copied()) || !w.chars().any(char::is_alphanumeric) {
                continue;
            }
            for c in w.chars().filter(|c| c.is_alphanumeric()) {
                c.hash(&mut h);
            }
            ' '.hash(&mut h);
        }
        '\n'.hash(&mut h);
    }
    let limpia: String = terminales::texto_sin_controles(ultima).replace(['\n', '\t'], " ").chars().take(MAX_LINEA).collect();
    (h.finish(), limpia)
}

impl State {
    pub fn atasco(&self) -> u64 {
        self.atasco_override.unwrap_or(ATASCO_SECS)
    }

    pub fn atasco_repetir(&self) -> u64 {
        self.atasco_repetir_override.unwrap_or(ATASCO_REPETIR_SECS)
    }

    /// Paneles que trabajan en una tarea entregada: los únicos cuya pantalla se vigila.
    pub fn paneles_vigilados(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self
            .tasks
            .iter()
            .filter(|t| matches!(t.status, TaskStatus::Entregada | TaskStatus::EnCurso))
            .map(|t| t.to)
            .filter(|id| self.panes.get(id).is_some_and(|p| p.status == Status::Working && !p.exited && !p.ghost))
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// Anota lo que se vio de cada pantalla vigilada: si la huella cambió, la pantalla avanzó ahora.
    pub fn anotar_pantallas(&mut self, ahora: u64, vistas: Vec<(u32, u64, String)>) {
        for (id, huella, ultima) in vistas {
            let p = self.pantallas.entry(id).or_default();
            if p.desde == 0 || p.huella != huella {
                p.huella = huella;
                p.desde = ahora;
            }
            p.ultima = ultima;
        }
        let vivos: std::collections::BTreeSet<u32> = self.panes.keys().copied().collect();
        self.pantallas.retain(|id, _| vivos.contains(id));
    }

    /// Avisa a quien pidió cada tarea en curso cuyo agente lleva `atasco()` sin avance (sin hook y sin cambio de pantalla).
    pub fn vigilar_atascos(&mut self, ahora: u64) {
        let (umbral, repetir) = (self.atasco(), self.atasco_repetir());
        let mut avisos: Vec<(u32, u32, u64, String)> = Vec::new(); // (a quién, de quién, tarea, cuerpo)
        for t in self.tasks.iter().filter(|t| matches!(t.status, TaskStatus::Entregada | TaskStatus::EnCurso)) {
            let Some(p) = self.panes.get(&t.to) else { continue };
            // Bloqueado (espera a la persona) no es atasco: ya avisó «necesita una decisión». Libre o terminado, tampoco.
            if p.status != Status::Working || p.exited || p.ghost || !self.panes.contains_key(&t.from) {
                continue;
            }
            let desde = self.entrega_desde.get(&t.id).copied().unwrap_or(ahora);
            let senal = self.senal.get(&t.to).copied().unwrap_or(0);
            let pantalla = self.pantallas.get(&t.to).map(|p| p.desde).unwrap_or(0);
            let quieto = ahora.saturating_sub(desde.max(senal).max(pantalla));
            if quieto < umbral {
                continue;
            }
            if self.atasco_avisado.get(&t.id).is_some_and(|&ultimo| ahora.saturating_sub(ultimo) < repetir) {
                continue;
            }
            let linea = self.pantallas.get(&t.to).map(|p| p.ultima.as_str()).filter(|l| !l.is_empty()).unwrap_or("(pantalla vacía)");
            let minutos = (quieto / 60).max(1);
            avisos.push((t.from, t.to, t.id, format!("sin avance hace {minutos} min: {linea}")));
        }
        let abiertas: std::collections::BTreeSet<u64> = self.tasks.iter().filter(|t| t.status.abierta()).map(|t| t.id).collect();
        self.atasco_avisado.retain(|id, _| abiertas.contains(id));
        for (a, de, tarea, cuerpo) in avisos {
            self.atasco_avisado.insert(tarea, ahora);
            let nombre = self.panes.get(&de).map(|p| p.name.clone()).unwrap_or_default();
            self.push_ajeno(a, de, "atasco", Some(tarea), cuerpo.clone(), format!("#{tarea} {nombre} {cuerpo}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fallos_orquestacion_tests::{rt, vivo};

    /// Jefe (1) y trabajador (2) con la tarea #1 en curso desde t=1000; nada se entrega por terminal en estas pruebas.
    fn equipo(estado_w: Status) -> State {
        let mut st = State { epoch: 3, ..State::default() };
        let _ = vivo(&mut st, 1, "jefe", true, Status::Idle);
        let _ = vivo(&mut st, 2, "w", true, estado_w);
        st.panes.get_mut(&2).unwrap().manager = Some(1);
        st.tasks.push(Task {
            id: 1, from: 1, to: 2, from_name: "jefe".into(), to_name: "w".into(), workspace: None, text: "x".into(),
            context: None, status: TaskStatus::EnCurso, summary: None, files: vec![], depth: 1, created_unix: 1000,
        });
        st.entrega_desde.insert(1, 1000);
        st
    }

    fn avisos(st: &State) -> Vec<String> {
        st.panes[&1].inbox.iter().filter(|m| m.kind == "atasco").map(|m| entrega_de_bandeja(m)).collect()
    }

    /// Tres minutos sin hooks ni pantalla nueva: el jefe recibe «#1 w sin avance hace 3 min: <última línea>», en formato
    /// compacto. No se repite antes de 5 min; a los 5 min, otra vez. Al cerrarse la tarea, nada más.
    #[test]
    fn sin_avance_tres_minutos_avisa_al_jefe_y_repite_cada_cinco() {
        let mut st = equipo(Status::Working);
        let (h, linea) = huella_pantalla("$ cargo test\nesperando la herramienta galgo_magia\n");
        st.anotar_pantallas(1000, vec![(2, h, linea)]);
        st.vigilar_atascos(1000 + ATASCO_SECS - 1);
        assert!(avisos(&st).is_empty(), "antes de 3 min, nada");
        st.vigilar_atascos(1000 + ATASCO_SECS);
        assert_eq!(avisos(&st), vec!["⟦galgo #1 w atasco⟧\n│ sin avance hace 3 min: esperando la herramienta galgo_magia".to_string()]);
        assert!(st.panes[&1].inbox[0].summary.starts_with("#1 w sin avance hace 3 min: esperando"), "el resumen para la GUI y galgo inbox");
        st.vigilar_atascos(1000 + ATASCO_SECS + ATASCO_REPETIR_SECS - 1);
        assert_eq!(avisos(&st).len(), 1, "no antes de 5 min");
        st.vigilar_atascos(1000 + ATASCO_SECS + ATASCO_REPETIR_SECS);
        assert_eq!(avisos(&st).len(), 2, "a los 5 min, otra vez");
        assert!(avisos(&st)[1].contains("sin avance hace 8 min"), "{:?}", avisos(&st));
        st.tasks[0].status = TaskStatus::Lista;
        st.vigilar_atascos(1000 + 3600);
        assert_eq!(avisos(&st).len(), 2, "tarea cerrada: ningún aviso más");
        assert!(st.atasco_avisado.is_empty());
    }

    /// Un test largo que imprime no está atascado: cada pantalla nueva cuenta como avance. Un hook también.
    #[test]
    fn imprimir_o_usar_herramientas_es_avance() {
        let mut st = equipo(Status::Working);
        for (i, t) in (1000..1000 + 600).step_by(30).enumerate() {
            let (h, l) = huella_pantalla(&format!("running tests\ntest modulo_{} ... ok\n", "x".repeat(i % 7 + 1)));
            st.anotar_pantallas(t, vec![(2, h, l)]);
            st.vigilar_atascos(t);
        }
        assert!(avisos(&st).is_empty(), "la salida cambia: no está atascado");
        // Pantalla quieta pero hooks (herramientas) cada minuto: tampoco.
        for t in (1600..2400).step_by(60) {
            st.senal.insert(2, t);
            st.vigilar_atascos(t + 30);
        }
        assert!(avisos(&st).is_empty(), "usa herramientas: no está atascado");
    }

    /// Un agente que espera un permiso (bloqueado) no está atascado: lo suyo es «necesita una decisión», que avisa su hook.
    #[test]
    fn bloqueado_esperando_permiso_no_es_atasco() {
        let mut st = equipo(Status::Blocked);
        st.tasks[0].status = TaskStatus::Bloqueada;
        st.vigilar_atascos(1000 + 3600);
        assert!(avisos(&st).is_empty());
        assert!(st.paneles_vigilados().is_empty(), "ni se mira su pantalla");
    }

    /// El reloj del spinner y los símbolos no son avance; una línea nueva o un contador que sube sí. La última línea
    /// visible va sin controles.
    #[test]
    fn la_huella_ignora_relojes_y_spinners() {
        let a = huella_pantalla("> haz x\n✻ Pensando… (12s · ↓ 300 tokens · esc to interrupt)\n  ⠋ \n");
        let b = huella_pantalla("> haz x\n✶ Cavilando… (3m 4s · ↓ 9.1k tokens · esc to interrupt)\n  ⠙ \n");
        assert_eq!(a.0, b.0, "solo cambian el spinner y su reloj");
        let opencode = (huella_pantalla("⠋ Working  esc interrupt 4s\n"), huella_pantalla("⠙ Working  esc interrupt 9s\n"));
        assert_eq!(opencode.0 .0, opencode.1 .0);
        let c = huella_pantalla("> haz x\n✶ Pensando… (3m 4s · esc to interrupt)\n  compilando galgo\n");
        assert_ne!(a.0, c.0, "texto nuevo es avance");
        assert_ne!(huella_pantalla("[12/300] tests\n").0, huella_pantalla("[13/300] tests\n").0, "un contador que sube es avance");
        // Claude 2.1: el reloj va en la línea de la herramienta y en el spinner, sin «interrupt» (visto en la prueba real).
        let claude = |t: &str, tok: &str| {
            huella_pantalla(&format!(
                "⏺ Lo ejecuto en primer plano.\n  Running medir_lento.py · {t}\n  ⎿  $ python3 medir_lento.py ({t} · 2 lines)\n     (ctrl+b to run in background)\n· Pouncing… ({t} · ↓ {tok} tokens)\n  ⎿  Tip: Send a message mid-task to steer Claude\n❯ \n  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt\n"
            ))
        };
        assert_eq!(claude("2m 57s", "336").0, claude("3m 1s", "1.2k").0, "relojes y tokens no son avance");
        // Igual, pero sin la línea del consejo (que aparece y desaparece) y con otro reloj.
        let sin_consejo = huella_pantalla(
            "⏺ Lo ejecuto en primer plano.\n  Running medir_lento.py · 3m 17s\n  ⎿  $ python3 medir_lento.py (3m 17s · 2 lines)\n     (ctrl+b to run in background)\n✶ Flowing… (3m 20s · ↓ 365 tokens)\n❯ \n  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt\n",
        );
        assert_eq!(claude("2m 57s", "336").0, sin_consejo.0, "un consejo que aparece y desaparece no es avance");
        assert_eq!(
            huella_pantalla("⏺ Running medir_lento.py · 1m 57s\n").0,
            huella_pantalla("  Running medir_lento.py · 2m 17s\n").0,
            "el «⏺» que parpadea no es avance"
        );
        assert_eq!(claude("2m 57s", "336").1, "⎿  $ python3 medir_lento.py (2m 57s · 2 lines)", "la última línea es la de la herramienta, no la barra");
        assert_eq!(huella_pantalla("ok\nfin \u{7}de\u{200b} línea\n\n  ·  \n").1, "fin de línea");
        assert_eq!(huella_pantalla(&"z".repeat(500)).1.chars().count(), MAX_LINEA);
    }

    /// El tick real: la pantalla se lee del panel (sin el estado tomado) y el aviso sale con su última línea.
    #[test]
    fn el_tick_lee_la_pantalla_y_avisa() {
        let mut st = equipo(Status::Working);
        st.atasco_override = Some(0);
        st.panes[&2].screen.lock().unwrap().process(b"intentando galgo_magia otra vez\r\n");
        let d = crate::tests_fantasmas::daemon_con(st);
        let _r = rt();
        d.tick();
        let st = d.state.lock().unwrap();
        assert!(avisos(&st).iter().any(|a| a.contains("intentando galgo_magia otra vez")), "{:?}", avisos(&st));
    }
}
