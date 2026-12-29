// `yomi lsp`（Language Server）と `yomi dap`（デバッガ）を起動して、VS Code につなぐ。
const vscode = require("vscode");
const { LanguageClient } = require("vscode-languageclient/node");

let client;

function activate(context) {
  const config = vscode.workspace.getConfiguration("yomi");
  const command = config.get("server.path") || "yomi";
  const args = ["lsp"];
  const decls = config.get("server.decls");
  if (decls) {
    args.push("--decls", decls);
  }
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

  context.subscriptions.push(
    vscode.debug.registerDebugAdapterDescriptorFactory("yomi", {
      createDebugAdapterDescriptor() {
        const path = vscode.workspace.getConfiguration("yomi").get("server.path") || "yomi";
        return new vscode.DebugAdapterExecutable(path, ["dap"]);
      },
    }),
  );
}

function deactivate() {
  return client ? client.stop() : undefined;
}

module.exports = { activate, deactivate };
