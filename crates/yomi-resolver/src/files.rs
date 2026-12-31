//! Writing the files of a project that others may have written: never through a symbolic link, which may point outside
//! the project.

#![expect(clippy::disallowed_methods, reason = "the place that writes")]

use std::io::Write;
use std::path::Path;

/// Writes `bytes` to a new file at `path`. Fails if anything is there, a symbolic link to nothing included.
pub fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(bytes)
}

/// Writes `bytes` to the file that the user named on the command line. As [`replace`], but a device or a pipe
/// (`/dev/stdout`) is written to.
pub fn output(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let device = ["/dev", "/proc"].iter().any(|d| path.starts_with(d))
        || std::fs::symlink_metadata(path)
            .is_ok_and(|m| !(m.is_file() || m.is_dir() || m.is_symlink()));
    if device {
        std::fs::write(path, bytes)
    } else {
        replace(path, bytes)
    }
}

/// Puts a file with `bytes` at `path`, replacing what is there (a symbolic link itself, not what it points to). Written
/// next to it first and renamed, so a failure leaves the old file. The permissions of a file that is replaced are kept.
pub fn replace(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.yomi-{}.tmp", std::process::id()));
    // What a process of the same number left, or a link put there beforehand
    let _ = std::fs::remove_file(&tmp);
    let written = write_new(&tmp, bytes)
        .and_then(|()| match std::fs::symlink_metadata(path) {
            Ok(m) if m.is_file() => std::fs::set_permissions(&tmp, m.permissions()),
            _ => Ok(()),
        })
        .and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}
