// The messages between the page and its two workers: `run-worker.ts` (compiles and runs the scripts) and
// `edit-worker.ts` (answers the editor). Everything here can be cloned by `postMessage`.
import type { FiberRow } from "./fiber-log";
import type { Recording, Tick } from "./replay";
import type { ShapeList } from "./sketch";

export interface Source { name: string; text: string; kind?: string; dialect?: string }
/** The files and the settings that a `Yomi` is made with. */
export interface Project { sources: Source[]; lang: string; dialects: Record<string, string> }

export interface YomiDiagnostic {
  severity: "error" | "warning"; code: string; message: string; module: string; line: number; col: number;
}
/** A `YomiError` (or another error) thrown in a worker. */
export interface Failure { message: string; kind?: string; code?: string; diagnostics?: YomiDiagnostic[]; locals?: string[] }

/** A stop of `Run.next` that a person answers. */
export interface Ask { command: string; args: unknown[]; fiber: number }

export interface Size { width: number; height: number }

/** What the page shows after the run went on. */
export interface Update {
  /** The warnings of the scripts, when they were compiled for this. */
  warnings?: YomiDiagnostic[];
  /** The messages of the flows that a runtime error ended on the way (the others go on). */
  failures: string[];
  /** The warnings that commands left on the way, each position once in a run (the script goes on). */
  notices: string[];
  /** The run cannot go on (or the scripts did not compile). */
  error?: Failure;
  /** The label of the earliest stop. */
  at?: string;
  /** The size of the canvas, told by `frame::size` or by the first screen of `ui`. */
  size?: Size;
  /** The shapes to draw, one list for each flow at `frame::next`, then that of `ui`. */
  shapes?: ShapeList[];
  /** The stop to answer now. `null`: none; `undefined`: the one shown before stays. */
  ask?: Ask | null;
  /** The run goes on with the time that passes (`tick`). */
  ticking: boolean;
  ended: boolean;
  /** The recorded ticks still to give. */
  replaying: number;
}

export interface TestResult { name: string; ok: boolean; frames?: number; error?: { message: string } }

export interface FiberChanges {
  version: number;
  time: number;
  /** The rows changed since the version asked for (all of them with `all`: drop the others). */
  rows: FiberRow[];
  all: boolean;
  /** The ended fibers that are no longer kept. */
  dropped: number;
}

/** A new run, or one that is given the recorded ticks again. */
export type StartOptions = { seed: number; start?: string } | { recording: Recording }

/** The calls that the run worker answers. */
export interface RunApi {
  start(project: Project, options: StartOptions): Update;
  /** `size` is that of the canvas on the page (it is not in the save). */
  load(project: Project, bytes: Uint8Array, start?: string, size?: Size): Update;
  /** Gives the answer of a person to the stop of `fiber`, `waited` seconds after the last call. */
  answer(fiber: number, value: unknown, waited: number): Update;
  tick(tick: Tick): Update;
  rewind(frames: number): Update & { frame?: number };
  reload(project: Project): Update;
  /** `recordings` holds the JSON of the recordings that `play::recorded` reads, by name. */
  tests(project: Project, recordings?: Record<string, string>): { warnings: YomiDiagnostic[]; results: TestResult[] };
  save(): Uint8Array;
  recording(): Recording | undefined;
  stop(): void;
  fibers(since: number): FiberChanges;
}

export interface Request { id: number; method: string; args: unknown[] }
export type Response = { id: number; value: unknown } | { id: number; failure: Failure };
/** The first message to a worker. */
export interface Setup { wasm: WebAssembly.Module }

export function failureOf(e: unknown): Failure {
  const { message, kind, code, diagnostics, locals } = e as Failure;
  return { message: message ?? String(e), kind, code, diagnostics, locals };
}

/** Answers the requests to this worker with `handle`, one after another, once the WASM module is there. */
export function serve(setup: (wasm: WebAssembly.Module) => void, handle: (method: string, args: unknown[]) => unknown) {
  let last: Promise<void> = Promise.resolve();
  self.onmessage = (e: MessageEvent<Setup | Request>) => {
    const m = e.data;
    if ("wasm" in m) return setup(m.wasm);
    last = last.then(async () => {
      let response: Response;
      try {
        response = { id: m.id, value: await handle(m.method, m.args) };
      } catch (err) {
        response = { id: m.id, failure: failureOf(err) };
      }
      self.postMessage(response, { transfer: buffersOf(response) });
    });
  };
}

/** The buffers of the shapes in an answer, which are given over instead of copied. */
function buffersOf(r: Response): Transferable[] {
  const shapes = "value" in r ? (r.value as Update | undefined)?.shapes : undefined;
  return (shapes ?? []).map((s) => s.data.buffer as ArrayBuffer);
}
