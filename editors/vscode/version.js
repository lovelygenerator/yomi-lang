// Finds the version of the `yomi` command, and tells the user when it is missing or too old for this extension.
const vscode = require("vscode");
const { execFile } = require("node:child_process");
const fs = require("node:fs");

// The oldest `yomi` that this extension supports. Raise it when an older one shows correct scripts as errors, or is not safe
// to use, and not for every release: the extension and the command have versions of their own.
const OLDEST = "0.5.1";
const DISMISSED = "yomi.dismissedNotice";
const TIMEOUT_MS = 5000;

// The Language Server starts in the first folder of the workspace, so a relative path has to be tried from there too.
function workingDirectory() {
  const uri = vscode.workspace.workspaceFolders?.[0]?.uri;
  if (uri?.scheme !== "file") return undefined;
  return fs.statSync(uri.fsPath, { throwIfNoEntry: false })?.isDirectory() ? uri.fsPath : undefined;
}

// `{ missing: true }`, `{ version }`, or `{}` when it cannot be told (another program, no answer in time).
function findVersion(command) {
  return new Promise((resolve) => {
    const options = { cwd: workingDirectory(), timeout: TIMEOUT_MS, windowsHide: true };
    try {
      execFile(command, ["--version"], options, (error, stdout) => {
        if (error?.code === "ENOENT") return resolve({ missing: true });
        resolve({ version: /^yomi (\d+\.\d+\.\d+)/.exec(stdout)?.[1] });
      });
    } catch {
      resolve({});
    }
  });
}

function isOlder(version, than) {
  const [a, b] = [version, than].map((v) => v.split(".").map(Number));
  const i = a.findIndex((n, k) => n !== b[k]);
  return i >= 0 && a[i] < b[i];
}

async function notify(context, state, message, howTo, section) {
  if (context.globalState.get(DISMISSED) === state) return;
  const settings = vscode.l10n.t("Open Settings");
  const dismiss = vscode.l10n.t("Don't Show Again");
  const answer = await vscode.window.showWarningMessage(message, howTo, settings, dismiss);
  if (answer === howTo) {
    const file = vscode.env.language.startsWith("ja") ? "README.ja.md" : "README.md";
    const base = "https://github.com/lovelygenerator/yomi-lang/blob/main/editors/vscode/";
    await vscode.env.openExternal(vscode.Uri.parse(`${base}${file}#${section}`));
  } else if (answer === settings) {
    await vscode.commands.executeCommand("workbench.action.openSettings", "yomi.server.path");
  } else if (answer === dismiss) {
    await context.globalState.update(DISMISSED, state);
  }
}

// Returns whether `command` can be started. The notice is shown without waiting for its answer.
async function checkCommand(context, command) {
  const { missing, version } = await findVersion(command);
  if (missing) {
    const message = vscode.l10n.t(
      "The `yomi` command ({0}) was not found. Only syntax highlighting works until you install it, or write its path in the setting `yomi.server.path`.",
      command,
    );
    void notify(context, "missing", message, vscode.l10n.t("How to Install"), "install-yomi");
    return false;
  }
  if (version && isOlder(version, OLDEST)) {
    const message = vscode.l10n.t(
      "The `yomi` command ({0}) is version {1}, but this extension needs {2} or later. Correct scripts may be shown as errors. Close all the windows of VS Code, and then update it.",
      command,
      version,
      OLDEST,
    );
    void notify(context, `${version} < ${OLDEST}`, message, vscode.l10n.t("How to Update"), "update-yomi");
  } else if (version) {
    void context.globalState.update(DISMISSED, undefined);
  }
  return true;
}

module.exports = { checkCommand, isOlder, OLDEST };
