//! Every query, effect, `pub fn` and method of the packages ends soon under a cost limit, whatever numbers and lists it is
//! given: work that grows with a number (and not with the size of a value) has to be charged by the command itself.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use yomi_core::{CommandKind, Program, Registry, Source, Ty, Vm, VmConfig};

/// Enough to make the long values below. At about 10 ns for one unit it is 80 ms with optimization.
const LIMIT: u64 = 8_000_000;

/// How long one call may take, sixty times the above: builds without optimization are slow, and so are busy computers.
const LONGEST: Duration = Duration::from_secs(5);

/// The elements of a long list. Comparing each with all the others takes far longer than `LONGEST`.
const LONG: usize = 40_000;

/// The numbers given in place of `#i`, `#f` and `#x` in a sample (an `int`, a `float` and a `fixed`): an ordinary one, and
/// the extreme ones.
const SMALL: (&str, &str, &str) = ("1", "1.0", "to_fixed(1.0)");
const HUGE: &[(&str, &str, &str)] = &[
    ("1000000", "1000000.0", "to_fixed(1000000.0)"),
    ("1000000000000", "1e12", "to_fixed(2000000000.0)"),
    ("9223372036854775807", "1e300", "fixed::MAX"),
    ("-9223372036854775807", "-1e300", "fixed::MIN"),
    ("0", "0.0", "to_fixed(0.0)"),
    // Tiny steps over an ordinary distance
    ("2", "1e-300", "to_fixed(0.0000001)"),
];

/// The samples of each type (`long`: with many elements). `LONG` is the number of the elements.
fn samples(ty: &str, long: bool) -> Vec<String> {
    let all = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    if let Some(item) = inside(ty, "list") {
        return samples(&item, false)
            .into_iter()
            .map(|x| match (long, item.as_str()) {
                (false, _) => format!("[{x}, {x}]"),
                (true, "int") => "(0..LONG).collect()".into(),
                (true, "float") => "(0..LONG).map(|i| to_float(i)).collect()".into(),
                (true, "fixed") => "(0..LONG).map(|i| to_fixed(i)).collect()".into(),
                (true, "str") => "(0..LONG).map(|i| \"a long enough name ${i}\").collect()".into(),
                (true, "(str, color::Color)") => {
                    "(0..LONG).map(|i| (\"a long enough name ${i}\", color::WHITE)).collect()"
                        .into()
                }
                (true, "(float, color::Color)") => {
                    "(0..LONG).map(|i| (to_float(i) / 40000.0, color::WHITE)).collect()".into()
                }
                (true, "tween::Timeline<float>") => TRACKS.into(),
                (true, _) => format!("(0..LONG).map(|i| {x}).collect()"),
            })
            .collect();
    }
    if let Some(item) = inside(ty, "Option") {
        return samples(&item, long)
            .into_iter()
            .map(|x| format!("Some({x})"))
            .collect();
    }
    if let Some(value) = ty
        .strip_prefix("map<str, ")
        .and_then(|t| t.strip_suffix('>'))
    {
        return samples(value, false)
            .into_iter()
            .map(|x| match long {
                true => format!("(0..LONG).map(|i| (\"{{k${{i}}}}\", {x})).collect()"),
                false => format!("map {{ \"a\": {x} }}"),
            })
            .collect();
    }
    if ty == "tween::Timeline<float>" && long {
        return vec![
            format!("tween::seq({TRACKS})"),
            format!("tween::par({TRACKS}).cycle_forever()"),
        ];
    }
    match ty {
        "int" => all(&["#i"]),
        "float" => all(&["#f"]),
        "fixed" => all(&["#x"]),
        "(str, color::Color)" => all(&["(\"a\", color::WHITE)"]),
        "(float, color::Color)" => all(&["(#f, color::WHITE)"]),
        "bool" => all(&["true", "false"]),
        "str" if long => all(&[
            "\"ab, \".repeat(LONG)",
            "\"[\".repeat(LONG)",
            "\"{a}\".repeat(LONG)",
        ]),
        "str" => all(&["\"\"", "\"a\"", "\"[1, 2]\""]),
        "color::Color" => all(&["color::Color { r: #f, g: #f, b: #f, a: #f }"]),
        "color::Matrix" => all(&["color::brightness(#f)"]),
        "color::Space" => all(&["color::Space::Oklab"]),
        "color::Palette" if long => all(&[
            "color::palette((0..LONG).map(|i| (\"a long enough name ${i}\", color::WHITE)).collect())",
        ]),
        "color::Palette" => all(&["color::palette([(\"a\", color::WHITE)])"]),
        "color::Gradient" => all(&["color::gradient([(0.0, color::WHITE), (1.0, color::BLACK)])"]),
        "geom::Vec2" => all(&["geom::Vec2 { x: #f, y: #f }"]),
        "geom::Rect" => all(&["geom::Rect { x: #f, y: #f, w: #f, h: #f }"]),
        "geom::Affine" => all(&["geom::Affine { a: #f, b: #f, c: #f, d: #f, tx: #f, ty: #f }"]),
        "geom::FxVec2" => all(&["geom::FxVec2 { x: #x, y: #x }"]),
        "geom::FxRect" => all(&["geom::FxRect { x: #x, y: #x, w: #x, h: #x }"]),
        "geom::FxAffine" => all(&["geom::FxAffine { a: #x, b: #x, c: #x, d: #x, tx: #x, ty: #x }"]),
        "geom::Angle" => all(&["geom::Angle::from_steps(#i)"]),
        "geom::FxSpring" => all(&["geom::FxSpring { stiffness: #x, damping: #x }"]),
        "grid::Grid" => all(&[
            "grid::new(100, 100, 0)",
            "grid::Grid { width: #i, height: #i, cells: [0] }",
        ]),
        "grid::Point" => all(&["grid::Point { x: #i, y: #i }"]),
        "log::Attr" => all(&["log::Attr::Int(#i)"]),
        "metrics::Attr" => all(&["metrics::Attr::Int(#i)"]),
        "rand::Rng" => all(&["rand::Rng::new(#i)"]),
        "time::Date" => all(&[
            "time::Date { year: #i, month: #i, day: #i }",
            "time::date(2026, 1, 31)",
        ]),
        "time::DateTime" => all(&["time::from_unix(#i, #i)"]),
        "time::Duration" => all(&["time::Duration { secs: #i, nanos: #i }"]),
        "time::Weekday" => all(&["time::Weekday::Sunday"]),
        "tween::Ease" => all(&[
            "tween::Ease::CubicBezier(#f, #f, #f, #f)",
            "tween::Ease::OutBounce",
        ]),
        "tween::Track<float>" => all(&[
            "tween::from(0.0).to(1.0, #f).repeat(#i).yoyo()",
            "tween::from(0.0).to(1.0, #f).forever()",
        ]),
        "tween::Timeline<float>" => all(&[
            "waiting(#f)",
            "marked(#f)",
            "waiting(#f).cycle_forever()",
            "marked(#f).cycle_forever()",
            "tween::track(\"a\", tween::from(0.0).to(1.0, #f)).cycle_forever()",
        ]),
        _ => vec![],
    }
}

/// What the samples call.
const HELPERS: &str = "fn waiting(secs: float) -> tween::Timeline<float> {
    return tween::wait(secs)
}
fn marked(secs: float) -> tween::Timeline<float> {
    return tween::seq([tween::mark(\"a\"), tween::wait(secs)])
}
";

/// Many tweens, each with a name of its own.
const TRACKS: &str = "(0..LONG).map(|i| tween::track(\"a long enough name ${i}\", tween::from(0.0).to(1.0, 1.0))).collect()";

fn inside(ty: &str, outer: &str) -> Option<String> {
    let rest = ty.strip_prefix(outer)?.strip_prefix('<')?;
    Some(rest.strip_suffix('>')?.to_string())
}

/// Commands whose names and attributes are written as literals, so that no script gives them many or long ones.
const LITERAL_ONLY: &[&str] = &["metrics::counter", "metrics::gauge", "metrics::histogram"];

/// Something that scripts can call.
struct Callable {
    /// What is written before the arguments: `rand::sample`, or `me.sample` when `me` is the type of the receiver.
    path: String,
    me: Option<String>,
    /// The types of the parameters, and whether each is a `&mut`.
    params: Vec<(String, bool)>,
    /// The type of the result.
    to: String,
    generic: bool,
}

fn registry() -> Registry {
    let mut reg = Registry::new();
    yomi_std::register_all(&mut reg).unwrap();
    reg
}

fn written(ty: &Ty) -> String {
    let all = |ts: &[Ty]| ts.iter().map(written).collect::<Vec<_>>().join(", ");
    match ty {
        Ty::Unit => "()".into(),
        Ty::Int => "int".into(),
        Ty::Float => "float".into(),
        Ty::Fixed => "fixed".into(),
        Ty::Bool => "bool".into(),
        Ty::Str => "str".into(),
        Ty::List(t) => format!("list<{}>", written(t)),
        Ty::Option(t) => format!("Option<{}>", written(t)),
        Ty::Map(k, v) => format!("map<{}, {}>", written(k), written(v)),
        Ty::Tuple(ts) => format!("({})", all(ts)),
        Ty::Struct(name, _) | Ty::Enum(name, _) => name.to_string(),
        Ty::Param(name) => name.to_string(),
        Ty::Result(t, e) => format!("Result<{}, {}>", written(t), written(e)),
        other => format!("{other:?}"),
    }
}

/// The commands that scripts can call.
fn commands(reg: &Registry) -> Vec<Callable> {
    reg.commands()
        .into_iter()
        .filter(|c| c.kind != CommandKind::Stop && !c.internal)
        .filter(|c| !LITERAL_ONLY.contains(&c.name.as_str()))
        .map(|c| Callable {
            params: (c.args.iter().enumerate())
                .map(|(i, t)| (written(t), c.muts.get(i) == Some(&true)))
                .collect(),
            to: written(&c.ret),
            path: c.name,
            me: None,
            generic: !c.type_params.is_empty(),
        })
        .collect()
}

/// Splits at the commas that are in no bracket.
fn split(text: &str) -> Vec<&str> {
    let (mut out, mut depth, mut from) = (vec![], 0, 0);
    for (i, c) in text.char_indices() {
        match c {
            '(' | '<' | '[' => depth += 1,
            ')' | '>' | ']' => depth -= 1,
            ',' if depth == 0 => {
                out.push(text[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(text[from..].trim());
    out.retain(|p| !p.is_empty());
    out
}

/// The `pub fn`s and the methods in the sources of the packages.
fn functions() -> Vec<Callable> {
    let mut out = vec![];
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for file in std::fs::read_dir(dir).unwrap() {
        let file = file.unwrap().path();
        if file.extension().is_none_or(|e| e != "yomi") {
            continue;
        }
        let package = file.file_stem().unwrap().to_str().unwrap().to_string();
        let text = std::fs::read_to_string(&file).unwrap();
        let types: Vec<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("pub struct "))
            .map(|l| l.split(['<', ' ']).next().unwrap())
            .collect();
        // The types of the source itself are written without the package
        let full = |ty: &str| {
            let of_source = types.iter().find(|t| {
                ty.strip_prefix(**t)
                    .is_some_and(|r| r.is_empty() || r.starts_with('<'))
            });
            match (of_source, inside(ty, "list")) {
                (Some(_), _) => format!("{package}::{ty}"),
                (None, Some(item)) if types.iter().any(|t| item.starts_with(t)) => {
                    format!("list<{package}::{item}>")
                }
                _ => ty.to_string(),
            }
        };
        let mut me: Option<String> = None;
        for line in text.lines() {
            if let Some(of) = line.strip_prefix("impl ") {
                me = Some(full(of.trim_end_matches([' ', '{'])));
            } else if line == "}" {
                me = None;
            }
            let line = line.trim_start().replace("pub const fn ", "pub fn ");
            let Some(sig) = line.strip_prefix("pub fn ") else {
                continue;
            };
            // The arguments are what is between the first `(` outside `<...>` and its `)`
            let mut depth = 0;
            let open = sig
                .char_indices()
                .find(|(_, c)| {
                    depth += i32::from(*c == '<') - i32::from(*c == '>');
                    *c == '(' && depth == 0
                })
                .unwrap()
                .0;
            let mut depth = 0;
            let close = sig[open..]
                .char_indices()
                .find(|(_, c)| {
                    depth += i32::from(*c == '(') - i32::from(*c == ')');
                    depth == 0
                })
                .unwrap()
                .0
                + open;
            // After `.` and `::` a reserved word needs no `r#` (and `#` marks a number below)
            let name = sig[..open].split('<').next().unwrap();
            let name = name.strip_prefix("r#").unwrap_or(name);
            let mut params = split(&sig[open + 1..close]);
            let has_self = params
                .first()
                .is_some_and(|p| *p == "self" || *p == "&mut self");
            if has_self {
                params.remove(0);
            }
            let path = match (&me, has_self) {
                (Some(_), true) => format!("me.{name}"),
                (Some(ty), false) => format!("{ty}::{name}"),
                (None, _) => format!("{package}::{name}"),
            };
            let to = sig[close + 1..].trim_end_matches([' ', '{']);
            out.push(Callable {
                path,
                to: full(to.strip_prefix(" -> ").unwrap_or("()")),
                me: me.clone().filter(|_| has_self),
                params: params
                    .iter()
                    .map(|p| {
                        let ty = p.split_once(": ").unwrap().1;
                        let ty = ty.split(" = ").next().unwrap();
                        match ty.strip_prefix("&mut ") {
                            Some(ty) => (full(ty), true),
                            None => (full(ty), false),
                        }
                    })
                    .collect(),
                generic: sig[..open].contains('<'),
            });
        }
    }
    out
}

/// `text` with each `#i`, `#f` and `#x` replaced by the number that `number` gives for its place.
fn numbered(
    text: &str,
    number: impl Fn(usize) -> (&'static str, &'static str, &'static str),
) -> String {
    let mut parts = text.split('#');
    let mut out = parts.next().unwrap().to_string();
    for (at, part) in parts.enumerate() {
        let (i, f, x) = number(at);
        out += match &part[..1] {
            "i" => i,
            "f" => f,
            _ => x,
        };
        out += &part[1..];
    }
    out
}

/// `ty` with `t` for `T`.
fn with(ty: &str, t: &str) -> String {
    let words = ty.split_inclusive(|c: char| !c.is_alphanumeric());
    words
        .map(|w| match w.strip_prefix('T') {
            Some(rest) if rest.chars().all(|c| !c.is_alphanumeric()) => format!("{t}{rest}"),
            _ => w.to_string(),
        })
        .collect()
}

/// The bodies of the labels that call `c`, with `T` for its type parameter.
fn bodies(c: &Callable, t: &str) -> Vec<String> {
    let me = c.me.iter().map(|ty| (with(ty, t), false));
    let types: Vec<(String, bool)> = me
        .chain(c.params.iter().map(|(ty, m)| (with(ty, t), *m)))
        .collect();
    let mut out = BTreeSet::new();
    for long in [false, true] {
        let given: Vec<Vec<String>> = types.iter().map(|(t, _)| samples(t, long)).collect();
        for ((ty, _), s) in types.iter().zip(&given) {
            assert!(!s.is_empty(), "{}: samples に {ty} の値を足す", c.path);
        }
        // Each of the samples of one type, with the first ones of the others
        for turn in 0..given.iter().map(Vec::len).max().unwrap_or(1) {
            let mut body = String::new();
            let mut args = vec![];
            for (i, ((ty, by_ref), s)) in types.iter().zip(&given).enumerate() {
                let name = if i == 0 && c.me.is_some() {
                    "me".to_string()
                } else {
                    args.push(format!("{}p{i}", if *by_ref { "&mut " } else { "" }));
                    format!("p{i}")
                };
                body += &format!("    let mut {name}: {ty} = {}\n", s[turn % s.len()]);
            }
            body += &format!("    CALL{}({})\n", c.path, args.join(", "));
            // The long ones take time to make
            let places = if long { 0 } else { body.matches('#').count() };
            out.insert(numbered(&body, |_| SMALL));
            for huge in HUGE.iter().take(if long { 1 } else { HUGE.len() }) {
                out.insert(numbered(&body, |_| *huge));
                for k in 0..places {
                    out.insert(numbered(&body, |at| if at == k { *huge } else { SMALL }));
                    out.insert(numbered(&body, |at| if at == k { SMALL } else { *huge }));
                }
            }
        }
    }
    out.into_iter()
        .map(|b| b.replace("LONG", &LONG.to_string()))
        .collect()
}

/// The programs that call `c`: a label for each set of arguments, for each type parameter that fits.
fn programs(reg: &Registry, c: &Callable) -> Vec<(Program, Vec<String>)> {
    let types: &[&str] = match c.generic {
        true => &["float", "fixed", "int", "str"],
        false => &["()"],
    };
    let uses: String = (reg.packages())
        .map(|p| format!("use std::{}\n", p.name))
        .chain([HELPERS.to_string()])
        .collect();
    let mut out = vec![];
    for t in types {
        if c.me.iter().chain(c.params.iter().map(|p| &p.0)).any(|ty| {
            // No samples of these: the ones with `float` go through the same code
            ty.contains("tween::T") && *t != "float"
        }) {
            continue;
        }
        let bodies = bodies(c, t);
        // With a value, without one, and as an effect
        let set = format!("let _r: {} = ", with(&c.to, t));
        let compiled = [&*set, "", "@"].iter().find_map(|call| {
            let labels = |bodies: &[String]| {
                let label = |(i, b): (usize, &String)| {
                    format!("label l{i} {{\n{}    end\n}}\n", b.replace("CALL", call))
                };
                uses.clone() + &bodies.iter().enumerate().map(label).collect::<String>()
            };
            let compile = |src: &str| {
                yomi_core::compile(&[Source::core("main", src)], reg, &Default::default())
            };
            compile(&labels(&bodies[..1])).ok()?;
            let all = labels(&bodies);
            Some(
                compile(&all)
                    .unwrap_or_else(|e| panic!("{}: {e:?}", c.path))
                    .0,
            )
        });
        out.extend(compiled.map(|p| (p, bodies)));
    }
    out
}

#[test]
fn every_package_function_ends_soon_with_extreme_arguments() {
    let reg = registry();
    let callables: Vec<Callable> = commands(&reg).into_iter().chain(functions()).collect();
    assert!(callables.len() > 250, "{}", callables.len());
    let total = callables.len();
    // The threads are not joined: a call that does not end is reported, and the process ends with the test
    let shared: &'static _ = Box::leak(Box::new((reg, callables, AtomicUsize::new(0))));
    let threads = 4;
    let (tx, rx) = mpsc::channel::<(usize, Option<String>)>();
    for id in 0..threads {
        let tx = tx.clone();
        let work = move || {
            let (reg, callables, next) = shared;
            while let Some(c) = callables.get(next.fetch_add(1, Relaxed)) {
                let programs = programs(reg, c);
                let mut wrong = programs.is_empty().then(|| format!("{}: 呼べない", c.path));
                for (program, bodies) in &programs {
                    for (i, body) in bodies.iter().enumerate() {
                        tx.send((id, Some(format!("{}\n{body}", c.path)))).unwrap();
                        let cfg = VmConfig::default()
                            .start(&format!("main::l{i}"))
                            .max_cost_per_run(Some(LIMIT));
                        let start = Instant::now();
                        let _ = Vm::new(program, reg, cfg).unwrap().run();
                        if start.elapsed() > LONGEST {
                            wrong.get_or_insert(format!("{:?}\n{body}", start.elapsed()));
                        }
                    }
                }
                tx.send((id, None)).unwrap();
                if let Some(wrong) = wrong {
                    // Given to the test by the name of a thread that does not exist
                    tx.send((usize::MAX, Some(wrong))).unwrap();
                }
            }
        };
        // Builds without optimization use many times more stack (`SECURITY.md`)
        let builder = std::thread::Builder::new().stack_size(16 << 20);
        builder.spawn(work).unwrap();
    }
    drop(tx);
    let mut wrong = vec![];
    let mut done = 0;
    let mut running: Vec<Option<(Instant, String)>> = vec![None; threads];
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok((usize::MAX, w)) => wrong.extend(w),
            Ok((id, call)) => {
                done += usize::from(call.is_none());
                running[id] = call.map(|c| (Instant::now(), c));
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        for (since, call) in running.iter().flatten() {
            assert!(
                since.elapsed() < 4 * LONGEST,
                "終わらない: {call}\n{wrong:#?}"
            );
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(done, total);
}
