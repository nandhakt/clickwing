// Phase 0 throwaway. Prints what a Claude Code stream-json run reported, without personal values:
// event types, what the init message lists (tools, MCP servers, plugins, agents, skills, commands),
// hook events, tool calls, and the result line.
import { readFileSync } from "node:fs";

const lines = (p) => readFileSync(p, "utf8").split("\n").filter(Boolean).map((l) => { try { return JSON.parse(l); } catch { return { type: "unparseable" }; } });
const ev = lines(process.argv[2]);
const stub = process.argv[3] ? lines(process.argv[3]) : [];

const count = {};
for (const e of ev) { const k = e.subtype ? `${e.type}/${e.subtype}` : e.type; count[k] = (count[k] ?? 0) + 1; }
console.log("events:", JSON.stringify(count));

const init = ev.find((e) => e.type === "system" && e.subtype === "init");
if (init) {
  console.log("init keys:", Object.keys(init).join(", "));
  console.log("init.tools:", JSON.stringify(init.tools));
  console.log("init.mcp_servers:", JSON.stringify(init.mcp_servers));
  for (const k of ["plugins", "agents", "skills", "slash_commands", "hooks"]) {
    const v = init[k];
    if (v !== undefined) console.log(`init.${k}: ${Array.isArray(v) ? v.length + " " + JSON.stringify(v.map((x) => (typeof x === "string" ? x : x.name ?? "?")).slice(0, 12)) : JSON.stringify(v).slice(0, 200)}`);
  }
  console.log("init.permissionMode:", init.permissionMode, "| model:", init.model, "| apiKeySource:", init.apiKeySource);
} else console.log("NO init message");

const hooks = ev.filter((e) => /hook/i.test(`${e.type}/${e.subtype ?? ""}`));
console.log("hook events:", hooks.length, JSON.stringify([...new Set(hooks.map((h) => `${h.subtype}:${h.hook_event ?? h.hook_event_name ?? "?"}:${h.hook_name ?? "?"}`))]));

const uses = ev.flatMap((e) => (e.type === "assistant" ? (e.message?.content ?? []).filter((c) => c.type === "tool_use").map((c) => c.name) : []));
console.log("tool_use:", JSON.stringify(uses));
const texts = ev.flatMap((e) => (e.type === "assistant" ? (e.message?.content ?? []).filter((c) => c.type === "text").map((c) => c.text) : []));
console.log("assistant text:", JSON.stringify(texts.join(" ").slice(0, 300)));

const res = ev.find((e) => e.type === "result");
if (res) console.log("result:", JSON.stringify({ subtype: res.subtype, is_error: res.is_error, duration_ms: res.duration_ms, duration_api_ms: res.duration_api_ms, num_turns: res.num_turns, permission_denials: res.permission_denials?.length }));
console.log("stub saw:", JSON.stringify(stub.map((s) => (s.method === "tools/call" ? `call:${s.params?.name}` : s.method))));
