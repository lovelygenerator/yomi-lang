// The record of the fibers of a run for the panel: who spawned each one, what it waited for and when, and how it ended.

/** What a fiber waits for: time, an answer to a command, or another fiber or a channel. */
export type WaitKind = "time" | "command" | "flow";
export interface Segment {
  from: number;
  /** `undefined` while it goes on. */
  to?: number;
  kind: WaitKind;
  text: string;
  /** Where it stopped. */
  module?: string;
  line?: number;
}
/** A command that a fiber waits at. */
export interface Stop { text: string; kind: WaitKind; module?: string }
export interface FiberRow {
  fiber: number;
  parent: number | null;
  module: string;
  label: string;
  arm: boolean;
  start: number;
  segments: Segment[];
  end?: { time: number; how: "returned" | "cancelled" | "failed" | "stopped"; text: string };
}

/** `Run.fibers()`. */
export interface LiveFiber {
  fiber: number; parent: number | null; module: string; label: string; arm: boolean; state: string; target: number | null;
  command: string | null; line: number | null;
}
/** `Run.fiberEvents()`. */
export type FiberEvent =
  | { kind: "started"; fiber: number; parent: number; module: string; label: string; arm: boolean }
  | { kind: "ended"; fiber: number; how: "returned" | "cancelled" | "failed"; value?: unknown; code?: string };

export class FiberLog {
  /** The ended fibers and the segments of each fiber that are kept (the oldest are dropped). */
  static readonly ENDED_KEPT = 200;
  static readonly SEGMENTS_KEPT = 500;

  dropped = 0;
  private rows = new Map<number, { row: FiberRow; version: number }>();
  private ended: number[] = [];
  /** The version of the last `cut` (a reader of an earlier one takes everything again). */
  private restarted: number;

  /** `version` is above all the versions of the records before this one. */
  constructor(public version = 0) {
    this.restarted = version;
  }

  /**
   * Takes the fibers after a step at `time`. `stops` are the commands that fibers wait at, and `resumed` tells
   * the fibers whose stop was answered (the same wait after it is a new one).
   */
  step(time: number, events: FiberEvent[], live: LiveFiber[], stops: Map<number, Stop>, resumed: Set<number>) {
    for (const e of events) {
      if (e.kind === "started") this.add(e, time);
      else this.end(e.fiber, time, e.how, e.how === "returned" ? show(e.value) : (e.code ?? ""));
    }
    for (const f of live) {
      const row = (this.rows.get(f.fiber) ?? this.add(f, time)).row;
      const next = segmentOf(f, stops.get(f.fiber), time);
      const last = row.segments.at(-1);
      const same = last && last.to === undefined && next && last.text === next.text && last.line === next.line;
      if (same && !resumed.has(f.fiber)) continue;
      if (!next && (!last || last.to !== undefined)) continue;
      this.close(row, time);
      if (next) row.segments.push(next);
      if (row.segments.length > FiberLog.SEGMENTS_KEPT) row.segments.shift();
      this.touch(row.fiber);
    }
  }

  /** The script ended at `time` (`how` is that of the main flow). */
  finish(time: number, how: "returned" | "failed" | "stopped", text = "") {
    for (const { row } of [...this.rows.values()]) if (!row.end) this.end(row.fiber, time, row.fiber === 0 ? how : "stopped", row.fiber === 0 ? text : "");
  }

  /** Forgets what happened after `time` (the run was taken back). */
  cut(time: number) {
    for (const [fiber, { row }] of [...this.rows]) {
      if (row.start > time) {
        this.rows.delete(fiber);
        continue;
      }
      if (row.end && row.end.time > time) row.end = undefined;
      row.segments = row.segments.filter((s) => s.from <= time);
      const last = row.segments.at(-1);
      if (!row.end && last?.to !== undefined && last.to > time) last.to = undefined;
    }
    this.ended = this.ended.filter((f) => this.rows.get(f)?.row.end);
    this.restarted = ++this.version;
  }

  /** The rows changed after the version `since` (all of them when the run was taken back after it). */
  changes(since: number): { rows: FiberRow[]; all: boolean } {
    const all = since < this.restarted || since > this.version || since === 0;
    return { all, rows: [...this.rows.values()].filter((r) => all || r.version > since).map((r) => r.row) };
  }

  private add(f: { fiber: number; parent: number | null; module: string; label: string; arm: boolean }, time: number) {
    const { fiber, parent, module, label, arm } = f;
    const entry = { row: { fiber, parent, module, label, arm, start: time, segments: [] } as FiberRow, version: ++this.version };
    this.rows.set(fiber, entry);
    return entry;
  }

  private end(fiber: number, time: number, how: NonNullable<FiberRow["end"]>["how"], text: string) {
    const entry = this.rows.get(fiber);
    if (!entry) return;
    this.close(entry.row, time);
    entry.row.end = { time, how, text };
    this.touch(fiber);
    if (fiber === 0) return;
    this.ended.push(fiber);
    if (this.ended.length > FiberLog.ENDED_KEPT) {
      this.rows.delete(this.ended.shift()!);
      this.dropped++;
      this.restarted = ++this.version;
    }
  }

  private close(row: FiberRow, time: number) {
    const last = row.segments.at(-1);
    if (!last || last.to !== undefined) return;
    if (last.from === time) row.segments.pop();
    else last.to = time;
  }

  private touch(fiber: number) {
    this.rows.get(fiber)!.version = ++this.version;
  }
}

function segmentOf(f: LiveFiber, stop: Stop | undefined, from: number): Segment | undefined {
  if (f.state === "stopped") {
    return { from, kind: "command", text: f.command ?? "", ...stop, line: f.line ?? undefined };
  }
  const word = { joining: "join", receiving: "recv", sending: "send", selecting: "select" }[f.state];
  if (!word) return undefined;
  const target = f.target === null ? "" : f.state === "joining" ? ` [${f.target}]` : ` #${f.target}`;
  return { from, kind: "flow", text: word + target };
}

/** A returned value in a few characters (nothing for `()`). */
function show(value: unknown): string {
  if (value === null || value === undefined) return "";
  const text = typeof value === "string" ? value : JSON.stringify(value);
  return text.length > 60 ? `${text.slice(0, 59)}…` : text;
}
