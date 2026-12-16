//! Protocolo entre el daemon (`galgod`) y sus clientes (CLI, MCP, GUI).
//!
//! Transporte: socket Unix, un JSON por línea. Cada solicitud recibe una respuesta.

pub mod client;
pub mod delta;

/// Identificador de build: un hash del código fuente de galgo-proto, calculado al compilar (`build.rs`). Lo comparten la
/// CLI, el daemon y la GUI de un mismo código; un código distinto da otro identificador.
pub fn build_actual() -> &'static str {
    env!("GALGO_BUILD_ID")
}

/// Versión del protocolo CLI/GUI ↔ daemon. Sube **solo** con un cambio incompatible: un cliente que ya no se entiende
/// con un daemon anterior. Un cambio compatible (un campo con `serde(default)`, una petición nueva que un daemon viejo
/// Ids de los temas que trae la GUI (`temas::incluidos()`, en su orden; la GUI lo comprueba en un test). La CLI los
/// usa para avisar si un tema importado sustituye a uno de ellos.
pub const TEMAS_INCLUIDOS: [&str; 15] = [
    "calido-ambar", "grafito", "medianoche", "arena", "one-dark-pro", "dracula", "tokyo-night", "catppuccin-mocha", "nord",
    "gruvbox-dark", "solarized-dark", "github-dark", "rose-pine", "catppuccin-latte", "solarized-light",
];

/// rechaza sin romper nada) no la cambia, y entonces actualizar la app no obliga a reiniciar las terminales.
pub const PROTOCOLO: u32 = 1;
/// Filas que devuelve como mucho una petición `Historial`.
pub const MAX_HISTORIAL: u64 = 1000;

pub mod opencode;
pub mod orquestacion;
pub mod panico;
pub mod servicio;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fmt, path::PathBuf, str::FromStr};

/// Símbolos que llevan presentación de emoji por defecto pero que Claude escribe como texto (`⏺`, `⏹`, `⏸`): ocupan una
/// celda y se dibujan con el glifo de texto de la fuente de símbolos. Debe coincidir con `vendor/vt100` (lo prueba galgo-daemon).
pub fn presentacion_texto(c: char) -> bool {
    matches!(c, '\u{23F8}'..='\u{23FA}')
}

/// El glifo de texto con el que se dibuja un símbolo de `presentacion_texto` (el mismo carácter si no lo es).
pub fn glifo_de_texto(c: char) -> char {
    match c {
        '\u{23FA}' => '\u{25CF}',
        '\u{23F9}' => '\u{25A0}',
        '\u{23F8}' => '\u{2016}',
        otro => otro,
    }
}

/// Estado de un panel. Lo fijan hooks de agentes, la CLI o el propio daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Idle,
    Working,
    Blocked,
    Done,
    Failed,
    Exited,
}

impl Status {
    pub fn as_str(&self) -> &'static str {
        match self {
            Status::Idle => "idle",
            Status::Working => "working",
            Status::Blocked => "blocked",
            Status::Done => "done",
            Status::Failed => "failed",
            Status::Exited => "exited",
        }
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Status {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s.to_lowercase().as_str() {
            "idle" => Ok(Status::Idle),
            "working" | "busy" => Ok(Status::Working),
            "blocked" => Ok(Status::Blocked),
            "done" | "finished" => Ok(Status::Done),
            "failed" => Ok(Status::Failed),
            "exited" => Ok(Status::Exited),
            other => Err(format!(
                "estado desconocido: {other} (idle, working, blocked, done, failed, exited)"
            )),
        }
    }
}

/// Eventos que un agente informa a través de sus hooks. El daemon decide qué significan
/// según el panel (por ejemplo, terminar un turno en un worker equivale a reportar su resultado).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookEvent {
    /// El usuario envió un prompt: empieza un turno nuevo.
    PromptSubmitted,
    /// El agente empezó a trabajar (o volvió a hacerlo), por ejemplo tras una herramienta.
    Working,
    /// El agente espera al usuario sin haber terminado nada nuevo.
    Idle,
    /// El agente espera una decisión humana (permiso, pregunta).
    Blocked,
    /// El agente terminó su turno.
    TurnEnded,
    /// El turno terminó por un error (por ejemplo, de la API).
    Failed,
}

impl FromStr for HookEvent {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "prompt_submitted" => Ok(HookEvent::PromptSubmitted),
            "working" => Ok(HookEvent::Working),
            "idle" => Ok(HookEvent::Idle),
            "blocked" => Ok(HookEvent::Blocked),
            "turn_ended" => Ok(HookEvent::TurnEnded),
            "failed" => Ok(HookEvent::Failed),
            other => Err(format!("evento desconocido: {other}")),
        }
    }
}

/// Estado de una tarea delegada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    /// Creada, aún no entregada (el destinatario no está libre o no ha emitido hooks).
    Pendiente,
    /// Entregada al destinatario (pegada y enviada).
    Entregada,
    /// El destinatario trabaja en ella.
    EnCurso,
    /// El destinatario espera una decisión humana.
    Bloqueada,
    /// Terminada con éxito.
    Lista,
    /// Terminada con error, o el destinatario terminó antes.
    Fallida,
}

impl TaskStatus {
    /// Una tarea abierta cuenta para los límites; una lista o fallida ya no.
    pub fn abierta(self) -> bool {
        !matches!(self, TaskStatus::Lista | TaskStatus::Fallida)
    }
}

/// Una tarea tal como la ve un cliente.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskInfo {
    pub id: u64,
    pub from: String,
    pub to: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    pub status: TaskStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// Archivos que cambió el destinatario, si trabajó en un worktree propio.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    pub depth: u8,
    pub created_unix: u64,
    /// El destinatario aún está arrancando (no ha dado ningún aviso): la tarea espera, y su plazo no corre.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub iniciando: bool,
    /// Aviso para quien delega, si la tarea no llegará sola (p. ej. el destino no envía avisos de estado). Ausente si no hay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aviso: Option<String>,
}

/// Un agente que un agente propone crear. Solo estos campos: no hay argumentos libres, ni flags, ni permisos.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AgentePropuesto {
    pub nombre: String,
    pub papel: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instrucciones: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modelo: Option<String>,
    /// Con qué programa arranca: `claude` (por defecto), `pi` u `opencode`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub programa: Option<String>,
}

/// Una propuesta pendiente tal como la ve la GUI (y la respuesta de `DecidirPropuesta` al aprobarla).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PropuestaInfo {
    pub id: u64,
    pub proponente: String,
    pub proyecto: String,
    pub carpeta: String,
    pub agentes: Vec<AgentePropuesto>,
    /// Huella de lo anterior (proyecto, carpeta y cada agente). La persona la devuelve al aprobar.
    #[serde(default)]
    pub resumen: String,
}

/// Qué hacer con el worktree de tarea de un panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorktreeAction {
    Diff,
    Accept,
    Discard,
}

/// Los paneles se referencian por id numérico o por nombre.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    Spawn {
        name: String,
        cmd: Vec<String>,
        cwd: Option<String>,
        /// Panel que recibe los resultados de este panel.
        manager: Option<String>,
        /// Si es true, los mensajes pendientes se escriben en este panel cuando está `idle`.
        inject: bool,
        rows: u16,
        cols: u16,
        /// Workspace del panel (p. ej. "inventia/cotizacion"). Si falta, el daemon lo deduce del repo git
        /// del directorio de trabajo ("<repo>/<rama>").
        #[serde(default)]
        workspace: Option<String>,
        /// Rama nueva para un worktree git propio del panel (`git worktree add -b <rama>`), creado desde el repo
        /// de `cwd`. El panel arranca dentro de ese worktree; el workspace sale del repo original.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        worktree: Option<String>,
        /// Panel de un agente en modo orquestador: no puede lanzar paneles ni actuar sobre otros (revisión 17, A3).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        orquestador: bool,
        /// Id de la propuesta aprobada que crea este agente. Un agente así no puede proponer (ver `Proponer`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        propuesta: Option<u64>,
        /// Argumentos de arranque de Claude (sin el shell que lo envuelve): para retomar la sesión con los mismos.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        claude_argv: Option<Vec<String>>,
        /// Terminal suelta (la ⌘T de la GUI fuera de un proyecto): sin `workspace`, el daemon no lo deduce del repo git.
        /// Así abrir una terminal en un repo no crea ni elige un proyecto. Un daemon antiguo lo ignora (deduce, como antes).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        suelto: bool,
    },
    /// Un agente propone crear otros (y, si hace falta, un proyecto). Solo lo aprueba la persona: queda pendiente hasta
    /// `DecidirPropuesta` (desde fuera de galgo) y el resultado vuelve al proponente como un mensaje.
    Proponer {
        #[serde(default)]
        proyecto: Option<String>,
        agentes: Vec<AgentePropuesto>,
    },
    /// Propuestas pendientes de decisión (para la GUI).
    Propuestas,
    /// Equipos creados desde la última vez (para el aviso de la persona). Solo la GUI lo pide.
    EquiposNuevos,
    /// «Detener» del aviso de equipo: avisa al agente creador (por su id, no por su nombre) de que la persona detuvo a los
    /// que creó. Solo la persona. El daemon escribe el aviso solo si ese panel sigue vivo y con su agente en primer plano;
    /// si no, no escribe nada (un shell lo ejecutaría como orden).
    AvisarCreador { creador: u32, nombres: Vec<String> },
    /// Lo siguiente que recibe el panel que lo pide (solo PI, cuando está libre): su tarea o sus resultados. El daemon
    /// no escribe nada en su terminal: la extensión lo envía con su propia API.
    Recoger,
    /// Lo que un agente de pull debe leer aunque esté ocupado (preguntas, respuestas, mensajes): entra en su turno en curso.
    RecogerUrgentes,
    /// Retoma la sesión del agente de un panel (Claude, Codex, PI u OpenCode) tras un reinicio. Solo la persona (GUI) y
    /// el propio daemon al reanudar. Con `nueva`, abre un agente nuevo con los mismos argumentos; con `sesion`, retoma esa
    /// (elegida de `SesionesRecientes`) en lugar de la guardada. Escribe la orden en la shell solo si la terminal está
    /// libre. Sin sesión que retomar es un error: nunca se abre en silencio una sesión vacía con el mismo nombre.
    Retomar {
        pane: String,
        nueva: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sesion: Option<String>,
    },
    /// Las sesiones recientes del agente de un panel en su carpeta (para «Elegir sesión…»): `[{id, titulo, cuando}]`.
    SesionesRecientes { pane: String },
    /// La sesión que el agente del panel que llama tiene en uso (la avisa el plugin de OpenCode al cambiar de sesión).
    SesionAgente { agente: String, sesion: String },
    /// Cómo fue la última reanudación tras reiniciar el daemon: `{epoca, en_curso, total, retomadas, fallos: [{nombre, motivo}]}`.
    ResumenReanudar,
    /// La persona aprueba o rechaza una propuesta. Al aprobar, `resumen` es la huella de lo que mostró (ver `PropuestaInfo`):
    /// si no coincide con lo que el daemon tiene, no se crea nada.
    DecidirPropuesta {
        id: u64,
        aprobar: bool,
        #[serde(default)]
        resumen: String,
    },
    /// La GUI informa del resultado de crear los agentes aprobados (solo sin panel detrás).
    ResolverPropuesta { id: u64, creados: Vec<String>, fallidos: Vec<String> },
    List,
    Send {
        pane: String,
        text: String,
        enter: bool,
    },
    Read {
        pane: String,
    },
    /// Suscripción empujada a un panel: la conexión se queda abierta y el daemon escribe una línea
    /// `{"ok":true,"event":"changed","gen":N}` cada vez que cambia su pantalla (y `"closed"` al terminar el panel).
    /// El cliente pide el `Snapshot` cuando le avisan; no hace falta sondear. Cerrar la conexión la termina.
    /// Suscripción global: el daemon escribe `{"ok":true,"event":"estado"}` al abrirla y cada vez que cambia algo de la
    /// lista de paneles (crear, cerrar, estado, proyecto). Sin cambios, un latido cada 5 s. Sustituye al sondeo de la GUI.
    Eventos,
    Watch {
        pane: String,
        /// Con `true`, cada aviso trae también el snapshot de la vista en vivo (`"snap"`): un solo viaje por cambio.
        /// Un daemon antiguo lo ignora y solo manda `gen`; el cliente entonces pide el `Snapshot` como antes.
        #[serde(default)]
        push: bool,
        /// Con `push`, cada aviso trae solo lo que cambió respecto al anterior de esta conexión (`"delta"`, ver
        /// `delta.rs`) salvo el primero y los cambios de tamaño (`"snap"` entero). Un daemon antiguo lo ignora.
        #[serde(default)]
        diff: bool,
    },
    /// Busca `query` en todo el historial del panel (y la pantalla). Sin mayúsculas en la consulta, no distingue
    /// mayúsculas. Responde `{ matches: [[línea, columna, longitud]], scrollback }`: la línea 0 es la más antigua del
    /// historial y `scrollback` es el número de líneas de historial.
    Search {
        pane: String,
        query: String,
    },
    /// Pantalla con estilos y cursor, para clientes gráficos.
    Snapshot {
        pane: String,
        /// Líneas hacia atrás en el historial (0 = pantalla en vivo).
        #[serde(default)]
        offset: u16,
        /// Token de la vista que el cliente ya tiene (el `gen` de un snapshot anterior, que codifica la
        /// generación y el `offset`). Si la vista no ha cambiado, el daemon responde
        /// `{unchanged: true, gen}`; con otro `offset` el token no coincide y responde el snapshot.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        since: Option<u64>,
    },
    /// Filas del historial `[desde, hasta)` por índice absoluto (ver `Snapshot::historia`), como mucho
    /// `MAX_HISTORIAL`. Responde un `TramoHistorial`. Solo lee: no cambia la vista de nadie.
    Historial {
        pane: String,
        desde: u64,
        hasta: u64,
    },
    /// Colores del tema de la ventana: con ellos el daemon responde a las consultas de color de los programas
    /// (OSC 10/11/12/4 con `?`, p. ej. neovim y fish para elegir fondo claro u oscuro). Valen para todos los paneles.
    ColoresTerminal {
        colores: ColoresTerminal,
    },
    /// Cambia el tamaño del PTY y de la pantalla.
    Resize {
        pane: String,
        rows: u16,
        cols: u16,
    },
    SetStatus {
        pane: String,
        status: Status,
    },
    /// Un worker reporta su resultado; se entrega a su manager.
    Done {
        pane: String,
        summary: String,
        #[serde(default)]
        failed: bool,
    },
    /// Delegar una tarea de un agente a otro. El remitente no viaja en la solicitud: el daemon lo deduce del socket
    /// (el proceso que llama debe estar en el pty de un panel).
    Delegate {
        to: String,
        task: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        context: Option<String>,
    },
    /// Preguntas entre agentes del proyecto de quien llama (o de todos, para la persona). Sin el texto de las respondidas.
    Preguntas,
    /// Espera (hook `asyncRewake` de Claude, en segundo plano) el siguiente mensaje o tarea de este panel. Devuelve el
    /// texto, o nada al vencer el plazo o si el panel termina. Lo entregado queda reservado hasta que el agente dé señal
    /// (su siguiente evento); si no la da a tiempo, vuelve a estar disponible. Quien llama es el panel (su socket).
    Esperar {
        timeout_secs: u64,
    },
    /// Comunicación entre agentes del mismo proyecto (sin escribir en ninguna terminal): `kind` es «pregunta» (a un
    /// agente; su respuesta es su cierre), «respuesta» (solo quien recibió la pregunta `responde_a`) o «mensaje» (a un
    /// agente o a «todos»). El remitente sale del socket, como en `Delegate`.
    Comunicar {
        to: String,
        kind: String,
        texto: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        responde_a: Option<u64>,
    },
    /// El destinatario de la tarea `id` la termina: `ok` o fallida, con su resumen. Quien llama debe ser el destinatario.
    TaskDone {
        id: u64,
        summary: String,
        #[serde(default)]
        ok: bool,
    },
    /// Versión y build del daemon. Un daemon anterior no la conoce: el cliente lo toma por «anterior».
    Version,
    /// Estado de OpenCode que informa su plugin: los MCP sin sesión (o fallidos) y si la TUI está en otra sesión de la persona.
    EstadoOpenCode {
        #[serde(default)]
        mcp_sin_sesion: Vec<String>,
        #[serde(default)]
        vista_ocupada: bool,
    },
    /// Terminales de un agente: solo las que él creó (propiedad por ascendencia). Son shells normales, no agentes.
    TerminalAbrir {
        #[serde(default)]
        cwd: Option<String>,
        #[serde(default)]
        comando: Option<String>,
        #[serde(default)]
        etiqueta: Option<String>,
    },
    TerminalEjecutar {
        id: u32,
        texto: String,
    },
    TerminalTeclas {
        id: u32,
        teclas: Vec<String>,
    },
    TerminalLeer {
        id: u32,
        #[serde(default)]
        lineas: Option<usize>,
        #[serde(default)]
        reciente: bool,
    },
    /// Espera a un texto (literal, o expresión regular con `regex`). Sin texto, espera a que la shell esté libre: vuelve el prompt.
    TerminalEsperar {
        id: u32,
        #[serde(default)]
        texto: Option<String>,
        #[serde(default)]
        regex: bool,
        #[serde(default)]
        timeout_secs: Option<u64>,
    },
    TerminalListar,
    TerminalCerrar {
        id: u32,
    },
    /// El panel que llama se marca (o deja de marcarse) como orquestado: lo usa la envoltura de `claude` escrito a mano.
    PanelAgente {
        activo: bool,
    },
    /// Encargos cancelados que OpenCode debe retirar de su cola (el plugin los pide, y se entregan una vez).
    Retirar,
    /// Plazo vencido de una tarea o pregunta propia: `accion` es `reintentar` o `cancelar`. `kind` es `tarea` o `pregunta`.
    Plazo {
        kind: String,
        id: u64,
        accion: String,
    },
    /// Tareas en las que participa el panel (o todas, sin `pane`).
    Tasks {
        #[serde(default)]
        pane: Option<String>,
    },
    /// Acción sobre el worktree de tarea de un panel: ver cambios, fusionarlo en el repo principal o descartarlo.
    /// `Accept` y `Discard` exigen `confirm` (tocan el repo del usuario).
    Worktree {
        pane: String,
        action: WorktreeAction,
        #[serde(default)]
        confirm: bool,
    },
    /// Bloquea hasta que `target` reporte, termine o se agote el tiempo.
    Wait {
        waiter: String,
        target: String,
        timeout_secs: u64,
        /// El cliente confirma con `Ack` tras entregar el resultado; el daemon no confirma al escribir.
        #[serde(default)]
        client_ack: bool,
    },
    /// Evento de un hook de agente. `summary` es el último mensaje del agente o el motivo del bloqueo.
    /// `source` dice de dónde leer el uso (agente, sesión, transcript); ausente en clientes anteriores.
    Hook {
        pane: String,
        event: HookEvent,
        summary: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<HookSource>,
    },
    /// Uso que el agente informa directamente (statusline de Claude, extensiones): contexto, coste y cuotas.
    UsageReport {
        pane: String,
        agent: String,
        model: Option<String>,
        context_tokens: Option<u64>,
        context_window: Option<u64>,
        cost_usd: Option<f64>,
        #[serde(default)]
        limits: Vec<LimitReport>,
    },
    /// Uso vivo agregado de los paneles y cuotas por agente. `group_by`: workspace, agent o model.
    Usage {
        #[serde(default)]
        group_by: Option<String>,
    },
    /// Título de la tarea de un panel (vacío lo borra). Solo en memoria del daemon.
    SetTitle {
        pane: String,
        title: String,
    },
    /// Mueve paneles a otro proyecto (workspace con nombre), todos o ninguno. Un agente orquestado no cambia de
    /// proyecto: su delegación se limita a su workspace.
    SetWorkspace {
        panes: Vec<String>,
        workspace: String,
        /// Saca los paneles de su proyecto (quedan sin workspace; en la GUI, pestañas aparte). Ignora `workspace`.
        #[serde(default)]
        sin_proyecto: bool,
    },
    Inbox {
        pane: String,
    },
    Ack {
        pane: String,
        msg: u64,
    },
    Kill {
        pane: String,
        /// Además de terminar el proceso, quita el panel de la lista (cerrar una pestaña). Sin esto queda como
        /// `exited` para poder leer su pantalla y su resultado.
        #[serde(default)]
        remove: bool,
        /// Con `remove`: descarta los resultados sin confirmar que no tienen manager al que pasarlos. Solo lo pide una
        /// persona, con la confirmación explícita de la GUI o `galgo kill --descartar`.
        #[serde(default)]
        descartar: bool,
    },
    Shutdown,
    /// Qué agentes están instalados según el PATH del daemon (claude, opencode, pi). Solo lectura.
    Programas,
    /// Iteración de cada proyecto con vueltas automáticas: vuelta, tope, pausa, jefe y quién tiene el turno (`VueltasInfo`).
    Vueltas,
    /// La persona reanuda (`seguir`) o detiene (`parar`) la iteración de un proyecto en pausa (o en curso). Solo la persona:
    /// un agente no puede reanudarse a sí mismo. Parar cancela las tareas abiertas del proyecto sin cerrar paneles.
    AccionVueltas {
        #[serde(default)]
        workspace: Option<String>,
        accion: String,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Color {
    #[default]
    Default,
    Idx(u8),
    Rgb(u8, u8, u8),
}

/// Tramo de texto contiguo con el mismo estilo. Los valores por defecto no se escriben: un tramo
/// sin estilo es solo `{"t": "..."}`. Al leer, lo que falte vale su valor por defecto.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Run {
    pub t: String,
    #[serde(default, skip_serializing_if = "Color::is_default")]
    pub fg: Color,
    #[serde(default, skip_serializing_if = "Color::is_default")]
    pub bg: Color,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub underline: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub inverse: bool,
    /// Atenuado (SGR 2). Ausente en daemons anteriores.
    #[serde(default, skip_serializing_if = "is_false")]
    pub dim: bool,
    /// Tachado (SGR 9).
    #[serde(default, skip_serializing_if = "is_false")]
    pub strike: bool,
    /// Parpadeo (SGR 5): la GUI lo muestra atenuado en la mitad de cada ciclo del cursor.
    #[serde(default, skip_serializing_if = "is_false")]
    pub blink: bool,
    /// Estilo del subrayado cuando `underline`: 0 o 1 simple, 2 doble, 3 ondulado, 4 punteado, 5 discontinuo
    /// (SGR 4:x, 21). Ausente en daemons anteriores (simple).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ul_estilo: u8,
    /// Color del subrayado (SGR 58); por defecto, el del texto.
    #[serde(default, skip_serializing_if = "Color::is_default")]
    pub ul_color: Color,
    /// Sobrerrayado (SGR 53).
    #[serde(default, skip_serializing_if = "is_false")]
    pub overline: bool,
}

fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// Colores del terminal según el tema de la ventana (ver `Request::ColoresTerminal`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColoresTerminal {
    pub texto: (u8, u8, u8),
    pub fondo: (u8, u8, u8),
    pub cursor: (u8, u8, u8),
    /// Los 16 colores ANSI; del 16 al 255 es la paleta xterm de siempre.
    pub ansi: Vec<(u8, u8, u8)>,
}

impl Default for ColoresTerminal {
    /// Oscuro, hasta que la ventana mande los de su tema.
    fn default() -> Self {
        ColoresTerminal {
            texto: (0xd8, 0xcf, 0xbd),
            fondo: (0x1c, 0x1a, 0x17),
            cursor: (0xe0, 0xbc, 0x86),
            ansi: vec![
                (0x2b, 0x26, 0x20), (0xc4, 0x78, 0x6a), (0x9a, 0xaa, 0x6a), (0xc9, 0xa5, 0x6f),
                (0x7f, 0x9b, 0xb0), (0xb0, 0x8a, 0xa6), (0x86, 0xaa, 0xa0), (0xd8, 0xcf, 0xbd),
                (0x5f, 0x57, 0x4c), (0xd8, 0x9a, 0x8c), (0xb8, 0xc4, 0x8a), (0xe0, 0xbc, 0x86),
                (0x9f, 0xb6, 0xc8), (0xc9, 0xaa, 0xbf), (0x9c, 0xc4, 0xb8), (0xf2, 0xeb, 0xdc),
            ],
        }
    }
}

impl ColoresTerminal {
    /// Color `i` de la paleta de 256: los 16 del tema y luego el cubo y los grises de xterm.
    pub fn paleta(&self, i: u8) -> (u8, u8, u8) {
        match i {
            0..=15 => self.ansi.get(i as usize).copied().unwrap_or((0, 0, 0)),
            16..=231 => {
                let n = i - 16;
                let lvl = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
                (lvl(n / 36), lvl((n / 6) % 6), lvl(n % 6))
            }
            232..=255 => {
                let g = 8 + (i - 232) * 10;
                (g, g, g)
            }
        }
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Color {
    pub fn is_default(&self) -> bool {
        matches!(self, Color::Default)
    }
}

/// Qué eventos de ratón pide el programa del panel (DECSET 9, 1000, 1002 o 1003).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseTracking {
    /// Sin seguimiento: el ratón es del terminal (selección, rueda sobre el historial).
    #[default]
    None,
    /// Solo pulsaciones (X10, modo 9).
    Press,
    /// Pulsaciones y soltar (modo 1000).
    PressRelease,
    /// Además arrastres con botón pulsado (modo 1002).
    ButtonMotion,
    /// Además todo movimiento (modo 1003).
    AnyMotion,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Token de la vista: `generación << 16 | offset`. La generación cambia con cada escritura del panel y
    /// con cada `Resize`; el cliente lo devuelve tal cual en `since`.
    #[serde(default)]
    pub gen: u64,
    pub rows: u16,
    pub cols: u16,
    /// (fila, columna) del cursor.
    pub cursor: (u16, u16),
    pub cursor_hidden: bool,
    pub lines: Vec<Vec<Run>>,
    /// Desplazamiento efectivo en el historial (puede ser menor que el pedido).
    #[serde(default)]
    pub scrollback: u16,
    /// Líneas de historial disponibles.
    #[serde(default)]
    pub scrollback_max: u16,
    /// La aplicación del panel activó bracketed paste (modo 2004): el pegado debe envolverse.
    #[serde(default)]
    pub bracketed_paste: bool,
    /// Por fila: `true` si la línea continúa en la siguiente (soft wrap). Vacío en respuestas antiguas.
    #[serde(default)]
    pub wrapped: Vec<bool>,
    /// Seguimiento de ratón que pide el programa (modo 1000/1002/1003).
    #[serde(default)]
    pub mouse: MouseTracking,
    /// El programa pide la codificación SGR (1006) para los eventos de ratón.
    #[serde(default)]
    pub mouse_sgr: bool,
    /// El programa usa la pantalla alternativa (vim, less, htop…).
    #[serde(default)]
    pub alt_screen: bool,
    /// Texto que el programa pidió copiar al portapapeles (OSC 52). Solo llega una vez, en el snapshot que lo
    /// entrega; el cliente lo escribe en el portapapeles del sistema y nunca lo lee de vuelta.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub portapapeles: Option<String>,
    /// Índice absoluto de la fila 0 de la pantalla en vivo (filas que han entrado al historial). Con la misma `epoca`,
    /// una fila del historial no cambia nunca: la GUI la guarda por este índice y desplaza sin preguntar al daemon.
    /// `None` en un daemon que no lo sabe (entonces no hay `Historial`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub historia: Option<u64>,
    /// Época del historial: cambia cuando se reescribe (reflow al cambiar el ancho, borrado con `CSI 3 J`).
    #[serde(default)]
    pub epoca: u64,
    /// DECCKM (`?1`): las flechas, Inicio y Fin van como `ESC O x`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub app_cursor: bool,
    /// DECKPAM (`ESC =`): teclado numérico de aplicación.
    #[serde(default, skip_serializing_if = "is_false")]
    pub app_keypad: bool,
    /// Forma del cursor que pide el programa (DECSCUSR): 0 la del ajuste, 1 bloque con parpadeo, 2 bloque fijo,
    /// 3/4 subrayado con/sin parpadeo, 5/6 barra con/sin parpadeo.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cursor_forma: u8,
    /// Focus reporting (`?1004`): la GUI manda `CSI I` / `CSI O` al ganar o perder el foco el panel.
    #[serde(default, skip_serializing_if = "is_false")]
    pub foco: bool,
    /// Flags del protocolo de teclado kitty que activó el programa (0 = teclado clásico).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub kitty: u8,
}

/// Filas del historial de un panel por índice absoluto (respuesta de `Request::Historial`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TramoHistorial {
    /// Índice absoluto de la fila 0 de la pantalla (las filas del historial son las menores).
    pub total: u64,
    pub epoca: u64,
    pub cols: u16,
    /// Índice absoluto de `lineas[0]` (puede ser mayor que el pedido: lo más antiguo ya se descartó).
    pub desde: u64,
    pub lineas: Vec<Vec<Run>>,
    /// Por fila: continúa en la siguiente (soft wrap).
    pub wrapped: Vec<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Response {
    pub ok: bool,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub data: Value,
}

impl Response {
    pub fn ok(data: Value) -> Self {
        Self { ok: true, error: None, data }
    }
    pub fn err(e: impl ToString) -> Self {
        Self { ok: false, error: Some(e.to_string()), data: Value::Null }
    }
}

/// De dónde sacar el uso de un panel: agente, sesión y ruta del transcript (solo en memoria del daemon).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HookSource {
    pub agent: String,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub transcript: Option<String>,
}

/// Una cuota informada por el agente. `name` es `five_hour` o `seven_day`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LimitReport {
    pub name: String,
    pub used_pct: f32,
    pub resets_at: Option<u64>,
}

/// Iteración automática de un proyecto: cada entrega automática a un agente (resultado, pregunta, respuesta o mensaje)
/// es una vuelta; al llegar a `limite` el proyecto queda en pausa hasta que la persona diga Seguir o Parar.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VueltasInfo {
    pub workspace: Option<String>,
    pub vuelta: u32,
    pub limite: u32,
    pub en_pausa: bool,
    /// El panel al que reportan los demás del proyecto.
    pub jefe: Option<String>,
    /// Agentes del proyecto trabajando ahora.
    pub turno: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaneInfo {
    pub id: u32,
    pub name: String,
    pub status: Status,
    /// Si es una terminal creada por un agente: su nombre. Ausente en paneles normales.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub propietario: Option<String>,
    /// La terminal de un agente que ya no existe: se conserva para que la persona la cierre.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub huerfana: bool,
    /// MCP del agente sin sesión o fallidos (solo OpenCode informa esto).
    #[serde(default)]
    pub mcp_sin_sesion: Vec<String>,
    pub manager: Option<String>,
    pub cmd: Vec<String>,
    /// Mensajes entregados al panel que nadie ha confirmado.
    pub unacked: usize,
    pub oldest_unacked_secs: Option<u64>,
    /// true si hay mensajes sin confirmar más viejos que el umbral: el flujo quedó a medias.
    pub orphan: bool,
    pub waiting_on: Option<String>,
    pub waiting_secs: Option<u64>,
    /// Workspace del panel. Ausente en daemons anteriores.
    #[serde(default)]
    pub workspace: Option<String>,
    /// Directorio de trabajo del panel. Ausente en daemons anteriores.
    #[serde(default)]
    pub cwd: Option<String>,
    /// Programa en primer plano del panel (`vim`, `claude`, o el shell libre). Ausente en daemons anteriores.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub programa: Option<String>,
    /// Título que el programa anunció por OSC 0/2. Ausente si no anunció ninguno.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub titulo_osc: Option<String>,
    /// Uso vivo del panel (tokens, contexto, coste). Ausente si el panel no tiene fuente de uso.
    #[serde(default)]
    pub usage: Option<galgo_usage::PaneUsage>,
    /// Título de la tarea que el agente declara (`galgo title`). Ausente si nunca lo declaró.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Hay un agente real en el panel: lo lanzó galgo, lo reconoce el comando o ha enviado eventos de hook. Un shell
    /// normal es `false`; con `claude` a mano en un shell, pasa a `true` en cuanto su hook avisa.
    #[serde(default)]
    pub agent: bool,
    /// El agente del panel ha enviado algún evento de hook: ya arrancó y avisa de su estado (no es solo un comando).
    #[serde(default)]
    pub hooked: bool,
    /// El freno de turnos automáticos está activo: sus resultados esperan a que una persona escriba en el panel (A1).
    #[serde(default)]
    pub frenado: bool,
    /// Resultado sin confirmar que espera en el panel (el primero): «<de> <verbo>: <resumen>». Lo ve la GUI en un fantasma.
    #[serde(default)]
    pub resultado_pendiente: Option<String>,
    /// Hay una sesión de Claude que se puede retomar en este panel (tras un reinicio del daemon). Nada se lanza solo.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub retomable: bool,
    /// Agente que se retoma en este panel (claude, codex, pi u opencode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retomar_agente: Option<String>,
    /// Por qué no se retomó solo tras el reinicio: «sin sesión para retomar…». La GUI ofrece abrir uno nuevo o elegir sesión.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retomar_motivo: Option<String>,
    /// Orquestado, terminó tras cerrar una tarea que le delegó otro agente: su resultado ya va a ese agente, no pide a la
    /// persona. Ausente en daemons anteriores (false).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub resuelto_para_agente: bool,
    /// Desde cuándo (segundos Unix) el panel está en su estado actual. Ausente en daemons anteriores o si no se sabe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estado_desde: Option<u64>,
    /// Lo último que dijo el agente con su estado actual (resumen del turno o motivo del bloqueo). Ausente si no lo dijo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texto: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: u64,
    pub from: u32,
    pub from_name: String,
    /// "done", "failed" o "exited".
    pub kind: String,
    pub summary: String,
    pub age_secs: u64,
    pub acked: bool,
}

/// Ruta del socket: `$GALGO_SOCKET` o `~/.galgo/galgo.sock`.
pub fn socket_path() -> PathBuf {
    if let Ok(p) = std::env::var("GALGO_SOCKET") {
        return p.into();
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".into());
    PathBuf::from(home).join(".galgo").join("galgo.sock")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un tramo sin estilo es solo su texto; los valores por defecto no se escriben, pero se leen.
    #[test]
    fn tramo_compacto() {
        let plain = Run { t: "x".into(), fg: Color::Default, bg: Color::Default, bold: false, italic: false, underline: false, inverse: false, dim: false, strike: false, blink: false, ..Default::default() };
        assert_eq!(serde_json::to_string(&plain).unwrap(), r#"{"t":"x"}"#);
        let styled = Run { fg: Color::Idx(1), bold: true, ..plain.clone() };
        assert_eq!(serde_json::to_string(&styled).unwrap(), r#"{"t":"x","fg":{"Idx":1},"bold":true}"#);
        let back: Run = serde_json::from_str(r#"{"t":"x"}"#).unwrap();
        assert_eq!(back, plain);
    }

    /// `since` solo viaja cuando el cliente lo pide; los clientes viejos no lo envían.
    #[test]
    fn since_solo_si_se_pide() {
        let sin = Request::Snapshot { pane: "p".into(), offset: 0, since: None };
        assert!(!serde_json::to_string(&sin).unwrap().contains("since"));
        let con = Request::Snapshot { pane: "p".into(), offset: 0, since: Some(7) };
        assert!(serde_json::to_string(&con).unwrap().contains(r#""since":7"#));
        let viejo: Request = serde_json::from_str(r#"{"op":"snapshot","pane":"p"}"#).unwrap();
        assert!(matches!(viejo, Request::Snapshot { since: None, offset: 0, .. }));
    }
}

/// Agrupa los paneles por workspace, en orden alfabético; los que no tienen workspace van al final.
/// Dentro de cada grupo, el orden de la lista se conserva.
pub fn group_by_workspace(panes: &[PaneInfo]) -> Vec<(Option<String>, Vec<&PaneInfo>)> {
    let mut groups: Vec<(Option<String>, Vec<&PaneInfo>)> = Vec::new();
    for p in panes {
        match groups.iter_mut().find(|(w, _)| *w == p.workspace) {
            Some((_, list)) => list.push(p),
            None => groups.push((p.workspace.clone(), vec![p])),
        }
    }
    groups.sort_by(|a, b| match (&a.0, &b.0) {
        (Some(x), Some(y)) => x.cmp(y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });
    groups
}

#[cfg(test)]
mod tests_grupos {
    use super::*;

    fn pane(id: u32, name: &str, ws: Option<&str>) -> PaneInfo {
        PaneInfo {
            mcp_sin_sesion: vec![], propietario: None, huerfana: false,
            id,
            name: name.into(),
            status: Status::Idle,
            manager: None,
            cmd: vec![],
            unacked: 0,
            oldest_unacked_secs: None,
            orphan: false,
            waiting_on: None,
            waiting_secs: None,
            workspace: ws.map(String::from),
            cwd: None,
            programa: None, titulo_osc: None,
            usage: None,
            title: None,
            agent: false, hooked: false, frenado: false, resultado_pendiente: None,
            estado_desde: None,
            texto: None,
            resuelto_para_agente: false,
            retomable: false, retomar_agente: None, retomar_motivo: None,
        }
    }

    #[test]
    fn agrupa_por_workspace_en_orden_y_deja_los_sin_workspace_al_final() {
        let panes = vec![
            pane(1, "a", Some("inventia/cotizacion")),
            pane(2, "b", None),
            pane(3, "c", Some("galgo/main")),
            pane(4, "d", Some("inventia/cotizacion")),
        ];
        let groups = group_by_workspace(&panes);
        let names: Vec<Option<&str>> = groups.iter().map(|(w, _)| w.as_deref()).collect();
        assert_eq!(names, vec![Some("galgo/main"), Some("inventia/cotizacion"), None]);
        // Dentro de un grupo se conserva el orden de la lista.
        let cot: Vec<u32> = groups[1].1.iter().map(|p| p.id).collect();
        assert_eq!(cot, vec![1, 4]);
    }

    #[test]
    fn lista_vacia_no_tiene_grupos() {
        assert!(group_by_workspace(&[]).is_empty());
    }
}

#[cfg(test)]
mod watch_proto_tests {
    use super::*;

    /// El pedido de suscripción tiene el formato del protocolo: `{"op":"watch","pane":...}`.
    #[test]
    fn watch_se_lee_del_protocolo() {
        let req: Request = serde_json::from_str(r#"{"op":"watch","pane":"3"}"#).unwrap();
        assert!(matches!(req, Request::Watch { ref pane, push: false, diff: false } if pane == "3"));
        let con_vista: Request = serde_json::from_str(r#"{"op":"watch","pane":"3","push":true}"#).unwrap();
        assert!(matches!(con_vista, Request::Watch { push: true, .. }), "push se lee; un cliente antiguo (sin push) sigue siendo válido");
    }
}

#[cfg(test)]
mod build_tests {
    /// El identificador de build es de 16 cifras hexadecimales y es el mismo en todo el código de galgo.
    #[test]
    fn el_build_es_un_hash_hexadecimal_de_16_cifras() {
        let b = super::build_actual();
        assert_eq!(b.len(), 16);
        assert!(b.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
