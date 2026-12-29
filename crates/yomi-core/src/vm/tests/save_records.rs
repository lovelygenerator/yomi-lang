//! Records of saves: fields added at the end, and the layout staying one that the saves of the last release can be read
//! with

use super::util::*;
use crate::base::record::record;
use crate::vm::save;
use crate::vm::*;

mod before {
    use super::*;
    record! {
        #[derive(Debug, PartialEq)]
        pub struct Entry {
            pub name: String,
            pub count: u32,
        }
    }
}

mod after {
    use super::*;
    record! {
        #[derive(Debug, PartialEq)]
        pub struct Entry {
            pub name: String,
            pub count: u32,
        }
        added {
            /// Not empty when missing.
            pub limit: u32 = 200,
            pub tags: Vec<String> = Vec::new(),
        }
        held {
            pub cache: u64,
        }
    }
}

// @spec: record.layout record.missing-fields
#[test]
fn fields_missing_from_older_bytes_have_their_values() {
    let old: Vec<before::Entry> = (1..=2)
        .map(|count| before::Entry {
            name: "a".into(),
            count,
        })
        .collect();
    let bytes = postcard::to_allocvec(&old).unwrap();
    // Two records of two fields each
    assert_eq!(bytes, [2, 2, 1, b'a', 1, 2, 1, b'a', 2]);
    let new: Vec<after::Entry> = postcard::from_bytes(&bytes).unwrap();
    for (o, n) in old.iter().zip(&new) {
        let expected = after::Entry {
            name: o.name.clone(),
            count: o.count,
            limit: 200,
            tags: Vec::new(),
            cache: 0,
        };
        assert_eq!(*n, expected);
    }
}

// @spec: record.base-fields record.too-many-fields
#[test]
fn a_record_with_too_few_or_too_many_fields_is_broken() {
    let new = after::Entry {
        name: "a".into(),
        count: 1,
        limit: 5,
        tags: vec!["x".into()],
        cache: 9,
    };
    let bytes = postcard::to_allocvec(&new).unwrap();
    assert_eq!(bytes, [4, 1, b'a', 1, 5, 1, 1, b'x']);
    assert!(postcard::from_bytes::<before::Entry>(&bytes).is_err());
    assert_eq!(
        postcard::from_bytes::<after::Entry>(&bytes).unwrap(),
        after::Entry { cache: 0, ..new }
    );
    // One field: `count` is in every save of the version
    assert!(postcard::from_bytes::<after::Entry>(&[1, 1, b'a']).is_err());
}

// @spec: record.enums-and-tuples
#[test]
fn enums_and_tuples_have_no_number_of_fields() {
    use crate::value::saved::SavedNode;
    let nodes = (
        SavedNode::Bool(true),
        [SavedNode::Tuple(3), SavedNode::Unit],
    );
    assert_eq!(postcard::to_allocvec(&nodes).unwrap(), [3, 1, 15, 3, 0]);
}

/// The items between the braces at `src[open..]`, without comments, attributes and white space, and where they end.
fn items(src: &str, open: usize) -> (Vec<String>, usize) {
    let (mut out, mut item, mut depth) = (Vec::new(), String::new(), 0);
    let mut end = src.len();
    for (at, line) in src[open..].split_inclusive('\n').scan(open, |at, l| {
        let here = *at;
        *at += l.len();
        Some((here, l))
    }) {
        let text = line.trim_start();
        if text.starts_with("//") || text.starts_with("#[") {
            continue;
        }
        for (i, c) in line.char_indices() {
            match c {
                '{' | '(' | '<' | '[' => depth += 1,
                '}' | ')' | '>' | ']' => depth -= 1,
                _ => {}
            }
            let edge = depth == 1 && (c == '{' && item.is_empty() || c == ',');
            if edge || depth == 0 {
                if !item.is_empty() {
                    let item = core::mem::take(&mut item);
                    let bare = item.trim_start_matches("pub(super)");
                    out.push(bare.strip_prefix("pub ").unwrap_or(bare).replace(' ', ""));
                }
                if depth == 0 {
                    end = at + i + 1;
                    return (out, end);
                }
            } else if !c.is_whitespace() || item == "pub" {
                item.push(c);
            }
        }
    }
    (out, end)
}

/// The records and the serialized enums of a source file, each as `name: item, item, …`.
fn layout_of(src: &str) -> Vec<(String, Vec<String>)> {
    let name_at = |at: usize| -> String {
        src[at..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect()
    };
    let mut out = Vec::new();
    for (at, _) in src.match_indices("record! {") {
        let start = at + src[at..].find("struct ").unwrap() + 7;
        let (mut fields, end) = items(src, start + src[start..].find('{').unwrap());
        if let Some(open) = src[end..].trim_start().strip_prefix("added ") {
            fields.extend(items(src, src.len() - open.len()).0);
        }
        out.push((name_at(start), fields));
    }
    for (at, _) in src.match_indices("enum ") {
        let derive = src[..at].rfind("#[derive(").map_or("", |d| &src[d..at]);
        if derive.contains("Serialize") && !derive.contains('}') {
            let start = at + 5;
            let (variants, _) = items(src, start + src[start..].find('{').unwrap());
            out.push((name_at(start), variants));
        }
    }
    out
}

struct Section {
    title: &'static str,
    version: u16,
    revision: u8,
    types: Vec<(String, Vec<String>)>,
}

fn sections() -> [Section; 2] {
    let body = layout_of(include_str!("../save/body.rs"));
    let prints = layout_of(include_str!("../save/prints.rs"));
    let replay = layout_of(include_str!("../save/replay.rs"));
    let own = layout_of(include_str!("../save/persistent.rs"));
    let shared = [
        layout_of(include_str!("../../value/saved.rs")),
        layout_of(include_str!("../../value/schema.rs")),
    ]
    .concat();
    let slice = body.iter().filter(|(n, _)| n == "SavedSlice").cloned();
    [
        Section {
            title: "save",
            version: save::FORMAT_VERSION,
            revision: save::REVISION,
            types: body
                .iter()
                .cloned()
                .chain(prints)
                .chain(replay)
                .chain(shared.clone())
                .collect(),
        },
        Section {
            title: "persistent",
            version: save::persistent::FORMAT_VERSION,
            revision: save::persistent::REVISION,
            types: slice.chain(own).chain(shared).collect(),
        },
    ]
}

/// `tests/compat/save_layout.txt` holds the layout of the last release (`BLESS=1` writes it; only when releasing, or while
/// the format version is not released yet). What is added after it goes to the end and raises the revision.
// @spec: record.append-only format.revision
#[test]
fn the_layout_only_grows_at_the_end_since_the_last_release() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/compat/save_layout.txt");
    // A packaged crate does not have the directory
    if !path.parent().unwrap().is_dir() {
        return;
    }
    let sections = sections();
    if std::env::var_os("BLESS").is_some_and(|v| v != "0" && !v.is_empty()) {
        let mut out = String::new();
        for s in &sections {
            out += &format!("[{} {}.{}]\n", s.title, s.version, s.revision);
            for (name, items) in &s.types {
                out += &format!("{name}\n");
                for i in items {
                    out += &format!("  {i}\n");
                }
            }
        }
        std::fs::write(&path, out).unwrap();
    }
    let recorded = std::fs::read_to_string(&path).unwrap();
    for s in &sections {
        assert!(s.types.len() > 10, "{}: {:?}", s.title, s.types);
        let (head, rest) = recorded
            .split_once(&format!("[{} ", s.title))
            .unwrap()
            .1
            .split_once("]\n")
            .unwrap();
        let (version, revision) = head.split_once('.').unwrap();
        // Another format version starts anew
        if version != s.version.to_string() {
            assert_eq!(s.revision, 0, "{}", s.title);
            continue;
        }
        let mut grown = false;
        let mut lines = rest.lines().take_while(|l| !l.starts_with('[')).peekable();
        while let Some(name) = lines.next() {
            let Some((_, now)) = s.types.iter().find(|(n, _)| n == name) else {
                panic!("{name} is gone: saves of the last release cannot be read");
            };
            let mut n = 0;
            while let Some(old) = lines.next_if(|l| l.starts_with("  ")) {
                assert_eq!(
                    now.get(n).map(String::as_str),
                    Some(old.trim_start()),
                    "{name}: only add at the end (or raise FORMAT_VERSION)"
                );
                n += 1;
            }
            grown |= now.len() > n;
        }
        let released: u8 = revision.parse().unwrap();
        let expected = released + u8::from(grown);
        assert_eq!(s.revision, expected, "{}: REVISION", s.title);
    }
}

// @spec: saved-flows.elem-type
#[test]
fn a_channel_keeps_the_type_of_its_values() {
    let reg = ui_registry(&[], |_| {});
    let prog = compile_ok(
        "label start {\n  let (tx, rx): (Sender<map<str, int>>, Receiver<map<str, int>>) = channel()\n  一 #a\n  tx.send(map { \"a\": 1 })\n  let m = rx.recv()\n  二 #b\n}\n",
        &reg,
    );
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    vm.run().unwrap();
    let (loaded, _) = Vm::load(&prog, &reg, VmConfig::default(), &vm.save().unwrap()).unwrap();
    let types = |vm: &Vm<'_>| -> Vec<String> {
        (vm.fibers.channels.values())
            .map(|c| c.elem_ty.as_ref().map_or("?".into(), |t| t.name()))
            .collect()
    };
    assert_eq!(types(&vm), ["map<str, int>"]);
    assert_eq!(types(&loaded), types(&vm));
}
