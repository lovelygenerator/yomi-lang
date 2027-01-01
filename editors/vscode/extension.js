// `yomi lsp`（Language Server）と `yomi dap`（デバッガ）を起動して、VS Code につなぐ。
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");
const { checkCommand } = require("./version");

let client;
let stopped = false;

async function activate(context) {
  const config = vscode.workspace.getConfiguration("yomi");
  const command = config.get("server.path") || "yomi";
  const args = ["lsp"];
  const decls = config.get("server.decls");
  if (decls) {
    args.push("--decls", decls);
  }
  context.subscriptions.push(
    vscode.debug.registerDebugAdapterDescriptorFactory("yomi", {
      createDebugAdapterDescriptor() {
        const path = vscode.workspace.getConfiguration("yomi").get("server.path") || "yomi";
        return new vscode.DebugAdapterExecutable(path, ["dap"]);
      },
    }),
  );

  if (!(await checkCommand(context, command)) || stopped) return;
  client = new LanguageClient(
    "yomi",
    "yomi",
    { command, args },
    {
      documentSelector: [
        { scheme: "file", language: "yomi" },
        { scheme: "file", language: "yomi-contract" },
      ],
      // yomi.toml と宣言ファイルが変わったら、サーバーが読み直す
      synchronize: {
        fileEvents: [
          vscode.workspace.createFileSystemWatcher("**/yomi.toml"),
          vscode.workspace.createFileSystemWatcher("**/*.json"),
        ],
      },
    },
  );
  context.subscriptions.push(client);
  client.start();
}

function deactivate() {
  stopped = true;
  return client ? client.stop() : undefined;
}

module.exports = { activate, deactivate };
