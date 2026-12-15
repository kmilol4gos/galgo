//! galgo: CLI para controlar paneles y agentes a través del daemon.

mod claude;
mod codex;
mod env;
mod opencode;
mod pi;
mod skill;
mod statusline;
mod tema;
mod usage_cmd;

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use galgo_proto::{client::request, socket_path, Message, PaneInfo, Request, Status};
use serde_json::Value;
use std::os::unix::net::UnixStream;

#[derive(Parser)]
#[command(name = "galgo", version, about = "Controla paneles y agentes")]
struct Cli {
    /// Imprime la respuesta en JSON.
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum ServicioCmd {
    /// Escribe ~/Library/LaunchAgents/dev.galgo.daemon.plist y lo carga. No detiene un daemon que ya corra.
    Instalar,
    /// Descarga el servicio y borra su plist.
    Desinstalar,
    /// Si está instalado, cargado y si el daemon responde.
    Estado,
}

#[derive(Subcommand)]
enum TemaCmd {
    /// Convierte un tema de Ghostty, iTerm2 (.itermcolors) o Alacritty (.toml/.yml) en un tema de galgo
    /// (~/.galgo/temas/<id>.toml). Miles de temas en https://iterm2colorschemes.com (descarga el de tu terminal).
    Importar {
        /// Archivo del tema.
        archivo: std::path::PathBuf,
        /// Nombre visible (y de él, el id del archivo). Por defecto, el nombre del archivo.
        #[arg(long)]
        nombre: Option<String>,
        /// Sobrescribe un tema con el mismo id.
        #[arg(long)]
        forzar: bool,
    },
}

#[derive(Subcommand)]
enum Cmd {
    /// Crea un panel que ejecuta un comando: galgo spawn nombre -- claude
    Spawn {
        name: String,
        /// Panel que recibe el resultado de este.
        #[arg(long)]
        manager: Option<String>,
        /// Escribe en este panel los resultados de sus subtareas, pegados y con Enter, solo cuando el panel tiene hooks de
        /// agente, está libre y su prompt está visible. Sin hooks (un shell o un agente sin instalar) no recibe nada: los
        /// resultados quedan en `galgo inbox`. Tras 5 resultados automáticos seguidos, los siguientes esperan a una persona.
        #[arg(long)]
        inject: bool,
        #[arg(long)]
        cwd: Option<String>,
        /// Workspace del panel, p. ej. "inventia/cotizacion". Si falta, se deduce del repo git de --cwd.
        #[arg(long)]
        workspace: Option<String>,
        /// Crea una rama nueva con su propio worktree git (en ~/.galgo/worktrees/<repo>/<rama>) y arranca el panel ahí.
        #[arg(long)]
        worktree: Option<String>,
        /// Modo orquestador (claude, codex y opencode): el agente trae el MCP de galgo y sus instrucciones de rol. No toca
        /// su configuración: los argumentos van en la línea de arranque.
        #[arg(long)]
        orquestador: bool,
        /// Rol en el equipo, con --orquestador: manager, worker, reviewer o libre.
        #[arg(long, default_value = "libre")]
        rol: String,
        #[arg(last = true, required = true)]
        cmd: Vec<String>,
    },
    /// Lista paneles. Marca los que tienen entregas sin confirmar.
    /// Lista paneles agrupados por workspace. Con --workspace, solo los de ese workspace.
    Ls {
        #[arg(long)]
        workspace: Option<String>,
    },
    /// Escribe texto en un panel.
    Send {
        pane: String,
        text: String,
        #[arg(long)]
        no_enter: bool,
    },
    /// Lee la pantalla de un panel.
    Read { pane: String },
    /// Fija el estado del panel (lo usan los hooks de los agentes).
    Status {
        status: Status,
        #[arg(long, env = "GALGO_PANE")]
        pane: String,
    },
    /// Reporta el resultado y lo entrega al manager.
    Done {
        #[arg(long)]
        summary: String,
        #[arg(long)]
        failed: bool,
        #[arg(long, env = "GALGO_PANE")]
        pane: String,
    },
    /// Espera a que otro panel termine. Devuelve su resultado.
    Wait {
        target: String,
        #[arg(long, env = "GALGO_PANE")]
        pane: String,
        #[arg(long, default_value_t = 600)]
        timeout: u64,
    },
    /// Mensajes pendientes de confirmar.
    Inbox {
        #[arg(long, env = "GALGO_PANE")]
        pane: String,
    },
    /// Confirma un mensaje.
    Ack {
        msg: u64,
        #[arg(long, env = "GALGO_PANE")]
        pane: String,
    },
    /// Termina el proceso de un panel.
    Kill {
        pane: String,
        /// Quita además el panel de la lista.
        #[arg(long)]
        remove: bool,
        /// Con --remove: descarta los resultados sin confirmar que no tienen manager (se pierden).
        #[arg(long)]
        descartar: bool,
    },
    /// Detiene el daemon.
    Stop,
    /// El daemon como servicio de launchd (macOS): cerrar la app no lo para. `instalar` escribe el plist y lo carga.
    Servicio {
        #[command(subcommand)]
        accion: ServicioCmd,
    },
    /// Temas de galgo: `galgo tema importar <archivo>`.
    Tema {
        #[command(subcommand)]
        accion: TemaCmd,
    },
    /// Qué agentes están instalados según el PATH del daemon.
    Programas,
    /// Iteración automática de los proyectos (vuelta N/tope, en pausa, jefe, turno). Con `seguir` o `parar`, la persona
    /// reanuda o detiene la iteración de un proyecto (parar cancela sus tareas abiertas; no cierra paneles).
    Vueltas {
        /// `seguir` o `parar`. Sin acción, lista.
        accion: Option<String>,
        /// Proyecto (workspace). Sin él, el proyecto sin nombre.
        #[arg(long)]
        workspace: Option<String>,
    },
    /// Lo invoca el agente en cada evento (lee el JSON del evento por stdin). No imprime nada.
    Hook { agent: claude::Agent },
    /// (Interno, lo usan las funciones claude/pi/opencode del panel.) Imprime, una por línea, la línea de arranque de un
    /// agente con la integración de galgo (MCP, rol libre, hooks).
    #[command(hide = true)]
    Envolver {
        prog: String,
        #[arg(allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// (Interno.) Marca el panel como orquestado (`on`) mientras corre un agente que se arrancó a mano, y lo quita (`off`).
    #[command(hide = true)]
    PanelAgente { activo: String },
    /// Statusline de Claude con métricas y comando previo encadenado.
    Statusline {
        agent: claude::Agent,
        #[arg(long)]
        backup: Option<std::path::PathBuf>,
    },
    /// Variables de entorno (.env) sin abrir un IDE; los valores no pasan por el daemon.
    Env {
        #[command(subcommand)]
        action: env::EnvCmd,
    },
    /// Instala, desinstala o consulta la skill de un agente.
    Skill {
        #[command(subcommand)]
        action: skill::SkillCmd,
    },
    /// Instala o quita los hooks de un agente.
    Hooks {
        #[command(subcommand)]
        action: claude::HooksCmd,
    },
    /// Uso vivo de los paneles (tokens, contexto, coste) y cuotas por agente.
    Usage(usage_cmd::UsageArgs),
    /// Delega una tarea a otro agente del workspace. Remitente: este panel (GALGO_PANE).
    Delegate {
        /// Panel destinatario: id o nombre.
        to: String,
        /// Texto de la tarea (varias palabras valen).
        #[arg(required = true, num_args = 1..)]
        task: Vec<String>,
        /// Contexto adicional que acompaña a la tarea.
        #[arg(long)]
        context: Option<String>,
    },
    /// Pregunta a otro agente del proyecto (sin escribir en su terminal). Devuelve «pendiente»; la respuesta llega como mensaje.
    Ask {
        /// Agente destinatario: id o nombre.
        to: String,
        #[arg(required = true, num_args = 1..)]
        texto: Vec<String>,
    },
    /// Responde a una pregunta que te hicieron (solo quien la recibió).
    Reply {
        /// Id de la pregunta.
        id: u64,
        #[arg(required = true, num_args = 1..)]
        texto: Vec<String>,
    },
    /// Espera, para el hook `asyncRewake` de Claude, lo siguiente de este panel. Si llega algo lo escribe en el canal de
    /// error y sale con código 2 (Claude despierta); si vence el plazo sale con 0 sin escribir nada.
    #[command(hide = true)]
    EsperarEntrega,
    /// Escribe a un agente del proyecto, o a «todos».
    Message {
        /// Agente destinatario: id o nombre, o «todos».
        to: String,
        #[arg(required = true, num_args = 1..)]
        texto: Vec<String>,
    },
    /// Tareas delegadas en las que participa este panel (o todas, con --all).
    Tasks {
        #[arg(long)]
        all: bool,
        #[arg(long, env = "GALGO_PANE")]
        pane: Option<String>,
    },
    /// Crea ahora un agente en tu proyecto, sin pedir permiso. Con --programa, --modelo y --papel se usa lo que pidió la persona.
    Crear {
        nombre: String,
        #[arg(long, default_value = "claude")]
        programa: String,
        #[arg(long)]
        modelo: Option<String>,
        #[arg(long, default_value = "agente creado por ti")]
        papel: String,
        #[arg(long)]
        instrucciones: Option<String>,
    },
    /// Terminales de un agente (como herdr): abrir una shell normal en tu proyecto, escribir, leer y cerrarla. Solo las que
    /// abriste tú. Para PI y cualquier agente con bash; los agentes de galgo con MCP usan galgo_terminal_*.
    Terminal {
        #[command(subcommand)]
        action: TerminalCmd,
    },
    /// Plazo vencido de una tarea o pregunta que pediste: reintentarla (vuelve a entregarse) o cancelarla.
    Plazo {
        /// `tarea` o `pregunta`.
        kind: String,
        id: u64,
        /// `reintentar` o `cancelar`.
        accion: String,
    },
    /// Cierra una tarea que te delegaron: el resultado vuelve a quien te la pidió.
    Task {
        #[command(subcommand)]
        action: TaskCmd,
    },
    /// Título de la tarea del panel: lo muestra la barra lateral. Sin texto lo borra.
    Title {
        #[arg(default_value = "")]
        text: String,
        #[arg(long, env = "GALGO_PANE")]
        pane: String,
    },
    /// Mueve un panel a otro proyecto (workspace con nombre). Un agente orquestado no cambia de proyecto.
    Mover {
        /// Panel que se mueve (nombre o número).
        pane: String,
        /// Proyecto de destino.
        proyecto: String,
    },
    /// Worktree de tarea de un panel (creado con `spawn --worktree`): ver cambios, fusionarlo o descartarlo.
    Worktree {
        #[command(subcommand)]
        action: WorktreeCmd,
    },
}

#[derive(Subcommand)]
enum TerminalCmd {
    /// Abre una terminal normal (no un agente) en el proyecto. Imprime su id.
    Abrir {
        #[arg(long)]
        cwd: Option<String>,
        /// Un comando que correr al abrir (la shell queda después).
        #[arg(long)]
        comando: Option<String>,
        #[arg(long)]
        etiqueta: Option<String>,
    },
    /// Escribe texto en la terminal y pulsa Enter. Solo con la shell libre.
    Ejecutar {
        id: u32,
        #[arg(required = true, num_args = 1..)]
        texto: Vec<String>,
    },
    /// Pulsa teclas con nombre: enter, esc, tab, backspace, space, ctrl+c, ctrl+d, ctrl+z, ctrl+l, up, down, left, right.
    Teclas {
        id: u32,
        #[arg(required = true, num_args = 1..)]
        teclas: Vec<String>,
    },
    /// Lee lo que muestra la terminal (delimitado como dato).
    Leer {
        id: u32,
        #[arg(long)]
        lineas: Option<usize>,
        #[arg(long)]
        reciente: bool,
    },
    /// Espera en la terminal a que aparezca un texto (o una expresión regular con `--regex`). Sin texto, espera a que la
    /// shell vuelva a estar libre (el prompt). `--timeout` en segundos (30 por defecto, 120 como máximo).
    Esperar {
        id: u32,
        texto: Vec<String>,
        #[arg(long)]
        regex: bool,
        #[arg(long)]
        timeout: Option<u64>,
    },
    /// Lista las terminales que abriste.
    Listar,
    /// Cierra una terminal que abriste.
    Cerrar { id: u32 },
}

#[derive(Subcommand)]
enum TaskCmd {
    /// Termina la tarea `id` con su resumen. `--fail` la marca como fallida.
    Done {
        id: u64,
        #[arg(required = true, num_args = 1..)]
        summary: Vec<String>,
        #[arg(long)]
        fail: bool,
    },
}

#[derive(Subcommand)]
enum WorktreeCmd {
    /// Cambios del worktree frente a la base de su tarea.
    Diff { pane: String },
    /// Fusiona la rama de la tarea en el repo principal y borra worktree y rama. Pide --yes.
    Accept {
        pane: String,
        #[arg(long)]
        yes: bool,
    },
    /// Borra el worktree y su rama sin fusionar. Pide --yes.
    Discard {
        pane: String,
        #[arg(long)]
        yes: bool,
    },
}

fn main() {
    if let Err(e) = run() {
        eprintln!("galgo: {e:#}");
        std::process::exit(1);
    }
}

/// Argumentos de arranque en modo orquestador: el `galgo-mcp` junto a este ejecutable y el socket del daemon.
fn orquestacion_argv(cmd: &[String], name: &str, rol: &str) -> Result<Vec<String>> {
    let exe = std::env::current_exe()?;
    let mcp = exe.parent().map(|d| d.join("galgo-mcp")).unwrap_or_else(|| "galgo-mcp".into());
    let sock = galgo_proto::socket_path();
    let galgo = exe.to_string_lossy().into_owned();
    // OpenCode necesita su directorio de configuración efímero, bajo el de galgo (ver galgo-proto/src/opencode.rs).
    if cmd.first().and_then(|c| std::path::Path::new(c).file_name()).is_some_and(|n| n == "opencode") {
        let runtime = sock.parent().unwrap_or(std::path::Path::new(".")).join("opencode");
        let user = galgo_proto::opencode::config_del_usuario().ok_or_else(|| anyhow::anyhow!("no encuentro el directorio de configuración de OpenCode (HOME)"))?;
        return galgo_proto::orquestacion::argv_opencode(cmd, name, rol, None, &mcp.to_string_lossy(), &sock.to_string_lossy(), &galgo, &runtime, &user).map_err(|e| anyhow::anyhow!(e));
    }
    galgo_proto::orquestacion::argv(cmd, name, rol, &mcp.to_string_lossy(), &sock.to_string_lossy(), &galgo).map_err(|e| anyhow::anyhow!(e))
}

/// `galgo servicio …`: el daemon fuera de la app (ver galgo_proto::servicio).
fn servicio(accion: &ServicioCmd) -> Result<()> {
    use galgo_proto::servicio;
    match accion {
        ServicioCmd::Instalar => {
            let galgod = galgo_proto::client::ruta_galgod(&std::env::current_exe()?);
            let socket = socket_path();
            let log = socket.parent().unwrap_or(std::path::Path::new(".")).join("galgod.log");
            // Lo que el daemon necesita de la shell: sin el PATH de la persona, los agentes no se encuentran. El socket va
            // siempre (absoluto): así el servicio sirve justo ese socket y `connect` sabe cuándo arrancarlo.
            let socket = if socket.is_absolute() { socket } else { std::env::current_dir()?.join(socket) };
            let mut env: Vec<(String, String)> = vec![("GALGO_SOCKET".into(), socket.to_string_lossy().into_owned())];
            // El PATH, el de la shell de inicio: quien instala puede ser la app abierta desde el Finder (PATH mínimo).
            if let Some(p) = servicio::path_de_login().or_else(|| std::env::var("PATH").ok()) {
                env.push(("PATH".into(), p));
            }
            for k in ["HOME", "LANG", "SHELL", "USER", "CLAUDE_CONFIG_DIR", "ZDOTDIR"] {
                if let Ok(v) = std::env::var(k) {
                    env.push((k.into(), v));
                }
            }
            let en_marcha_sin_servicio = UnixStream::connect(&socket).is_ok() && servicio::pid_del_servicio().is_none();
            let (ruta, hecho) = servicio::instalar(&galgod, &log, &env).map_err(|e| anyhow::anyhow!(e))?;
            match hecho {
                servicio::Instalado::SinCambios => println!("el servicio ya estaba instalado: {}", ruta.display()),
                servicio::Instalado::Cargado => println!("servicio instalado: {}", ruta.display()),
                servicio::Instalado::AlProximoArranque => println!("servicio actualizado: {} (el daemon sigue en marcha; lo nuevo manda en su próximo arranque)", ruta.display()),
            }
            if en_marcha_sin_servicio {
                println!("aviso: el daemon en marcha lo lanzó la app (sin servicio) y sigue hasta que se pare; no se toca. Tras `galgo stop` o al iniciar sesión, lo arranca el servicio (los agentes que estaban trabajando vuelven solos).");
            } else if !galgo_proto::client::conectable() {
                println!("el servicio arrancará con el siguiente uso de galgo");
            }
            Ok(())
        }
        ServicioCmd::Desinstalar => {
            if servicio::desinstalar().map_err(|e| anyhow::anyhow!(e))? {
                println!("servicio desinstalado; su daemon sigue en marcha con sus paneles y se descarga al pararlo (galgo stop)");
            } else {
                println!("servicio desinstalado");
            }
            Ok(())
        }
        ServicioCmd::Estado => {
            println!("etiqueta:   {}", servicio::etiqueta());
            println!("plist:      {} ({})", servicio::ruta_plist().display(), if servicio::instalado() { "instalado" } else { "no instalado" });
            println!("launchd:    {}", if servicio::cargado() { "cargado" } else { "no cargado" });
            println!("daemon:     {}", if UnixStream::connect(socket_path()).is_ok() { "responde" } else { "no responde" });
            Ok(())
        }
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    match &cli.cmd {
        Cmd::EsperarEntrega => {
            // La espera es hija de Claude: si Claude termina (sin que el panel se cierre), la espera sale en vez de
            // quedar huérfana hasta su plazo.
            let padre = unsafe { libc::getppid() };
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_secs(1));
                if unsafe { libc::getppid() } != padre {
                    std::process::exit(0);
                }
            });
            let data = galgo_proto::client::request(&galgo_proto::Request::Esperar { timeout_secs: 540 })?;
            if !data.ok {
                return Err(anyhow::anyhow!(data.error.unwrap_or_default()));
            }
            if let Some(texto) = data.data["texto"].as_str() {
                eprint!("{texto}");
                // Código 2: el hook `asyncRewake` despierta a Claude con lo escrito en el canal de error.
                std::process::exit(2);
            }
        }
        Cmd::Hook { agent } => std::process::exit(claude::run_hook(*agent)),
        Cmd::Envolver { prog, args } => {
            let mut cmd = vec![prog.clone()];
            cmd.extend(args.iter().cloned());
            let name = std::env::var("GALGO_PANE_NAME").map_err(|_| anyhow::anyhow!("fuera de un panel de galgo"))?;
            let argv = if prog == "pi" { cmd.clone() } else { orquestacion_argv(&cmd, &name, "libre")? };
            for a in &argv {
                if a.contains('\n') {
                    bail!("un argumento de arranque tiene saltos de línea: no se puede envolver");
                }
                println!("{a}");
            }
            return Ok(());
        }
        Cmd::PanelAgente { activo } => {
            let activo = match activo.as_str() {
                "on" => true,
                "off" => false,
                otro => bail!("uso: panel-agente on|off (no {otro:?})"),
            };
            return request(&Request::PanelAgente { activo }).map(|_| ());
        }
        Cmd::Statusline { agent: claude::Agent::Claude, backup } => std::process::exit(statusline::run(backup.as_deref())),
        Cmd::Statusline { .. } => bail!("statusline solo está disponible para Claude"),
        Cmd::Hooks { action } => return claude::hooks_command(action),
        Cmd::Skill { action } => return skill::run(action),
        Cmd::Env { action } => return env::run(action),
        Cmd::Usage(args) => return usage_cmd::run(args, cli.json),
        Cmd::Servicio { accion } => return servicio(accion),
        Cmd::Tema { accion: TemaCmd::Importar { archivo, nombre, forzar } } => {
            println!("{}", tema::importar(archivo, nombre.as_deref(), *forzar)?);
            return Ok(());
        }
        _ => {}
    }
    let req = match &cli.cmd {
        Cmd::Spawn { name, manager, inject, cwd, workspace, worktree, orquestador, rol, cmd } => {
            // Con --orquestador, el comando lleva los argumentos de galgo: también se guardan para retomar la sesión.
            let cmd_final = if *orquestador { orquestacion_argv(cmd, name, rol)? } else { cmd.clone() };
            Request::Spawn {
            workspace: workspace.clone(),
            worktree: worktree.clone(),
            name: name.clone(),
            cmd: cmd_final.clone(),
            cwd: {
                let base = std::env::current_dir()?;
                let path = cwd.as_ref().map_or(base.clone(), |p| base.join(p));
                Some(path.to_string_lossy().into_owned())
            },
            manager: manager.clone(),
            inject: *inject,
            rows: 40,
            cols: 140,
            orquestador: *orquestador,
            propuesta: None,
            claude_argv: (*orquestador).then(|| cmd_final.clone()),
            suelto: false,
        }
        }
        Cmd::Ls { .. } => Request::List,
        Cmd::Send { pane, text, no_enter } => {
            Request::Send { pane: pane.clone(), text: text.clone(), enter: !no_enter }
        }
        Cmd::Read { pane } => Request::Read { pane: pane.clone() },
        Cmd::Status { status, pane } => Request::SetStatus { pane: pane.clone(), status: *status },
        Cmd::Done { summary, failed, pane } => {
            Request::Done { pane: pane.clone(), summary: summary.clone(), failed: *failed }
        }
        Cmd::Wait { target, pane, timeout } => Request::Wait {
            waiter: pane.clone(),
            target: target.clone(),
            timeout_secs: *timeout,
            client_ack: true,
        },
        Cmd::Inbox { pane } => Request::Inbox { pane: pane.clone() },
        Cmd::Ack { msg, pane } => Request::Ack { pane: pane.clone(), msg: *msg },
        Cmd::Kill { pane, remove, descartar } => Request::Kill { pane: pane.clone(), remove: *remove, descartar: *descartar },
        Cmd::Stop => Request::Shutdown,
        Cmd::Programas => Request::Programas,
        Cmd::Vueltas { accion: None, .. } => Request::Vueltas,
        Cmd::Vueltas { accion: Some(a), workspace } => Request::AccionVueltas { workspace: workspace.clone(), accion: a.clone() },
        Cmd::Title { text, pane } => Request::SetTitle { pane: pane.clone(), title: text.clone() },
        Cmd::Mover { pane, proyecto } => Request::SetWorkspace { panes: vec![pane.clone()], workspace: proyecto.clone(), sin_proyecto: false },
        Cmd::Delegate { to, task, context } => Request::Delegate { to: to.clone(), task: task.join(" "), context: context.clone() },
        Cmd::EsperarEntrega => Request::Esperar { timeout_secs: 540 },
        Cmd::Ask { to, texto } => Request::Comunicar { to: to.clone(), kind: "pregunta".into(), texto: texto.join(" "), responde_a: None },
        Cmd::Reply { id, texto } => Request::Comunicar { to: String::new(), kind: "respuesta".into(), texto: texto.join(" "), responde_a: Some(*id) },
        Cmd::Message { to, texto } => Request::Comunicar { to: to.clone(), kind: "mensaje".into(), texto: texto.join(" "), responde_a: None },
        Cmd::Tasks { all, pane } => Request::Tasks { pane: if *all { None } else { pane.clone() } },
        Cmd::Plazo { kind, id, accion } => Request::Plazo { kind: kind.clone(), id: *id, accion: accion.clone() },
        Cmd::Crear { nombre, programa, modelo, papel, instrucciones } => Request::Proponer {
            proyecto: None,
            agentes: vec![galgo_proto::AgentePropuesto {
                nombre: nombre.clone(),
                papel: papel.clone(),
                instrucciones: instrucciones.clone(),
                modelo: modelo.clone(),
                programa: Some(programa.clone()),
            }],
        },
        Cmd::Terminal { action } => match action {
            TerminalCmd::Abrir { cwd, comando, etiqueta } => Request::TerminalAbrir { cwd: cwd.clone(), comando: comando.clone(), etiqueta: etiqueta.clone() },
            TerminalCmd::Ejecutar { id, texto } => Request::TerminalEjecutar { id: *id, texto: texto.join(" ") },
            TerminalCmd::Teclas { id, teclas } => Request::TerminalTeclas { id: *id, teclas: teclas.clone() },
            TerminalCmd::Leer { id, lineas, reciente } => Request::TerminalLeer { id: *id, lineas: *lineas, reciente: *reciente },
            TerminalCmd::Esperar { id, texto, regex, timeout } => Request::TerminalEsperar {
                id: *id,
                texto: (!texto.is_empty()).then(|| texto.join(" ")),
                regex: *regex,
                timeout_secs: *timeout,
            },
            TerminalCmd::Listar => Request::TerminalListar,
            TerminalCmd::Cerrar { id } => Request::TerminalCerrar { id: *id },
        },
        Cmd::Task { action: TaskCmd::Done { id, summary, fail } } => {
            Request::TaskDone { id: *id, summary: summary.join(" "), ok: !fail }
        }
        Cmd::Worktree { action } => {
            let (pane, action, confirm) = match action {
                WorktreeCmd::Diff { pane } => (pane, galgo_proto::WorktreeAction::Diff, false),
                WorktreeCmd::Accept { pane, yes } => (pane, galgo_proto::WorktreeAction::Accept, *yes),
                WorktreeCmd::Discard { pane, yes } => (pane, galgo_proto::WorktreeAction::Discard, *yes),
            };
            Request::Worktree { pane: pane.clone(), action, confirm }
        }
        Cmd::Hook { .. } | Cmd::Envolver { .. } | Cmd::PanelAgente { .. } | Cmd::Statusline { .. } | Cmd::Hooks { .. } | Cmd::Env { .. } | Cmd::Skill { .. } | Cmd::Usage(_) | Cmd::Servicio { .. } | Cmd::Tema { .. } => unreachable!("se atienden antes"),
    };

    // `stop` no necesita arrancar un daemon que no existe.
    if matches!(cli.cmd, Cmd::Stop) && UnixStream::connect(socket_path()).is_err() {
        println!("no hay daemon en ejecución");
        return Ok(());
    }

    // `stop` dice qué versión detiene.
    if matches!(cli.cmd, Cmd::Stop) {
        let info = request(&Request::Version).ok().filter(|r| r.ok).map(|r| r.data);
        request(&req)?;
        match info {
            Some(d) => println!("galgod {} (build {}) detenido", d["version"].as_str().unwrap_or("?"), d["build"].as_str().unwrap_or("?")),
            None => println!("daemon detenido (versión anterior, sin identificador)"),
        }
        // Un servicio desinstalado con su daemon en marcha seguía cargado: parado el daemon, se descarga.
        for _ in 0..40 {
            if UnixStream::connect(socket_path()).is_err() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        galgo_proto::servicio::descargar_si_desinstalado();
        return Ok(());
    }
    // Un comando normal avisa si el daemon que atiende no es de esta build (p. ej. uno autoarrancado de otra instalación).
    if !matches!(cli.cmd, Cmd::Hook { .. } | Cmd::Envolver { .. } | Cmd::PanelAgente { .. } | Cmd::EsperarEntrega | Cmd::Statusline { .. }) {
        match request(&Request::Version) {
            Ok(r) if r.ok => {
                let build = r.data["build"].as_str().unwrap_or("?").to_string();
                if build != galgo_proto::build_actual() {
                    eprintln!("aviso: el daemon corre la build {build}; esta galgo es la {}. Reinicia galgo desde la app o con `galgo stop`.", galgo_proto::build_actual());
                }
            }
            // Sin daemon que arrancar, el error lo dirá el propio comando; aquí solo se avisa de un daemon que responde sin versión.
            Ok(_) => eprintln!("aviso: el daemon es anterior a esta galgo (no conoce su versión). Reinicia galgo desde la app o con `galgo stop`."),
            Err(_) => {}
        }
    }

    let resp = request(&req)?;
    if !resp.ok {
        bail!("{}", resp.error.unwrap_or_else(|| "error desconocido".into()));
    }
    // El Enter diferido de `send` puede omitirse si el agente dejó de estar libre: se dice, en lugar de callarlo.
    if let (Cmd::Send { .. }, Some(motivo)) = (&cli.cmd, resp.data["motivo"].as_str()) {
        eprintln!("galgo: no se envió el Enter: {motivo}. El texto quedó escrito en el panel.");
    }
    // Con el freno de turnos activo, sus resultados esperan a una persona: `tasks` e `inbox` lo avisan.
    let panel_consultado = match &cli.cmd {
        Cmd::Tasks { pane, .. } => pane.clone(),
        Cmd::Inbox { pane } => Some(pane.clone()),
        _ => None,
    };
    if let Some(pane) = panel_consultado {
        if let Ok(lista) = request(&Request::List) {
            let frenado = lista.data.as_array().into_iter().flatten().any(|p| {
                let coincide = p["name"].as_str() == Some(pane.as_str()) || p["id"].as_u64().map(|i| i.to_string()).as_deref() == Some(pane.as_str());
                coincide && p["frenado"].as_bool() == Some(true)
            });
            if frenado {
                eprintln!("galgo: el proyecto de {pane} está en pausa (tope de vueltas automáticas): lo suyo espera a la persona. `galgo vueltas seguir` (o escribir en el panel) lo reanuda; `galgo vueltas parar` lo detiene.");
            }
        }
    }
    let ack = match (&cli.cmd, resp.data["msg_id"].as_u64(), resp.data["pane_id"].as_u64()) {
        (Cmd::Wait { .. }, Some(msg), Some(pane)) => Some((pane, msg)),
        _ => None,
    };
    // `ls --workspace W` filtra la respuesta antes de imprimirla, igual en --json que en texto.
    let data = match &cli.cmd {
        Cmd::Ls { workspace: Some(w) } => filter_workspace(resp.data, w),
        _ => resp.data,
    };
    if cli.json {
        println!("{}", serde_json::to_string_pretty(&data)?);
    } else {
        print_human(&cli.cmd, data)?;
    }
    // Se confirma después de imprimir: si el proceso muere antes, el mensaje sigue pendiente.
    if let Some((pane, msg)) = ack {
        // Si la salida está rota no se confirma: el resultado no llegó a nadie.
        if std::io::Write::flush(&mut std::io::stdout()).is_ok() {
            let _ = request(&Request::Ack { pane: pane.to_string(), msg });
        }
    }
    Ok(())
}

/// Paneles de un workspace concreto. Una respuesta que no es una lista se devuelve tal cual.
fn filter_workspace(data: Value, workspace: &str) -> Value {
    match data {
        Value::Array(items) => Value::Array(
            items
                .into_iter()
                .filter(|p| p["workspace"].as_str() == Some(workspace))
                .collect(),
        ),
        other => other,
    }
}

/// Encabezado de un grupo: nombre del workspace y resumen de atención de sus paneles.
/// Texto seguro para la terminal: los caracteres de control se muestran como «?» (B2). Un nombre o un
/// workspace no puede cambiar colores ni fabricar líneas en la salida.
fn visible(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { '?' } else { c }).collect()
}

fn workspace_header(workspace: Option<&str>, group: &[&PaneInfo]) -> String {
    let blocked = group.iter().filter(|p| p.status == Status::Blocked).count();
    let pending = group.iter().filter(|p| p.unacked > 0 || p.orphan).count();
    let name = visible(workspace.unwrap_or("sin proyecto"));
    let mut notes = Vec::new();
    if blocked > 0 {
        notes.push(format!("{blocked} bloqueado(s)"));
    }
    if pending > 0 {
        notes.push(format!("{pending} con entregas pendientes"));
    }
    if notes.is_empty() {
        format!("── {name} ({})", group.len())
    } else {
        format!("── {name} ({}) · {}", group.len(), notes.join(" · "))
    }
}

fn print_pane(p: &PaneInfo) {
    let mut notes = Vec::new();
    if let Some(m) = &p.manager {
        notes.push(format!("reporta a {}", visible(m)));
    }
    if let (Some(t), Some(s)) = (&p.waiting_on, p.waiting_secs) {
        notes.push(format!("espera a {} hace {s}s", visible(t)));
    }
    if p.orphan {
        notes.push(format!(
            "ENTREGA SIN CONFIRMAR hace {}s ({} mensaje(s))",
            p.oldest_unacked_secs.unwrap_or(0),
            p.unacked
        ));
    } else if p.unacked > 0 {
        notes.push(format!("{} mensaje(s) pendiente(s)", p.unacked));
    }
    println!("{:>3}  {:<20} {:<8} {}", p.id, visible(&p.name), p.status, notes.join(" · "));
}

fn print_human(cmd: &Cmd, data: Value) -> Result<()> {
    match cmd {
        Cmd::Vueltas { accion: None, .. } => {
            for v in data.as_array().into_iter().flatten() {
                let ws = v["workspace"].as_str().unwrap_or("(sin proyecto)");
                let jefe = v["jefe"].as_str().unwrap_or("—");
                let turno: Vec<&str> = v["turno"].as_array().into_iter().flatten().filter_map(|t| t.as_str()).collect();
                let estado = if v["en_pausa"].as_bool() == Some(true) { " · EN PAUSA (galgo vueltas seguir|parar)" } else { "" };
                let turno = if turno.is_empty() { String::new() } else { format!(" · turno de {}", turno.join(", ")) };
                println!("{ws}: {jefe} · vuelta {}/{}{turno}{estado}", v["vuelta"], v["limite"]);
            }
        }
        Cmd::Vueltas { accion: Some(_), .. } => {
            let ws = data["workspace"].as_str().unwrap_or("(sin proyecto)");
            let canceladas = data["canceladas"].as_array().map(|a| a.len()).unwrap_or(0);
            println!("{ws}: {} (vuelta {}; tareas canceladas: {canceladas})", data["accion"].as_str().unwrap_or(""), data["vuelta"]);
        }
        Cmd::Programas => {
            for nombre in ["claude", "opencode", "pi"] {
                let si = data[nombre].as_bool() == Some(true);
                println!("{nombre}: {}", if si { "instalado" } else { "no instalado" });
            }
        }
        Cmd::Spawn { .. } => {
            let heredados = data["inherited"].as_u64().unwrap_or(0);
            let p: PaneInfo = serde_json::from_value(data)?;
            match &p.workspace {
                Some(w) => println!("panel {} ({}) creado en {}", p.id, visible(&p.name), visible(w)),
                None => println!("panel {} ({}) creado", p.id, visible(&p.name)),
            }
            if heredados > 0 {
                println!(
                    "  {heredados} mensaje(s) de la ejecución anterior de {} llegaron a su inbox; no se escriben en el terminal (galgo inbox --pane {})",
                    visible(&p.name),
                    visible(&p.name)
                );
            }
        }
        Cmd::Ls { .. } => {
            let panes: Vec<PaneInfo> = serde_json::from_value(data)?;
            if panes.is_empty() {
                println!("sin paneles");
            }
            for (ws, group) in galgo_proto::group_by_workspace(&panes) {
                println!("{}", workspace_header(ws.as_deref(), &group));
                for p in group {
                    print_pane(p);
                }
            }
        }
        Cmd::Crear { .. } => {
            for c in data["creados"].as_array().cloned().unwrap_or_default() {
                let modelo = c["modelo"].as_str().map(|m| format!(", {m}")).unwrap_or_default();
                println!("creado {} ({}{modelo})", c["nombre"].as_str().unwrap_or("?"), c["programa"].as_str().unwrap_or("?"));
            }
            for f in data["fallidos"].as_array().cloned().unwrap_or_default() {
                println!("no se creó {}: {}", f["nombre"].as_str().unwrap_or("?"), f["motivo"].as_str().unwrap_or("?"));
            }
        }
        Cmd::Read { .. } => println!("{}", data["text"].as_str().unwrap_or("")),
        Cmd::EsperarEntrega => {
            if let Some(texto) = data["texto"].as_str() {
                eprint!("{texto}");
                // Código 2: el hook `asyncRewake` despierta a Claude con lo escrito en el canal de error.
                std::process::exit(2);
            }
        }
        Cmd::Ask { .. } | Cmd::Reply { .. } | Cmd::Message { .. } => {
            if let Some(id) = data["id"].as_u64() {
                println!("pregunta #{id}: {}", data["estado"].as_str().unwrap_or("?"));
                if let Some(nota) = data["nota"].as_str() {
                    println!("{nota}");
                }
            } else {
                println!("enviado a {}", data["enviado_a"].as_array().map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default());
            }
        }
        Cmd::Terminal { action } => match action {
            TerminalCmd::Abrir { .. } => println!("terminal #{}: abierta (una terminal normal, no un agente)", data["id"].as_u64().unwrap_or(0)),
            TerminalCmd::Leer { .. } | TerminalCmd::Esperar { .. } => println!("{}", data["texto"].as_str().unwrap_or("")),
            TerminalCmd::Listar => {
                let v = data["terminales"].as_array().cloned().unwrap_or_default();
                if v.is_empty() {
                    println!("sin terminales tuyas");
                }
                for t in v {
                    println!("#{} {} [{}]{} · {}", t["id"], t["nombre"].as_str().unwrap_or(""), t["estado"].as_str().unwrap_or(""), if t["huerfana"].as_bool() == Some(true) { " huérfana" } else { "" }, t["ultima_linea"].as_str().unwrap_or(""));
                }
            }
            _ => println!("hecho"),
        },
        Cmd::Delegate { .. } | Cmd::Task { .. } => {
            let id = data["id"].as_u64();
            match id {
                Some(id) => {
                    println!("tarea #{id}: {}", data["status"].as_str().unwrap_or("?"));
                    if let Some(aviso) = data["aviso"].as_str() {
                        println!("aviso: {aviso}");
                    }
                }
                None => println!("{}", data["ok"].as_bool().map_or("hecho".to_string(), |_| "tarea cerrada".to_string())),
            }
        }
        Cmd::Tasks { .. } => {
            let tareas: Vec<galgo_proto::TaskInfo> = serde_json::from_value(data)?;
            if tareas.is_empty() {
                println!("sin tareas");
            }
            for t in tareas {
                let estado = if t.iniciando { "iniciando".to_string() } else { serde_json::to_value(t.status)?.as_str().unwrap_or("?").to_string() };
                println!("#{} {} → {} [{}] {}", t.id, t.from, t.to, estado, t.text);
                if let Some(s) = &t.summary {
                    println!("    {s}");
                }
            }
        }
        Cmd::Worktree { action } => match action {
            WorktreeCmd::Diff { .. } => println!("{}", data["texto"].as_str().unwrap_or("sin cambios")),
            _ => println!("{}", data["mensaje"].as_str().unwrap_or("hecho")),
        },
        Cmd::Wait { .. } => {
            let from = data["from"].as_str().unwrap_or("?");
            match data["summary"].as_str() {
                Some(s) => println!("{from}: {s}"),
                None => println!("{from}: {}", data["status"].as_str().unwrap_or("terminó")),
            }
        }
        Cmd::Inbox { .. } => {
            let msgs: Vec<Message> = serde_json::from_value(data)?;
            if msgs.is_empty() {
                println!("sin mensajes pendientes");
            }
            for m in msgs {
                println!("#{} {} [{}] hace {}s: {}", m.id, m.from_name, m.kind, m.age_secs, m.summary);
            }
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests_workspace {
    use super::*;
    use serde_json::json;

    fn pane(id: u32, status: Status, ws: Option<&str>, unacked: usize) -> PaneInfo {
        serde_json::from_value(json!({
            "id": id, "name": format!("p{id}"), "status": status, "manager": null, "cmd": [],
            "unacked": unacked, "oldest_unacked_secs": null, "orphan": false,
            "waiting_on": null, "waiting_secs": null, "workspace": ws, "cwd": null
        }))
        .unwrap()
    }

    #[test]
    fn filtra_por_workspace_exacto() {
        let data = json!([
            {"id": 1, "workspace": "inventia/cotizacion"},
            {"id": 2, "workspace": "galgo/main"},
            {"id": 3}
        ]);
        let out = filter_workspace(data, "inventia/cotizacion");
        assert_eq!(out, json!([{"id": 1, "workspace": "inventia/cotizacion"}]));
        // Una respuesta que no es lista (p. ej. un error de otro tipo) pasa tal cual.
        assert_eq!(filter_workspace(json!({"x": 1}), "a"), json!({"x": 1}));
    }

    #[test]
    fn encabezado_resume_atencion() {
        let a = pane(1, Status::Blocked, Some("w"), 0);
        let b = pane(2, Status::Idle, Some("w"), 2);
        let c = pane(3, Status::Idle, Some("w"), 0);
        assert_eq!(workspace_header(Some("w"), &[&a, &b, &c]), "── w (3) · 1 bloqueado(s) · 1 con entregas pendientes");
        assert_eq!(workspace_header(None, &[&c]), "── sin proyecto (1)");
    }

    /// B2: un nombre o workspace con secuencias de terminal no llega a la salida como control.
    #[test]
    fn la_salida_no_tiene_caracteres_de_control() {
        let v = visible("ws\u{1b}[31mROJO\n── falso (9)");
        assert!(!v.chars().any(char::is_control), "{v:?}");
        assert_eq!(v, "ws?[31mROJO?── falso (9)");
    }
}

#[cfg(test)]
mod tests_orquestador {
    use super::*;
    use clap::Parser;

    /// Las dos pruebas tocan GALGO_PANE: una a la vez, o una vería la variable de la otra.
    static ENTORNO: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// El remitente de `delegate` y `task done` lo deduce el daemon del socket: la CLI no tiene `--from`.
    #[test]
    fn delegate_no_declara_remitente() {
        let _g = ENTORNO.lock().unwrap_or_else(|e| e.into_inner());
        std::env::remove_var("GALGO_PANE");
        assert!(Cli::try_parse_from(["galgo", "delegate", "codex", "crea", "x.txt", "--from", "jefe"]).is_err(), "sin --from");
        let cli = Cli::try_parse_from(["galgo", "delegate", "codex", "crea", "x.txt", "--context", "raíz"]).unwrap();
        match cli.cmd {
            Cmd::Delegate { to, task, context } => {
                assert_eq!(to.as_str(), "codex");
                assert_eq!(task.join(" "), "crea x.txt");
                assert_eq!(context.as_deref(), Some("raíz"));
            }
            _ => panic!("no es delegate"),
        }
    }

    #[test]
    fn task_done_con_id_y_resumen() {
        let cli = Cli::try_parse_from(["galgo", "task", "done", "4", "x.txt", "creado", "--fail"]).unwrap();
        match cli.cmd {
            Cmd::Task { action: TaskCmd::Done { id, summary, fail } } => {
                assert_eq!((id, fail), (4, true));
                assert_eq!(summary.join(" "), "x.txt creado");
            }
            _ => panic!("no es task done"),
        }
    }
}

#[cfg(test)]
mod tests_spawn_orquestador {
    use super::*;
    use clap::Parser;

    /// `spawn --orquestador` acepta el rol y deja el comando intacto hasta aplicar el modo.
    #[test]
    fn spawn_acepta_orquestador_y_rol() {
        let cli = Cli::try_parse_from(["galgo", "spawn", "jefe", "--orquestador", "--rol", "manager", "--", "claude", "--model", "haiku"]).unwrap();
        match cli.cmd {
            Cmd::Spawn { orquestador, rol, cmd, .. } => {
                assert!(orquestador);
                assert_eq!(rol, "manager");
                assert_eq!(cmd, vec!["claude".to_string(), "--model".to_string(), "haiku".to_string()]);
            }
            _ => panic!("no es spawn"),
        }
    }
}
