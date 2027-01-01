// Unit tests for the VS Code extension entry point, manifest, and TextMate grammar.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const Module = require("node:module");

const root = path.resolve(__dirname, "..");
const extPath = path.join(root, "extension.js");
const versionPath = path.join(root, "version.js");

// `run` answers `yomi --version`: `{ error, stdout }`. `answer` picks a button of the notice from its labels.
function loadExtension(configValues, { run = { stdout: "yomi 99.0.0 (yomi-core 99.0.0)\n" }, answer, language = "en", folders } = {}) {
  const notices = [];
  const opened = [];
  const commands = [];
  const versionCalls = [];
  const createdWatchers = [];
  const clientCalls = [];
  const debugFactories = new Map();

  class FakeDebugAdapterExecutable {
    constructor(command, args) {
      this.command = command;
      this.args = args;
    }
  }

  const fakeVscode = {
    env: {
      language,
      openExternal: async (uri) => opened.push(uri),
    },
    Uri: { parse: (text) => text },
    l10n: { t: (text, ...args) => text.replace(/\{(\d)\}/g, (_, i) => args[i]) },
    window: {
      async showWarningMessage(message, ...buttons) {
        notices.push({ message, buttons });
        return answer?.(buttons);
      },
    },
    commands: { executeCommand: async (...args) => commands.push(args) },
    workspace: {
      workspaceFolders: folders,
      getConfiguration(section) {
        assert.equal(section, "yomi");
        return {
          get(key) {
            return configValues[key];
          },
        };
      },
      createFileSystemWatcher(glob) {
        const w = { glob };
        createdWatchers.push(glob);
        return w;
      },
    },
    debug: {
      registerDebugAdapterDescriptorFactory(type, factory) {
        debugFactories.set(type, factory);
        return { dispose() {} };
      },
    },
    DebugAdapterExecutable: FakeDebugAdapterExecutable,
  };

  class FakeLanguageClient {
    constructor(id, name, serverOptions, clientOptions) {
      this.id = id;
      this.name = name;
      this.serverOptions = serverOptions;
      this.clientOptions = clientOptions;
      this.started = false;
      this.stopped = false;
      clientCalls.push(this);
    }
    start() {
      this.started = true;
    }
    stop() {
      this.stopped = true;
      return Promise.resolve("stopped");
    }
  }

  const origLoad = Module._load;
  delete require.cache[extPath];
  delete require.cache[versionPath];
  Module._load = function (request, parent, isMain) {
    if (request === "vscode") return fakeVscode;
    if (request === "node:child_process") {
      return {
        execFile(command, args, options, done) {
          versionCalls.push({ command, args, cwd: options.cwd });
          setImmediate(() => done(run.error ?? null, run.stdout ?? ""));
        },
      };
    }
    if (request === "vscode-languageclient/node") return { LanguageClient: FakeLanguageClient };
    return origLoad.call(this, request, parent, isMain);
  };
  let ext;
  try {
    ext = require(extPath);
  } finally {
    Module._load = origLoad;
  }
  return {
    ext, createdWatchers, clientCalls, debugFactories, FakeDebugAdapterExecutable,
    notices, opened, commands, versionCalls,
  };
}

function newContext(state = new Map()) {
  return {
    subscriptions: [],
    state,
    globalState: {
      get: (key) => state.get(key),
      update: async (key, value) => (value === undefined ? state.delete(key) : state.set(key, value)),
    },
  };
}

const settle = () => new Promise((resolve) => setImmediate(resolve));

test("activate uses default yomi command, registers watchers, and spawns dap", async () => {
  const { ext, createdWatchers, clientCalls, debugFactories, FakeDebugAdapterExecutable, notices } = loadExtension({});
  const context = newContext();

  await ext.activate(context);

  assert.equal(clientCalls.length, 1);
  const client = clientCalls[0];
  assert.equal(client.id, "yomi");
  assert.deepEqual(client.serverOptions, { command: "yomi", args: ["lsp"] });
  assert.deepEqual(client.clientOptions.documentSelector, [
    { scheme: "file", language: "yomi" },
    { scheme: "file", language: "yomi-contract" },
  ]);
  assert.deepEqual(createdWatchers, ["**/yomi.toml", "**/*.json"]);
  assert.equal(client.started, true);
  assert.equal(context.subscriptions.length, 2);
  assert.deepEqual(notices, []);

  const factory = debugFactories.get("yomi");
  assert.ok(factory);
  const desc = factory.createDebugAdapterDescriptor();
  assert.ok(desc instanceof FakeDebugAdapterExecutable);
  assert.equal(desc.command, "yomi");
  assert.deepEqual(desc.args, ["dap"]);

  assert.equal(await ext.deactivate(), "stopped");
  assert.equal(client.stopped, true);
});

test("activate passes custom server.path and server.decls to lsp and dap", async () => {
  const { ext, clientCalls, debugFactories } = loadExtension({
    "server.path": "/opt/bin/yomi",
    "server.decls": "/proj/decls.json",
  });
  const context = newContext();

  await ext.activate(context);

  assert.deepEqual(clientCalls[0].serverOptions, {
    command: "/opt/bin/yomi",
    args: ["lsp", "--decls", "/proj/decls.json"],
  });
  const desc = debugFactories.get("yomi").createDebugAdapterDescriptor();
  assert.equal(desc.command, "/opt/bin/yomi");
  assert.deepEqual(desc.args, ["dap"]);
});

test("deactivate before activate returns undefined", () => {
  const { ext } = loadExtension({});
  assert.equal(ext.deactivate(), undefined);
});

test("an old yomi is reported with how to update it, and still starts", async () => {
  const { ext, clientCalls, notices, opened, versionCalls } = loadExtension(
    { "server.path": "/opt/yomi" },
    { run: { stdout: "yomi 0.4.0\n" }, answer: ([howTo]) => howTo, folders: [{ uri: { scheme: "file", fsPath: root } }] },
  );
  await ext.activate(newContext());
  await settle();

  assert.deepEqual(versionCalls, [{ command: "/opt/yomi", args: ["--version"], cwd: root }]);
  assert.equal(notices.length, 1);
  assert.match(notices[0].message, /\/opt\/yomi.*0\.4\.0.*0\.5\.1 or later/);
  assert.equal(clientCalls[0].started, true);
  assert.deepEqual(opened, ["https://github.com/lovelygenerator/yomi-lang/blob/main/editors/vscode/README.md#update-yomi"]);
});

test("a dismissed notice stays away until the version changes", async () => {
  const context = newContext();
  const activate = async (stdout) => {
    const loaded = loadExtension({}, { run: { stdout }, answer: (buttons) => buttons[2] });
    await loaded.ext.activate(context);
    await settle();
    return loaded.notices.length;
  };
  assert.equal(await activate("yomi 0.4.0\n"), 1);
  assert.equal(await activate("yomi 0.4.0\n"), 0);
  assert.equal(await activate("yomi 0.5.0 (yomi-core 0.5.0)\n"), 1);
  assert.equal(await activate("yomi 0.5.1 (yomi-core 0.5.1)\n"), 0);
  assert.equal(context.state.size, 0);
  assert.equal(await activate("yomi 0.4.0\n"), 1);
});

test("a missing yomi is reported, and the Language Server is not started", async () => {
  const { ext, clientCalls, debugFactories, notices, commands, opened } = loadExtension(
    {},
    { run: { error: Object.assign(new Error("spawn yomi ENOENT"), { code: "ENOENT" }) }, answer: (buttons) => buttons[1], language: "ja" },
  );
  await ext.activate(newContext());
  await settle();

  assert.match(notices[0].message, /was not found/);
  assert.equal(clientCalls.length, 0);
  assert.ok(debugFactories.get("yomi"));
  assert.deepEqual(commands, [["workbench.action.openSettings", "yomi.server.path"]]);
  assert.deepEqual(opened, []);
  assert.equal(ext.deactivate(), undefined);
});

test("a version that cannot be told is not reported", async () => {
  for (const run of [{ stdout: "something else 0.1.0\n" }, { error: Object.assign(new Error("killed"), { killed: true }) }]) {
    const { ext, clientCalls, notices } = loadExtension({}, { run });
    await ext.activate(newContext());
    assert.deepEqual(notices, []);
    assert.equal(clientCalls[0].started, true);
  }
});

test("the Language Server is not started after deactivate", async () => {
  const { ext, clientCalls } = loadExtension({});
  const activated = ext.activate(newContext());
  ext.deactivate();
  await activated;
  assert.equal(clientCalls.length, 0);
});

test("versions are compared as numbers, and the oldest supported one exists", () => {
  loadExtension({});
  const { isOlder, OLDEST } = require.cache[versionPath].exports;
  assert.ok(isOlder("0.9.0", "0.10.0"));
  assert.ok(isOlder("0.5.1", "1.0.0"));
  assert.ok(!isOlder("0.10.0", "0.9.9"));
  assert.ok(!isOlder("0.5.1", "0.5.1"));
  const cargo = fs.readFileSync(path.join(root, "../../crates/yomi-cli/Cargo.toml"), "utf8");
  assert.ok(!isOlder(/^version = "(.+)"$/m.exec(cargo)[1], OLDEST));
  for (const readme of ["README.md", "README.ja.md"]) {
    const text = fs.readFileSync(path.join(root, readme), "utf8");
    assert.ok(text.includes(OLDEST), readme);
    assert.ok(text.includes('<a id="install-yomi"></a>') && text.includes('<a id="update-yomi"></a>'), readme);
  }
});

test("every message has a Japanese translation", () => {
  const source = fs.readFileSync(versionPath, "utf8");
  const used = [...source.matchAll(/l10n\.t\(\s*("(?:[^"\\]|\\.)*")/g)].map((m) => JSON.parse(m[1]));
  const ja = JSON.parse(fs.readFileSync(path.join(root, "l10n/bundle.l10n.ja.json"), "utf8"));
  assert.deepEqual([...new Set(used)].sort(), Object.keys(ja).sort());
  for (const [en, text] of Object.entries(ja)) {
    assert.deepEqual(text.match(/\{\d\}/g)?.sort(), en.match(/\{\d\}/g)?.sort());
  }
});

test("TextMate grammar patterns compile and match Yomi lexical forms", () => {
  const grammar = JSON.parse(fs.readFileSync(path.join(root, "syntaxes/yomi.tmLanguage.json"), "utf8"));
  assert.equal(grammar.scopeName, "source.yomi");

  const repo = grammar.repository;
  // Every include in top-level patterns must exist in repository.
  for (const p of grammar.patterns) {
    assert.ok(p.include && p.include.startsWith("#"));
    const key = p.include.slice(1);
    assert.ok(repo[key], `missing repository entry ${key}`);
  }

  const re = (pattern) => new RegExp(pattern, "u");

  assert.match("// line comment", re(repo.comment.match));
  assert.match("/* nested */", re(repo["block-comment"].begin));
  assert.match("/* nested */", re(repo["block-comment"].end));
  assert.match("@ui::say_as", re(repo.command.match));
  assert.match("@話す", re(repo.command.match));
  assert.match("#intro_01", re(repo["stable-id"].match));
  assert.match("'a'", re(repo.char.match));
  assert.match("'\\n'", re(repo.char.match));
  assert.match("'\\u{1F600}'", re(repo.char.match));
  assert.doesNotMatch("'outer", re(repo.char.match));
  assert.match('r#"raw"#', re(repo["raw-string"].begin));
  assert.match("${score + 1}", re(repo.interpolation.begin));
  assert.match("${score + 1}", re(repo.interpolation.end));

  const numRe = re(repo.number.match);
  for (const lit of ["0", "42_000", "0xff_10", "0o755", "0b1010_01", "3.14", "1e-5", "1.5fx", "10_i64", "2.0f64"]) {
    const m = lit.match(numRe);
    assert.ok(m && m[0] === lit, `number regex should match whole literal ${lit}`);
  }
});

test("contract grammar colours contract words and falls back to the Yomi grammar", () => {
  const grammar = JSON.parse(fs.readFileSync(path.join(root, "syntaxes/yomi-contract.tmLanguage.json"), "utf8"));
  assert.equal(grammar.scopeName, "source.yomi-contract");
  const repo = grammar.repository;
  for (const p of grammar.patterns) {
    if (p.include === "source.yomi") continue;
    assert.ok(repo[p.include.slice(1)], `missing repository entry ${p.include}`);
  }
  const re = (pattern) => new RegExp(pattern, "u");
  assert.match("contract shop for shop {", re(repo.keyword.match));
  assert.match("reach pay#done", re(repo["stop-id"].match));
  assert.match("uses @shop::buy", re(repo.command.match));
  assert.match('"a \\" b"', re(repo.string.begin));

  const manifest = JSON.parse(fs.readFileSync(path.join(root, "package.json"), "utf8"));
  const lang = manifest.contributes.languages.find((l) => l.id === "yomi-contract");
  assert.deepEqual(lang.filenamePatterns, ["*.contract.yomi"]);
  assert.ok(manifest.contributes.grammars.some((g) => g.language === "yomi-contract"));
});

test("package.json declares launch debugger schema matching yomi dap", () => {
  const manifest = JSON.parse(fs.readFileSync(path.join(root, "package.json"), "utf8"));
  assert.equal(manifest.main, "./extension.js");
  assert.deepEqual(manifest.activationEvents, ["onLanguage:yomi", "onLanguage:yomi-contract", "onDebug"]);

  const dbg = manifest.contributes.debuggers.find((d) => d.type === "yomi");
  assert.ok(dbg);
  const props = dbg.configurationAttributes.launch.properties;
  for (const key of ["program", "root", "start", "seed", "texts", "store", "stopOnEntry"]) {
    assert.ok(props[key], `debugger launch property missing: ${key}`);
  }
  assert.deepEqual(dbg.configurationAttributes.launch.required, ["program"]);
});

test("the Marketplace icon is a square PNG of at least 128 pixels", () => {
  const manifest = JSON.parse(fs.readFileSync(path.join(root, "package.json"), "utf8"));
  const png = fs.readFileSync(path.join(root, manifest.icon));
  assert.equal(png.subarray(0, 8).toString("hex"), "89504e470d0a1a0a");
  const [width, height] = [png.readUInt32BE(16), png.readUInt32BE(20)];
  assert.equal(width, height);
  assert.ok(width >= 128);
});
