// Plugin de TUI de galgo para OpenCode. Lo carga galgo con un directorio de configuración efímero (cli.json), y lo usa solo
// el panel que lo arrancó: GALGO_PANE y GALGO_EXE vienen del entorno del lanzador.
//
// Hace dos cosas, igual que la extensión de PI:
//  - Informa de lo que pasa en la sesión (inicio, fin, fallo, permisos) con `galgo hook opencode`.
//  - Pide a galgo lo siguiente para este panel (una tarea o resultados) cuando la sesión está libre, y lo envía con
//    `delivery: "queue"`. La cola no toca el borrador de la persona: no se escribe en el editor.
// El daemon no escribe en esta terminal. Si galgo no puede entregar, no se entrega nada y se informa como fallo.
import { spawn } from "node:child_process";

const GALGO = process.env.GALGO_EXE;
const PANE = process.env.GALGO_PANE;
/** Cada cuánto se mira si hay algo que entregar. */
const PULL_EVERY_MS = 3000;
/** Tiempo máximo de un aviso o de una petición. Un daemon lento no bloquea la TUI. */
const HOOK_TIMEOUT_MS = 3000;

/** Envía un JSON a `galgo hook opencode` y devuelve lo que imprime (solo lo imprime la petición `pull`). */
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

    // La sesión raíz de una sesión (las hijas, de subagentes, cuentan para la raíz).
    const raiz = (id) => {
      const vistos = new Set();
      while (typeof id === "string" && !vistos.has(id)) {
        vistos.add(id);
        const sesion = api.data.session.get(id);
        if (!sesion) return id;
        if (!sesion.parentID) return id;
        id = sesion.parentID;
      }
      return id;
    };
    const esHija = (id) => Boolean(api.data.session.get(id)?.parentID);

    const sesionVisible = () => {
      const ruta = api.ui.router.current();
      return ruta?.type === "session" && typeof ruta.sessionID === "string" ? raiz(ruta.sessionID) : undefined;
    };

    // Sin sesión visible (la TUI está en su pantalla de inicio), las tareas van a una sesión «galgo» que se crea una vez.
    let sesionGalgo;
    const sesionDestino = async () => {
      const visible = sesionVisible();
      if (visible) return visible;
      if (!sesionGalgo) {
        const creada = await api.client.session.create({ title: "galgo" });
        sesionGalgo = creada?.data?.id ?? creada?.id;
      }
      return sesionGalgo;
    };

    const unsubscribe = api.data.listen(({ details: event }) => {
      if (disposed || !event) return;
      const data = event.data;
      if (data == null) return;
      switch (event.type) {
        case "session.execution.started":
          if (!esHija(data.sessionID)) enviar({ type: "execution_started" });
          break;
        case "session.execution.succeeded":
          if (!esHija(data.sessionID)) enviar({ type: "execution_succeeded" });
          break;
        case "session.execution.failed":
          if (!esHija(data.sessionID)) enviar({ type: "execution_failed", error: String(data.error?.message ?? data.error ?? "") });
          break;
        case "session.execution.interrupted":
          if (!esHija(data.sessionID)) enviar({ type: "execution_interrupted" });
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

    // Pide lo siguiente cuando la sesión visible está libre y no hay permisos abiertos.
    const pedir = async () => {
      if (disposed || pidiendo || abiertos.size > 0) return;
      pidiendo = true;
      try {
        const sesion = await sesionDestino();
        if (!sesion) return;
        if (api.data.session.status(sesion) === "running") return;
        const texto = await hook({ type: "pull" }, 2000);
        if (texto) {
          try {
            await api.client.session.prompt({ sessionID: sesion, text: texto, delivery: "queue" });
          } catch (e) {
            // El daemon ya dio la tarea por entregada: se informa como fallo para que el manager lo vea.
            enviar({ type: "delivery_failed", error: String(e?.message ?? e).slice(0, 600) });
          }
        }
      } catch {
        // Una sesión que no se puede crear no tumba la TUI: se reintenta en el siguiente turno del temporizador.
      } finally {
        pidiendo = false;
      }
    };

    const timer = setInterval(() => { void pedir(); }, PULL_EVERY_MS);
    timer.unref?.();
    enviar({ type: "ready" });
    api.lifecycle?.onDispose?.(() => {
      disposed = true;
      clearInterval(timer);
      unsubscribe?.();
    });
  },
};
