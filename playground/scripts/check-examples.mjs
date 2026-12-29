// Checks the examples of the playground with the same registry as the page (src/decls.json): no diagnostics, every file
// already formatted, dialect files lowered with spans and line numbers that fit (the panel beside the editor), and a
// short run (answering stops with defaults and sketch frames with idle ticks) without errors.
// The files of an example are named and configured as the page does (src/examples.ts, src/main.ts). Needs src/pkg (npm
// run wasm).
import { readFileSync } from "node:fs";
import { initSync, Yomi } from "../src/pkg/yomi_wasm.js";

const src = new URL("../src/", import.meta.url);
initSync({ module: readFileSync(new URL("pkg/yomi_wasm_bg.wasm", src)) });
const decls = readFileSync(new URL("decls.json", src), "utf8");
const examples = JSON.parse(readFileSync(new URL("examples/index.json", src), "utf8"));
// The templates of `yomi new` that the page offers (src/templates.ts), as examples of one file each.
const templates = new URL("../../crates/yomi-cli/src/commands/new/", import.meta.url);
for (const lang of ["en", "ja"]) {
  for (const [kind, file] of [["game", "main.yomi"], ["script", "main.script.yomi"], ["lib", "lib.yomi"]]) {
    // A library has no start label to run
    examples.push({ id: `template:${lang}:${kind}`, file, url: new URL(`${lang}/${kind}/${file}`, templates), noRun: kind === "lib" });
  }
  // The files of "Add a file" (the templates of `yomi new --file`), named as the page fills them in
  for (const [kind, file] of [["module", "module.yomi"], ["script", "script.script.yomi"]]) {
    examples.push({ id: `template:${lang}:file:${kind}`, file, url: new URL(`${lang}/file/${file}`, templates), noRun: true });
  }
}
const MAX_STOPS = 300;

const idleTick = (dt) => ({
  dt,
  input: {
    mouse: null, mouse_down: [], mouse_pressed: [], mouse_released: [], keys_down: [], keys_pressed: [],
    keys_released: [], text: "", wheel: 0, pads_down: [], pads_pressed: [], pads_released: [],
    left_stick: { x: 0, y: 0 }, right_stick: { x: 0, y: 0 }, preedit: "",
  },
});

function answerFor(stop) {
  const args = stop.args ?? [];
  switch (stop.command) {
    case "ui::choose": return 0;
    case "input::integer": return args[1];
    case "input::text": return args[1];
    case "input::confirm": return true;
    case "ui::show": return "Dismissed";
    case "frame::next":
    case "frame::tick": return idleTick(1 / 60);
    default: return null;
  }
}

// The module, kind and dialect of a file name (src/examples.ts moduleOf).
function moduleOf(file) {
  const [, module, dsl] = /^([\p{L}_][\p{L}\p{N}_]*)(?:\.([\p{L}_][\p{L}\p{N}_]*))?\.yomi$/u.exec(file);
  if (dsl === undefined) return { module, kind: "core" };
  if (dsl === "script") return { module, kind: "script" };
  return { module, kind: "dialect", dialect: dsl };
}

const EMBED_HEAD = /^[ \t]*script[ \t]+([\p{L}_][\p{L}\p{N}_]*)[ \t]*\{[ \t]*(\/\/.*)?$/gmu;

let failed = 0;
for (const ex of examples) {
  const paths = ex.files ?? [ex.file];
  const sources = paths.map((path) => {
    const m = moduleOf(path.slice(path.lastIndexOf("/") + 1));
    // An example of one file is the module `main`.
    const url = ex.url ?? new URL(`examples/${path}`, src);
    return { ...m, name: ex.files ? m.module : "main", text: readFileSync(url, "utf8").replaceAll("PACKAGE_NAME", "my_app").replace(/MODULE_(USE|NAME|LAST)/g, "main") };
  });
  const cores = new Set(sources.filter((s) => s.kind === "core").map((s) => s.name));
  // The dialects of dialect files and of block embeddings (`script <dialect> {` lines; src/main.ts dialects)
  const embedded = (s) => (s.kind === "core" ? [...s.text.matchAll(EMBED_HEAD)].map((m) => m[1]) : []);
  const used = sources.flatMap((s) => (s.dialect ? [s.dialect] : embedded(s)));
  const dialects = Object.fromEntries(used.filter((d) => cores.has(d)).map((d) => [d, d]));
  const yomi = new Yomi({ lang: "en", decls, dialects });
  const start = sources.length > 1 ? "main::start" : undefined;
  const name = paths.join(", ");
  try {
    const ds = yomi.check(sources);
    if (ds.length > 0) throw new Error(ds.map((d) => `${d.module}:${d.line}:${d.col} [${d.code}] ${d.message}`).join("\n"));
    for (const s of sources) {
      if (yomi.format(sources, s.name) !== s.text) throw new Error(`${s.name}: not formatted (the Format button changes it)`);
    }
    for (const s of sources.filter((s) => s.kind === "dialect" || embedded(s).length > 0)) {
      const l = yomi.dialectLower(sources, s.name);
      if (!l || l.core === "") throw new Error(`${s.name}: lowered to nothing`);
      if (l.problems.length + l.mappingErrors.length > 0) throw new Error(`${s.name}: ${[...l.problems.map((p) => p.message), ...l.mappingErrors].join("; ")}`);
    }
    // The "Quality" view (src/quality-view.ts)
    const report = yomi.report(sources, { start, maxStates: 100 });
    const bad = report.checks.filter((c) => ["check", "format", "tests"].includes(c.name) && !["pass", "none"].includes(c.status));
    if (bad.length > 0) throw new Error(`report: ${JSON.stringify(bad)}`);
    const program = yomi.compile(sources);
    if (ex.noRun) {
      const failedTests = program.runTests().filter((t) => !t.ok);
      if (failedTests.length > 0) throw new Error(failedTests.map((t) => `${t.name}: ${t.error?.message}`).join("\n"));
      console.log(`ok ${name} (tests)`);
      continue;
    }
    const run = program.start({ seed: 1, start });
    let stops = 0;
    for (; stops < MAX_STOPS; stops++) {
      const s = run.next();
      if (s.kind !== "stop") break;
      for (const w of run.waiting()) run.resumeFiber(w.fiber, answerFor(w));
    }
    console.log(`ok ${name} (${stops} stops)`);
  } catch (e) {
    failed++;
    console.error(`FAILED ${name}\n${e.message}`);
  } finally {
    yomi.free();
  }
}
if (failed > 0) process.exit(1);
