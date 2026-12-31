//! Small file system helpers shared by the engine.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf, Prefix};

use super::TEMP_SUFFIX;

/// Path of the temporary file used while writing `path`.
pub fn temp_path(path: &Path) -> PathBuf {
    let mut name: OsString = path.as_os_str().to_owned();
    name.push(TEMP_SUFFIX);
    PathBuf::from(name)
}

/// Writes a small file so that an interruption leaves either the old content or the new one.
pub fn write_atomic(path: &Path, content: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let temp = temp_path(path);
    let mut file = File::create(&temp)?;
    file.write_all(content.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temp, path)
}

/// Case-insensitive form of a name or path, as Windows compares them.
pub fn fold(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// Whether `path` is `base` or is located inside it, ignoring case.
pub fn is_within(path: &Path, base: &Path) -> bool {
    let fold_parts = |p: &Path| -> Vec<String> {
        p.components()
            .filter(|c| !matches!(c, Component::CurDir))
            .map(|c| match c {
                // `\\?\C:` and `C:` designate the same drive.
                Component::Prefix(prefix) => match prefix.kind() {
                    Prefix::Disk(d) | Prefix::VerbatimDisk(d) => {
                        format!("{}:", d.to_ascii_lowercase() as char)
                    }
                    _ => fold(Path::new(prefix.as_os_str())),
                },
                other => fold(Path::new(other.as_os_str())),
            })
            .collect()
    };
    fold_parts(path).starts_with(&fold_parts(base))
}

/// Form of an absolute path that is not limited to 260 characters on Windows.
#[cfg(windows)]
pub fn extended(path: &Path) -> PathBuf {
    let Ok(absolute) = std::path::absolute(path) else {
        return path.to_owned();
    };
    let kind = match absolute.components().next() {
        Some(Component::Prefix(prefix)) => prefix.kind(),
        _ => return absolute,
    };
    let (prefix, skip) = match kind {
        Prefix::Disk(_) => (r"\\?\", 0),
        Prefix::UNC(..) => (r"\\?\UNC\", 2),
        _ => return absolute,
    };
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    let rest: Vec<u16> = absolute.as_os_str().encode_wide().skip(skip).collect();
    let mut result = OsString::from(prefix);
    result.push(OsString::from_wide(&rest));
    PathBuf::from(result)
}

/// Form of an absolute path that is not limited to 260 characters on Windows.
#[cfg(not(windows))]
pub fn extended(path: &Path) -> PathBuf {
    path.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn within_compares_whole_components_ignoring_case() {
        assert!(is_within(Path::new("/Work/Quotes"), Path::new("/work")));
        assert!(is_within(Path::new("/work"), Path::new("/Work/")));
        assert!(!is_within(Path::new("/workshop"), Path::new("/work")));
        assert!(!is_within(Path::new("/work"), Path::new("/work/quotes")));
    }

    #[cfg(windows)]
    #[test]
    fn extended_paths() {
        assert_eq!(extended(Path::new(r"C:\a\b")), PathBuf::from(r"\\?\C:\a\b"));
        assert_eq!(
            extended(Path::new(r"\\server\share\a")),
            PathBuf::from(r"\\?\UNC\server\share\a")
        );
        assert!(is_within(Path::new(r"\\?\C:\a\b"), Path::new(r"c:\A")));
    }
}
