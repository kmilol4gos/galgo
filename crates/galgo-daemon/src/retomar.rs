//! Retomar la sesión de un agente tras un reinicio del daemon: la orden de shell, si la terminal está libre y los ids que
//! galgo fija al lanzar. Qué sesión tiene cada agente y cómo se retoma está en `sesiones.rs`.


/// Una palabra para una línea de órdenes de shell (comillas simples, las internas escapadas): igual que al lanzar.
pub fn citar_sh(palabra: &str) -> String {
    format!("'{}'", palabra.replace('\'', "'\\''"))
}

/// La orden que se escribe en la shell: cada argumento citado, y un salto de línea para ejecutarla.
pub fn orden_de_shell(argv: &[String]) -> String {
    let citados: Vec<String> = argv.iter().map(|a| citar_sh(a)).collect();
    format!("{}\r", citados.join(" "))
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

/// La orden de PI sin su `--session-id` (lo que se guarda: al retomar se añade el id en uso).
pub fn sin_id_pi(argv: &[String]) -> Vec<String> {
    crate::sesiones::sin_sesion(crate::sesiones::Agente::Pi, argv)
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

/// OpenCode: el id de sesión se fija al arrancar con `--session <id>` (lo crea si no existe, y la retoma con la misma
/// orden). Un id válido empieza por `ses_` y solo lleva letras, cifras o guion bajo; si el comando ya trae uno, se usa.
pub fn sesion_opencode_valida(id: &str) -> bool {
    id.strip_prefix("ses_").is_some_and(|r| (1..=60).contains(&r.len()) && r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_id_de_sesion_es_un_uuid_estricto() {
        assert!(crate::sesiones::uuid_valido("0f8c3a1e-2b4d-4c5e-9a7f-1234567890ab"));
        assert!(!crate::sesiones::uuid_valido("0f8c3a1e-2b4d-4c5e-9a7f-1234567890a"), "un carácter menos");
        assert!(!crate::sesiones::uuid_valido("0f8c3a1e-2b4d-4c5e-9a7f-1234567890ab; rm -rf ~"), "nada de shell en el id");
        assert!(!crate::sesiones::uuid_valido("0f8c3a1e2b4d4c5e9a7f1234567890ab"), "sin guiones");
        assert!(!crate::sesiones::uuid_valido("'; touch x; '"));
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
    fn pi_lleva_su_id_desde_el_arranque_y_se_retoma_igual() {
        let (argv, id) = argv_con_id_pi(&["pi".to_string(), "--model".to_string(), "x".to_string()]);
        assert!(crate::sesiones::uuid_valido(&id), "UUID con forma de UUID: {id}");
        assert_eq!(argv.last().map(String::as_str), Some(id.as_str()));
        let (otro, mismo) = argv_con_id_pi(&argv);
        assert_eq!((otro.len(), mismo.as_str()), (argv.len(), id.as_str()), "no duplica el id");
        assert_eq!(crate::sesiones::orden_retomar(crate::sesiones::Agente::Pi, &sin_id_pi(&argv), &id, true).unwrap(), argv);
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
        assert!(crate::sesiones::uuid_valido(&id));
        assert_eq!(&argv[argv.len() - 2..], &["--session-id".to_string(), id.clone()]);
        let retomar = crate::sesiones::orden_retomar(crate::sesiones::Agente::Claude, &crate::sesiones::sin_sesion(crate::sesiones::Agente::Claude, &argv), &id, true).unwrap();
        assert!(!retomar.contains(&"--session-id".to_string()) && retomar.contains(&"--resume".to_string()));
    }
}
