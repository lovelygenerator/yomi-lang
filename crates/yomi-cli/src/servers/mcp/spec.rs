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
    "language/01-lexical",
    "language/02-lines",
    "language/03-statements/README",
    "language/03-statements/01-types",
    "language/03-statements/02-expressions",
    "language/03-statements/03-stmts",
    "language/03-statements/04-variables",
    "language/03-statements/05-functions",
    "language/03-statements/06-match",
    "language/03-statements/07-enum-struct",
    "language/03-statements/08-builtins",
    "language/03-statements/09-canonical-form",
    "language/03-statements/10-traits",
    "language/03-statements/11-block-args",
    "language/04-labels-modules",
    "language/05-sugar",
    "language/06-diagnostics/README",
    "language/06-diagnostics/01-shape",
    "language/06-diagnostics/02-severity",
    "language/06-diagnostics/03-type-check",
    "language/06-diagnostics/04-suggestions",
    "language/06-diagnostics/05-codes",
    "language/06-diagnostics/06-runtime-codes",
    "language/06-diagnostics/07-load-codes",
    "language/06-diagnostics/08-texts-codes",
    "language/06-diagnostics/09-decls-codes",
    "language/06-diagnostics/10-registry-errors",
    "language/06-diagnostics/11-codes-command",
    "language/06-diagnostics/12-list-consistency",
    "language/06-diagnostics/13-other",
    "language/07-migrate",
    "language/08-format",
    "dsl/script/01-lines",
    "dsl/script/02-sugar",
    "host/01-execution",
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
    "packages/gfx",
    "packages/frame",
    ],
    guide: [
    "README",
    "01-getting-started",
    "02-script-basics",
    "03-embedding",
    "04-save-and-resume",
    "05-waiting-for-events",
    "06-json",
    "07-running-safely",
    "08-test-and-debug",
    "09-sketch",
    "en/README",
    "en/01-getting-started",
    "en/02-script-basics",
    "en/03-embedding",
    "en/04-save-and-resume",
    "en/05-waiting-for-events",
    "en/06-json",
    "en/07-running-safely",
    "en/08-test-and-debug",
    "en/09-sketch",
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
            "language/03-statements",
            "language/06-diagnostics",
            "dsl/script",
            "host",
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
