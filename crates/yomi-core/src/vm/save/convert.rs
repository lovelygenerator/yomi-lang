//! Reading saves and persistent data of older format versions: one step for each version, applied in the order of the
//! versions up to the current one.
//!
//! The step from version N is in its own file (`convert/save_N.rs`, `convert/persistent_N.rs`) and has its own copies of
//! the records of version N and N + 1, so it does not change when the current records do. A released step is not edited:
//! a new version adds a file and a line at the end of the list.

use alloc::borrow::Cow;

/// What a step reads and writes: the parts of the bytes, except what the container itself is made of.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Stored<'b> {
    /// The FNV-1a 64-bit hash of `schema`. A step that rewrites the schema table sets it too.
    pub schema_hash: u64,
    pub schema: Cow<'b, [u8]>,
    pub payload: Cow<'b, [u8]>,
}

/// The conversion from the format version `from` to the next one.
pub(crate) struct Step {
    pub from: u16,
    /// The last revision of `from`: bytes with a later one were not written by any release.
    pub revision: u8,
    /// `None` when the bytes are broken.
    pub run: for<'b> fn(Stored<'b>) -> Option<Stored<'b>>,
}

/// A format of bytes: what is written, and the steps from the older versions that can be read.
pub(crate) struct Format {
    pub magic: &'static [u8; 4],
    pub version: u16,
    pub revision: u8,
    /// In the order of the versions, from the oldest one that can be read.
    pub steps: &'static [Step],
}

impl Format {
    /// Checks, when compiling, that the steps are every version from `oldest` to the one before `version`. Raising the
    /// version without a step does not compile, unless `oldest` is raised too (older bytes can no longer be read).
    pub(crate) const fn new(
        magic: &'static [u8; 4],
        version: u16,
        revision: u8,
        oldest: u16,
        steps: &'static [Step],
    ) -> Format {
        assert!(
            oldest as usize + steps.len() == version as usize,
            "a format version has no step to the next one"
        );
        let mut i = 0;
        while i < steps.len() {
            assert!(
                steps[i].from as usize == oldest as usize + i,
                "the steps are not in the order of the versions"
            );
            i += 1;
        }
        Format {
            magic,
            version,
            revision,
            steps,
        }
    }

    /// The last revision and the steps for bytes of `version`. `None` if they cannot be read.
    pub(crate) fn steps_from(&self, version: u16) -> Option<(u8, &'static [Step])> {
        if version == self.version {
            return Some((self.revision, &[]));
        }
        let at = self.steps.iter().position(|s| s.from == version)?;
        Some((self.steps[at].revision, &self.steps[at..]))
    }
}

/// The steps of saves (`YOMS`).
pub(super) const SAVE_STEPS: &[Step] = &[];

/// The steps of persistent data (`YOMP`).
pub(super) const PERSISTENT_STEPS: &[Step] = &[];
