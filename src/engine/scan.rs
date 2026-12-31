//! Listing of a folder, without following links.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;
use std::{fs, io};

use super::TEMP_SUFFIX;
use super::report::{Issue, Reason};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Dir,
    File { size: u64, modified: SystemTime },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Path relative to the scanned folder, with its actual case.
    pub path: PathBuf,
    pub kind: Kind,
}

/// Content of a folder. Keys are lowercase relative paths separated by `/`, so that names compare
/// as on Windows and a folder always comes before its content.
#[derive(Debug, Default)]
pub struct Tree {
    pub entries: BTreeMap<String, Entry>,
    /// Keys whose content is unknown: neither them nor what they contain may be considered
    /// missing. The empty key is the scanned folder itself.
    pub unknown: HashSet<String>,
    pub issues: Vec<Issue>,
    pub links: Vec<PathBuf>,
    /// Leftovers of an interrupted backup, with their size.
    pub temp_files: Vec<(PathBuf, u64)>,
}

impl Tree {
    /// Whether `key` or one of its parents could not be read.
    pub fn is_unknown(&self, key: &str) -> bool {
        if self.unknown.is_empty() {
            return false;
        }
        self.unknown.contains("")
            || self.unknown.contains(key)
            || key.match_indices('/').any(|(end, _)| self.unknown.contains(&key[..end]))
    }

    pub fn file_count(&self) -> usize {
        self.entries.values().filter(|e| matches!(e.kind, Kind::File { .. })).count()
    }
}

/// Lists the content of `root`. Stops early, with an incomplete result, if `cancel` is set.
pub fn scan(root: &Path, cancel: &AtomicBool) -> Tree {
    let mut tree = Tree::default();
    // Folders still to list: path and key, relative to the root.
    let mut pending = vec![(PathBuf::new(), String::new())];
    while let Some((dir, dir_key)) = pending.pop() {
        let full_dir = if dir_key.is_empty() { root.to_owned() } else { root.join(&dir) };
        let list = match fs::read_dir(&full_dir) {
            Ok(list) => list,
            Err(e) => {
                tree.issue(full_dir, dir_key, &e);
                continue;
            }
        };
        for item in list {
            if cancel.load(Ordering::Relaxed) {
                return tree;
            }
            let item = match item {
                Ok(item) => item,
                Err(e) => {
                    tree.issue(full_dir.clone(), dir_key.clone(), &e);
                    break;
                }
            };
            let name = item.file_name();
            let path = dir.join(&name);
            let folded = name.to_string_lossy().to_lowercase();
            let key =
                if dir_key.is_empty() { folded.clone() } else { format!("{dir_key}/{folded}") };
            // Does not follow links.
            let metadata = match item.metadata() {
                Ok(metadata) => metadata,
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    // Deleted since the folder was listed: the next backup will handle it.
                    tree.unknown.insert(key);
                    continue;
                }
                Err(e) => {
                    tree.issue(item.path(), key, &e);
                    continue;
                }
            };

            let file_type = metadata.file_type();
            let kind = if file_type.is_symlink() {
                tree.links.push(item.path());
                tree.unknown.insert(key);
                continue;
            } else if file_type.is_dir() {
                Kind::Dir
            } else if folded.ends_with(TEMP_SUFFIX) {
                tree.temp_files.push((item.path(), metadata.len()));
                continue;
            } else if file_type.is_file() {
                match metadata.modified() {
                    Ok(modified) => Kind::File { size: metadata.len(), modified },
                    Err(e) => {
                        tree.issue(item.path(), key, &e);
                        continue;
                    }
                }
            } else {
                tree.issues.push(Issue { path: item.path(), reason: Reason::Unsupported });
                tree.unknown.insert(key);
                continue;
            };
            if tree.entries.contains_key(&key) {
                tree.issues.push(Issue { path: item.path(), reason: Reason::CaseConflict });
                continue;
            }
            if kind == Kind::Dir {
                pending.push((path.clone(), key.clone()));
            }
            tree.entries.insert(key, Entry { path, kind });
        }
    }
    tree
}

impl Tree {
    fn issue(&mut self, path: PathBuf, key: String, error: &io::Error) {
        self.issues.push(Issue { path, reason: error.into() });
        self.unknown.insert(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(tree: &Tree) -> Vec<&str> {
        tree.entries.keys().map(String::as_str).collect()
    }

    fn scan_all(root: &Path) -> Tree {
        scan(root, &AtomicBool::new(false))
    }

    #[test]
    fn lists_files_and_empty_folders() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("Sub/Empty")).unwrap();
        fs::write(dir.path().join("Sub/File.TXT"), "abc").unwrap();
        let tree = scan_all(dir.path());
        assert_eq!(keys(&tree), ["sub", "sub/empty", "sub/file.txt"]);
        let file = &tree.entries["sub/file.txt"];
        assert_eq!(file.path, Path::new("Sub").join("File.TXT"));
        assert!(matches!(file.kind, Kind::File { size: 3, .. }));
        assert!(tree.issues.is_empty());
    }

    #[test]
    fn temporary_files_are_set_apart() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(format!("a.txt{TEMP_SUFFIX}")), "abcd").unwrap();
        let tree = scan_all(dir.path());
        assert!(tree.entries.is_empty());
        assert_eq!(tree.temp_files.len(), 1);
        assert_eq!(tree.temp_files[0].1, 4);
    }

    #[cfg(unix)]
    #[test]
    fn looping_link_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        std::os::unix::fs::symlink(dir.path(), dir.path().join("sub/loop")).unwrap();
        let tree = scan_all(dir.path());
        assert_eq!(keys(&tree), ["sub"]);
        assert_eq!(tree.links, [dir.path().join("sub/loop")]);
        assert!(tree.is_unknown("sub/loop/anything"));
    }

    /// `mklink /J` needs no privilege, unlike symbolic links.
    #[cfg(windows)]
    #[test]
    fn looping_junction_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("loop");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([&link, &dir.path().to_owned()])
            .status()
            .unwrap();
        assert!(status.success());
        let tree = scan_all(dir.path());
        assert!(tree.entries.is_empty());
        assert_eq!(tree.links, [link]);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_subfolder_is_unknown_not_empty() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("secret");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("a.txt"), "a").unwrap();
        fs::set_permissions(&sub, fs::Permissions::from_mode(0o000)).unwrap();
        let tree = scan_all(dir.path());
        fs::set_permissions(&sub, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(tree.issues, [Issue { path: sub, reason: Reason::AccessDenied }]);
        assert!(tree.is_unknown("secret/a.txt"));
        assert!(!tree.is_unknown("secretary"));
    }

    #[cfg(unix)]
    #[test]
    fn names_differing_only_by_case_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "1").unwrap();
        fs::write(dir.path().join("A.txt"), "2").unwrap();
        let tree = scan_all(dir.path());
        assert_eq!(tree.entries.len(), 1);
        assert_eq!(tree.issues[0].reason, Reason::CaseConflict);
    }

    #[test]
    fn folder_that_cannot_be_listed_is_entirely_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let tree = scan_all(&dir.path().join("missing"));
        assert!(tree.is_unknown("anything"));
    }
}
