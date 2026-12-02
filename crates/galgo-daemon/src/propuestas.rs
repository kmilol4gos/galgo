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
/// Tipo del mensaje que recibe el proponente cuando la persona decide: no es un resultado ni un fallo.
pub const MENSAJE_PROPUESTA: &str = "propuesta";
/// Espera de un agente tras un rechazo antes de volver a proponer.
pub const ENFRIAMIENTO_RECHAZO: std::time::Duration = std::time::Duration::from_secs(5 * 60);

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

/// Caracteres que la persona no ve pero el modelo sí lee, o que cortan o desordenan lo que se muestra: formato (Cf),
/// los «ignorables por defecto» de Unicode (selectores de variación, rellenos, etiquetas), separadores de línea y de
/// párrafo, y los rellenos de ancho cero y braille. Ninguno llega a un prompt.
pub fn es_invisible(c: char) -> bool {
    matches!(
        c,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{0600}'..='\u{0605}'
            | '\u{06DD}'
            | '\u{070F}'
            | '\u{0890}'..='\u{0891}'
            | '\u{08E2}'
            | '\u{115F}'..='\u{1160}'
            | '\u{17B4}'..='\u{17B5}'
            | '\u{180B}'..='\u{180F}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FEFF}'
            | '\u{FFA0}'
            | '\u{FFF9}'..='\u{FFFB}'
            | '\u{110BD}'
            | '\u{110CD}'
            | '\u{1BCA0}'..='\u{1BCA3}'
            | '\u{1D173}'..='\u{1D17A}'
            | '\u{E0000}'..='\u{E007F}'
            | '\u{E0100}'..='\u{E01EF}'
    )
}

/// Un nombre de proyecto no puede mezclar alfabetos (latino con cirílico o griego): es el truco de «plataformа».
pub fn escritura_mezclada(texto: &str) -> bool {
    let latina = texto.chars().any(|c| c.is_ascii_alphabetic());
    let otra = texto.chars().any(|c| matches!(c, '\u{0370}'..='\u{03FF}' | '\u{0400}'..='\u{04FF}'));
    latina && otra
}

/// Letras que se parecen a una latina (cirílicas y griegas): para comparar nombres como lo ve una persona.
fn parecido_latino(c: char) -> char {
    match c {
        'а' => 'a', 'е' => 'e', 'о' => 'o', 'р' => 'p', 'с' => 'c', 'у' => 'y', 'х' => 'x', 'і' => 'i', 'ј' => 'j', 'ѕ' => 's',
        'һ' => 'h', 'ԁ' => 'd', 'ԛ' => 'q', 'ԝ' => 'w', 'ӏ' => 'l', 'ѵ' => 'v', 'А' => 'a', 'Е' => 'e', 'О' => 'o', 'Р' => 'p',
        'С' => 'c', 'Х' => 'x', 'І' => 'i', 'Ј' => 'j', 'Ѕ' => 's', 'Т' => 't', 'М' => 'm', 'Н' => 'h', 'В' => 'b', 'К' => 'k',
        'α' => 'a', 'ο' => 'o', 'ρ' => 'p', 'ν' => 'v', 'ι' => 'i', 'κ' => 'k', 'υ' => 'u', 'χ' => 'x', 'τ' => 't', 'ε' => 'e',
        'Α' => 'a', 'Ο' => 'o', 'Ρ' => 'p', 'Ε' => 'e', 'Τ' => 't', 'Ι' => 'i',
        otro => otro,
    }
}

/// Lo que una persona ve de un nombre: minúsculas y letras parecidas unificadas a latinas.
pub fn esqueleto(texto: &str) -> String {
    texto.chars().map(parecido_latino).collect::<String>().to_lowercase()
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
    // Ningún campo de una línea puede ocultar otro texto a la persona: se mira igual que los demás.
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
        let programa = match a.programa.as_deref().unwrap_or("claude") {
            p @ ("claude" | "pi" | "opencode") => p.to_string(),
            otro => bail!("programa no permitido: {otro} (claude, pi u opencode)"),
        };
        let modelo = match (programa.as_str(), a.modelo.as_deref()) {
            (_, None) => None,
            ("claude", Some(m)) if MODELOS.contains(&m) => Some(m.to_string()),
            ("claude", Some(m)) => bail!("modelo no permitido para claude: {m} (opus, sonnet, haiku o fable)"),
            // PI acepta el nombre de su modelo (p. ej. `openai/gpt-…`): solo un conjunto seguro de caracteres, sin ser un flag.
            ("pi", Some(m)) if modelo_pi_valido(m) => Some(m.to_string()),
            ("pi", Some(m)) => bail!("modelo no válido para pi: {m:?} (letras, cifras y . _ : / -, sin empezar por -)"),
            // OpenCode no tiene flag de modelo en su comando: el modelo se elige en su propia configuración.
            ("opencode", Some(_)) => bail!("opencode no admite modelo en su comando: se elige en su configuración (quita modelo)"),
            _ => bail!("modelo no permitido"),
        };
        let instrucciones = match a.instrucciones.as_deref() {
            None => None,
            Some(t) => Some(texto_instrucciones(&format!("las instrucciones de {}", a.nombre), t, MAX_INSTRUCCIONES)?),
        };
        limpios.push(AgentePropuesto { nombre: a.nombre.clone(), papel, instrucciones, modelo, programa: Some(programa) });
    }
    Ok(limpios)
}

/// Un modelo de PI: caracteres seguros, sin espacios y sin empezar por `-` (que sería un flag).
pub fn modelo_pi_valido(m: &str) -> bool {
    (1..=64).contains(&m.chars().count())
        && !m.starts_with('-')
        && m.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '/' | '-'))
}

/// Es claude el programa que corre: el primer argumento de la línea de órdenes (no un argumento que se llame «claude»).
fn es_claude_args(args: &str) -> bool {
    args.split_whitespace().next().is_some_and(|t| t.rsplit('/').next() == Some("claude"))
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
        // Tras un rechazo, el mismo agente espera unos minutos antes de volver a proponer: no se empuja por insistencia.
        if let Some(hasta) = self.enfriamiento.get(&from).filter(|h| std::time::Instant::now() < **h) {
            let falta = hasta.duration_since(std::time::Instant::now()).as_secs() / 60 + 1;
            bail!("tu última propuesta fue rechazada: espera {falta} min antes de proponer otra");
        }
        let carpeta = p.cwd_vivo().or_else(|| p.cwd.clone()).ok_or_else(|| anyhow!("no sé la carpeta de tu panel"))?;
        let proyecto = match proyecto {
            Some(x) => {
                let nombre = texto_linea("el proyecto", &x, MAX_PROYECTO)?;
                if escritura_mezclada(&nombre) {
                    bail!("el nombre del proyecto mezcla alfabetos (latino con cirílico o griego): escríbelo con un solo alfabeto");
                }
                // Un nombre que se lee igual que un proyecto existente (letras parecidas) se rechaza: no se puede confundir.
                let existentes: Vec<String> = self.panes.values().filter_map(|q| q.workspace.clone()).collect();
                if let Some(parecido) = existentes.iter().find(|e| *e != &nombre && esqueleto(e) == esqueleto(&nombre)) {
                    bail!("el proyecto «{nombre}» se parece demasiado a «{parecido}» (letras parecidas): usa otro nombre");
                }
                nombre
            }
            None => p.workspace.clone().ok_or_else(|| anyhow!("no estás en un proyecto: indica el nombre del proyecto"))?,
        };
        let aviso = (p.workspace.as_deref() != Some(proyecto.as_str())).then(|| {
            "el proyecto no es el tuyo: no podrás delegarles tareas, porque la delegación es dentro de tu propio proyecto".to_string()
        });
        let nombre_proponente = p.name.clone();
        let ya_en_proyecto = self.agentes_del_proyecto(&proyecto);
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

    /// Agentes que cuenta el tope de un proyecto: los vivos (los que ya son agentes, aunque aún no hayan mandado su hook) y
    /// los reservados por propuestas pendientes o aprobadas sin resolver.
    pub fn agentes_del_proyecto(&self, proyecto: &str) -> usize {
        let vivos = self.panes.values().filter(|q| q.workspace.as_deref() == Some(proyecto) && (self.es_agente(q.id) || q.es_claude())).count();
        let reservados: usize = self
            .propuestas
            .iter()
            .filter(|q| q.proyecto == proyecto && matches!(q.estado, Estado::Pendiente | Estado::Aprobada))
            .map(|q| q.agentes.len())
            .sum();
        vivos + reservados
    }

    /// La persona decide. Al aprobar, `resumen` tiene que ser la huella de lo que mostró, y el tope se vuelve a
    /// comprobar (pudo cambiar desde la propuesta). Si algo no cuadra, no se crea nada. Al rechazar, avisa al proponente.
    pub fn decidir(&mut self, id: u64, aprobar: bool, resumen: &str) -> Result<Option<PropuestaInfo>> {
        let idx = self.propuestas.iter().position(|q| q.id == id && q.estado == Estado::Pendiente).ok_or_else(|| anyhow!("no hay una propuesta pendiente #{id}"))?;
        if aprobar {
            if huella(&self.propuestas[idx]) != resumen {
                bail!("la propuesta #{id} cambió desde que la viste: vuelve a abrirla antes de aprobar");
            }
            let proyecto = self.propuestas[idx].proyecto.clone();
            // Lo suyo ya está contado como pendiente: todo (vivos y reservas) no puede pasar de 6.
            let total = self.agentes_del_proyecto(&proyecto);
            if total > MAX_AGENTES_PROYECTO {
                bail!("el proyecto «{proyecto}» tendría {total} agentes (máximo {MAX_AGENTES_PROYECTO}): no se aprueba");
            }
            let q = &mut self.propuestas[idx];
            q.estado = Estado::Aprobada;
            return Ok(Some(info(q)));
        }
        let q = &mut self.propuestas[idx];
        q.estado = Estado::Rechazada;
        let from = q.from;
        let nombres: Vec<&str> = q.agentes.iter().map(|a| a.nombre.as_str()).collect();
        let texto = format!("la persona rechazó tu propuesta de {}: no se creó nada", nombres.join(", "));
        self.enfriamiento.insert(from, std::time::Instant::now() + ENFRIAMIENTO_RECHAZO);
        self.push(from, from, MENSAJE_PROPUESTA, texto);
        Ok(None)
    }

    /// La GUI informa de lo creado y lo que falló. Todo se dice al proponente: nada queda a medias sin aviso.
    pub fn resolver(&mut self, id: u64, creados: Vec<String>, fallidos: Vec<String>) -> Result<()> {
        let q = self.propuestas.iter_mut().find(|q| q.id == id && q.estado == Estado::Aprobada).ok_or_else(|| anyhow!("la propuesta #{id} no está aprobada"))?;
        q.estado = Estado::Resuelta;
        let from = q.from;
        // Es una decisión de la persona, no un resultado de tarea: sin verbo de fallo ni sufijo de agente.
        let texto = if fallidos.is_empty() {
            format!("la persona aprobó tu propuesta: se crearon {}", creados.join(", "))
        } else {
            format!(
                "la persona aprobó tu propuesta a medias: se crearon {}; no se crearon: {}",
                if creados.is_empty() { "ninguno".into() } else { creados.join(", ") },
                fallidos.join("; ")
            )
        };
        self.push(from, from, MENSAJE_PROPUESTA, texto);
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
        AgentePropuesto { nombre: nombre.into(), papel: "revisor".into(), instrucciones: None, modelo: None, programa: None }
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

    #[test]
    fn caracteres_de_formato_y_etiquetas_no_pasan_ni_en_instrucciones_ni_en_papel() {
        // Etiquetas (U+E0041 es una «A» oculta), direccionales, ancho cero, separadores de línea y braille.
        for raro in ["revisa\u{E0041}", "haz\u{202E}esto", "a\u{200B}b", "a\u{2028}b", "a\u{2029}b", "a\u{2800}b", "a\u{FE0F}b", "a\u{3164}b"] {
            let a = AgentePropuesto { instrucciones: Some(raro.into()), ..agente("x") };
            assert!(validar_agentes(&[a], &[], 0).is_err(), "instrucciones con {raro:?}");
            let p = AgentePropuesto { papel: raro.into(), ..agente("x") };
            assert!(validar_agentes(&[p], &[], 0).is_err(), "papel con {raro:?}");
        }
    }

    #[test]
    fn un_nombre_de_proyecto_que_mezcla_alfabetos_o_se_parece_a_otro_se_rechaza() {
        assert!(escritura_mezclada("plataformа"), "la última letra es cirílica");
        assert!(!escritura_mezclada("plataforma"));
        assert!(!escritura_mezclada("проект"), "solo cirílico: no mezcla");
        assert_eq!(esqueleto("сос"), esqueleto("coc"), "сос (cirílico) se lee como coc");
        assert_ne!(esqueleto("optica"), esqueleto("optika"));
    }

    #[test]
    fn solo_cuenta_claude_como_programa_no_como_argumento() {
        assert!(es_claude_args("/usr/local/bin/claude --settings x"));
        assert!(es_claude_args("claude"));
        assert!(!es_claude_args("sh -c sleep 60 claude"), "un argumento que se llama claude no cuenta");
        assert!(!es_claude_args("less claude/notas.md"));
    }

    #[test]
    fn tras_un_rechazo_el_agente_espera_antes_de_volver_a_proponer() {
        use galgo_proto::AgentePropuesto;
        let mut st = State { epoch: 0, ..State::default() };
        let mut p = Pane::ghost(1, "jefe".into(), vec!["claude".into()], None, vec![], None, None);
        p.ghost = false;
        p.cwd = Some("/proyecto".into());
        p.workspace = Some("p".into());
        st.panes.insert(1, p);
        // Un agente claude: el primer argumento de su línea de órdenes es claude.
        st.panes.get_mut(&1).unwrap().cmd = vec!["/bin/claude".into()];
        let a = || vec![AgentePropuesto { nombre: "r".into(), papel: "x".into(), instrucciones: None, modelo: None, programa: None }];
        st.proponer(1, None, a()).unwrap();
        st.decidir(1, false, "").unwrap();
        let err = st.proponer(1, None, a()).unwrap_err().to_string();
        assert!(err.contains("espera") && err.contains("min"), "{err}");
        st.enfriamiento.insert(1, std::time::Instant::now() - std::time::Duration::from_secs(1));
        assert!(st.proponer(1, None, a()).is_ok(), "pasada la espera, sí");
    }
}

#[cfg(test)]
mod programa_tests {
    use super::*;

    fn ag(nombre: &str, programa: Option<&str>, modelo: Option<&str>) -> AgentePropuesto {
        AgentePropuesto { nombre: nombre.into(), papel: "revisa".into(), instrucciones: None, modelo: modelo.map(String::from), programa: programa.map(String::from) }
    }

    /// Claude por defecto; PI con su modelo (sin flags); OpenCode sin modelo; otros programas fuera.
    #[test]
    fn el_programa_decide_que_modelo_vale() {
        let ok = validar_agentes(&[ag("a", None, Some("opus")), ag("b", Some("pi"), Some("openai/gpt-5")), ag("c", Some("opencode"), None)], &[], 0).unwrap();
        assert_eq!(ok[0].programa.as_deref(), Some("claude"));
        assert_eq!(ok[1].programa.as_deref(), Some("pi"));
        assert!(validar_agentes(&[ag("a", Some("claude"), Some("gpt-5"))], &[], 0).is_err(), "claude solo con sus modelos");
        assert!(validar_agentes(&[ag("a", Some("pi"), Some("--yolo"))], &[], 0).is_err(), "un modelo de PI no puede ser un flag");
        assert!(validar_agentes(&[ag("a", Some("pi"), Some("a b"))], &[], 0).is_err(), "sin espacios");
        assert!(validar_agentes(&[ag("a", Some("opencode"), Some("deepseek"))], &[], 0).is_err(), "OpenCode no admite modelo aquí");
        assert!(validar_agentes(&[ag("a", Some("bash"), None)], &[], 0).is_err(), "solo claude, pi y opencode");
    }

    /// El tope de seis agentes por proyecto vale también con agentes de otros programas.
    #[test]
    fn el_tope_de_seis_vale_para_todos_los_programas() {
        let siete: Vec<AgentePropuesto> = (0..7).map(|i| ag(&format!("x{i}"), Some(if i % 2 == 0 { "pi" } else { "opencode" }), None)).collect();
        assert!(validar_agentes(&siete, &[], 0).is_err());
    }
}
