//! Answers made from the type of a stop command and the literals of the scripts, for stop commands that nothing else
//! answers.

use std::collections::BTreeSet;
use yomi_core::tools::explore::Literals;
use yomi_core::{IntRange, Program, Registry, Ty, TypeDecl, TypeKind, Value};

/// The most answers made for one command.
const MAX_ANSWERS: usize = 32;
/// The most numbers made from literals.
const MAX_NUMBERS: usize = 16;
/// The most strings taken from literals.
const MAX_STRINGS: usize = 8;

/// Answers of type `ty` made from `literals` (`spec/host/22-contract.md`, 22.4): for `int`, each literal and its neighbors
/// with `-1`, `0` and `1`, the ones nearer to 0 first; for `str`, the empty string, literals and `"?"`; for `Option` and
/// `Result`, the answers of their parts. For a `struct`, a tuple and each variant of an `enum` with data, the values are
/// combined from the answers of their parts: every answer of every part once (the other parts with their first
/// answers), then, while there is room, pairs of answers of two parts not tried together yet. An `int` field with a
/// range ([`Registry::field_range`]) gets only answers in it, with its ends. Empty when no answer can be made.
pub fn auto_answers(
    program: &Program,
    registry: &Registry,
    ty: &Ty,
    literals: &Literals,
) -> Vec<Value> {
    answers(program, registry, ty, None, literals)
}

/// [`auto_answers`] for the return value of the stop command `command`: when it has a range
/// ([`Registry::returns_range`]), only answers in it, with its ends. Empty when the command does not exist.
pub fn command_auto_answers(
    program: &Program,
    registry: &Registry,
    command: &str,
    literals: &Literals,
) -> Vec<Value> {
    let Some(id) = registry.command_id(command) else {
        return Vec::new();
    };
    let c = registry.command(id);
    answers(program, registry, &c.ret, c.returns_range, literals)
}

fn answers(
    program: &Program,
    registry: &Registry,
    ty: &Ty,
    range: Option<IntRange>,
    literals: &Literals,
) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let candidates = match (ty, range) {
        (Ty::Int, Some(r)) => ints(literals, Some(r)).iter().map(i64::to_string).collect(),
        _ => jsons(program, registry, ty, literals, 2),
    };
    for json in candidates {
        if let Ok(v) = program.value_from_json(ty, &json)
            && !out.contains(&v)
        {
            out.push(v);
            if out.len() == MAX_ANSWERS {
                break;
            }
        }
    }
    out
}

/// The candidates as JSON (the form of `Program::value_from_json`). `depth` bounds how far parts are built.
fn jsons(
    program: &Program,
    registry: &Registry,
    ty: &Ty,
    lits: &Literals,
    depth: u32,
) -> Vec<String> {
    let all = |t: &Ty| jsons(program, registry, t, lits, depth.saturating_sub(1));
    let first = |t: &Ty| all(t).into_iter().next();
    match ty {
        Ty::Unit => vec!["null".into()],
        Ty::Bool => vec!["true".into(), "false".into()],
        Ty::Int => ints(lits, None).iter().map(i64::to_string).collect(),
        Ty::Float => floats(lits).iter().map(|x| format!("{x:?}")).collect(),
        Ty::Fixed => ["\"0\"", "\"1\"", "\"-1\""].map(String::from).to_vec(),
        Ty::Str => strings(lits).iter().map(|s| json_str(s)).collect(),
        _ if depth == 0 => Vec::new(),
        Ty::Option(t) => {
            let mut v = vec!["null".to_string()];
            v.extend(jsons(program, registry, t, lits, depth - 1));
            v
        }
        Ty::Result(t, e) => {
            let mut v: Vec<String> = jsons(program, registry, t, lits, depth - 1)
                .into_iter()
                .map(|j| format!("{{\"Ok\":{j}}}"))
                .collect();
            v.extend(
                jsons(program, registry, e, lits, depth - 1)
                    .into_iter()
                    .map(|j| format!("{{\"Err\":{j}}}")),
            );
            v
        }
        Ty::List(t) => {
            let mut v = vec!["[]".to_string()];
            v.extend(first(t).map(|j| format!("[{j}]")));
            v
        }
        Ty::Map(..) => vec!["{}".into()],
        Ty::Tuple(ts) => combine(&ts.iter().map(all).collect::<Vec<_>>())
            .into_iter()
            .map(|parts| format!("[{}]", parts.join(",")))
            .collect(),
        Ty::Struct(name, args) if args.is_empty() => {
            match decl(program, registry, name).map(TypeDecl::kind) {
                Some(TypeKind::Struct { fields }) => {
                    let field_all = |n: &str, t: &Ty| match registry.field_range_of(name, n) {
                        Some(r) if *t == Ty::Int => {
                            ints(lits, Some(r)).iter().map(i64::to_string).collect()
                        }
                        _ => all(t),
                    };
                    objects(fields.iter().map(|(n, t)| (&**n, t)), field_all)
                }
                _ => Vec::new(),
            }
        }
        Ty::Enum(name, args) if args.is_empty() => {
            match decl(program, registry, name).map(TypeDecl::kind) {
                Some(TypeKind::Enum { variants }) => interleave(
                    variants
                        .iter()
                        .map(|v| {
                            let key = json_str(v.name());
                            let data = match v.field_names() {
                                Some(names) => {
                                    objects(names.iter().map(|n| &**n).zip(v.args()), |_, t| all(t))
                                }
                                None => match v.args() {
                                    [] => return vec![key],
                                    [t] => all(t),
                                    ts => combine(&ts.iter().map(all).collect::<Vec<_>>())
                                        .into_iter()
                                        .map(|parts| format!("[{}]", parts.join(",")))
                                        .collect(),
                                },
                            };
                            data.into_iter().map(|d| format!("{{{key}:{d}}}")).collect()
                        })
                        .collect(),
                ),
                _ => Vec::new(),
            }
        }
        _ => Vec::new(),
    }
}

/// JSON objects of the fields, combined from the answers of each field by [`combine`].
fn objects<'t>(
    fields: impl Iterator<Item = (&'t str, &'t Ty)>,
    answers: impl Fn(&str, &Ty) -> Vec<String>,
) -> Vec<String> {
    let (keys, parts): (Vec<String>, Vec<Vec<String>>) =
        fields.map(|(n, t)| (json_str(n), answers(n, t))).unzip();
    combine(&parts)
        .into_iter()
        .map(|values| {
            let body: Vec<String> = keys
                .iter()
                .zip(values)
                .map(|(k, v)| format!("{k}:{v}"))
                .collect();
            format!("{{{}}}", body.join(","))
        })
        .collect()
}

/// Combinations of one answer of each part, at most [`MAX_ANSWERS`]: first, all the first answers; then every other answer
/// of every part once, with the first answers of the other parts, taking the parts in turn (the second answers of all
/// the parts, then the third ones, …); then, while there is room, combinations that cover pairs of answers of two parts
/// not tried together yet, the first such pair in order, the other parts with the answer covering the most new pairs
/// (the earlier on a tie). Empty when a part has no answer.
fn combine(parts: &[Vec<String>]) -> Vec<Vec<String>> {
    if parts.iter().any(Vec::is_empty) {
        return Vec::new();
    }
    let mut picks: Vec<Vec<usize>> = vec![vec![0; parts.len()]];
    let longest = parts.iter().map(Vec::len).max().unwrap_or(0);
    'once: for j in 1..longest {
        for (i, p) in parts.iter().enumerate() {
            if picks.len() == MAX_ANSWERS {
                break 'once;
            }
            if j < p.len() {
                let mut pick = vec![0; parts.len()];
                pick[i] = j;
                picks.push(pick);
            }
        }
    }
    let mut covered: BTreeSet<(usize, usize, usize, usize)> = BTreeSet::new();
    let cover = |covered: &mut BTreeSet<_>, pick: &[usize]| {
        for i in 0..pick.len() {
            for k in i + 1..pick.len() {
                covered.insert((i, pick[i], k, pick[k]));
            }
        }
    };
    for pick in &picks {
        cover(&mut covered, pick);
    }
    while picks.len() < MAX_ANSWERS {
        let Some((i, a, k, b)) = uncovered_pair(parts, &covered) else {
            break;
        };
        let mut pick: Vec<Option<usize>> = vec![None; parts.len()];
        pick[i] = Some(a);
        pick[k] = Some(b);
        for f in 0..parts.len() {
            if pick[f].is_some() {
                continue;
            }
            let gain = |x: usize| {
                pick.iter()
                    .enumerate()
                    .filter_map(|(g, y)| y.map(|y| (g, y)))
                    .filter(|&(g, y)| {
                        let key = if g < f { (g, y, f, x) } else { (f, x, g, y) };
                        !covered.contains(&key)
                    })
                    .count()
            };
            let best = (0..parts[f].len())
                .max_by_key(|&x| (gain(x), std::cmp::Reverse(x)))
                .unwrap_or(0);
            pick[f] = Some(best);
        }
        let pick: Vec<usize> = pick.into_iter().map(|x| x.unwrap_or(0)).collect();
        cover(&mut covered, &pick);
        picks.push(pick);
    }
    picks
        .into_iter()
        .map(|pick| pick.iter().zip(parts).map(|(&x, p)| p[x].clone()).collect())
        .collect()
}

/// The first pair of answers of two parts (in the order of the parts, then of the answers) not in `covered`.
fn uncovered_pair(
    parts: &[Vec<String>],
    covered: &BTreeSet<(usize, usize, usize, usize)>,
) -> Option<(usize, usize, usize, usize)> {
    (0..parts.len()).find_map(|i| {
        (i + 1..parts.len()).find_map(|k| {
            (0..parts[i].len()).find_map(|a| {
                (0..parts[k].len())
                    .map(|b| (i, a, k, b))
                    .find(|key| !covered.contains(key))
            })
        })
    })
}

/// The lists taken in turn (the first of each, then the second of each, …).
fn interleave(lists: Vec<Vec<String>>) -> Vec<String> {
    let longest = lists.iter().map(Vec::len).max().unwrap_or(0);
    (0..longest)
        .flat_map(|j| lists.iter().filter_map(move |l| l.get(j).cloned()))
        .collect()
}

fn decl<'p>(program: &'p Program, registry: &'p Registry, name: &str) -> Option<&'p TypeDecl> {
    yomi_core::find_type(program.types(), name)
        .or_else(|| yomi_core::find_type(registry.types(), name))
}

/// Each literal and its neighbors, with `-1`, `0` and `1`, the ones nearer to 0 first (the positive first). With a range,
/// only those in it, and its ends.
fn ints(lits: &Literals, range: Option<IntRange>) -> Vec<i64> {
    let mut v: Vec<i64> = vec![-1, 0, 1];
    if let Some(r) = range {
        v.extend(r.min);
        v.extend(r.max);
    }
    for &c in &lits.ints {
        v.extend(
            [c.checked_sub(1), Some(c), c.checked_add(1)]
                .into_iter()
                .flatten(),
        );
    }
    if let Some(r) = range {
        v.retain(|x| r.contains(*x));
    }
    v.sort_by_key(|x| (x.unsigned_abs(), *x < 0));
    v.dedup();
    v.truncate(MAX_NUMBERS);
    v
}

fn floats(lits: &Literals) -> Vec<f64> {
    let mut v: Vec<f64> = vec![-1.0, 0.0, 1.0];
    v.extend(lits.floats.iter().copied().filter(|x| x.is_finite()));
    v.sort_by(|a, b| {
        a.abs()
            .total_cmp(&b.abs())
            .then((*a < 0.0).cmp(&(*b < 0.0)))
    });
    v.dedup();
    v.truncate(MAX_NUMBERS);
    v
}

fn strings(lits: &Literals) -> Vec<String> {
    let mut v = vec![String::new()];
    v.extend(
        lits.strs
            .iter()
            .filter(|s| !s.is_empty())
            .take(MAX_STRINGS)
            .cloned(),
    );
    if !v.iter().any(|s| s == "?") {
        v.push("?".to_string());
    }
    v
}

fn json_str(s: &str) -> String {
    Value::Str(s.into()).to_json()
}
