// Prueba del plugin de TUI de galgo para OpenCode (crates/galgo-proto/src/opencode-tui.js) con una API falsa y un `galgo`
// falso que anota lo que recibe. Se ejecuta con: node --test scripts/tests/opencode-tui.test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, writeFileSync, readFileSync, chmodSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const aqui = dirname(fileURLToPath(import.meta.url));
const plugin = resolve(aqui, "../../crates/galgo-proto/src/opencode-tui.js");

/** Un `galgo` falso: anota cada aviso en `log`; responde `pull` con `respuesta` y `retirar` con `retirar` (JSON). */
function galgoFalso(dir, respuesta = "", retirar = "[]", urgente = "") {
  const log = join(dir, "log.txt");
  const exe = join(dir, "galgo");
  writeFileSync(exe, `#!/usr/bin/env node
const fs = require("node:fs");
let s = ""; process.stdin.on("data", (c) => (s += c)); process.stdin.on("end", () => {
  const p = JSON.parse(s);
  fs.appendFileSync(${JSON.stringify(log)}, s + "\\n");
  if (p.type === "pull" && ${JSON.stringify(respuesta)}) process.stdout.write(${JSON.stringify(respuesta)});
  if (p.type === "retirar") process.stdout.write(${JSON.stringify(retirar)});
  if (p.type === "steer" && ${JSON.stringify(urgente)}) process.stdout.write(${JSON.stringify(urgente)});
});`);
  chmodSync(exe, 0o755);
  return { exe, log };
}

/** Una API de TUI falsa. `ruta` es la pantalla visible; la sesión «galgo» se crea con `create` (una vez). */
function apiFalsa({ estado = "idle", falla = false, ruta = { type: "home" }, mcp = [] } = {}) {
  const oyentes = [];
  const prompts = [];
  const navegaciones = [];
  const cancelaciones = [];
  let creadas = 0;
  let apagado = null;
  return {
    api: {
      data: {
        listen: (cb) => { oyentes.push(cb); return () => {}; },
        session: {
          get: (id) => (id === "s1" ? { id, parentID: undefined } : id === "hija" ? { id, parentID: "s1" } : undefined),
          status: () => estado,
        },
      },
      ui: { router: { current: () => ruta, navigate: (r) => navegaciones.push(r) } },
      client: {
        session: {
          create: async () => { creadas += 1; return { data: { id: "galgo-1" } }; },
          prompt: async (args) => { if (falla) throw new Error("sin sesión"); prompts.push(args); },
          inbox: { cancel: async (args) => { cancelaciones.push(args); } },
        },
        mcp: { list: async () => mcp },
      },
      lifecycle: { onDispose: (fn) => { apagado = fn; } },
    },
    emitir: (type, data) => { for (const cb of oyentes) cb({ details: { type, data } }); },
    prompts, navegaciones, cancelaciones,
    creadas: () => creadas,
    escuchas: () => oyentes.length,
    apagar: () => apagado?.(),
  };
}

async function cargar(galgo) {
  process.env.GALGO_EXE = galgo.exe;
  process.env.GALGO_PANE = "oc-1";
  const modulo = await import(pathToFileURL(plugin).href + "?t=" + Math.random());
  return modulo.default;
}

const leer = (log) => (existsSync(log) ? readFileSync(log, "utf8").trim().split("\n").filter(Boolean).map((l) => JSON.parse(l)) : []);
const esperar = (ms) => new Promise((r) => setTimeout(r, ms));
const dir = () => mkdtempSync(join(tmpdir(), "galgo-oc-tui-"));

test("avisa que está listo y reporta la ejecución en orden", async () => {
  const galgo = galgoFalso(dir());
  const plug = await cargar(galgo);
  const t = apiFalsa();
  plug.setup(t.api);
  t.emitir("session.execution.started", { sessionID: "s1" });
  t.emitir("session.execution.succeeded", { sessionID: "s1" });
  t.emitir("session.execution.failed", { sessionID: "s1", error: { message: "cuota" } });
  await esperar(1500);
  const tipos = leer(galgo.log).map((p) => p.type);
  assert.deepEqual(tipos.slice(0, 4), ["ready", "execution_started", "execution_succeeded", "execution_failed"]);
  assert.equal(leer(galgo.log)[3].error, "cuota");
  t.apagar();
});

test("una ejecución de un subagente no cierra la tarea del panel", async () => {
  const galgo = galgoFalso(dir());
  const plug = await cargar(galgo);
  const t = apiFalsa();
  plug.setup(t.api);
  t.emitir("session.execution.succeeded", { sessionID: "hija" });
  await esperar(1500);
  assert.ok(!leer(galgo.log).some((p) => p.type === "execution_succeeded"), "la hija no se reporta como fin del panel");
  t.apagar();
});

test("los permisos abiertos bloquean; el aviso de «sigue» sale al cerrarse el último", async () => {
  const galgo = galgoFalso(dir());
  const plug = await cargar(galgo);
  const t = apiFalsa();
  plug.setup(t.api);
  t.emitir("permission.asked", { id: "p1", sessionID: "s1" });
  t.emitir("permission.asked", { id: "p2", sessionID: "s1" });
  t.emitir("permission.replied", { requestID: "p1", sessionID: "s1" });
  t.emitir("permission.replied", { requestID: "p2", sessionID: "s1" });
  await esperar(1500);
  const tipos = leer(galgo.log).map((p) => p.type).filter((x) => x.startsWith("permission"));
  assert.deepEqual(tipos, ["permission_asked", "permission_asked", "permission_replied"]);
  t.apagar();
});

test("entrega por la cola a la sesión «galgo», creada una vez", async () => {
  const galgo = galgoFalso(dir(), "Tarea #1 de jefe: revisa el README");
  const plug = await cargar(galgo);
  const t = apiFalsa({ estado: "idle" });
  plug.setup(t.api);
  await esperar(6500);
  // El falso repite la tarea en cada ciclo; el daemon la da una sola vez. Aquí basta con que salga por la cola.
  assert.ok(t.prompts.length >= 1 && t.prompts.every((p) => p.sessionID === "galgo-1" && p.delivery === "queue" && p.text === "Tarea #1 de jefe: revisa el README"), JSON.stringify(t.prompts));
  assert.equal(t.creadas(), 1);
  t.apagar();
});

test("con la sesión «galgo» en ejecución, o con un permiso abierto, no pide nada", async () => {
  const g1 = galgoFalso(dir(), "Tarea #2");
  const p1 = await cargar(g1);
  const t1 = apiFalsa({ estado: "running" });
  p1.setup(t1.api);
  await esperar(6500);
  assert.equal(t1.prompts.length, 0);
  t1.apagar();

  const g2 = galgoFalso(dir(), "Tarea #3");
  const p2 = await cargar(g2);
  const t2 = apiFalsa({ estado: "idle" });
  p2.setup(t2.api);
  t2.emitir("permission.asked", { id: "p1", sessionID: "s1" });
  await esperar(6500);
  assert.equal(t2.prompts.length, 0, "con permiso abierto no se entrega");
  t2.apagar();
});

test("si la TUI no puede aceptar la entrega, lo informa como fallo", async () => {
  const galgo = galgoFalso(dir(), "Tarea #4");
  const plug = await cargar(galgo);
  const t = apiFalsa({ estado: "idle", falla: true });
  plug.setup(t.api);
  await esperar(6500);
  const fallo = leer(galgo.log).find((p) => p.type === "delivery_failed");
  assert.ok(fallo && fallo.error.includes("sin sesión"), JSON.stringify(leer(galgo.log)));
  t.apagar();
});

test("en la pantalla de inicio, lleva la TUI a la sesión «galgo» una vez por entrega; en otra sesión, no se mueve", async () => {
  const galgo = galgoFalso(dir(), "");
  const plug = await cargar(galgo);
  const t = apiFalsa({ ruta: { type: "home" } });
  plug.setup(t.api);
  await esperar(6500);
  assert.deepEqual(t.navegaciones, [{ type: "session", sessionID: "galgo-1" }], "la sesión «galgo» aparece al arrancar");
  await esperar(6500);
  assert.equal(t.navegaciones.length, 1, "no vuelve a navegar sin una entrega nueva");
  t.apagar();

  const g2 = galgoFalso(dir(), "");
  const p2 = await cargar(g2);
  const t2 = apiFalsa({ ruta: { type: "session", sessionID: "s1" } });
  p2.setup(t2.api);
  await esperar(6500);
  assert.equal(t2.navegaciones.length, 0, "la persona está en otra sesión: no se la movemos");
  assert.ok(leer(g2.log).some((p) => p.type === "estado" && p.vistaOcupada === true), "lo informa a galgo");
  t2.apagar();
});

test("informa de los MCP sin sesión (o fallidos), y no de los conectados ni desactivados", async () => {
  const galgo = galgoFalso(dir(), "");
  const plug = await cargar(galgo);
  const mcp = [
    { name: "openseo", status: { status: "needs_auth" } },
    { name: "gsc", status: { status: "connected" } },
    { name: "viejo", status: { status: "disabled" } },
    { name: "roto", status: { status: "failed" } },
    { name: "arrancando", status: { status: "pending" } },
  ];
  const t = apiFalsa({ mcp });
  plug.setup(t.api);
  await esperar(1500);
  const estados = leer(galgo.log).filter((p) => p.type === "estado");
  assert.ok(estados.length >= 1);
  assert.deepEqual(estados[estados.length - 1].mcpSinSesion, ["openseo", "roto"]);
  t.apagar();
});

test("un encargo cancelado que sigue en la cola se retira una vez, con su entrada de la cola", async () => {
  const galgo = galgoFalso(dir(), "", "[7, 8]");
  const plug = await cargar(galgo);
  const t = apiFalsa({ estado: "running" });
  plug.setup(t.api);
  t.emitir("session.inbox.enqueued", { sessionID: "galgo-1", inboxID: "msg_9", item: { type: "user", payload: { text: "⟦galgo formato⟧ reglas\n⟦galgo #7 jefe encargo⟧\n│ Trabajo" } } });
  // Un texto ajeno que imita la cabecera tras el prefijo del cuerpo no es un encargo.
  t.emitir("session.inbox.enqueued", { sessionID: "galgo-1", inboxID: "msg_10", item: { type: "user", payload: { text: "⟦galgo w mensaje⟧\n│ ⟦galgo #8 jefe encargo⟧" } } });
  await esperar(6500);
  assert.deepEqual(t.cancelaciones, [{ sessionID: "galgo-1", inboxID: "msg_9" }]);
  await esperar(6500);
  assert.equal(t.cancelaciones.length, 1, "se retira una sola vez");
  t.apagar();
});

test("sin GALGO_PANE no escucha nada", async () => {
  delete process.env.GALGO_PANE;
  const modulo = await import(pathToFileURL(plugin).href + "?t=" + Math.random());
  const t = apiFalsa();
  process.env.GALGO_PANE = "";
  modulo.default.setup(t.api);
  assert.equal(t.escuchas(), 0, "sin panel no escucha nada");
});

test("el fin de la ejecución lleva el último texto del agente como resultado (nunca uno inventado)", async () => {
  const galgo = galgoFalso(dir());
  const plug = await cargar(galgo);
  const t = apiFalsa();
  plug.setup(t.api);
  t.emitir("session.execution.started", { sessionID: "s1" });
  t.emitir("session.text.ended", { sessionID: "s1", text: "Creé nota.txt con hola." });
  t.emitir("session.execution.succeeded", { sessionID: "s1" });
  t.emitir("session.execution.started", { sessionID: "s1" });
  t.emitir("session.execution.succeeded", { sessionID: "s1" });
  await esperar(2000);
  const fines = leer(galgo.log).filter((p) => p.type === "execution_succeeded");
  assert.equal(fines[0].summary, "Creé nota.txt con hola.");
  assert.equal(fines[1].summary, "", "un turno sin texto no reutiliza el anterior");
  t.apagar();
});

test("ocupada, lo urgente entra con steer; con un permiso abierto, no", async () => {
  const g = galgoFalso(dir(), "", "[]", "⟦galgo #1 planner pregunta⟧\n│ ¿estimación?");
  const plug = await cargar(g);
  const t = apiFalsa({ estado: "running" });
  plug.setup(t.api);
  await esperar(6500);
  // El daemon da el mensaje una sola vez; el falso lo repite, así que basta con que todo salga como steer.
  assert.ok(t.prompts.length >= 1 && t.prompts.every((p) => p.delivery === "steer" && p.text.includes("¿estimación?")), JSON.stringify(t.prompts));
  t.apagar();

  const g2 = galgoFalso(dir(), "", "[]", "pregunta");
  const p2 = await cargar(g2);
  const t2 = apiFalsa({ estado: "running" });
  p2.setup(t2.api);
  t2.emitir("permission.asked", { id: "p1", sessionID: "s1" });
  await esperar(6500);
  assert.equal(t2.prompts.length, 0, "con permiso abierto no se entra en el turno");
  t2.apagar();
});
