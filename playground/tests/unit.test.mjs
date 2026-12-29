// Unit tests for playground TypeScript modules (file names, URL sharing, CodeMirror tokenizer, editor helpers).
import { registerHooks } from "node:module";
import * as hooks from "./loader.mjs";
registerHooks(hooks);

import { test } from "node:test";
import assert from "node:assert/strict";

const { isFileName, moduleOf, fileName } = await import("../src/examples.ts");
const { shareUrl, readShared } = await import("../src/share.ts");
const { yomiLanguage } = await import("../src/yomi-mode.ts");
const { offset, position, fixesFor } = await import("../src/editor.ts");

// Minimal CodeMirror StringStream implementation for driving yomiLanguage.token().
class FakeStream {
  constructor(line) {
    this.string = line;
    this.pos = 0;
  }
  eol() {
    return this.pos >= this.string.length;
  }
  peek() {
    return this.string[this.pos];
  }
  next() {
    return this.pos < this.string.length ? this.string[this.pos++] : undefined;
  }
  eatSpace() {
    const start = this.pos;
    while (!this.eol() && /\s/.test(this.string[this.pos])) this.pos++;
    return this.pos > start;
  }
  skipToEnd() {
    this.pos = this.string.length;
  }
  match(pattern) {
    const rest = this.string.slice(this.pos);
    if (typeof pattern === "string") {
      if (rest.startsWith(pattern)) {
        this.pos += pattern.length;
        return true;
      }
      return false;
    }
    const m = pattern.exec(rest);
    if (!m || m.index !== 0) return null;
    this.pos += m[0].length;
    return m;
  }
}

function tokenize(source) {
  const state = yomiLanguage.startState();
  const tokens = [];
  for (const line of source.split("\n")) {
    const stream = new FakeStream(line);
    while (!stream.eol()) {
      const start = stream.pos;
      const style = yomiLanguage.token(stream, state);
      assert.ok(stream.pos > start, `tokenizer stalled at pos ${start} in ${JSON.stringify(line)}`);
      if (style) tokens.push([style, line.slice(start, stream.pos)]);
    }
  }
  return tokens;
}

function fakeEditorState(text) {
  const lines = text.split("\n");
  const starts = [];
  let acc = 0;
  for (const l of lines) {
    starts.push(acc);
    acc += l.length + 1;
  }
  return {
    doc: {
      lines: lines.length,
      line(n) {
        return { number: n, text: lines[n - 1], from: starts[n - 1] };
      },
      lineAt(pos) {
        let idx = 0;
        for (let i = 0; i < lines.length; i++) {
          if (starts[i] <= pos) idx = i;
        }
        return { number: idx + 1, text: lines[idx], from: starts[idx] };
      },
    },
  };
}

test("examples: isFileName, moduleOf and fileName handle core, script, dialect and Unicode names", () => {
  assert.equal(isFileName("main.yomi"), true);
  assert.equal(isFileName("story.script.yomi"), true);
  assert.equal(isFileName("questions.quiz.yomi"), true);
  assert.equal(isFileName("物語.script.yomi"), true);
  assert.equal(isFileName("1bad.yomi"), false);
  assert.equal(isFileName("a.b.c.yomi"), false);
  assert.equal(isFileName("plain.txt"), false);

  assert.deepEqual(moduleOf("main.yomi"), { module: "main", kind: "core" });
  assert.deepEqual(moduleOf("intro.script.yomi"), { module: "intro", kind: "script" });
  assert.deepEqual(moduleOf("questions.quiz.yomi"), { module: "questions", kind: "dialect", dialect: "quiz" });

  assert.equal(fileName("main", "core"), "main.yomi");
  assert.equal(fileName("main", "script"), "main.script.yomi");
  assert.equal(fileName("q", "dialect", "quiz"), "q.quiz.yomi");
});

test("share: shareUrl and readShared round-trip single core/script, dialect and multi-file payloads", async () => {
  const prevLocation = globalThis.location;
  const setUrl = (href) => {
    const u = new URL(href);
    globalThis.location = { href: u.href, hash: u.hash };
  };
  try {
    setUrl("https://example.test/playground/");
    const core = { files: [{ name: "main.yomi", text: "label start {\n  // こんにちは\n}\n" }], active: 0 };
    const coreUrl = await shareUrl(core);
    assert.match(new URL(coreUrl).hash, /^#core=[A-Za-z0-9_-]+$/);
    setUrl(coreUrl);
    assert.deepEqual(await readShared(), core);

    setUrl("https://example.test/playground/");
    const script = { files: [{ name: "main.script.yomi", text: "label start {\n  こんにちは\n}\n" }], active: 0 };
    const scriptUrl = await shareUrl(script);
    assert.match(new URL(scriptUrl).hash, /^#script=[A-Za-z0-9_-]+$/);
    setUrl(scriptUrl);
    assert.deepEqual(await readShared(), script);

    setUrl("https://example.test/playground/");
    const multi = {
      files: [
        { name: "main.yomi", text: "use helper\n" },
        { name: "helper.quiz.yomi", text: "? q\n* a\n- b\n" },
      ],
      active: 1,
    };
    const multiUrl = await shareUrl(multi);
    assert.match(new URL(multiUrl).hash, /^#files=[A-Za-z0-9_-]+$/);
    setUrl(multiUrl);
    assert.deepEqual(await readShared(), multi);

    // Invalid / corrupt / empty hashes return undefined instead of throwing.
    for (const badHash of ["", "#unknown=abc", "#core=not_valid_deflate", "#files=AAAA"]) {
      setUrl(`https://example.test/playground/${badHash}`);
      assert.equal(await readShared(), undefined);
    }

    // Out-of-bounds `active` index in `#files=` is clamped to 0.
    setUrl("https://example.test/playground/");
    const outOfRange = await shareUrl({ files: multi.files, active: 99 });
    setUrl(outOfRange);
    assert.equal((await readShared()).active, 0);
  } finally {
    globalThis.location = prevLocation;
  }
});

test("yomi-mode: tokenizes keywords, types, values, comments, strings, interpolation, raw strings, chars and numbers", () => {
  const toks = tokenize([
    "// line comment",
    "/* outer /* inner */ still comment */",
    'label start {',
    '  let mut n: int = 0xff_10 + 0o75 + 0b1010 + 1.5fx',
    '  let c: char = \'a\'',
    '  let s = "hi \\" ${n + 1}"',
    '  let r = r#"raw " ${not_interp} "#',
    '  「台詞 ${n}」',
    '  @ui::say(Some(n)) #intro_1',
    "}",
  ].join("\n"));

  assert.deepEqual(toks.slice(0, 2), [
    ["comment", "// line comment"],
    ["comment", "/* outer /* inner */ still comment */"],
  ]);
  assert.ok(toks.some(([t, v]) => t === "keyword" && v === "label"));
  assert.ok(toks.some(([t, v]) => t === "typeName" && v === "int"));
  assert.ok(toks.some(([t, v]) => t === "atom" && v === "Some"));
  assert.ok(toks.some(([t, v]) => t === "macroName" && v === "@ui::say"));
  assert.ok(toks.some(([t, v]) => t === "labelName" && v === "#intro_1"));
  assert.ok(toks.some(([t, v]) => t === "string" && v === "'a'"));
  for (const num of ["0xff_10", "0o75", "0b1010", "1.5fx"]) {
    assert.ok(toks.some(([t, v]) => t === "number" && v === num), `missing number token ${num}`);
  }
  // Inside raw string, `${not_interp}` is kept as plain string text, not tokenized as a variable.
  assert.ok(toks.some(([t, v]) => t === "string" && v === 'r#"raw " ${not_interp} "#'));
  assert.ok(!toks.some(([, v]) => v === "not_interp"));
  // Inside `"..."` and `「...」`, `${n}` is tokenized as variableName.
  assert.ok(toks.filter(([t, v]) => t === "variableName" && v === "n").length >= 3);

  // Loop label `'outer` must not be tokenized as a char literal.
  const loopToks = tokenize("'outer: loop { break 'outer }");
  assert.ok(!loopToks.some(([t]) => t === "string"));
});

test("editor: offset/position handle surrogate pairs and fixesFor filters actions and dispatches edits", () => {
  // "a😀b" has 3 Unicode scalar values, but UTF-16 code unit length 4 (😀 is 2 code units).
  const state = fakeEditorState("a😀b\nnext");
  assert.equal(offset(state, { line: 1, col: 1 }), 0);
  assert.equal(offset(state, { line: 1, col: 2 }), 1);
  assert.equal(offset(state, { line: 1, col: 3 }), 3); // after 😀
  assert.equal(offset(state, { line: 2, col: 2 }), 6);

  assert.deepEqual(position(state, 0), { line: 1, col: 1 });
  assert.deepEqual(position(state, 3), { line: 1, col: 3 });
  assert.deepEqual(position(state, 6), { line: 2, col: 2 });

  const actions = [
    {
      title: "Add id",
      kind: "addId",
      diagnostic: { code: "once_without_id", line: 1, col: 1 },
      edits: [
        { source: "main", range: { start: { line: 1, col: 1 }, end: { line: 1, col: 2 } }, text: "A" },
        { source: "other", range: { start: { line: 1, col: 1 }, end: { line: 1, col: 2 } }, text: "ignored" },
      ],
      preferred: true,
    },
    {
      title: "Add all ids",
      kind: "addAllIds",
      diagnostic: null,
      edits: [{ source: "main", range: { start: { line: 2, col: 1 }, end: { line: 2, col: 5 } }, text: "done" }],
      preferred: false,
    },
  ];
  const fixes = fixesFor(actions, "once_without_id", { line: 1, col: 1 }, "main");
  assert.equal(fixes.length, 2);
  assert.deepEqual(fixes.map((f) => f.name), ["Add id", "Add all ids"]);

  let dispatched = null;
  fixes[0].apply({ state, dispatch: (tr) => { dispatched = tr; } });
  assert.deepEqual(dispatched, { changes: [{ from: 0, to: 1, insert: "A" }] });
});

const { FrameLog, readRecording } = await import("../src/replay.ts");

test("frame log rewinds to the save before the frame and gives back the ticks after it", () => {
  const log = new FrameLog(7, "start");
  for (let i = 0; i < 100; i++) {
    if (log.wantsSnapshot()) log.addSnapshot(new Uint8Array([i]));
    log.record({ dt: i, input: {} });
  }
  const back = log.rewind(60);
  assert.equal(back.snapshot.frame, 30);
  assert.deepEqual(back.ticks.map((t) => t.dt), [30, 31, 32, 33, 34, 35, 36, 37, 38, 39]);
  assert.equal(log.frame, 30);
  assert.equal(log.wantsSnapshot(), false);
});

test("frame log cannot rewind before its first save", () => {
  const log = new FrameLog(1);
  log.record({ dt: 0, input: {} });
  assert.equal(log.rewind(60), undefined);
});

test("recordings round-trip through JSON and other text is rejected", () => {
  const log = new FrameLog(3, "main::start");
  log.record({ dt: 0.016, input: { keys_down: ["ArrowLeft"] } });
  const r = readRecording(JSON.stringify(log.toRecording()));
  assert.deepEqual([r.seed, r.start, r.ticks.length], [3, "main::start", 1]);
  assert.deepEqual([r.ticks[0].dt, r.ticks[0].input.keys_down, r.ticks[0].input.wheel], [0.016, ["ArrowLeft"], 0]);
  assert.equal(readRecording("{}"), undefined);
  assert.equal(readRecording("not json"), undefined);
  for (const tick of ["1", "null", "[]", '{ "dt": "1" }', '{ "input": null }', '{ "input": [] }']) {
    assert.equal(readRecording(`{ "seed": 1, "ticks": [${tick}] }`), undefined, tick);
  }
});

const { FiberLog } = await import("../src/fiber-log.ts");
const { segmentAt, treeOf, windowOf } = await import("../src/fiber-panel.ts");

const started = (fiber, parent = 0) => ({ kind: "started", fiber, parent, module: "main", label: "w", arm: false });
const ended = (fiber, how = "returned", rest = {}) => ({ kind: "ended", fiber, how, ...rest });
const waiting = (fiber, state, rest = {}) => ({
  fiber, parent: fiber === 0 ? null : 0, module: "main", label: "w", arm: false, state, target: null, command: null, line: null, ...rest,
});
const wait = (fiber, line = 3) => waiting(fiber, "stopped", { command: "flow::wait", line });
const stop = { text: "flow::wait(1)", kind: "time", module: "main" };

test("fiber log keeps a wait until its stop is answered, and how the fiber ended", () => {
  const log = new FiberLog();
  const step = (time, events, live, resumed = []) =>
    log.step(time, events, live, new Map(live.filter((f) => f.command).map((f) => [f.fiber, stop])), new Set(resumed));
  step(0, [started(1), started(2)], [waiting(0, "joining", { target: 1 }), wait(1), wait(2)]);
  step(1, [], [waiting(0, "joining", { target: 1 }), wait(1), wait(2)], [1]);
  const seen = log.version;
  step(2, [ended(1, "returned", { value: { ok: 1 } }), ended(2, "failed", { code: "stack_overflow" })], [waiting(0, "selecting")], [1]);
  const { rows, all } = log.changes(0);
  assert.equal(all, true);
  assert.deepEqual(rows[0].segments.map((s) => [s.from, s.to, s.text]), [[0, 1, "flow::wait(1)"], [1, 2, "flow::wait(1)"]]);
  assert.deepEqual(rows[1].segments.map((s) => [s.from, s.to]), [[0, 2]]);
  assert.deepEqual(rows.map((r) => r.end), [
    { time: 2, how: "returned", text: '{"ok":1}' }, { time: 2, how: "failed", text: "stack_overflow" }, undefined,
  ]);
  assert.deepEqual(rows[2].segments.map((s) => [s.text, s.to]), [["join [1]", 2], ["select", undefined]]);
  assert.equal(log.changes(seen).all, false);
  assert.equal(log.changes(log.version).rows.length, 0);
});

test("fiber log forgets what came after the time it is taken back to", () => {
  const log = new FiberLog();
  const stops = new Map([[1, stop], [2, stop]]);
  log.step(0, [started(1)], [wait(1)], stops, new Set());
  log.step(2, [started(2), ended(1)], [wait(2)], stops, new Set());
  const seen = log.version;
  log.cut(1);
  const { rows, all } = log.changes(seen);
  assert.equal(all, true);
  assert.deepEqual(rows.map((r) => [r.fiber, r.end, r.segments.map((s) => s.to)]), [[1, undefined, [undefined]]]);
});

test("fiber log drops the oldest ended fibers and counts them", () => {
  const log = new FiberLog(5);
  const n = FiberLog.ENDED_KEPT + 3;
  for (let i = 1; i <= n; i++) log.step(i, [started(i), ended(i)], [], new Map(), new Set());
  assert.equal(log.dropped, 3);
  assert.equal(log.changes(0).rows[0].fiber, 4);
  assert.equal(log.changes(5).all, true);
});

test("fiber panel puts each fiber under the one that spawned it and keeps the time in its window", () => {
  const row = (fiber, parent) => ({ fiber, parent, start: 0, segments: [] });
  const tree = treeOf([row(3, 1), row(0, null), row(2, 0), row(1, 0), row(9, 8)]);
  assert.deepEqual(tree.map(({ row, depth }) => [row.fiber, depth]), [[0, 0], [1, 1], [3, 2], [2, 1], [9, 0]]);
  assert.deepEqual(windowOf(2, 10), { from: 0, to: 10 });
  assert.deepEqual(windowOf(17.5, 10), { from: 10, to: 20 });
  const waits = { ...row(1, 0), segments: [{ from: 0, to: 1, text: "a" }, { from: 2, text: "b" }], end: { time: 3 } };
  assert.deepEqual([0.5, 1.5, 2.5, 3].map((t) => segmentAt(waits, t)?.text), ["a", undefined, "b", undefined]);
});

test("the quality view says every check and problem in both languages", async () => {
  const { problemText, summaryOf, tallyOf } = await import("../src/quality-text.ts");
  const check = (name, status, counts, more = {}) => ({ name, status, counts, problems: [], ...more });
  const problem = { kind: "stop", status: "attention", name: "main::start:3", module: "main", line: 3 };
  const checks = [
    check("check", "pass", { errors: 0, warnings: 0 }),
    check("format", "attention", { files: 2, changed: 1 }, { problems: [{ kind: "unformatted", status: "attention", name: "main", module: "main", line: 1 }] }),
    check("tests", "none", {}, { reason: "noTests" }),
    check("paths", "attention", { states: 1000, paths: 0 }, { problems: [{ kind: "truncated", status: "attention", module: null, line: null }] }),
    check("coverage", "attention", { labels: 2, reachedLabels: 2, stops: 4, reachedStops: 3 }, { problems: [problem] }),
    check("contracts", "fail", { broken: 1 }),
  ];
  assert.deepEqual(tallyOf({ verdict: "fail", states: 1000, checks }), { pass: 1, attention: 3, fail: 1, none: 1 });
  assert.deepEqual(checks.map((c) => summaryOf(c, "ja")), [
    "エラーも警告もありません", "2 個のうち 1 個のファイルに整形が要ります", "#[test] がありません",
    "1000 個の状態で、見る所が 1 件", "ラベル 2/2、停止点 3/4", "1 件の違反",
  ]);
  assert.equal(summaryOf(checks[4], "en"), "Labels 2/2, stop points 3/4");
  assert.equal(problemText(problem, 1000, "en"), "stop point never reached: main::start:3");
  assert.match(problemText(checks[3].problems[0], 1000, "ja"), /1000 個の状態で打ち切り/);
  // What the VM or the compiler says is shown as it is
  assert.equal(problemText({ ...problem, kind: "error", message: "boom" }, 0, "ja"), "boom");
});
