// Runs the JavaScript API in Node.js. Build first (see README.md):
//   cargo build -p yomi-wasm --target wasm32-unknown-unknown --release
//   wasm-bindgen --target nodejs --out-dir target/yomi-wasm-node target/wasm32-unknown-unknown/release/yomi_wasm.wasm
//   node --test crates/yomi-wasm/tests/node.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import path from "node:path";

const here = path.dirname(fileURLToPath(import.meta.url));
const pkg = process.env.YOMI_WASM_PKG ?? path.join(here, "../../../target/yomi-wasm-node/yomi_wasm.js");
const { Yomi } = createRequire(import.meta.url)(pkg);

const decls = JSON.stringify({
  format: "yomi-decls",
  version: 3,
  commands: [
    { name: "ui::say", kind: "stop", params: [{ name: "text", type: "str" }], returns: null },
    { name: "ui::ask", kind: "stop", params: [{ name: "q", type: "str" }], returns: "int" },
  ],
});

const main = (text) => [{ name: "main", text }];

// @spec: wasm-options.decls wasm-run.stop wasm-value.json
test("runs to stops, saves, loads and resumes", () => {
  const yomi = new Yomi({ decls });
  const program = yomi.compile(main(
    'use std::time\nlabel start {\n  let n = @ui::ask("how many?")\n  @ui::say("${n * 2} ${time::date(2026, 12, 31).add_days(1).format_date()}")\n}\n',
  ));
  const run = program.start({ seed: 1 });
  const first = run.next();
  assert.equal(first.kind, "stop");
  assert.equal(first.command, "ui::ask");
  assert.deepEqual(first.args, ["how many?"]);
  assert.equal(first.position.module, "main");
  assert.equal(first.position.line, 3);
  const bytes = run.save();
  assert.ok(bytes instanceof Uint8Array && bytes.length > 0);

  const loaded = program.load(bytes);
  assert.deepEqual(loaded.next(), first);
  loaded.resume(21);
  assert.deepEqual(loaded.next().args, ["42 2027-01-01"]);
  loaded.resume(null);
  assert.deepEqual(loaded.next(), { kind: "end" });
});

test("fibers stop on their own and are resumed by number", () => {
  const yomi = new Yomi({ decls });
  const program = yomi.compile(main(
    'label guard() -> int {\n  @ui::say("watching")\n  return 1\n}\nlabel start {\n  let f = spawn guard()\n  let n = @ui::ask("how many?")\n  let r = f.join()\n  @ui::say("${n + r.unwrap_or(0)}")\n}\n',
  ));
  const run = program.start();
  const first = run.next();
  assert.equal(first.fiber, 0);
  assert.equal(first.command, "ui::ask");
  const waiting = run.waiting();
  assert.deepEqual(waiting.map((s) => [s.fiber, s.command]), [[0, "ui::ask"], [1, "ui::say"]]);
  assert.equal(waiting[1].position.label, "guard");
  run.resumeFiber(1, null);
  run.resumeFiber(0, 41);
  assert.deepEqual(run.next().args, ["42"]);
  run.resume(null);
  assert.deepEqual(run.next(), { kind: "end" });
});

test("a fiber that fails is told and the others go on", () => {
  const yomi = new Yomi({ decls });
  const program = yomi.compile(main(
    'label guard(n: int) -> int {\n  let x = 1 / n\n  return x\n}\nlabel start {\n  let f = spawn guard(0)\n  let r = f.join()\n  @ui::say("${r}")\n}\n',
  ));
  const run = program.start();
  assert.deepEqual(run.next().args, ["Err(JoinError::Failed(division_by_zero))"]);
  const [failure, ...rest] = run.failedFibers();
  assert.deepEqual(rest, []);
  assert.equal(failure.fiber, 1);
  assert.equal(failure.code, "division_by_zero");
  assert.equal(failure.label, "guard");
  run.resume(null);
  assert.deepEqual(run.next(), { kind: "end" });
  assert.deepEqual(run.failedFibers(), []);
});

test("a command without its target leaves a warning and the run goes on", () => {
  const program = new Yomi({ decls }).compile(main(
    'use present::image\nlabel start {\n  @image::flip("left", true)\n  @ui::say("a")\n}\n',
  ));
  const run = program.start();
  assert.equal(run.next().command, "ui::say");
  const [warning, ...rest] = run.commandWarnings();
  assert.deepEqual(rest, []);
  assert.equal(warning.code, "image.slot_empty");
  assert.deepEqual([warning.fiber, warning.module, warning.label, warning.line], [0, "main", "start", 3]);
  run.resume(null);
  assert.deepEqual(run.next(), { kind: "end" });
  assert.deepEqual(run.commandWarnings(), []);
});

// @spec: wasm-options.lang wasm-types.diagnostic
test("check returns diagnostics in the chosen language", () => {
  const ja = new Yomi({ lang: "ja-JP" });
  const ds = ja.check(main("label start {\n  let x = nope\n}\n"));
  const err = ds.find((d) => d.severity === "error");
  assert.equal(err.code, "unknown_name");
  assert.equal(err.line, 2);
  assert.match(err.message, /宣言されていない/);
  ja.setLang("en");
  assert.match(ja.check(main("label start {\n  let x = nope\n}\n"))[0].message, /unknown name/);
});

// @spec: wasm-error.shape wasm-error.kinds
test("compile errors are thrown as YomiError with diagnostics", () => {
  const yomi = new Yomi({});
  assert.throws(
    () => yomi.compile(main("label start {\n  let x = nope\n}\n")),
    (e) => e.name === "YomiError" && e.kind === "compile" && e.diagnostics[0].code === "unknown_name",
  );
});

// @spec: wasm-value.from-js
test("labels, fns and values of script types", () => {
  const yomi = new Yomi({ decls });
  const program = yomi.compile(main(
    "struct P { x: int, y: int }\nfn add(p: P, k: int) -> P {\n  return P { x: p.x + k, y: p.y + k }\n}\nlabel go(n: int) -> int {\n  return n + 1\n}\n",
  ));
  const run = program.start({ label: "go", args: [41] });
  assert.deepEqual(run.next(), { kind: "returned", value: 42 });
  assert.ok(run.isIdle());
  assert.deepEqual(run.callFn("add", [{ x: 1, y: 2 }, 10]), { x: 11, y: 12 });
  assert.throws(() => run.callFn("add", ["no", 1]), (e) => e.kind === "value");
});

// @spec: wasm-run.runtime-error
test("runtime errors carry the code", () => {
  const yomi = new Yomi({});
  const run = yomi.compile(main("label start {\n  let z = 0\n  let a = 1 / z\n}\n")).start();
  assert.throws(() => run.next(), (e) => e.kind === "runtime" && e.code === "division_by_zero");
});

test("format and bad declarations", () => {
  const yomi = new Yomi({});
  assert.equal(yomi.format(main("label start {\nlet   x = 1\n}\n"), "main"), "label start {\n    let x = 1\n}\n");
  assert.throws(() => new Yomi({ decls: "{" }), (e) => e.kind === "decls");
});

// @spec: wasm-editor.completion-item wasm-editor.signature-help wasm-editor.inlay-hint wasm-editor.outline-item wasm-editor.pos-range wasm-editor.code-action
test("editor queries: completion, hover, signature, hints, definition, rename and fixes", () => {
  const yomi = new Yomi({ decls });
  const text = "struct Item { name: str, count: int }\nfn add(a: int, b: int) -> int {\n  return a + b\n}\nlabel start {\n  let item = Item { name: \"x\", count: 1 }\n  let n = add(1, 2)\n  item.\n  jump nxt\n}\nlabel next {\n  end\n}\n";
  const src = main(text);
  const items = yomi.complete(src, "main", 8, 8);
  assert.ok(items.some((i) => i.label === "count" && i.kind === "field"));
  assert.equal(yomi.hover(src, "main", 7, 7), "```yomi\nn: int\n```");
  const sig = yomi.signatureHelp(main(text.replace("add(1, 2)", "add(1, ")), "main", 7, 18);
  assert.deepEqual(sig.params, ["a: int", "b: int"]);
  assert.equal(sig.active, 1);
  assert.ok(yomi.inlayHints(src, "main", 7, 7).some((h) => h.kind === "type" && h.label === ": int"));
  const def = yomi.definition(src, "main", 7, 11);
  assert.deepEqual(def.range.start, { line: 2, col: 4 });
  assert.equal(yomi.references(src, "main", 2, 4, true).length, 2);
  assert.equal(yomi.highlights(src, "main", 2, 4).length, 2);
  assert.ok(yomi.rename(src, "main", 2, 4, "plus").every((e) => e.text === "plus"));
  assert.throws(() => yomi.rename(src, "main", 2, 4, "label"), (e) => e.kind === "rename");
  assert.ok(yomi.outline(src, "main").some((o) => o.name === "Item" && o.kind === "struct" && o.children.length === 2));
  assert.ok(yomi.workspaceSymbols(src, "ite").some((s) => s.name === "Item"));
  const fix = yomi.codeActions(src, "main").find((a) => a.kind === "replace");
  assert.equal(fix.diagnostic.code, "unknown_label");
  assert.deepEqual(fix.edits[0], { source: "main", range: { start: { line: 9, col: 8 }, end: { line: 9, col: 11 } }, text: "next" });
  assert.equal(fix.title, "replace with `next`");
});

test("hover and completion describe built-in methods in the display language", () => {
  const yomi = new Yomi({ lang: "ja" });
  const src = main('label start {\n  let bag = ["herb"]\n  bag.push("key")\n  bag.\n  end\n}\n');
  assert.match(yomi.hover(src, "main", 3, 8), /末尾に `x` を足す/);
  yomi.setLang("en");
  assert.match(yomi.hover(src, "main", 3, 8), /Adds `x` at the end/);
  const push = yomi.complete(src, "main", 4, 7).find((i) => i.label === "push");
  assert.match(push.documentation, /at the end/);
});

// @spec: wasm-program.store wasm.supported-crates
test("store is answered by SQLite in memory, and its bytes go out and back in", () => {
  const yomi = new Yomi({ decls });
  const program = yomi.compile(main(
    'use store\nstruct Hero { id: int = 0, name: str, hp: int }\nconst HEROES: store::Table<Hero> = store::Table { name: "hero" }\nlabel start {\n  let a = @store::insert(HEROES, Hero { name: "ミナ", hp: 10, .. })\n  let n = @store::count(HEROES)\n  @ui::say("${a.unwrap_or(0)} ${n}")\n}\n',
  ));
  program.storeMigrate(["CREATE TABLE hero (id INTEGER PRIMARY KEY, name TEXT NOT NULL, hp INTEGER NOT NULL)"]);
  const run = program.start();
  assert.deepEqual(run.next().args, ["1 1"]);
  const bytes = program.storeExport();
  assert.ok(bytes instanceof Uint8Array && bytes.length > 0);

  const again = program.start();
  assert.deepEqual(again.next().args, ["2 2"]);
  program.storeImport(bytes);
  assert.deepEqual(program.start().next().args, ["2 2"]);
  assert.throws(() => program.storeImport(new Uint8Array([1, 2, 3])), (e) => e.kind === "store");
  assert.throws(() => program.storeMigrate(["NOT VALID SQL"]), (e) => e.kind === "store");
});

test("Program.warnings exposes compilation warnings", () => {
  const yomi = new Yomi({});
  const program = yomi.compile(main("label start {\n  let mut x = 1\n  let _ = x\n}\n"));
  const warnings = program.warnings;
  assert.ok(Array.isArray(warnings) && warnings.length > 0);
  const unused = warnings.find((w) => w.code === "unused_mut");
  assert.ok(unused);
  assert.equal(unused.severity, "warning");
  assert.equal(unused.module, "main");
  assert.equal(unused.line, 2);
});

test("Run.startLabel restarts idle runs and tracks isIdle and waiting", () => {
  const yomi = new Yomi({ decls });
  const program = yomi.compile(main(
    'label go(n: int) -> int {\n  return n + 1\n}\nlabel speak(msg: str) {\n  @ui::say(msg)\n}\n',
  ));
  const run = program.start({ label: "go", args: [41] });
  assert.deepEqual(run.next(), { kind: "returned", value: 42 });
  assert.equal(run.isIdle(), true);
  assert.deepEqual(run.waiting(), []);

  run.startLabel("go", [99]);
  assert.deepEqual(run.next(), { kind: "returned", value: 100 });
  assert.equal(run.isIdle(), true);

  run.startLabel("speak", ["hello"]);
  const stop = run.next();
  assert.equal(stop.kind, "stop");
  assert.equal(stop.command, "ui::say");
  assert.deepEqual(stop.args, ["hello"]);
  assert.equal(run.isIdle(), false);
  assert.equal(run.waiting().length, 1);

  run.resume(null);
  assert.deepEqual(run.next(), { kind: "returned", value: null });
  assert.equal(run.isIdle(), true);
  assert.deepEqual(run.waiting(), []);

  assert.throws(() => run.startLabel("missing"), (e) => e.name === "YomiError" && e.kind === "runtime");
});

test("prepareRename and null/non-declaration editor edge cases", () => {
  const yomi = new Yomi({ decls });
  const src = main("fn add(a: int, b: int) -> int {\n  return a + b\n}\nlabel start {\n  let n = add(1, 2)\n  let _ = n\n}\n");
  const range = yomi.prepareRename(src, "main", 1, 4);
  assert.deepEqual(range, { start: { line: 1, col: 4 }, end: { line: 1, col: 7 } });
  // Keyword `fn` cannot be renamed.
  assert.equal(yomi.prepareRename(src, "main", 1, 1), null);
  // `references` without includeDeclaration returns only uses.
  assert.equal(yomi.references(src, "main", 1, 4, false).length, 1);
  assert.equal(yomi.references(src, "main", 1, 4).length, 1);
  // Queries outside a symbol/call return null or empty.
  // A keyword has its own hover (what the word does)
  assert.match(yomi.hover(src, "main", 1, 1), /fn/);
  assert.ok(yomi.hover(src, "main", 3, 1) == null);
  assert.equal(yomi.signatureHelp(src, "main", 1, 1), null);
  assert.equal(yomi.definition(src, "main", 1, 1), null);
  assert.deepEqual(yomi.highlights(src, "main", 1, 1), []);
});

// @spec: wasm-editor.dialects reference-use.wasm wasm-options.dialects
test("dialectTokens, dialectLower, dialectActions and setLang keep dialects", () => {
  const converter = [
    "use dialect",
    "fn lower(input: dialect::Input) -> dialect::Lowered {",
    "  let mut problems: list<dialect::Problem> = []",
    "  let mut core = \"pub const N: int = 1\\n\"",
    "  let mut lines: list<int> = [1]",
    "  let mut n = 0",
    "  for raw in input.src.lines() {",
    "    n += 1",
    "    if raw.starts_with(\"!\") {",
    "      let fix = dialect::Action::new(\"Use ?\", [dialect::Edit::new(n, 1, 1, \"?\")])",
    "      problems.push(dialect::Problem::error(n, 1, \"unexpected !\").with_fix(fix.title, fix.edits))",
    "    }",
    "  }",
    "  let mut b = dialect::Builder::new()",
    "  b.core = core",
    "  b.lines = lines",
    "  b.problems = problems",
    "  return b.finish()",
    "}",
    "fn tokens(input: dialect::Input) -> list<dialect::Token> {",
    "  let mut out: list<dialect::Token> = []",
    "  let mut n = 0",
    "  for raw in input.src.lines() {",
    "    n += 1",
    "    if raw.starts_with(\"?\") {",
    "      out.push(dialect::Token::new(n, 1, 1, dialect::TokenKind::Keyword))",
    "    }",
    "  }",
    "  return out",
    "}",
    "fn actions(input: dialect::Input, line: int, col: int) -> list<dialect::Action> {",
    "  let rows = input.src.lines()",
    "  if line >= 1 && line <= rows.len() && rows[line - 1].starts_with(\"?\") {",
    "    return [dialect::Action::new(\"Flip mark\", [dialect::Edit::new(line, 1, 1, \"!\")])]",
    "  }",
    "  return []",
    "}",
    "fn format(input: dialect::Input) -> Option<str> {",
    "  return Some(\"${input.src.trim()}\\n\")",
    "}",
  ].join("\n") + "\n";

  const yomi = new Yomi({ decls, dialects: { note: "note" } });
  const sources = [
    { name: "note", text: converter },
    { name: "items", kind: "dialect", dialect: "note", text: "? hello\n! bad\n" },
    { name: "main", text: "use items\nlabel start {\n  let _ = items::N\n}\n" },
  ];

  // dialectTokens returns tokens for dialect files and [] for core files.
  const toks = yomi.dialectTokens(sources, "items");
  assert.deepEqual(toks, [{ line: 1, col: 1, len: 1, kind: "keyword" }]);
  assert.deepEqual(yomi.dialectTokens(sources, "main"), []);

  // dialectLower returns lowered code + problems with fixes for dialect files, null for core files.
  const lowered = yomi.dialectLower(sources, "items");
  assert.equal(lowered.core, "pub const N: int = 1\n");
  assert.deepEqual(lowered.lines, [1]);
  assert.deepEqual(lowered.mappingErrors, []);
  assert.equal(lowered.problems.length, 1);
  assert.equal(lowered.problems[0].severity, "error");
  assert.equal(lowered.problems[0].message, "unexpected !");
  assert.equal(lowered.problems[0].fixes[0].title, "Use ?");
  assert.deepEqual(lowered.problems[0].fixes[0].edits, [{ line: 2, col: 1, len: 1, text: "?" }]);
  assert.equal(yomi.dialectLower(sources, "main"), null);

  // dialectActions returns actions at matching lines and [] for core files.
  const acts = yomi.dialectActions(sources, "items", 1, 1);
  assert.equal(acts.length, 1);
  assert.equal(acts[0].title, "Flip mark");
  assert.equal(acts[0].kind, "dialect");
  assert.deepEqual(acts[0].edits, [{ source: "items", range: { start: { line: 1, col: 1 }, end: { line: 1, col: 2 } }, text: "!" }]);
  assert.deepEqual(yomi.dialectActions(sources, "main", 1, 1), []);

  // format works on dialect files and setLang preserves registered dialects.
  assert.equal(yomi.format(sources, "items"), "? hello\n! bad\n");
  yomi.setLang("ja");
  assert.equal(yomi.dialectLower(sources, "items").core, "pub const N: int = 1\n");

  // Missing `dialect` field on kind: "dialect" throws compile YomiError.
  assert.throws(
    () => yomi.check([{ name: "items", kind: "dialect", text: "? hello\n" }]),
    (e) => e.name === "YomiError" && e.kind === "compile",
  );
});

// @spec: wasm-types.source
test("error paths for constructor, sources, format, load, save and resume", () => {
  // Default constructor with no arguments works.
  const plain = new Yomi();
  assert.deepEqual(plain.check(main("label start {\n  end\n}\n")), []);

  // Invalid constructor options and sources shape throw `value` YomiError.
  assert.throws(() => new Yomi({ decls: 123 }), (e) => e.name === "YomiError" && e.kind === "value");
  assert.throws(() => new Yomi({ dialects: 123 }), (e) => e.name === "YomiError" && e.kind === "value");
  assert.throws(() => plain.check("not an array"), (e) => e.name === "YomiError" && e.kind === "value");
  assert.throws(
    () => plain.check([{ name: "main", kind: "unknown", text: "" }]),
    (e) => e.name === "YomiError" && e.kind === "value",
  );

  // Format syntax error throws `format` YomiError with diagnostics.
  assert.throws(
    () => plain.format(main("label start {\n  let x = (\n}\n"), "main"),
    (e) => e.name === "YomiError" && e.kind === "format" && Array.isArray(e.diagnostics) && e.diagnostics.length > 0,
  );

  // Corrupt save throws `load` YomiError with code.
  const yomi = new Yomi({ decls });
  const program = yomi.compile(main('label start {\n  let _ = @ui::ask("n?")\n}\n'));
  assert.throws(
    () => program.load(new Uint8Array([0, 1, 2, 3])),
    (e) => e.name === "YomiError" && e.kind === "load" && typeof e.code === "string" && e.code.length > 0,
  );

  // Resuming with a value of the wrong type throws `value`.
  const run = program.start();
  assert.equal(run.next().kind, "stop");
  assert.throws(() => run.resume("not an int"), (e) => e.name === "YomiError" && e.kind === "value");
});

test("Program.labelGraph returns labels and jump/call/spawn transitions", () => {
  const yomi = new Yomi();
  const program = yomi.compile([
    {
      name: "main",
      kind: "script",
      text: "label start {\n  let _ = spawn bg()\n  call sub()\n  jump done\n}\nlabel bg {\n  return\n}\nlabel sub {\n  return\n}\nlabel done {\n  return\n}\n",
    },
  ]);
  assert.deepEqual(program.labelGraph(), {
    nodes: [
      { module: "main", name: "start", line: 1, col: 7 },
      { module: "main", name: "bg", line: 6, col: 7 },
      { module: "main", name: "sub", line: 9, col: 7 },
      { module: "main", name: "done", line: 12, col: 7 },
    ],
    edges: [
      { module: "main", label: "start", toModule: "main", toLabel: "bg", kind: "spawn", line: 2, col: 11 },
      { module: "main", label: "start", toModule: "main", toLabel: "sub", kind: "call", line: 3, col: 3 },
      { module: "main", label: "start", toModule: "main", toLabel: "done", kind: "jump", line: 4, col: 3 },
    ],
  });
});


test("Run.fibers and Run.fiberEvents tell the tree of fibers and how they ended", () => {
  const program = new Yomi({ decls }).compile(main(
    "label quick(n: int) -> int { return n + 1 }\n" +
    "label bad {\n  let xs: list<int> = []\n  let _ = xs[0]\n}\n" +
    "label child { @ui::say(\"c\") }\nlabel worker { \n  spawn child()\n  @ui::say(\"w\")\n}\n" +
    "label start {\n  let q = spawn quick(1)\n  spawn bad()\n  let w = spawn worker()\n  let _ = q.join()\n  let _ = w.join()\n}\n",
  ));
  const run = program.start({ recordFibers: true });
  run.next();
  const at = (fiber, parent, label) => ({ fiber, parent, module: "main", label, arm: false });
  const events = run.fiberEvents();
  assert.deepEqual(events.filter((e) => e.kind === "started"), [
    { kind: "started", ...at(1, 0, "quick") },
    { kind: "started", ...at(2, 0, "bad") },
    { kind: "started", ...at(3, 0, "worker") },
    { kind: "started", ...at(4, 3, "child") },
  ]);
  assert.deepEqual(events.filter((e) => e.kind === "ended"), [
    { kind: "ended", fiber: 1, how: "returned", value: 2 },
    { kind: "ended", fiber: 2, how: "failed", code: "index_out_of_range" },
  ]);
  const rest = { target: null, command: null, line: null };
  assert.deepEqual(run.fibers(), [
    { ...at(0, null, "start"), ...rest, state: "joining", target: 3 },
    { ...at(3, 0, "worker"), ...rest, state: "stopped", command: "ui::say", line: 9 },
    { ...at(4, 3, "child"), ...rest, state: "stopped", command: "ui::say", line: 6 },
  ]);
  assert.equal(run.failedFibers().length, 1);
  assert.deepEqual(program.start().fiberEvents(), []);
});

// @spec: wasm-shapes.strings wasm-shapes.missing-values
test("Run.shapes gives the shapes of frame::next as numbers, and omitArgs skips their JSON", () => {
  const program = new Yomi({ decls }).compile(main(
    "use sketch::frame\nuse sketch::gfx\nuse std::color\nlabel start {\n" +
    "  let _ = @frame::next(gfx::scene() {\n    clear(color::hex(\"#ff0000\"))\n    text(\"hi\", 1.0, 2.0, 14.0)\n  })\n}\n",
  ));
  const run = program.start();
  const omitArgs = ["frame::next"];
  assert.equal(run.next().args[0].length, 2);
  assert.deepEqual(run.next({ omitArgs }).args, []);
  assert.deepEqual(run.waiting({ omitArgs })[0], { ...run.waiting()[0], args: [] });
  const { data, strings } = run.shapes(0);
  assert.ok(data instanceof Float64Array);
  assert.deepEqual([...data.subarray(0, 6)], [1, 4, 1, 0, 0, 1]);
  assert.deepEqual([...data.subarray(6, 13)], [11, 13, 0, NaN, 1, 2, 14]);
  assert.deepEqual(strings, ["hi"]);
  assert.equal(run.shapes(1), null);
});

test("Run.elapse ends the waits in the order of the time left and keeps the time in saves", () => {
  const program = new Yomi({ decls }).compile(main(
    "use std::flow\nlabel w(secs: float) -> float {\n  @flow::wait(secs)\n  return secs\n}\n" +
    "label start {\n  let mut hs = [0.3, 0.1, 0.2].map(|s| s)\n  let mut fs: list<Fiber<float>> = []\n" +
    "  for s in hs {\n    let h = spawn w(s)\n    fs.push(h)\n  }\n" +
    "  while let Some(r) = fs.join_next() {\n    if let Ok(s) = r { @ui::say(\"${s}\") }\n  }\n}\n",
  ));
  // The other flows are stops too
  const said = (run) => (run.next(), run.waiting().find((w) => w.command === "ui::say")?.args[0]);
  const run = program.start();
  run.next();
  assert.equal(run.elapse(0.05), false);
  const loaded = program.load(run.save());
  assert.equal(loaded.elapse(0.05), true);
  assert.equal(said(loaded), "0.1");
  // A stop of another flow stays while time passes
  assert.equal(loaded.elapse(1), true);
  assert.equal(said(loaded), "0.1");
  loaded.resumeFiber(0, null);
  assert.equal(said(loaded), "0.3");
});

const checksOf = (report) => Object.fromEntries(report.checks.map((c) => [c.name, c]));
const statuses = (report) => report.checks.map((c) => `${c.name}:${c.status}`).join(" ");

// @spec: wasm-report.six-items wasm-report.counts wasm-report.labels
test("Yomi.report sums up the checks of a script that is all right", () => {
  const report = new Yomi({ decls }).report(main(
    '#[test]\nfn adds() {\n    assert_eq(1 + 1, 2)\n}\n\n#[requires(n > 0)]\nfn half(n: int) -> int {\n    return n / 2\n}\n\nlabel start {\n    @ui::say("${half(4)}")\n}\n',
  ));
  assert.equal(report.verdict, "pass", JSON.stringify(report));
  assert.equal(statuses(report), "check:pass format:pass tests:pass paths:pass coverage:pass contracts:pass");
  assert.deepEqual(checksOf(report).coverage.counts, { labels: 1, reachedLabels: 1, skippedLabels: 0, stops: 1, reachedStops: 1 });
  assert.ok(report.states > 0);
  assert.deepEqual(report.labels, [{ name: "main::start", reached: true, stops: 1, reachedStops: 1 }]);
});

// @spec: wasm-report.problems
test("Yomi.report tells the problems with their places", () => {
  const yomi = new Yomi({ decls });
  const report = yomi.report(main(
    'use std::input\n\n#[test]\nfn wrong() {\n    assert_eq(1, 2)\n}\n\n#[requires(n > 0)]\nfn half(n: int) -> int {\n    return 10 / (n - 1)\n}\n\nlabel lost {\n    @ui::say("never")\n}\n\n' +
    'label start {\n    let n = @input::integer("?", 1, 0, 2)\n    @ui::say("${half(n)}")\n    @ui::ask("no answer is known")\n}\n',
  ));
  assert.equal(report.verdict, "fail");
  const { tests, paths, coverage, contracts } = checksOf(report);
  assert.deepEqual([tests.status, tests.problems[0].name, tests.problems[0].line], ["fail", "main::wrong", 5]);
  assert.deepEqual(paths.problems.map((p) => [p.kind, p.name, p.module, p.line]), [
    ["error", "division_by_zero", "main", 10], ["unanswered", "main::start:20", "main", 20],
  ]);
  assert.deepEqual(coverage.problems.map((p) => [p.kind, p.name, p.line]), [["label", "main::lost", 13], ["stop", "main::lost:14", 14]]);
  assert.deepEqual(report.labels.map((l) => [l.name, l.reached, l.reachedStops, l.stops]), [["main::lost", false, 0, 1], ["main::start", true, 3, 3]]);
  assert.deepEqual([contracts.status, contracts.problems.map((p) => p.name)], ["fail", ["requires_failed"]]);
});

// @spec: wasm-report.verdict wasm-report.reason wasm-report.no-start
test("Yomi.report leaves out what cannot be checked, and stops at maxStates", () => {
  const yomi = new Yomi({ decls });
  const broken = yomi.report(main("label start {\n    let x = \n}\n"));
  assert.equal(statuses(broken), "check:fail format:none tests:none paths:none coverage:none contracts:none");
  assert.equal(broken.checks[1].reason, "checkFailed");
  assert.deepEqual(broken.labels, []);

  const library = yomi.report(main("pub fn one()->int { return 1 }\n"));
  assert.equal(library.verdict, "attention");
  assert.equal(statuses(library), "check:pass format:attention tests:none paths:none coverage:none contracts:none");
  assert.deepEqual(library.checks.slice(2).map((c) => c.reason), ["noTests", "noStart", "noStart", "noStart"]);

  const endless = 'save var n: int = 0\n\nlabel start {\n    loop {\n        n += 1\n        @ui::say("${n}")\n    }\n}\n';
  const cut = yomi.report(main(endless), { maxStates: 50 });
  assert.deepEqual([cut.states, checksOf(cut).paths.problems.at(-1).kind], [50, "truncated"]);
  assert.equal(cut.verdict, "attention");
});

// @spec: wasm-report.answers
test("Yomi.report answers the store on every path", () => {
  const report = new Yomi({ decls }).report(main(
    'use store\n\nstruct Hero { id: int = 0, name: str }\n\nconst HEROES: store::Table<Hero> = store::Table { name: "hero" }\n\nlabel start {\n    let a = @store::insert(HEROES, Hero { name: "a", .. })\n    @ui::say("${a.is_ok()}")\n}\n',
  ));
  assert.equal(checksOf(report).paths.status, "pass", JSON.stringify(report));
});

// @spec: wasm-program.registry-copy
test("a program runs after its Yomi is freed", () => {
  const yomi = new Yomi({ decls });
  const program = yomi.compile(main('label start {\n  @ui::say("still here")\n}\n'));
  yomi.free();
  const run = program.start({ seed: 1 });
  const stop = run.next();
  assert.equal(stop.command, "ui::say");
  assert.deepEqual(stop.args, ["still here"]);
  run.resume(null);
  assert.deepEqual(run.next(), { kind: "end" });
});
