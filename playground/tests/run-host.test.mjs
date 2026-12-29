// Tests of the host of a run (src/run-host.ts, which the run worker calls) with the real WASM: needs src/pkg (npm run
// wasm), so it runs with `npm run check`.
import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { test } from "node:test";
import assert from "node:assert/strict";
import * as hooks from "./loader.mjs";
registerHooks(hooks);

const src = new URL("../src/", import.meta.url);
const { initSync } = await import("../src/pkg/yomi_wasm.js");
const { RunHost } = await import("../src/run-host.ts");
const { readRecording } = await import("../src/replay.ts");
initSync({ module: readFileSync(new URL("pkg/yomi_wasm_bg.wasm", src)) });
const decls = readFileSync(new URL("decls.json", src), "utf8");

const project = (text) => ({ sources: [{ name: "main", kind: "core", text }], lang: "en", dialects: {} });
const input = {
  mouse: null, mouse_down: [], mouse_pressed: [], mouse_released: [], keys_down: [], keys_pressed: [], keys_released: [],
  text: "", wheel: 0, pads_down: [], pads_pressed: [], pads_released: [], left_stick: { x: 0, y: 0 },
  right_stick: { x: 0, y: 0 }, preedit: "",
};
const tick = (dt) => ({ dt, input });
const begin = (text) => {
  const host = new RunHost(decls);
  const update = host.start(project(text), { seed: 1 });
  assert.equal(update.error, undefined, update.error?.message);
  return { host, update };
};

const WAITS = `use std::flow

label bell(n: int) -> int {
    @flow::wait(1.0)
    @ui::say("bell \${n}")
    return n
}

label start {
    let a = spawn bell(1)
    @ui::say("hello")
    if let Ok(n) = a.join() {
        @ui::say("over \${n}")
    }
}
`;

test("a wait goes on with the time that passes, while the stop of another flow stays", () => {
  const { host, update } = begin(WAITS);
  assert.deepEqual([update.ask.args, update.ticking], [["hello"], true]);
  assert.equal(host.tick({ dt: 0.6, input: null }).ask, undefined);
  const rang = host.tick({ dt: 0.6, input: null });
  assert.deepEqual([rang.ask, rang.ticking], [undefined, false]);
  const next = host.answer(0, null, 0);
  assert.deepEqual([next.ask.args, next.ask.fiber], [["bell 1"], 1]);
  // An answer to a stop that is gone changes nothing
  assert.deepEqual(host.answer(0, null, 0).ask, undefined);
  assert.deepEqual(host.answer(1, null, 2).ask.args, ["over 1"]);
  const { rows, time } = host.fibers(0);
  assert.equal(time, 3.2);
  const bell = rows.find((r) => r.fiber === 1);
  assert.deepEqual(bell.segments.map((s) => [s.from, s.to, s.kind, s.text, s.module, s.line]), [
    [0, 1.2, "time", "flow::wait(1)", "main", 4], [1.2, 3.2, "command", "ui::say(bell 1)", "main", 5],
  ]);
  assert.deepEqual(bell.end, { time: 3.2, how: "returned", text: "1" });
  assert.equal(host.answer(0, null, 0).ended, true);
});

const FRAMES = `use sketch::frame
use sketch::gfx
use std::flow

label blink {
    loop {
        @flow::wait(0.25)
    }
}

label start {
    @frame::size(100, 50)
    spawn blink()
    let mut x = 0.0
    loop {
        let shapes = gfx::scene() {
            circle(x, 0.0, 1.0)
        }
        let { dt } = @frame::next(shapes)
        x += dt * 10.0
    }
}
`;
const xOf = (update) => Math.round(update.shapes[0].data[2] * 1000) / 1000;

test("frames give their shapes as numbers, and rewinding or replaying the ticks comes to the same frame", () => {
  const { host, update } = begin(FRAMES);
  assert.deepEqual(update.size, { width: 100, height: 50 });
  assert.equal(xOf(update), 0);
  const seen = [0];
  for (let i = 0; i < 100; i++) seen.push(xOf(host.tick(tick(i % 2 ? 0.01 : 0.02))));
  const back = host.rewind(60);
  assert.deepEqual([back.frame, xOf(back)], [40, seen[40]]);
  const { rows, time } = host.fibers(0);
  assert.ok(Math.abs(time - 0.6) < 1e-9);
  assert.deepEqual(rows.find((r) => r.fiber === 1).segments.map((s) => s.to === undefined), [false, false, true]);
  const recording = host.recording();
  assert.equal(recording.ticks.length, 40);
  let again = host.start(project(FRAMES), { recording });
  assert.equal(again.replaying, 40);
  while (again.replaying > 0) again = host.tick(tick(9));
  assert.equal(xOf(again), seen[40]);
});

test("the frames of a recording can leave out dt, input and the fields of input", () => {
  const recording = readRecording('{ "seed": 1, "ticks": [{ "dt": 0.5 }, {}, { "dt": 0.5, "input": { "keys_down": ["Space"] } }] }');
  const { host } = begin(FRAMES);
  let update = host.start(project(FRAMES), { recording });
  while (update.replaying > 0) {
    update = host.tick(tick(9));
    assert.equal(update.error, undefined, update.error?.message);
  }
  assert.equal(xOf(update), 10);
});

test("an edit is swapped in where it compiles, and a save is loaded again", () => {
  const { host } = begin(FRAMES);
  host.tick(tick(0.5));
  assert.equal(host.reload(project("label start {")).warnings, undefined);
  const swapped = host.reload(project(FRAMES.replace("10.0", "20.0")));
  assert.deepEqual(swapped.warnings, []);
  assert.equal(xOf(host.tick(tick(0.5))), 15);
  const loaded = host.load(project(FRAMES), host.save());
  assert.equal(loaded.error, undefined);
  assert.equal(xOf(loaded), 15);
  assert.deepEqual(host.fibers(0).rows.map((r) => r.label), ["start", "blink"]);
});

test("errors end a run and are told, and tests leave the run alone", () => {
  const host = new RunHost(decls);
  const wrong = host.start(project("label start {\n    let x = y\n}\n"), { seed: 1 });
  assert.ok(wrong.error.diagnostics.length > 0 && wrong.ended);
  const failed = host.start(project("label start {\n    let xs: list<int> = []\n    @ui::say(\"${xs[0]}\")\n}\n"), { seed: 1 });
  assert.equal(failed.error.code, "index_out_of_range");
  assert.equal(host.fibers(0).rows[0].end.text, "index_out_of_range");
  host.start(project(WAITS), { seed: 1 });
  assert.equal(host.tests(project("#[test]\nfn t() {\n    assert(true)\n}\n")).results.length, 1);
  assert.equal(host.tick({ dt: 1, input: null }).ended, false);
});

const SCREEN = `use ui
use sketch::frame

label start {
    @frame::size(200, 100)
    @ui::overlay("hud", ui::text("HP").anchor(ui::Anchor::BottomRight))
    let mut n = 0
    loop {
        match @ui::show(ui::area("add").size(50, 50)) {
            Pressed(_) => { n += 1 }
            Changed(_, _) => {}
            Dismissed => { break }
            _ => {}
        }
    }
    @ui::say("count \${n}")
}
`;

test("the parts of ui are drawn on the canvas and answered there, and the record replays them", () => {
  const { host, update } = begin(SCREEN);
  assert.deepEqual([update.size, update.ask, update.ticking], [{ width: 200, height: 100 }, null, true]);
  assert.deepEqual(update.shapes.at(-1).strings, ["HP"]);
  const give = (more) => host.tick({ dt: 0.1, input: { ...input, ...more } });
  const click = { mouse: { x: 10, y: 10 }, mouse_pressed: ["left"], mouse_released: ["left"] };
  give(click);
  give({ ...click, mouse: { x: 90, y: 10 } });
  give(click);
  const { ask } = give({ keys_pressed: ["Escape"] });
  assert.deepEqual([ask.command, ask.args], ["ui::say", ["count 2"]]);
  const recording = host.recording();
  let again = host.start(project(SCREEN), { recording });
  while (!again.ask) again = give({});
  assert.deepEqual(again.ask.args, ["count 2"]);
});

test("a screen of ui without frame::size tells the size of its canvas", () => {
  const { update } = begin('use ui\n\nlabel start {\n    @ui::show(ui::text("a"))\n}\n');
  assert.deepEqual(update.size, { width: 320, height: 240 });
});

const FORM = `use ui

label start {
    let mut name = ""
    loop {
        match @ui::show(ui::text_input("name", name)) {
            ui::Event::Edited(_, s) => { name = s }
            ui::Event::Pressed(_) => { break }
            _ => {}
        }
    }
    ui::toast("Hello, \${name}", seconds: 1)
    @ui::say("over")
}
`;

test("a text input takes letters, tells where the input method goes, and a notice goes away", () => {
  const { host } = begin(FORM);
  const give = (more, dt = 0.1) => host.tick({ dt, input: { ...input, ...more } });
  const strings = (update) => update.shapes.flatMap((s) => s.strings);
  const ime = (update) => update.shapes.some(({ data }) => {
    for (let i = 0; i < data.length; i += 2 + data[i + 1]) if (data[i] === 17) return true;
    return false;
  });
  assert.equal(ime(give({})), false);
  assert.equal(ime(give({ keys_pressed: ["Tab"] })), true);
  assert.ok(strings(give({ preedit: "もり" })).includes("もり"));
  assert.ok(strings(give({ text: "森" })).includes("森"));
  const over = give({ keys_pressed: ["Enter"] });
  assert.equal(ime(over), false);
  assert.ok(strings(over).includes("Hello, 森"));
});

const WALK = `use ui

label start {
    let mut x = 0
    loop {
        let t = @ui::frame(ui::column() {
            canvas("room", keys: ["ArrowRight"]).size(100, 40)
            scroll("list") { spacer().height(200) }.height(40)
        })
        if t.input.keys_down.contains("ArrowRight") { x += 1 }
        if t.input.wheel != 0.0 { @ui::say("wheel \${t.input.wheel} at \${x}") }
        if t.events.contains(ui::Event::Key("room", "ArrowRight")) { x += 10 }
    }
}
`;

test("a screen of every frame goes on with each tick, and gets what no part took", () => {
  const { host, update } = begin(WALK);
  assert.deepEqual([update.ask, update.ticking], [null, true]);
  const give = (more) => host.tick({ dt: 0.1, input: { ...input, ...more } });
  give({});
  give({ keys_pressed: ["ArrowRight"], keys_down: ["ArrowRight"] });
  give({ keys_down: ["ArrowRight"] });
  // The list takes the wheel over it
  assert.equal(give({ mouse: { x: 160, y: 60 }, wheel: -1 }).ask, null);
  assert.deepEqual(give({ mouse: { x: 1, y: 1 }, wheel: 1 }).ask?.args, ["wheel 1.0 at 12"]);
});

test("a recording of a run is given to the tests by its name", () => {
  const text = `use sketch::frame
use sketch::play

save var frames: int = 0

label start {
    loop {
        @frame::tick()
        frames += 1
    }
}

#[test(seed = 1)]
label replayed {
    spawn start()
    @play::recorded("walk")
    assert_eq(frames, 3)
}
`;
  const { host } = begin(text);
  for (let i = 0; i < 3; i++) host.tick(tick(0.016));
  const recordings = { walk: JSON.stringify(host.recording()) };
  const [done] = host.tests(project(text), recordings).results;
  assert.deepEqual([done.ok, done.frames], [true, 3], done.error?.message);
  assert.equal(host.tests(project(text)).results[0].ok, false);
});
