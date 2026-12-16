//! Sesiones de los agentes (Claude, Codex, PI, OpenCode): qué id es válido, si la sesión sigue en disco, con qué orden se
//! retoma, y —cuando el agente no avisó con un hook— cuál es la sesión que tiene en uso, leída de sus propios ficheros.
//!
//! Todo es de solo lectura sobre las carpetas de los agentes. Las rutas salen de `Raices` (el entorno del daemon, o una
//! carpeta de pruebas), así los tests no tocan nunca las de la persona.
//!
//! De dónde sale el id en uso de cada agente, por orden de confianza:
//! - **Claude**: el hook (`session_id`, también tras `/clear` o `/resume`) y, sin hooks, `~/.claude/sessions/<pid>.json`,
//!   que Claude mantiene por proceso con su `sessionId`: exacto aunque haya dos Claude en la misma carpeta.
//! - **Codex**: el hook (`session_id`) y, sin hooks, el `rollout-*.jsonl` más reciente de `~/.codex/sessions` cuya
//!   cabecera (`session_meta`) tiene la carpeta del panel y que se escribió después de que arrancara el proceso.
//! - **PI**: su extensión (`sessionId` en cada evento) y, sin ella, el fichero más reciente de su carpeta de sesiones para
//!   esa carpeta (`~/.pi/agent/sessions/--ruta--/<fecha>_<id>.jsonl`).
//! - **OpenCode**: su plugin (`sessionID`, la sesión que la TUI muestra) y, sin él, la sesión raíz más reciente de esa
//!   carpeta en su base de datos (`~/.local/share/opencode/opencode.db`, leída con `sqlite3 -readonly`).
//!
//! Con dos agentes del mismo tipo en la misma carpeta, los ficheros no dicen de quién es cada uno: se descartan los ids
//! que ya tiene otro panel y, de los que quedan, el escrito más tarde desde que arrancó el proceso.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agente {
    Claude,
    Codex,
    Pi,
    OpenCode,
}

impl Agente {
    pub fn de(nombre: &str) -> Option<Agente> {
        match nombre {
            "claude" => Some(Agente::Claude),
            "codex" => Some(Agente::Codex),
            "pi" => Some(Agente::Pi),
            "opencode" => Some(Agente::OpenCode),
            _ => None,
        }
    }

    pub fn nombre(self) -> &'static str {
        match self {
            Agente::Claude => "claude",
            Agente::Codex => "codex",
            Agente::Pi => "pi",
            Agente::OpenCode => "opencode",
        }
    }
}

/// Carpetas de los agentes. `del_entorno` respeta sus variables (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`,
/// `PI_CODING_AGENT_SESSION_DIR`, `XDG_DATA_HOME`); `con_home` sirve para pruebas.
#[derive(Debug, Clone)]
pub struct Raices {
    pub claude: PathBuf,
    pub codex: PathBuf,
    pub pi_sesiones: PathBuf,
    pub opencode_db: PathBuf,
}

impl Raices {
    pub fn con_home(home: &Path) -> Raices {
        Raices {
            claude: home.join(".claude"),
            codex: home.join(".codex"),
            pi_sesiones: home.join(".pi").join("agent").join("sessions"),
            opencode_db: home.join(".local").join("share").join("opencode").join("opencode.db"),
        }
    }

    pub fn del_entorno() -> Raices {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let mut r = Raices::con_home(&home);
        if let Some(d) = std::env::var_os("CLAUDE_CONFIG_DIR") {
            r.claude = PathBuf::from(d);
        }
        if let Some(d) = std::env::var_os("CODEX_HOME") {
            r.codex = PathBuf::from(d);
        }
        if let Some(d) = std::env::var_os("PI_CODING_AGENT_SESSION_DIR") {
            r.pi_sesiones = PathBuf::from(d);
        }
        if let Some(d) = std::env::var_os("XDG_DATA_HOME") {
            r.opencode_db = PathBuf::from(d).join("opencode").join("opencode.db");
        }
        r
    }
}

/// UUID 8-4-4-4-12 en hexadecimal (Claude, Codex y PI).
pub fn uuid_valido(id: &str) -> bool {
    let partes: Vec<&str> = id.split('-').collect();
    partes.len() == 5 && partes.iter().zip([8usize, 4, 4, 4, 12]).all(|(p, n)| p.len() == n && p.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Un id con la forma del agente: nada que una shell pueda leer como otra cosa.
pub fn id_valido(a: Agente, id: &str) -> bool {
    match a {
        Agente::Claude | Agente::Codex | Agente::Pi => uuid_valido(id),
        Agente::OpenCode => crate::retomar::sesion_opencode_valida(id),
    }
}

/// Dónde está el programa del agente en su línea de órdenes: tras un `env VAR=…` y, si corre con node/bun/deno, el
/// script (que lleva el nombre del agente en la ruta: `node …/@anthropic-ai/claude-code/cli.js`).
pub fn agente_de_argv(argv: &[String]) -> Option<(Agente, usize)> {
    let mut i = 0;
    if argv.first().map(|a| base(a)) == Some("env") {
        i = 1;
        while argv.get(i).is_some_and(|a| a.contains('=') && !a.starts_with('-')) {
            i += 1;
        }
    }
    let prog = argv.get(i)?;
    if let Some(a) = Agente::de(base(prog)) {
        return Some((a, i));
    }
    // Un guion con el nombre del agente (`sh …/claude`, `python3 …/pi`): envoltorios caseros y los falsos de las pruebas.
    if matches!(base(prog), "sh" | "bash" | "zsh" | "dash" | "python" | "python3") {
        let a = Agente::de(base(argv.get(i + 1)?))?;
        return Some((a, i + 1));
    }
    if matches!(base(prog), "node" | "bun" | "deno") {
        let script = argv.get(i + 1)?;
        let comps: Vec<&str> = script.split('/').collect();
        let tiene = |n: &str| comps.iter().any(|c| *c == n || c.starts_with(&format!("{n}-")));
        let a = if tiene("claude") || comps.contains(&"claude-code") {
            Agente::Claude
        } else if tiene("codex") {
            Agente::Codex
        } else if tiene("opencode") {
            Agente::OpenCode
        } else if tiene("pi") || comps.contains(&"pi-coding-agent") {
            Agente::Pi
        } else {
            return None;
        };
        return Some((a, i + 1));
    }
    None
}

fn base(p: &str) -> &str {
    p.rsplit('/').next().unwrap_or(p)
}

/// La línea de órdenes sin lo que elige una sesión (`--resume X`, `--session-id X`, `--continue`, `codex resume X`…):
/// es lo que se guarda para retomar y lo que se usa para abrir uno nuevo.
pub fn sin_sesion(a: Agente, argv: &[String]) -> Vec<String> {
    let Some((_, p)) = agente_de_argv(argv) else { return argv.to_vec() };
    let (con_valor, solos): (&[&str], &[&str]) = match a {
        Agente::Claude => (&["--resume", "-r", "--session-id", "--fork-session-id"], &["--continue", "-c", "--fork-session"]),
        Agente::Codex => (&[], &["--last"]),
        Agente::Pi => (&["--session-id", "--session", "--fork", "--resume", "-r"], &["--continue", "-c"]),
        Agente::OpenCode => (&["--session", "-s"], &["--continue", "-c"]),
    };
    let mut out: Vec<String> = argv[..=p].to_vec();
    let mut i = p + 1;
    // Codex: el subcomando `resume [id]` (o `fork`) va justo tras el programa.
    if a == Agente::Codex && argv.get(i).is_some_and(|s| s == "resume" || s == "fork") {
        i += 1;
        if argv.get(i).is_some_and(|s| !s.starts_with('-')) {
            i += 1;
        }
    }
    while i < argv.len() {
        let x = &argv[i];
        if con_valor.contains(&x.as_str()) {
            // `--resume` de Claude puede ir sin id (abre el selector): solo se salta el siguiente si es un valor.
            let siguiente_es_valor = argv.get(i + 1).is_some_and(|s| !s.starts_with('-'));
            i += if siguiente_es_valor { 2 } else { 1 };
            continue;
        }
        if con_valor.iter().any(|f| x.starts_with(&format!("{f}="))) || solos.contains(&x.as_str()) {
            i += 1;
            continue;
        }
        out.push(x.clone());
        i += 1;
    }
    out
}

/// La orden que retoma la sesión `id` con los mismos argumentos de antes (modelo, modo, integración con galgo).
/// `existe`: la sesión está en disco. Si no está, solo Claude y PI pueden abrirla con ese mismo id (`--session-id`: galgo
/// la fijó al lanzar y el agente no llegó a escribir nada, así que no se pierde nada); en otro caso es un error.
pub fn orden_retomar(a: Agente, argv: &[String], id: &str, existe: bool) -> Result<Vec<String>, String> {
    if !id_valido(a, id) {
        return Err(format!("el id de sesión no es válido para {}: {id:?}", a.nombre()));
    }
    let limpio = sin_sesion(a, argv);
    let (agente, p) = agente_de_argv(&limpio).ok_or_else(|| format!("la orden guardada no es de {}", a.nombre()))?;
    if agente != a {
        return Err(format!("la orden guardada es de {}, no de {}", agente.nombre(), a.nombre()));
    }
    let insertar = |extra: &[&str]| {
        let mut out = limpio[..=p].to_vec();
        out.extend(extra.iter().map(|s| s.to_string()));
        out.extend(limpio[p + 1..].iter().cloned());
        out
    };
    let anadir = |extra: &[&str]| {
        let mut out = limpio.clone();
        out.extend(extra.iter().map(|s| s.to_string()));
        out
    };
    match (a, existe) {
        (Agente::Claude, true) => Ok(insertar(&["--resume", id])),
        (Agente::Claude, false) => Ok(insertar(&["--session-id", id])),
        (Agente::Codex, true) => Ok(insertar(&["resume", id])),
        (Agente::Pi, _) => Ok(anadir(&["--session-id", id])),
        (Agente::OpenCode, true) => Ok(anadir(&["--session", id])),
        (_, false) => Err(format!("la sesión {id} de {} ya no está", a.nombre())),
    }
}

/// Codificación de una carpeta en el nombre de la de proyectos de Claude: cada carácter que no es letra o cifra, un guion.
pub fn carpeta_claude(cwd: &str) -> String {
    cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// Carpeta de sesiones de PI para una carpeta de trabajo: `--ruta-con-guiones--`.
pub fn carpeta_pi(r: &Raices, cwd: &str) -> PathBuf {
    r.pi_sesiones.join(format!("--{}--", cwd.trim_start_matches('/').replace('/', "-")))
}

/// ¿Sigue la sesión en disco?
pub fn existe(r: &Raices, a: Agente, id: &str, cwd: Option<&str>) -> bool {
    if !id_valido(a, id) {
        return false;
    }
    match a {
        Agente::Claude => {
            let archivo = format!("{id}.jsonl");
            leer_dir(&r.claude.join("projects")).iter().any(|d| d.join(&archivo).is_file())
        }
        Agente::Codex => rollouts_codex(r).iter().any(|f| nombre(f).ends_with(&format!("-{id}.jsonl"))),
        Agente::Pi => {
            // Primero en su carpeta; si la carpeta cambió, en cualquiera (PI abre por id con `--session`).
            let en = |dir: &Path| leer_dir(dir).iter().any(|f| nombre(f).contains(id));
            cwd.is_some_and(|c| en(&carpeta_pi(r, c))) || leer_dir(&r.pi_sesiones).iter().any(|d| en(d))
        }
        Agente::OpenCode => !consulta_opencode(r, &format!("select id from session_v2 where id='{id}' union select id from session where id='{id}'")).is_empty(),
    }
}

/// Una sesión reciente de un agente en una carpeta: para «Elegir sesión…».
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Reciente {
    pub id: String,
    /// Lo primero que se le pidió (o el título que le puso el agente), recortado.
    pub titulo: String,
    /// Última escritura, en segundos Unix.
    pub cuando: u64,
    /// Cuándo se creó, en milisegundos Unix (para emparejar cada proceso con la sesión que abrió al arrancar: dos agentes
    /// lanzados a la vez caen en el mismo segundo).
    #[serde(skip)]
    pub nace: u64,
}

/// Las `n` sesiones más recientes del agente en esa carpeta, de la más nueva a la más vieja.
pub fn recientes(r: &Raices, a: Agente, cwd: &str, n: usize) -> Vec<Reciente> {
    recientes_desde(r, a, cwd, n, None)
}

/// Como `recientes`, pero de Codex solo mira las carpetas de los días desde `desde` (segundos Unix; un día de margen):
/// su historial guarda un fichero por sesión y no se recorre entero cada pocos segundos.
fn recientes_desde(r: &Raices, a: Agente, cwd: &str, n: usize, desde: Option<u64>) -> Vec<Reciente> {
    let mut out: Vec<Reciente> = match a {
        Agente::Claude => leer_dir(&r.claude.join("projects").join(carpeta_claude(cwd)))
            .into_iter()
            .filter(|f| f.extension().is_some_and(|e| e == "jsonl"))
            .filter_map(|f| {
                let id = nombre(&f).trim_end_matches(".jsonl").to_string();
                uuid_valido(&id).then(|| Reciente { titulo: primer_texto(&f), cuando: mtime(&f), nace: creado(&f), id })
            })
            .collect(),
        Agente::Codex => rollouts_codex_desde(r, desde)
            .into_iter()
            .filter(|f| cwd_de_rollout(f).as_deref() == Some(cwd))
            .filter_map(|f| id_de_rollout(&f).map(|id| Reciente { titulo: primer_texto(&f), cuando: mtime(&f), nace: creado(&f), id }))
            .collect(),
        Agente::Pi => leer_dir(&carpeta_pi(r, cwd))
            .into_iter()
            .filter_map(|f| id_de_pi(&f).map(|id| Reciente { titulo: primer_texto(&f), cuando: mtime(&f), nace: creado(&f), id }))
            .collect(),
        Agente::OpenCode => {
            let cwd_sql = cwd.replace('\'', "''");
            consulta_opencode(
                r,
                &format!(
                    "select id, coalesce(title,''), time_updated, time_created from session_v2 where directory='{cwd_sql}' and parent_id is null \
                     union select id, coalesce(title,''), time_updated, time_created from session where directory='{cwd_sql}' and parent_id is null"
                ),
            )
            .into_iter()
            .filter_map(|fila| {
                // El título puede llevar «|»: los números van al final.
                let mut c = fila.rsplitn(3, '|');
                let nace = c.next().and_then(|t| t.trim().parse::<u64>().ok()).unwrap_or(0);
                let cuando = c.next().and_then(|t| t.trim().parse::<u64>().ok()).unwrap_or(0) / 1000;
                let (id, titulo) = c.next()?.split_once('|')?;
                let (id, titulo) = (id.to_string(), titulo.to_string());
                id_valido(Agente::OpenCode, &id).then_some(Reciente { id, titulo, cuando, nace })
            })
            .collect()
        }
    };
    out.sort_by(|x, y| y.cuando.cmp(&x.cuando).then_with(|| x.id.cmp(&y.id)));
    out.dedup_by(|x, y| x.id == y.id);
    out.truncate(n);
    out
}

/// La sesión en uso de un agente sin hooks, leída de sus ficheros. `pid`: su proceso (Claude lo usa para un resultado
/// exacto). `desde`: cuándo arrancó el proceso. `actual`: la sesión ya anotada para este mismo proceso, si la hay.
/// `argv`: su línea de órdenes (`codex resume <id>` dice la sesión al arrancar). `ocupados`: ids de otros paneles.
///
/// Sin sesión anotada, la del argv o, si no, la primera que se creó tras arrancar el proceso (con dos agentes iguales en
/// la misma carpeta, cada uno se queda con la suya: se emparejan por orden de arranque). Con sesión anotada, se cambia
/// solo si nace otra (libre) después de que la anotada dejó de escribirse: un `/new` o `/resume` dentro del agente.
pub fn detectar(r: &Raices, a: Agente, pid: Option<i32>, cwd: &str, desde: SystemTime, actual: Option<&str>, argv: &[String], ocupados: &[String]) -> Option<String> {
    if a == Agente::Claude {
        let pid = pid?;
        let texto = std::fs::read_to_string(r.claude.join("sessions").join(format!("{pid}.json"))).ok()?;
        let v: serde_json::Value = serde_json::from_str(&texto).ok()?;
        let id = v["sessionId"].as_str()?.to_string();
        return uuid_valido(&id).then_some(id);
    }
    // Margen: el reloj de los ficheros y el arranque del proceso no van al milisegundo.
    let inicio_ms = desde.duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    let lista = recientes_desde(r, a, cwd, 50, Some((inicio_ms / 1000).saturating_sub(5)));
    elegir(&lista, inicio_ms, actual, id_en_argv(a, argv), ocupados)
}

/// La regla de `detectar`, sin ficheros: `lista` son las sesiones de la carpeta; `inicio_ms`, el arranque del proceso.
fn elegir(lista: &[Reciente], inicio_ms: u64, actual: Option<&str>, del_argv: Option<String>, ocupados: &[String]) -> Option<String> {
    let libres = || lista.iter().filter(|s| !ocupados.contains(&s.id));
    match actual.and_then(|id| lista.iter().find(|s| s.id == id)) {
        Some(act) => {
            // `cuando` va en segundos: nació después si nació pasado el segundo de su última escritura.
            let nueva = libres().filter(|s| s.id != act.id && s.nace >= (act.cuando + 1) * 1000).min_by_key(|s| (s.nace, s.id.clone()));
            Some(nueva.unwrap_or(act).id.clone())
        }
        None => {
            if let Some(id) = del_argv.filter(|id| !ocupados.contains(id)) {
                return Some(id);
            }
            // Escrita tras arrancar (con margen por el reloj de los ficheros); de ellas, la que nació primero tras el arranque.
            let desde = (inicio_ms / 1000).saturating_sub(5);
            libres().filter(|s| s.cuando >= desde).min_by_key(|s| (s.nace.max(inicio_ms), s.id.clone())).map(|s| s.id.clone())
        }
    }
}

/// La sesión que pide la línea de órdenes al arrancar (`--resume <id>`, `codex resume <id>`, `--session <id>`…).
pub fn id_en_argv(a: Agente, argv: &[String]) -> Option<String> {
    let (_, p) = agente_de_argv(argv)?;
    let resto = &argv[p + 1..];
    if a == Agente::Codex {
        return (resto.first().is_some_and(|s| s == "resume")).then(|| resto.get(1).cloned()).flatten().filter(|id| id_valido(a, id));
    }
    let banderas: &[&str] = match a {
        Agente::Claude => &["--resume", "-r", "--session-id"],
        Agente::Pi => &["--session-id", "--session"],
        Agente::OpenCode => &["--session", "-s"],
        Agente::Codex => &[],
    };
    for (i, x) in resto.iter().enumerate() {
        if banderas.contains(&x.as_str()) {
            return resto.get(i + 1).cloned().filter(|id| id_valido(a, id));
        }
        if let Some((f, v)) = x.split_once('=') {
            if banderas.contains(&f) && id_valido(a, v) {
                return Some(v.to_string());
            }
        }
    }
    None
}

// --- ficheros de cada agente ---------------------------------------------------------------------------------------

fn leer_dir(d: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(d).map(|it| it.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

fn nombre(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Cuándo se creó el fichero, en milisegundos (si el sistema no lo sabe, su última escritura).
fn creado(p: &Path) -> u64 {
    std::fs::metadata(p).and_then(|m| m.created().or_else(|_| m.modified())).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn mtime(p: &Path) -> u64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0)
}

/// `sessions/AAAA/MM/DD/rollout-*.jsonl` de Codex.
fn rollouts_codex(r: &Raices) -> Vec<PathBuf> {
    rollouts_codex_desde(r, None)
}

/// Los rollouts de los días desde `desde` (con un día de margen por la zona horaria).
fn rollouts_codex_desde(r: &Raices, desde: Option<u64>) -> Vec<PathBuf> {
    let minimo = desde.map(|d| fecha_civil(d.saturating_sub(86_400)));
    let mut out = Vec::new();
    for anio in leer_dir(&r.codex.join("sessions")) {
        for mes in leer_dir(&anio) {
            for dia in leer_dir(&mes) {
                let fecha = (nombre(&anio).parse::<u32>().unwrap_or(0), nombre(&mes).parse::<u32>().unwrap_or(0), nombre(&dia).parse::<u32>().unwrap_or(0));
                if minimo.is_some_and(|m| fecha < m) {
                    continue;
                }
                out.extend(leer_dir(&dia).into_iter().filter(|f| nombre(f).starts_with("rollout-") && nombre(f).ends_with(".jsonl")));
            }
        }
    }
    out
}

/// (año, mes, día) UTC de un instante Unix (algoritmo de días civiles de Howard Hinnant).
fn fecha_civil(segundos: u64) -> (u32, u32, u32) {
    let z = (segundos / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y as u32, m as u32, d as u32)
}

/// El id de un rollout: el UUID del final del nombre (`rollout-<fecha>-<uuid>.jsonl`).
fn id_de_rollout(f: &Path) -> Option<String> {
    let n = nombre(f);
    let sin = n.strip_suffix(".jsonl")?;
    let id = sin.get(sin.len().checked_sub(36)?..)?;
    uuid_valido(id).then(|| id.to_string())
}

/// La carpeta de trabajo de un rollout: su primera línea (`session_meta`).
fn cwd_de_rollout(f: &Path) -> Option<String> {
    use std::io::BufRead;
    let primera = std::io::BufReader::new(std::fs::File::open(f).ok()?).lines().next()?.ok()?;
    let v: serde_json::Value = serde_json::from_str(&primera).ok()?;
    v["payload"]["cwd"].as_str().map(str::to_string)
}

/// El id de una sesión de PI: lo que va tras el último `_` del nombre (`<fecha>_<uuid>.jsonl`).
fn id_de_pi(f: &Path) -> Option<String> {
    let n = nombre(f);
    let id = n.strip_suffix(".jsonl")?.rsplit('_').next()?;
    uuid_valido(id).then(|| id.to_string())
}

/// Filas de una consulta a la base de OpenCode (solo lectura, con tiempo límite). Vacío si no hay base o sqlite3.
fn consulta_opencode(r: &Raices, sql: &str) -> Vec<String> {
    if !r.opencode_db.is_file() {
        return Vec::new();
    }
    let hijo = std::process::Command::new("sqlite3")
        .args(["-readonly", "-cmd", ".timeout 2000"])
        .arg(&r.opencode_db)
        .arg(sql)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
    match hijo {
        Ok(o) => String::from_utf8_lossy(&o.stdout).lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect(),
        Err(_) => Vec::new(),
    }
}

/// Lo primero que la persona le pidió al agente en esa sesión (primeros 64 KB), recortado a 80 caracteres. Se saltan los
/// textos que el agente añade solo (empiezan por `<`, como el contexto del entorno de Codex).
fn primer_texto(f: &Path) -> String {
    use std::io::Read;
    let mut buf = Vec::new();
    if let Ok(file) = std::fs::File::open(f) {
        let _ = file.take(64 * 1024).read_to_end(&mut buf);
    }
    let texto = String::from_utf8_lossy(&buf);
    for linea in texto.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(linea) else { continue };
        for m in [&v["message"], &v["payload"], &v] {
            if m["role"].as_str() != Some("user") {
                continue;
            }
            let t = match &m["content"] {
                serde_json::Value::String(s) => Some(s.clone()),
                serde_json::Value::Array(a) => a.iter().find_map(|c| c["text"].as_str().map(str::to_string)),
                _ => None,
            };
            if let Some(t) = t.map(|t| t.trim().to_string()).filter(|t| !t.is_empty() && !t.starts_with('<')) {
                let corto: String = t.chars().take(80).collect();
                return if t.chars().count() > 80 { format!("{corto}…") } else { corto };
            }
        }
    }
    String::new()
}

// --- procesos -------------------------------------------------------------------------------------------------------

/// La línea de órdenes exacta de un proceso (cada argumento por separado, con sus espacios): `KERN_PROCARGS2` en macOS,
/// `/proc/<pid>/cmdline` en Linux. `ps -o args=` los junta con espacios y no se pueden separar.
#[cfg(target_os = "macos")]
pub fn argv_de_pid(pid: i32) -> Option<Vec<String>> {
    let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
    let mut tam: libc::size_t = 0;
    // SAFETY: primero se pide el tamaño (buffer nulo); luego se llena un buffer de ese tamaño.
    if unsafe { libc::sysctl(mib.as_mut_ptr(), 3, std::ptr::null_mut(), &mut tam, std::ptr::null_mut(), 0) } != 0 || tam < 4 {
        return None;
    }
    let mut buf = vec![0u8; tam];
    if unsafe { libc::sysctl(mib.as_mut_ptr(), 3, buf.as_mut_ptr() as *mut libc::c_void, &mut tam, std::ptr::null_mut(), 0) } != 0 {
        return None;
    }
    buf.truncate(tam);
    let argc = i32::from_ne_bytes(buf[..4].try_into().ok()?) as usize;
    // Tras argc: la ruta del ejecutable, ceros de relleno y los argumentos separados por cero.
    let resto = &buf[4..];
    let fin_ruta = resto.iter().position(|b| *b == 0)?;
    let mut i = fin_ruta;
    while i < resto.len() && resto[i] == 0 {
        i += 1;
    }
    let argv: Vec<String> = resto[i..].split(|b| *b == 0).take(argc).map(|a| String::from_utf8_lossy(a).into_owned()).collect();
    (argv.len() == argc && argc > 0).then_some(argv)
}

#[cfg(not(target_os = "macos"))]
pub fn argv_de_pid(pid: i32) -> Option<Vec<String>> {
    let datos = std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    let argv: Vec<String> = datos.split(|b| *b == 0).filter(|a| !a.is_empty()).map(|a| String::from_utf8_lossy(a).into_owned()).collect();
    (!argv.is_empty()).then_some(argv)
}

/// Cuándo arrancó un proceso.
#[cfg(target_os = "macos")]
pub fn inicio_de_pid(pid: i32) -> Option<SystemTime> {
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let tam = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    // SAFETY: `info` es una estructura de salida del tamaño que se declara.
    let n = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, &mut info as *mut _ as *mut libc::c_void, tam) };
    (n == tam).then(|| UNIX_EPOCH + Duration::from_secs(info.pbi_start_tvsec) + Duration::from_micros(info.pbi_start_tvusec))
}

#[cfg(not(target_os = "macos"))]
pub fn inicio_de_pid(pid: i32) -> Option<SystemTime> {
    std::fs::metadata(format!("/proc/{pid}")).and_then(|m| m.modified()).ok()
}

/// El agente que corre en un panel: el proceso en primer plano si es un agente y, si no (un agente dentro de
/// `zsh -c "claude …"`), el primero entre los descendientes de la shell. Devuelve su pid, el agente y su línea de órdenes.
pub fn agente_del_panel(pid_shell: Option<u32>, fg: Option<i32>) -> Option<(i32, Agente, Vec<String>)> {
    let mirar = |pid: i32| argv_de_pid(pid).and_then(|argv| agente_de_argv(&argv).map(|(a, _)| (pid, a, argv)));
    if let Some(r) = fg.and_then(mirar) {
        return Some(r);
    }
    let raiz = pid_shell? as i32;
    let mut pendientes = vec![raiz];
    let mut vistos = std::collections::HashSet::new();
    while let Some(padre) = pendientes.pop() {
        for hijo in crate::cwd::hijos_de(padre) {
            if !vistos.insert(hijo) {
                continue;
            }
            if let Some(r) = mirar(hijo) {
                return Some(r);
            }
            pendientes.push(hijo);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn home(etiqueta: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("galgo-sesiones-{etiqueta}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    const U1: &str = "0f8c3a1e-2b4d-4c5e-9a7f-1234567890ab";
    const U2: &str = "1f8c3a1e-2b4d-4c5e-9a7f-1234567890ab";

    #[test]
    fn reconoce_el_agente_en_la_linea_de_ordenes() {
        assert_eq!(agente_de_argv(&s(&["claude", "--model", "x"])), Some((Agente::Claude, 0)));
        assert_eq!(agente_de_argv(&s(&["/opt/bin/codex"])), Some((Agente::Codex, 0)));
        assert_eq!(agente_de_argv(&s(&["env", "A=1", "B=2", "opencode", "--standalone"])), Some((Agente::OpenCode, 3)));
        assert_eq!(agente_de_argv(&s(&["node", "/usr/lib/node_modules/@anthropic-ai/claude-code/cli.js", "-c"])), Some((Agente::Claude, 1)));
        assert_eq!(agente_de_argv(&s(&["node", "/x/node_modules/@mariozechner/pi-coding-agent/dist/cli.js"])), Some((Agente::Pi, 1)));
        assert_eq!(agente_de_argv(&s(&["pi"])), Some((Agente::Pi, 0)));
        assert_eq!(agente_de_argv(&s(&["/bin/zsh", "-l"])), None);
        assert_eq!(agente_de_argv(&s(&["node", "server.js"])), None);
        assert_eq!(agente_de_argv(&s(&["/bin/sh", "/tmp/falsos/codex", "-m", "o3"])), Some((Agente::Codex, 1)));
        assert_eq!(agente_de_argv(&s(&["/bin/sh", "-c", "codex"])), None);
    }

    /// Lo que elige una sesión se quita (con su valor); lo demás (modelo, ajustes de galgo) se queda tal cual.
    #[test]
    fn se_quita_lo_que_elige_la_sesion() {
        assert_eq!(sin_sesion(Agente::Claude, &s(&["claude", "--resume", U1, "--model", "opus", "-c"])), s(&["claude", "--model", "opus"]));
        assert_eq!(sin_sesion(Agente::Claude, &s(&["claude", "--session-id", U1, "--settings", "{\"a\": 1}"])), s(&["claude", "--settings", "{\"a\": 1}"]));
        assert_eq!(sin_sesion(Agente::Claude, &s(&["claude", "--resume", "--model", "x"])), s(&["claude", "--model", "x"]), "--resume sin id");
        assert_eq!(sin_sesion(Agente::Codex, &s(&["codex", "resume", U1, "-m", "gpt"])), s(&["codex", "-m", "gpt"]));
        assert_eq!(sin_sesion(Agente::Codex, &s(&["codex", "resume", "--last"])), s(&["codex"]));
        assert_eq!(sin_sesion(Agente::Pi, &s(&["pi", "--model", "m", "--session-id", U1])), s(&["pi", "--model", "m"]));
        assert_eq!(
            sin_sesion(Agente::OpenCode, &s(&["env", "X=1", "opencode", "--standalone", "--session", "ses_abc"])),
            s(&["env", "X=1", "opencode", "--standalone"])
        );
        assert_eq!(sin_sesion(Agente::OpenCode, &s(&["opencode", "--session=ses_abc", "-c"])), s(&["opencode"]));
    }

    /// La orden de cada agente, verificada contra su `--help`: claude --resume, codex resume, pi --session-id,
    /// opencode --session. Con los mismos argumentos de antes.
    #[test]
    fn la_orden_de_retomar_de_cada_agente() {
        assert_eq!(orden_retomar(Agente::Claude, &s(&["claude", "--model", "opus"]), U1, true).unwrap(), s(&["claude", "--resume", U1, "--model", "opus"]));
        assert_eq!(orden_retomar(Agente::Claude, &s(&["claude", "--session-id", U2]), U1, false).unwrap(), s(&["claude", "--session-id", U1]));
        assert_eq!(orden_retomar(Agente::Codex, &s(&["codex", "-m", "gpt-6"]), U1, true).unwrap(), s(&["codex", "resume", U1, "-m", "gpt-6"]));
        assert!(orden_retomar(Agente::Codex, &s(&["codex"]), U1, false).is_err(), "codex no crea una sesión con id elegido");
        assert_eq!(orden_retomar(Agente::Pi, &s(&["pi", "--model", "m", "--session-id", U2]), U1, true).unwrap(), s(&["pi", "--model", "m", "--session-id", U1]));
        assert_eq!(
            orden_retomar(Agente::OpenCode, &s(&["env", "A=1", "opencode", "--standalone", "--session", "ses_viejo"]), "ses_d83e7a2d5ffeNRIP4IywtqYbCC", true).unwrap(),
            s(&["env", "A=1", "opencode", "--standalone", "--session", "ses_d83e7a2d5ffeNRIP4IywtqYbCC"])
        );
        assert!(orden_retomar(Agente::OpenCode, &s(&["opencode"]), "ses_x", false).is_err(), "opencode inventa su propio id: sin sesión, no");
        assert!(orden_retomar(Agente::Claude, &s(&["claude"]), "'; rm -rf ~", true).is_err(), "nada de shell en el id");
        assert!(orden_retomar(Agente::Claude, &s(&["pi"]), U1, true).is_err(), "la orden guardada es de otro agente");
        assert_eq!(
            orden_retomar(Agente::Claude, &s(&["node", "/x/claude-code/cli.js", "--model", "m"]), U1, true).unwrap(),
            s(&["node", "/x/claude-code/cli.js", "--resume", U1, "--model", "m"]),
            "con node, tras el script"
        );
    }

    #[test]
    fn claude_existe_y_se_detecta_por_su_pid() {
        let h = home("claude");
        let r = Raices::con_home(&h);
        let proy = h.join(".claude/projects").join(carpeta_claude("/Users/x/proy.web"));
        std::fs::create_dir_all(&proy).unwrap();
        assert_eq!(carpeta_claude("/Users/x/proy.web"), "-Users-x-proy-web");
        assert!(!existe(&r, Agente::Claude, U1, None));
        std::fs::write(proy.join(format!("{U1}.jsonl")), "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":\"arregla el login\"}}\n").unwrap();
        assert!(existe(&r, Agente::Claude, U1, None));
        let rec = recientes(&r, Agente::Claude, "/Users/x/proy.web", 5);
        assert_eq!(rec.len(), 1);
        assert_eq!((rec[0].id.as_str(), rec[0].titulo.as_str()), (U1, "arregla el login"));
        // Dos Claude en la misma carpeta: cada uno, el suyo, por pid.
        std::fs::create_dir_all(h.join(".claude/sessions")).unwrap();
        std::fs::write(h.join(".claude/sessions/111.json"), format!("{{\"pid\":111,\"sessionId\":\"{U1}\"}}")).unwrap();
        std::fs::write(h.join(".claude/sessions/222.json"), format!("{{\"pid\":222,\"sessionId\":\"{U2}\"}}")).unwrap();
        assert_eq!(detectar(&r, Agente::Claude, Some(111), "/Users/x/proy.web", SystemTime::now(), None, &[], &[]).as_deref(), Some(U1));
        assert_eq!(detectar(&r, Agente::Claude, Some(222), "/Users/x/proy.web", SystemTime::now(), None, &[], &[]).as_deref(), Some(U2));
        assert_eq!(detectar(&r, Agente::Claude, Some(333), "/Users/x/proy.web", SystemTime::now(), None, &[], &[]), None);
        std::fs::remove_dir_all(&h).ok();
    }

    #[test]
    fn codex_por_su_rollout_con_la_carpeta_dentro() {
        let h = home("codex");
        let r = Raices::con_home(&h);
        let dia = h.join(".codex/sessions/2026/12/16");
        std::fs::create_dir_all(&dia).unwrap();
        let meta = |id: &str, cwd: &str| format!("{{\"type\":\"session_meta\",\"payload\":{{\"id\":\"{id}\",\"cwd\":\"{cwd}\"}}}}\n{{\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"type\":\"input_text\",\"text\":\"<environment_context>\"}}]}}}}\n{{\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"user\",\"content\":[{{\"type\":\"input_text\",\"text\":\"sube la cobertura\"}}]}}}}\n");
        let antes = SystemTime::now();
        std::fs::write(dia.join(format!("rollout-2026-12-16T10-00-00-{U1}.jsonl")), meta(U1, "/p/a")).unwrap();
        std::fs::write(dia.join(format!("rollout-2026-12-16T10-00-05-{U2}.jsonl")), meta(U2, "/p/b")).unwrap();
        assert!(existe(&r, Agente::Codex, U1, None));
        assert!(!existe(&r, Agente::Codex, "2f8c3a1e-2b4d-4c5e-9a7f-1234567890ab", None));
        assert_eq!(detectar(&r, Agente::Codex, None, "/p/a", antes, None, &[], &[]).as_deref(), Some(U1), "el de su carpeta");
        assert_eq!(detectar(&r, Agente::Codex, None, "/p/a", antes, None, &[], &[U1.to_string()]), None, "ya es de otro panel");
        assert_eq!(detectar(&r, Agente::Codex, None, "/p/a", antes + Duration::from_secs(3600), None, &[], &[]), None, "escrito antes de arrancar: de otra sesión");
        assert_eq!(recientes(&r, Agente::Codex, "/p/b", 5)[0].titulo, "sube la cobertura", "se salta el contexto del entorno");
        std::fs::remove_dir_all(&h).ok();
    }

    /// Dos agentes iguales en la misma carpeta: cada proceso se queda con la sesión que nació tras su arranque, en orden;
    /// un `/new` dentro del agente cambia la anotada; la sesión del otro panel nunca; la del argv manda al arrancar.
    #[test]
    fn cada_proceso_con_su_sesion_y_el_new_dentro_del_agente() {
        // nace en ms; cuando en s.
        let s = |id: &str, nace: u64, cuando: u64| Reciente { id: id.into(), titulo: String::new(), cuando, nace };
        // A arrancó en 100,000 s y creó «a» en 100,300; B arrancó en 100,600 (el mismo segundo) y creó «b» en 100,900.
        let lista = vec![s("a", 100_300, 200), s("b", 100_900, 200), s("vieja", 10_000, 50)];
        assert_eq!(elegir(&lista, 100_000, None, None, &[]).as_deref(), Some("a"), "A: la primera que nació tras su arranque");
        assert_eq!(elegir(&lista, 100_600, None, None, &["a".into()]).as_deref(), Some("b"), "B: la suya, no la de A");
        assert_eq!(elegir(&lista, 100_000, Some("a"), None, &["b".into()]).as_deref(), Some("a"), "anotada y sin otra nueva: se queda");
        // /new en A: «a» dejó de escribirse en el segundo 150 y nació «a2» en 160 s.
        let lista = vec![s("a", 100_300, 150), s("b", 100_900, 200), s("a2", 160_000, 200)];
        assert_eq!(elegir(&lista, 100_000, Some("a"), None, &["b".into()]).as_deref(), Some("a2"));
        assert_eq!(elegir(&lista, 100_600, Some("b"), None, &["a2".into()]).as_deref(), Some("b"), "B sigue con la suya");
        assert_eq!(elegir(&lista, 100_000, None, Some("vieja".into()), &[]).as_deref(), Some("vieja"), "codex resume <id>: la del argv");
        assert_eq!(id_en_argv(Agente::Codex, &["codex".into(), "resume".into(), U1.into(), "-m".into(), "o3".into()]).as_deref(), Some(U1));
        assert_eq!(id_en_argv(Agente::Claude, &["claude".into(), format!("--resume={U2}")]).as_deref(), Some(U2));
        assert_eq!(id_en_argv(Agente::Pi, &["pi".into(), "--model".into(), "x".into()]), None);
    }

    #[test]
    fn fecha_civil_de_un_instante() {
        assert_eq!(fecha_civil(0), (1970, 1, 1));
        assert_eq!(fecha_civil(1_797_378_295), (2026, 12, 15));
        assert_eq!(fecha_civil(951_782_400), (2000, 2, 29));
    }

    #[test]
    fn pi_por_su_carpeta_de_sesiones() {
        let h = home("pi");
        let r = Raices::con_home(&h);
        let c = carpeta_pi(&r, "/Users/x/proy");
        assert_eq!(nombre(&c), "--Users-x-proy--");
        std::fs::create_dir_all(&c).unwrap();
        let antes = SystemTime::now();
        std::fs::write(c.join(format!("2026-12-16T10-00-00-000Z_{U1}.jsonl")), "{\"type\":\"message\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"text\",\"text\":\"planifica\"}]}}\n").unwrap();
        assert!(existe(&r, Agente::Pi, U1, Some("/Users/x/proy")));
        assert!(existe(&r, Agente::Pi, U1, Some("/otra")), "por id en cualquier carpeta");
        assert!(!existe(&r, Agente::Pi, U2, Some("/Users/x/proy")));
        assert_eq!(detectar(&r, Agente::Pi, None, "/Users/x/proy", antes, None, &[], &[]).as_deref(), Some(U1));
        assert_eq!(recientes(&r, Agente::Pi, "/Users/x/proy", 5)[0].titulo, "planifica");
        std::fs::remove_dir_all(&h).ok();
    }

    /// OpenCode: su base de datos (sqlite3 de macOS, solo lectura). Una base de prueba con las dos tablas.
    #[test]
    fn opencode_por_su_base_de_datos() {
        let h = home("opencode");
        let r = Raices::con_home(&h);
        std::fs::create_dir_all(r.opencode_db.parent().unwrap()).unwrap();
        let ahora_ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis();
        let sql = format!(
            "create table session_v2 (id text, directory text, title text, parent_id text, time_updated integer, time_created integer);\
             create table session (id text, directory text, title text, parent_id text, time_updated integer, time_created integer);\
             insert into session_v2 values ('ses_d83e7a2d5ffeNRIP4IywtqYbCC', '/p/o''k', 'galgo | prueba', null, {ahora_ms}, {ahora_ms});\
             insert into session_v2 values ('ses_hija', '/p/o''k', 'sub', 'ses_d83e7a2d5ffeNRIP4IywtqYbCC', {ahora_ms}, {ahora_ms});\
             insert into session values ('ses_vieja', '/p/o''k', 'antes', null, 1000, 1000);"
        );
        let ok = std::process::Command::new("sqlite3").arg(&r.opencode_db).arg(&sql).status().map(|s| s.success()).unwrap_or(false);
        if !ok {
            eprintln!("sin sqlite3: se omite");
            return;
        }
        assert!(existe(&r, Agente::OpenCode, "ses_d83e7a2d5ffeNRIP4IywtqYbCC", None));
        assert!(existe(&r, Agente::OpenCode, "ses_vieja", None), "también en la tabla anterior");
        assert!(!existe(&r, Agente::OpenCode, "ses_otra", None));
        let rec = recientes(&r, Agente::OpenCode, "/p/o'k", 5);
        assert_eq!(rec.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), vec!["ses_d83e7a2d5ffeNRIP4IywtqYbCC", "ses_vieja"], "sin hijas, la más nueva primero");
        let desde = SystemTime::now() - Duration::from_secs(60);
        assert_eq!(detectar(&r, Agente::OpenCode, None, "/p/o'k", desde, None, &[], &[]).as_deref(), Some("ses_d83e7a2d5ffeNRIP4IywtqYbCC"));
        std::fs::remove_dir_all(&h).ok();
    }

    /// La línea de órdenes de un proceso, argumento por argumento (con espacios dentro).
    #[test]
    fn argv_exacto_de_un_proceso() {
        let mut hijo = std::process::Command::new("/bin/sleep").arg("30").spawn().unwrap();
        let pid = hijo.id() as i32;
        let mut argv = None;
        for _ in 0..50 {
            argv = argv_de_pid(pid);
            if argv.as_ref().is_some_and(|a| a.len() == 2) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(argv, Some(s(&["/bin/sleep", "30"])));
        assert!(inicio_de_pid(pid).is_some_and(|t| t <= SystemTime::now()));
        let _ = hijo.kill();
        let _ = hijo.wait();
    }
}
