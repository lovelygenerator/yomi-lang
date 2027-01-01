//! Compiled programs as bytes (`Program::to_bytes`, `Program::from_bytes`).

use crate::prelude::*;

use super::save::convert::Format;
use super::save::{LoadError, LoadErrorKind, read_container, write_container};
use crate::host::registry::Registry;
use crate::program::Program;

/// Only the same version of yomi reads a compiled program, so there are no steps from older format versions.
const FORMAT: Format = Format::new(b"YOMC", 18, 0, 18, &[]);
/// The version of yomi a compiled program can be read by.
const YOMI_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The error of [`Program::to_bytes`]: the program is 4 GiB or more as bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProgramTooLarge;

impl core::fmt::Display for ProgramTooLarge {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("the compiled program is 4 GiB or more")
    }
}

impl core::error::Error for ProgramTooLarge {}

impl Program {
    /// Writes the program as bytes, for [`Program::from_bytes`] to read with the same version of yomi and a registry with
    /// the same declarations. `registry` has the declarations the program was compiled with (its fingerprint is written
    /// here and not at compiling, so compiling does not spend time on it). The same program gives the same bytes on every
    /// platform.
    ///
    /// # Errors
    ///
    /// [`ProgramTooLarge`] when the program is 4 GiB or more as bytes.
    pub fn to_bytes(&self, registry: &Registry) -> Result<Vec<u8>, ProgramTooLarge> {
        let mut body = Vec::new();
        body.extend_from_slice(&(YOMI_VERSION.len() as u32).to_le_bytes());
        body.extend_from_slice(YOMI_VERSION.as_bytes());
        body.extend_from_slice(&registry.fingerprint().to_le_bytes());
        // Every field can be written (values are written as nodes, maps in sorted order)
        let program = postcard::to_allocvec(self).expect("プログラムは直列化できる");
        body.extend_from_slice(&program);
        write_container(&FORMAT, 0, 0, &[], &body).ok_or(ProgramTooLarge)
    }

    /// Reads a program written by [`Program::to_bytes`]. `registry` must have the same declarations as the registry the
    /// program was compiled with. A program read back has no sources, so the REPL and evaluating expressions cannot use it.
    ///
    /// Whatever the bytes are, a program this returns never makes the host panic while running: an instruction that meets
    /// a value it cannot work with (a broken program) returns the runtime error [`crate::VmErrorKind::CorruptProgram`].
    ///
    /// # Errors
    ///
    /// `BadMagic`, `UnsupportedVersion`, `HeaderChecksumMismatch`, `UnsupportedFlags`, `UnsupportedRevision`, `LengthMismatch`,
    /// `ChecksumMismatch`, `VersionMismatch` (written by another version of yomi),
    /// `RegistryMismatch` (the registry's declarations differ), or `Corrupt` (the body cannot be read or does not hold
    /// together).
    pub fn from_bytes(bytes: &[u8], registry: &Registry) -> Result<Program, LoadError> {
        let corrupt = || LoadError::new(LoadErrorKind::Corrupt);
        let parts = read_container(bytes, &FORMAT)?;
        if parts.schema_version != 0 || parts.body.schema_hash != 0 || !parts.body.schema.is_empty()
        {
            return Err(corrupt());
        }
        let body = &*parts.body.payload;
        let (len, rest) = body.split_first_chunk::<4>().ok_or_else(corrupt)?;
        let len = u32::from_le_bytes(*len) as usize;
        if rest.len() < len {
            return Err(corrupt());
        }
        let (version, rest) = rest.split_at(len);
        let version = core::str::from_utf8(version).map_err(|_| corrupt())?;
        if version != YOMI_VERSION {
            return Err(LoadError::new(LoadErrorKind::VersionMismatch(
                version.to_string(),
            )));
        }
        let (fingerprint, rest) = rest.split_first_chunk::<8>().ok_or_else(corrupt)?;
        let fingerprint = u64::from_le_bytes(*fingerprint);
        if fingerprint != registry.fingerprint() {
            return Err(LoadError::new(LoadErrorKind::RegistryMismatch));
        }
        let (mut program, left): (Program, _) =
            postcard::take_from_bytes(rest).map_err(|_| corrupt())?;
        if !left.is_empty() || !crate::program::verify(&program) {
            return Err(corrupt());
        }
        program.make_derived();
        let schemas = super::save::make_schemas(&program, registry);
        if [&schemas.save, &schemas.persistent]
            .into_iter()
            .flatten()
            .any(|s| s.broken)
        {
            return Err(corrupt());
        }
        program.schemas = alloc::sync::Arc::new(schemas);
        Ok(program)
    }

    /// Makes what is not in the bytes, from the parts read.
    fn make_derived(&mut self) {
        self.value_names = crate::value::ValueNames::of(
            self.types.iter().chain(&self.old_types),
            &mut crate::value::NameCache::default(),
        );
        self.fn_defaults = self.make_fn_defaults();
        self.impl_bounds = self.make_impl_bounds();
        self.typed = self.make_typed();
        self.typed_labels = self.label_forms();
        self.mark_typed_loops();
        self.local_holds = self.make_local_holds();
        self.global_holds = self.make_global_holds();
    }

    /// A copy of the program that shares nothing with it that running it counts (strings, type names, constants), unlike
    /// [`Clone`], which shares the code.
    ///
    /// VMs that share one `Program` count the strings, `enum` values, function values and whole constants that scripts
    /// make from it in one place, so on several threads at once they slow each other down. A host that runs many VMs in
    /// parallel can make one copy for each thread, share it among the VMs of that thread ([`Vm::new_shared`](crate::Vm::new_shared)), and so avoid it. Making a copy takes about as long as reading the program from bytes.
    ///
    /// The copy behaves as the original does, and saves of one load with the other. An entry
    /// ([`Program::label_entry`], [`Program::fn_entry`]) works only with the program it was made from: make those of the
    /// copy from the copy.
    pub fn unshared(&self) -> Program {
        // The parts that the bytes leave out are named here; the others are read back as new values
        let bytes = postcard::to_allocvec(self).expect("a program can be written");
        let mut program: Program =
            postcard::from_bytes(&bytes).expect("what was just written can be read");
        program.label_transitions = self.label_transitions.clone();
        program.sources = self.sources.iter().cloned().collect();
        program.has_sources = self.has_sources;
        program.source_kinds = self.source_kinds.clone();
        program.library = self.library.clone();
        program.schemas = alloc::sync::Arc::new((*self.schemas).clone());
        program.make_derived();
        program
    }
}
