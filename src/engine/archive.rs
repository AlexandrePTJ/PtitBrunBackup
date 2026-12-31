//! Dated folders holding replaced and deleted files.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime};

const STAMP: &str = "%Y-%m-%d_%H%M";
/// Length of a formatted stamp, such as `2026-12-31_1430`.
const STAMP_LEN: usize = 15;

/// Path of the archive folder of a backup started at `now`. It does not exist yet.
pub fn new_folder(archive_root: &Path, now: DateTime<Local>) -> PathBuf {
    let stamp = now.format(STAMP).to_string();
    let first = archive_root.join(&stamp);
    if !exists(&first) {
        return first;
    }
    (2u32..)
        .map(|n| archive_root.join(format!("{stamp}_{n}")))
        .find(|path| !exists(path))
        .expect("there is always a free number")
}

/// `false` also when the disk is gone, which the next write will report.
fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Deletes the dated folders older than `retention_days`. Anything else is left untouched. What
/// cannot be deleted is left for the next backup.
pub fn purge(archive_root: &Path, today: NaiveDate, retention_days: u32) {
    let Ok(list) = fs::read_dir(archive_root) else {
        return;
    };
    for item in list.flatten() {
        let is_dir = item.file_type().is_ok_and(|t| t.is_dir());
        let Some(date) = item.file_name().to_str().and_then(folder_date) else {
            continue;
        };
        if is_dir && (today - date).num_days() > i64::from(retention_days) {
            let _ = fs::remove_dir_all(item.path());
        }
    }
}

/// Date of an archive folder, if the name was produced by [`new_folder`].
fn folder_date(name: &str) -> Option<NaiveDate> {
    let (stamp, suffix) = name.split_at_checked(STAMP_LEN)?;
    let date = NaiveDateTime::parse_from_str(stamp, STAMP).ok()?;
    let suffix_ok = suffix.is_empty()
        || suffix
            .strip_prefix('_')
            .and_then(|n| n.parse::<u32>().ok().filter(|v| *v >= 2 && v.to_string() == n))
            .is_some();
    (suffix_ok && date.format(STAMP).to_string() == stamp).then_some(date.date())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn purge_boundaries_and_foreign_items() {
        let dir = tempfile::tempdir().unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let named = |days: i64, rest: &str| {
            format!("{}{rest}", (today - chrono::Duration::days(days)).format("%Y-%m-%d"))
        };
        let expired = [named(181, "_0900"), named(181, "_0900_2"), named(4000, "_2359")];
        let kept = [
            named(180, "_0900"),
            named(0, "_1430"),
            named(-400, "_0900"),
            named(500, "_0900 important"),
            named(500, "_0900_x"),
            named(500, "_0900_02"),
            named(500, "_9999"),
            named(500, ""),
            "Holidays".to_owned(),
        ];
        for name in expired.iter().chain(&kept) {
            fs::create_dir_all(dir.path().join(name).join("Documents")).unwrap();
            fs::write(dir.path().join(name).join("Documents/a.txt"), "a").unwrap();
        }
        let file = named(500, "_1000");
        fs::write(dir.path().join(&file), "a file, not a folder").unwrap();

        purge(dir.path(), today, 180);
        for name in &expired {
            assert!(!dir.path().join(name).exists(), "still there: {name}");
        }
        for name in kept.iter().chain([&file]) {
            assert!(dir.path().join(name).exists(), "deleted: {name}");
        }
    }

    #[test]
    fn folders_of_the_same_minute_are_distinct() {
        let dir = tempfile::tempdir().unwrap();
        let now = Local.with_ymd_and_hms(2026, 12, 31, 14, 30, 5).unwrap();
        for expected in ["2026-12-31_1430", "2026-12-31_1430_2", "2026-12-31_1430_3"] {
            let folder = new_folder(dir.path(), now);
            assert_eq!(folder, dir.path().join(expected));
            assert!(folder_date(expected).is_some());
            fs::create_dir(&folder).unwrap();
        }
    }
}
