//! Retomar una sesión de Claude tras un reinicio del daemon. Nada se lanza solo: la persona lo pide desde la GUI, y la
//! orden se escribe en la shell del panel solo si la terminal está libre. Aquí viven las validaciones y la orden.

use std::path::{Path, PathBuf};

/// Un id de sesión de Claude es un UUID (8-4-4-4-12 hexadecimales). Cualquier otra cosa se rechaza antes de que llegue a
/// una orden de shell.
pub fn sesion_valida(id: &str) -> bool {
    let partes: Vec<&str> = id.split('-').collect();
    let medidas = [8usize, 4, 4, 4, 12];
    partes.len() == 5 && partes.iter().zip(medidas).all(|(p, n)| p.len() == n && p.chars().all(|c| c.is_ascii_hexdigit()))
}

/// Los argumentos de un Claude retomado: los mismos que tenía, con `--resume <id>` tras el programa. Solo para `claude`.
pub fn argv_retomar(argv: &[String], session_id: &str) -> Result<Vec<String>, String> {
    let programa = argv.first().ok_or("no hay argumentos de Claude guardados")?;
    if programa.rsplit('/').next() != Some("claude") {
        return Err("solo se retoman sesiones de Claude".into());
    }
    if !sesion_valida(session_id) {
        return Err(format!("el id de sesión no es válido: {session_id:?}"));
    }
    let mut out = vec![programa.clone(), "--resume".to_string(), session_id.to_string()];
    out.extend(argv[1..].iter().cloned());
    Ok(out)
}

/// Una palabra para una línea de órdenes de shell (comillas simples, las internas escapadas): igual que al lanzar.
pub fn citar_sh(palabra: &str) -> String {
    format!("'{}'", palabra.replace('\'', "'\\''"))
}

/// La orden que se escribe en la shell: cada argumento citado, y un salto de línea para ejecutarla.
pub fn orden_de_shell(argv: &[String]) -> String {
    let citados: Vec<String> = argv.iter().map(|a| citar_sh(a)).collect();
    format!("{}\r", citados.join(" "))
}

/// Carpeta de configuración de Claude (solo se lee, para ver si la sesión existe): `CLAUDE_CONFIG_DIR` o `~/.claude`.
pub fn carpeta_de_claude() -> Option<PathBuf> {
    std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".claude")))
}

/// La sesión existe si su transcripción está en alguna carpeta de proyectos (`projects/<proyecto>/<id>.jsonl`). No se
/// escribe nada; el nombre de la carpeta del proyecto no importa, así que no depende de cómo lo codifique Claude.
pub fn sesion_existe(config: &Path, session_id: &str) -> bool {
    if !sesion_valida(session_id) {
        return false;
    }
    let Ok(proyectos) = std::fs::read_dir(config.join("projects")) else { return false };
    let archivo = format!("{session_id}.jsonl");
    proyectos.flatten().any(|d| d.path().join(&archivo).is_file())
}

/// La terminal está libre si su proceso en primer plano es la propia shell y la línea de escritura está vacía. Si hay
/// algo corriendo o la persona está escribiendo, no se escribe nada.
pub fn terminal_libre(fg: Option<i32>, pid_shell: Option<u32>, linea_libre: bool) -> bool {
    linea_libre && pid_shell.is_some_and(|p| fg == Some(p as i32))
}

/// Un id de sesión nuevo para PI (UUID v4) leído del azar del sistema. Sin dependencias: 16 bytes de /dev/urandom.
pub fn uuid_nuevo() -> String {
    let mut b = [0u8; 16];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        use std::io::Read;
        let _ = f.read_exact(&mut b);
    }
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// Nombre del programa de un comando (sin ruta).
pub fn programa_base(argv: &[String]) -> &str {
    argv.first().map(|p| p.rsplit('/').next().unwrap_or("")).unwrap_or("")
}

/// PI: el comando lleva `--session-id <id>`, así se conoce la sesión desde el arranque y se retoma con la misma orden.
/// Si ya lo trae, se usa su id; si no, se añade uno nuevo. Devuelve el comando y el id.
pub fn argv_con_id_pi(argv: &[String]) -> (Vec<String>, String) {
    if let Some(i) = argv.iter().position(|a| a == "--session-id") {
        if let Some(id) = argv.get(i + 1) {
            return (argv.to_vec(), id.clone());
        }
    }
    let id = uuid_nuevo();
    let mut out = argv.to_vec();
    out.extend(["--session-id".to_string(), id.clone()]);
    (out, id)
}

/// Claude creado por un agente: `--session-id <id>` fija su sesión desde el arranque, así el panel vuelve retomable tras
/// reiniciar aunque Claude no haya llegado a avisar con un hook (sin sesión ni tareas, el panel se perdía). Lo que se
/// guarda para retomar es el comando sin la opción: `--resume` y `--session-id` juntos no los acepta Claude.
pub fn argv_con_id_claude(argv: &[String]) -> (Vec<String>, String) {
    let id = uuid_nuevo();
    let mut out = argv.to_vec();
    out.extend(["--session-id".to_string(), id.clone()]);
    (out, id)
}

/// Carpeta de las sesiones de PI para un directorio: `~/.pi/agent/sessions/--ruta-con-guiones--`.
pub fn carpeta_sesiones_pi(home: &Path, cwd: &str) -> PathBuf {
    let codificada = cwd.trim_start_matches('/').replace('/', "-");
    home.join(".pi").join("agent").join("sessions").join(format!("--{codificada}--"))
}

/// La sesión de PI existe si hay algún archivo de esa carpeta cuyo nombre lleva el id.
pub fn sesion_pi_existe(home: &Path, cwd: &str, id: &str) -> bool {
    let Ok(archivos) = std::fs::read_dir(carpeta_sesiones_pi(home, cwd)) else { return false };
    archivos.flatten().any(|a| a.file_name().to_string_lossy().contains(id))
}

/// Argumentos para retomar una sesión según el agente. Claude: `--resume <id>`. PI: el mismo comando (ya lleva su id).
/// OpenCode: `--session <id>` en lugar de cualquier `--session`/`-s` previo.
pub fn argv_retomar_agente(agente: &str, argv: &[String], id: &str) -> Result<Vec<String>, String> {
    match agente {
        "claude" => argv_retomar(argv, id),
        "pi" => {
            if programa_base(argv) != "pi" {
                return Err("solo se retoman sesiones de PI".into());
            }
            Ok(argv.to_vec())
        }
        "opencode" => {
            if programa_base(argv) != "opencode" {
                return Err("solo se retoman sesiones de OpenCode".into());
            }
            let mut out = Vec::new();
            let mut i = 0;
            while i < argv.len() {
                if argv[i] == "--session" || argv[i] == "-s" {
                    i += 2;
                    continue;
                }
                out.push(argv[i].clone());
                i += 1;
            }
            out.extend(["--session".to_string(), id.to_string()]);
            Ok(out)
        }
        otro => Err(format!("agente desconocido: {otro}")),
    }
}

/// OpenCode: el id de sesión se fija al arrancar con `--session <id>` (lo crea si no existe, y la retoma con la misma
/// orden). Un id válido empieza por `ses_` y solo lleva letras, cifras o guion bajo; si el comando ya trae uno, se usa.
pub fn sesion_opencode_valida(id: &str) -> bool {
    id.strip_prefix("ses_").is_some_and(|r| (1..=60).contains(&r.len()) && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

pub fn argv_con_id_opencode(argv: &[String]) -> (Vec<String>, String) {
    for flag in ["--session", "-s"] {
        if let Some(i) = argv.iter().position(|a| a == flag) {
            if let Some(id) = argv.get(i + 1).filter(|id| sesion_opencode_valida(id)) {
                return (argv.to_vec(), id.clone());
            }
        }
    }
    // 26 caracteres hexadecimales de un UUID nuevo: `ses_` + alfanumérico, el formato que OpenCode acepta.
    let id = format!("ses_{}", uuid_nuevo().replace('-', "")[..26].to_string());
    let mut out = argv.to_vec();
    out.extend(["--session".to_string(), id.clone()]);
    (out, id)
}

/// Sesiones de OpenCode de un directorio, por su CLI (solo lectura), con su id. Vacío si el CLI no responde.
pub fn sesiones_opencode(cwd: &str) -> Vec<String> {
    let salida = std::process::Command::new("opencode")
        .args(["session", "list", "--format", "json", "--standalone"])
        .current_dir(cwd)
        .output();
    let Ok(salida) = salida else { return Vec::new() };
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&salida.stdout) else { return Vec::new() };
    json.as_array().map(|a| a.iter().filter_map(|s| s["id"].as_str().map(str::to_string)).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opencode_recibe_un_id_ses_fijo_que_acepta_su_cli() {
        let (argv, id) = argv_con_id_opencode(&["opencode".to_string(), "--log-level".to_string(), "info".to_string()]);
        assert!(sesion_opencode_valida(&id), "{id}");
        assert_eq!(argv, vec!["opencode", "--log-level", "info", "--session", id.as_str()]);
        let (otro, mismo) = argv_con_id_opencode(&argv);
        assert_eq!(mismo, id, "si ya lleva id, se conserva");
        assert_eq!(otro, argv);
        assert!(!sesion_opencode_valida("abc123"), "sin prefijo ses_ no lo acepta");
        assert!(!sesion_opencode_valida("ses_"), "vacío");
        assert!(!sesion_opencode_valida("ses_a; rm -rf ~"), "nada de shell en el id");
    }

    #[test]
    fn el_id_de_sesion_es_un_uuid_estricto() {
        assert!(sesion_valida("0f8c3a1e-2b4d-4c5e-9a7f-1234567890ab"));
        assert!(!sesion_valida("0f8c3a1e-2b4d-4c5e-9a7f-1234567890a"), "un carácter menos");
        assert!(!sesion_valida("0f8c3a1e-2b4d-4c5e-9a7f-1234567890ab; rm -rf ~"), "nada de shell en el id");
        assert!(!sesion_valida("0f8c3a1e2b4d4c5e9a7f1234567890ab"), "sin guiones");
        assert!(!sesion_valida("'; touch x; '"));
    }

    #[test]
    fn los_argumentos_son_los_mismos_con_resume_tras_el_programa() {
        let argv: Vec<String> = ["claude", "--settings", "{\"a\": 1}", "--append-system-prompt", "instr"].iter().map(|s| s.to_string()).collect();
        let r = argv_retomar(&argv, "0f8c3a1e-2b4d-4c5e-9a7f-1234567890ab").unwrap();
        assert_eq!(&r[..3], &["claude", "--resume", "0f8c3a1e-2b4d-4c5e-9a7f-1234567890ab"]);
        assert_eq!(&r[3..], &argv[1..], "el resto, intacto");
        let otro: Vec<String> = vec!["/bin/zsh".into(), "-i".into()];
        assert!(argv_retomar(&otro, "0f8c3a1e-2b4d-4c5e-9a7f-1234567890ab").is_err(), "solo claude");
        assert!(argv_retomar(&argv, "no-es-un-id").is_err());
    }

    /// La orden que escribe la shell lleva cada argumento tal cual: lo prueba el zsh real leyendo lo que recibe.
    #[test]
    fn la_orden_cita_los_argumentos_para_zsh_real() {
        let argv: Vec<String> = ["claude", "--settings", "{\"hooks\": \"it's 'x' $HOME\"}", "ruta con espacios"].iter().map(|s| s.to_string()).collect();
        let orden = orden_de_shell(&argv);
        let eco = format!("printf '%s\\n' {}", orden.trim_end_matches('\r'));
        let salida = std::process::Command::new("/bin/zsh").args(["-f", "-c", &eco]).output().unwrap();
        let recibido: Vec<String> = String::from_utf8_lossy(&salida.stdout).lines().map(str::to_string).collect();
        assert_eq!(recibido, argv);
    }

    #[test]
    fn la_sesion_existe_solo_si_su_transcripcion_esta() {
        let dir = std::env::temp_dir().join(format!("galgo-retomar-{}", std::process::id()));
        let id = "0f8c3a1e-2b4d-4c5e-9a7f-1234567890ab";
        std::fs::create_dir_all(dir.join("projects").join("cualquiera")).unwrap();
        assert!(!sesion_existe(&dir, id), "sin archivo, no existe");
        std::fs::write(dir.join("projects").join("cualquiera").join(format!("{id}.jsonl")), b"{}").unwrap();
        assert!(sesion_existe(&dir, id));
        assert!(!sesion_existe(&dir, "0f8c3a1e-2b4d-4c5e-9a7f-000000000000"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn pi_lleva_su_id_desde_el_arranque_y_se_retoma_igual() {
        let (argv, id) = argv_con_id_pi(&["pi".to_string(), "--model".to_string(), "x".to_string()]);
        assert!(sesion_valida(&id), "UUID con forma de UUID: {id}");
        assert_eq!(argv.last().map(String::as_str), Some(id.as_str()));
        let (otro, mismo) = argv_con_id_pi(&argv);
        assert_eq!((otro.len(), mismo.as_str()), (argv.len(), id.as_str()), "no duplica el id");
        assert_eq!(argv_retomar_agente("pi", &argv, &id).unwrap(), argv);
    }

    #[test]
    fn opencode_retoma_con_session_y_cambia_el_previo() {
        let argv: Vec<String> = ["opencode", "--session", "ses_viejo", "--log-level", "info"].iter().map(|s| s.to_string()).collect();
        let r = argv_retomar_agente("opencode", &argv, "ses_nuevo").unwrap();
        assert_eq!(r, vec!["opencode", "--log-level", "info", "--session", "ses_nuevo"]);
        assert!(argv_retomar_agente("opencode", &["pi".to_string()], "x").is_err());
    }

    #[test]
    fn la_sesion_de_pi_se_busca_en_la_carpeta_de_su_cwd() {
        let home = std::env::temp_dir().join(format!("galgo-pi-{}", std::process::id()));
        let id = "0f8c3a1e-2b4d-4c5e-9a7f-1234567890ab";
        let carpeta = carpeta_sesiones_pi(&home, "/Users/x/proy");
        assert_eq!(carpeta.file_name().unwrap().to_string_lossy(), "--Users-x-proy--");
        std::fs::create_dir_all(&carpeta).unwrap();
        assert!(!sesion_pi_existe(&home, "/Users/x/proy", id));
        std::fs::write(carpeta.join(format!("2026-12-01_{id}.jsonl")), b"{}").unwrap();
        assert!(sesion_pi_existe(&home, "/Users/x/proy", id));
        assert!(!sesion_pi_existe(&home, "/Users/otro", id), "otra carpeta no cuenta");
        std::fs::remove_dir_all(&home).ok();
    }

    #[test]
    fn la_terminal_solo_esta_libre_con_la_shell_en_primer_plano_y_la_linea_vacia() {
        assert!(terminal_libre(Some(10), Some(10), true));
        assert!(!terminal_libre(Some(11), Some(10), true), "algo corre en primer plano");
        assert!(!terminal_libre(Some(10), Some(10), false), "la persona está escribiendo");
        assert!(!terminal_libre(None, None, true), "sin pty no se sabe");
    }

    /// El Claude creado lleva su sesión fijada; lo guardado para retomar no repite la opción.
    #[test]
    fn claude_creado_fija_su_sesion() {
        let base = vec!["claude".to_string(), "--settings".to_string(), "{}".to_string()];
        let (argv, id) = argv_con_id_claude(&base);
        assert!(sesion_valida(&id));
        assert_eq!(&argv[argv.len() - 2..], &["--session-id".to_string(), id.clone()]);
        let retomar = argv_retomar(&base, &id).unwrap();
        assert!(!retomar.contains(&"--session-id".to_string()) && retomar.contains(&"--resume".to_string()));
    }
}
