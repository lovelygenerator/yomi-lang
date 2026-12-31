import { readRecording, type Recording } from "./replay";
import { basicSetup, EditorView } from "codemirror";
import { Compartment, EditorState } from "@codemirror/state";
import { keymap } from "@codemirror/view";
import { indentWithTab } from "@codemirror/commands";
import { forceLinting, linter, type Diagnostic as CmDiagnostic } from "@codemirror/lint";
import wasmUrl from "./pkg/yomi_wasm_bg.wasm?url";
import { yomiLanguage } from "./yomi-mode";
import { type Action, dialectHighlight, type EditorQueries, fixesFor, offset as offsetIn, yomiEditor } from "./editor";
import { examples, type File, fileName, isFileName, type Kind, moduleOf } from "./examples";
import { FrameInput, SketchCanvas } from "./sketch";
import type { DiagramDir } from "./diagram";
import { FiberPanel } from "./fiber-panel";
import { qualityTexts, type ReachedLabel, type Report } from "./quality-text";
import { QualityView } from "./quality-view";
import type { Ask, Failure, FiberChanges, Project, TestResult, Update, YomiDiagnostic } from "./protocol";
import { compileWasm, Restarted, WorkerClient, WorkerFailure } from "./worker-client";
import { readShared, shareUrl } from "./share";
import { editorTheme, onDeviceTheme, setTheme, type Theme, theme, themeEffect } from "./theme";
import { newFileText, TEMPLATE_KINDS, templateFiles, type TemplateKind } from "./templates";
import "./style.css";

type Lang = "ja" | "en";

// The longest time a frame passes to the script (a tab in the background pauses the frames).
const MAX_DT = 0.25;
// How long a new run waits for the worker to answer before it starts another one (a script in an endless loop).
const SETTLE_MS = 300;
// How often the panel of the fibers asks for the changes, while it is open.
const FIBERS_MS = 250;
// The frames that "rewind" takes back (a second at 60 frames a second).
const REWIND_FRAMES = 60;
// The states that the "Quality" view explores, and how long it waits for the verdict.
const QUALITY_STATES = 1000;
const QUALITY_MS = 30_000;

const TEXTS = {
  ja: {
    run: "実行", reloaded: "（編集を差し替えました。続きから動きます）", reloadFailed: "（差し替えられませんでした。前の台本のまま続けます）", positionLost: "止まっている位置を新しい台本に保てません", test: "テスト", rewind: "1秒戻す", replay: "入力を再生", recordSave: "記録を保存", recordOpen: "記録を開く", noRewind: "（これより前には戻れません）", rewound: "（{frame} フレーム目まで戻しました）", noRecording: "（再生する入力の記録がありません。先にフレームで動く台本を実行してください）", replaying: "（記録した {frames} フレームの入力を、いまの台本で再生します）", replayDone: "（記録の再生が終わりました。ここからは実際の入力です）", recordingKept: "（テストで {call} と書くと、この記録を流せます。ページを閉じるまで使えます）", badRecording: "（入力の記録のファイルとして読めません）", noTests: "テスト（#[test] の fn）がありません", testSummary: "成功 {passed}、失敗 {failed}", testFrames: "{n} フレーム", stop: "停止", format: "整形", save: "セーブ", load: "ロード", share: "共有", next: "次へ", answer: "答える",
    end: "（終わり）", stopped: "（止めました）", saved: "（セーブしました）", noSave: "セーブがありません", restart: "（ロードしました）",
    copied: "（共有の URL をコピーしました）", shareUrl: "共有の URL：", core: "Yomi 本体（.yomi）", script: "台本DSL（.script.yomi）",
    dialect: "方言（.名前.yomi）", multi: "複数のファイル", canvasHint: "クリックすると、キーの入力がここに届きます",
    addFile: "ファイルを足す", newFile: "新しいファイルの名前（name.yomi・name.script.yomi・name.方言.yomi）",
    rename: "ファイルの名前", badName: "使えない名前です", sameName: "同じモジュールのファイルがあります",
    closeFile: "を閉じますか？（中身は消えます）", tabsHint: "ダブルクリックで名前を変える",
    lowered: "変換した Yomi 本体（読み取り専用）", noConverter: "変換のファイル（方言の名前の .yomi）がありません",
    graph: "ラベル遷移図", relayout: "並べ直す", graphSave: "SVG 保存", graphLoading: "読み込み中…", graphEmpty: "ラベルがありません",
    graphError: "コンパイルエラーのため更新できません",
    theme: "配色（自動は端末の設定に合わせる）", themes: { auto: "自動配色", light: "ライト", dark: "ダーク" },
    templates: "新しく作る（雛形）", template_game: "ゲーム（スケッチ）", template_script: "台本DSL", template_lib: "ライブラリ（関数とテスト）",
  },
  en: {
    run: "Run", reloaded: "(swapped in the edit; going on from here)", reloadFailed: "(could not swap in the edit; going on with the previous scripts)", positionLost: "the stop point cannot be kept in the new scripts", test: "Test", rewind: "Back 1 s", replay: "Replay input", recordSave: "Save recording", recordOpen: "Open recording", noRewind: "(cannot go back further)", rewound: "(back at frame {frame})", noRecording: "(no recorded input to replay: run a script that runs frames first)", replaying: "(replaying the {frames} recorded frames of input with the scripts as they are now)", replayDone: "(the recording has been replayed; the input is live from here)", recordingKept: "(a test can play this recording with {call}, until the page is closed)", badRecording: "(not a recording of input)", noTests: "No tests (#[test] fns)", testSummary: "{passed} passed, {failed} failed", testFrames: "{n} frames", stop: "Stop", format: "Format", save: "Save", load: "Load", share: "Share", next: "Next", answer: "Answer",
    end: "(end)", stopped: "(stopped)", saved: "(saved)", noSave: "No save", restart: "(loaded)",
    copied: "(copied the URL to share)", shareUrl: "URL to share: ", core: "Yomi (.yomi)", script: "Script DSL (.script.yomi)",
    dialect: "Dialect (.name.yomi)", multi: "Several files", canvasHint: "Click to send key input here",
    addFile: "Add a file", newFile: "The new file's name (name.yomi, name.script.yomi or name.dialect.yomi)",
    rename: "The file's name", badName: "Not a file name", sameName: "A file of the same module exists",
    closeFile: ": close it? (its text is lost)", tabsHint: "Double-click to rename",
    lowered: "Lowered Yomi (read-only)", noConverter: "No converter file (the .yomi of the dialect's name)",
    graph: "Label transition graph", relayout: "Relayout", graphSave: "Save SVG", graphLoading: "Loading...", graphEmpty: "No labels",
    graphError: "Cannot update while there are compile errors",
    theme: "Theme (auto follows the device)", themes: { auto: "Auto theme", light: "Light", dark: "Dark" },
    templates: "New (templates)", template_game: "A game (sketch)", template_script: "Script DSL", template_lib: "A library (functions and tests)",
  },
};
const SAVE_KEY = "yomi-playground-save";
const FILES_KEY = "yomi-playground-files";
// The single source of earlier versions (read when there are no files).
const SOURCE_KEY = "yomi-playground-source";
const KIND_KEY = "yomi-playground-kind";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
let lang: Lang = (localStorage.getItem("yomi-playground-lang") as Lang) ?? (navigator.language.startsWith("ja") ? "ja" : "en");

// The two workers share the module that the page downloads.
const wasm = compileWasm(wasmUrl);
const runs = new WorkerClient(() => new Worker(new URL("./run-worker.ts", import.meta.url), { type: "module" }), wasm);
const edits = new WorkerClient(() => new Worker(new URL("./edit-worker.ts", import.meta.url), { type: "module" }), wasm);

/** The run in the worker, from its start to its end (an answer that comes for an earlier run is dropped). */
interface Session {
  /** The calls that are not answered yet. */
  pending: number;
  ticking: boolean;
  /** A stop waits for a person. */
  asking: boolean;
  replaying: boolean;
  /** The time of the last frame, and since when the run stands still. */
  last?: number;
  since: number;
  request?: number;
}
let session: Session | undefined;

const sketch = new SketchCanvas($("sketch"));
const frameInput = new FrameInput(sketch, $<HTMLTextAreaElement>("sketch-writer"));
const fiberPanel = new FiberPanel($("fiber-box"), (module, line) => jumpToLocation(module, line, 0));
const qualityView = new QualityView(
  $("quality"),
  $("view-quality"),
  (module, line) => `${fileOf(module) ?? module}${line === null ? "" : `:${line}`}`,
  (module, line) => {
    showView("code");
    jumpToLocation(module, line, 0);
  },
);

// The files, the editor state of each and the one in the view. The text of the file in the view is in the view's state.
let files: File[] = [];
let states: EditorState[] = [];
let active = 0;

const current = () => moduleOf(files[active].name).module;
const fileOf = (module: string) => files.find((f) => moduleOf(f.name).module === module)?.name;
const texts = () => files.map((_, i) => (i === active ? view.state.doc.toString() : states[i].doc.toString()));

/** The files for a worker, with `state` as the text of the file in the view. */
function projectOf(state: EditorState): Project {
  const sources = files.map((f, i) => {
    const { module, kind, dialect } = moduleOf(f.name);
    return { name: module, text: (i === active ? state : states[i]).doc.toString(), kind, dialect };
  });
  return { sources, lang, dialects: dialects(sources) };
}
const project = () => projectOf(view.state);
const queries: EditorQueries = {
  latest: (method, state, ...args) => edits.latest(method, projectOf(state), ...args),
  call: (method, state, ...args) => edits.call(method, projectOf(state), ...args),
};

/** The `script <dialect> {` lines of the block embeddings in a core file: the dialects' names. */
const EMBED_HEAD = /^[ \t]*script[ \t]+([\p{L}_][\p{L}\p{N}_]*)[ \t]*\{[ \t]*(\/\/.*)?$/gmu;
function embeddedDialects(text: string): string[] {
  return [...text.matchAll(EMBED_HEAD)].map((m) => m[1]);
}

/**
 * The dialects of the files: each dialect of a dialect file or of a block embedding whose converter (the core file of
 * the dialect's name) is a file.
 */
function dialects(sources: Project["sources"]): Record<string, string> {
  const modules = new Set(sources.filter((s) => s.kind === "core").map((s) => s.name));
  const out: Record<string, string> = {};
  for (const { kind, dialect, text } of sources) {
    const names = kind === "core" ? embeddedDialects(text) : dialect ? [dialect] : [];
    for (const d of names) if (modules.has(d)) out[d] = d;
  }
  return out;
}

/** The start label: `start` of `main` (or of the first file) when there are several modules. */
function startLabel(): string | undefined {
  if (files.length < 2) return undefined;
  const modules = files.filter((f) => moduleOf(f.name).kind !== "dialect").map((f) => moduleOf(f.name).module);
  return `${modules.includes("main") ? "main" : (modules[0] ?? "main")}::start`;
}

function out(text: string, cls?: string, who?: string) {
  const div = document.createElement("div");
  if (cls) div.className = cls;
  if (who) {
    const span = document.createElement("span");
    span.className = "who";
    span.textContent = who;
    div.append(span);
  }
  div.append(text);
  $("output").append(div);
  div.scrollIntoView({ block: "end" });
}

function button(label: string, onClick: () => void) {
  const b = document.createElement("button");
  b.textContent = label;
  b.onclick = onClick;
  $("answer").append(b);
  return b;
}

function showError(e: unknown) {
  if (e instanceof Restarted) return;
  const err: Failure = e instanceof WorkerFailure ? e.failure : (e as Error);
  out(err.message ?? String(e), "error");
  if (err.diagnostics) showDiagnostics(err.diagnostics);
}

function finish() {
  if (session?.request !== undefined) cancelAnimationFrame(session.request);
  if (session) void showFibers();
  session = undefined;
  $("answer").replaceChildren();
  ($("save") as HTMLButtonElement).disabled = true;
  ($("stop") as HTMLButtonElement).disabled = true;
  setActiveLabel(undefined);
}

function showSketch(show: boolean) {
  $("sketch-box").hidden = !show;
}

/** Calls the run worker for `s`; `undefined` when the run is over by the time it answers. */
async function send<T>(s: Session, method: string, ...args: unknown[]): Promise<T | undefined> {
  s.pending++;
  try {
    const value = await runs.call<T>(method, ...args);
    return session === s ? value : undefined;
  } catch (e) {
    if (session === s) throw e;
    return undefined;
  } finally {
    s.pending--;
  }
}

/** Sends a call that makes the run go on, and shows where it came to. */
async function go(s: Session, method: string, ...args: unknown[]): Promise<void> {
  try {
    const update = await send<Update>(s, method, ...args);
    if (update) show(s, update);
  } catch (e) {
    showError(e);
    finish();
  }
}

/** Starts a run with `method` of the worker. */
async function begin(method: "start" | "load", ...args: unknown[]): Promise<void> {
  const s: Session = { pending: 0, ticking: false, asking: false, replaying: false, since: performance.now() };
  session = s;
  ($("stop") as HTMLButtonElement).disabled = false;
  await runs.settle(SETTLE_MS);
  if (session !== s) return;
  await go(s, method, ...args);
  fiberPanel.clear();
  void showFibers();
}

/** Shows where the run came to: the frame, the stop to answer, the errors and the end. */
function show(s: Session, u: Update) {
  if (u.warnings) showDiagnostics(u.warnings);
  for (const f of u.failures) out(f, "error");
  for (const n of u.notices) out(n, "warning");
  if (u.size) sketch.resize(u.size.width, u.size.height);
  if (u.size || u.shapes) showSketch(true);
  if (u.shapes) {
    sketch.draw(u.shapes);
    frameInput.follow();
  }
  if (s.replaying && u.replaying === 0) setReplaying(s, false);
  if (u.error) {
    showError(new WorkerFailure(u.error));
    return finish();
  }
  if (u.ended) {
    out(TEXTS[lang].end, "meta");
    return finish();
  }
  ($("save") as HTMLButtonElement).disabled = false;
  if (u.at) setActiveLabel(u.at);
  if (u.ask !== undefined) {
    $("answer").replaceChildren();
    s.asking = u.ask !== null;
    s.since = performance.now();
    if (u.ask) showAsk(s, u.ask);
  }
  s.ticking = u.ticking;
  if (!u.ticking) s.last = undefined;
  else if (s.request === undefined) nextFrame(s);
}

/** Lets the time of a frame pass in the run, once the worker is done with the frame before. */
function nextFrame(s: Session) {
  s.request = requestAnimationFrame((now) => {
    s.request = undefined;
    if (session !== s || !s.ticking) return;
    if (s.pending === 0) {
      const dt = s.last === undefined ? 0 : Math.min(MAX_DT, (now - s.last) / 1000);
      s.last = now;
      // While a stop waits for a person, the input is kept for the next frame
      void go(s, "tick", { dt, input: s.asking ? null : frameInput.take() });
    }
    nextFrame(s);
  });
}

/** Takes the run back by about a second. */
async function rewind() {
  const s = session;
  if (!s) return;
  try {
    const update = await send<Update & { frame?: number }>(s, "rewind", REWIND_FRAMES);
    if (!update) return;
    const { frame } = update;
    out(frame === undefined ? TEXTS[lang].noRewind : TEXTS[lang].rewound.replace("{frame}", String(frame)), "meta");
    show(s, update);
  } catch (e) {
    showError(e);
  }
}

/** Runs the scripts as they are now from the start with the seed and the ticks of the last run of frames. */
async function replay(recording?: Recording) {
  recording ??= await runs.call<Recording | undefined>("recording").catch(() => undefined);
  if (!recording || recording.ticks.length === 0) return out(TEXTS[lang].noRecording, "meta");
  reset();
  out(TEXTS[lang].replaying.replace("{frames}", String(recording.ticks.length)), "meta");
  const begun = begin("start", project(), { recording });
  setReplaying(session!, true);
  await begun;
}

function setReplaying(s: Session, on: boolean) {
  if (!on && s.replaying) out(TEXTS[lang].replayDone, "meta");
  s.replaying = on;
  $("sketch-box").classList.toggle("replaying", on);
}

/** Shows a stop and the ways to answer it. */
function showAsk(s: Session, { command, args, fiber }: Ask) {
  const answer = (value: unknown) => {
    $("answer").replaceChildren();
    s.asking = false;
    // The time of a run that ticks is told by the ticks
    const waited = s.ticking ? 0 : (performance.now() - s.since) / 1000;
    void go(s, "answer", fiber, value, waited);
  };
  switch (command) {
    case "ui::say":
      out(String(args[0]));
      button(TEXTS[lang].next, () => answer(null)).focus();
      break;
    case "ui::say_as": {
      // Option<Identity>: null (None) or the identity { id, name }
      const who = args[0] as { name: string } | null;
      out(String(args[1]), undefined, who?.name);
      button(TEXTS[lang].next, () => answer(null)).focus();
      break;
    }
    case "ui::choose":
      (args[0] as string[]).forEach((o, i) => button(o, () => {
        out(`> ${o}`, "meta");
        answer(i);
      }));
      break;
    default: {
      // input::* and other stop commands: answer with JSON
      out(`@${command}(${args.map((a) => JSON.stringify(a)).join(", ")})`, "meta");
      const input = document.createElement("input");
      input.placeholder = "JSON";
      if (command === "input::integer") input.value = String(args[1]);
      if (command === "input::text") input.value = JSON.stringify(args[1]);
      if (command === "input::confirm") input.value = "true";
      $("answer").append(input);
      const give = () => {
        let v: unknown;
        try {
          v = JSON.parse(input.value);
        } catch {
          v = input.value;
        }
        out(`> ${JSON.stringify(v)}`, "meta");
        answer(v);
      };
      input.onkeydown = (e) => { if (e.key === "Enter") give(); };
      button(TEXTS[lang].answer, give);
      input.focus();
    }
  }
}

function reset() {
  finish();
  $("output").replaceChildren();
  $("sketch-box").classList.remove("replaying");
  showSketch(false);
}

function start() {
  reset();
  void begin("start", project(), { seed: Date.now(), start: startLabel() });
}

/** Stops the run (with its worker, when a script does not come to a stop). */
async function stop() {
  if (!session) return;
  finish();
  out(TEXTS[lang].stopped, "meta");
  if (!await runs.settle(SETTLE_MS) && !session) {
    await runs.call("stop").catch(() => {});
    void showFibers();
  }
}

/** Takes the changes of the fibers into the panel, when it is open. */
async function showFibers() {
  if (!fiberPanel.box.open) return;
  const changes = await runs.latest<FiberChanges>("fibers", fiberPanel.version);
  if (changes) fiberPanel.update(changes);
}

/** The JSON of the recordings saved or opened in this page, by the name that `play::recorded` takes. */
const recordings: Record<string, string> = {};

function keepRecording(file: string, json: string) {
  const name = file.replace(/\.json$/i, "");
  recordings[name] = json;
  out(TEXTS[lang].recordingKept.replace("{call}", `@play::recorded(${JSON.stringify(name)})`), "meta");
}

/** Runs the `#[test]` fns and labels of the files and writes one line for each (a running script goes on). */
async function runTests() {
  const t = TEXTS[lang];
  let results: TestResult[];
  try {
    const done = await runs.call<{ warnings: YomiDiagnostic[]; results: TestResult[] }>("tests", project(), recordings);
    showDiagnostics(done.warnings);
    results = done.results;
  } catch (e) {
    return e instanceof Restarted ? out(t.stopped, "meta") : showError(e);
  }
  if (results.length === 0) return out(t.noTests, "meta");
  for (const r of results) {
    const frames = r.frames === undefined ? "" : ` (${t.testFrames.replace("{n}", String(r.frames))})`;
    out(`test ${r.name} ... ${r.ok ? "ok" : "FAILED"}${frames}`, r.ok ? "meta" : "error");
    if (r.error) out(`  ${r.error.message}`, "error");
  }
  const failed = results.filter((r) => !r.ok).length;
  out(t.testSummary.replace("{passed}", String(results.length - failed)).replace("{failed}", String(failed)), "meta");
}

function showDiagnostics(ds: YomiDiagnostic[]) {
  const list = $("diagnostics");
  list.replaceChildren();
  for (const d of ds) {
    const li = document.createElement("li");
    li.className = d.severity;
    const file = fileOf(d.module);
    li.textContent = `${files.length > 1 && file ? `${file}:` : ""}${d.line}:${d.col} [${d.code}] ${d.message}`;
    li.onclick = () => {
      if (d.module !== current() && !openModule(d.module)) return;
      const line = view.state.doc.line(Math.min(d.line, view.state.doc.lines));
      view.dispatch({ selection: { anchor: Math.min(line.from + d.col - 1, line.to) }, scrollIntoView: true });
      view.focus();
    };
    list.append(li);
  }
}

const yomiLinter = linter(async ({ state }) => {
  const module = current();
  storeFiles();
  void judge(projectOf(state));
  const [ds, actions = []] = await Promise.all([
    queries.latest<YomiDiagnostic[]>("check", state),
    // No code actions when the sources do not read
    queries.latest<Action[]>("codeActions", state, module),
  ]);
  if (!ds || view.state.doc !== state.doc) return [];
  showDiagnostics(ds);
  if (ds.some((d) => d.severity === "error")) {
    markGraphStale();
  } else {
    void showGraph();
  }
  return ds.filter((d) => d.module === module).map((d): CmDiagnostic => {
    const from = offsetIn(state, d);
    const lineEnd = state.doc.lineAt(from).to;
    return {
      from,
      to: Math.min(from + 1, lineEnd),
      severity: d.severity,
      message: `[${d.code}] ${d.message}`,
      actions: fixesFor(actions, d.code, d, module),
    };
  });
}, { delay: 400 });

// The verdict on the scripts as they are, for the "Quality" view and the mark on its tab.
let checks: WorkerClient | undefined;
let judged = "";
async function judge(project: Project) {
  const options = { start: startLabel(), maxStates: QUALITY_STATES };
  const key = JSON.stringify([project, options]);
  if (key === judged) return;
  judged = key;
  qualityView.wait();
  checks ??= new WorkerClient(() => new Worker(new URL("./check-worker.ts", import.meta.url), { type: "module" }), wasm);
  const client = checks;
  // The verdict on the scripts before is not needed any more
  await client.settle(0);
  if (key !== judged) return;
  let slow = false;
  const timer = window.setTimeout(() => {
    slow = true;
    void client.settle(0);
  }, QUALITY_MS);
  try {
    const report = await client.call<Report>("report", project, options);
    if (key !== judged) return;
    qualityView.show(report);
    reached = { project, labels: report.labels };
    void showReached();
  } catch (e) {
    if (key === judged) qualityView.giveUp(slow ? undefined : (e as Error).message);
  } finally {
    window.clearTimeout(timer);
  }
}

// What the exploration reached, drawn on the label graph once the "Quality" view is open.
let reached: { project: Project; labels: ReachedLabel[] } | undefined;
async function showReached() {
  if (!reached || $("quality").hidden) return;
  const { project, labels } = reached;
  const mine = reached;
  const svg = labels.length === 0 ? undefined : await edits.latest<string | null>("graph", project, "TB", labels);
  if (reached !== mine) return;
  reached = undefined;
  qualityView.showChart(svg ?? undefined);
}

/** Shows the code (with the output beside it) or the verdict on it, in the whole page. */
function showView(name: "code" | "quality") {
  document.querySelector("main")!.hidden = name !== "code";
  $("quality").hidden = name !== "quality";
  $("view-code").ariaPressed = String(name === "code");
  $("view-quality").ariaPressed = String(name === "quality");
  if (name === "code") view.requestMeasure();
  else void showReached();
}

// Label transition graph rendered by the lazy-loaded diagram WASM when `#graph-box` is open.
let graphSeq = 0;
let activeLabelId: string | undefined;

function applyActiveLabel() {
  const nodes = $("graph-canvas").querySelectorAll<SVGGElement>('g[data-kind="node"]');
  for (const g of nodes) {
    g.classList.toggle("active", activeLabelId !== undefined && g.getAttribute("data-id") === activeLabelId);
  }
}

function setActiveLabel(id: string | undefined) {
  activeLabelId = id;
  applyActiveLabel();
}

function markGraphStale() {
  const box = $("graph-box") as HTMLDetailsElement;
  if (!box.open) return;
  $("graph-canvas").classList.add("stale");
  $("graph-status").textContent = TEXTS[lang].graphError;
}

function jumpToLocation(module: string, line: number, col: number) {
  if (!module || line <= 0) return;
  if (module !== current() && !openModule(module)) return;
  const target = view.state.doc.line(Math.min(line, view.state.doc.lines));
  const offset = col > 0 ? Math.min(target.from + col - 1, target.to) : target.from;
  view.dispatch({ selection: { anchor: offset }, scrollIntoView: true });
  view.focus();
}

async function showGraph(): Promise<void> {
  const box = $("graph-box") as HTMLDetailsElement;
  if (!box.open) return;
  const seq = ++graphSeq;
  const canvas = $("graph-canvas");
  const status = $("graph-status");
  const saveBtn = $("graph-save") as HTMLButtonElement;
  if (canvas.childElementCount === 0) status.textContent = TEXTS[lang].graphLoading;
  const dir = (($("graph-dir") as HTMLSelectElement).value || "TB") as DiagramDir;
  try {
    const svg = await edits.call<string | null>("graph", project(), dir);
    if (seq !== graphSeq) return;
    canvas.classList.remove("stale");
    saveBtn.disabled = svg === null;
    status.textContent = svg === null ? TEXTS[lang].graphEmpty : "";
    if (svg === null) return canvas.replaceChildren();
    canvas.innerHTML = svg;
    applyActiveLabel();
  } catch (e) {
    if (seq !== graphSeq) return;
    if (e instanceof WorkerFailure && e.failure.kind === "compile") return markGraphStale();
    status.textContent = e instanceof Error ? e.message : String(e);
  }
}

// The core source that the dialect file in the view lowers to, beside the editor (read-only).
type Lowered = { core: string; problems: { line: number; col: number; message: string }[]; mappingErrors: string[] };
let loweredTimer: number | undefined;
async function showLowered() {
  window.clearTimeout(loweredTimer);
  const box = $("lowered-box");
  const { kind, dialect } = moduleOf(files[active].name);
  // A core file with block embeddings in a dialect shows the whole file with the blocks lowered
  const embeds = kind === "core" && embeddedDialects(view.state.doc.toString()).length > 0;
  box.hidden = kind !== "dialect" && !embeds;
  if (box.hidden) return;
  $("lowered-title").textContent = TEXTS[lang].lowered;
  const notes = $("lowered-notes");
  const note = (text: string) => {
    const li = document.createElement("li");
    li.textContent = text;
    notes.append(li);
  };
  if (!embeds && (!dialect || !(dialect in project().dialects))) {
    $("lowered").textContent = "";
    notes.replaceChildren();
    note(TEXTS[lang].noConverter);
    return;
  }
  const { state } = view;
  let l: Lowered | null = null;
  let error: string | undefined;
  try {
    l = await queries.call<Lowered | null>("dialectLower", state, current());
  } catch (e) {
    error = e instanceof Error ? e.message : String(e);
  }
  if (view.state.doc !== state.doc) return;
  $("lowered").textContent = l?.core ?? "";
  notes.replaceChildren();
  if (error !== undefined) note(error);
  for (const p of l?.problems ?? []) note(`${p.line}:${p.col}: ${p.message}`);
  for (const m of l?.mappingErrors ?? []) note(m);
}
const loweredUpdate = EditorView.updateListener.of((u) => {
  if (!u.docChanged || moduleOf(files[active].name).kind === "script") return;
  window.clearTimeout(loweredTimer);
  loweredTimer = window.setTimeout(() => void showLowered(), 400);
});

// Hot reload: while a run goes on, an edit that compiles is swapped into it, keeping the stop point and the variables.
let reloadTimer: number | undefined;
async function hotReload() {
  const s = session;
  if (!s) return;
  let update: Update | undefined;
  try {
    update = await send<Update>(s, "reload", project());
  } catch (e) {
    if (e instanceof Restarted) return;
    const { code, message, locals } = (e as WorkerFailure).failure ?? e;
    const lost = locals?.length ? `${TEXTS[lang].positionLost} (${locals.join(", ")})` : TEXTS[lang].positionLost;
    return out(`${TEXTS[lang].reloadFailed} ${code === "position_lost" ? lost : message}`, "error");
  }
  // Without warnings (an empty list counts), the scripts did not compile: the editor shows the errors
  if (!update?.warnings) return;
  out(TEXTS[lang].reloaded, "meta");
  show(s, update);
}
const reloadUpdate = EditorView.updateListener.of((u) => {
  if (!u.docChanged || !session) return;
  window.clearTimeout(reloadTimer);
  reloadTimer = window.setTimeout(() => void hotReload(), 500);
});

// A shared URL stands for the text it was made from: drop it once the text is edited, so that reloading keeps the edits.
let settingSource = false;
const dropSharedUrl = EditorView.updateListener.of((u) => {
  if (u.docChanged && !settingSource && location.hash) history.replaceState(null, "", location.pathname + location.search);
});

const language = new Compartment();
// A core file also gets the ranges of its block embeddings in a dialect (none without them)
const languageOf = (name: string) => {
  const kind = moduleOf(name).kind;
  if (kind === "dialect") return dialectHighlight(queries, current);
  return kind === "core" ? [yomiLanguage, dialectHighlight(queries, current)] : yomiLanguage;
};

function stateOf(file: File): EditorState {
  return EditorState.create({
    doc: file.text,
    extensions: [
      basicSetup,
      editorTheme(),
      keymap.of([indentWithTab]),
      language.of(languageOf(file.name)),
      yomiLinter,
      yomiEditor(queries, current, openModule),
      dropSharedUrl,
      loweredUpdate,
      reloadUpdate,
    ],
  });
}

const view = new EditorView({ parent: $("editor") });

function applyTheme() {
  const effects = themeEffect();
  view.dispatch({ effects });
  states = states.map((s, i) => (i === active ? view.state : s.update({ effects }).state));
}

/** Keeps the files (and the one in the view) for the next visit. */
function storeFiles() {
  const stored = texts().map((text, i) => ({ name: files[i].name, text }));
  localStorage.setItem(FILES_KEY, JSON.stringify({ files: stored, active }));
}

/** Shows the file `i` in the view. */
function openFile(i: number) {
  if (i === active) return;
  if (active >= 0) states[active] = view.state;
  active = i;
  view.setState(states[i]);
  showTabs();
  storeFiles();
  forceLinting(view);
}

/** Shows the file of `module` in the view, if there is one. */
function openModule(module: string): boolean {
  const i = files.findIndex((f) => moduleOf(f.name).module === module);
  if (i < 0) return false;
  openFile(i);
  return true;
}

/** Replaces all the files (an example, a shared URL or the stored files). */
function setFiles(next: File[], at = 0) {
  reset();
  void edits.latest("relayout");
  files = next.map((f) => ({ ...f }));
  states = files.map(stateOf);
  active = Math.min(at, files.length - 1);
  settingSource = true;
  view.setState(states[active]);
  settingSource = false;
  showTabs();
  forceLinting(view);
}

/** Checks a new name for the file `i` (`undefined` for a new file): a message, or `undefined` if it can be used. */
function nameProblem(name: string, i?: number): string | undefined {
  if (!isFileName(name)) return TEXTS[lang].badName;
  const module = moduleOf(name).module;
  if (files.some((f, j) => j !== i && moduleOf(f.name).module === module)) return TEXTS[lang].sameName;
  return undefined;
}

function askName(message: string, initial: string, i?: number): string | undefined {
  let name = window.prompt(message, initial)?.trim();
  while (name) {
    const problem = nameProblem(name, i);
    if (!problem) return name;
    name = window.prompt(`${problem}\n${message}`, name)?.trim();
  }
  return undefined;
}

function renameFile(i: number, name: string) {
  states[active] = view.state;
  const old = moduleOf(files[i].name).kind === "dialect";
  files[i] = { ...files[i], name };
  if (old || moduleOf(name).kind === "dialect") {
    states[i] = states[i].update({ effects: language.reconfigure(languageOf(name)) }).state;
    if (i === active) view.setState(states[i]);
  }
  showTabs();
  storeFiles();
  forceLinting(view);
}

function addFile() {
  const name = askName(TEXTS[lang].newFile, "new.yomi");
  if (!name) return;
  states[active] = view.state;
  const { kind, module } = moduleOf(name);
  files.push({ name, text: newFileText(kind, module, lang) });
  states.push(stateOf(files[files.length - 1]));
  openFile(files.length - 1);
}

function closeFile(i: number) {
  if (files.length < 2 || !window.confirm(`${files[i].name}${TEXTS[lang].closeFile}`)) return;
  states[active] = view.state;
  files.splice(i, 1);
  states.splice(i, 1);
  const next = i < active ? active - 1 : Math.min(active, files.length - 1);
  active = -1;
  openFile(next);
}

/** Draws the tabs of the files and the kind of the file in the view. */
function showTabs() {
  const t = TEXTS[lang];
  const tabs = $("tabs");
  tabs.replaceChildren();
  files.forEach((f, i) => {
    const tab = document.createElement("span");
    tab.className = i === active ? "tab active" : "tab";
    const label = document.createElement("button");
    label.textContent = f.name;
    label.title = t.tabsHint;
    label.onclick = () => openFile(i);
    label.ondblclick = () => {
      const name = askName(t.rename, f.name, i);
      if (name && name !== f.name) renameFile(i, name);
    };
    tab.append(label);
    if (files.length > 1) {
      const close = document.createElement("button");
      close.className = "close";
      close.textContent = "×";
      close.setAttribute("aria-label", `close ${f.name}`);
      close.onclick = () => closeFile(i);
      tab.append(close);
    }
    tabs.append(tab);
  });
  const add = document.createElement("button");
  add.className = "add";
  add.textContent = "+";
  add.title = t.addFile;
  add.setAttribute("aria-label", t.addFile);
  add.onclick = addFile;
  tabs.append(add);
  const { kind } = moduleOf(files[active].name);
  const kinds = $("kind") as HTMLSelectElement;
  kinds.value = kind;
  kinds.disabled = kind === "dialect";
  void showLowered();
}

/** Changes the kind of the file in the view (its name: `name.yomi` or `name.script.yomi`). */
function setKind(k: Kind) {
  const { module, kind } = moduleOf(files[active].name);
  if (k === kind || k === "dialect") return;
  renameFile(active, fileName(module, k));
}

/** The files stored by this or an earlier version, or the first example. */
function storedFiles(): { files: File[]; active: number } {
  try {
    const stored = JSON.parse(localStorage.getItem(FILES_KEY) ?? "null") as { files: File[]; active: number } | null;
    if (stored && Array.isArray(stored.files) && stored.files.length > 0) return stored;
  } catch {
    // stored by a broken version: use the rest
  }
  const text = localStorage.getItem(SOURCE_KEY);
  if (text !== null) {
    const kind = localStorage.getItem(KIND_KEY) === "script" ? "script" : "core";
    return { files: [{ name: fileName("main", kind), text }], active: 0 };
  }
  return { files: examples[0].files, active: 0 };
}

function applyLang() {
  const t = TEXTS[lang];
  for (const id of ["run", "test", "stop", "format", "save", "load", "share", "rewind", "replay"] as const) $(id).textContent = t[id];
  $("record-save").textContent = t.recordSave;
  $("record-open").textContent = t.recordOpen;
  const select = $("example") as HTMLSelectElement;
  const chosen = select.value;
  const group = (k: Kind | "multi") => {
    const g = document.createElement("optgroup");
    g.label = t[k];
    g.append(...examples.filter((e) => e.group === k).map((e) => new Option(e.title[lang], e.id)));
    return g;
  };
  const fresh = document.createElement("optgroup");
  fresh.label = t.templates;
  fresh.append(...TEMPLATE_KINDS.map((k) => new Option(t[`template_${k}`], `template:${k}`)));
  select.replaceChildren(...(["core", "script", "dialect", "multi"] as const).map(group).filter((g) => g.childElementCount > 0), fresh);
  if (chosen) select.value = chosen;
  const kinds = $("kind") as HTMLSelectElement;
  const dialect = new Option(t.dialect, "dialect");
  dialect.disabled = true;
  kinds.replaceChildren(new Option(t.core, "core"), new Option(t.script, "script"), dialect);
  showTabs();
  $("graph-title").textContent = t.graph;
  fiberPanel.setLang(lang);
  $("view-code").textContent = qualityTexts(lang).code;
  qualityView.setLang(lang);
  $("graph-relayout").textContent = t.relayout;
  $("graph-save").textContent = t.graphSave;
  $("sketch").title = t.canvasHint;
  ($("lang") as HTMLSelectElement).value = lang;
  const themes = $("theme") as HTMLSelectElement;
  themes.ariaLabel = themes.title = t.theme;
  themes.replaceChildren(...(["auto", "light", "dark"] as const).map((k) => new Option(t.themes[k], k)));
  themes.value = theme();
  document.documentElement.lang = lang;
}

async function loadShared() {
  const shared = await readShared();
  if (shared) setFiles(shared.files, shared.active);
}

async function main() {
  const stored = storedFiles();
  setFiles(stored.files, stored.active);
  applyLang();
  wasm.catch(showError);
  await loadShared();

  $("view-code").onclick = () => showView("code");
  $("view-quality").onclick = () => showView("quality");
  // What these write is beside the code
  for (const id of ["run", "test", "save", "load", "share"]) $(id).addEventListener("click", () => showView("code"));
  $("run").onclick = start;
  $("test").onclick = () => void runTests();
  $("rewind").onclick = () => void rewind();
  $("replay").onclick = () => void replay();
  $("record-save").onclick = async () => {
    const recording = await runs.call<Recording | undefined>("recording").catch(() => undefined);
    if (!recording) return out(TEXTS[lang].noRecording, "meta");
    const json = JSON.stringify(recording);
    const blob = new Blob([json], { type: "application/json" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = "yomi-recording.json";
    keepRecording(a.download, json);
    a.click();
    URL.revokeObjectURL(a.href);
  };
  $("record-open").onclick = () => $("record-file").click();
  $("record-file").onchange = async () => {
    const input = $("record-file") as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    const json = await file.text();
    const recording = readRecording(json);
    if (!recording) return out(TEXTS[lang].badRecording, "meta");
    await replay(recording);
    keepRecording(file.name, json);
  };
  $("stop").onclick = () => void stop();
  $("format").onclick = async () => {
    const { state } = view;
    try {
      const text = await queries.call<string>("format", state, current());
      if (view.state.doc !== state.doc) return;
      view.dispatch({ changes: { from: 0, to: state.doc.length, insert: text } });
    } catch (e) {
      showError(e);
    }
  };
  $("save").onclick = async () => {
    if (!session) return;
    const size = { width: sketch.width, height: sketch.height, shown: !$("sketch-box").hidden };
    const saved = texts().map((text, i) => ({ name: files[i].name, text }));
    try {
      const bytes = await send<Uint8Array>(session, "save");
      if (!bytes) return;
      localStorage.setItem(SAVE_KEY, JSON.stringify({ files: saved, size, bytes: Array.from(bytes) }));
      out(TEXTS[lang].saved, "meta");
    } catch (e) {
      showError(e);
    }
  };
  $("load").onclick = () => {
    const saved = localStorage.getItem(SAVE_KEY);
    if (!saved) return out(TEXTS[lang].noSave, "meta");
    const { bytes, size } = JSON.parse(saved) as { bytes: number[]; size?: { width: number; height: number; shown: boolean } };
    reset();
    // The size of the canvas is not in the save (frame::size does not stop again after a load).
    if (size) {
      sketch.resize(size.width, size.height);
      showSketch(size.shown);
    }
    out(TEXTS[lang].restart, "meta");
    void begin("load", project(), new Uint8Array(bytes), startLabel(), size);
  };
  $("share").onclick = async () => {
    const url = await shareUrl({ files: texts().map((text, i) => ({ name: files[i].name, text })), active });
    history.replaceState(null, "", url);
    try {
      await navigator.clipboard.writeText(url);
      out(TEXTS[lang].copied, "meta");
    } catch {
      out(TEXTS[lang].shareUrl + url, "meta");
    }
  };
  ($("example") as HTMLSelectElement).onchange = (e) => {
    const value = (e.target as HTMLSelectElement).value;
    if (value.startsWith("template:")) {
      setFiles(templateFiles(value.slice("template:".length) as TemplateKind, lang));
      return;
    }
    const ex = examples.find((x) => x.id === value);
    if (ex) setFiles(ex.files);
  };
  ($("kind") as HTMLSelectElement).onchange = (e) => setKind((e.target as HTMLSelectElement).value as Kind);
  ($("lang") as HTMLSelectElement).onchange = (e) => {
    lang = (e.target as HTMLSelectElement).value as Lang;
    localStorage.setItem("yomi-playground-lang", lang);
    applyLang();
    forceLinting(view);
  };
  ($("theme") as HTMLSelectElement).onchange = (e) => {
    setTheme((e.target as HTMLSelectElement).value as Theme);
    applyTheme();
  };
  onDeviceTheme(applyTheme);
  fiberPanel.box.addEventListener("toggle", () => {
    fiberPanel.redraw();
    void showFibers();
  });
  window.setInterval(() => { if (session) void showFibers(); }, FIBERS_MS);
  $("graph-box").addEventListener("toggle", () => {
    if (($("graph-box") as HTMLDetailsElement).open) void showGraph();
  });
  ($("graph-dir") as HTMLSelectElement).onchange = () => {
    void edits.latest("relayout");
    void showGraph();
  };
  $("graph-relayout").onclick = () => {
    void edits.latest("relayout");
    void showGraph();
  };
  ($("graph-save") as HTMLButtonElement).disabled = true;
  $("graph-save").onclick = () => {
    const svgEl = $("graph-canvas").querySelector("svg");
    if (!svgEl) return;
    const blob = new Blob([svgEl.outerHTML], { type: "image/svg+xml;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "label-graph.svg";
    a.click();
    URL.revokeObjectURL(url);
  };
  $("graph-canvas").onclick = (e) => {
    const target = (e.target as Element | null)?.closest("g[data-kind]");
    if (!target) return;
    const mod = target.getAttribute("data-module") ?? "";
    const line = Number(target.getAttribute("data-line") ?? "0");
    const col = Number(target.getAttribute("data-col") ?? "0");
    jumpToLocation(mod, line, col);
  };
  window.addEventListener("hashchange", loadShared);
}

main();
