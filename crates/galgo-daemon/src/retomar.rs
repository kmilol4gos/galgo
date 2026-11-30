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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn la_terminal_solo_esta_libre_con_la_shell_en_primer_plano_y_la_linea_vacia() {
        assert!(terminal_libre(Some(10), Some(10), true));
        assert!(!terminal_libre(Some(11), Some(10), true), "algo corre en primer plano");
        assert!(!terminal_libre(Some(10), Some(10), false), "la persona está escribiendo");
        assert!(!terminal_libre(None, None, true), "sin pty no se sabe");
    }
}
