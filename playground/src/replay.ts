// The record of a run of frames: the seed and the `frame::Tick` given at each frame, and saves taken now and then so
// that the run can be taken back a few seconds (load the save before, then give the recorded ticks again).

/** The value given to `frame::next` / `frame::tick` (`frame::Tick`). */
export interface Tick {
  dt: number;
  input: (Record<string, unknown> & { wheel: number }) | null;
}

/** A save taken before the frame `frame` (the number of ticks given before it), `time` seconds after the start. */
export interface Snapshot {
  frame: number;
  time: number;
  bytes: Uint8Array;
}

/** A recorded run, as written to and read from a file. */
export interface Recording {
  seed: number;
  start?: string;
  ticks: Tick[];
}

export class FrameLog {
  /** The frames between two saves. */
  static readonly SNAPSHOT_EVERY = 30;
  /** The saves kept (the oldest is dropped): about a minute at 60 frames a second. */
  static readonly SNAPSHOTS_KEPT = 120;

  readonly ticks: Tick[] = [];
  private snapshots: Snapshot[] = [];

  constructor(readonly seed: number, readonly start?: string) {}

  /** The number of ticks given so far. */
  get frame(): number {
    return this.ticks.length;
  }

  /** Whether a save should be taken before the next tick. */
  wantsSnapshot(): boolean {
    return this.frame % FrameLog.SNAPSHOT_EVERY === 0 && this.snapshots.at(-1)?.frame !== this.frame;
  }

  addSnapshot(bytes: Uint8Array, time: number) {
    this.snapshots.push({ frame: this.frame, time, bytes });
    if (this.snapshots.length > FrameLog.SNAPSHOTS_KEPT) this.snapshots.shift();
  }

  record(tick: Tick) {
    this.ticks.push(tick);
  }

  /**
   * Takes the record back by `frames` frames: returns the latest save at or before that frame and the ticks to give
   * again after loading it, and forgets the later ticks and saves. `undefined` when no save is that old.
   */
  rewind(frames: number): { snapshot: Snapshot; ticks: Tick[] } | undefined {
    const target = Math.max(0, this.frame - frames);
    let i = this.snapshots.length - 1;
    while (i >= 0 && this.snapshots[i].frame > target) i--;
    if (i < 0) return undefined;
    const snapshot = this.snapshots[i];
    this.snapshots.length = i + 1;
    const ticks = this.ticks.slice(snapshot.frame, target);
    this.ticks.length = snapshot.frame;
    return { snapshot, ticks };
  }

  toRecording(): Recording {
    return { seed: this.seed, start: this.start, ticks: [...this.ticks] };
  }
}

/** The input of a frame in which nothing happens (the defaults of `frame::Input`). */
const IDLE = {
  mouse: null, mouse_down: [], mouse_pressed: [], mouse_released: [],
  keys_down: [], keys_pressed: [], keys_released: [], text: "", wheel: 0,
  pads_down: [], pads_pressed: [], pads_released: [],
  left_stick: { x: 0, y: 0 }, right_stick: { x: 0, y: 0 }, preedit: "",
};

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

/** A frame of a recording file with the defaults of the fields it leaves out, or `undefined` if it is not one. */
function wholeTick(t: unknown): Tick | undefined {
  if (!isObject(t)) return undefined;
  const { dt = 0, input = {} } = t;
  return typeof dt === "number" && isObject(input) ? { dt, input: { ...IDLE, ...input } } : undefined;
}

/** Reads a recording written by `JSON.stringify(log.toRecording())`, or `undefined` if it is not one. */
export function readRecording(text: string): Recording | undefined {
  try {
    const r = JSON.parse(text) as Recording;
    if (typeof r.seed !== "number" || !Array.isArray(r.ticks)) return undefined;
    const ticks = r.ticks.map(wholeTick);
    if (!ticks.every((t) => t !== undefined)) return undefined;
    return { ...r, ticks };
  } catch {
    return undefined;
  }
}
