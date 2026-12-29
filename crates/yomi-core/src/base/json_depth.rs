//! The nesting check of JSON documents read with `serde_json`'s own recursion limit switched off.

/// Whether the arrays and objects of `src` nest deeper than `max` (brackets inside strings are not counted). It reads the
/// bytes once, so it is safe on any input, including text that is not JSON.
pub fn nesting_exceeds(src: &str, max: usize) -> bool {
    let (mut depth, mut in_string, mut escaped) = (0usize, false, false);
    for b in src.bytes() {
        if in_string {
            match (escaped, b) {
                (true, _) => escaped = false,
                (false, b'\\') => escaped = true,
                (false, b'"') => in_string = false,
                _ => {}
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'[' | b'{' => {
                depth += 1;
                if depth > max {
                    return true;
                }
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::nesting_exceeds;

    #[test]
    fn counts_brackets_outside_strings_only() {
        assert!(!nesting_exceeds("[[1]]", 2));
        assert!(nesting_exceeds("[[[1]]]", 2));
        assert!(!nesting_exceeds(r#"["[[[[", "\"[[["]"#, 1));
        assert!(!nesting_exceeds("[][][][]", 1));
    }
}
