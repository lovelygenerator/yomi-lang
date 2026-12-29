//! The standard form of contract files (`yomi fmt`).

use crate::ContractError;
use crate::syntax::{header, parse, strip_comment};

/// Formats a contract file in its standard form (`spec/dsl/contract/06-format.md`): indentation, the spaces between
/// words, the lists and the blank lines. The order of the lines, the comments, the expressions and the JSON values are
/// kept. A file that cannot be read is not formatted: its errors are returned.
pub fn format(src: &str) -> Result<String, Vec<ContractError>> {
    parse(src)?;
    let mut out: Vec<String> = Vec::new();
    let mut depth = 0usize;
    // Whether a blank line was seen since the last line written
    let mut blank = false;
    // Whether the last line written closed a contract
    let mut closed_contract = false;
    for raw in src.lines() {
        let code = strip_comment(raw);
        let comment = raw[code.len()..].trim_end();
        let code = code.trim();
        if code.is_empty() && comment.is_empty() {
            blank = true;
            continue;
        }
        let closing = code == "}";
        if closing {
            depth = depth.saturating_sub(1);
        }
        let opened_before = out
            .last()
            .is_some_and(|l| strip_comment(l).trim_end().ends_with('{'));
        // Contracts are separated by one blank line
        let after_contract = closed_contract && !closing;
        if (blank && !closing && !opened_before && !out.is_empty()) || after_contract {
            out.push(String::new());
        }
        blank = false;
        let indent = "    ".repeat(depth);
        let line = match (code.is_empty(), comment.is_empty()) {
            (true, _) => format!("{indent}{comment}"),
            (false, true) => format!("{indent}{}", standard(code)),
            (false, false) => format!("{indent}{}  {comment}", standard(code)),
        };
        out.push(line);
        closed_contract = closing && depth == 0;
        if code.ends_with('{') {
            depth += 1;
        }
    }
    while out.last().is_some_and(String::is_empty) {
        out.pop();
    }
    let mut text = out.join("\n");
    text.push('\n');
    Ok(text)
}

/// One line (without its comment and the spaces around) in the standard form.
fn standard(code: &str) -> String {
    let words = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let list = |s: &str| s.split(',').map(str::trim).collect::<Vec<_>>().join(", ");
    for kw in ["invariant", "ensures", "requires"] {
        if let Some(expr) = header(code, kw) {
            return format!("{kw} {expr}");
        }
    }
    if let Some(rest) = header(code, "reach") {
        return match rest.split_once(" where ") {
            Some((t, c)) => format!("reach {} where {}", t.trim(), c.trim()),
            None => format!("reach {}", rest.trim()),
        };
    }
    if let Some(rest) = header(code, "uses") {
        return format!("uses {}", list(rest));
    }
    if let Some(rest) = header(code, "modifies") {
        return format!("modifies {}", list(rest));
    }
    if let Some(rest) = header(code, "protocol") {
        return format!("protocol {}", words_outside_strings(rest));
    }
    if let Some(rest) = header(code, "input") {
        if let Some((command, json)) = rest.split_once('=')
            && !command.contains(" in ")
        {
            return format!("input {} = {}", command.trim(), json.trim());
        }
        if let Some((command, range)) = rest.split_once(" in ")
            && let Some((a, b)) = range.split_once("..=")
        {
            return format!("input {} in {}..={}", command.trim(), a.trim(), b.trim());
        }
    }
    if let Some(rest) = header(code, "event") {
        return match rest.split_once('=') {
            Some((n, d)) => format!("event {} = {}", n.trim(), d.trim()),
            None => format!("event {}", rest.trim()),
        };
    }
    words(code)
}

/// `s` with each run of spaces outside string literals (`"…"`) made one space.
fn words_outside_strings(s: &str) -> String {
    let mut out = String::new();
    let (mut in_str, mut escaped, mut space) = (false, false, false);
    for c in s.trim().chars() {
        if in_str {
            out.push(c);
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_str = false,
                _ => {}
            }
            continue;
        }
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        if c == '"' {
            in_str = true;
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::format;

    // @spec: contract-fmt.indent contract-fmt.blank-lines contract-fmt.trailing-comments contract-fmt.lists contract-fmt.input-range contract-fmt.protocol contract-fmt.event contract-fmt.reach contract-fmt.expressions contract-fmt.order-kept contract-fmt.at-sign
    #[test]
    fn lines_are_indented_and_spaced_in_the_standard_form() {
        let src = "// the shop\ncontract   shop for shop {\n\n  invariant gold>=0   // never below\nuses  @shop::buy ,json::*\n\n\n   label pay {\n\nrequires price > 0\n\n }\n input shop::ask   in -1 ..= 5\nprotocol  @shop::approve   returns \"a  b\"  before @shop::pay\n event go = {\"n\":  1}\n}\ncontract other for shop {\nreach pay#done   where   gold > 0\n}\n\n";
        let want = "// the shop\ncontract shop for shop {\n    invariant gold>=0  // never below\n    uses @shop::buy, json::*\n\n    label pay {\n        requires price > 0\n    }\n    input shop::ask in -1..=5\n    protocol @shop::approve returns \"a  b\" before @shop::pay\n    event go = {\"n\":  1}\n}\n\ncontract other for shop {\n    reach pay#done where gold > 0\n}\n";
        assert_eq!(format(src).unwrap(), want);
        assert_eq!(format(want).unwrap(), want);
    }

    #[test]
    fn the_example_of_the_specification_is_formatted() {
        let src = "contract shop for shop {\n  invariant  gold >= 0\n\n\n  modifies gold ,debt\n  input   shop::ask in 1 ..= 3   // 1 から 3\n  label pay {\n\n      uses   @flow::wait\n  }\n}\ncontract other for other {\n  can   always   end\n}\n";
        let want = "contract shop for shop {\n    invariant gold >= 0\n\n    modifies gold, debt\n    input shop::ask in 1..=3  // 1 から 3\n    label pay {\n        uses @flow::wait\n    }\n}\n\ncontract other for other {\n    can always end\n}\n";
        assert_eq!(format(src).unwrap(), want);
    }

    // @spec: contract-fmt.unreadable contract-api.format
    #[test]
    fn a_file_with_errors_is_not_formatted() {
        assert!(format("contract shop for shop {\n    nonsense\n}\n").is_err());
    }
}
