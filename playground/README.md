# Yomi Playground

English | [日本語](README.ja.md)

A page to write Yomi code in a browser and run it on the spot (`yomi-wasm`, Vite, TypeScript and CodeMirror 6). It is a set of static files, so it runs on GitHub Pages or any static host.

- The selector next to the examples switches the file between the core language (`.yomi`) and the script DSL (`.script.yomi`). Picking an example switches to its kind.
- Tabs above the editor hold the files: add one with +, rename one by double-clicking its tab, close one with ×. A file name is the module name and its kind (`quiz.yomi`, `story.script.yomi`, `questions.quiz.yomi` for a dialect file whose converter is the module `quiz`). With several files, the run starts at `main::start`.
- The editor colors the code, underlines diagnostics as you type with quick fixes, formats the code, and has completion, hover (descriptions and examples of commands, types and built-in methods in the chosen language), signature help, inlay hints, highlights of the same name, go to definition (F12, Ctrl+click), rename (F2), and in a dialect file the rewrites of its converter at the cursor (Ctrl+. / Cmd+.).
- With a dialect file in the view, the panel beside the editor shows the Yomi source that its converter lowers it to (read-only), with the converter's problems and spans or line numbers that do not fit the files.
- Label transition graph: opening "Label transition graph" on the right lazy-loads `yomi-diagram-wasm` and renders `jump`, `call` and `spawn` transitions between labels as SVG (`TB`/`LR` switch, relayout, and click-to-jump to source lines).
- Fibers: open "Fibers" on the right to see the flows as a tree of who spawned whom, with a timeline of what each one waits for. What a flow returned, the code of its error or that it was cancelled stands after the mark at the right of its bar. The slider (or a click in the timeline) looks back at an earlier time; the run goes on as it is. A click on a row shows its details below, with a button to the line where it stopped. Drag the edge of a column to change its width, or use the arrow keys (a double click puts it back). The newest 200 ended flows are kept.
- Quality: the "Quality" button of the header switches the page to the verdict on the code as it is: the overall result, the state of six checks (check, format, tests, paths, coverage and contracts) the places to look at (click one to go to its line) and the label graph with what the exploration reached. The mark of the verdict is always on the button and follows every edit. The exploration stops at 1,000 states. Saves of older versions, contract files and golden files are left to `yomi report`.
- Run stops at each line and choice: answer with the buttons (or with JSON for `input::*` and other stop commands). `flow::wait` needs no answer: it goes on after the real time. Stop ends the run. Save keeps the current stop in the browser (localStorage), and Load resumes from it.
- Sketches: `frame::size` shows a canvas of that size, and each `frame::next` draws its `gfx` shapes and resumes on the next animation frame with the elapsed time and the input of that frame (mouse, keys, wheel and gamepads; click the canvas to give it the keys). Images are drawn as placeholder boxes, and IME composition is not passed on.
- Test runs the `#[test]` fns and labels (labels play the game frame by frame) and shows the result of each (a running script goes on).
- Editing while a script runs swaps in the new code half a second later and goes on from the same stop, with the variables and the call stack kept (hot reload, `Run.reload`). When it cannot (a compile error, or the stop is not in the new code), the run goes on with the previous code.
- A script that runs frames records the input of each frame (`frame::Tick`) and the seed, and saves every 30 frames. "Back 1 s" takes the run back 60 frames (loads the save before and gives the recorded input again) and goes on with live input. "Replay input" runs the code as it is now from the start with the same seed and the recorded input (to see the same moment with fixed code). "Save recording" and "Open recording" pass the recording around as a JSON file. A recording saved or opened is also kept until the page is closed, and "Test" gives it to `@play::recorded("name")` by its file name without `.json`.
- Share puts the code (all the files) in the page address (after `#`, compressed), copies it, and opening that address loads the code. Nothing is sent to a server.
- Texts are in Japanese or English.
- The theme is light, dark, or auto (as the device is set). The browser remembers the choice.
- The WASM runs in three workers, for the run, the editor and the verdict on the quality (`src/run-worker.ts`, `src/edit-worker.ts`, `src/check-worker.ts`): a heavy script does not hold up the page or the editor. The shapes come as the array of numbers of `Run.shapes` and are drawn on the canvas by the page.
- Values are passed as JavaScript numbers, so an `int` beyond ±(2^53 − 1) is rounded.

## Building

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version <the version of wasm-bindgen in Cargo.lock>
cd playground
npm ci
npm run wasm     # builds yomi-wasm into src/pkg
npm run check    # checks the examples: no diagnostics, formatted, a short run without errors; and the tests of the run worker
npm run dev      # or: npm run build (writes dist/)
```

The examples are files in `src/examples/` (`index.json` lists their order and titles), and the stop commands the page answers are declared in `src/decls.json`.

The workflow `.github/workflows/pages.yml` puts `dist/` on GitHub Pages (set Settings > Pages > Source to "GitHub Actions").
