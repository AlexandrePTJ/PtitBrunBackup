//! Turns typed values into text, in the current language.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

use chrono::{DateTime, Local};
use slint::SharedString;

use super::screen::{
    BackupResult, Copying, Date, DiskResult, Extent, Next, Screen, Updated, Verdict, listed,
};
use super::{ActionButton, Card, CardIcon, Command, ListRow, Picture, ReviewRow, Texts};
use crate::engine::config::FolderRejection;
use crate::engine::report::{DiskReport, Failure, Reason};
use crate::engine::run::{DiskSummary, FolderSummary, MassiveChange};
use crate::platform::Volume;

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

/// With a separator between thousands, as in 1,038.
fn number(texts: &Texts, n: usize) -> SharedString {
    let digits = n.to_string();
    let separator = texts.invoke_thousands_separator();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push_str(&separator);
        }
        text.push(digit);
    }
    text.into()
}

pub fn disk_name(texts: &Texts, name: &str) -> SharedString {
    if name.is_empty() { texts.invoke_unnamed_disk() } else { name.into() }
}

/// Name and drive letter, kept on the same line.
pub fn volume_label(texts: &Texts, volume: &Volume) -> SharedString {
    slint::format!("{}\u{a0}({})", disk_name(texts, &volume.name), volume.letter)
}

/// Name of a folder, or its whole path if it has none, such as `D:\`.
pub fn folder_name(path: &Path) -> SharedString {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().as_ref().into()
}

/// One or two names, or the number of disks.
fn names(texts: &Texts, disks: &[SharedString]) -> SharedString {
    match disks {
        [one] => one.clone(),
        [first, second] => texts.invoke_two_names(first.clone(), second.clone()),
        _ => texts.invoke_number_of_disks(count(disks.len())),
    }
}

/// Everything that depends on the state in the main page.
#[derive(Default)]
pub struct StateView {
    pub title: SharedString,
    pub sentence: SharedString,
    /// Position among the files to copy, and name of the current one.
    pub files: SharedString,
    pub current_file: SharedString,
    pub time_left: SharedString,
    /// What will be copied, by folder or by disk.
    pub rows: Vec<ReviewRow>,
    pub note: SharedString,
    pub picture: Picture,
    pub cards: Vec<Card>,
    pub two_columns: bool,
    pub buttons: Vec<ActionButton>,
    pub waiting: SharedString,
    /// Shows the progress bar.
    pub busy: bool,
    pub searching: bool,
    pub can_stop: bool,
    pub progress: f32,
    pub progress_text: SharedString,
}

fn button(text: SharedString, command: Command) -> ActionButton {
    ActionButton { text, command, secondary: false }
}

fn secondary(text: SharedString, command: Command) -> ActionButton {
    ActionButton { text, command, secondary: true }
}

pub fn percentage(texts: &Texts, progress: f32) -> SharedString {
    texts.invoke_percentage((progress * 100.0) as i32)
}

pub fn state_view(texts: &Texts, screen: &Screen, now: DateTime<Local>) -> StateView {
    let open_settings = || button(texts.invoke_open_settings(), Command::OpenSettings);
    match screen {
        Screen::Unreadable => StateView {
            title: texts.invoke_unreadable(),
            sentence: texts.invoke_unreadable_help(),
            picture: Picture::Unreadable,
            buttons: vec![open_settings()],
            ..StateView::default()
        },
        Screen::NotConfigured => StateView {
            title: texts.invoke_not_configured(),
            sentence: texts.invoke_not_configured_help(),
            picture: Picture::Setup,
            buttons: vec![open_settings()],
            ..StateView::default()
        },
        Screen::SameIdentity(volumes) => {
            let labels: Vec<_> = volumes.iter().map(|v| volume_label(texts, v)).collect();
            StateView {
                title: texts.invoke_same_identity(),
                sentence: texts.invoke_same_identity_help(names(texts, &labels)),
                picture: Picture::Same,
                waiting: texts.invoke_same_identity_waiting(),
                ..StateView::default()
            }
        }
        Screen::NoDisk { disks, overdue } => StateView {
            title: if *overdue { texts.invoke_overdue() } else { texts.invoke_no_disk() },
            sentence: if *overdue {
                texts.invoke_overdue_help()
            } else {
                texts.invoke_no_disk_help()
            },
            picture: Picture::Nothing,
            waiting: latest_backups(texts, disks, now),
            ..StateView::default()
        },
        Screen::Ready(disks) => ready(texts, disks, now),
        Screen::Searching(disks) => {
            let disks: Vec<_> = disks.iter().map(|d| disk_name(texts, d)).collect();
            StateView {
                title: texts.invoke_searching(),
                sentence: texts.invoke_searching_help(),
                picture: Picture::Searching,
                busy: true,
                searching: true,
                can_stop: true,
                progress_text: names(texts, &disks),
                ..StateView::default()
            }
        }
        Screen::Review { disks, retention_days } => StateView {
            note: texts.invoke_retention(i32::try_from(*retention_days).unwrap_or(i32::MAX)),
            ..review(texts, disks)
        },
        Screen::Copying(copying) => StateView {
            title: texts.invoke_copying(disk_name(texts, &copying.disk)),
            files: files(texts, copying),
            current_file: copying.file.as_str().into(),
            time_left: copying.left.map(|left| time_left(texts, left)).unwrap_or_default(),
            picture: Picture::Copying,
            busy: true,
            can_stop: true,
            progress: copying.progress,
            progress_text: percentage(texts, copying.progress),
            ..StateView::default()
        },
        Screen::Stopping => StateView {
            title: texts.invoke_stopping(),
            sentence: texts.invoke_stopping_help(),
            picture: Picture::Searching,
            busy: true,
            searching: true,
            ..StateView::default()
        },
        Screen::Ended { result, next, has_list } => ended(texts, result, next, *has_list),
        Screen::Updating(progress) => StateView {
            title: texts.invoke_updating(),
            sentence: texts.invoke_updating_help(),
            picture: Picture::Searching,
            busy: true,
            searching: progress.is_none(),
            can_stop: progress.is_some(),
            progress: progress.unwrap_or(1.0),
            progress_text: match progress {
                Some(progress) => percentage(texts, *progress),
                None => texts.invoke_restarting(),
            },
            ..StateView::default()
        },
        Screen::Updated { updated, usual } => {
            let usual = state_view(texts, usual, now);
            match updated {
                Updated::Done => StateView {
                    title: texts.invoke_updated(),
                    sentence: texts.invoke_updated_help(env!("CARGO_PKG_VERSION").into()),
                    picture: Picture::Done,
                    cards: Vec::new(),
                    ..usual
                },
                Updated::Failed => StateView {
                    title: texts.invoke_update_failed(),
                    sentence: texts.invoke_update_failed_help(),
                    ..usual
                },
            }
        }
    }
}

fn review(texts: &Texts, disks: &[(DiskSummary, Option<Volume>)]) -> StateView {
    let [(disk, _)] = disks else {
        let rows = disks.iter().map(|(disk, volume)| {
            let name = match volume {
                Some(volume) => volume_label(texts, volume),
                None => disk_name(texts, &disk.name),
            };
            let to_copy = disk.files_to_copy();
            let details = [
                (to_copy > 0).then(|| texts.invoke_to_copy(count(to_copy), number(texts, to_copy))),
                deleted(texts, disk.deleted_files()),
            ];
            review_row(texts, name, details, to_copy, disk.bytes())
        });
        return StateView {
            title: texts.invoke_review_disks(),
            sentence: texts.invoke_review_disks_help(),
            rows: rows.collect(),
            ..StateView::default()
        };
    };
    let rows = disk.folders.iter().map(|folder: &FolderSummary| {
        let (new, changed) = (folder.new_files, folder.changed_files);
        let details = [
            (new > 0).then(|| texts.invoke_new_files(count(new), number(texts, new))),
            (changed > 0)
                .then(|| texts.invoke_changed_files(count(changed), number(texts, changed))),
            deleted(texts, folder.deleted_files),
        ];
        let name = folder_name(&folder.folder);
        review_row(texts, name, details, folder.files_to_copy(), folder.bytes)
    });
    let name = disk_name(texts, &disk.name);
    let free = size(texts, disk.free_bytes);
    let (title, sentence) = match disk.files_to_copy() {
        0 => (texts.invoke_review_no_file(name), texts.invoke_free_space(free)),
        files => (
            texts.invoke_review_files(count(files), number(texts, files), name),
            texts.invoke_review_size(size(texts, disk.bytes()), free),
        ),
    };
    StateView { title, sentence, rows: rows.collect(), ..StateView::default() }
}

fn deleted(texts: &Texts, files: usize) -> Option<SharedString> {
    (files > 0).then(|| texts.invoke_deleted_files(count(files), number(texts, files)))
}

fn review_row(
    texts: &Texts,
    name: SharedString,
    details: impl IntoIterator<Item = Option<SharedString>>,
    files_to_copy: usize,
    bytes: u64,
) -> ReviewRow {
    let details: Vec<_> = details.into_iter().flatten().collect();
    ReviewRow {
        name,
        detail: if details.is_empty() {
            texts.invoke_up_to_date()
        } else {
            details.join(", ").into()
        },
        size: if files_to_copy > 0 { size(texts, bytes) } else { SharedString::new() },
    }
}

fn files(texts: &Texts, copying: &Copying) -> SharedString {
    match (copying.position, copying.files) {
        // Only files to archive.
        (_, 0) => SharedString::new(),
        (0, 1) => texts.invoke_one_file_to_copy(),
        (0, total) => texts.invoke_files_to_copy(number(texts, total)),
        (position, total) => {
            texts.invoke_file_position(number(texts, position), number(texts, total))
        }
    }
}

fn time_left(texts: &Texts, left: Duration) -> SharedString {
    let round = |unit: f64| (left.as_secs_f64() / unit).round() as i32;
    match round(60.0) {
        _ if left.as_secs() < 60 => texts.invoke_seconds_left(),
        minutes @ ..90 => texts.invoke_minutes_left(minutes),
        _ => texts.invoke_hours_left(round(3600.0)),
    }
}

fn latest_backups(texts: &Texts, disks: &[(String, Date)], now: DateTime<Local>) -> SharedString {
    if disks.iter().all(|(_, date)| date.is_none()) {
        return texts.invoke_no_backup_yet();
    }
    let ages = disks
        .iter()
        .map(|(name, date)| texts.invoke_disk_age(disk_name(texts, name), age(texts, *date, now)));
    texts.invoke_latest_backups(ages.collect::<Vec<_>>().join(", ").into())
}

fn ready(texts: &Texts, disks: &[(Volume, Date)], now: DateTime<Local>) -> StateView {
    let labels: Vec<_> = disks.iter().map(|(volume, _)| volume_label(texts, volume)).collect();
    let view = StateView {
        buttons: vec![button(texts.invoke_back_up(), Command::BackUp)],
        ..StateView::default()
    };
    match disks {
        [(volume, date)] => {
            let free = size(texts, volume.free_bytes);
            StateView {
                title: texts.invoke_one_disk(labels[0].clone()),
                sentence: match date {
                    Some(_) => texts.invoke_one_disk_help(age(texts, *date, now), free),
                    None => texts.invoke_new_disk_help(free),
                },
                picture: Picture::One,
                ..view
            }
        }
        [_, _] => StateView {
            title: texts.invoke_two_disks(names(texts, &labels)),
            sentence: texts.invoke_two_disks_help(),
            picture: Picture::Two,
            ..view
        },
        _ => {
            let cards = labels.into_iter().zip(disks).map(|(name, (_, date))| Card {
                icon: CardIcon::Box,
                // A long name may leave the letter on its own line.
                name: name.replace('\u{a0}', " ").into(),
                detail: match date {
                    Some(_) => age(texts, *date, now),
                    None => texts.invoke_never_backed_up(),
                },
            });
            StateView {
                title: texts.invoke_several_disks(count(disks.len())),
                sentence: texts.invoke_several_disks_help(),
                picture: Picture::Several,
                cards: cards.collect(),
                two_columns: true,
                ..view
            }
        }
    }
}

fn ended(texts: &Texts, result: &BackupResult, next: &Next, has_list: bool) -> StateView {
    let mut view = StateView::default();
    let mut back_up_again = true;
    match result {
        BackupResult::Success { disks, links, up_to_date, another } => {
            let disks: Vec<_> = disks.iter().map(|d| disk_name(texts, d)).collect();
            let done = names(texts, &disks);
            (view.title, view.sentence) = match (disks.len(), up_to_date) {
                (1, false) => (texts.invoke_safe(), texts.invoke_safe_help(done)),
                (_, false) => (texts.invoke_safe(), texts.invoke_safe_several_help(done)),
                (1, true) => {
                    (texts.invoke_disk_up_to_date(done), texts.invoke_disk_up_to_date_help())
                }
                (_, true) => {
                    (texts.invoke_disks_up_to_date(), texts.invoke_disks_up_to_date_help())
                }
            };
            if *links > 0 {
                let links = texts.invoke_links_ignored(count(*links));
                view.sentence = slint::format!("{} {}", view.sentence, links);
            }
            view.picture = Picture::Done;
            if has_list {
                view.buttons.push(button(texts.invoke_see_list(), Command::SeeList));
            }
            if *another {
                view.buttons.push(button(texts.invoke_back_up(), Command::BackUp));
            }
            if view.buttons.len() < 2 {
                view.buttons.push(secondary(texts.invoke_close(), Command::Close));
            }
            return view;
        }
        BackupResult::Partial { disk, missed } => {
            view.title = texts.invoke_almost_safe();
            view.sentence = texts.invoke_almost_safe_help(disk_name(texts, disk), count(*missed));
            view.picture = Picture::Partial;
        }
        BackupResult::Failed { disk, failure, extent } => {
            (view.title, view.sentence, view.picture) =
                failed(texts, disk_name(texts, disk), *failure, *extent);
            if *failure == Failure::NoFolderFound {
                back_up_again = false;
                view.buttons.push(button(texts.invoke_open_settings(), Command::OpenSettings));
            }
        }
        BackupResult::Several { verdict, disks } => {
            view.title = match verdict {
                Verdict::OneOfTwo { safe, other } => {
                    texts.invoke_safe_on_one(disk_name(texts, safe), disk_name(texts, other))
                }
                Verdict::SomeSafe { safe, total } => {
                    texts.invoke_safe_on_some(count(*safe), count(*total))
                }
                Verdict::AlmostSafe => texts.invoke_almost_safe(),
                Verdict::NotSafe => texts.invoke_not_safe(),
            };
            view.picture =
                if *verdict == Verdict::NotSafe { Picture::Full } else { Picture::Mixed };
            view.cards = disks
                .iter()
                .map(|(name, result)| Card {
                    icon: match result {
                        DiskResult::Success => CardIcon::Success,
                        _ => CardIcon::Warning,
                    },
                    name: disk_name(texts, name),
                    detail: disk_result(texts, result),
                })
                .collect();
        }
        BackupResult::Crashed => {
            view.title = texts.invoke_stopped();
            view.sentence = texts.invoke_crashed_help();
            view.picture = Picture::Unreadable;
        }
    }
    if has_list {
        view.buttons.push(button(texts.invoke_see_list(), Command::SeeList));
    }
    if back_up_again {
        match next {
            Next::BackUp => view.buttons.push(ActionButton {
                text: texts.invoke_back_up_again(),
                command: Command::BackUp,
                secondary: has_list,
            }),
            // The list is then the only thing to do.
            Next::WaitForDisk(_) if has_list => {}
            Next::WaitForDisk(Some(disk)) => {
                view.waiting = texts.invoke_waiting_for(disk_name(texts, disk));
            }
            Next::WaitForDisk(None) => view.waiting = texts.invoke_waiting_for_disk(),
        }
    }
    view
}

/// Title, sentence and illustration of a failure.
fn failed(
    texts: &Texts,
    disk: SharedString,
    failure: Failure,
    extent: Extent,
) -> (SharedString, SharedString, Picture) {
    match failure {
        Failure::DiskLost => {
            (texts.invoke_stopped(), texts.invoke_disk_lost_help(disk), Picture::Lost)
        }
        Failure::NotEnoughSpace { missing_bytes } => (
            texts.invoke_not_enough_space(disk, size(texts, missing_bytes)),
            texts.invoke_not_enough_space_help(),
            Picture::Full,
        ),
        Failure::DiskFull => {
            (texts.invoke_disk_full(disk), texts.invoke_disk_full_help(), Picture::Full)
        }
        Failure::Refused => (texts.invoke_refused(), texts.invoke_previous_intact(), Picture::One),
        Failure::Cancelled => {
            let sentence = match extent {
                Extent::PreviousIntact => texts.invoke_previous_intact(),
                Extent::Nothing => texts.invoke_nothing_copied(),
                Extent::Incomplete => texts.invoke_incomplete(),
            };
            (texts.invoke_cancelled(), sentence, Picture::One)
        }
        Failure::NoFolderFound => {
            (texts.invoke_no_folder_found(), texts.invoke_no_folder_found_help(), Picture::Setup)
        }
        Failure::NotWritable(_) => {
            (texts.invoke_not_writable(disk), texts.invoke_not_writable_help(), Picture::Full)
        }
    }
}

/// Result of a disk among others, in a few words.
fn disk_result(texts: &Texts, result: &DiskResult) -> SharedString {
    match result {
        DiskResult::Success => texts.invoke_disk_success(),
        DiskResult::Partial(missed) => texts.invoke_disk_partial(count(*missed)),
        DiskResult::Failed(failure, extent) => match failure {
            Failure::DiskLost => texts.invoke_disk_lost(),
            Failure::NotEnoughSpace { missing_bytes } => {
                texts.invoke_disk_short(size(texts, *missing_bytes))
            }
            Failure::DiskFull => texts.invoke_disk_is_full(),
            Failure::Refused => texts.invoke_disk_refused(),
            Failure::Cancelled if *extent == Extent::Incomplete => texts.invoke_disk_incomplete(),
            Failure::Cancelled => texts.invoke_disk_untouched(),
            Failure::NoFolderFound => texts.invoke_disk_no_folder(),
            Failure::NotWritable(_) => texts.invoke_disk_not_writable(),
        },
    }
}

/// Order in which the reasons are listed.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    FolderMissing,
    Locked,
    AccessDenied,
    Changed,
    TooLarge,
    CaseConflict,
    Unsupported,
    Other,
    Link,
}

impl Group {
    fn of(reason: Reason) -> Self {
        match reason {
            Reason::Locked => Self::Locked,
            Reason::AccessDenied => Self::AccessDenied,
            Reason::ChangedDuringCopy => Self::Changed,
            Reason::TooLarge => Self::TooLarge,
            Reason::CaseConflict => Self::CaseConflict,
            Reason::Unsupported => Self::Unsupported,
            Reason::Other(_) => Self::Other,
        }
    }

    /// The reason and what to do.
    fn texts(self, texts: &Texts) -> (SharedString, SharedString) {
        match self {
            Self::FolderMissing => {
                (texts.invoke_folder_missing(), texts.invoke_folder_missing_help())
            }
            Self::Locked => (texts.invoke_locked(), texts.invoke_locked_help()),
            Self::AccessDenied => (texts.invoke_access_denied(), texts.invoke_access_denied_help()),
            Self::Changed => (texts.invoke_changed(), texts.invoke_changed_help()),
            Self::TooLarge => (texts.invoke_too_large(), texts.invoke_too_large_help()),
            Self::CaseConflict => (texts.invoke_case_conflict(), texts.invoke_case_conflict_help()),
            Self::Unsupported => (texts.invoke_unsupported(), texts.invoke_unsupported_help()),
            Self::Other => (texts.invoke_other_error(), texts.invoke_other_error_help()),
            Self::Link => (texts.invoke_link(), texts.invoke_link_help()),
        }
    }
}

pub struct ListView {
    pub title: SharedString,
    pub sentence: SharedString,
    pub rows: Vec<ListRow>,
}

/// Items not copied, once each even if several disks lack them.
pub fn list_view(texts: &Texts, reports: &[DiskReport]) -> ListView {
    let mut groups: BTreeMap<Group, BTreeMap<&Path, Option<i32>>> = BTreeMap::new();
    let mut add = |group, path, code| {
        groups.entry(group).or_default().insert(path, code);
    };
    let mut disks = Vec::new();
    for report in listed(reports) {
        disks.push(disk_name(texts, &report.name));
        for folder in &report.missing_folders {
            add(Group::FolderMissing, folder.as_path(), None);
        }
        for issue in &report.issues {
            let code = if let Reason::Other(code) = issue.reason { code } else { None };
            add(Group::of(issue.reason), &issue.path, code);
        }
        for link in &report.links {
            add(Group::Link, link, None);
        }
    }
    let links = groups.get(&Group::Link).map_or(0, BTreeMap::len);
    let missed = groups.values().map(BTreeMap::len).sum::<usize>() - links;
    let mut rows = Vec::new();
    for (group, items) in groups {
        let (name, detail) = group.texts(texts);
        rows.push(ListRow { is_reason: true, name, detail });
        for (path, code) in items {
            let location = path.parent().unwrap_or(path).to_string_lossy();
            let location = SharedString::from(location.as_ref());
            rows.push(ListRow {
                is_reason: false,
                name: folder_name(path),
                detail: match code {
                    Some(code) => texts.invoke_with_code(location, code.to_string().into()),
                    None => location,
                },
            });
        }
    }
    ListView {
        title: if missed > 0 {
            texts.invoke_list_title(count(missed))
        } else {
            texts.invoke_list_links_title(count(links))
        },
        sentence: texts.invoke_list_help(names(texts, &disks)),
        rows,
    }
}

pub struct QuestionView {
    pub title: SharedString,
    pub sentence: SharedString,
    pub normal: SharedString,
    /// Share of the files that changed, negative if it is not worth showing.
    pub share: f32,
}

pub fn question_view(texts: &Texts, disk: &str, change: &MassiveChange) -> QuestionView {
    let folder = folder_name(&change.folder);
    let disk = disk_name(texts, disk);
    let existing = number(texts, change.existing_files);
    if change.source_emptied {
        return QuestionView {
            title: texts.invoke_emptied(folder),
            sentence: texts.invoke_emptied_help(disk, count(change.existing_files), existing),
            normal: texts.invoke_emptied_normal(),
            share: -1.0,
        };
    }
    QuestionView {
        title: texts.invoke_many_changes(folder),
        sentence: texts.invoke_many_changes_help(
            disk,
            number(texts, change.affected_files),
            existing,
        ),
        normal: texts.invoke_many_changes_normal(),
        share: change.affected_files as f32 / change.existing_files.max(1) as f32,
    }
}

pub fn rejection(texts: &Texts, folder: &Path, rejection: &FolderRejection) -> SharedString {
    let name = folder_name(folder);
    match rejection {
        FolderRejection::AlreadyCovered { by } if by == folder => texts.invoke_already_listed(name),
        FolderRejection::AlreadyCovered { by } => {
            texts.invoke_already_covered(name, folder_name(by))
        }
        FolderRejection::Contains { folder: inner } => {
            texts.invoke_contains_folder(name, folder_name(inner))
        }
        FolderRejection::OnBackupDisk => texts.invoke_on_backup_disk(name),
        FolderRejection::InvalidPath => texts.invoke_invalid_path(name),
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

    fn report(name: &str, failure: Option<Failure>, reasons: &[Reason]) -> DiskReport {
        let issue = |(index, reason): (usize, &Reason)| Issue {
            path: format!("Documents/{index}.txt").into(),
            reason: *reason,
        };
        DiskReport {
            volume_id: name.into(),
            name: name.into(),
            failure,
            issues: reasons.iter().enumerate().map(issue).collect(),
            missing_folders: Vec::new(),
            links: Vec::new(),
            copied_files: 0,
            archived_files: 0,
        }
    }

    fn after(texts: &Texts, result: BackupResult) -> StateView {
        let screen = Screen::Ended { result, next: Next::BackUp, has_list: false };
        state_view(texts, &screen, Local::now())
    }

    #[test]
    fn results_with_one_and_several_items() {
        in_both_languages(|texts, french| {
            let expected = if french {
                [
                    "Sur HOME, 1 élément n’a pas été copié. Tout le reste l’est.",
                    "Sur HOME, 2 éléments n’ont pas été copiés. Tout le reste l’est.",
                ]
            } else {
                [
                    "On HOME, 1 item was not copied. Everything else was.",
                    "On HOME, 2 items were not copied. Everything else was.",
                ]
            };
            for (missed, text) in [1, 2].into_iter().zip(expected) {
                let result = BackupResult::Partial { disk: "HOME".into(), missed };
                assert_eq!(after(texts, result).sentence, text);
            }
            let zero = if french { "0 octet" } else { "0 bytes" };
            assert_eq!(size(texts, 0).replace('\u{a0}', " "), zero);
        });
    }

    #[test]
    fn numbers() {
        in_both_languages(|texts, french| {
            for (n, english) in [(7, "7"), (412, "412"), (1038, "1,038"), (1_234_567, "1,234,567")]
            {
                let expected =
                    if french { english.replace(',', "\u{a0}") } else { english.to_owned() };
                assert_eq!(number(texts, n), expected);
            }
        });
    }

    #[test]
    fn copy_in_progress() {
        in_both_languages(|texts, french| {
            let mut copying = Copying { files: 1038, ..Copying::default() };
            let expected =
                if french { "1\u{a0}038 fichiers à copier" } else { "1,038 files to copy" };
            assert_eq!(files(texts, &copying), expected);
            copying.position = 12;
            let expected = if french { "Fichier 12 sur 1\u{a0}038" } else { "File 12 of 1,038" };
            assert_eq!(files(texts, &copying), expected);
            copying = Copying { files: 1, ..Copying::default() };
            assert_eq!(
                files(texts, &copying),
                if french { "1 fichier à copier" } else { "1 file to copy" }
            );
            copying.files = 0;
            assert_eq!(files(texts, &copying), "");

            for (seconds, english, french_text) in [
                (0, "Less than a minute left", "Moins d’une minute"),
                (59, "Less than a minute left", "Moins d’une minute"),
                (60, "About 1 minute left", "Environ 1 minute"),
                (170, "About 3 minutes left", "Environ 3 minutes"),
                (5340, "About 89 minutes left", "Environ 89 minutes"),
                (7000, "About 2 hours left", "Environ 2 heures"),
            ] {
                let expected = if french { french_text } else { english };
                assert_eq!(time_left(texts, Duration::from_secs(seconds)), expected);
            }
        });
    }

    #[test]
    fn review_of_one_disk() {
        in_both_languages(|texts, french| {
            let folder = |name: &str, new_files, changed_files, deleted_files, bytes| {
                let folder = Path::new("pc").join(name);
                FolderSummary { folder, new_files, changed_files, deleted_files, bytes }
            };
            let shown = |folders| {
                let disk = DiskSummary {
                    volume_id: "A".into(),
                    name: "HOME".into(),
                    free_bytes: 410 << 30,
                    folders,
                };
                let screen = Screen::Review { disks: vec![(disk, None)], retention_days: 1 };
                let view = state_view(texts, &screen, Local::now());
                let row = |r: ReviewRow| format!("{}|{}|{}", r.name, r.detail, r.size);
                let rows: Vec<_> = view.rows.into_iter().map(row).collect();
                let text = format!("{}\n{}\n{}", view.title, view.sentence, rows.join("\n"));
                (text.replace('\u{a0}', " "), view.note)
            };
            let (text, note) = shown(vec![
                folder("Documents", 34, 12, 3, 240 << 20),
                folder("Images", 1086, 0, 0, 1600 << 20),
                folder("Music", 0, 0, 0, 0),
            ]);
            let expected = if french {
                "1 132 fichiers à copier sur HOME\n1,8 Go à copier, 410 Go libres\n\
                 Documents|34 nouveaux, 12 modifiés, 3 supprimés|240 Mo\n\
                 Images|1 086 nouveaux|1,6 Go\nMusic|Déjà à jour|"
            } else {
                "1,132 files to copy to HOME\n1.8 GB to copy, 410 GB free\n\
                 Documents|34 new, 12 changed, 3 deleted|240 MB\n\
                 Images|1,086 new|1.6 GB\nMusic|Already up to date|"
            };
            assert_eq!(text, expected);
            assert!(note.contains(if french { " 1 jour " } else { " 1 day." }), "{note}");

            let (text, _) = shown(vec![folder("A", 1, 0, 1, 1), folder("B", 0, 0, 2, 0)]);
            let expected = if french {
                "1 fichier à copier sur HOME\n1 octet à copier, 410 Go libres\n\
                 A|1 nouveau, 1 supprimé|1 octet\nB|2 supprimés|"
            } else {
                "1 file to copy to HOME\n1 byte to copy, 410 GB free\n\
                 A|1 new, 1 deleted|1 byte\nB|2 deleted|"
            };
            assert_eq!(text, expected);
            let (text, _) = shown(vec![folder("A", 0, 1, 0, 0)]);
            assert!(text.contains(if french { "A|1 modifié|" } else { "A|1 changed|" }));
        });
    }

    #[test]
    fn success_advises_ejecting() {
        in_both_languages(|texts, french| {
            for disks in 1..=3 {
                let disks = vec!["HOME".to_owned(); disks];
                let view = after(
                    texts,
                    BackupResult::Success { disks, links: 0, up_to_date: false, another: false },
                );
                assert!(view.sentence.contains(if french { "Éjectez" } else { "Eject" }));
                assert!(view.cards.is_empty() && view.waiting.is_empty());
            }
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
                assert_eq!(size(texts, bytes).replace('\u{a0}', " "), text);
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
                assert_eq!(ago(days).replace('\u{a0}', " "), text);
            }
            assert_eq!(ago(-3), expected[0]);
            assert_eq!(age(texts, None, now), if french { "jamais" } else { "never" });
        });
    }

    /// No failure may come out empty or identical in both languages.
    #[test]
    fn every_failure_is_translated() {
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
            let mut list = Vec::new();
            for failure in failures {
                for extent in [Extent::PreviousIntact, Extent::Nothing, Extent::Incomplete] {
                    let view =
                        after(texts, BackupResult::Failed { disk: "HOME".into(), failure, extent });
                    assert_eq!(view.buttons.len(), 1);
                    let row = disk_result(texts, &DiskResult::Failed(failure, extent));
                    list.extend([view.title, view.sentence, row]);
                }
            }
            all.borrow_mut().push(list);
        });
        let all = all.borrow();
        for (english, french) in all[0].iter().zip(&all[1]) {
            assert!(!english.is_empty() && !french.is_empty());
            assert_ne!(english, french);
        }
        assert!(all[1].iter().any(|t| t == "Il manque 3\u{a0}Go sur HOME"), "{:?}", all[1]);
    }

    #[test]
    fn list_groups_items_by_reason() {
        let reasons = [
            Reason::Other(Some(5)),
            Reason::Locked,
            Reason::AccessDenied,
            Reason::ChangedDuringCopy,
            Reason::TooLarge,
            Reason::CaseConflict,
            Reason::Unsupported,
            Reason::Locked,
            Reason::Other(None),
        ];
        let first = DiskReport {
            missing_folders: vec!["Photos".into()],
            links: vec!["Documents/link".into()],
            ..report("A", None, &reasons)
        };
        let reports = [first.clone(), DiskReport { name: "B".into(), ..first }];
        in_both_languages(|texts, french| {
            let view = list_view(texts, &reports);
            // Not counted twice, although both disks lack them.
            let title = if french {
                "10 éléments n’ont pas été copiés"
            } else {
                "10 items were not copied"
            };
            assert_eq!(view.title, title);
            assert!(view.sentence.contains(if french { "A et B" } else { "A and B" }));
            let reasons = view.rows.iter().filter(|r| r.is_reason).count();
            assert_eq!((reasons, view.rows.len()), (9, 9 + 11));
            assert!(view.rows.iter().all(|r| !r.name.is_empty()));
            let detail = &view.rows.iter().find(|r| r.name == "0.txt").unwrap().detail;
            assert!(detail.starts_with("Documents (") && detail.contains('5'), "{detail}");
        });
    }

    #[test]
    fn list_with_only_links() {
        let only_link =
            DiskReport { links: vec!["Documents/link".into()], ..report("A", None, &[]) };
        in_both_languages(|texts, french| {
            let title = list_view(texts, std::slice::from_ref(&only_link)).title;
            let expected = if french {
                "1 raccourci n’a pas été suivi"
            } else {
                "1 shortcut was not followed"
            };
            assert_eq!(title, expected);
        });
    }

    #[test]
    fn question_about_many_changes() {
        let change = MassiveChange {
            folder: "C/Documents".into(),
            affected_files: 412,
            existing_files: 1038,
            source_emptied: false,
        };
        in_both_languages(|texts, french| {
            let view = question_view(texts, "HOME", &change);
            assert!((view.share - 0.397).abs() < 0.001);
            let expected = if french {
                "Sur HOME, 412 des 1\u{a0}038 fichiers déjà sauvegardés ont été modifiés ou supprimés."
            } else {
                "On HOME, 412 of the 1,038 files already backed up were changed or deleted."
            };
            assert_eq!(view.sentence, expected);
        });
    }

    #[test]
    fn question_about_an_emptied_folder() {
        let change = MassiveChange {
            folder: "C/Documents".into(),
            affected_files: 1,
            existing_files: 1,
            source_emptied: true,
        };
        in_both_languages(|texts, french| {
            let view = question_view(texts, "HOME", &change);
            assert!(view.share < 0.0);
            let title = if french {
                "Le dossier Documents est maintenant vide"
            } else {
                "The Documents folder is now empty"
            };
            assert_eq!(view.title, title);
            assert!(view.sentence.contains(if french { "1 fichier de" } else { "1 file from" }));
        });
    }
}
