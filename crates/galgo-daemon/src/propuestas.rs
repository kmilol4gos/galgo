//! Propuestas de agentes: un agente de Claude propone crear otros (y, si hace falta, un proyecto). Solo la persona aprueba
//! o rechaza, desde fuera de los paneles. Aquí viven la validación de todo lo que se crearía y el estado de cada
//! propuesta. Nada se guarda en disco: una propuesta no sobrevive un reinicio del daemon.

use super::*;
use galgo_proto::{AgentePropuesto, PropuestaInfo};

/// Tope de agentes por proyecto, contando los que ya existen.
pub const MAX_AGENTES_PROYECTO: usize = 6;
/// Intentos de crear agentes por agente y hora. Cuenta cada intento que llega a validarse, también los que fallan.
pub const MAX_CREACIONES_HORA: usize = 12;
/// Modelos permitidos: lista cerrada.
pub const MODELOS: [&str; 4] = ["opus", "sonnet", "haiku", "fable"];
pub const MAX_PAPEL: usize = 40;
pub const MAX_INSTRUCCIONES: usize = 2000;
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

/// Nombres que un agente no puede dar a otro: se leerían como la persona, galgo o un administrador.
pub const NOMBRES_RESERVADOS: [&str; 8] = ["persona", "galgo", "sistema", "usuario", "jefe del usuario", "user", "system", "admin"];

/// Cómo se compara un nombre: sin mayúsculas y sin separadores (`-`, `_`, espacios), que una persona no distingue al leer.
pub fn clave_de_nombre(nombre: &str) -> String {
    nombre.chars().filter(|c| !matches!(c, '-' | '_') && !c.is_whitespace()).flat_map(char::to_lowercase).collect()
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
    let mut vistos: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut limpios = Vec::with_capacity(agentes.len());
    for a in agentes {
        if !galgo_proto::orquestacion::nombre_valido(&a.nombre) {
            bail!("nombre no válido: {:?} (letras, cifras, «-» y «_», hasta 32)", a.nombre);
        }
        let clave = clave_de_nombre(&a.nombre);
        if NOMBRES_RESERVADOS.iter().any(|r| clave_de_nombre(r) == clave) {
            bail!("el nombre {} está reservado: se confundiría con la persona o con galgo", a.nombre);
        }
        if !vistos.insert(clave.clone()) {
            bail!("el nombre {} aparece dos veces en la propuesta (sin distinguir mayúsculas, - ni _)", a.nombre);
        }
        if let Some(n) = ya_existen.iter().find(|n| clave_de_nombre(n) == clave) {
            if *n == a.nombre {
                bail!("ya hay un panel llamado {}", a.nombre);
            }
            bail!("ya hay un panel llamado {n}: {} se confundiría con él", a.nombre);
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
/// Con qué programa arranca un agente propuesto (claude si no se dice).
pub fn programa_de(a: &AgentePropuesto) -> &str {
    a.programa.as_deref().unwrap_or("claude")
}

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

/// El primer programa de un guion de shell (`claude …; exec zsh -i`): la primera palabra, con o sin comillas simples.
fn primer_programa(guion: &str) -> &str {
    let g = guion.trim_start();
    match g.strip_prefix('\'') {
        Some(resto) => resto.split('\'').next().unwrap_or(""),
        None => g.split(|c: char| c.is_whitespace() || c == ';' || c == '&' || c == '|').next().unwrap_or(""),
    }
}

/// El panel se lanzó como Claude: su comando de arranque es `claude` (o `/ruta/claude`), directamente o como primer programa
/// del guion de un shell (`zsh -i -c "claude …; exec zsh -i"`, como lanza la GUI). Un claude que corra después dentro del
/// panel (un descendiente cualquiera, p. ej. una copia de `sleep` llamada `claude`) no cuenta.
pub fn arranque_es_claude(cmd: &[String]) -> bool {
    let nombre = |ruta: &str| std::path::Path::new(ruta).file_name().is_some_and(|n| n == "claude");
    let Some(primero) = cmd.first() else { return false };
    if nombre(primero) {
        return true;
    }
    let shell = std::path::Path::new(primero).file_name().and_then(|n| n.to_str()).unwrap_or("");
    if !matches!(shell, "zsh" | "bash" | "sh" | "fish" | "dash") {
        return false;
    }
    match cmd.iter().position(|a| a == "-c") {
        Some(i) => cmd.get(i + 1).is_some_and(|g| nombre(primer_programa(g))),
        None => false,
    }
}

impl Pane {
    /// Claude corre en el panel como descendiente de su shell (la persona escribió `claude` a mano en un panel suyo).
    pub fn claude_en_descendencia(&self) -> bool {
        let Some(pid) = self.pid else { return false };
        let salida = Command::new("ps")
            .args(["-A", "-o", "pid=,ppid=,args="])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default();
        claude_en_salida_ps(&salida, pid)
    }

    /// Es un agente de Claude: se lanzó como Claude (`arranque_es_claude`), o corre claude dentro de su shell. Lo segundo
    /// es el caso principal de la persona: abre un panel, escribe `claude` y le pide agentes. No abre una puerta a los
    /// agentes: quien llama a esto (`crear_equipo`) rechaza antes los paneles con la marca de creado (heredada por sus
    /// terminales y paneles lanzados) y toda terminal abierta por un agente; lo que queda son paneles de la persona.
    pub fn es_claude(&self) -> bool {
        arranque_es_claude(&self.cmd) || self.claude_en_descendencia()
    }
}

impl State {
    /// Reserva una creación de agentes de `from` en el proyecto `ws`. Se llama con el candado del estado tomado: el
    /// límite por hora, el tope del proyecto y los nombres se comprueban y se reservan en el mismo paso, así que dos
    /// llamadas a la vez no pueden pasar las dos por el mismo hueco. Cada intento cuenta para el límite por hora aunque
    /// luego falle la validación (reintentar no sale gratis). Devuelve los agentes validados; la reserva se suelta con
    /// `liberar_creacion` al terminar.
    pub fn reservar_creacion(&mut self, from: u32, ws: &str, agentes: &[AgentePropuesto], ahora: std::time::Instant) -> Result<Vec<AgentePropuesto>> {
        let hora = self.creaciones.entry(from).or_default();
        while hora.front().is_some_and(|t| ahora.duration_since(*t) > std::time::Duration::from_secs(3600)) {
            hora.pop_front();
        }
        if hora.len() >= MAX_CREACIONES_HORA {
            bail!("ya has intentado crear agentes {MAX_CREACIONES_HORA} veces en la última hora: espera un poco");
        }
        // El intento cuenta aunque luego falle la validación: reintentar no sale gratis.
        hora.push_back(ahora);
        let en_curso = self.creando.get(ws).map(Vec::as_slice).unwrap_or_default();
        let vivos = self.panes.values().filter(|q| q.workspace.as_deref() == Some(ws) && !q.exited && !q.ghost).count();
        let mut nombres: Vec<String> = self.panes.values().map(|q| q.name.clone()).collect();
        nombres.extend(self.creando.values().flatten().cloned());
        let validados = validar_agentes(agentes, &nombres, vivos + en_curso.len())?;
        self.creando.entry(ws.to_string()).or_default().extend(validados.iter().map(|a| a.nombre.clone()));
        Ok(validados)
    }

    /// Suelta la reserva de `reservar_creacion`: los creados ya cuentan como paneles vivos; los fallidos liberan su hueco.
    pub fn liberar_creacion(&mut self, ws: &str, nombres: &[String]) {
        if let Some(v) = self.creando.get_mut(ws) {
            for n in nombres {
                if let Some(i) = v.iter().position(|x| x == n) {
                    v.swap_remove(i);
                }
            }
            if v.is_empty() {
                self.creando.remove(ws);
            }
        }
    }

    /// Registra una propuesta de `from`. Valida todo lo que se crearía; devuelve su id y un aviso si el proyecto no es el
    /// del proponente (en ese caso no podrá delegarles).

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
    fn nombres_sin_distinguir_mayusculas_y_reservados() {
        let ya = vec!["Jefe".to_string(), "rev_1".to_string()];
        let err = |n: &str| validar_agentes(&[agente(n)], &ya, 0).unwrap_err().to_string();
        assert!(err("jefe").contains("ya hay un panel llamado Jefe"), "mayúsculas");
        assert!(err("REV-1").contains("rev_1"), "ni - ni _ distinguen");
        for r in ["persona", "Galgo", "SISTEMA", "usuario", "jefe-del-usuario", "Jefe_Del_Usuario", "user", "System", "ADMIN"] {
            assert!(err(r).contains("reservado"), "{r}");
        }
        let dos = [agente("Ana"), agente("ana")];
        assert!(validar_agentes(&dos, &[], 0).unwrap_err().to_string().contains("dos veces"));
        assert!(validar_agentes(&[agente("revisor"), agente("admin2"), agente("personal")], &ya, 0).is_ok(), "parecidos pero distintos sí");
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
    }

    #[test]
    fn claude_se_reconoce_entre_los_descendientes_no_en_la_linea_del_shell() {
        let ps = "  100 1 /bin/zsh -i\n  101 100 claude --mcp-config y\n  200 1 /bin/zsh -i\n  201 200 sleep 9 claude\n  202 200 less claude/notas.md\n";
        assert!(claude_en_salida_ps(ps, 100), "claude es hijo del shell");
        assert!(!claude_en_salida_ps(ps, 200), "un argumento que se llama claude no cuenta");
    }

    #[test]
    fn claude_como_comando_de_arranque() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(arranque_es_claude(&v(&["claude"])));
        assert!(arranque_es_claude(&v(&["/usr/local/bin/claude", "--settings", "x"])));
        // Como lanza la GUI: shell -i -c "<programa>; exec shell -i", con o sin comillas.
        assert!(arranque_es_claude(&v(&["/bin/zsh", "-i", "-c", "claude --model opus; exec /bin/zsh -i"])));
        assert!(arranque_es_claude(&v(&["/bin/zsh", "-i", "-c", "'/opt/bin/claude' '--settings' '{}'; exec /bin/zsh -i"])));
        // Un shell sin más, aunque luego corra claude dentro, no es Claude.
        // Solo el arranque: un shell sin más no lo es por su comando (sí por un claude descendiente, ver es_claude).
        assert!(!arranque_es_claude(&v(&["/bin/zsh", "-i"])));
        assert!(!arranque_es_claude(&v(&["/bin/zsh", "-i", "-c", "sleep 60 claude; exec /bin/zsh -i"])), "un argumento que se llama claude no cuenta");
        assert!(!arranque_es_claude(&v(&["/bin/zsh", "-i", "-c", "less claude/notas.md"])));
        assert!(!arranque_es_claude(&v(&["/bin/zsh", "-i", "-c", "claudette"])));
        assert!(!arranque_es_claude(&v(&["python3", "-c", "claude"])), "solo el guion de un shell");
        assert!(!arranque_es_claude(&[]));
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
