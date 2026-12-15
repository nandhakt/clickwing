// Same loop as bench.c, one driver process per command. Usage: cli-bench.mjs <agent-desktop> <runs>
import { execFileSync } from "node:child_process";
const [cli, runs = "20"] = process.argv.slice(2);
const run = (...args) => {
  const t = performance.now();
  const out = JSON.parse(execFileSync(cli, args, { encoding: "utf8" }));
  return [out, performance.now() - t];
};
const find = (n, name) => (n.name === name ? n : (n.children ?? []).map((c) => find(c, name)).find(Boolean));
const stat = (what, v) => {
  v.sort((a, b) => a - b);
  const f = (x) => x.toFixed(1);
  console.log(`${what.padEnd(28)} n=${v.length}  min ${f(v[0])}  median ${f(v[v.length >> 1])}  p95 ${f(v[Math.min(v.length - 1, Math.floor(v.length * 0.95))])}  max ${f(v.at(-1))} ms`);
};
const snap = [], click = [], lease = [];
for (let i = 0; i < +runs; i++) {
  const [s, ts] = run("snapshot", "--app", "FixtureApp", "-i", "--compact");
  snap.push(ts);
  const [c, tc] = run("click", find(s.data.tree, "Save").ref_id);
  if (!c.ok) throw new Error(JSON.stringify(c));
  click.push(tc);
  lease.push(JSON.stringify(c).match(/"lease_hold_ms":(\d+(\.\d+)?)/)?.[1] ?? -1);
  if (i === 0) console.log("first click:", JSON.stringify(c));
}
stat("snapshot (CLI)", snap);
stat("click (CLI)", click);
stat("  of which lease_hold_ms", lease.map(Number));
