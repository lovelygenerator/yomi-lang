//! `&mut` at the head of `for`, `if let`, `while let` and `match`: the same as copying the value out, changing the copy and
//! storing it back

use super::*;

const TYPES: &str = "enum Kind { A(int), B { x: int, y: (int, int) }, C }
struct Cell { n: int, tag: Option<int>, kids: list<int>, kind: Kind }
trait Grow { fn grow(&mut self, k: int) }
impl Grow for Cell { fn grow(&mut self, k: int) { self.n += k; self.kids.push(self.n % 7) } }
fn bump(n: &mut int, k: int) { n = (n * 3 + k) % 1000 }
const fn cell(n: int) -> Cell {
  Cell { n: n, tag: if n % 2 == 0 { Some(n) } else { None }, kids: [n, n + 1], kind: match n % 3 { 0 => Kind::A(n), 1 => Kind::B { x: n, y: (1, n) }, _ => Kind::C } }
}
save var cells: list<Cell> = [cell(1), cell(2), cell(3)]
save var pairs: map<str, int> = map { \"a\": 1, \"b\": 2, \"c\": 3 }
save var opt: Option<int> = Some(3)
";

#[derive(Clone, Copy, PartialEq)]
enum Place {
    Int,
    Cell,
}

/// A head whose body is being written.
struct Open {
    /// How the copying script stores the names back.
    store: String,
    /// Whether it is a loop (`break` and `continue` leave the heads down to it).
    is_loop: bool,
}

/// The same statements in the two forms: with `&mut` heads, and with copies.
struct Pair<'r> {
    rng: &'r mut Rng,
    heads: String,
    copies: String,
    open: Vec<Open>,
    next: usize,
}

impl Pair<'_> {
    fn both(&mut self, s: &str) {
        self.heads.push_str(s);
        self.copies.push_str(s);
    }

    fn name(&mut self) -> String {
        self.next += 1;
        format!("v{}", self.next)
    }

    /// Writes one head and its body. `copy` is the copying form of the head line (with its first line of the body).
    fn head(
        &mut self,
        (head, copy, store): (String, String, String),
        is_loop: bool,
        body: impl FnOnce(&mut Self),
    ) {
        self.heads.push_str(&head);
        self.copies.push_str(&copy);
        self.open.push(Open { store, is_loop });
        body(self);
        let store = self.open.pop().unwrap().store;
        self.copies.push_str(&store);
        self.both("}\n");
    }

    /// Leaves the innermost loop when the condition holds (the copies are stored first, the innermost first).
    fn leave(&mut self, cond: &str) {
        let Some(at) = self.open.iter().rposition(|o| o.is_loop) else {
            return;
        };
        let word = *self.rng.pick(&["continue", "break"]);
        self.both(&format!("if {cond} {{\n"));
        let stores: Vec<&str> = self.open[at..]
            .iter()
            .rev()
            .map(|o| o.store.as_str())
            .collect();
        self.copies.push_str(&stores.concat());
        self.both(&format!("{word}\n}}\n"));
    }

    fn int_op(&mut self, p: &str) {
        let k = self.rng.range(1, 9);
        match self.rng.below(6) {
            0 => self.both(&format!("{p} += {k}\n")),
            1 => self.both(&format!("{p} = ({p} * 2 - {k}) % 1000\n")),
            2 => self.both(&format!("@bump(&mut {p}, {k})\n")),
            3 => self.both(&format!("total += {p}\n")),
            4 => self.leave(&format!("{p} % 4 == {}", k % 4)),
            _ => self.both(&format!("if {p} > {k} {{\n{p} -= total % 5\n}}\n")),
        }
    }

    fn body(&mut self, p: &str, place: Place, depth: usize) {
        for _ in 0..1 + self.rng.below(3) {
            match place {
                Place::Int => self.int_op(p),
                Place::Cell => self.cell_op(p, depth),
            }
        }
    }

    /// The body of a head inside the cell `p`: the bound names, and at times another field of the same cell.
    fn inner(&mut self, names: &[String], p: &str, depth: usize) {
        for n in names {
            self.body(n, Place::Int, depth);
        }
        if self.rng.chance(1, 3) {
            self.int_op(&format!("{p}.n"));
            self.body(&names[0], Place::Int, depth);
        }
    }

    fn cell_op(&mut self, p: &str, depth: usize) {
        let choice = self.rng.below(if depth == 0 { 5 } else { 10 });
        let (v, w) = (self.name(), self.name());
        match choice {
            0 | 1 => self.int_op(&format!("{p}.n")),
            2 => self.both(&format!("@{p}.grow({})\n", self.next % 5)),
            3 => self.both(&format!("{p}.kids.push(total % 9)\n{p}.kids.truncate(5)\n")),
            4 => self.both(&format!("{p} = cell(({p}.n + total % 7).abs() % 50)\n")),
            5 | 6 => self.head(
                (
                    format!("if let Some({v}) = &mut {p}.tag {{\n"),
                    format!("if let Some(mut {v}) = {p}.tag {{\n"),
                    format!("{p}.tag = Some({v})\n"),
                ),
                false,
                |g| g.inner(&[v], p, depth - 1),
            ),
            7 | 8 => {
                let indexed = self.rng.chance(1, 2);
                let vars = if indexed {
                    format!("{w}, {v}")
                } else {
                    v.clone()
                };
                self.head(
                    (
                        format!("for {vars} in &mut {p}.kids {{\n"),
                        format!("for {w} in 0..{p}.kids.len() {{\nlet mut {v} = {p}.kids[{w}]\n"),
                        format!("{p}.kids[{w}] = {v}\n"),
                    ),
                    true,
                    |g| {
                        if indexed {
                            g.both(&format!("{v} += {w}\n"));
                        }
                        g.inner(&[v], p, depth - 1);
                    },
                );
            }
            _ => self.kind_match(p, (v, w), depth),
        }
    }

    /// `match` on the `kind` of a cell. An arm can end by putting another variant in.
    fn kind_match(&mut self, p: &str, (v, w): (String, String), depth: usize) {
        self.heads.push_str(&format!("match &mut {p}.kind {{\n"));
        self.copies.push_str(&format!("match {p}.kind {{\n"));
        let z = self.name();
        let k = self.rng.range(0, 9);
        self.head(
            (
                format!("Kind::A({z}) => {{\n"),
                format!("Kind::A(mut {z}) => {{\n"),
                format!("{p}.kind = Kind::A({z})\n"),
            ),
            false,
            |g| g.inner(&[z], p, depth - 1),
        );
        let store = format!("{p}.kind = Kind::B {{ x: {v}, y: ({w}, {w}o) }}\n");
        self.head(
            (
                format!("Kind::B {{ x: {v}, y: ({w}, {w}o) }} => {{\n"),
                format!("Kind::B {{ x: mut {v}, y: (mut {w}, mut {w}o) }} => {{\n"),
                store.clone(),
            ),
            false,
            |g| {
                g.inner(&[v.clone(), w.clone(), format!("{w}o")], p, depth - 1);
                if g.rng.chance(1, 2) {
                    let next = format!("if {v} > {k} {{\n{p}.kind = Kind::C\n}}\n");
                    g.copies.push_str(&store);
                    g.both(&next);
                    // Already stored, and the names are not used any more
                    g.open.last_mut().unwrap().store.clear();
                }
            },
        );
        self.both(&format!("Kind::C => {{\n{p}.kind = Kind::A({k})\n}}\n}}\n"));
    }

    /// A head at the top: over the cells `xs`, the map or the `Option`.
    fn top(&mut self, xs: &str, globals: bool) {
        let (v, w) = (self.name(), self.name());
        match self.rng.below(if globals { 7 } else { 4 }) {
            0..=2 => self.head(
                (
                    format!("for {v} in &mut {xs} {{\n"),
                    format!("for {w} in 0..{xs}.len() {{\nlet mut {v} = {xs}[{w}]\n"),
                    format!("{xs}[{w}] = {v}\n"),
                ),
                true,
                |g| g.body(&v, Place::Cell, 2),
            ),
            3 => self.head(
                (
                    format!("if let [{v}, .., {w}] = &mut {xs} {{\n"),
                    format!("if let [mut {v}, .., mut {w}] = {xs} {{\n"),
                    format!("{xs}[0] = {v}\n{xs}[-1 + {xs}.len()] = {w}\n"),
                ),
                false,
                |g| {
                    g.body(&v, Place::Cell, 1);
                    g.body(&w, Place::Cell, 1);
                },
            ),
            4 | 5 => self.head(
                (
                    format!("for ({w}, {v}) in &mut pairs {{\n"),
                    format!("for {w} in pairs.keys() {{\nlet mut {v} = pairs[{w}]\n"),
                    format!("pairs[{w}] = {v}\n"),
                ),
                true,
                |g| {
                    g.both(&format!("if {w} == \"b\" {{\n{v} += 1\n}}\n"));
                    g.body(&v, Place::Int, 1);
                },
            ),
            _ => {
                // Counts down, so the loop ends
                self.heads
                    .push_str(&format!("while let Some({v}) = &mut opt {{\n{v} -= 1\n"));
                self.copies
                    .push_str(&format!("while let Some(mut {v}) = opt {{\n{v} -= 1\n"));
                self.copies.push_str(&format!("opt = Some({v})\n"));
                self.both(&format!(
                    "total += {v}\nif {v} <= 0 {{\nopt = None\n}}\n}}\nopt = Some(total.abs() % 5)\n"
                ));
            }
        }
    }
}

/// The two scripts, with the heads in a `fn` with a `&mut` parameter, in a lambda and in a label.
pub(super) fn gen_pair(rng: &mut Rng) -> (String, String) {
    let mut g = Pair {
        rng,
        heads: String::new(),
        copies: String::new(),
        open: Vec::new(),
        next: 0,
    };
    g.both(TYPES);
    let fns = 1 + g.rng.below(2);
    for i in 0..fns {
        g.both(&format!(
            "fn work{i}(xs: &mut list<Cell>, start: int) -> int {{\nlet mut total = start\n"
        ));
        for _ in 0..1 + g.rng.below(2) {
            g.top("xs", false);
        }
        g.both("total % 1000\n}\n");
    }
    g.both("label start {\nlet mut total = 1\nlet mut mine = cells\n");
    let steps = 3 + g.rng.below(4);
    for i in 0..steps {
        match g.rng.below(5) {
            0 => {
                let f = g.rng.below(fns);
                let xs = *g.rng.pick(&["mine", "cells"]);
                g.both(&format!("total = work{f}(&mut {xs}, total)\n"));
            }
            1 => {
                g.both(&format!(
                    "let f{i} = |xs: &mut list<Cell>, start: int| -> int {{\nlet mut total = start\n"
                ));
                g.top("xs", false);
                g.both(&format!(
                    "total % 1000\n}}\ntotal = f{i}(&mut mine, total)\n"
                ));
            }
            2 => g.top("mine", true),
            _ => g.top("cells", true),
        }
        g.both("total = total % 1000\n");
        g.both(&format!(
            "@ui::say(\"${{total}} ${{cells}} ${{mine}} ${{pairs}} ${{opt}}\") #m{i}\n"
        ));
    }
    g.both("end\n}\n");
    (g.heads, g.copies)
}

#[test]
fn mut_heads_give_the_same_as_copying_out_and_storing_back() {
    let reg = registry();
    let (mut loops, mut arms, mut left) = (0, 0, 0);
    for case in 0..case_count() {
        let seed = base_seed() + 0x7000 + case as u64;
        let (heads, copies) = gen_pair(&mut Rng::new(seed));
        let (a, b) = (compile_ok(&heads, &reg), compile_ok(&copies, &reg));
        let (a, b) = (trace_of(&a, &reg, 200), trace_of(&b, &reg, 200));
        assert_eq!(a, b, "seed={seed}\n{heads}\n--- 写しの形\n{copies}");
        assert_eq!(a.last(), Some(&Ok(Yield::End)), "seed={seed}\n{heads}");
        loops += heads.contains("in &mut v") as usize;
        arms += heads.contains("match &mut") as usize;
        left += (heads.contains("continue\n") || heads.contains("break\n")) as usize;
    }
    let n = case_count();
    assert!(
        loops * 5 >= n && arms * 5 >= n && left * 5 >= n,
        "{loops} {arms} {left} / {n}"
    );
}

#[test]
fn scripts_with_mut_heads_continue_identically_after_save_and_restore() {
    let reg = registry();
    for case in 0..case_count() {
        let seed = base_seed() + 0x7000 + case as u64;
        let (src, _) = gen_pair(&mut Rng::new(seed));
        let prog = compile_ok(&src, &reg);
        let what = format!("mut heads seed={seed}");
        if let Err(p) = catch_unwind(AssertUnwindSafe(|| check_save_restore(&prog, &reg, &what))) {
            eprintln!("--- 失敗した台本（{what}）\n{src}");
            std::panic::resume_unwind(p);
        }
    }
}
