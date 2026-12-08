//! The formatter

use crate::format::format_module;
use crate::syntax::parser::{IdentMap, scan_identities};

fn fmt(src: &str) -> String {
    let mut idents = IdentMap::new();
    idents.insert("m".to_string(), scan_identities(src));
    match format_module(src, "m", &idents) {
        Ok(t) => t,
        Err(e) => panic!("{e:?}"),
    }
}

#[test]
fn indentation_spacing_and_blank_lines_are_normalized() {
    let src = "save var  n:int=0\n\n\nlabel start{\n\n  n+=1\n\tif n<3{\n  jump   start\n   }else{\n end\n}\n\n}\n";
    let want = "save var n: int = 0\n\nlabel start {\n    n += 1\n    if n < 3 {\n        jump start\n    } else {\n        end\n    }\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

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

#[test]
fn multi_line_expressions_are_laid_out_one_element_per_line() {
    let src = "struct P { x: int, y: int }\nlabel start {\n    let p = P {x:1,\n  y:  2 }   // pos\n    let xs = [1,\n 2, // two\n    3\n    ]\n    let m = map { \"a\":1,\n \"bb\": 2 }\n    @log(\n  \"a\", foo(1,\n 2))\n}\n";
    let want = "struct P { x: int, y: int }\nlabel start {\n    let p = P {\n        x: 1,\n        y: 2,  // pos\n    }\n    let xs = [\n        1,\n        2,  // two\n        3,\n    ]\n    let m = map {\n        \"a\":  1,\n        \"bb\": 2,\n    }\n    @log(\n        \"a\",\n        foo(\n            1,\n            2,\n        ),\n    )\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

#[test]
fn format_source_keeps_bom_and_crlf() {
    let src = "\u{feff}label start {\r\n  end\r\n}\r\n";
    let got = format_source_of(&[("m", src)], "m").unwrap();
    assert_eq!(got, "\u{feff}label start {\r\n    end\r\n}\r\n");
}

#[test]
fn format_source_reports_syntax_errors() {
    let src = "label start {\n    let x = (1 +\n}\n";
    assert!(matches!(
        format_source_of(&[("m", src)], "m"),
        Err(crate::FormatError::Syntax(_))
    ));
}

#[test]
fn format_source_formats_the_migrations_module() {
    let src = "min_save_version   2\nmigrate 2 {\n  rename   v1::main::old->main::new\n convert v1::main::a:int->main::b:float = |x|to_float(x) // c\n   drop  v1::main::z\n convert v1::main::q:int->main::r:int =\n   |n| n+1 // d\n}\n";
    let want = "min_save_version 2\nmigrate 2 {\n    rename v1::main::old -> main::new\n    convert v1::main::a: int -> main::b: float = |x| to_float(x)  // c\n    drop v1::main::z\n    // d\n    convert v1::main::q: int -> main::r: int =\n        |n| n + 1\n}\n";
    let got = format_source_of(&[("migrations", src)], "migrations").unwrap();
    assert_eq!(got, want);
    assert_eq!(
        format_source_of(&[("migrations", want)], "migrations").unwrap(),
        want
    );
}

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

#[test]
fn if_and_match_expressions_fold_when_they_fit() {
    let src = "label start {\n    let a = if true {\n        1\n    } else {\n      2\n    }\n    let m = match a {\n        1 => {\n            \"one\"\n        }\n        _ => \"many\",\n    }\n    end\n}\n";
    let want = "label start {\n    let a = if true { 1 } else { 2 }\n    let m = match a { 1 => \"one\", _ => \"many\" }\n    end\n}\n";
    assert_eq!(fmt(src), want);
    assert_eq!(fmt(want), want);
}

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

#[test]
fn needed_parentheses_and_nested_choices_are_kept() {
    let src = "struct P { x: int }\nlabel start {\n    let j = (@game::roll(1))\n    if (P { x: 1 }).x != 2 {\n        end\n    }\n    choice {\n        「a」 => choice {\n            「b」 => end\n        }\n    }\n    end\n}\n";
    assert_eq!(fmt(src), src);
}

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

/// [`crate::format_source`] with the modules as scripts (the one named `migrations` as the save migration file).
fn format_source_of(modules: &[(&str, &str)], name: &str) -> Result<String, crate::FormatError> {
    let sources: Vec<crate::Source<'_>> = modules
        .iter()
        .map(|(m, s)| match *m {
            "migrations" => crate::Source::new(crate::SourceKind::Migrations, *m, s),
            _ => crate::Source::script(*m, s),
        })
        .collect();
    crate::format_source(&sources, name)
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
    let src = "private   infix fn times(a:int,b:int)->int{\n  return a*b\n}\nlabel start {\n  let x=1+2   times 3>+4\n}\n";
    let want = "private infix fn times(a: int, b: int) -> int {\n    return a * b\n}\nlabel start {\n    let x = 1 + 2 times 3 > +4\n}\n";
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
