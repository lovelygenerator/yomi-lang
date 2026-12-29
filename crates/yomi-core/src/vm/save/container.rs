//! The container of saves, persistent data and compiled programs: a 32-byte header, the schema table, the payload and a
//! footer CRC-32.

use super::convert::{Format, Stored};
use super::*;

/// The length of the header.
pub(crate) const HEADER_LEN: usize = 32;

/// CRC-32 (IEEE 802.3).
pub(crate) fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= u32::from(b);
        for _ in 0..8 {
            c = if c & 1 != 0 {
                (c >> 1) ^ 0xEDB8_8320
            } else {
                c >> 1
            };
        }
    }
    !c
}

/// Makes the lengths and both checksums of a container match its bytes again (for tests that edit saves).
#[cfg(test)]
pub(crate) fn reseal(bytes: &mut [u8]) {
    if bytes.len() < HEADER_LEN + 4 {
        return;
    }
    let n = bytes.len() - 4;
    let schema_len = u32::from_le_bytes(bytes[20..24].try_into().unwrap()) as usize;
    if let Some(payload) = (n - HEADER_LEN).checked_sub(schema_len) {
        bytes[24..28].copy_from_slice(&(payload as u32).to_le_bytes());
    }
    let head = crc32(&bytes[..28]);
    bytes[28..32].copy_from_slice(&head.to_le_bytes());
    let foot = crc32(&bytes[HEADER_LEN..n]);
    bytes[n..].copy_from_slice(&foot.to_le_bytes());
}

/// What a byte string holds, by its magic.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataKind {
    /// A save (`YOMS`).
    Save,
    /// Persistent data (`YOMP`).
    Persistent,
    /// A compiled program (`YOMC`).
    Compiled,
}

impl DataKind {
    fn of(magic: &[u8]) -> Option<DataKind> {
        match magic {
            b"YOMS" => Some(DataKind::Save),
            b"YOMP" => Some(DataKind::Persistent),
            b"YOMC" => Some(DataKind::Compiled),
            _ => None,
        }
    }
}

/// The header of a save, persistent data or a compiled program (the first 32 bytes; `spec/host/04-save/`, 4.2).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaveHeader {
    /// What the bytes hold (by the magic).
    pub kind: DataKind,
    /// The format version (the layout of the bytes), as read.
    pub format_version: u16,
    /// The flags, as read (all 0 in the current format).
    pub flags: u8,
    /// The revision of the format version, as read: raised when fields are added that older versions of yomi do not know. The
    /// bytes can be loaded by a version of yomi that writes this revision or a later one.
    pub revision: u8,
    /// The schema version of the scripts that wrote it (0 for compiled programs).
    pub schema_version: u32,
    /// The FNV-1a 64-bit hash of the schema table (0 for compiled programs). Compare it with
    /// [`Program::save_schema_hash`](crate::Program::save_schema_hash) or
    /// [`Program::persistent_schema_hash`](crate::Program::persistent_schema_hash).
    pub schema_hash: u64,
    /// The length of the schema table in bytes.
    pub schema_len: u32,
    /// The length of the payload in bytes.
    pub payload_len: u32,
}

impl SaveHeader {
    /// Reads the header from the first 32 bytes, checking only the magic (`BadMagic`) and the header checksum
    /// (`HeaderChecksumMismatch`). Only the first 32 bytes are needed.
    pub fn read(bytes: &[u8]) -> Result<SaveHeader, LoadError> {
        let Some(kind) = bytes.get(..4).and_then(DataKind::of) else {
            return fail(LoadErrorKind::BadMagic);
        };
        if bytes.len() < HEADER_LEN {
            return fail(LoadErrorKind::BadMagic);
        }
        if crc32(&bytes[..28]) != u32_at(bytes, 28) {
            return fail(LoadErrorKind::HeaderChecksumMismatch);
        }
        Ok(SaveHeader {
            kind,
            format_version: u16::from_le_bytes([bytes[4], bytes[5]]),
            flags: bytes[6],
            revision: bytes[7],
            schema_version: u32_at(bytes, 8),
            schema_hash: u64::from_le_bytes(bytes[12..20].try_into().expect("8 バイト")),
            schema_len: u32_at(bytes, 20),
            payload_len: u32_at(bytes, 24),
        })
    }
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4 バイト"))
}

/// What a byte string whose container was checked holds, in the layout of the current format version.
pub(crate) struct Parts<'b> {
    pub schema_version: u32,
    pub body: Stored<'b>,
}

/// Writes the container. `None` if the schema table or the payload is 4 GiB or more.
pub(crate) fn write(
    format: &Format,
    schema_version: u32,
    schema_hash: u64,
    schema: &[u8],
    payload: &[u8],
) -> Option<Vec<u8>> {
    let schema_len = u32::try_from(schema.len()).ok()?;
    let payload_len = u32::try_from(payload.len()).ok()?;
    let mut out = Vec::with_capacity(HEADER_LEN + schema.len() + payload.len() + 4);
    out.extend_from_slice(format.magic);
    out.extend_from_slice(&format.version.to_le_bytes());
    out.extend_from_slice(&[0, format.revision]);
    out.extend_from_slice(&schema_version.to_le_bytes());
    out.extend_from_slice(&schema_hash.to_le_bytes());
    out.extend_from_slice(&schema_len.to_le_bytes());
    out.extend_from_slice(&payload_len.to_le_bytes());
    let header_crc = crc32(&out);
    out.extend_from_slice(&header_crc.to_le_bytes());
    out.extend_from_slice(schema);
    out.extend_from_slice(payload);
    let footer = crc32(&out[HEADER_LEN..]);
    out.extend_from_slice(&footer.to_le_bytes());
    Some(out)
}

/// Checks the container (magic, format version, header checksum, flags, revision, length and footer, in that order) and
/// returns its parts, converted to the current format version.
pub(crate) fn read<'b>(bytes: &'b [u8], format: &Format) -> Result<Parts<'b>, LoadError> {
    if bytes.len() < HEADER_LEN || &bytes[..4] != format.magic {
        return fail(LoadErrorKind::BadMagic);
    }
    let found = u16::from_le_bytes([bytes[4], bytes[5]]);
    let Some((revision, steps)) = format.steps_from(found) else {
        return fail(LoadErrorKind::UnsupportedVersion(u32::from(found)));
    };
    let header = SaveHeader::read(bytes)?;
    if header.flags != 0 {
        return fail(LoadErrorKind::UnsupportedFlags(header.flags));
    }
    if header.revision > revision {
        return fail(LoadErrorKind::UnsupportedRevision(header.revision));
    }
    let total =
        HEADER_LEN as u64 + 4 + u64::from(header.schema_len) + u64::from(header.payload_len);
    if bytes.len() as u64 != total {
        return fail(LoadErrorKind::LengthMismatch);
    }
    let schema_end = HEADER_LEN + header.schema_len as usize;
    let body_end = schema_end + header.payload_len as usize;
    if crc32(&bytes[HEADER_LEN..body_end]) != u32_at(bytes, body_end) {
        return fail(LoadErrorKind::ChecksumMismatch);
    }
    let mut body = Stored {
        schema_hash: header.schema_hash,
        schema: bytes[HEADER_LEN..schema_end].into(),
        payload: bytes[schema_end..body_end].into(),
    };
    for step in steps {
        body = match (step.run)(body) {
            Some(next) => next,
            None => return fail(LoadErrorKind::Corrupt),
        };
    }
    Ok(Parts {
        schema_version: header.schema_version,
        body,
    })
}
