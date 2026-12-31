//! The text of the spec and the guide. Embedded in the binary and returned by the MCP tool `spec`.

/// One document: its id and its text. An id without a directory prefix of `guide/` is a path relative to the crate's
/// `spec/` (a copy of the workspace's `spec/`), without the extension (a chapter split into a directory has `<chapter>/README` and one id per section file); `guide/<name>` (and `guide/en/<name>`, the English translation) is read from the crate's `guide/`
/// (a copy of the workspace's `guide/`).
macro_rules! parts {
    (spec: [$($id:literal),* $(,)?], guide: [$($gid:literal),* $(,)?]) => {
        &[
            $(($id, include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/spec/", $id, ".md")))),*,
            $((concat!("guide/", $gid), include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/guide/", $gid, ".md")))),*
        ]
    };
}

/// The list of embedded spec documents, in reading order.
pub const PARTS: &[(&str, &str)] = parts!(
    spec: [
    "README",
    "language/README",
    "language/00-intro",
    "language/01-lexical",
    "language/02-lines",
    "language/03-items/README",
    "language/03-items/01-functions",
    "language/03-items/02-constants",
    "language/03-items/03-module-variables",
    "language/03-items/04-structs-enums",
    "language/03-items/05-type-aliases",
    "language/03-items/06-traits",
    "language/03-items/07-impl",
    "language/03-items/08-embed",
    "language/03-items/09-attributes",
    "language/03-items/10-contracts",
    "language/03-items/11-tests",
    "language/03-items/12-label-attributes",
    "language/04-types/README",
    "language/04-types/01-overview",
    "language/04-types/02-numbers",
    "language/04-types/03-values",
    "language/04-types/04-generics",
    "language/05-statements/README",
    "language/05-statements/01-overview",
    "language/05-statements/02-let",
    "language/05-statements/03-assign",
    "language/05-statements/04-conditions",
    "language/05-statements/05-loops",
    "language/05-statements/06-defer",
    "language/06-expressions/README",
    "language/06-expressions/01-overview",
    "language/06-expressions/02-literals",
    "language/06-expressions/03-calls",
    "language/06-expressions/04-lambdas",
    "language/06-expressions/05-control",
    "language/06-expressions/06-ranges",
    "language/07-patterns",
    "language/08-block-args",
    "language/09-modules/README",
    "language/09-modules/01-modules",
    "language/09-modules/02-file-kinds",
    "language/09-modules/03-use",
    "language/09-modules/04-paths",
    "language/09-modules/05-visibility",
    "language/10-labels",
    "language/11-stops-fibers/README",
    "language/11-stops-fibers/01-choice",
    "language/11-stops-fibers/02-stop-commands",
    "language/11-stops-fibers/03-seen",
    "language/11-stops-fibers/04-fibers",
    "language/11-stops-fibers/05-channels",
    "language/11-stops-fibers/06-select",
    "language/12-builtins/README",
    "language/12-builtins/01-numbers",
    "language/12-builtins/02-char",
    "language/12-builtins/03-str",
    "language/12-builtins/04-list",
    "language/12-builtins/05-map",
    "language/12-builtins/06-option-result",
    "language/12-builtins/07-iter",
    "language/12-builtins/08-functions",
    "language/12-builtins/09-traits",
    "language/13-diagnostics/README",
    "language/13-diagnostics/01-shape",
    "language/13-diagnostics/02-severity",
    "language/13-diagnostics/03-type-check",
    "language/13-diagnostics/04-suggestions",
    "language/13-diagnostics/05-codes",
    "language/13-diagnostics/06-codes-types-exprs",
    "language/13-diagnostics/07-codes-modules",
    "language/13-diagnostics/08-runtime-codes",
    "language/13-diagnostics/09-load-codes",
    "language/13-diagnostics/10-texts-codes",
    "language/13-diagnostics/11-decls-codes",
    "language/13-diagnostics/12-registry-errors",
    "language/13-diagnostics/13-codes-command",
    "language/13-diagnostics/14-list-consistency",
    "language/13-diagnostics/15-other",
    "language/14-migrate",
    "language/15-format",
    "language/appendix-omitted",
    "language/appendix-grammar",
    "dsl/script/README",
    "dsl/script/01-lines",
    "dsl/script/02-sugar",
    "dsl/script/03-format",
    "dsl/script/04-seen",
    "dsl/script/05-codes",
    "dsl/script/appendix-grammar",
    "dsl/contract/README",
    "dsl/contract/01-file",
    "dsl/contract/02-static",
    "dsl/contract/03-explore",
    "dsl/contract/04-answers",
    "dsl/contract/05-errors",
    "dsl/contract/06-format",
    "dsl/contract/appendix-grammar",
    "en/README",
    "en/language",
    "en/script-dsl",
    "host/01-execution/README",
    "host/01-execution/01-basic",
    "host/01-execution/02-yield",
    "host/01-execution/03-input",
    "host/01-execution/04-run-resume",
    "host/01-execution/05-errors",
    "host/01-execution/06-commands",
    "host/01-execution/07-determinism",
    "host/01-execution/08-save",
    "host/01-execution/09-limits",
    "host/01-execution/10-time-io",
    "host/01-execution/11-no-std",
    "host/02-registry",
    "host/03-packages",
    "host/04-save/README",
    "host/04-save/01-scope",
    "host/04-save/02-structure",
    "host/04-save/03-body",
    "host/04-save/04-position",
    "host/04-save/05-persistent",
    "host/04-save/06-load",
    "host/04-save/07-rollback",
    "host/04-save/08-errors",
    "host/04-save/09-pending-stop",
    "host/04-save/10-hot-reload",
    "host/05-texts",
    "host/06-cli/README",
    "host/06-cli/01-common",
    "host/06-cli/02-version",
    "host/06-cli/03-run",
    "host/06-cli/04-check",
    "host/06-cli/05-decls",
    "host/06-cli/06-assign-ids",
    "host/06-cli/07-texts",
    "host/06-cli/08-codes",
    "host/06-cli/09-exit-codes",
    "host/06-cli/10-repl",
    "host/06-cli/11-mcp",
    "host/06-cli/12-lsp",
    "host/06-cli/13-fmt",
    "host/06-cli/14-schema",
    "host/06-cli/15-migrate-init",
    "host/06-cli/16-release",
    "host/06-cli/17-test",
    "host/06-cli/18-debug",
    "host/06-cli/19-dap",
    "host/06-cli/20-allowed",
    "host/06-cli/21-build",
    "host/06-cli/22-project",
    "host/06-cli/23-dependencies",
    "host/06-cli/24-store",
    "host/06-cli/25-fix",
    "host/06-cli/26-dialect",
    "host/06-cli/27-verify",
    "host/06-cli/28-compat",
    "host/06-cli/29-eval",
    "host/06-cli/30-model",
    "host/06-cli/31-diagram",
    "host/06-cli/32-runs",
    "host/06-cli/33-new",
    "host/06-cli/34-report",
    "host/07-repl/README",
    "host/07-repl/01-overview",
    "host/07-repl/02-input-kinds",
    "host/07-repl/03-state",
    "host/07-repl/04-script-lines",
    "host/07-repl/05-multiline",
    "host/07-repl/06-commands",
    "host/07-repl/07-errors",
    "host/07-repl/08-core-api",
    "host/08-test",
    "host/09-debug",
    "host/10-bevy/README",
    "host/10-bevy/01-plugin",
    "host/10-bevy/02-assets",
    "host/10-bevy/03-runner",
    "host/10-bevy/04-messages",
    "host/10-bevy/05-events",
    "host/10-bevy/06-std-packages",
    "host/10-bevy/07-hot-reload",
    "host/10-bevy/08-save",
    "host/10-bevy/09-program-lifetime",
    "host/10-bevy/10-texts",
    "host/10-bevy/11-sketch",
    "host/12-runs",
    "host/13-source-map",
    "host/14-otel",
    "host/15-messages",
    "host/16-wasm",
    "host/17-editor",
    "host/18-compiled",
    "host/19-reference",
    "host/20-dialects",
    "host/21-stability",
    "host/22-contract",
    "host/23-diagram",
    "host/24-resolver",
    "packages/audio",
    "packages/event",
    "packages/json",
    "packages/flow",
    "packages/image",
    "packages/input",
    "packages/math",
    "packages/screen",
    "packages/text",
    "packages/tween",
    "packages/spatial",
    "packages/rand",
    "packages/grid",
    "packages/log",
    "packages/metrics",
    "packages/regex",
    "packages/geom",
    "packages/color",
    "packages/time",
    "packages/noise",
    "packages/heap",
    "packages/gfx",
    "packages/frame",
    "packages/play",
    "packages/ui",
    "packages/store",
    "packages/hash",
    ],
    guide: [
    "README",
    "00-one-page",
    "01-getting-started",
    "02-script-basics",
    "03-embedding",
    "04-save-and-resume",
    "05-waiting-for-events",
    "06-json",
    "07-running-safely",
    "08-test-and-debug",
    "09-sketch",
    "10-store",
    "11-migrate-0-5",
    "12-deadlock",
    "13-microcontrollers",
    "en/README",
    "en/00-one-page",
    "en/01-getting-started",
    "en/02-script-basics",
    "en/03-embedding",
    "en/04-save-and-resume",
    "en/05-waiting-for-events",
    "en/06-json",
    "en/07-running-safely",
    "en/08-test-and-debug",
    "en/09-sketch",
    "en/10-store",
    "en/11-migrate-0-5",
    "en/12-deadlock",
    "en/13-microcontrollers",
    ]
);

/// The first heading of the text at any level (empty if none). A section file of a split chapter starts with `## `.
pub fn title(text: &str) -> &str {
    text.lines()
        .find_map(|l| {
            l.starts_with('#')
                .then(|| l.trim_start_matches('#').strip_prefix(' '))
                .flatten()
        })
        .unwrap_or("")
        .trim()
}

/// Finds the text by name (`language/01-lexical`).
pub fn find(id: &str) -> Option<&'static str> {
    PARTS.iter().find(|(i, _)| *i == id).map(|(_, t)| *t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_spec_texts_are_embedded_with_headings() {
        for (id, text) in PARTS {
            assert!(!text.is_empty(), "{id}");
            assert!(!title(text).is_empty(), "{id} に見出しがない");
        }
        assert!(find("language/01-lexical").is_some());
        assert!(find("nothing").is_none());
    }

    #[test]
    fn all_spec_documents_in_directory_are_listed() {
        let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let root = top.join("spec");
        let mut on_disk = Vec::new();
        for (dir, prefix) in [("guide", "guide/"), ("guide/en", "guide/en/")] {
            for entry in std::fs::read_dir(top.join(dir)).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_some_and(|e| e == "md") {
                    let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
                    on_disk.push(format!("{prefix}{stem}"));
                }
            }
        }
        for dir in [
            "",
            "language",
            "language/03-items",
            "language/04-types",
            "language/05-statements",
            "language/06-expressions",
            "language/09-modules",
            "language/11-stops-fibers",
            "language/12-builtins",
            "language/13-diagnostics",
            "dsl/script",
            "dsl/contract",
            "en",
            "host",
            "host/01-execution",
            "host/04-save",
            "host/10-bevy",
            "host/06-cli",
            "host/07-repl",
            "packages",
        ] {
            for entry in std::fs::read_dir(root.join(dir)).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_some_and(|e| e == "md") {
                    let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
                    on_disk.push(if dir.is_empty() {
                        stem
                    } else {
                        format!("{dir}/{stem}")
                    });
                }
            }
        }
        on_disk.sort();
        let mut listed: Vec<String> = PARTS.iter().map(|(i, _)| i.to_string()).collect();
        listed.sort();
        assert_eq!(on_disk, listed);
    }
}
