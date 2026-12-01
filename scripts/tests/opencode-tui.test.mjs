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

/** Un `galgo` falso: anota cada aviso en `log` y responde `pull` con `respuesta` (si la hay). */
function galgoFalso(dir, respuesta) {
  const log = join(dir, "log.txt");
  const exe = join(dir, "galgo");
  writeFileSync(exe, `#!/usr/bin/env node
const fs = require("node:fs");
let s = ""; process.stdin.on("data", (c) => (s += c)); process.stdin.on("end", () => {
  fs.appendFileSync(${JSON.stringify(log)}, s + "\\n");
  if (JSON.parse(s).type === "pull" && ${JSON.stringify(respuesta ?? "")}) process.stdout.write(${JSON.stringify(respuesta ?? "")});
});`);
  chmodSync(exe, 0o755);
  return { exe, log };
}

/** Una API de TUI falsa: sesión s1 (raíz) con su estado, la ruta visible y el bus de eventos. */
function apiFalsa({ estado = "idle", falla = false } = {}) {
  const oyentes = [];
  const prompts = [];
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
      ui: { router: { current: () => ({ type: "session", sessionID: "s1" }) } },
      client: { session: { prompt: async (args) => { if (falla) throw new Error("sin sesión"); prompts.push(args); } } },
      lifecycle: { onDispose: (fn) => { apagado = fn; } },
    },
    emitir: (type, data) => { for (const cb of oyentes) cb({ details: { type, data } }); },
    prompts,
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

test("avisa que está listo al arrancar y reporta la ejecución en orden", async () => {
  const dir = mkdtempSync(join(tmpdir(), "galgo-oc-tui-"));
  const galgo = galgoFalso(dir, "");
  const plug = await cargar(galgo);
  const t = apiFalsa();
  plug.setup(t.api);
  t.emitir("session.execution.started", { sessionID: "s1" });
  t.emitir("session.execution.succeeded", { sessionID: "s1" });
  t.emitir("session.execution.failed", { sessionID: "s1", error: { message: "cuota" } });
  await esperar(1500);
  assert.deepEqual(leer(galgo.log).map((p) => p.type), ["ready", "execution_started", "execution_succeeded", "execution_failed"]);
  assert.equal(leer(galgo.log)[3].error, "cuota");
  t.apagar();
});

test("una ejecución de un subagente no cierra la tarea del panel", async () => {
  const dir = mkdtempSync(join(tmpdir(), "galgo-oc-tui-"));
  const galgo = galgoFalso(dir, "");
  const plug = await cargar(galgo);
  const t = apiFalsa();
  plug.setup(t.api);
  t.emitir("session.execution.succeeded", { sessionID: "hija" });
  await esperar(1500);
  assert.deepEqual(leer(galgo.log).map((p) => p.type), ["ready"], "la hija no se reporta como fin del panel");
  t.apagar();
});

test("los permisos abiertos bloquean; solo al cerrarse todos se avisa de que sigue", async () => {
  const dir = mkdtempSync(join(tmpdir(), "galgo-oc-tui-"));
  const galgo = galgoFalso(dir, "");
  const plug = await cargar(galgo);
  const t = apiFalsa();
  plug.setup(t.api);
  t.emitir("permission.asked", { id: "p1", sessionID: "s1" });
  t.emitir("permission.asked", { id: "p2", sessionID: "s1" });
  t.emitir("permission.replied", { requestID: "p1", sessionID: "s1" });
  t.emitir("permission.replied", { requestID: "p2", sessionID: "s1" });
  await esperar(1500);
  const tipos = leer(galgo.log).map((p) => p.type);
  assert.deepEqual(tipos, ["ready", "permission_asked", "permission_asked", "permission_replied"], "un solo aviso al cerrarse el último");
  t.apagar();
});

test("cuando la sesión está libre, pide y entrega por la cola, sin escribir en el borrador", async () => {
  const dir = mkdtempSync(join(tmpdir(), "galgo-oc-tui-"));
  const galgo = galgoFalso(dir, "Tarea #1 de jefe: revisa el README");
  const plug = await cargar(galgo);
  const t = apiFalsa({ estado: "idle" });
  plug.setup(t.api);
  await esperar(3400);
  assert.deepEqual(t.prompts, [{ sessionID: "s1", text: "Tarea #1 de jefe: revisa el README", delivery: "queue" }]);
  assert.ok(leer(galgo.log).some((p) => p.type === "pull"), "pidió a galgo lo siguiente");
  t.apagar();
});

test("con la sesión en ejecución no pide nada", async () => {
  const dir = mkdtempSync(join(tmpdir(), "galgo-oc-tui-"));
  const galgo = galgoFalso(dir, "Tarea #2");
  const plug = await cargar(galgo);
  const t = apiFalsa({ estado: "running" });
  plug.setup(t.api);
  await esperar(3400);
  assert.equal(t.prompts.length, 0);
  assert.ok(!leer(galgo.log).some((p) => p.type === "pull"), "no pide mientras trabaja");
  t.apagar();
});

test("con un permiso abierto no pide nada", async () => {
  const dir = mkdtempSync(join(tmpdir(), "galgo-oc-tui-"));
  const galgo = galgoFalso(dir, "Tarea #3");
  const plug = await cargar(galgo);
  const t = apiFalsa({ estado: "idle" });
  plug.setup(t.api);
  t.emitir("permission.asked", { id: "p1", sessionID: "s1" });
  await esperar(3400);
  assert.equal(t.prompts.length, 0, "con permiso abierto no se entrega");
  t.apagar();
});

test("si la TUI no puede aceptar la entrega, lo informa como fallo (la tarea no se pierde en silencio)", async () => {
  const dir = mkdtempSync(join(tmpdir(), "galgo-oc-tui-"));
  const galgo = galgoFalso(dir, "Tarea #4");
  const plug = await cargar(galgo);
  const t = apiFalsa({ estado: "idle", falla: true });
  plug.setup(t.api);
  await esperar(3400);
  const avisos = leer(galgo.log);
  const fallo = avisos.find((p) => p.type === "delivery_failed");
  assert.ok(fallo && fallo.error.includes("sin sesión"), JSON.stringify(avisos));
  t.apagar();
});

test("sin GALGO_PANE no hace nada", async () => {
  delete process.env.GALGO_PANE;
  const modulo = await import(pathToFileURL(plugin).href + "?t=" + Math.random());
  const t = apiFalsa();
  process.env.GALGO_PANE = "";
  modulo.default.setup(t.api);
  assert.equal(t.escuchas(), 0, "sin panel no escucha nada");
});
