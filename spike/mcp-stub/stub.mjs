#!/usr/bin/env node
// Phase 0 throwaway: a 4-tool MCP server over stdio (newline-delimited JSON-RPC).
// It does nothing to the desktop. Every request is appended to the log file given as argv[2],
// so a run proves which tools a harness listed and called. Replaced by bridge/ in M7.
import { appendFileSync } from "node:fs";
import { createInterface } from "node:readline";

const logPath = process.argv[2];
const log = (o) => logPath && appendFileSync(logPath, JSON.stringify({ t: Date.now(), ...o }) + "\n");

const step = {
  type: "object",
  properties: {
    op: { type: "string", enum: ["click", "double_click", "right_click", "type", "set_value", "press", "scroll", "select", "toggle", "expand", "collapse", "focus", "launch", "focus_window", "wait"] },
    ref: { type: "string", pattern: "^@[a-z0-9]+:e[0-9]+$" },
    text: { type: "string", maxLength: 4000 },
    key: { type: "string" },
    direction: { type: "string", enum: ["up", "down", "left", "right"] },
    app: { type: "string" },
    reason: { type: "string", maxLength: 200 },
  },
  required: ["op"],
  additionalProperties: false,
};

const tools = [
  {
    name: "observe",
    description: "Read the current state of an app window as a text tree, or as an image when the tree is not enough.",
    inputSchema: {
      type: "object",
      properties: { app: { type: "string" }, root: { type: "string" }, view: { type: "string", enum: ["tree", "image"], default: "tree" } },
      additionalProperties: false,
    },
  },
  {
    name: "act",
    description: "Run up to 8 steps in order. Returns each result and a fresh tree. Stops at the first step that fails, is refused or needs the person's confirmation.",
    inputSchema: { type: "object", properties: { steps: { type: "array", minItems: 1, maxItems: 8, items: step } }, required: ["steps"], additionalProperties: false },
  },
  {
    name: "annotate",
    description: "Draw on the overlay: outline, arrow, label, checklist.",
    inputSchema: { type: "object", properties: { shapes: { type: "array", items: { type: "object" } } }, required: ["shapes"], additionalProperties: false },
  },
  {
    name: "ask_user",
    description: "Ask the person a short question, with up to 4 choices.",
    inputSchema: {
      type: "object",
      properties: { question: { type: "string", maxLength: 300 }, choices: { type: "array", maxItems: 4, items: { type: "string" } } },
      required: ["question"],
      additionalProperties: false,
    },
  },
];

const tree = { app: "FixtureApp", snapshot_id: "s0stub00", tree: "window \"Fixture\"\n  button \"Save\" @s0stub00:e1\n  textfield \"Name\" @s0stub00:e2" };
const results = {
  observe: () => ({ untrusted_ui_content: tree }),
  act: (a) => ({ results: (a.steps ?? []).map((s) => ({ op: s.op, status: "executed", tier: 2 })), untrusted_ui_content: tree }),
  annotate: () => ({ status: "drawn" }),
  ask_user: () => ({ answer: "dismissed" }),
};

const send = (m) => process.stdout.write(JSON.stringify(m) + "\n");

createInterface({ input: process.stdin }).on("line", (line) => {
  let m;
  try { m = JSON.parse(line); } catch { return; }
  log({ method: m.method, params: m.params });
  if (m.id === undefined) return; // a notification
  if (m.method === "initialize") {
    send({ jsonrpc: "2.0", id: m.id, result: { protocolVersion: m.params?.protocolVersion ?? "2025-06-18", capabilities: { tools: {} }, serverInfo: { name: "clickwing", version: "0.0.0-spike" } } });
  } else if (m.method === "tools/list") {
    send({ jsonrpc: "2.0", id: m.id, result: { tools } });
  } else if (m.method === "tools/call") {
    const run = results[m.params?.name];
    const body = run ? run(m.params.arguments ?? {}) : { status: "invalid" };
    send({ jsonrpc: "2.0", id: m.id, result: { content: [{ type: "text", text: JSON.stringify(body) }], isError: !run } });
  } else if (m.method === "ping") {
    send({ jsonrpc: "2.0", id: m.id, result: {} });
  } else {
    send({ jsonrpc: "2.0", id: m.id, error: { code: -32601, message: "method not found" } });
  }
});
