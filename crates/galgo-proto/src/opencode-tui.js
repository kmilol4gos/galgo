// Plugin de TUI de galgo para OpenCode. Lo carga galgo con un directorio de configuración efímero (cli.json), y lo usa solo
// el panel que lo arrancó: GALGO_PANE y GALGO_EXE vienen del entorno del lanzador.
//
// Hace cinco cosas, igual que la extensión de PI en lo que toca al daemon:
//  - Informa de lo que pasa en la sesión (inicio, fin, fallo, permisos) con `galgo hook opencode`.
//  - Pide a galgo lo siguiente para este panel (una tarea o resultados) cuando la sesión está libre, y lo envía con
//    `delivery: "queue"` a la sesión «galgo». La cola no toca el borrador de la persona.
//  - Lleva la TUI a la sesión «galgo» solo si la persona está en la pantalla de inicio: si está en otra sesión, no la mueve
//    y lo informa a galgo.
//  - Informa de sus MCP sin sesión (o fallidos), para que quien delega lo sepa.
//  - Retira de su cola los encargos que galgo ha cancelado antes de que empezaran.
// El daemon no escribe en esta terminal. Si galgo no puede entregar, se informa como fallo.
import { spawn } from "node:child_process";

const GALGO = process.env.GALGO_EXE;
const PANE = process.env.GALGO_PANE;
/** Cada cuánto se mira si hay algo que entregar o retirar. */
const PULL_EVERY_MS = 3000;
/** Cada cuánto se mira el estado de los MCP (además de cuando OpenCode avisa de un cambio). */
const MCP_EVERY_MS = 30000;
/** Tiempo máximo de un aviso o de una petición. Un daemon lento no bloquea la TUI. */
const HOOK_TIMEOUT_MS = 3000;

/** Envía un JSON a `galgo hook opencode` y devuelve lo que imprime (solo lo imprimen `pull` y `retirar`). */
function hook(payload, timeout = HOOK_TIMEOUT_MS) {
  return new Promise((resolve) => {
    try {
      const child = spawn(GALGO, ["hook", "opencode"], { stdio: ["pipe", "pipe", "ignore"] });
      let out = "";
      let finished = false;
      const finish = (text) => { if (!finished) { finished = true; clearTimeout(timer); resolve(text); } };
      const timer = setTimeout(() => { child.kill("SIGKILL"); finish(""); }, timeout);
      child.stdout.on("data", (chunk) => { out += String(chunk); });
      child.on("error", () => finish(""));
      child.on("close", () => finish(out.trim()));
      child.stdin.on("error", () => {});
      child.stdin.end(JSON.stringify(payload));
    } catch { resolve(""); }
  });
}

export default {
  id: "galgo",
  setup(api) {
    if (!GALGO || !PANE) return;
    let disposed = false;
    // Permisos abiertos (por id). Mientras haya alguno, no se entrega nada.
    const abiertos = new Set();
    let pidiendo = false;
    // Los avisos salen en orden, uno detrás de otro.
    let cola = Promise.resolve();
    const enviar = (payload) => { cola = cola.then(() => hook(payload)); };
    // Último texto de cada sesión raíz en su turno: es el resultado que se da si el agente no cierra su tarea.
    const ultimoTexto = new Map();

    // La sesión raíz de una sesión (las hijas, de subagentes, cuentan para la raíz).
    const raiz = (id) => {
      const vistos = new Set();
      while (typeof id === "string" && !vistos.has(id)) {
        vistos.add(id);
        const sesion = api.data.session.get(id);
        if (!sesion || !sesion.parentID) return id;
        id = sesion.parentID;
      }
      return id;
    };
    const esHija = (id) => Boolean(api.data.session.get(id)?.parentID);

    // La sesión en uso se avisa a galgo cada vez que cambia: es la que se retoma tras reiniciar (`opencode --session`).
    // OpenCode no acepta un id elegido al arrancar (crea el suyo), así que solo él puede decir cuál es.
    let sesionAvisada;
    const avisarSesion = (id) => {
      if (typeof id === "string" && id && id !== sesionAvisada) {
        sesionAvisada = id;
        enviar({ type: "sesion", sessionID: id });
      }
    };

    // La sesión «galgo»: donde van los encargos. Si la TUI abrió una sesión (galgo la retomó con `--session`), es esa;
    // si no, se crea una vez.
    let sesionGalgo;
    const sesionDestino = async () => {
      if (!sesionGalgo) {
        const ruta = api.ui.router.current();
        if (ruta?.type === "session" && typeof ruta.sessionID === "string") {
          sesionGalgo = raiz(ruta.sessionID);
        } else {
          const creada = await api.client.session.create({ title: "galgo" });
          sesionGalgo = creada?.data?.id ?? creada?.id;
        }
        avisarSesion(sesionGalgo);
      }
      return sesionGalgo;
    };

    // Lo que se informa a galgo del estado de esta TUI (solo se envía si cambia).
    let mcpSinSesion = [];
    let vistaOcupada = false;
    let ultimoEstado = "";
    const informarEstado = () => {
      const estado = JSON.stringify({ mcpSinSesion, vistaOcupada });
      if (estado !== ultimoEstado) {
        ultimoEstado = estado;
        enviar({ type: "estado", mcpSinSesion, vistaOcupada });
      }
    };

    // Lleva la TUI a la sesión «galgo» solo desde la pantalla de inicio, y solo cuando hay una entrega nueva (así no pelea
    // con la persona si vuelve a la pantalla de inicio). Si está en otra sesión, no se mueve.
    let navegarPendiente = true;
    const mirarVista = () => {
      const ruta = api.ui.router.current();
      if (ruta?.type === "session" && typeof ruta.sessionID === "string") {
        vistaOcupada = Boolean(sesionGalgo) && raiz(ruta.sessionID) !== sesionGalgo;
        avisarSesion(raiz(ruta.sessionID));
      } else {
        vistaOcupada = false;
        if (sesionGalgo && navegarPendiente) {
          navegarPendiente = false;
          try { api.ui.router.navigate({ type: "session", sessionID: sesionGalgo }); } catch { /* sin navegación, sigue en segundo plano */ }
        }
      }
      informarEstado();
    };

    const refrescarMcp = async () => {
      try {
        const r = await api.client.mcp.list();
        const lista = Array.isArray(r) ? r : (r?.data ?? []);
        // «pending» es un MCP que aún conecta: no es falta de sesión. Cuando conecta, OpenCode avisa y se vuelve a mirar.
        mcpSinSesion = lista.filter((m) => !["connected", "disabled", "pending"].includes(m?.status?.status)).map((m) => String(m.name));
        informarEstado();
      } catch { /* sin lista de MCP, no se informa nada nuevo */ }
    };

    // Encargos en la cola de la sesión «galgo» (tarea → id de entrada), para poder retirarlos si se cancelan.
    const enCola = new Map();

    const unsubscribe = api.data.listen(({ details: event }) => {
      if (disposed || !event) return;
      const data = event.data;
      if (data == null) return;
      switch (event.type) {
        case "session.execution.started":
          if (!esHija(data.sessionID)) { ultimoTexto.delete(data.sessionID); avisarSesion(data.sessionID); enviar({ type: "execution_started", sessionID: data.sessionID }); }
          break;
        case "session.text.ended":
          if (!esHija(data.sessionID) && typeof data.text === "string") ultimoTexto.set(data.sessionID, data.text);
          break;
        case "session.execution.succeeded":
          if (!esHija(data.sessionID)) {
            enviar({ type: "execution_succeeded", summary: ultimoTexto.get(data.sessionID) ?? "", sessionID: data.sessionID });
          }
          break;
        case "session.execution.failed":
          if (!esHija(data.sessionID)) enviar({ type: "execution_failed", error: String(data.error?.message ?? data.error ?? "") });
          break;
        case "session.execution.interrupted":
          if (!esHija(data.sessionID)) enviar({ type: "execution_interrupted" });
          break;
        case "session.inbox.enqueued": {
          const texto = String(data.item?.payload?.text ?? "");
          // La cabecera de un encargo de galgo, en su propia línea (puede ir tras las reglas del formato).
          const tarea = texto.match(/^⟦galgo #(\d+) \S+ encargo⟧/m);
          if (tarea && data.inboxID) enCola.set(Number(tarea[1]), { sessionID: data.sessionID, inboxID: data.inboxID });
          break;
        }
        case "session.inbox.delivered":
          for (const [tarea, entrada] of enCola) if (entrada.inboxID === data.inboxID) enCola.delete(tarea);
          break;
        case "mcp.status.changed":
          void refrescarMcp();
          break;
        case "permission.asked":
          abiertos.add(String(data.id ?? data.requestID ?? ""));
          enviar({ type: "permission_asked" });
          break;
        case "permission.replied": {
          abiertos.delete(String(data.requestID ?? data.id ?? ""));
          if (abiertos.size === 0) enviar({ type: "permission_replied" });
          break;
        }
        default:
          break;
      }
    });

    // Quita de la cola lo que galgo ha cancelado. Si ya empezó (no está en la cola), no se puede retirar: se queda.
    const retirarCancelados = async () => {
      const ids = JSON.parse((await hook({ type: "retirar" })) || "[]");
      for (const id of ids) {
        const entrada = enCola.get(id);
        if (!entrada) continue;
        enCola.delete(id);
        try { await api.client.session.inbox.cancel({ sessionID: entrada.sessionID, inboxID: entrada.inboxID }); } catch { /* ya recogida */ }
      }
    };

    // Pide lo siguiente cuando la sesión «galgo» está libre y no hay permisos abiertos.
    const pedir = async () => {
      if (disposed || pidiendo) return;
      pidiendo = true;
      try {
        mirarVista();
        await retirarCancelados();
        if (abiertos.size > 0) return;
        const sesion = await sesionDestino();
        if (!sesion) return;
        if (api.data.session.status(sesion) === "running") {
          // Ocupada: lo urgente (preguntas, respuestas, mensajes) entra en su turno en curso, con `steer`. No se hace con un
          // permiso abierto (la persona decide antes), y no toca el borrador: steer va por la API, no por el editor.
          if (abiertos.size === 0) {
            const urgente = await hook({ type: "steer" }, 2000);
            if (urgente) {
              try {
                await api.client.session.prompt({ sessionID: sesion, text: urgente, delivery: "steer" });
              } catch (e) {
                enviar({ type: "delivery_failed", error: String(e?.message ?? e).slice(0, 600) });
              }
            }
          }
          return;
        }
        const texto = await hook({ type: "pull" }, 2000);
        if (texto) {
          try {
            await api.client.session.prompt({ sessionID: sesion, text: texto, delivery: "queue" });
            navegarPendiente = true;
          } catch (e) {
            // El daemon ya dio la tarea por entregada: se informa como fallo para que el manager lo vea.
            enviar({ type: "delivery_failed", error: String(e?.message ?? e).slice(0, 600) });
          }
        }
      } catch {
        // Una petición que falla no tumba la TUI: se reintenta en el siguiente turno del temporizador.
      } finally {
        pidiendo = false;
      }
    };

    const timer = setInterval(() => { void pedir(); }, PULL_EVERY_MS);
    timer.unref?.();
    const mcpTimer = setInterval(() => { void refrescarMcp(); }, MCP_EVERY_MS);
    mcpTimer.unref?.();
    enviar({ type: "ready" });
    void refrescarMcp();
    // Un momento para que la TUI abra la sesión pedida con `--session` (al retomar): así se adopta en lugar de crear otra.
    setTimeout(() => { void sesionDestino().catch(() => {}); }, 1500).unref?.();
    api.lifecycle?.onDispose?.(() => {
      disposed = true;
      clearInterval(timer);
      clearInterval(mcpTimer);
      unsubscribe?.();
    });
  },
};
