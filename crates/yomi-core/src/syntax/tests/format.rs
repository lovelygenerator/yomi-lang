//! The formatter

use crate::prelude::*;

use crate::format::format_module;
use crate::syntax::parser::{IdentMap, scan_identities};

fn fmt(src: &str) -> String {
    let mut idents = IdentMap::default();
    idents.insert("m".to_string(), scan_identities(src));
    match format_module(src, "m", &idents, false, None) {
        Ok(t) => t,
        Err(e) => panic!("{e:?}"),
    }
}

// @spec: fmt.indent.width fmt.indent.depth fmt.indent.trailing-space fmt.blank-lines fmt.comment-lines
#[test]
fn indentation_spacing_and_blank_lines_are_normalized() {
    let src = "save var  n:int=0\n\n\nlabel start{\n\n  n+=1\n\tif n<3{\n  jump   start\n   }else{\n end\n}\n\n}\n";
    let want = "save var n: int = 0\n\nlabel start {\n    n += 1\n    if n < 3 {\n        jump start\n    } else {\n        end\n    }\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

// @spec: fmt.stmt.shapes fmt.line-kinds
#[test]
fn every_kind_of_line_is_written_in_the_standard_form() {
    let src = r#"use a::{b,c}
use   x as y
identity 案内人 = "案内人"
struct Item { id:str,count:int }
struct Big {
  id: str,   // the id
  // note
  count_long:  int,
  tags:list<str>
}
enum Mood { Happy, Sad(str,int) }
save var items: list<str> = ["a" ,"b"]
label start(n:int=1,m:str)->int{
  let x:int=n+(1*2) // trailing   
  案内人「こんにちは」   #a1
  案内人「二行
    目です   
    ここまで」 #a2
  おはよう #a3
  @flow::wait( 1.5 )   #pause
  let r = @input::text("名前","",8)   #name
  items.push( "c" )
  xs[0].f = 3
  call other(1,2)
  match x {
    1=>{ jump a }
    2 => end,
    _ => {
      jump b
    },
  }
  choice {
    「はい」 #yes => { jump accept ; end }
    「いいえ、断る」 if brave #no => { jump refuse }
    「ああ」 once #oo => jump x
  }
  items.each { it =>
    items.push(it)
  }
  for i , v in items{
    end
  }
  while n<3 {
    n+=1
  }
}
"#;
    let want = r#"use a::{b, c}
use x as y
identity 案内人 = "案内人"
struct Item { id: str, count: int }
struct Big {
    id:         str,  // the id
    // note
    count_long: int,
    tags:       list<str>,
}
enum Mood { Happy, Sad(str, int) }
save var items: list<str> = ["a", "b"]
label start(n: int = 1, m: str) -> int {
    let x: int = n + 1 * 2  // trailing
    案内人「こんにちは」 #a1
    案内人「二行
        目です   
        ここまで」 #a2
    おはよう #a3
    @flow::wait(1.5) #pause
    let r = @input::text("名前", "", 8) #name
    items.push("c")
    xs[0].f = 3
    call other(1, 2)
    match x {
        1 => { jump a }
        2 => end
        _ => {
            jump b
        }
    }
    choice {
        「はい」 #yes                 => { jump accept; end }
        「いいえ、断る」 if brave #no => { jump refuse }
        「ああ」 once #oo             => jump x
    }
    items.each { it =>
        items.push(it)
    }
    for i, v in items {
        end
    }
    while n < 3 {
        n += 1
    }
}
"#;
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

// @spec: fmt.multi.open fmt.multi.elements fmt.multi.close fmt.multi.nested
#[test]
fn multi_line_expressions_are_laid_out_one_element_per_line() {
    let src = "struct P { x: int, y: int }\nlabel start {\n    let p = P {x:1,\n  y:  2 }   // pos\n    let xs = [1,\n 2, // two\n    3\n    ]\n    let m = map { \"a\":1,\n \"bb\": 2 }\n    @log(\n  \"a\", foo(1,\n 2))\n}\n";
    let want = "struct P { x: int, y: int }\nlabel start {\n    let p = P {\n        x: 1,\n        y: 2,  // pos\n    }\n    let xs = [\n        1,\n        2,  // two\n        3,\n    ]\n    let m = map {\n        \"a\":  1,\n        \"bb\": 2,\n    }\n    @log(\n        \"a\",\n        foo(\n            1,\n            2,\n        ),\n    )\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

// @spec: fmt.unchanged
#[test]
fn format_source_keeps_bom_and_crlf() {
    let src = "\u{feff}label start {\r\n  end\r\n}\r\n";
    let got = format_source_of(&[("m", src)], "m").unwrap();
    assert_eq!(got, "\u{feff}label start {\r\n    end\r\n}\r\n");
}

// @spec: fmt.no-syntax-errors
#[test]
fn format_source_reports_syntax_errors() {
    let src = "label start {\n    let x = (1 +\n}\n";
    assert!(matches!(
        format_source_of(&[("m", src)], "m"),
        Err(crate::format::FormatError::Syntax(_))
    ));
}

// @spec: fmt.migrations.file
#[test]
fn format_source_formats_the_migrations_module() {
    let src = "min_save_version   2\nmigrate 2 {\n  rename   v1::main::old->main::new\n rename  fn v1::main::heal->main::Pen::heal // e\n   rename label  v1::main::a->b::c\n convert v1::main::a:int->main::b:float = |x|to_float(x) // c\n   drop  v1::main::z\n convert v1::main::q:int->main::r:int =\n   |n| n+1 // d\n}\n";
    let want = "min_save_version 2\nmigrate 2 {\n    rename v1::main::old -> main::new\n    rename fn v1::main::heal -> main::Pen::heal  // e\n    rename label v1::main::a -> b::c\n    convert v1::main::a: int -> main::b: float = |x| to_float(x)  // c\n    drop v1::main::z\n    // d\n    convert v1::main::q: int -> main::r: int =\n        |n| n + 1\n}\n";
    let got = format_source_of(&[("migrations", src)], "migrations").unwrap();
    assert_eq!(got, want);
    assert_eq!(
        format_source_of(&[("migrations", want)], "migrations").unwrap(),
        want
    );
}

// @spec: fmt.multi.comments
#[test]
fn comments_in_multi_line_expressions_are_kept() {
    let src = "label start {\n    let xs = [ // open\n        // before one\n        1,\n        2, // two\n    ]\n}\n";
    let got = fmt(src);
    assert!(got.contains("// open") && got.contains("// before one") && got.contains("// two"));
    assert_eq!(fmt(&got), got);
}

#[test]
fn if_let_and_let_else_are_written_in_the_standard_form() {
    let src = "fn f(a:Option<int>)->int{\n let   Some(x)=a   else{\n  return 0\n }\n if let Some( y )=a{\n  return y\n }else if let None=a{\n  return 1\n }\n return x\n}\n";
    let want = "fn f(a: Option<int>) -> int {\n    let Some(x) = a else {\n        return 0\n    }\n    if let Some(y) = a {\n        return y\n    } else if let None = a {\n        return 1\n    }\n    return x\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

// @spec: fmt.value-block.one-line.fits fmt.value-block.one-line-shape
#[test]
fn if_and_match_expressions_fold_when_they_fit() {
    let src = "label start {\n    let a = if true {\n        1\n    } else {\n      2\n    }\n    let m = match a {\n        1 => {\n            \"one\"\n        }\n        _ => \"many\",\n    }\n    end\n}\n";
    let want = "label start {\n    let a = if true { 1 } else { 2 }\n    let m = match a { 1 => \"one\", _ => \"many\" }\n    end\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

// @spec: fmt.value-block.break-outer-first fmt.value-block.multi-line-if fmt.value-block.multi-line-match
#[test]
fn if_and_match_expressions_open_when_they_do_not_fit() {
    let long = "x".repeat(60);
    let src = format!(
        "label start {{\n    let a = if true {{ \"{long}\" }} else {{ \"{long}\" }}\n    let m = match a {{ \"a\" => {{ let n = 1; n }}, _ => 0 }}\n    @f(1, match m {{ 1 => \"{long}\", _ => \"{long}\" }})\n    end\n}}\n"
    );
    let want = format!(
        "label start {{\n    let a = if true {{\n        \"{long}\"\n    }} else {{\n        \"{long}\"\n    }}\n    let m = match a {{ \"a\" => {{ let n = 1; n }}, _ => 0 }}\n    @f(1, match m {{\n        1 => \"{long}\",\n        _ => \"{long}\",\n    }})\n    end\n}}\n"
    );
    assert_eq!(fmt(&src), want);
    assert_eq!(fmt(&want), want);
}

// @spec: fmt.value-block.one-line.statements fmt.value-block.one-line.no-comments
#[test]
fn value_blocks_with_statements_or_comments_stay_open() {
    let src = "fn f(n: int) -> int {\n    return match n {\n        // first\n        0 => 1,  // zero\n        _ => {\n          let k = n\n          k+1\n        }\n    }\n}\nlabel start {\n    let t = 0\n    let v = if t > 0 {\n        t += 1\n        t\n    } else { 0 }\n    end\n}\n";
    let want = "fn f(n: int) -> int {\n    return match n {\n        // first\n        0 => 1,  // zero\n        _ => { let k = n; k + 1 },\n    }\n}\nlabel start {\n    let t = 0\n    let v = if t > 0 {\n        t += 1\n        t\n    } else {\n        0\n    }\n    end\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn string_patterns_keep_their_escapes() {
    let src = "fn f(s: str) -> int {\n    match s {\n        \"a\\\"b\" => {\n            return 1\n        }\n        _ => {\n            return 0\n        }\n    }\n}\n";
    assert_eq!(fmt(src), src);
}

#[test]
fn comments_in_multi_line_initial_values_are_kept() {
    let src = "save var items: list<str> = [\n    \"a\", // first\n    \"b\",\n]\n";
    let want = "save var items: list<str> = [\n    \"a\",  // first\n    \"b\",\n]\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

// @spec: fmt.stmt.meaning-parens
#[test]
fn needed_parentheses_and_nested_choices_are_kept() {
    let src = "struct P { x: int }\nlabel start {\n    let j = (@game::roll(1))\n    if (P { x: 1 }).x != 2 {\n        end\n    }\n    choice {\n        「a」 => choice {\n            「b」 => end\n        }\n    }\n    end\n}\n";
    assert_eq!(fmt(src), src);
}

// @spec: fmt.block-arg.no-parens
#[test]
fn block_arguments_without_parentheses_keep_their_form() {
    let src = r#"label start {
    let s = shapes::scene {
        rect( 1 )
        row {
              rect(3)
        }
    }
    let xs = [1, 2].map {x=>x*2}
    let two = wrap { 1 ; 2 }
    let p = P {x,y}
    let q = P {
        x
        y
    }
    @draw {
        rect(1)
    }
}
"#;
    let want = r#"label start {
    let s = shapes::scene {
        rect(1)
        row { rect(3) }
    }
    let xs = [1, 2].map { x => x * 2 }
    let two = wrap {
        1
        2
    }
    let p = P { x, y }
    let q = P {
        x
        y
    }
    @draw { rect(1) }
}
"#;
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

// @spec: fmt.block-arg.by-params fmt.block-arg.multi-line
#[test]
fn block_arguments_are_laid_out_by_their_items() {
    let src = r#"label start {
    let s = shapes::group("g") {
        rect( 1 )
        // a comment
        rect(2)   // tail
        shapes::group("inner") {
              rect(3)
        }
        for k in range(0,2) {
            rect(k)
        }
    }
    let xs = [1, 2].map() {x=>x*2}
    let two = shapes::group("g") { rect(1) ; rect(2) }
    let one = shapes::group("g") {   rect(1)   }
    let u = [3].fold(0) {   acc,x   =>
        let y=acc+x
        y
    }
    if (shapes::group("x") {   rect(1) }).size > 0 {
        @draw() {
            rect(1)
        }
    }
}
"#;
    let want = r#"label start {
    let s = shapes::group("g") {
        rect(1)
        // a comment
        rect(2)  // tail
        shapes::group("inner") { rect(3) }
        for k in range(0, 2) {
            rect(k)
        }
    }
    let xs = [1, 2].map() { x => x * 2 }
    let two = shapes::group("g") {
        rect(1)
        rect(2)
    }
    let one = shapes::group("g") { rect(1) }
    let u = [3].fold(0) { acc, x => let y = acc + x; y }
    if (shapes::group("x") { rect(1) }).size > 0 {
        @draw() { rect(1) }
    }
}
"#;
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

/// [`crate::format::format_source`] with the modules as scripts (the one named `migrations` as the save migration file).
fn format_source_of(
    modules: &[(&str, &str)],
    name: &str,
) -> Result<String, crate::format::FormatError> {
    let sources: Vec<crate::Source<'_>> = modules
        .iter()
        .map(|(m, s)| match *m {
            "migrations" => crate::Source::new(crate::SourceKind::Migrations, *m, s),
            _ => crate::Source::script(*m, s),
        })
        .collect();
    crate::format::format_source(&sources, name)
}

#[test]
fn tuples_and_their_destructuring_are_written_in_the_standard_form() {
    let src = "save var best:(int,str)=(0,\"\")\n\nlabel start {\n  let (a,(b,_))=(1,(2,3))\n  for i,(x,_) in [(1,2)] {\n    best.0=i+x\n  }\n  let f=[(1,2)].map(|(u,v)| u+v)\n  let q=match best {\n    (1,_) => 1\n    _ => 2\n  }\n  end\n}\n";
    let want = "save var best: (int, str) = (0, \"\")\n\nlabel start {\n    let (a, (b, _)) = (1, (2, 3))\n    for i, (x, _) in [(1, 2)] {\n        best.0 = i + x\n    }\n    let f = [(1, 2)].map(|(u, v)| u + v)\n    let q = match best { (1, _) => 1, _ => 2 }\n    end\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn operator_trait_impls_keep_the_right_hand_side_and_output() {
    let src = "struct V { x: float }\nimpl Mul< float >for V{\n  type Output=V\n  fn mul(self,rhs:float)->V{\n    return V { x: self.x * rhs }\n  }\n}\n";
    let want = "struct V { x: float }\nimpl Mul<float> for V {\n    type Output = V\n    fn mul(self, rhs: float) -> V {\n        return V { x: self.x * rhs }\n    }\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn infix_fns_infix_calls_and_unary_plus_are_written_in_the_standard_form() {
    let src = "pub   infix fn times(a:int,b:int)->int{\n  return a*b\n}\nlabel start {\n  let x=1+2   times 3>+4\n}\n";
    let want = "pub infix fn times(a: int, b: int) -> int {\n    return a * b\n}\nlabel start {\n    let x = 1 + 2 times 3 > +4\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn const_fns_are_written_in_the_standard_form() {
    let src = "pub  const   infix fn times(a:int,b:int)->int{\n  return a*b\n}\nstruct T { n: int }\nimpl T {\n  pub   const  fn make(n:int)->T{\n    return T { n: n }\n  }\n}\nconst A: T = T::make(2 times 3)\n";
    let want = "pub const infix fn times(a: int, b: int) -> int {\n    return a * b\n}\nstruct T { n: int }\nimpl T {\n    pub const fn make(n: int) -> T {\n        return T { n: n }\n    }\n}\nconst A: T = T::make(2 times 3)\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn integer_literals_keep_their_radix_and_separators() {
    let src = "const A = 0xff_ff\n\nlabel start {\n    let a = 1_000 + 007 + A + 0_1 + 0b_1010 + 0o17\n    a <<= 2\n    end\n}\n";
    let want = "const A = 0xFF_FF\n\nlabel start {\n    let a = 1_000 + 7 + A + 1 + 0b_1010 + 0o17\n    a <<= 2\n    end\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn core_files_write_call_statements_without_at() {
    let mut idents = IdentMap::default();
    let src = "fn f(a: int) {\n}\nlabel start {\n  @f(1)\n  f( 2 )\n  @x.push(1)\n  @y.tick()\n  g::h(\n    3,\n  )\n}\n";
    idents.insert("m".to_string(), scan_identities(src));
    let want = "fn f(a: int) {\n}\nlabel start {\n    f(1)\n    f(2)\n    @x.push(1)\n    y.tick()\n    g::h(\n        3,\n    )\n}\n";
    let got = format_module(src, "m", &idents, true, Some(Vec::new())).unwrap();
    assert_eq!(got, want);
    assert_eq!(
        format_module(want, "m", &idents, true, Some(Vec::new())).unwrap(),
        want
    );
}

#[test]
fn core_files_write_stop_calls_with_at() {
    let mut idents = IdentMap::default();
    let src = "label start {\n  ui::say(\"a\")\n  @f(1)\n  @ui::say(\"b\")\n}\n";
    idents.insert("m".to_string(), scan_identities(src));
    // Calls of stop commands start at 2:3 and 4:3
    let stops = Some(vec![(2, 3), (4, 3)]);
    let want = "label start {\n    @ui::say(\"a\")\n    f(1)\n    @ui::say(\"b\")\n}\n";
    assert_eq!(format_module(src, "m", &idents, true, stops).unwrap(), want);
    // Without knowing which calls stop, `@` is kept as written
    let kept = "label start {\n    ui::say(\"a\")\n    @f(1)\n    @ui::say(\"b\")\n}\n";
    assert_eq!(format_module(src, "m", &idents, true, None).unwrap(), kept);
}

#[test]
fn reserved_words_are_written_as_raw_identifiers() {
    let src = "fn r#jump(r#in: int) -> int {\n    let r#match = r#in\n    return r#match\n}\n\nlabel start {\n    @r#jump(1)\n    let x = Some(1)\n    match x {\n        Some(r#loop) => r#jump(r#loop)\n        None => {}\n    }\n    end\n}\n";
    assert_eq!(fmt(src), src);
}

#[test]
fn loop_expressions_stay_over_lines_and_are_laid_out_inside() {
    let src = "fn f(xs: list<int>) -> int {\n    let i = 0\n    let n = 'find: loop {\n        if xs[i] > 0 { break 'find  xs[i] }\n        i += 1\n    }\n    loop {\n        break\n    }\n    return n\n}\n";
    let out = fmt(src);
    assert!(out.contains("let n = 'find: loop {\n"), "{out}");
    assert!(out.contains("break 'find xs[i]"), "{out}");
    assert_eq!(fmt(&out), out);
}

#[test]
fn multi_line_struct_literals_keep_fields_written_by_name() {
    let src = "fn f(kind: int) -> P {\n    return P {\n        kind,\n          grow: 0.0,\n        r#end,\n        ..base()\n    }\n}\n";
    let want = "fn f(kind: int) -> P {\n    return P {\n        kind,\n        grow: 0.0,\n        r#end,\n        ..base(),\n    }\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

fn fmt_core(src: &str) -> String {
    let mut idents = IdentMap::default();
    idents.insert("m".to_string(), scan_identities(src));
    match format_module(src, "m", &idents, true, None) {
        Ok(t) => t,
        Err(e) => panic!("{e:?}"),
    }
}

// @spec: fmt.comment-in-joined
#[test]
fn comments_in_parts_joined_into_one_line_stay_near_their_place() {
    let src = "fn f(a: int, b: int) -> int {\n    let x = (1 +\n        // c\n        2) * 3\n    let y = (1 + // c1\n        2) * 3 // c2\n    let z = f(\n        1 +\n        // mid\n        2,\n        3 + // after plus\n        4,\n    )\n    x + y + z\n}\n";
    let want = "fn f(a: int, b: int) -> int {\n    // c\n    let x = (1 + 2) * 3\n    // c1\n    let y = (1 + 2) * 3  // c2\n    let z = f(\n        // mid\n        1 + 2,\n        3 + 4,  // after plus\n    )\n    x + y + z\n}\n";
    assert_eq!(fmt_core(src), want);
    assert_eq!(fmt_core(want), want);
}

#[test]
fn a_comment_after_elements_on_the_opening_line_goes_with_the_last_of_them() {
    let src = "fn f(a: int, b: int) -> int {\n    let v = f(1, 2 // two\n    )\n    let w = f( // open\n        1, 2)\n    let m = [[1, 2, // inner two\n        3]]\n    v + w\n}\n";
    let want = "fn f(a: int, b: int) -> int {\n    let v = f(\n        1,\n        2,  // two\n    )\n    let w = f(  // open\n        1,\n        2,\n    )\n    let m = [\n        [\n            1,\n            2,  // inner two\n            3,\n        ],\n    ]\n    v + w\n}\n";
    assert_eq!(fmt_core(src), want);
    assert_eq!(fmt_core(want), want);
}

#[test]
fn call_statements_with_a_multi_line_block_argument_are_formatted() {
    let src = "fn run(f: fn(int) -> int) {\n}\nfn h(xs: list<int>) -> int {\n    run { x =>\n        x   +   1 // c\n    }\n    xs.fold(0) { acc, x =>\n        acc   +   x\n    }\n}\n";
    let want = "fn run(f: fn(int) -> int) {\n}\nfn h(xs: list<int>) -> int {\n    run { x =>\n        x + 1  // c\n    }\n    xs.fold(0) { acc, x => acc + x }\n}\n";
    assert_eq!(fmt_core(src), want);
    assert_eq!(fmt_core(want), want);
}

#[test]
fn an_if_expression_that_opens_its_else_at_the_end_of_a_let_line_is_not_let_else() {
    let src =
        "fn g(x: int) -> int {\n    let w = if x > 0 { 1 } else {\n        2\n    }\n    w\n}\n";
    let want = "fn g(x: int) -> int {\n    let w = if x > 0 { 1 } else { 2 }\n    w\n}\n";
    assert_eq!(fmt_core(src), want);
}

// @spec: fmt.trailing-comments
#[test]
fn comments_after_quote_lines_are_set_two_spaces_after_them() {
    let src = "identity guide = \"案内人\"\nlabel start {\n    guide「a // in body」 #g1   // after id\n    「ひとりごと」 #s1 // after id\n    「独り」// none\n    「と言った」と彼は言った // plain\n    guide「長い\n        話」 #long // multi\n    end\n}\n";
    let want = "identity guide = \"案内人\"\nlabel start {\n    guide「a // in body」 #g1  // after id\n    「ひとりごと」 #s1  // after id\n    「独り」  // none\n    「と言った」と彼は言った // plain\n    guide「長い\n        話」 #long  // multi\n    end\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn a_bind_pattern_keeps_the_parentheses_around_alternatives() {
    let src = "fn f(n: int) -> str {\n    return match n {\n        x @ (6 | 7) => \"a\",\n        x @ 1..=5 => \"b\",\n        _ => \"c\",\n    }\n}\n";
    let want = "fn f(n: int) -> str {\n    return match n { x @ (6 | 7) => \"a\", x @ 1..=5 => \"b\", _ => \"c\" }\n}\n";
    assert_eq!(fmt_core(src), want);
}

#[test]
fn a_long_arm_whose_value_is_a_keyword_is_written_as_a_block() {
    let src = "enum A {\n    FirstVariantWithALongName(int, int, int, int),\n    Second(int, int),\n    Third(int, int, int),\n    Fourth(int, int),\n}\n\nfn f(a: A) -> bool {\n    let b = match a {\n        A::FirstVariantWithALongName(_, _, _, _) | A::Second(_, _) | A::Third(_, _, _) | A::Fourth(_, _) => false,\n        _ => true,\n    }\n    return b\n}\n";
    let out = fmt_core(src);
    assert!(
        out.contains("A::Fourth(_, _) => {\n            false\n        }\n"),
        "{out}"
    );
    assert_eq!(fmt_core(&out), out);
}

#[test]
fn scoped_visibility_is_written_in_the_standard_form() {
    let src = "pub( crate )   fn a()->int{\n  return 1\n}\npub( in  crate::main )  const B: int = 2\nstruct S {\n  pub(super)  x: int,\n  y: int,\n}\nstruct T(pub( crate ) int, int)\nimpl S {\n  pub(self)   fn m(self)->int{\n    return self.x\n  }\n}\n";
    let want = "pub(crate) fn a() -> int {\n    return 1\n}\npub(in crate::main) const B: int = 2\nstruct S {\n    pub(super) x: int,\n    y:            int,\n}\nstruct T(pub(crate) int, int)\nimpl S {\n    pub(self) fn m(self) -> int {\n        return self.x\n    }\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn reexporting_uses_keep_their_pub() {
    let src = "pub  use   inner::f\npub( crate )  use inner::{ g,h as hh }\npub use self::sub::*  // 下のモジュール\n";
    let want = "pub use inner::f\npub(crate) use inner::{g, h as hh}\npub use self::sub::*  // 下のモジュール\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn one_line_let_else_and_match_stay_on_one_line() {
    let src = "fn f(o: Option<int>) -> int {\n    let Some(v) = o else {  return 0; };\n    match  o {Some(w) if w>1 => { let u = w;  u },Some(_)|None => v,};\n}\n";
    let want = "fn f(o: Option<int>) -> int {\n    let Some(v) = o else { return 0 }\n    match o { Some(w) if w > 1 => { let u = w; u }, Some(_) | None => v }\n}\n";
    assert_eq!(fmt_core(src), want);
    assert_eq!(fmt_core(want), want);
}

// @spec: fmt.stmt.semicolon
#[test]
fn the_semicolon_at_the_end_of_an_item_is_dropped() {
    let src = "use std::flow;  // c\nconst N: int = 3;\ntype Id = int;\nstruct Unit;\nstruct P(int, int); // p\ntrait T {\n    const K: int;\n    fn f(self) -> int;\n}\n";
    let want = "use std::flow  // c\nconst N: int = 3\ntype Id = int\nstruct Unit\nstruct P(int, int)  // p\ntrait T {\n    const K: int\n    fn f(self) -> int\n}\n";
    assert_eq!(fmt_core(src), want);
    assert_eq!(fmt_core(want), want);
}

#[test]
fn the_semicolon_after_a_returned_string_is_dropped() {
    let src = "fn f(x: bool) -> str {\n    if x {\n        return \"a\";\n    }\n    return \"b\" + \"c\";\n}\n";
    let want = "fn f(x: bool) -> str {\n    if x {\n        return \"a\"\n    }\n    return \"b\" + \"c\"\n}\n";
    assert_eq!(fmt_core(src), want);
    assert_eq!(fmt_core(want), want);
}

#[test]
fn a_block_argument_of_a_method_call_on_a_variable_is_formatted() {
    let src = "fn shop(names: list<str>) -> list<str> {\n    let loud = names.map { n =>   \"${n}!\" }\n    loud\n}\nfn twice(xs: list<int>) -> list<int> {\n    xs.map { x => x * 2 }\n}\n";
    let want = "fn shop(names: list<str>) -> list<str> {\n    let loud = names.map { n => \"${n}!\" }\n    loud\n}\nfn twice(xs: list<int>) -> list<int> {\n    xs.map { x => x * 2 }\n}\n";
    assert_eq!(fmt_core(src), want);
    assert_eq!(fmt_core(want), want);
}

// @spec: fmt.stmt.semicolon
#[test]
fn a_one_line_body_drops_the_semicolon_after_a_block_statement() {
    let src = "fn f(x: int) -> int { let mut s = 0; while s < x { s += 2 }; s }\nfn g(x: int) -> int { if x > 0 { return 1 }  0 }\n";
    let want = "fn f(x: int) -> int { let mut s = 0; while s < x { s += 2 } s }\nfn g(x: int) -> int { if x > 0 { return 1 } 0 }\n";
    assert_eq!(fmt_core(src), want);
    assert_eq!(fmt_core(want), want);
}

// @spec: fmt.block.one-line-kept
#[test]
fn a_one_line_label_body_stays_on_one_line() {
    let src = "label  a { return }\npub label b(n:int)->int {return n+1;}\nlabel c() yields { yield }\nlabel d { let x = 1; if x > 0 { end } return } // d\nlabel e {}\n";
    let want = "label a { return }\npub label b(n: int) -> int { return n + 1 }\nlabel c() yields { yield }\nlabel d { let x = 1; if x > 0 { end } return }  // d\nlabel e {}\n";
    assert_eq!(fmt_core(src), want);
    assert_eq!(fmt_core(want), want);
}

#[test]
fn a_one_line_trait_or_impl_body_stays_on_one_line() {
    let src = "trait Size { fn size(&self) -> int;   fn twice(&self) -> int { self.size()*2 } }\nstruct P { x: int }\nimpl P { fn get(&self) -> int { self.x }; const Z: int = 3; }\n";
    let want = "trait Size { fn size(&self) -> int; fn twice(&self) -> int { self.size() * 2 } }\nstruct P { x: int }\nimpl P { fn get(&self) -> int { self.x } const Z: int = 3 }\n";
    assert_eq!(fmt_core(src), want);
    assert_eq!(fmt_core(want), want);
}

// @spec: fmt.embed.indent fmt.embed.unnamed
#[test]
fn script_dsl_embeddings_are_formatted_one_level_deeper() {
    let src = "identity 案内人 = \"案内人\"\n\nscript {\n  label start {\n  案内人「ようこそ」\n\n\n    jump  farewell\n  }\n    label farewell {\n  end\n   }\n}\n\nfn f()->int {\n1\n}\n";
    let want = "identity 案内人 = \"案内人\"\n\nscript {\n    label start {\n        案内人「ようこそ」\n\n        jump farewell\n    }\n    label farewell {\n        end\n    }\n}\n\nfn f() -> int {\n    1\n}\n";
    assert_eq!(fmt_core(src), want);
    assert_eq!(fmt_core(want), want);
}

#[test]
fn an_empty_script_dsl_embedding_has_no_content_lines() {
    assert_eq!(fmt_core("script {\n\n}\n"), "script {\n}\n");
    assert_eq!(fmt_core("script {\n}\n"), "script {\n}\n");
}

// @spec: fmt.embed.syntax-error
#[test]
fn syntax_errors_in_a_script_dsl_embedding_stop_formatting_at_file_positions() {
    let src = "fn f() {\n}\n\nscript {\n    label start {\n        let = 1\n    }\n}\n";
    let mut idents = IdentMap::default();
    idents.insert("m".to_string(), scan_identities(src));
    match format_module(src, "m", &idents, true, None) {
        Err(crate::format::FormatError::Syntax(d)) => {
            assert_eq!((d[0].line, d[0].col), (6, 13), "{d:?}");
        }
        other => panic!("{other:?}"),
    }
}

// @spec: fmt.embed.dialect
#[test]
fn dialect_embeddings_are_kept_without_a_formatted_content() {
    let src = "script quiz {\n  ? 問い   // not a comment\n    - a\n}\n";
    assert_eq!(fmt_core(src), src);
    let mut idents = IdentMap::default();
    idents.insert("m".to_string(), scan_identities(src));
    let got = crate::format::format_module_with(
        src,
        "m",
        &idents,
        true,
        None,
        &[(0, "? 問い  // changed\n- a\n\n".to_string())],
    )
    .unwrap();
    assert_eq!(got, "script quiz {\n    ? 問い  // changed\n    - a\n\n}\n");
}

// @spec: fmt.multi.leading-dot
#[test]
fn lines_that_start_with_a_dot_keep_their_breaks() {
    let src = "fn f(hs: list<H>) -> list<str> {\n  let a = hs // all\n  .filter(|h|h.level>3)\n\n      // by name\n      .map(|h| h.name).sorted()\n  return a\n  .rev() // end\n}\n";
    let want = "fn f(hs: list<H>) -> list<str> {\n    let a = hs  // all\n        .filter(|h| h.level > 3)\n        // by name\n        .map(|h| h.name).sorted()\n    return a\n        .rev()  // end\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
    // Inside brackets the chain is joined
    let src = "fn f(xs: list<int>) -> int {\n    g(xs.sorted()\n        .len())\n}\n";
    assert_eq!(
        fmt(src),
        "fn f(xs: list<int>) -> int {\n    g(\n        xs.sorted().len(),\n    )\n}\n"
    );
}

#[test]
fn mut_place_at_the_head_is_kept() {
    let src = "label start {\n  for i,x in &mut  xs{ x+=1 }\n  match  &mut st.now {\n    Some(n)=>{ n+=1 }\n    None=>{}\n  }\n  if let Some(n)=&mut o { n+=1 }\n  while let Some(n)=&mut a[0] { n-=1 }\n  end\n}\n";
    let want = "label start {\n    for i, x in &mut xs { x += 1 }\n    match &mut st.now {\n        Some(n) => { n += 1 }\n        None => {}\n    }\n    if let Some(n) = &mut o { n += 1 }\n    while let Some(n) = &mut a[0] { n -= 1 }\n    end\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

fn unchanged(src: &str) {
    assert_eq!(fmt_core(src), src);
}

#[test]
fn block_statements_inside_one_line_blocks_are_written() {
    let body = "fn f(a: bool, x: int) -> int {\n    match x {\n        1 => { if a { 2 } else { 3 } }\n        2 => { match a { true => 1, false => 2 } }\n        3 => { for i in 0..3 { g(i) } 1 }\n        4 => { loop { break } 1 }\n        _ => 0\n    }\n}\n";
    unchanged(body);
    unchanged(
        "fn f(e: int) -> int {\n    if e == 0 { if e == 1 { 2 } else { 3 } } else { 4 }\n}\n",
    );
}

#[test]
fn a_one_line_block_wider_than_the_limit_stays_on_one_line() {
    let long = "a_rather_long_name_for_a_value";
    unchanged(&format!(
        "fn f(x: int) -> int {{\n    match x {{\n        1 => {{ let v = if x == 1 {{ {long} }} else {{ {long}_2 }}; v + {long} }}\n        _ => 0\n    }}\n}}\n"
    ));
}

#[test]
fn a_method_after_a_closing_brace_stays_on_its_line() {
    let src = "fn f(xs: list<int>) -> list<int> {\n    let r = xs.iter().map(|x| {\n        let y = x + 1\n        y\n    }).filter(|x| x > 1)\n    r.collect()\n}\n";
    unchanged(src);
}

// @spec: fmt.multi.use
#[test]
fn a_use_over_several_lines_has_one_name_a_line() {
    let src = "use a::{b,\n c::{d,e}, f::{\n g as h, self} };  // c\npub use x::{\n  // note\n  a,\n   b, // e\n}\nuse y::{p,q}\n";
    let want = "use a::{\n    b,\n    c::{d, e},\n    f::{\n        g as h,\n        self,\n    },\n}  // c\npub use x::{\n  // note\n  a,\n   b, // e\n}\nuse y::{p, q}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn a_use_over_several_lines_in_a_body_has_one_name_a_line() {
    let src = "fn f() -> int {\n  use std::text::{ len,\n find }\n  use std::text::{\n    trim, // t\n  }\n  1\n}\n";
    let want = "fn f() -> int {\n    use std::text::{\n        len,\n        find,\n    }\n    use std::text::{\n      trim, // t\n    }\n    1\n}\n";
    assert_eq!(fmt_core(src), want);
    unchanged(want);
    let label =
        "label start {\n    use std::text::{\n        len,\n        find,\n    }\n    end\n}\n";
    assert_eq!(fmt(label), label);
}

#[test]
fn select_arms_with_stop_commands_are_spaced() {
    let src = "label start {\nselect {\nlet n=@ui::ask(\"a\",1)   #ask if x>1=>{ }\n@flow::wait( 5.0 )#limit =>end,\nlet v=rx.recv()=>end\n}\n}\n";
    let want = "label start {\n    select {\n        let n = @ui::ask(\"a\", 1) #ask if x > 1 => {}\n        @flow::wait(5.0) #limit => end\n        let v = rx.recv() => end\n    }\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn a_double_slash_in_the_text_of_an_arm_or_an_option_is_not_a_comment() {
    let src = r#"label start {
    match x {
        0 => 詳しくは https://example.com,
        1 => 「見る https://example.com」 #a1, // 注
        2 => "Run // now" // 注
        _ => @ui::say("https://example.com"), // 注
    }
    select {
        @flow::wait(1.0) => 待った a//b
    }
    choice {
        「a//b」 => 見る // 本文
        「c」 => 「見る」 // 注
    }
}
"#;
    let want = r#"label start {
    match x {
        0 => 詳しくは https://example.com
        1 => 「見る https://example.com」 #a1  // 注
        2 => "Run // now"  // 注
        _ => @ui::say("https://example.com")  // 注
    }
    select {
        @flow::wait(1.0) => 待った a//b
    }
    choice {
        「a//b」 => 見る // 本文
        「c」    => 「見る」  // 注
    }
}
"#;
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn a_built_in_function_in_a_fn_body_is_written_without_an_at() {
    let src = "fn half(n:int)->int{\nassert(n>0,\"n\")\ncheck(n)\nn/2\n}\n";
    let want = "fn half(n: int) -> int {\n    assert(n > 0, \"n\")\n    @check(n)\n    n / 2\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn a_fn_in_the_body_of_a_label_is_formatted() {
    let src = "label start{\nfn twice(n:int)->int{\nreturn n*2\n}\nこんにちは(1)\nend\n}\n";
    let want = "label start {\n    fn twice(n: int) -> int {\n        return n * 2\n    }\n    こんにちは(1)\n    end\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn the_body_of_an_option_can_be_a_quote_over_several_lines() {
    let src = r#"identity 案内人 = "案内人"
label start {
  choice {
    「東へ行く」=>案内人「東の町は  
遠い」   #a1 // 注
    「西」=>「近い
      よ」
    「北
      へ」=> 「寒い
      よ」
  }
}
"#;
    let want = r#"identity 案内人 = "案内人"
label start {
    choice {
        「東へ行く」 => 案内人「東の町は  
            遠い」 #a1  // 注
        「西」       => 「近い
            よ」
        「北
            へ」 => 「寒い
            よ」
    }
}
"#;
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn a_plain_line_with_an_equals_sign_in_an_open_bracket_is_not_a_statement() {
    let src = "label start {\n表[1=\n]\nend\n}\n";
    let want = "label start {\n    表[1=\n    ]\n    end\n}\n";
    assert_eq!(fmt(src), want);
}

#[test]
fn an_index_over_several_lines_is_joined_and_strings_keep_the_spaces_at_the_ends_of_lines() {
    let src = "label start {\nlet a = m[\"b\" // key\n] * 2\nlet t = [1,\n\"a  \nb\"]\nlet u = T { a: 1, ..\n}\n}\n";
    let want = "label start {\n    let a = m[\"b\"] * 2  // key\n    let t = [\n        1,\n        \"a  \nb\",\n    ]\n    let u = T {\n        a: 1,\n        ..\n    }\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

// @spec: fmt.block.else-same-line
#[test]
fn an_else_if_after_a_one_line_block_can_open_its_block_on_the_line() {
    let src =
        "label start {\nif a {} else if b{\nend\n} else if c { end } else if d {\nend\n}\n}\n";
    let want = "label start {\n    if a {} else if b {\n        end\n    } else if c { end } else if d {\n        end\n    }\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn lines_of_text_that_end_with_a_doubled_id_or_look_like_a_call_with_a_block_are_kept() {
    let src = "label start {\n#abc #abc\n名前.次(1){s.push()}\nend\n}\n";
    let want = "label start {\n    #abc #abc\n    名前.次(1){s.push()}\n    end\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

// @spec: fmt.decl.multi-line-variant
#[test]
fn the_fields_of_a_variant_over_several_lines_get_a_line_each() {
    let src = r#"enum Shape{
  Dot,
  Rect{ // a box
    width:int, height :int=1, // sizes

    // the color
    c:str
  }, // end
  Line{a:int,b:int},Arc{r:
    int}
}
enum One { A{x:int,
y:int}}
"#;
    let want = r#"enum Shape {
    Dot,
    Rect {  // a box
        width:  int,
        height: int = 1,  // sizes

        // the color
        c:      str,
    },  // end
    Line { a: int, b: int },
    Arc {
        r: int,
    },
}
enum One {
    A {
        x: int,
        y: int,
    },
}
"#;
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn the_commas_between_lambda_parameters_split_no_elements() {
    let src = r#"fn f(xs: list<int>, m: map<str, int>, a: int, b: int) -> H {
    let n = xs.iter().fold(
        0, |a,b| a+b)
    let y = max(
        a|b, b|a)
    let t = map {
        "k": |p: int, q: int| p|q, "l": |p: int, (q, r)| p }
    m.retain(|k,v| v!=2&&k!="
")
    H {
        f: |p,q| p+q, g: || 1 }
}
"#;
    let want = r#"fn f(xs: list<int>, m: map<str, int>, a: int, b: int) -> H {
    let n = xs.iter().fold(
        0,
        |a, b| a + b,
    )
    let y = max(
        a | b,
        b | a,
    )
    let t = map {
        "k": |p: int, q: int| p | q,
        "l": |p: int, (q, r)| p,
    }
    m.retain(
        |k, v| v != 2 && k != "
",
    )
    H {
        f: |p, q| p + q,
        g: || 1,
    }
}
"#;
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn patterns_over_several_lines_are_put_on_one_line() {
    let src = "label start {\nlet P{ // here\n mut y,\n x as z, // side\n} = P{\n x:1,\n y:3,\n}\nlet (\n a,\n b\n) = (1, 2)\nlet Some(P{\nx,\ny:k,\n}) = Some(p) else {\n end\n}\nlet {y\n}=p\n}\n";
    let want = "label start {\n    // here\n    let P { mut y, x as z } = P {\n        x: 1,\n        y: 3,\n    }  // side\n    let (a, b) = (1, 2)\n    let Some(P { x, y: k }) = Some(p) else {\n        end\n    }\n    let { y } = p\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn digits_that_only_a_fixed_can_hold_are_kept() {
    let src =
        "label start {\n    let a = 6116860184271.7904\n    let b = 0.10000000000000000001\n}\n";
    let want = "label start {\n    let a = 6116860184271.7904\n    let b = 0.1\n}\n";
    assert_eq!(fmt(src), want);
}

#[test]
fn a_line_of_text_that_starts_with_an_equals_sign_and_call_is_kept() {
    let src = "label start {\n    =call f() {\n    = spawn f {=>\n}\nlabel next {\n    a\n}\n";
    assert_eq!(fmt(src), src);
}

#[test]
fn a_some_over_several_lines_is_written_like_a_call() {
    let src =
        "label start {\nlet a = Some(\n[1,\n2]\n)\nlet b = Some(\"\n\")\nlet c = Some(1,)\n}\n";
    let want = "label start {\n    let a = Some(\n        [\n            1,\n            2,\n        ],\n    )\n    let b = Some(\n        \"\n\",\n    )\n    let c = Some(1)\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn two_slashes_on_a_later_line_of_a_string_are_not_a_comment() {
    let src = "label start {\nlet a = f(\"see\nhttps://example.com\", 1)\n}\n";
    let want = "label start {\n    let a = f(\n        \"see\nhttps://example.com\",\n        1,\n    )\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn block_comments_in_a_statement_keep_its_lines() {
    let src = "fn f() -> int {\nlet a=[1, /* one */\n  2]\nlet  b = \"x\n  y\" /* c */\na.len()\n}\nenum E{A, /* b */ B}\n";
    let want = "fn f() -> int {\n    let a=[1, /* one */\n      2]\n    let  b = \"x\n  y\" /* c */\n    a.len()\n}\nenum E{A, /* b */ B}\n";
    assert_eq!(fmt_core(src), want);
    unchanged(want);
}

#[test]
fn comments_after_an_if_or_a_block_argument_are_kept() {
    let src = "fn f(xs: list<int>, a: bool) -> int {\nlet x=if a{1}else{2}  // c\nlet ys=xs.map{n=>n+1}  // d\nx\n}\n";
    let want = "fn f(xs: list<int>, a: bool) -> int {\n    let x = if a { 1 } else { 2 }  // c\n    let ys = xs.map { n => n + 1 }  // d\n    x\n}\n";
    assert_eq!(fmt_core(src), want);
    unchanged(want);
}

#[test]
fn the_type_of_a_function_over_several_lines_is_put_on_one_line() {
    let src = "fn f() {\nlet g: fn(int,\n int)->int = |a,b| a\nlet xs=[1,2].get(\n..)\n}\n";
    let want =
        "fn f() {\n    let g: fn(int, int) -> int = |a, b| a\n    let xs = [1, 2].get(..)\n}\n";
    assert_eq!(fmt_core(src), want);
    unchanged(want);
}

#[test]
fn names_that_are_reserved_words_are_not_read_as_an_if_or_a_match() {
    let src = "struct S{match:int,if:int}\nfn f(s: S) -> int {\nlet  t=S{match:2,\nif:3}\n\ns.match+s.if\n}\n";
    let want = "struct S { match: int, if: int }\nfn f(s: S) -> int {\n    let t = S {\n        match: 2,\n        if:    3,\n    }\n\n    s.match + s.if\n}\n";
    assert_eq!(fmt_core(src), want);
    unchanged(want);
}

// @spec: fmt.decl.param-comments
#[test]
fn the_comments_of_a_declaration_are_kept() {
    let src = "pub struct A{x:int};  // a\npub const R:int=(\n// c\n4)\nfn g<T>(x:T)->T\nwhere\nT:Display, // w\n{\nx\n}\nenum E{\nA{\nx:int, // x\ny:int},\n}\n";
    let want = "pub struct A { x: int }  // a\n// c\npub const R: int = 4\nfn g<T>(x: T) -> T where T: Display {  // w\n    x\n}\nenum E {\n    A {\n        x: int,  // x\n        y: int,\n    },\n}\n";
    assert_eq!(fmt_core(src), want);
    unchanged(want);
}

#[test]
fn statements_in_a_one_line_block_are_written_in_the_standard_form() {
    let src = "fn f(xs: list<int>, o: Option<int>) -> int {\nfor x in xs{if x>1{return x}}\nlet Some(n)=o else{return 1\n}\nif n>1{let Some(k)=o else{return 2};return k}\nif n>2{fn g(a:int)->int{a+1};use std::text::{len,find};return g( 1)}\nn\n}\n";
    let want = "fn f(xs: list<int>, o: Option<int>) -> int {\n    for x in xs { if x > 1 { return x } }\n    let Some(n) = o else { return 1 }\n    if n > 1 { let Some(k) = o else { return 2 }; return k }\n    if n > 2 { fn g(a: int) -> int { a + 1 }; use std::text::{len, find}; return g(1) }\n    n\n}\n";
    assert_eq!(fmt_core(src), want);
    unchanged(want);
}

#[test]
fn the_body_of_a_one_line_spawn_is_written_in_the_standard_form() {
    let src = "label t{\nspawn{f();return  1}  // k\nlet h=spawn{if a{f( )}};\nif a{spawn{f()}}\nspawn{ }\n}\n";
    let want = "label t {\n    spawn { f(); return 1 }  // k\n    let h = spawn { if a { f() } }\n    if a { spawn { f() } }\n    spawn {}\n}\n";
    assert_eq!(fmt_core(src), want);
    unchanged(want);
}

#[test]
fn the_pattern_of_an_arm_over_several_lines_is_put_on_one_line() {
    let src = "fn f(o: Option<int>) -> int {\nmatch o{Some(x\n)=>x,None=>g(\n1)}\n}\n";
    let want = "fn f(o: Option<int>) -> int {\n    match o { Some(x) => x, None => g(\n        1,\n    ) }\n}\n";
    assert_eq!(fmt_core(src), want);
    unchanged(want);
}

#[test]
fn a_defer_drops_the_semicolon() {
    let src = "label t{\ndefer f();\ndefer  f(  )  // c\n}\n";
    let want = "label t {\n    defer f()\n    defer f()  // c\n}\n";
    assert_eq!(fmt_core(src), want);
    unchanged(want);
}

// @spec: fmt.decl.param-comments
#[test]
fn parameters_over_several_lines_go_on_lines_of_their_own() {
    let src = "fn f() -> int {\nfn g(a:int, // a\n b:int)->int{\na+b\n}\ng(1,2)\n}\n";
    let want = "fn f() -> int {\n    fn g(\n        a: int,  // a\n        b: int,\n    ) -> int {\n        a + b\n    }\n    g(1, 2)\n}\n";
    assert_eq!(fmt_core(src), want);
    unchanged(want);
    let src = "pub fn f<T>(// o\na:T,b:int=1 , // b\n// own\nc:int=2 // c\n// last\n) -> int // r\nwhere T:Eq{ // w\n1\n}\nlabel l(n:int\n){\nend\n}\n";
    let want = "// r\npub fn f<T>(  // o\n    a: T,\n    b: int = 1,  // b\n    // own\n    c: int = 2,  // c\n    // last\n) -> int where T: Eq {  // w\n    1\n}\nlabel l(\n    n: int,\n) {\n    end\n}\n";
    assert_eq!(fmt_core(src), want);
    unchanged(want);
    let src = "trait T{\nfn f(&self,\nn:int)->str; // s\nfn g()->int\n}\nimpl T for P{\nfn f(\n&self,n:int)->str{\"\"}\nfn g(\n)->int{h(\n1)}\n}\n";
    let want = "trait T {\n    fn f(\n        &self,\n        n: int,\n    ) -> str  // s\n    fn g() -> int\n}\nimpl T for P {\n    fn f(\n        &self,\n        n: int,\n    ) -> str { \"\" }\n    fn g() -> int { h(1) }\n}\n";
    assert_eq!(fmt_core(src), want);
    unchanged(want);
}

/// Formats with the places of the stop calls (each `!` in `src` stands before one).
fn fmt_with_stops(src: &str) -> String {
    let mut stops = Vec::new();
    for (i, line) in src.lines().enumerate() {
        let before = line.split('!').scan(0, |n, part| {
            *n += part.chars().count() as u32;
            Some(*n)
        });
        let calls = line.matches('!').count();
        stops.extend(before.take(calls).map(|n| (i as u32 + 1, n + 1)));
    }
    let mut idents = IdentMap::default();
    let src = src.replace('!', "");
    idents.insert("m".to_string(), scan_identities(&src));
    format_module(&src, "m", &idents, true, Some(stops)).unwrap()
}

#[test]
fn stop_calls_after_a_part_written_over_several_lines_get_their_at() {
    let src = "label t {\nif a{let x=if b{1}else{2};!ui::say(x)}\nif a{let x=f(1,\n2);!ui::say(x)}\nmatch o{Some(v\n)=>!ui::say(v\n),e=>{}}\n}\n";
    let want = "label t {\n    if a { let x = if b { 1 } else { 2 }; @ui::say(x) }\n    if a { let x = f(\n        1,\n        2,\n    ); @ui::say(x) }\n    match o { Some(v) => @ui::say(\n        v,\n    ), e => {} }\n}\n";
    assert_eq!(fmt_with_stops(src), want);
}

#[test]
fn the_last_line_of_a_fn_loses_its_at() {
    let src = "fn f(q: &mut list<int>) {\n@heap::push(&mut q,1)\n}\nfn g(q: &mut list<int>) {\nif a{@heap::push(&mut q,1);}\n@heap::push(&mut q,1);  // c\n}\n";
    let want = "fn f(q: &mut list<int>) {\n    heap::push(&mut q, 1)\n}\nfn g(q: &mut list<int>) {\n    if a { heap::push(&mut q, 1) }\n    heap::push(&mut q, 1)  // c\n}\n";
    assert_eq!(fmt_with_stops(src), want);
}

#[test]
fn the_parameters_of_a_fn_in_a_one_line_block_are_joined() {
    let src = "fn f(n: int) -> int {\nif n>2{fn g(a:int\n)->int{a};return g(\nn)}\n1\n}\n";
    let want = "fn f(n: int) -> int {\n    if n > 2 { fn g(a: int) -> int { a }; return g(\n        n,\n    ) }\n    1\n}\n";
    assert_eq!(fmt_with_stops(src), want);
}

#[test]
fn literals_and_values_inside_longer_forms_keep_their_shape() {
    // An escaped quote in a string among arguments over several lines; `call …?` before `else`; an `if` that is the value
    // of a lambda and of `return`; tuple structs; a comment after the `{` of a declaration
    let cases = [
        (
            "fn f(xs: list<str>) -> str {\n    let s = join(\"a\\\" b\", [\n        1,\n   2,\n    ])\n    s\n}\n",
            "fn f(xs: list<str>) -> str {\n    let s = join(\n        \"a\\\" b\",\n        [\n            1,\n            2,\n        ],\n    )\n    s\n}\n",
        ),
        (
            "label get() -> Option<int> {\n    return Some(1)\n}\n\nlabel start() -> Option<int> {\n    let Some(x)=call get()? else {\n        end\n    }\n    return Some(x)\n}\n",
            "label get() -> Option<int> {\n    return Some(1)\n}\n\nlabel start() -> Option<int> {\n    let Some(x) = call get()? else {\n        end\n    }\n    return Some(x)\n}\n",
        ),
        (
            "fn f(a: int) -> int {\n    let g = |x: int| if x > 0 {\n  1\n    } else {\n   2\n    }\n    g(a)\n}\n",
            "fn f(a: int) -> int {\n    let g = |x: int| if x > 0 { 1 } else { 2 }\n    g(a)\n}\n",
        ),
        (
            "fn f(a: bool) -> int {\n    return if a {\n  1\n    } else {\n   2\n    }\n}\n",
            "fn f(a: bool) -> int {\n    return if a { 1 } else { 2 }\n}\n",
        ),
        (
            "struct P(int,int,)\nstruct Q(pub int)\n",
            "struct P(int, int)\nstruct Q(pub int)\n",
        ),
        (
            "struct A { // first\n  x:int,\n  y:int,\n}\nenum E { // kinds\n  A,\n  B,\n}\n",
            "struct A {  // first\n    x: int,\n    y: int,\n}\nenum E {  // kinds\n    A,\n    B,\n}\n",
        ),
    ];
    for (src, want) in cases {
        assert_eq!(fmt(src), want, "{src}");
        assert_eq!(fmt(want), want, "{want}");
    }
}

#[test]
fn long_one_line_blocks_with_a_return_a_let_or_a_lambda_are_split_by_their_statements() {
    let long = "a".repeat(95);
    let src = format!(
        "fn f(n: int) -> int {{\n    let v = if n > 0 {{ return n + \"{long}\".len() }} else {{ 2 }}\n    let w = if n > 0 {{ let k = n; return k + \"{long}\".len() }} else {{ 2 }}\n    v + w\n}}\nlabel start {{\n    let two = [1, 2].fold(0) {{ acc, x => let y = acc + x + \"{long}\".len(); y }}\n    let fs = [|x: int| if x > 0 {{ \"{long}\" }} else {{ \"b\" }}]\n}}\n"
    );
    let want = format!(
        "fn f(n: int) -> int {{\n    let v = if n > 0 {{\n        return n + \"{long}\".len()\n    }} else {{\n        2\n    }}\n    let w = if n > 0 {{\n        let k = n\n        return k + \"{long}\".len()\n    }} else {{\n        2\n    }}\n    v + w\n}}\nlabel start {{\n    let two = [1, 2].fold(0) {{ acc, x =>\n        let y = acc + x + \"{long}\".len()\n        y\n    }}\n    let fs = [|x: int| if x > 0 {{\n        \"{long}\"\n    }} else {{\n        \"b\"\n    }}]\n}}\n"
    );
    assert_eq!(fmt(&src), want);
    assert_eq!(fmt(&want), want);
}

#[test]
fn comments_in_a_head_written_over_lines_go_with_the_line_that_opens_the_block() {
    let cases = [
        (
            "fn f(a: int) -> str {\ng(if\na > 0 { // x\n\"p\" // y\n} else { \"\" })\n}\n",
            "fn f(a: int) -> str {\n    g(if a > 0 {  // x\n        \"p\"  // y\n    } else {\n        \"\"\n    })\n}\n",
        ),
        (
            "fn f(a: int) -> int {\n    g(if // w\n    a > 0 { // x\n        1\n    } else if\n    a < 0 { // y\n        2 // z\n    } else {\n        3\n    })\n}\n",
            "fn f(a: int) -> int {\n    // w\n    g(if a > 0 {  // x\n        1\n    } else if a < 0 {  // y\n        2  // z\n    } else {\n        3\n    })\n}\n",
        ),
        (
            "fn f(a: int) -> int {\n    g(match\n    a { // x\n        0 => 1 // y\n        _ => 2\n    })\n}\n",
            "fn f(a: int) -> int {\n    g(match a {  // x\n        0 => 1,  // y\n        _ => 2,\n    })\n}\n",
        ),
        (
            "fn f(a: int) -> int {\n    let v = if h(a,\n    2) > 0 { // x\n        1 // y\n    } else {\n        3\n    }\n    v\n}\n",
            "fn f(a: int) -> int {\n    let v = if h(a, 2) > 0 {  // x\n        1  // y\n    } else {\n        3\n    }\n    v\n}\n",
        ),
    ];
    for (src, want) in cases {
        assert_eq!(fmt_core(src), want, "{src}");
        assert_eq!(fmt_core(want), want, "{want}");
    }
}

#[test]
fn an_updating_method_with_more_after_it_and_a_fn_in_a_block_with_a_value_are_formatted() {
    let cases = [
        (
            "label start {\n@xs.pop().unwrap_or( 0 )\nxs.pop().unwrap_or( 0 )\n@xs.push( 1 )\nxs.push( 1 )\n}\n",
            "label start {\n    xs.pop().unwrap_or(0)\n    xs.pop().unwrap_or(0)\n    @xs.push(1)\n    xs.push(1)\n}\n",
        ),
        (
            "fn f() -> int {\nlet g = |x: int| {\nfn t( n: int )->int {\nfn u()->int { 2 }\nn+u()\n}\nt( x )\n}\ng( 1 )\n}\n",
            "fn f() -> int {\n    let g = |x: int| {\n        fn t(n: int) -> int {\n            fn u() -> int { 2 }\n            n + u()\n        }\n        t(x)\n    }\n    g(1)\n}\n",
        ),
        (
            "fn f() -> int {\n'o: for i in 0..( if a { 1 } else { 2 } ) {\nbreak 'o\n}\nlet r = if (if a { 1 } else { 2 }) == 1 { 1 } else { 2 }\nr\n}\n",
            "fn f() -> int {\n    'o: for i in 0..if a { 1 } else { 2 } {\n        break 'o\n    }\n    let r = if if a { 1 } else { 2 } == 1 { 1 } else { 2 }\n    r\n}\n",
        ),
    ];
    for (src, want) in cases {
        assert_eq!(fmt_core(src), want, "{src}");
        assert_eq!(fmt_core(want), want, "{want}");
    }
}

#[test]
fn a_comment_of_a_line_joined_with_one_that_has_its_own_goes_before_it() {
    let src = "fn f(a: bool) -> int {\nreturn if a { 1 } else { 2 // x\n} // y\n}\n";
    let want = "fn f(a: bool) -> int {\n    // x\n    return if a { 1 } else { 2 }  // y\n}\n";
    assert_eq!(fmt_core(src), want);
    assert_eq!(fmt_core(want), want);
}

#[test]
fn an_if_statement_with_else_if_on_one_line_is_formatted() {
    for body in [
        "if a>1{\"p\"}else if a>0{\"q\"}else{\"r\"}",
        "if a > 1 { return \"p\" } else if a > 0 { return \"q\" } else { return \"r\" }",
        "if a > 1 { \"p\" } else if a > 0 { \"q\" } else if a > -1 { \"r\" } else { \"s\" } // c",
        "if let 1 = a { \"p\" } else if a > 0 && if a == 2 { true } else { false } { \"q\" } else { \"r\" }",
        "if a > 1 { if a > 3 { \"p\" } else if a > 2 { \"q\" } else { \"r\" } } else if a > 0 { \"s\" } else { \"t\" }",
    ] {
        let src = format!("fn f(a: int) -> str {{\n{body}\n}}\n");
        let out = fmt_core(&src);
        let line = body
            .replace(
                "a>1{\"p\"}else if a>0{\"q\"}else{\"r\"}",
                "a > 1 { \"p\" } else if a > 0 { \"q\" } else { \"r\" }",
            )
            .replace(" // c", "  // c");
        assert_eq!(out, format!("fn f(a: int) -> str {{\n    {line}\n}}\n"));
        assert_eq!(fmt_core(&out), out);
    }
}

#[test]
fn a_comment_after_an_element_that_closes_a_block_stays_with_it() {
    let src = "label s {\n    @ui::say(\n        order(\"\") { o =>\n            o + 1\n            o\n        },  // c\n        other,  // d\n    )  // e\n    end\n}\n";
    assert_eq!(fmt_core(src), src);
}
