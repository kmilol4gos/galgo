//! Propuestas de agentes: un agente de Claude propone crear otros (y, si hace falta, un proyecto). Solo la persona aprueba
//! o rechaza, desde fuera de los paneles. Aquí viven la validación de todo lo que se crearía y el estado de cada
//! propuesta. Nada se guarda en disco: una propuesta no sobrevive un reinicio del daemon.

use super::*;
use galgo_proto::{AgentePropuesto, PropuestaInfo};

/// Tope de agentes por proyecto, contando los que ya existen.
pub const MAX_AGENTES_PROYECTO: usize = 6;
/// Modelos permitidos: lista cerrada.
pub const MODELOS: [&str; 4] = ["opus", "sonnet", "haiku", "fable"];
pub const MAX_PAPEL: usize = 40;
pub const MAX_INSTRUCCIONES: usize = 2000;
pub const MAX_PROYECTO: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Estado {
    Pendiente,
    Aprobada,
    Rechazada,
    Resuelta,
}

/// Una propuesta. `carpeta` es la del proponente: no se elige.
#[derive(Debug, Clone)]
pub struct Propuesta {
    pub id: u64,
    pub from: u32,
    pub from_name: String,
    pub proyecto: String,
    pub carpeta: String,
    pub agentes: Vec<AgentePropuesto>,
    pub estado: Estado,
}

/// Caracteres invisibles o de control de formato (direccionales, de ancho cero, BOM…): no se aceptan en nada que llegue a
/// un prompt, porque ocultan texto a la persona que aprueba.
fn es_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}' | '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}'
    )
}

/// Un texto de una línea: sin saltos ni caracteres de control ni invisibles, con tope de longitud.
pub fn texto_linea(campo: &str, texto: &str, max: usize) -> Result<String> {
    let t = texto.trim();
    if t.is_empty() {
        bail!("{campo} no puede estar vacío");
    }
    if t.chars().count() > max {
        bail!("{campo} es demasiado largo ({} caracteres; el máximo es {max})", t.chars().count());
    }
    if let Some(c) = t.chars().find(|c| c.is_control() || es_invisible(*c)) {
        bail!("{campo} tiene un carácter no permitido (U+{:04X})", c as u32);
    }
    Ok(t.to_string())
}

/// Instrucciones: varias líneas (saltos de línea y tabulador sí), sin otros caracteres de control ni invisibles.
pub fn texto_instrucciones(campo: &str, texto: &str, max: usize) -> Result<String> {
    let t = texto.trim();
    if t.chars().count() > max {
        bail!("{campo} son demasiado largas ({} caracteres; el máximo es {max})", t.chars().count());
    }
    if let Some(c) = t.chars().find(|c| (c.is_control() && !matches!(c, '\n' | '\t')) || es_invisible(*c)) {
        bail!("{campo} tienen un carácter no permitido (U+{:04X})", c as u32);
    }
    Ok(t.to_string())
}

/// Valida todos los agentes de una propuesta. `ya_existen` son los nombres de paneles vivos; `ya_en_proyecto` los agentes
/// que el proyecto ya tiene. Devuelve los agentes ya limpios.
pub fn validar_agentes(agentes: &[AgentePropuesto], ya_existen: &[String], ya_en_proyecto: usize) -> Result<Vec<AgentePropuesto>> {
    if agentes.is_empty() {
        bail!("la propuesta no tiene agentes");
    }
    if ya_en_proyecto + agentes.len() > MAX_AGENTES_PROYECTO {
        bail!(
            "el proyecto ya tiene {ya_en_proyecto} agente(s); con {} más pasaría de {MAX_AGENTES_PROYECTO}",
            agentes.len()
        );
    }
    let mut vistos = std::collections::HashSet::new();
    let mut limpios = Vec::with_capacity(agentes.len());
    for a in agentes {
        if !galgo_proto::orquestacion::nombre_valido(&a.nombre) {
            bail!("nombre no válido: {:?} (letras, cifras, «-» y «_», hasta 32)", a.nombre);
        }
        if !vistos.insert(a.nombre.as_str()) {
            bail!("el nombre {} aparece dos veces en la propuesta", a.nombre);
        }
        if ya_existen.iter().any(|n| n == &a.nombre) {
            bail!("ya hay un panel llamado {}", a.nombre);
        }
        let papel = texto_linea(&format!("el papel de {}", a.nombre), &a.papel, MAX_PAPEL)?;
        let modelo = match a.modelo.as_deref() {
            None => None,
            Some(m) if MODELOS.contains(&m) => Some(m.to_string()),
            Some(m) => bail!("modelo no permitido: {m} (opus, sonnet, haiku o fable)"),
        };
        let instrucciones = match a.instrucciones.as_deref() {
            None => None,
            Some(t) => Some(texto_instrucciones(&format!("las instrucciones de {}", a.nombre), t, MAX_INSTRUCCIONES)?),
        };
        limpios.push(AgentePropuesto { nombre: a.nombre.clone(), papel, instrucciones, modelo });
    }
    Ok(limpios)
}

/// «claude» es el primer componente de la ruta de un argumento (o el propio programa).
fn es_claude_args(args: &str) -> bool {
    args.split_whitespace().any(|t| t.split('/').any(|c| c == "claude"))
}

/// Un proceso claude entre los descendientes de `raiz` (la misma búsqueda que los agentes, pero solo de claude).
pub fn claude_en_salida_ps(salida: &str, raiz: u32) -> bool {
    let mut filas: Vec<(u32, u32, &str)> = Vec::new();
    for linea in salida.lines() {
        let Some((pid, resto)) = linea.trim_start().split_once(char::is_whitespace) else { continue };
        let Some((ppid, args)) = resto.trim_start().split_once(char::is_whitespace) else { continue };
        if let (Ok(p), Ok(pp)) = (pid.parse::<u32>(), ppid.parse::<u32>()) {
            filas.push((p, pp, args.trim()));
        }
    }
    let mut pendientes = vec![raiz];
    let mut vistos = std::collections::HashSet::new();
    while let Some(padre) = pendientes.pop() {
        for (hijo, _, args) in filas.iter().filter(|(_, pp, _)| *pp == padre) {
            if vistos.insert(*hijo) {
                if es_claude_args(args) {
                    return true;
                }
                pendientes.push(*hijo);
            }
        }
    }
    false
}

impl Pane {
    /// Claude corre en el panel: es su programa, o un descendiente suyo (un claude lanzado desde un shell).
    pub fn claude_en_descendencia(&self) -> bool {
        let Some(pid) = self.pid else { return false };
        let salida = Command::new("ps")
            .args(["-A", "-o", "pid=,ppid=,args="])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        claude_en_salida_ps(&salida, pid)
    }

    /// Es un agente de Claude: lo lanzó como tal, o corre claude dentro.
    pub fn es_claude(&self) -> bool {
        let programa = self.cmd.first().and_then(|c| std::path::Path::new(c).file_name()).is_some_and(|n| n == "claude");
        programa || self.claude_en_descendencia()
    }
}

impl State {
    /// Registra una propuesta de `from`. Valida todo lo que se crearía; devuelve su id y un aviso si el proyecto no es el
    /// del proponente (en ese caso no podrá delegarles).
    pub fn proponer(&mut self, from: u32, proyecto: Option<String>, agentes: Vec<AgentePropuesto>) -> Result<(u64, Option<String>)> {
        let Some(p) = self.panes.get(&from) else { bail!("no encuentro tu panel") };
        if p.creado_por_propuesta {
            bail!("un agente creado por una propuesta no puede proponer: solo lo hace un agente que tú creaste");
        }
        if !p.es_claude() {
            bail!("solo Claude puede proponer agentes");
        }
        if self.propuestas.iter().any(|q| q.from == from && q.estado == Estado::Pendiente) {
            bail!("ya tienes una propuesta pendiente de aprobación");
        }
        let carpeta = p.cwd_vivo().or_else(|| p.cwd.clone()).ok_or_else(|| anyhow!("no sé la carpeta de tu panel"))?;
        let proyecto = match proyecto {
            Some(x) => texto_linea("el proyecto", &x, MAX_PROYECTO)?,
            None => p.workspace.clone().ok_or_else(|| anyhow!("no estás en un proyecto: indica el nombre del proyecto"))?,
        };
        let aviso = (p.workspace.as_deref() != Some(proyecto.as_str())).then(|| {
            "el proyecto no es el tuyo: no podrás delegarles tareas, porque la delegación es dentro de tu propio proyecto".to_string()
        });
        let nombre_proponente = p.name.clone();
        let en_proyecto: Vec<u32> = self.panes.values().filter(|q| q.workspace.as_deref() == Some(proyecto.as_str())).map(|q| q.id).collect();
        let ya_en_proyecto = en_proyecto.into_iter().filter(|id| self.es_agente(*id)).count();
        let nombres: Vec<String> = self.panes.values().map(|q| q.name.clone()).collect();
        let agentes = validar_agentes(&agentes, &nombres, ya_en_proyecto)?;
        // El id lleva la época del daemon: tras un reinicio no vuelve a salir uno ya visto (ver `State::epoch`).
        self.next_propuesta += 1;
        let id = (self.epoch << 32) | self.next_propuesta;
        self.propuestas.push(Propuesta { id, from, from_name: nombre_proponente, proyecto, carpeta, agentes, estado: Estado::Pendiente });
        Ok((id, aviso))
    }

    /// Lo que la GUI muestra: las propuestas pendientes.
    pub fn pendientes(&self) -> Vec<PropuestaInfo> {
        self.propuestas.iter().filter(|q| q.estado == Estado::Pendiente).map(info).collect()
    }

    /// La persona decide. Al aprobar, `resumen` tiene que ser la huella de lo que mostró; si no lo es, no se crea nada.
    /// Devuelve lo que hay que crear; al rechazar, avisa al proponente.
    pub fn decidir(&mut self, id: u64, aprobar: bool, resumen: &str) -> Result<Option<PropuestaInfo>> {
        let q = self.propuestas.iter_mut().find(|q| q.id == id && q.estado == Estado::Pendiente).ok_or_else(|| anyhow!("no hay una propuesta pendiente #{id}"))?;
        if aprobar {
            if huella(q) != resumen {
                bail!("la propuesta #{id} cambió desde que la viste: vuelve a abrirla antes de aprobar");
            }
            q.estado = Estado::Aprobada;
            return Ok(Some(info(q)));
        }
        q.estado = Estado::Rechazada;
        let from = q.from;
        self.push(from, from, "failed", format!("propuesta #{id} rechazada por la persona: no se creó nada"));
        Ok(None)
    }

    /// La GUI informa de lo creado y lo que falló. Todo se dice al proponente: nada queda a medias sin aviso.
    pub fn resolver(&mut self, id: u64, creados: Vec<String>, fallidos: Vec<String>) -> Result<()> {
        let q = self.propuestas.iter_mut().find(|q| q.id == id && q.estado == Estado::Aprobada).ok_or_else(|| anyhow!("la propuesta #{id} no está aprobada"))?;
        q.estado = Estado::Resuelta;
        let from = q.from;
        let texto = if fallidos.is_empty() {
            format!("propuesta #{id} aprobada: creados {}", creados.join(", "))
        } else {
            format!(
                "propuesta #{id} aprobada a medias: creados {}; no se crearon: {}",
                if creados.is_empty() { "ninguno".into() } else { creados.join(", ") },
                fallidos.join("; ")
            )
        };
        self.push(from, from, if fallidos.is_empty() { "done" } else { "failed" }, texto);
        Ok(())
    }
}

fn info(q: &Propuesta) -> PropuestaInfo {
    PropuestaInfo { id: q.id, proponente: q.from_name.clone(), proyecto: q.proyecto.clone(), carpeta: q.carpeta.clone(), agentes: q.agentes.clone(), resumen: huella(q) }
}

/// Huella (FNV-1a de 64 bits, estable entre ejecuciones) de todo lo que se crearía: proyecto, carpeta y cada agente con
/// sus campos. Si cambia algo, la huella cambia.
pub fn huella(q: &Propuesta) -> String {
    let mut texto = format!("{}\u{1}{}", q.proyecto, q.carpeta);
    for a in &q.agentes {
        texto.push_str(&format!(
            "\u{1}{}\u{2}{}\u{2}{}\u{2}{}",
            a.nombre,
            a.papel,
            a.modelo.as_deref().unwrap_or(""),
            a.instrucciones.as_deref().unwrap_or("")
        ));
    }
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in texto.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agente(nombre: &str) -> AgentePropuesto {
        AgentePropuesto { nombre: nombre.into(), papel: "revisor".into(), instrucciones: None, modelo: None }
    }

    #[test]
    fn nombres_validos_sin_choques_ni_repetidos() {
        assert!(validar_agentes(&[agente("rev-1")], &[], 0).is_ok());
        assert!(validar_agentes(&[agente("mal nombre")], &[], 0).unwrap_err().to_string().contains("nombre no válido"));
        assert!(validar_agentes(&[agente("a"), agente("a")], &[], 0).unwrap_err().to_string().contains("dos veces"));
        assert!(validar_agentes(&[agente("jefe")], &["jefe".to_string()], 0).unwrap_err().to_string().contains("ya hay un panel"));
    }

    #[test]
    fn modelo_de_lista_cerrada() {
        for ok in ["opus", "sonnet", "haiku", "fable"] {
            let a = AgentePropuesto { modelo: Some(ok.into()), ..agente("x") };
            assert!(validar_agentes(&[a], &[], 0).is_ok(), "{ok}");
        }
        let mal = AgentePropuesto { modelo: Some("gpt-5".into()), ..agente("x") };
        assert!(validar_agentes(&[mal], &[], 0).unwrap_err().to_string().contains("modelo no permitido"));
    }

    #[test]
    fn papel_de_una_linea_y_con_tope() {
        let largo = AgentePropuesto { papel: "x".repeat(MAX_PAPEL + 1), ..agente("x") };
        assert!(validar_agentes(&[largo], &[], 0).unwrap_err().to_string().contains("demasiado largo"));
        let con_salto = AgentePropuesto { papel: "a\nb".into(), ..agente("x") };
        assert!(validar_agentes(&[con_salto], &[], 0).is_err());
    }

    #[test]
    fn instrucciones_con_tope_y_sin_invisibles_ni_control() {
        let ok = AgentePropuesto { instrucciones: Some("## Plan\n- paso uno\n\tdetalle".into()), ..agente("x") };
        assert!(validar_agentes(&[ok], &[], 0).is_ok(), "varias líneas valen");
        let largo = AgentePropuesto { instrucciones: Some("a".repeat(MAX_INSTRUCCIONES + 1)), ..agente("x") };
        assert!(validar_agentes(&[largo], &[], 0).unwrap_err().to_string().contains("demasiado largas"));
        let invisible = AgentePropuesto { instrucciones: Some("haz\u{202E}esto".into()), ..agente("x") };
        assert!(validar_agentes(&[invisible], &[], 0).unwrap_err().to_string().contains("no permitido"));
        let cero = AgentePropuesto { instrucciones: Some("a\u{200B}b".into()), ..agente("x") };
        assert!(validar_agentes(&[cero], &[], 0).is_err(), "ancho cero también");
        let control = AgentePropuesto { instrucciones: Some("a\u{7}b".into()), ..agente("x") };
        assert!(validar_agentes(&[control], &[], 0).is_err());
    }

    #[test]
    fn tope_de_seis_contando_los_existentes() {
        let seis: Vec<AgentePropuesto> = (1..=6).map(|i| agente(&format!("a{i}"))).collect();
        assert!(validar_agentes(&seis, &[], 0).is_ok());
        assert!(validar_agentes(&seis, &[], 1).unwrap_err().to_string().contains("pasaría de 6"));
        assert!(validar_agentes(&[agente("x")], &[], 6).is_err());
        assert!(validar_agentes(&[], &[], 0).is_err(), "una propuesta sin agentes no vale");
    }

    #[test]
    fn claude_se_reconoce_entre_los_descendientes_no_en_la_linea_del_shell() {
        let ps = "  100 1 /bin/zsh -i -c claude --settings x\n  101 100 claude --mcp-config y\n  200 1 /bin/zsh -i\n  201 200 sleep 9\n";
        assert!(claude_en_salida_ps(ps, 100), "claude es hijo del shell");
        assert!(!claude_en_salida_ps(ps, 200), "un shell sin claude no lo es, aunque lo nombre");
    }
}
