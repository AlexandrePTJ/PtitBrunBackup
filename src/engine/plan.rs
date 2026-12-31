//! Comparison of a source folder with its copy.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use super::scan::{Entry, Kind, Tree};

/// FAT32 and exFAT do not store precise dates.
const DATE_TOLERANCE: Duration = Duration::from_secs(2);
/// Below this number of files, a change is never considered massive.
const MASSIVE_MIN_FILES: usize = 50;
/// Share of the existing copy above which a change is massive.
const MASSIVE_PERCENT: usize = 30;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCopy {
    /// Relative path in the source.
    pub path: PathBuf,
    pub size: u64,
    /// Relative path of the version to archive first.
    pub replaces: Option<PathBuf>,
}

/// What must be done to bring the copy of one folder up to date. Paths are relative.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct FolderPlan {
    /// Files to archive because they are gone from the source.
    pub removals: Vec<PathBuf>,
    /// Folders to delete once empty, deepest first.
    pub removed_dirs: Vec<PathBuf>,
    /// Folders to create, parents first.
    pub new_dirs: Vec<PathBuf>,
    pub copies: Vec<FileCopy>,
    /// Number of files in the existing copy.
    pub existing_files: usize,
    /// The source has no file left although the copy has some.
    pub source_emptied: bool,
}

impl FolderPlan {
    pub fn bytes(&self) -> u64 {
        self.copies.iter().map(|c| c.size).sum()
    }

    /// Number of existing files that would be replaced or removed.
    pub fn affected_files(&self) -> usize {
        self.removals.len() + self.copies.iter().filter(|c| c.replaces.is_some()).count()
    }

    /// Whether the user must confirm before going on.
    pub fn is_massive(&self) -> bool {
        let affected = self.affected_files();
        self.source_emptied
            || (affected >= MASSIVE_MIN_FILES
                && affected * 100 > self.existing_files * MASSIVE_PERCENT)
    }
}

pub fn compare(source: &Tree, copy: &Tree) -> FolderPlan {
    let mut plan = FolderPlan { existing_files: copy.file_count(), ..FolderPlan::default() };
    plan.source_emptied =
        plan.existing_files > 0 && source.file_count() == 0 && source.unknown.is_empty();

    for (key, old) in &copy.entries {
        if source.is_unknown(key) {
            continue;
        }
        let kept = source.entries.get(key).is_some_and(|new| same_type(new, old));
        if !kept {
            match old.kind {
                Kind::Dir => plan.removed_dirs.push(old.path.clone()),
                Kind::File { .. } => plan.removals.push(old.path.clone()),
            }
        }
    }
    plan.removed_dirs.reverse();

    for (key, new) in &source.entries {
        if copy.is_unknown(key) {
            continue;
        }
        let old = copy.entries.get(key).filter(|old| same_type(new, old));
        match (new.kind, old) {
            (Kind::Dir, None) => plan.new_dirs.push(new.path.clone()),
            (Kind::Dir, Some(_)) => {}
            (Kind::File { size, .. }, old) => {
                if old.is_none_or(|old| differs(new.kind, old.kind)) {
                    plan.copies.push(FileCopy {
                        path: new.path.clone(),
                        size,
                        replaces: old.map(|old| old.path.clone()),
                    });
                }
            }
        }
    }
    plan
}

fn same_type(a: &Entry, b: &Entry) -> bool {
    (a.kind == Kind::Dir) == (b.kind == Kind::Dir)
}

fn differs(a: Kind, b: Kind) -> bool {
    match (a, b) {
        (Kind::File { size: s1, modified: m1 }, Kind::File { size: s2, modified: m2 }) => {
            s1 != s2 || distance(m1, m2) > DATE_TOLERANCE
        }
        _ => a != b,
    }
}

fn distance(a: SystemTime, b: SystemTime) -> Duration {
    a.duration_since(b).unwrap_or_else(|e| e.duration())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(items: &[(&str, Option<(u64, u64)>)]) -> Tree {
        let mut tree = Tree::default();
        for (path, file) in items {
            let kind = match file {
                None => Kind::Dir,
                Some((size, millis)) => Kind::File {
                    size: *size,
                    modified: SystemTime::UNIX_EPOCH + Duration::from_millis(*millis),
                },
            };
            tree.entries.insert(path.to_lowercase(), Entry { path: path.into(), kind });
        }
        tree
    }

    fn files(count: usize, size: u64) -> Tree {
        let names: Vec<String> = (0..count).map(|n| format!("f{n}")).collect();
        let items: Vec<_> = names.iter().map(|n| (n.as_str(), Some((size, 0)))).collect();
        tree(&items)
    }

    #[test]
    fn identical_trees_need_nothing() {
        let a = tree(&[("d", None), ("d/f", Some((1, 10_000)))]);
        let plan = compare(&a, &a);
        assert_eq!(plan, FolderPlan { existing_files: 1, ..FolderPlan::default() });
    }

    #[test]
    fn dates_within_two_seconds_are_equal() {
        let old = tree(&[("f", Some((1, 10_000)))]);
        for millis in [8_000, 12_000] {
            assert!(compare(&tree(&[("f", Some((1, millis)))]), &old).copies.is_empty());
        }
        for millis in [7_999, 12_001] {
            assert_eq!(compare(&tree(&[("f", Some((1, millis)))]), &old).copies.len(), 1);
        }
    }

    #[test]
    fn addition_modification_and_deletion() {
        let new = tree(&[("New", None), ("New/a", Some((5, 0))), ("b", Some((7, 0)))]);
        let old = tree(&[
            ("b", Some((6, 0))),
            ("Gone", None),
            ("Gone/x", None),
            ("Gone/c", Some((1, 0))),
        ]);
        let plan = compare(&new, &old);
        assert_eq!(plan.new_dirs, [PathBuf::from("New")]);
        assert_eq!(
            plan.copies,
            [
                FileCopy { path: "b".into(), size: 7, replaces: Some("b".into()) },
                FileCopy { path: "New/a".into(), size: 5, replaces: None },
            ]
        );
        assert_eq!(plan.removals, [PathBuf::from("Gone/c")]);
        assert_eq!(plan.removed_dirs, [PathBuf::from("Gone/x"), PathBuf::from("Gone")]);
        assert_eq!(plan.bytes(), 12);
    }

    #[test]
    fn names_differing_by_case_are_the_same_file() {
        let new = tree(&[("Report.DOCX", Some((1, 0)))]);
        let old = tree(&[("report.docx", Some((1, 0)))]);
        let plan = compare(&new, &old);
        assert!(plan.copies.is_empty() && plan.removals.is_empty());
    }

    #[test]
    fn file_replaced_by_a_folder_and_conversely() {
        let as_file = tree(&[("a", Some((1, 0)))]);
        let as_dir = tree(&[("a", None), ("a/b", Some((2, 0)))]);
        let plan = compare(&as_dir, &as_file);
        assert_eq!(plan.removals, [PathBuf::from("a")]);
        assert_eq!(plan.new_dirs, [PathBuf::from("a")]);
        let plan = compare(&as_file, &as_dir);
        assert_eq!(plan.removals, [PathBuf::from("a/b")]);
        assert_eq!(plan.removed_dirs, [PathBuf::from("a")]);
        assert_eq!(plan.copies[0].replaces, None);
    }

    #[test]
    fn two_disks_of_different_ages_get_their_own_plan() {
        let source = tree(&[("a", Some((2, 0))), ("b", Some((1, 0)))]);
        let recent = tree(&[("a", Some((2, 0)))]);
        let old = tree(&[("a", Some((1, 0))), ("z", Some((1, 0)))]);
        assert_eq!(compare(&source, &recent).copies.len(), 1);
        let plan = compare(&source, &old);
        assert_eq!(plan.copies.len(), 2);
        assert_eq!(plan.removals.len(), 1);
    }

    #[test]
    fn unknown_content_is_never_removed() {
        let mut source = tree(&[("d", None)]);
        source.unknown.insert("d".into());
        let copy = tree(&[("d", None), ("d/f", Some((1, 0))), ("g", Some((1, 0)))]);
        let plan = compare(&source, &copy);
        assert_eq!(plan.removals, [PathBuf::from("g")]);
        assert!(plan.removed_dirs.is_empty());
        assert!(!plan.source_emptied);
    }

    #[test]
    fn massive_change_thresholds() {
        // 50 files are needed, even if everything changes.
        assert!(!compare(&files(49, 2), &files(49, 1)).is_massive());
        assert!(compare(&files(50, 2), &files(50, 1)).is_massive());
        // More than 30%: 60 of 200 is not massive, 61 is.
        let plan = |affected| FolderPlan {
            removals: vec![PathBuf::new(); affected],
            existing_files: 200,
            ..FolderPlan::default()
        };
        assert!(!plan(60).is_massive());
        assert!(plan(61).is_massive());
        // New files do not count.
        assert!(!compare(&files(500, 1), &files(10, 1)).is_massive());
    }

    #[test]
    fn emptied_source_is_massive_whatever_the_count() {
        assert!(compare(&tree(&[("d", None)]), &files(1, 1)).is_massive());
        assert!(!compare(&Tree::default(), &Tree::default()).is_massive());
    }
}
