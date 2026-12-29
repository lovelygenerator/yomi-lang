//! yomi run with the log package: the records and the closed spans are written one per line

use super::*;

const QUEST: &str = "use std::log\n\nlabel start {\n    @log::info(\"開始\", map { \"quest\": Str(\"森\"), \"n\": Int(2) })\n    call log::span(\"探索\", map { \"area\": Str(\"森\") }) {\n        @log::warn(\"迷った\")\n        @log::fail(\"道がない\")\n    }\n    call log::span(\"帰り\") {\n        @log::debug(\"帰った\")\n    }\n    @log::fail(\"失敗した\")\n}\n";

// @spec: pkg-log.tools.output pkg-log.tools.closed-spans
#[test]
fn records_and_closed_spans_are_written_in_order() {
    let dir = scratch("log_lines");
    let p = write_file(&dir, "a.yomi", QUEST);
    let o = yomi(&["--lang", "ja", "run", p.to_str().unwrap()], "");
    assert_eq!(o.code, 0, "{}", o.stderr);
    assert_eq!(
        o.stdout,
        "[log] INFO: 開始 {quest=森, n=2}\n[log] WARN: 迷った\n[log] span: 探索 {area=森}\n[log]   → fail: 道がない\n[log] DEBUG: 帰った\n[log] span: 帰り\n[log] fail: 失敗した\n（おわり）\n"
    );
}
