//! Reading the values converters return.

use super::*;

/// The value `lower` returned, read without checks (`None` when it does not have the shape of `dialect::Lowered`).
pub(super) fn read_lowered(value: &Value) -> Option<DialectLowered> {
    let int = |s: &crate::value::StructValue, f: &str| match s.get(f) {
        Some(Value::Int(n)) => Some(*n),
        _ => None,
    };
    let string = |s: &crate::value::StructValue, f: &str| match s.get(f) {
        Some(Value::Str(t)) => Some(t.as_str().to_string()),
        _ => None,
    };
    let list = |s: &crate::value::StructValue, f: &str| match s.get(f) {
        Some(Value::List(l)) => Some(l.as_slice().to_vec()),
        _ => None,
    };
    let fields = |v: &Value| match v {
        Value::Struct(s) => Some(s.clone()),
        _ => None,
    };
    let s = fields(value)?;
    let mut out = DialectLowered {
        core: string(&s, "core")?,
        ..DialectLowered::default()
    };
    for v in list(&s, "lines")? {
        let Value::Int(n) = v else { return None };
        out.lines.push(n);
    }
    for v in list(&s, "spans")? {
        let sp = fields(&v)?;
        out.spans.push(DialectSpan {
            core_line: int(&sp, "core_line")?,
            core_col: int(&sp, "core_col")?,
            core_len: int(&sp, "core_len")?,
            line: int(&sp, "line")?,
            col: int(&sp, "col")?,
            len: int(&sp, "len")?,
        });
    }
    for v in list(&s, "problems")? {
        let p = fields(&v)?;
        let mut fixes = Vec::new();
        for a in list(&p, "fixes").unwrap_or_default() {
            let a = fields(&a)?;
            let mut edits = Vec::new();
            for e in list(&a, "edits")? {
                let e = fields(&e)?;
                edits.push(DialectEdit {
                    line: int(&e, "line")?,
                    col: int(&e, "col")?,
                    len: int(&e, "len")?,
                    text: string(&e, "text")?,
                });
            }
            fixes.push(DialectFix {
                title: string(&a, "title")?,
                edits,
            });
        }
        out.problems.push(DialectProblem {
            severity: read_severity(&p)?,
            line: int(&p, "line")?,
            col: int(&p, "col")?,
            message: string(&p, "message")?,
            fixes,
        });
    }
    Some(out)
}

/// The severity of a `dialect::Problem`.
pub(super) fn read_severity(problem: &crate::value::StructValue) -> Option<Severity> {
    let Some(Value::Enum(e)) = problem.get("severity") else {
        return None;
    };
    match e.variant().rsplit("::").next()? {
        "Error" => Some(Severity::Error),
        "Warning" => Some(Severity::Warning),
        _ => None,
    }
}

/// The ranges in the value `tokens` returned for `text`.
pub(super) fn read_tokens(list: &[Value], text: &str) -> Vec<DialectToken> {
    let rows = Rows::new(text);
    list.iter()
        .filter_map(|v| {
            let Value::Struct(s) = v else { return None };
            let num = |f: &str| match s.get(f) {
                Some(Value::Int(n)) if *n >= 1 => u32::try_from(*n).ok(),
                _ => None,
            };
            let kind = match s.get("kind") {
                Some(Value::Enum(e)) => DialectTokenKind::from_variant(e.variant())?,
                _ => return None,
            };
            let line = num("line")?;
            let (col, end) = (num("col")?, num("col")?.checked_add(num("len")?)?);
            let row = rows.get(line);
            let col_s = scalar_col(row, col);
            Some(DialectToken {
                line,
                col: col_s,
                len: scalar_col(row, end) - col_s,
                kind,
            })
        })
        .collect()
}

/// A code action of a converter (`dialect::Action`), with columns in Unicode scalar values.
#[cfg_attr(not(feature = "editor"), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Action {
    pub(crate) title: String,
    pub(crate) edits: Vec<ActionEdit>,
}

impl Action {
    /// The action on the content of `b` moved to the file.
    pub(super) fn moved(&self, b: &Block) -> Action {
        Action {
            title: self.title.clone(),
            edits: self
                .edits
                .iter()
                .map(|e| ActionEdit {
                    line: b.file_line(e.line),
                    col: e.col + b.indent,
                    end: e.end + b.indent,
                    text: e.text.clone(),
                })
                .collect(),
        }
    }
}

/// An edit of a dialect file (`dialect::Edit`): replaces the columns from `col` to `end` (exclusive, in Unicode scalar
/// values) of `line` with `text`.
#[cfg_attr(not(feature = "editor"), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActionEdit {
    pub(crate) line: u32,
    pub(crate) col: u32,
    pub(crate) end: u32,
    pub(crate) text: String,
}

/// The fixes of a problem (`dialect::Problem.fixes`), at the position and with the message of its diagnostic.
#[cfg_attr(not(feature = "editor"), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProblemFixes {
    pub(crate) line: u32,
    pub(crate) col: u32,
    pub(crate) message: String,
    pub(crate) actions: Vec<Action>,
}

/// The actions in the value `list` (`list<dialect::Action>`) for the dialect file `text` (`spec/host/20-dialects.md`
/// 20.4a): an action is left out when its title is empty or already used, it has no edits, or an edit is out of the file
/// or overlaps another edit of the same line.
pub(super) fn read_actions(list: &[Value], rows: &Rows<'_>) -> Vec<Action> {
    let lines = rows.len().max(1) as i64;
    let mut out: Vec<Action> = Vec::new();
    'actions: for v in list {
        let Value::Struct(a) = v else { continue };
        let (Some(Value::Str(title)), Some(Value::List(edits))) = (a.get("title"), a.get("edits"))
        else {
            continue;
        };
        let title = title.as_str();
        if title.is_empty() || edits.as_slice().is_empty() || out.iter().any(|o| o.title == title) {
            continue;
        }
        // (line, col, end) in grapheme clusters, to find overlaps
        let mut ranges: Vec<(i64, i64, i64)> = Vec::new();
        let mut found = Vec::new();
        for e in edits.as_slice() {
            let Value::Struct(e) = e else {
                continue 'actions;
            };
            let (
                Some(Value::Int(line)),
                Some(Value::Int(col)),
                Some(Value::Int(len)),
                Some(Value::Str(new)),
            ) = (e.get("line"), e.get("col"), e.get("len"), e.get("text"))
            else {
                continue 'actions;
            };
            let (line, col, len) = (*line, *col, *len);
            if !(1..=lines).contains(&line) || col < 1 || len < 0 {
                continue 'actions;
            }
            let row = rows.get(line as u32);
            let width = crate::text::graphemes(row).count() as i64;
            let Some(end) = col.checked_add(len).filter(|&end| end <= width + 1) else {
                continue 'actions;
            };
            ranges.push((line, col, end));
            found.push(ActionEdit {
                line: line as u32,
                col: scalar_col(row, col as u32),
                end: scalar_col(row, end as u32),
                text: new.as_str().to_string(),
            });
        }
        ranges.sort_unstable();
        if ranges
            .windows(2)
            .any(|w| w[0].0 == w[1].0 && w[0].2 > w[1].1)
        {
            continue;
        }
        out.push(Action {
            title: title.to_string(),
            edits: found,
        });
    }
    out
}
