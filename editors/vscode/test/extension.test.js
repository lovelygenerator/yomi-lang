// Unit tests for the VS Code extension entry point, manifest, and TextMate grammar.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const Module = require("node:module");

const root = path.resolve(__dirname, "..");
const extPath = path.join(root, "extension.js");

function loadExtension(configValues) {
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
    workspace: {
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
  Module._load = function (request, parent, isMain) {
    if (request === "vscode") return fakeVscode;
    if (request === "vscode-languageclient/node") return { LanguageClient: FakeLanguageClient };
    return origLoad.call(this, request, parent, isMain);
  };
  let ext;
  try {
    ext = require(extPath);
  } finally {
    Module._load = origLoad;
  }
  return { ext, createdWatchers, clientCalls, debugFactories, FakeDebugAdapterExecutable };
}

test("activate uses default yomi command, registers watchers, and spawns dap", async () => {
  const { ext, createdWatchers, clientCalls, debugFactories, FakeDebugAdapterExecutable } = loadExtension({});
  const context = { subscriptions: [] };

  ext.activate(context);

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

  const factory = debugFactories.get("yomi");
  assert.ok(factory);
  const desc = factory.createDebugAdapterDescriptor();
  assert.ok(desc instanceof FakeDebugAdapterExecutable);
  assert.equal(desc.command, "yomi");
  assert.deepEqual(desc.args, ["dap"]);

  assert.equal(await ext.deactivate(), "stopped");
  assert.equal(client.stopped, true);
});

test("activate passes custom server.path and server.decls to lsp and dap", () => {
  const { ext, clientCalls, debugFactories } = loadExtension({
    "server.path": "/opt/bin/yomi",
    "server.decls": "/proj/decls.json",
  });
  const context = { subscriptions: [] };

  ext.activate(context);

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
