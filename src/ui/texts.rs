//! Turns typed values into text, in the current language.

use chrono::{DateTime, Local};
use slint::SharedString;

use super::{Outcome, Texts};
use crate::engine::config::FolderRejection;
use crate::engine::report::{DiskReport, Failure, Reason};
use crate::engine::run::MassiveChange;

fn count(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

/// Same units as Windows, where a kilobyte is 1024 bytes.
pub fn size(texts: &Texts, bytes: u64) -> SharedString {
    if bytes < 1024 {
        return texts.invoke_bytes(bytes as i32);
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    // 999.5 would be displayed as 1000.
    while value >= 999.5 && unit < 3 {
        value /= 1024.0;
        unit += 1;
    }
    let rounded = if value < 10.0 { (value * 10.0).round() / 10.0 } else { value.round() } as f32;
    match unit {
        0 => texts.invoke_kilobytes(rounded),
        1 => texts.invoke_megabytes(rounded),
        2 => texts.invoke_gigabytes(rounded),
        _ => texts.invoke_terabytes(rounded),
    }
}

/// How long ago a backup took place, in calendar days.
pub fn age(texts: &Texts, date: Option<DateTime<Local>>, now: DateTime<Local>) -> SharedString {
    let Some(date) = date else {
        return texts.invoke_never();
    };
    let days = i32::try_from((now.date_naive() - date.date_naive()).num_days()).unwrap_or(i32::MAX);
    match days {
        ..=0 => texts.invoke_today(),
        1 => texts.invoke_yesterday(),
        2..=13 => texts.invoke_days_ago(days),
        14..=59 => texts.invoke_weeks_ago(days / 7),
        _ => texts.invoke_months_ago(days / 30),
    }
}

fn reason(texts: &Texts, reason: Reason) -> SharedString {
    match reason {
        Reason::Locked => texts.invoke_locked(),
        Reason::AccessDenied => texts.invoke_access_denied(),
        Reason::ChangedDuringCopy => texts.invoke_changed_during_copy(),
        Reason::TooLarge => texts.invoke_too_large(),
        Reason::CaseConflict => texts.invoke_case_conflict(),
        Reason::Unsupported => texts.invoke_unsupported(),
        Reason::Other(None) => texts.invoke_other_error(),
        Reason::Other(Some(code)) => texts.invoke_other_error_code(code.to_string().into()),
    }
}

/// One-sentence result of the backup of a disk.
pub fn summary(texts: &Texts, report: &DiskReport) -> (Outcome, SharedString) {
    let Some(failure) = report.failure else {
        return if report.is_success() {
            (Outcome::Success, texts.invoke_success())
        } else {
            let missed = report.issues.len() + report.missing_folders.len();
            (Outcome::Warning, texts.invoke_files_not_copied(count(missed)))
        };
    };
    let text = match failure {
        Failure::DiskLost => texts.invoke_disk_lost(),
        Failure::NotEnoughSpace { missing_bytes } => {
            texts.invoke_not_enough_space(size(texts, missing_bytes))
        }
        Failure::DiskFull => texts.invoke_disk_full(),
        Failure::Refused => texts.invoke_refused(),
        Failure::Cancelled => texts.invoke_cancelled(),
        Failure::NoFolderFound => texts.invoke_no_folder_found(),
        Failure::NotWritable(why) => texts.invoke_not_writable(reason(texts, why)),
    };
    (Outcome::Failure, text)
}

/// Everything worth knowing beyond the summary, one line per item.
pub fn details(texts: &Texts, report: &DiskReport) -> Vec<SharedString> {
    let line = |path: &std::path::Path, reason| {
        texts.invoke_detail(path.to_string_lossy().as_ref().into(), reason)
    };
    let missing = report.missing_folders.iter().map(|p| line(p, texts.invoke_folder_not_found()));
    let issues = report.issues.iter().map(|i| line(&i.path, reason(texts, i.reason)));
    let links = report.links.iter().map(|p| line(p, texts.invoke_link_ignored()));
    missing.chain(issues).chain(links).collect()
}

pub fn massive_change(texts: &Texts, change: &MassiveChange) -> SharedString {
    let folder = change.folder.to_string_lossy().as_ref().into();
    if change.source_emptied {
        texts.invoke_emptied_folder(folder)
    } else {
        texts.invoke_massive_folder(
            folder,
            change.affected_files.to_string().into(),
            change.existing_files.to_string().into(),
        )
    }
}

pub fn rejection(
    texts: &Texts,
    folder: &std::path::Path,
    rejection: &FolderRejection,
) -> SharedString {
    let text = |path: &std::path::Path| SharedString::from(path.to_string_lossy().as_ref());
    match rejection {
        FolderRejection::AlreadyCovered { by } => {
            texts.invoke_already_covered(text(folder), text(by))
        }
        FolderRejection::Contains { folder: inner } => {
            texts.invoke_contains_folder(text(folder), text(inner))
        }
        FolderRejection::OnBackupDisk => texts.invoke_on_backup_disk(text(folder)),
        FolderRejection::InvalidPath => texts.invoke_invalid_path(text(folder)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::report::Issue;
    use crate::ui::MainWindow;
    use slint::ComponentHandle;

    /// Runs `check` with the texts in English, then in French.
    fn in_both_languages(check: impl Fn(&Texts, bool)) {
        i_slint_backend_testing::init_no_event_loop();
        let window = MainWindow::new().unwrap();
        for language in ["en", "fr"] {
            slint::select_bundled_translation(language).unwrap();
            check(&window.global::<Texts>(), language == "fr");
        }
    }

    fn report(issues: usize) -> DiskReport {
        DiskReport {
            volume_id: String::new(),
            name: String::new(),
            failure: None,
            issues: vec![Issue { path: "a.txt".into(), reason: Reason::Locked }; issues],
            missing_folders: Vec::new(),
            links: Vec::new(),
            copied_files: 0,
            archived_files: 0,
        }
    }

    #[test]
    fn results_with_zero_one_and_several_items() {
        in_both_languages(|texts, french| {
            let expected = if french {
                [
                    "Sauvegarde réussie.",
                    "Sauvegarde terminée, mais 1 élément n’a pas été copié.",
                    "Sauvegarde terminée, mais 2 éléments n’ont pas été copiés.",
                ]
            } else {
                [
                    "Backup successful.",
                    "Backup finished, but 1 item was not copied.",
                    "Backup finished, but 2 items were not copied.",
                ]
            };
            for (issues, text) in expected.into_iter().enumerate() {
                assert_eq!(summary(texts, &report(issues)).1, text);
            }
            let zero = if french { "0 octet" } else { "0 bytes" };
            assert_eq!(size(texts, 0), zero);
        });
    }

    #[test]
    fn sizes() {
        in_both_languages(|texts, french| {
            let expected = if french {
                ["1 octet", "1023 octets", "1,5 Ko", "410 Go", "1 To"]
            } else {
                ["1 byte", "1023 bytes", "1.5 KB", "410 GB", "1 TB"]
            };
            for (bytes, text) in [1, 1023, 1536, 410 << 30, 1023 << 30].into_iter().zip(expected) {
                assert_eq!(size(texts, bytes), text);
            }
        });
    }

    #[test]
    fn ages() {
        in_both_languages(|texts, french| {
            let now = Local::now();
            let ago = |days| age(texts, Some(now - chrono::Duration::days(days)), now);
            let expected = if french {
                ["aujourd’hui", "hier", "il y a 6 jours", "il y a 3 semaines", "il y a 2 mois"]
            } else {
                ["today", "yesterday", "6 days ago", "3 weeks ago", "2 months ago"]
            };
            for (days, text) in [0, 1, 6, 21, 65].into_iter().zip(expected) {
                assert_eq!(ago(days), text);
            }
            assert_eq!(ago(-3), expected[0]);
            assert_eq!(age(texts, None, now), if french { "jamais" } else { "never" });
        });
    }

    /// No failure nor reason may come out empty or identical in both languages.
    #[test]
    fn every_error_is_translated() {
        let reasons = [
            Reason::Locked,
            Reason::AccessDenied,
            Reason::ChangedDuringCopy,
            Reason::TooLarge,
            Reason::CaseConflict,
            Reason::Unsupported,
            Reason::Other(None),
            Reason::Other(Some(5)),
        ];
        let failures = [
            Failure::DiskLost,
            Failure::NotEnoughSpace { missing_bytes: 3 << 30 },
            Failure::DiskFull,
            Failure::Refused,
            Failure::Cancelled,
            Failure::NoFolderFound,
            Failure::NotWritable(Reason::AccessDenied),
        ];
        let all = std::cell::RefCell::new(Vec::new());
        in_both_languages(|texts, _| {
            let mut list: Vec<_> = reasons.iter().map(|r| reason(texts, *r)).collect();
            list.extend(
                failures
                    .iter()
                    .map(|f| summary(texts, &DiskReport { failure: Some(*f), ..report(0) }).1),
            );
            all.borrow_mut().push(list);
        });
        let all = all.borrow();
        for (english, french) in all[0].iter().zip(&all[1]) {
            assert!(!english.is_empty() && !french.is_empty());
            assert_ne!(english, french);
        }
        assert!(all[1][9].contains("Il manque 3 Go"), "{}", all[1][9]);
    }
}
