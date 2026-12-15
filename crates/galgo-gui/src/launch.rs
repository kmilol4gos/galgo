//! Armado de procesos nuevos desde la GUI sin formulario: nombres libres y la petición `Spawn`.

use galgo_proto::Request;

/// Primer nombre libre a partir de `base`: `claude`, `claude-2`, `claude-3`… `taken` incluye los nombres en uso.
pub fn free_name(base: &str, taken: &[&str]) -> String {
    if !taken.contains(&base) {
        return base.to_string();
    }
    (2u32..)
        .map(|n| format!("{base}-{n}"))
        .find(|c| !taken.iter().any(|t| t == c))
        .unwrap_or_else(|| base.to_string())
}

/// Opción del desplegable de modelo que no pasa ningún modelo: el que trae el agente por defecto (M2).
pub const DEFAULT_MODEL: &str = "predeterminado";

/// Lo que se puede lanzar desde el lanzador: un agente conocido o un shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    Claude,
    Codex,
    Pi,
    OpenCode,
    Shell,
}

impl Agent {
    pub const ALL: [Agent; 5] = [Agent::Claude, Agent::Codex, Agent::Pi, Agent::OpenCode, Agent::Shell];

    /// Etiqueta del botón y base del nombre autogenerado.
    pub fn label(self) -> &'static str {
        match self {
            Agent::Claude => "claude",
            Agent::Codex => "codex",
            Agent::Pi => "pi",
            Agent::OpenCode => "opencode",
            Agent::Shell => "shell",
        }
    }

    /// Comando que ejecuta el panel. El shell es el del usuario.
    pub fn command(self, shell: &str) -> Vec<String> {
        match self {
            // Shell de login (`-l`), como Terminal o iTerm: carga el PATH del usuario (path_helper, brew shellenv, .zprofile).
            Agent::Shell => vec![shell.to_string(), "-l".to_string()],
            other => vec![other.label().to_string()],
        }
    }

    /// Modelos que se ofrecen en el lanzador. Vacío = el que trae el agente por defecto.
    pub fn models(self) -> &'static [&'static str] {
        match self {
            Agent::Claude => &["opus", "sonnet", "haiku", "fable"],
            Agent::Codex => &["gpt-5.6-terra", "gpt-5.5"],
            Agent::Pi | Agent::OpenCode | Agent::Shell => &[],
        }
    }

    /// Comando con el modelo elegido: `claude --model opus`, `codex -m gpt-5.6-terra`, `pi --model …`. Sin modelo, el
    /// de siempre. opencode no tiene flag de modelo en su comando principal (verificado con `opencode --help`): se
    /// lanza sin modelo aunque se pida uno (B6).
    pub fn command_with(self, shell: &str, model: Option<&str>) -> Vec<String> {
        let base = self.command(shell);
        match (model, self) {
            (Some(m), Agent::Claude) => vec![base[0].clone(), "--model".into(), m.into()],
            (Some(m), Agent::Codex) => vec![base[0].clone(), "-m".into(), m.into()],
            (Some(m), Agent::Pi) => vec![base[0].clone(), "--model".into(), m.into()],
            _ => base,
        }
    }
}

/// `Spawn` de un proceso en `cwd`, dentro del proyecto `workspace` si lo hay. Sin proyecto es una terminal suelta: el
/// daemon no le deduce un workspace del repo git (abrir una terminal en un repo no crea ni elige proyecto).
pub fn spawn_request(name: &str, cmd: Vec<String>, cwd: &str, workspace: Option<String>, rows: u16, cols: u16) -> Request {
    let suelto = workspace.is_none();
    Request::Spawn {
        name: name.to_string(),
        cmd,
        cwd: Some(cwd.to_string()),
        manager: None,
        inject: false,
        rows,
        cols,
        workspace,
        worktree: None,
        orquestador: false, propuesta: None, claude_argv: None,
        suelto,
    }
}

/// Un shell en `cwd`, dentro del workspace dado.
/// Un agente arrancado dentro de un shell: al salir el agente, queda el shell (la terminal sigue). `programa` tiene que
/// ser uno de los agentes conocidos (claude, opencode, pi): nunca texto libre. No se responde a ningún diálogo.
pub fn programa_en_shell(name: &str, shell: &str, cwd: &str, workspace: Option<String>, programa: &str, rows: u16, cols: u16) -> Request {
    let cmd = galgo_proto::orquestacion::en_shell(shell, programa);
    spawn_request(name, cmd, cwd, workspace, rows, cols)
}

/// Un comando cualquiera en un shell del panel, sin marcarlo como agente orquestado (PI, que no lleva MCP de galgo):
/// `shell -i -c "<argv citado>; exec shell -i"`. Al salir del programa queda el shell.
pub fn comando_en_shell(name: &str, shell: &str, cwd: &str, workspace: Option<String>, argv: &[String], rows: u16, cols: u16) -> Request {
    let orden: Vec<String> = argv.iter().map(|a| citar_sh(a)).collect();
    let cmd = galgo_proto::orquestacion::en_shell(shell, &orden.join(" "));
    spawn_request(name, cmd, cwd, workspace, rows, cols)
}

/// Una palabra para una línea de órdenes de shell: entre comillas simples, con las comillas internas escapadas.
pub fn citar_sh(palabra: &str) -> String {
    format!("'{}'", palabra.replace('\'', "'\\''"))
}

/// Claude en modo orquestador dentro de un shell: `shell -i -c "<argv citado>; exec shell -i"`. Al salir claude queda el
/// shell, y el panel vuelve a ser normal (el daemon lo ve cuando el agente deja de correr). `argv` ya trae los argumentos
/// de arranque (MCP, rol y hook), que aquí se citan uno a uno.
pub fn orquestado_en_shell(name: &str, shell: &str, cwd: &str, workspace: Option<String>, argv: &[String], rows: u16, cols: u16) -> Request {
    let orden: Vec<String> = argv.iter().map(|a| citar_sh(a)).collect();
    let cmd = galgo_proto::orquestacion::en_shell(shell, &orden.join(" "));
    let mut req = spawn_request(name, cmd, cwd, workspace, rows, cols);
    if let Request::Spawn { orquestador, claude_argv, .. } = &mut req {
        *orquestador = true;
        // Los argumentos de Claude (sin el shell): para retomar la sesión con los mismos tras un reinicio.
        *claude_argv = Some(argv.to_vec());
    }
    req
}

pub fn shell_request(name: &str, shell: &str, cwd: &str, workspace: Option<String>, rows: u16, cols: u16) -> Request {
    spawn_request(name, Agent::Shell.command(shell), cwd, workspace, rows, cols)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Los agentes en shell que lanza la GUI usan exactamente `en_shell` de galgo-proto: es el comando con el que el
    /// daemon prueba A1 (`el_shell_que_queda_tras_salir_el_agente_no_recibe_entregas`).
    #[test]
    fn los_agentes_en_shell_usan_el_comando_comun() {
        let argv = vec!["claude".to_string(), "--settings".into(), "{}".into()];
        let Request::Spawn { cmd, .. } = programa_en_shell("a", "/bin/zsh", "/tmp", None, "claude", 24, 80) else { panic!() };
        assert_eq!(cmd, galgo_proto::orquestacion::en_shell("/bin/zsh", "claude"));
        let Request::Spawn { cmd, .. } = orquestado_en_shell("a", "/bin/zsh", "/tmp", None, &argv, 24, 80) else { panic!() };
        assert_eq!(cmd, galgo_proto::orquestacion::en_shell("/bin/zsh", "'claude' '--settings' '{}'"));
        let Request::Spawn { cmd, .. } = comando_en_shell("a", "/bin/zsh", "/tmp", None, &argv, 24, 80) else { panic!() };
        assert_eq!(cmd, galgo_proto::orquestacion::en_shell("/bin/zsh", "'claude' '--settings' '{}'"));
    }

    #[test]
    fn programa_en_shell_deja_el_shell_al_salir() {
        let Request::Spawn { cmd, .. } = programa_en_shell("claude", "/bin/zsh", "/tmp", Some("p".into()), "claude", 24, 80) else { panic!("spawn") };
        assert_eq!(cmd, vec!["/bin/zsh", "-i", "-c", "claude; exec /bin/zsh -i"]);
    }

    /// Los argumentos de arranque llegan intactos al agente aunque traigan espacios, comillas y JSON: lo prueba el propio
    /// zsh, leyendo lo que recibe `printf` del comando armado.
    #[test]
    fn orquestado_en_shell_cita_los_argumentos_para_zsh_real() {
        let argv: Vec<String> = ["claude", "--settings", "{\"hooks\": \"it's a 'test'\"}", "--append-system-prompt", "ruta con espacios y $HOME `x`"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let Request::Spawn { cmd, orquestador, .. } = orquestado_en_shell("claude", "/bin/zsh", "/tmp", Some("p".into()), &argv, 24, 80) else { panic!("spawn") };
        assert!(orquestador, "el panel nace orquestado");
        assert_eq!(cmd[0], "/bin/zsh");
        // Un printf que imprime cada argumento en su propia línea, con el mismo citado que usa el comando real.
        let eco = format!("printf '%s\\n' {}", argv.iter().map(|a| citar_sh(a)).collect::<Vec<_>>().join(" "));
        let salida = std::process::Command::new("/bin/zsh").args(["-f", "-c", &eco]).output().unwrap();
        let recibido: Vec<String> = String::from_utf8_lossy(&salida.stdout).lines().map(str::to_string).collect();
        assert_eq!(recibido, argv, "cada argumento llega tal cual");
        // Y el comando de galgo es el que se ejecutaría: el argv citado dentro de `-c`.
        assert!(cmd[3].starts_with("'claude' '--settings' "), "{}", cmd[3]);
        assert!(cmd[3].ends_with("; exec /bin/zsh -i"));
    }

    #[test]
    fn modelo_elegido_va_en_el_comando() {
        assert_eq!(Agent::Claude.command_with("/bin/zsh", Some("opus")), vec!["claude", "--model", "opus"]);
        assert_eq!(Agent::Codex.command_with("/bin/zsh", Some("gpt-5.5")), vec!["codex", "-m", "gpt-5.5"]);
        assert_eq!(Agent::Claude.command_with("/bin/zsh", None), vec!["claude"]);
        assert!(Agent::Shell.models().is_empty());
        assert_eq!(Agent::Shell.command_with("/bin/zsh", Some("x")), vec!["/bin/zsh", "-l"]);
        // B6: opencode no acepta modelo en su comando principal; no se le pasa un flag inventado.
        assert_eq!(Agent::OpenCode.command_with("/bin/zsh", Some("x")), vec!["opencode"]);
    }

    #[test]
    fn nombres_libres_en_secuencia() {
        assert_eq!(free_name("shell", &[]), "shell");
        assert_eq!(free_name("shell", &["shell"]), "shell-2");
        assert_eq!(free_name("shell", &["shell", "shell-2"]), "shell-3");
        // Un hueco se reutiliza.
        assert_eq!(free_name("shell", &["shell", "shell-3"]), "shell-2");
    }

    #[test]
    fn shell_en_el_directorio_sin_workspace_explicito() {
        match shell_request("shell", "/bin/zsh", "/Users/x/proyecto", None, 40, 140) {
            Request::Spawn { name, cmd, cwd, workspace, manager, .. } => {
                assert_eq!(name, "shell");
                assert_eq!(cmd, vec!["/bin/zsh", "-l"]);
                assert_eq!(cwd.as_deref(), Some("/Users/x/proyecto"));
                assert_eq!(workspace, None);
                assert_eq!(manager, None);
            }
            other => panic!("{other:?}"),
        }
    }

    /// Cada agente lanza su comando; el shell usa el del usuario; el workspace se conserva.
    #[test]
    fn cada_agente_lanza_su_comando() {
        assert_eq!(Agent::Claude.command("/bin/zsh"), vec!["claude"]);
        assert_eq!(Agent::Codex.command("/bin/zsh"), vec!["codex"]);
        assert_eq!(Agent::Pi.command("/bin/zsh"), vec!["pi"]);
        assert_eq!(Agent::OpenCode.command("/bin/zsh"), vec!["opencode"]);
        assert_eq!(Agent::Shell.command("/bin/zsh"), vec!["/bin/zsh", "-l"], "el shell del panel es de login");
        match spawn_request("claude-2", Agent::Claude.command("/bin/zsh"), "/x", Some("repo/main".into()), 40, 140) {
            Request::Spawn { name, cmd, workspace, .. } => {
                assert_eq!(name, "claude-2");
                assert_eq!(cmd, vec!["claude"]);
                assert_eq!(workspace.as_deref(), Some("repo/main"));
            }
            other => panic!("{other:?}"),
        }
    }
}

/// Rol de un agente dentro de su workspace. El manager recibe los resultados de los demás; un worker o un revisor
/// trabaja para un manager; un agente libre no tiene relación con ninguno.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Manager,
    Worker,
    Reviewer,
    Libre,
}

impl Role {
    pub const ALL: [Role; 4] = [Role::Manager, Role::Worker, Role::Reviewer, Role::Libre];

    /// Nombre estable (se guarda en las preferencias y en `team.toml`).
    pub fn label(self) -> &'static str {
        match self {
            Role::Manager => "manager",
            Role::Worker => "worker",
            Role::Reviewer => "reviewer",
            Role::Libre => "libre",
        }
    }

    pub fn parse(text: &str) -> Option<Role> {
        Role::ALL.into_iter().find(|r| r.label() == text)
    }

    /// Un rol que trabaja para un manager (y por tanto necesita uno).
    pub fn needs_manager(self) -> bool {
        matches!(self, Role::Worker | Role::Reviewer)
    }
}

/// Dónde trabaja un agente: en la carpeta del workspace, o en un worktree propio con su rama.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Isolation {
    Shared,
    Worktree,
}

impl Isolation {
    pub const ALL: [Isolation; 2] = [Isolation::Shared, Isolation::Worktree];

    pub fn label(self) -> &'static str {
        match self {
            Isolation::Shared => "misma carpeta",
            Isolation::Worktree => "worktree propio",
        }
    }

    pub fn parse(text: &str) -> Option<Isolation> {
        match text {
            "shared" => Some(Isolation::Shared),
            "worktree" => Some(Isolation::Worktree),
            _ => None,
        }
    }
}

/// Nombre que puede dar un agente: letras, cifras, `-` y `_`, de 1 a 32 caracteres. Es también la rama del worktree.
pub fn valid_agent_name(name: &str) -> bool {
    (1..=32).contains(&name.chars().count()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Petición `Spawn` de un agente con rol y aislamiento: `manager` recibe sus resultados; con `worktree`, el daemon
/// crea la rama de ese nombre y arranca el panel dentro.
#[allow(clippy::too_many_arguments)]
pub fn agent_request(
    name: &str,
    cmd: Vec<String>,
    cwd: &str,
    workspace: Option<String>,
    manager: Option<String>,
    worktree: Option<String>,
    rows: u16,
    cols: u16,
) -> Request {
    Request::Spawn {
        name: name.to_string(),
        cmd,
        cwd: Some(cwd.to_string()),
        manager,
        inject: false,
        rows,
        cols,
        workspace,
        worktree,
        orquestador: false, propuesta: None, claude_argv: None,
        suelto: false,
    }
}

/// Equipo de dos desde la paleta: jefe (manager) y worker, ambos claude en modo orquestador. Los argumentos de arranque
/// (MCP, rol y hook) son los de la CLI (`galgo spawn --orquestador`), no una copia; el workspace es explícito, así que
/// delegan entre sí en cualquier carpeta (con o sin git).
#[allow(clippy::too_many_arguments)]
pub fn duo_request(
    name: &str,
    rol: &str,
    manager: Option<&str>,
    workspace: &str,
    cwd: &str,
    rows: u16,
    cols: u16,
    mcp: &str,
    sock: &str,
    galgo: &str,
) -> Result<Request, String> {
    let cmd = galgo_proto::orquestacion::argv(&["claude".to_string()], name, rol, mcp, sock, galgo)?;
    let argv_copia = cmd.clone();
    Ok(Request::Spawn {
        name: name.to_string(),
        cmd,
        cwd: Some(cwd.to_string()),
        manager: manager.map(str::to_string),
        inject: false,
        rows,
        cols,
        workspace: Some(workspace.to_string()),
        worktree: None,
        orquestador: true, propuesta: None, claude_argv: Some(argv_copia),
        suelto: false,
    })
}

#[cfg(test)]
mod agente_tests {
    use super::*;

    /// Equipo: el jefe no tiene manager, el worker sí; ambos en modo orquestador con su rol, en el workspace del equipo.
    #[test]
    fn el_equipo_usa_los_argumentos_del_orquestador_y_su_workspace() {
        let jefe = duo_request("jefe", "manager", None, "equipo", "/tmp/x", 40, 140, "/b/galgo-mcp", "/s.sock", "/b/galgo").unwrap();
        let Request::Spawn { cmd, manager, workspace, orquestador, .. } = jefe else { panic!("spawn") };
        assert!(orquestador && manager.is_none() && workspace.as_deref() == Some("equipo"));
        assert_eq!(cmd[0], "claude");
        assert!(cmd.iter().any(|a| a == "--settings") && cmd.iter().any(|a| a == "--mcp-config"), "{cmd:?}");
        let worker = duo_request("worker", "worker", Some("jefe"), "equipo", "/tmp/x", 40, 140, "/b/galgo-mcp", "/s.sock", "/b/galgo").unwrap();
        let Request::Spawn { manager, .. } = worker else { panic!("spawn") };
        assert_eq!(manager.as_deref(), Some("jefe"));
        assert!(duo_request("x", "jefe", None, "w", "/", 1, 1, "/m", "/s", "/g").is_err(), "rol inventado");
    }

    /// Rol y aislamiento: nombres estables que van y vuelven; un valor desconocido no entra.
    #[test]
    fn roles_y_aislamiento_con_nombres_estables() {
        for r in Role::ALL {
            assert_eq!(Role::parse(r.label()), Some(r));
        }
        assert_eq!(Role::parse("jefe"), None);
        assert!(Role::Worker.needs_manager() && Role::Reviewer.needs_manager());
        assert!(!Role::Manager.needs_manager() && !Role::Libre.needs_manager());
        assert_eq!(Isolation::parse("worktree"), Some(Isolation::Worktree));
        assert_eq!(Isolation::parse("root"), None);
    }

    /// Nombres de agente: solo letras, cifras, `-` y `_`; vacío o con espacios o símbolos, no.
    #[test]
    fn nombres_de_agente_acotados() {
        assert!(valid_agent_name("claude-manager_2"));
        assert!(!valid_agent_name(""));
        assert!(!valid_agent_name("con espacio"));
        assert!(!valid_agent_name("a;rm -rf"));
        assert!(!valid_agent_name(&"x".repeat(33)));
    }

    /// La petición lleva el manager y el worktree tal cual.
    #[test]
    fn la_peticion_lleva_manager_y_worktree() {
        let r = agent_request("rev", vec!["claude".into()], "/tmp/x", Some("ws".into()), Some("jefe".into()), Some("rev".into()), 40, 140);
        match r {
            Request::Spawn { name, manager, worktree, workspace, .. } => {
                assert_eq!(name, "rev");
                assert_eq!(manager.as_deref(), Some("jefe"));
                assert_eq!(worktree.as_deref(), Some("rev"));
                assert_eq!(workspace.as_deref(), Some("ws"));
            }
            other => panic!("{other:?}"),
        }
    }
}
