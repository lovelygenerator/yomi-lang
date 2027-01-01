//! Words that are not reserved: words with a meaning at one position only, built-in names, and `import`
//! (`spec/language/01-lexical.md`, 1.5).

use yomi_core::{CompileOptions, DiagCode, Registry, Severity, Source};

/// The codes of the errors and of the warnings.
fn codes(src: &str) -> (Vec<DiagCode>, Vec<DiagCode>) {
    let reg = Registry::new();
    let all = match yomi_core::compile(
        &[Source::core("main", src)],
        &reg,
        &CompileOptions::default(),
    ) {
        Ok((_, warnings)) => warnings,
        Err(d) => d,
    };
    let of = |s: Severity| {
        all.iter()
            .filter(|d| d.severity == s)
            .map(|d| d.code)
            .collect()
    };
    (of(Severity::Error), of(Severity::Warning))
}

fn no_errors(src: &str) {
    let (errors, _) = codes(src);
    assert!(errors.is_empty(), "{errors:?}\n{src}");
}

// @spec: keyword.ctx.const keyword.ctx.each keyword.ctx.infix keyword.ctx.join-recv keyword.ctx.map keyword.ctx.output keyword.ctx.std keyword.ctx.where keyword.ctx.yields keyword.ctx.constraint-traits
#[test]
fn words_with_a_meaning_at_one_position_are_names_elsewhere() {
    // Each word at its own position
    no_errors(concat!(
        "const LIMIT: int = 3\n",
        "struct Vec2 { x: int }\n",
        "impl Add for Vec2 {\n",
        "    type Output = Vec2\n",
        "    fn add(self, rhs: Vec2) -> Vec2 {\n",
        "        return Vec2 { x: self.x + rhs.x }\n",
        "    }\n",
        "}\n",
        "infix fn join(a: int, b: int) -> int {\n",
        "    return a + b\n",
        "}\n",
        "fn same<T>(a: T, b: T) -> bool where T: Eq {\n",
        "    return a == b\n",
        "}\n",
        "label count(n: int) yields(int) {\n",
        "    yield(n)\n",
        "}\n",
        "label start {\n",
        "    let table = map { \"a\": LIMIT }\n",
        "    let both = 1 join 2\n",
        "    let equal = same(both, table.len())\n",
        "    call count(1) { n =>\n",
        "        let seen = n\n",
        "    }\n",
        "    end\n",
        "}\n",
    ));
    // `std` is the head of the paths of the standard packages, so no module takes the name
    let named_std = yomi_core::compile(
        &[
            Source::core("main", "label start {\n    end\n}\n"),
            Source::core("std", "pub fn one() -> int {\n    return 1\n}\n"),
        ],
        &Registry::new(),
        &CompileOptions::default(),
    );
    let errors = named_std.unwrap_err();
    assert_eq!(
        errors.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(),
        ["invalid_module_name"]
    );
    // The same words as the names of variables, fns and fields
    let (errors, warnings) = codes(concat!(
        "struct Words { each: int, where: int, yields: int, Output: int, Eq: int }\n",
        "fn std() -> int {\n",
        "    return 1\n",
        "}\n",
        "fn total(w: Words) -> int {\n",
        "    let const = w.each\n",
        "    let each = w.where\n",
        "    let infix = w.yields\n",
        "    let where = w.Output\n",
        "    let yields = w.Eq\n",
        "    let join = std()\n",
        "    let recv = 7\n",
        "    let map = 8\n",
        "    let Output = 9\n",
        "    let Ord = 10\n",
        "    if map > 1 {\n",
        "        return const + each + infix + where + yields + join + recv + map + Output + Ord\n",
        "    }\n",
        "    return 0\n",
        "}\n",
    ));
    assert!(
        errors.is_empty() && warnings.is_empty(),
        "{errors:?} {warnings:?}"
    );
}

// @spec: keyword.builtin.types keyword.builtin.operator-traits keyword.builtin.functions
#[test]
fn built_in_names_can_be_declared_as_names() {
    let (errors, warnings) = codes(concat!(
        "struct Sheet { int: int, list: int, Add: int, random: int }\n",
        "fn str() -> int {\n",
        "    return 1\n",
        "}\n",
        "fn Neg() -> int {\n",
        "    return 2\n",
        "}\n",
        "fn total(s: Sheet) -> int {\n",
        "    let int = s.int\n",
        "    let Option = s.list\n",
        "    let Vec = s.Add\n",
        "    let Mul = s.random\n",
        "    return int + Option + Vec + Mul + str() + Neg()\n",
        "}\n",
    ));
    assert!(
        errors.is_empty() && warnings.is_empty(),
        "{errors:?} {warnings:?}"
    );
    // A built-in function can be hidden too, with a warning
    let (errors, warnings) = codes(concat!(
        "fn range() -> int {\n",
        "    return 1\n",
        "}\n",
        "fn total() -> int {\n",
        "    let random = 1\n",
        "    let visited = 2\n",
        "    let to_int = 3\n",
        "    let collect = 4\n",
        "    let channel = 5\n",
        "    return random + visited + to_int + collect + channel + range()\n",
        "}\n",
    ));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(warnings, [DiagCode::ShadowedBuiltin; 6]);
}

// @spec: keyword.loop keyword.yield keyword.mut
#[test]
fn loop_yield_and_mut_are_reserved() {
    no_errors(concat!(
        "fn bump(n: &mut int) {\n",
        "    n += 1\n",
        "}\n",
        "label each_one() yields(int) {\n",
        "    yield(1)\n",
        "}\n",
        "label start {\n",
        "    let mut n = 0\n",
        "    loop {\n",
        "        bump(&mut n)\n",
        "        if n > 2 {\n",
        "            break\n",
        "        }\n",
        "    }\n",
        "    end\n",
        "}\n",
    ));
    for word in ["loop", "yield", "mut"] {
        let (errors, _) = codes(&format!("fn f() {{\n    let {word} = 1\n}}\n"));
        assert!(
            errors.contains(&DiagCode::UnexpectedToken),
            "{word}: {errors:?}"
        );
    }
}

// @spec: keyword.import-not-reserved
#[test]
fn import_is_a_name_except_at_the_start_of_a_top_level_line() {
    let (errors, _) = codes("import other\nfn f() {}\n");
    assert!(errors.contains(&DiagCode::LegacyImport), "{errors:?}");
    no_errors("fn f() -> int {\n    let import = 1\n    return import\n}\n");
}
