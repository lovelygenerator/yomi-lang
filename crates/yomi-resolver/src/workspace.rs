//! Workspaces: packages that share one `yomi.lock` under a `yomi.toml` with `[workspace]` (section 6.23.10).

use std::path::{Path, PathBuf};

use crate::deps::Problem;
use crate::project::{Dependency, DependencySource, Issue, Project};

/// A found workspace.
#[derive(Debug, Clone)]
pub struct Workspace {
    /// The root's `yomi.toml`, read.
    pub root: Project,
    /// The members (the root too when it has `[project]`), with `workspace = true` replaced by the root's entries, in the
    /// order of their names.
    pub members: Vec<Project>,
}

impl Workspace {
    /// The directory of the root (where `yomi.lock` is).
    pub fn dir(&self) -> PathBuf {
        dir_of(&self.root.file)
    }

    /// The member named `name`.
    pub fn member(&self, name: &str) -> Option<&Project> {
        self.members.iter().find(|m| m.name == name)
    }
}

fn dir_of(file: &Path) -> PathBuf {
    file.parent().unwrap_or(Path::new("")).to_path_buf()
}

fn real(dir: &Path) -> PathBuf {
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf())
}

fn problem(
    file: &Path,
    offset: usize,
    code: &'static str,
    args: Vec<(&'static str, String)>,
) -> Problem {
    Problem {
        file: file.to_path_buf(),
        text: std::fs::read_to_string(file).unwrap_or_default(),
        issue: Issue::error(offset, code, args),
    }
}

/// The workspace that `project` belongs to: itself when it has `[workspace]`, or the nearest parent directory's. `None`
/// when there is none, or when the parent's workspace excludes it.
pub fn find_for(project: &Project) -> Result<Option<Workspace>, Vec<Problem>> {
    let root = if project.workspace.is_some() {
        project.clone()
    } else {
        let start = real(&dir_of(&project.file));
        let found = start.ancestors().skip(1).find_map(|d| {
            let file = d.join(crate::project::FILE_NAME);
            let text = std::fs::read_to_string(&file).ok()?;
            let table: toml::Table = text.parse().ok()?;
            table.contains_key("workspace").then_some(file)
        });
        let Some(file) = found else {
            return Ok(None);
        };
        let (loaded, issues, text) = crate::project::load(&file);
        let Some(root) = loaded else {
            return Err(issues
                .into_iter()
                .filter(|i| i.severity == yomi_core::Severity::Error)
                .map(|issue| Problem {
                    file: file.clone(),
                    text: text.clone(),
                    issue,
                })
                .collect());
        };
        root
    };
    let settings = root.workspace.clone().unwrap_or_default();
    let base = dir_of(&root.file);
    let mut problems = Vec::new();
    let mut dirs: Vec<PathBuf> = Vec::new();
    for pattern in &settings.members {
        if is_glob(pattern) {
            dirs.extend(
                expand(&base, pattern)
                    .into_iter()
                    .filter(|d| d.join(crate::project::FILE_NAME).is_file()),
            );
        } else {
            let d = base.join(pattern);
            if d.join(crate::project::FILE_NAME).is_file() {
                dirs.push(d);
            } else {
                problems.push(problem(
                    &root.file,
                    0,
                    "workspace_member_not_found",
                    vec![("member", pattern.clone())],
                ));
            }
        }
    }
    let excluded: Vec<PathBuf> = settings
        .exclude
        .iter()
        .map(|e| real(&base.join(e)))
        .collect();
    dirs.retain(|d| !excluded.contains(&real(d)));
    let mut seen = Vec::new();
    dirs.retain(|d| {
        let r = real(d);
        let fresh = !seen.contains(&r) && r != real(&base);
        seen.push(r);
        fresh
    });
    let mut members = Vec::new();
    if !root.name.is_empty() {
        members.push(root.clone());
    }
    for d in dirs {
        let file = d.join(crate::project::FILE_NAME);
        let (loaded, issues, text) = crate::project::load(&file);
        match loaded {
            Some(m) if m.workspace.is_some() => problems.push(problem(
                &file,
                0,
                "workspace_nested",
                vec![("path", crate::modules::shown(&d))],
            )),
            Some(m) => members.push(m),
            None => problems.extend(
                issues
                    .into_iter()
                    .filter(|i| i.severity == yomi_core::Severity::Error)
                    .map(|issue| Problem {
                        file: file.clone(),
                        text: text.clone(),
                        issue,
                    }),
            ),
        }
    }
    let own = real(&dir_of(&project.file));
    if project.workspace.is_none() && !members.iter().any(|m| real(&dir_of(&m.file)) == own) {
        if excluded.contains(&own) {
            return Ok(None);
        }
        problems.push(problem(
            &project.file,
            0,
            "workspace_not_member",
            vec![("workspace", crate::modules::shown(&root.file))],
        ));
    }
    for m in &mut members {
        inherit(m, &settings.dependencies, &mut problems);
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    members.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(Some(Workspace { root, members }))
}

/// Replaces the dependencies written `workspace = true` in `project` by the entries of `[workspace.dependencies]`.
pub fn inherit(project: &mut Project, from: &[Dependency], problems: &mut Vec<Problem>) {
    for d in &mut project.dependencies {
        if d.source != DependencySource::Workspace {
            continue;
        }
        match from.iter().find(|w| w.name == d.name) {
            Some(w) => {
                d.source = w.source.clone();
                d.version = w.version.clone();
            }
            None => problems.push(problem(
                &project.file,
                d.offset,
                "workspace_dependency_missing",
                vec![("name", d.name.clone())],
            )),
        }
    }
}

/// Whether `pattern` has glob characters.
fn is_glob(pattern: &str) -> bool {
    pattern.contains(['*', '?', '['])
}

/// The directories under `base` that `pattern` (`/`-separated, with `*`, `?` and `[…]` in its parts) matches, sorted.
fn expand(base: &Path, pattern: &str) -> Vec<PathBuf> {
    let mut found = vec![base.to_path_buf()];
    for part in pattern.split('/').filter(|p| !p.is_empty() && *p != ".") {
        let mut next = Vec::new();
        for dir in &found {
            if !is_glob(part) {
                let d = dir.join(part);
                if d.is_dir() {
                    next.push(d);
                }
                continue;
            }
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            for e in entries.flatten() {
                let name = e.file_name();
                let Some(name) = name.to_str() else {
                    continue;
                };
                if !name.starts_with('.')
                    && e.file_type().is_ok_and(|t| t.is_dir())
                    && matches(part, name)
                {
                    next.push(e.path());
                }
            }
        }
        found = next;
    }
    found.sort();
    found
}

/// Whether `name` matches the glob `pattern` (`*` any run, `?` one character, `[…]` a set with ranges and `!`).
fn matches(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    fn set(p: &[char], c: char) -> Option<(bool, usize)> {
        let mut i = 1;
        let negate = p.get(i) == Some(&'!');
        if negate {
            i += 1;
        }
        let mut hit = false;
        let start = i;
        while i < p.len() && (p[i] != ']' || i == start) {
            if p.get(i + 1) == Some(&'-') && p.get(i + 2).is_some_and(|e| *e != ']') {
                hit |= p[i] <= c && c <= p[i + 2];
                i += 3;
            } else {
                hit |= p[i] == c;
                i += 1;
            }
        }
        (i < p.len()).then_some((hit != negate, i + 1))
    }
    fn go(p: &[char], n: &[char]) -> bool {
        match p.first() {
            None => n.is_empty(),
            Some('*') => (0..=n.len()).any(|k| go(&p[1..], &n[k..])),
            Some('?') => !n.is_empty() && go(&p[1..], &n[1..]),
            Some('[') => match (n.first(), set(p, n.first().copied().unwrap_or('\0'))) {
                (Some(_), Some((true, len))) => go(&p[len..], &n[1..]),
                (Some(_), Some((false, _))) | (None, _) => false,
                (Some(c), None) => *c == '[' && go(&p[1..], &n[1..]),
            },
            Some(c) => n.first() == Some(c) && go(&p[1..], &n[1..]),
        }
    }
    go(&p, &n)
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn globs_match_parts_of_names() {
        assert!(matches("*", "demo"));
        assert!(matches("ex*", "examples"));
        assert!(matches("d?mo", "demo"));
        assert!(matches("[a-c]at", "bat"));
        assert!(!matches("[!a-c]at", "bat"));
        assert!(!matches("ex*", "demo"));
    }
}
