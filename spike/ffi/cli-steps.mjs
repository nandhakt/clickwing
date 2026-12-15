// Times the other step types through the CLI. Usage: cli-steps.mjs <agent-desktop> <runs>
import { execFileSync } from "node:child_process";
const [cli, runs = "10"] = process.argv.slice(2);
const run = (args, input) => {
  const t = performance.now();
  const out = JSON.parse(execFileSync(cli, args, { encoding: "utf8", input }));
  if (!out.ok) throw new Error(JSON.stringify(out));
  return [out, performance.now() - t];
};
const find = (n, name) => (n.name === name ? n : (n.children ?? []).map((c) => find(c, name)).find(Boolean));
const [s] = run(["snapshot", "--app", "FixtureApp", "-i", "--compact"]);
const ref = (name) => find(s.data.tree, name).ref_id;
const steps = {
  "set-value (stdin)": () => run(["set-value", ref("Name"), "--stdin"], "hello"),
  focus: () => run(["focus", ref("Name")]),
  "press tab": () => run(["press", "tab", "--app", "FixtureApp"]),
  "list-windows": () => run(["list-windows", "--app", "FixtureApp"]),
};
for (const [name, step] of Object.entries(steps)) {
  const v = [], lease = [];
  for (let i = 0; i < +runs; i++) {
    const [out, t] = step();
    v.push(t);
    lease.push(+(JSON.stringify(out).match(/"lease_hold_ms":(\d+)/)?.[1] ?? NaN));
  }
  v.sort((a, b) => a - b); lease.sort((a, b) => a - b);
  console.log(`${name.padEnd(20)} n=${v.length}  median ${v[v.length >> 1].toFixed(1)}  max ${v.at(-1).toFixed(1)} ms  lease_hold median ${lease[lease.length >> 1]}`);
}
