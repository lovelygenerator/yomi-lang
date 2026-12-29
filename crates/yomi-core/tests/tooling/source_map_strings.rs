//! The string literals of the scripts with where their characters are (`spec/host/13-source-map.md` 13.8).

use crate::common;

use common::host_registry;
use yomi_core::{BodyPart, SourcePos, UnitKind};

const MAIN: &str = "const TITLE: str = \"冒険\"\n\nlabel start {\n    let n = 3\n    @game::give(\"残り${n}個\\n\", n)\n    @game::pause()\n}\n\nfn name() -> str {\n    let f = |s: str| \"${s}!\"\n    return f(\"剣\")\n}\n";

type Row = (String, Option<String>, Option<UnitKind>, SourcePos, String);

fn texts(parts: &[BodyPart]) -> String {
    parts
        .iter()
        .map(|p| match p {
            BodyPart::Text { text, .. } => text.clone(),
            BodyPart::Interp { n, .. } => format!("${{{n}}}"),
            _ => unreachable!(),
        })
        .collect()
}

// @spec: source-map.strings.targets source-map.strings.order source-map.strings.unit source-map.strings.range source-map.strings.parts
#[test]
fn string_literals_are_listed_in_source_order_with_their_units() {
    let reg = host_registry();
    let (prog, _) = yomi_core::compile(
        &[yomi_core::Source::core("main", MAIN)],
        &reg,
        &yomi_core::CompileOptions::default(),
    )
    .unwrap_or_else(|d| panic!("{d:?}"));
    let got: Vec<Row> = prog
        .string_literals()
        .into_iter()
        .map(|s| {
            (
                s.module,
                s.unit,
                s.unit_kind,
                s.range.start,
                texts(&s.parts),
            )
        })
        .collect();
    let at = |line, col| SourcePos { line, col };
    assert_eq!(
        got,
        [
            ("main".into(), None, None, at(1, 21), "冒険".into()),
            (
                "main".into(),
                Some("start".into()),
                Some(UnitKind::Label),
                at(5, 18),
                "残り${1}個\n".into()
            ),
            (
                "main".into(),
                Some("name".into()),
                Some(UnitKind::Fn),
                at(10, 23),
                "${1}!".into()
            ),
            (
                "main".into(),
                Some("name".into()),
                Some(UnitKind::Fn),
                at(11, 15),
                "剣".into()
            ),
        ]
    );
}
