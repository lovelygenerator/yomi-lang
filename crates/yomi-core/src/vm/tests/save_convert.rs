//! Steps from older format versions: each version has its own, and they run in order

use crate::prelude::*;
use crate::vm::LoadErrorKind;
use crate::vm::save::container::{read, write};
use crate::vm::save::convert::{Format, Step, Stored};
use crate::vm::save::reseal;

/// A step that shows it ran by adding its number to the payload. Payloads starting with `!` are broken for it.
fn mark(mut s: Stored<'_>, n: u8) -> Option<Stored<'_>> {
    if s.payload.first() == Some(&b'!') {
        return None;
    }
    s.payload.to_mut().push(n);
    Some(s)
}

const STEPS: &[Step] = &[
    Step {
        from: 3,
        revision: 2,
        run: |s| mark(s, 3),
    },
    Step {
        from: 4,
        revision: 0,
        run: |mut s| {
            s.schema = b"new".into();
            s.schema_hash = 9;
            mark(s, 4)
        },
    },
    Step {
        from: 5,
        revision: 1,
        run: |s| mark(s, 5),
    },
];
const FORMAT: Format = Format::new(b"YOMS", 6, 3, 3, STEPS);

fn bytes(version: u16, revision: u8, payload: &[u8]) -> Vec<u8> {
    let format = Format::new(b"YOMS", 6, revision, 6, &[]);
    let mut out = write(&format, 7, 1, b"old", payload).unwrap();
    out[4..6].copy_from_slice(&version.to_le_bytes());
    reseal(&mut out);
    out
}

fn payload(version: u16) -> Vec<u8> {
    let bytes = bytes(version, 0, b"p");
    read(&bytes, &FORMAT).unwrap().body.payload.into_owned()
}

// @spec: format.compat.steps
#[test]
fn steps_run_in_the_order_of_the_versions_from_the_one_of_the_bytes() {
    assert_eq!(payload(3), [b'p', 3, 4, 5]);
    assert_eq!(payload(4), [b'p', 4, 5]);
    assert_eq!(payload(5), [b'p', 5]);
    assert_eq!(payload(6), [b'p']);
}

#[test]
fn a_step_can_rewrite_the_schema_table_but_not_the_version_of_the_scripts() {
    let old = bytes(3, 0, b"p");
    let parts = read(&old, &FORMAT).unwrap();
    assert_eq!(
        (&*parts.body.schema, parts.body.schema_hash),
        (&b"new"[..], 9)
    );
    assert_eq!(parts.schema_version, 7);
    let last = bytes(5, 0, b"p");
    let parts = read(&last, &FORMAT).unwrap();
    assert_eq!(
        (&*parts.body.schema, parts.body.schema_hash),
        (&b"old"[..], 1)
    );
}

// @spec: format.revision.newer
#[test]
fn versions_and_revisions_without_a_step_are_not_read() {
    let kind = |version, revision, payload: &[u8]| {
        read(&bytes(version, revision, payload), &FORMAT)
            .map(|_| ())
            .map_err(|e| e.kind)
    };
    assert_eq!(kind(2, 0, b"p"), Err(LoadErrorKind::UnsupportedVersion(2)));
    assert_eq!(kind(7, 0, b"p"), Err(LoadErrorKind::UnsupportedVersion(7)));
    // The last revision is each version's own
    for (version, last) in [(3, 2), (4, 0), (5, 1), (6, 3)] {
        assert_eq!(kind(version, last, b"p"), Ok(()));
        assert_eq!(
            kind(version, last + 1, b"p"),
            Err(LoadErrorKind::UnsupportedRevision(last + 1))
        );
    }
    assert_eq!(kind(3, 0, b"!"), Err(LoadErrorKind::Corrupt));
    assert_eq!(kind(6, 0, b"!"), Ok(()));
}

#[test]
#[should_panic = "a format version has no step to the next one"]
fn a_version_without_a_step_is_refused() {
    Format::new(b"YOMS", 7, 0, 3, STEPS);
}

#[test]
#[should_panic = "the steps are not in the order of the versions"]
fn steps_out_of_order_are_refused() {
    Format::new(b"YOMS", 5, 0, 2, STEPS);
}
