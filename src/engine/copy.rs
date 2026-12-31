//! Safe replacement of a file on the disk.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;

use super::fsutil::temp_path;
use super::report::Reason;

const CHUNK: usize = 1024 * 1024;

/// Steps of the replacement of a file, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Before each block written to the temporary file.
    Write,
    /// The temporary file is complete; the old version is about to be archived.
    Archive,
    /// The old version is archived; the new one is about to get its final name.
    Rename,
}

#[derive(Debug)]
pub enum CopyError {
    Cancelled,
    /// The source no longer exists.
    Vanished,
    /// The source cannot be read properly; the disk is not at fault.
    Source(Reason),
    /// Writing to the disk failed.
    Disk(io::Error),
}

/// Copies `source` to `target`. The version `replaces.0`, if any, is first moved to
/// `replaces.1`. `target` never holds an incomplete file. `step` returns `false` to cancel, and
/// `written` receives the size of each block.
pub fn copy_file(
    source: &Path,
    target: &Path,
    replaces: Option<(&Path, &Path)>,
    step: &dyn Fn(Step) -> bool,
    written: &mut dyn FnMut(u64),
) -> Result<(), CopyError> {
    let temp = temp_path(target);
    let result = write_temp(source, &temp, step, written)
        .and_then(|()| put_in_place(&temp, target, replaces, step));
    if result.is_err() {
        // Otherwise removed by the next backup.
        let _ = fs::remove_file(&temp);
    }
    result
}

fn write_temp(
    source: &Path,
    temp: &Path,
    step: &dyn Fn(Step) -> bool,
    written: &mut dyn FnMut(u64),
) -> Result<(), CopyError> {
    let source_error = |e: io::Error| match e.kind() {
        io::ErrorKind::NotFound => CopyError::Vanished,
        _ => CopyError::Source(Reason::from(&e)),
    };
    let state = || -> io::Result<_> {
        let metadata = fs::metadata(source)?;
        Ok((metadata.len(), metadata.modified()?))
    };

    let before = state().map_err(source_error)?;
    let mut input = File::open(source).map_err(source_error)?;
    let mut output = File::create(temp).map_err(CopyError::Disk)?;
    let mut buffer = vec![0; CHUNK.min(usize::try_from(before.0).unwrap_or(CHUNK)).max(1)];
    let mut total = 0;
    loop {
        if !step(Step::Write) {
            return Err(CopyError::Cancelled);
        }
        let count = match input.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => count,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(source_error(e)),
        };
        output.write_all(&buffer[..count]).map_err(CopyError::Disk)?;
        total += count as u64;
        written(count as u64);
    }
    if state().map_err(source_error)? != before || total != before.0 {
        return Err(CopyError::Source(Reason::ChangedDuringCopy));
    }
    output.set_modified(before.1).map_err(CopyError::Disk)?;
    output.sync_all().map_err(CopyError::Disk)
}

fn put_in_place(
    temp: &Path,
    target: &Path,
    replaces: Option<(&Path, &Path)>,
    step: &dyn Fn(Step) -> bool,
) -> Result<(), CopyError> {
    if !step(Step::Archive) {
        return Err(CopyError::Cancelled);
    }
    if let Some((old, archived)) = replaces {
        move_file(old, archived).map_err(CopyError::Disk)?;
    }
    // Cancelling here would only leave the copy incomplete for nothing.
    step(Step::Rename);
    fs::rename(temp, target).map_err(|e| {
        if let Some((old, archived)) = replaces {
            let _ = fs::rename(archived, old);
        }
        CopyError::Disk(e)
    })
}

/// Moves a file within the disk, creating the parent folders.
pub fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(from, to)
}
