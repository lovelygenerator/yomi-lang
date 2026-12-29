// The host of a run: compiles the scripts, answers what needs no person (`frame::size`, and `flow::wait` as time passes),
// gives the ticks to `frame::next`, and keeps the record for "rewind", "replay" and the fiber panel. It has no DOM: it runs
// in a worker (`run-worker.ts`), and the page shows what it returns.
import type { Program, Run } from "./pkg/yomi_wasm.js";
import { type FiberEvent, FiberLog, type LiveFiber, type Stop } from "./fiber-log";
import {
  type Ask, type Failure, failureOf, type FiberChanges, type Project, type RunApi, type Size, type StartOptions, type TestResult,
  type Update, type YomiDiagnostic,
} from "./protocol";
import { FrameLog, type Recording, type Tick } from "./replay";
import type { ShapeList } from "./sketch";
import { measure } from "./text";
import { YomiOf } from "./yomi-of";

interface Step {
  kind: "stop" | "end" | "returned";
  command?: string;
  args?: unknown[];
  fiber?: number;
  position?: { module: string; label: string };
}

const FRAME_COMMANDS = new Set(["frame::size", "frame::next", "frame::tick"]);
/** The stops that go on by themselves: with the time, or with what a person does on the canvas. */
const CANVAS_COMMANDS = new Set([...FRAME_COMMANDS, "flow::wait", "ui::show", "ui::frame"]);
/** The shapes are read with `Run.shapes`, which is much faster than their JSON form. */
const OPTIONS = { omitArgs: ["frame::next", "ui::show", "ui::frame"] };
/** What `Run.ui` gives: the trees of the package `ui` as shapes, and what a person did on them. */
interface UiFrame { shapes: ShapeList; event: { fiber: number; value: unknown } | null; action: string | null; cues: string[] }
/** The canvas before `frame::size`. */
const CANVAS: Size = { width: 320, height: 240 };
/** The longest time that waiting for a person adds to the record (longer ones would hide the rest). */
const MAX_WAITED = 5;

export class RunHost implements RunApi {
  private yomis: YomiOf;
  private program?: Program;
  private run?: Run;
  private frames?: FrameLog;
  private replaying: Tick[] = [];
  private fiberLog = new FiberLog();
  /** The warnings of commands told already in this run. */
  private warned = new Set<string>();
  /** The seconds since the start, as the scripts see them. */
  private time = 0;
  private resumed = new Set<number>();
  /** The stops after the last step. */
  private waiting: Step[] = [];
  private size?: Size;
  /** The canvas of the page, for the layout of `ui` (`undefined`: the page may still have that of the run before). */
  private canvas?: Size;
  /** The shapes of `frame::next` on the canvas, under those of `ui`. */
  private drawn: ShapeList[] = [];
  /** What the canvas shows after a tick that answered nothing, when `ui` changed it. */
  private uiShapes?: ShapeList[];
  /** Whether `ui` showed something at the last tick. */
  private ui = false;
  /** The fiber of the stop that the page shows (it is not sent again while it waits). */
  private shownFiber?: number;

  constructor(decls: string) {
    this.yomis = new YomiOf(decls);
  }

  start(project: Project, options: StartOptions): Update {
    const { seed, start, ticks }: Recording = "recording" in options ? options.recording : { ...options, ticks: [] };
    this.stop();
    this.canvas = undefined;
    return this.compiled(project, (program) => {
      this.frames = new FrameLog(seed, start);
      this.replaying = [...ticks];
      this.run = program.start({ seed: this.frames.seed, start: this.frames.start, recordFibers: true });
    });
  }

  load(project: Project, bytes: Uint8Array, start?: string, size?: Size): Update {
    this.stop();
    this.canvas = size;
    return this.compiled(project, (program) => {
      this.frames = undefined;
      this.run = program.load(bytes, { start, recordFibers: true });
    });
  }

  private compiled(project: Project, begin: (program: Program) => void): Update {
    let warnings: YomiDiagnostic[] | undefined;
    try {
      this.compile(project);
      warnings = this.program!.warnings as YomiDiagnostic[];
      begin(this.program!);
    } catch (e) {
      return { ...this.failed(e), warnings };
    }
    this.fiberLog = new FiberLog(this.fiberLog.version + 1);
    this.warned.clear();
    this.time = 0;
    return { ...this.step(), warnings };
  }

  private compile(project: Project) {
    const next = this.yomis.get(project).compile(project.sources);
    this.program?.free();
    this.program = next;
  }

  answer(fiber: number, value: unknown, waited: number): Update {
    // The stop may have gone while the answer was on its way (another flow cancelled the fiber)
    if (!this.waiting.some((w) => w.fiber === fiber)) return this.idle();
    this.time += Math.min(waited, MAX_WAITED);
    try {
      this.resume(fiber, value);
    } catch (e) {
      return this.failed(e);
    }
    return this.step();
  }

  tick(live: Tick): Update {
    // While a stop waits for a person, the frames wait too, and the time that passes is not one of the record
    const frames = !this.asked() && live.input !== null;
    const tick = (frames && this.replaying.shift()) || live;
    try {
      if (!this.give(tick, frames)) return { ...this.idle(), shapes: this.uiShapes };
    } catch (e) {
      return this.failed(e);
    }
    return this.step();
  }

  /** Lets the time of `tick` pass and, with `frames`, gives it to the flows at frame stops. Whether a flow goes on. */
  private give(tick: Tick, frames: boolean): boolean {
    const run = this.run!;
    this.uiShapes = undefined;
    if (frames && this.frames?.wantsSnapshot()) this.frames.addSnapshot(run.save(), this.time);
    const waits = this.waiting.filter((w) => w.command === "flow::wait");
    this.time += tick.dt;
    let went = false;
    if (waits.length > 0 && run.elapse(tick.dt)) {
      went = true;
      const still = new Set((run.waiting(OPTIONS) as Step[]).map((w) => w.fiber));
      for (const w of waits) if (!still.has(w.fiber)) this.resumed.add(w.fiber!);
    }
    if (frames) {
      for (const w of this.waiting.filter((w) => FRAME_COMMANDS.has(w.command!))) {
        run.resumeFiber(w.fiber!, tick);
        went = true;
      }
      if (this.operate(tick)) went = true;
      this.frames?.record(tick);
    }
    return went;
  }

  /** Gives the input to the trees of `ui`. Whether it answered a `ui::show` or a `ui::frame`. */
  private operate(tick: Tick): boolean {
    const ui = this.showUi(tick);
    this.uiShapes = ui || this.ui ? [...this.drawn, ...(ui ? [ui.shapes] : [])] : undefined;
    this.ui = ui !== null;
    if (!ui?.event) return false;
    this.resume(ui.event.fiber, ui.event.value);
    return true;
  }

  private showUi(tick: Tick | null): UiFrame | null {
    const { width, height } = this.canvas ?? CANVAS;
    const ui = this.run!.ui(width, height, tick, measure) as UiFrame | null;
    if (ui && !this.canvas) this.canvas = this.size = CANVAS;
    return ui;
  }

  private resume(fiber: number, value: unknown) {
    this.run!.resumeFiber(fiber, value);
    this.resumed.add(fiber);
    if (fiber === this.shownFiber) this.shownFiber = undefined;
  }

  rewind(frames: number): Update & { frame?: number } {
    const back = this.frames?.rewind(frames);
    if (!this.run || !back) return this.idle();
    this.fiberLog.cut(back.snapshot.time);
    this.time = back.snapshot.time;
    let update: Update;
    try {
      const before = this.run;
      this.run = this.program!.load(back.snapshot.bytes, { start: this.frames!.start, recordFibers: true });
      before.free();
      this.shownFiber = undefined;
      update = this.step();
      for (const tick of back.ticks) {
        if (update.ended || this.asked()) break;
        const { size, failures, notices } = update;
        this.give(tick, true);
        update = this.step();
        update = { ...update, size: update.size ?? size, failures: [...failures, ...update.failures], notices: [...notices, ...update.notices] };
      }
    } catch (e) {
      return this.failed(e);
    }
    return { ...update, frame: this.frames!.frame };
  }

  reload(project: Project): Update {
    if (!this.run) return this.idle();
    let next: Program;
    try {
      next = this.yomis.get(project).compile(project.sources);
    } catch {
      return this.idle(); // the editor shows the errors; the run goes on with the scripts it has
    }
    try {
      this.run.reload(next);
    } catch (e) {
      next.free();
      throw e;
    }
    this.program?.free();
    this.program = next;
    this.shownFiber = undefined;
    return { ...this.step(), warnings: next.warnings as YomiDiagnostic[] };
  }

  tests(project: Project, recordings: Record<string, string> = {}) {
    // A running script goes on with its own program
    const program = this.yomis.get(project).compile(project.sources);
    const results = program.runTests(undefined, recordings) as TestResult[];
    const warnings = program.warnings as YomiDiagnostic[];
    program.free();
    return { warnings, results };
  }

  save(): Uint8Array {
    return this.run!.save();
  }

  recording(): Recording | undefined {
    return this.frames && this.frames.frame > 0 ? this.frames.toRecording() : undefined;
  }

  stop() {
    if (this.run) this.fiberLog.finish(this.time, "stopped");
    this.close();
  }

  fibers(since: number): FiberChanges {
    const { rows, all } = this.fiberLog.changes(since);
    return { rows, all, version: this.fiberLog.version, time: this.time, dropped: this.fiberLog.dropped };
  }

  private close() {
    this.run?.free();
    this.run = undefined;
    this.waiting = [];
    this.replaying = [];
    this.resumed.clear();
    this.shownFiber = undefined;
    this.drawn = [];
    this.uiShapes = undefined;
    this.ui = false;
  }

  /** The stops that a person answers in the page. */
  private asked(): boolean {
    return this.waiting.some((w) => !CANVAS_COMMANDS.has(w.command!));
  }

  /** Nothing changed for the page. */
  private idle(): Update {
    return { failures: [], notices: [], ticking: this.run !== undefined && this.ticking(), ended: this.run === undefined, replaying: this.replaying.length };
  }

  private ticking(): boolean {
    return !this.asked() || this.waiting.some((w) => w.command === "flow::wait");
  }

  /** Runs to the next stops, answering `frame::size` on the way. */
  private step(): Update {
    const run = this.run!;
    const failures: string[] = [];
    const notices: string[] = [];
    this.size = undefined;
    for (;;) {
      let first: Step | undefined;
      let error: unknown;
      this.waiting = [];
      try {
        first = run.next(OPTIONS) as Step;
        if (first.kind === "stop") this.waiting = run.waiting(OPTIONS) as Step[];
      } catch (e) {
        error = e;
      }
      for (const f of run.failedFibers() as { message: string }[]) failures.push(f.message);
      for (const w of run.commandWarnings() as { code: string; message: string; module: string; line: number }[]) {
        const key = `${w.module}:${w.line}:${w.code}`;
        if (this.warned.has(key)) continue;
        this.warned.add(key);
        notices.push(w.message);
      }
      this.recordFibers();
      if (!first) return { ...this.failed(error), failures, notices };
      if (first.kind !== "stop") {
        this.fiberLog.finish(this.time, "returned");
        this.close();
        return { ...this.idle(), failures, notices, size: this.size, ask: null };
      }
      const sizes = this.waiting.filter((w) => w.command === "frame::size");
      if (sizes.length === 0 || this.asked()) return { ...this.shown(first), failures, notices };
      for (const w of sizes) {
        const [width, height] = w.args as [number, number];
        this.canvas = this.size = { width, height };
        run.resumeFiber(w.fiber!, null);
      }
    }
  }

  private shown(first: Step): Update {
    const asks = this.waiting.filter((w) => !CANVAS_COMMANDS.has(w.command!));
    let ask: Ask | null | undefined = null;
    if (asks.some((w) => w.fiber === this.shownFiber)) {
      ask = undefined;
    } else if (asks.length > 0) {
      ask = { command: asks[0].command!, args: asks[0].args!, fiber: asks[0].fiber! };
      this.shownFiber = ask.fiber;
    }
    const nexts = this.waiting.filter((w) => w.command === "frame::next");
    if (nexts.length > 0) this.drawn = nexts.map((w) => this.run!.shapes(w.fiber!) as ShapeList);
    const ui = this.showUi(null);
    const changed = nexts.length > 0 || ui !== null || this.ui;
    this.ui = ui !== null;
    const shapes = changed ? [...this.drawn, ...(ui ? [ui.shapes] : [])] : [];
    const at = first.position && `${first.position.module}::${first.position.label}`;
    return { ...this.idle(), at, size: this.size, shapes: shapes.length > 0 ? shapes : undefined, ask };
  }

  private recordFibers() {
    const run = this.run!;
    const stops = new Map(this.waiting.map((w) => [w.fiber!, stopOf(w)]));
    this.fiberLog.step(this.time, run.fiberEvents() as FiberEvent[], run.fibers() as LiveFiber[], stops, this.resumed);
    this.resumed.clear();
  }

  private failed(e: unknown): Update {
    const error: Failure = failureOf(e);
    this.fiberLog.finish(this.time, "failed", error.code ?? error.message);
    this.close();
    return { ...this.idle(), error, ask: null };
  }
}

/** `flow::wait(0.5)`; the frame stops without arguments. */
function stopOf({ command, args = [], position }: Step): Stop {
  const module = position?.module;
  if (FRAME_COMMANDS.has(command!) || command === "ui::frame") return { text: command!, kind: "time", module };
  const text = `${command}(${args.map((a) => (typeof a === "string" ? a : JSON.stringify(a))).join(", ")})`;
  return { text, kind: command === "flow::wait" ? "time" : "command", module };
}
