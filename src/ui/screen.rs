//! Decides which state the main window shows. No text and no window here, so that every state can
//! be tested directly.

use std::time::Duration;

use chrono::{DateTime, Local};

use crate::engine::config::Config;
use crate::engine::report::{DiskReport, Failure};
use crate::engine::run::DiskSummary;
use crate::engine::state::State;
use crate::platform::{DiskStatus, Volume, disk_status};

/// Beyond this age of the most recent backup, the window says that it is time to back up.
const OVERDUE_DAYS: i64 = 14;

pub struct Situation<'a> {
    /// `None` if the settings cannot be read.
    pub config: Option<&'a Config>,
    pub volumes: &'a [Volume],
    pub state: &'a State,
    pub running: Option<Running<'a>>,
    pub end: Option<&'a End>,
    /// Progress of the download of an update, then `Some(None)` while the program is replaced.
    pub updating: Option<Option<f32>>,
    pub updated: Option<Updated>,
    pub now: DateTime<Local>,
}

#[derive(Clone, Copy)]
pub enum Running<'a> {
    Searching(&'a [String]),
    /// Shows what will be copied, and waits for the user.
    Review(&'a [DiskSummary]),
    Copying(&'a Copying),
    Stopping,
}

/// What is known about a copy in progress.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Copying {
    pub disk: String,
    /// Over all disks, from 0 to 1.
    pub progress: f32,
    /// Number of files to copy to this disk.
    pub files: usize,
    /// Position of the current file, from 1. 0 before the first one.
    pub position: usize,
    /// Name of the current file.
    pub file: String,
    pub left: Option<Duration>,
}

/// How the last backup ended.
pub enum End {
    Reports {
        reports: Vec<DiskReport>,
        /// Names of the disks on which writing had started.
        started: Vec<String>,
        /// Whether something had to be copied or deleted.
        had_changes: bool,
    },
    Crashed,
}

/// How the last update ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Updated {
    /// This version has just been installed.
    Done,
    Failed,
}

pub type Date = Option<DateTime<Local>>;

#[derive(Debug, Clone, PartialEq)]
pub enum Screen {
    Unreadable,
    NotConfigured,
    SameIdentity(Vec<Volume>),
    NoDisk {
        disks: Vec<(String, Date)>,
        overdue: bool,
    },
    Ready(Vec<(Volume, Date)>),
    Searching(Vec<String>),
    Review {
        /// With the volume, unless it has just been unplugged.
        disks: Vec<(DiskSummary, Option<Volume>)>,
        retention_days: u32,
    },
    Copying(Copying),
    Stopping,
    Ended {
        result: BackupResult,
        next: Next,
        has_list: bool,
    },
    /// See `Situation::updating`.
    Updating(Option<f32>),
    /// The usual state, with the result of the update.
    Updated {
        updated: Updated,
        usual: Box<Screen>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum BackupResult {
    Success {
        disks: Vec<String>,
        links: usize,
        /// There was nothing to copy.
        up_to_date: bool,
        /// Another disk was connected in the meantime, and can be backed up too.
        another: bool,
    },
    Partial {
        disk: String,
        missed: usize,
    },
    Failed {
        disk: String,
        failure: Failure,
        extent: Extent,
    },
    Several {
        verdict: Verdict,
        disks: Vec<(String, DiskResult)>,
    },
    Crashed,
}

/// What an incomplete backup did to the disk.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Extent {
    /// Nothing was written, and an earlier backup is there.
    PreviousIntact,
    Nothing,
    Incomplete,
}

/// Overall result when it is not the same for all disks.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    OneOfTwo { safe: String, other: String },
    SomeSafe { safe: usize, total: usize },
    AlmostSafe,
    NotSafe,
}

#[derive(Debug, Clone, PartialEq)]
pub enum DiskResult {
    Success,
    Partial(usize),
    Failed(Failure, Extent),
}

/// What can be done once a backup has ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Next {
    BackUp,
    /// No disk is connected. Names it if only one is expected.
    WaitForDisk(Option<String>),
}

pub fn screen(situation: &Situation) -> Screen {
    if let Some(progress) = situation.updating {
        return Screen::Updating(progress);
    }
    let usual = usual_screen(situation);
    match (situation.updated, &usual) {
        // Backups work: anything else matters more than the update.
        (Some(updated), Screen::Ready(_) | Screen::NoDisk { .. } | Screen::NotConfigured) => {
            Screen::Updated { updated, usual: Box::new(usual) }
        }
        _ => usual,
    }
}

fn usual_screen(situation: &Situation) -> Screen {
    match situation.running {
        Some(Running::Searching(disks)) => return Screen::Searching(disks.to_vec()),
        Some(Running::Review(disks)) => {
            let volume = |disk: &DiskSummary| {
                situation.volumes.iter().find(|v| v.id == disk.volume_id).cloned()
            };
            return Screen::Review {
                disks: disks.iter().map(|disk| (disk.clone(), volume(disk))).collect(),
                retention_days: situation.config.map_or(0, |c| c.retention_days),
            };
        }
        Some(Running::Copying(copying)) => return Screen::Copying(copying.clone()),
        Some(Running::Stopping) => return Screen::Stopping,
        None => {}
    }
    let Some(config) = situation.config else { return Screen::Unreadable };
    if config.folders.is_empty() || config.disks.is_empty() {
        return Screen::NotConfigured;
    }
    let mut connected = Vec::new();
    for disk in &config.disks {
        match disk_status(disk, situation.volumes) {
            DiskStatus::Connected(volume) => {
                connected.push((volume, situation.state.last_backup(&disk.volume_id)));
            }
            DiskStatus::Duplicate => {
                let same = situation.volumes.iter().filter(|v| v.id == disk.volume_id);
                return Screen::SameIdentity(same.cloned().collect());
            }
            DiskStatus::NotConnected => {}
        }
    }
    if let Some(end) = situation.end {
        return ended(end, situation.state, &connected);
    }
    if !connected.is_empty() {
        return Screen::Ready(connected);
    }
    let disks: Vec<_> = config
        .disks
        .iter()
        .map(|d| (d.name.clone(), situation.state.last_backup(&d.volume_id)))
        .collect();
    let latest = disks.iter().filter_map(|(_, date)| *date).max();
    let overdue = latest.is_some_and(|date| {
        (situation.now.date_naive() - date.date_naive()).num_days() > OVERDUE_DAYS
    });
    Screen::NoDisk { disks, overdue }
}

fn ended(end: &End, state: &State, connected: &[(Volume, Date)]) -> Screen {
    let next = |reports: &[DiskReport]| {
        if !connected.is_empty() {
            return Next::BackUp;
        }
        Next::WaitForDisk(match reports {
            [report] => Some(report.name.clone()),
            _ => None,
        })
    };
    let End::Reports { reports, started, had_changes } = end else {
        return Screen::Ended { result: BackupResult::Crashed, next: next(&[]), has_list: false };
    };
    let mut result = result(reports, |report| {
        if started.contains(&report.name) {
            Extent::Incomplete
        } else if state.last_backup(&report.volume_id).is_some() {
            Extent::PreviousIntact
        } else {
            Extent::Nothing
        }
    });
    if let BackupResult::Success { another, up_to_date, .. } = &mut result {
        *up_to_date = !had_changes;
        let is_new =
            |(volume, _): &(Volume, Date)| reports.iter().all(|r| r.volume_id != volume.id);
        *another = connected.iter().any(is_new);
    }
    Screen::Ended { result, next: next(reports), has_list: listed(reports).next().is_some() }
}

/// Reports whose items are worth listing. A failure matters more than the items of its disk.
pub fn listed(reports: &[DiskReport]) -> impl Iterator<Item = &DiskReport> {
    reports.iter().filter(|r| r.failure.is_none() && (!r.is_success() || !r.links.is_empty()))
}

fn missed(report: &DiskReport) -> usize {
    report.issues.len() + report.missing_folders.len()
}

fn result(reports: &[DiskReport], extent: impl Fn(&DiskReport) -> Extent) -> BackupResult {
    if reports.iter().all(DiskReport::is_success) {
        return BackupResult::Success {
            disks: reports.iter().map(|r| r.name.clone()).collect(),
            links: reports.iter().map(|r| r.links.len()).max().unwrap_or(0),
            up_to_date: false,
            another: false,
        };
    }
    let first = &reports[0];
    // These do not depend on the disk: one sentence is enough for all of them.
    let is_general = |failure: Failure| {
        matches!(failure, Failure::Cancelled | Failure::Refused | Failure::NoFolderFound)
    };
    if let Some(failure) = first.failure
        && (reports.len() == 1
            || is_general(failure) && reports.iter().all(|r| r.failure == Some(failure)))
    {
        // The worst case is the one to tell.
        let extents: Vec<_> = reports.iter().map(extent).collect();
        let worst = [Extent::Incomplete, Extent::PreviousIntact, Extent::Nothing];
        let extent = worst.into_iter().find(|e| extents.contains(e)).unwrap_or(Extent::Nothing);
        return BackupResult::Failed { disk: first.name.clone(), failure, extent };
    }
    if reports.len() == 1 {
        return BackupResult::Partial { disk: first.name.clone(), missed: missed(first) };
    }
    let disks = reports.iter().map(|report| {
        let result = match report.failure {
            Some(failure) => DiskResult::Failed(failure, extent(report)),
            None if report.is_success() => DiskResult::Success,
            None => DiskResult::Partial(missed(report)),
        };
        (report.name.clone(), result)
    });
    BackupResult::Several { verdict: verdict(reports), disks: disks.collect() }
}

fn verdict(reports: &[DiskReport]) -> Verdict {
    if reports.iter().all(|r| r.failure.is_none()) {
        return Verdict::AlmostSafe;
    }
    let (safe, others): (Vec<_>, Vec<_>) = reports.iter().partition(|r| r.is_success());
    match (safe.as_slice(), others.as_slice()) {
        ([], _) => Verdict::NotSafe,
        ([safe], [other]) => {
            Verdict::OneOfTwo { safe: safe.name.clone(), other: other.name.clone() }
        }
        _ => Verdict::SomeSafe { safe: safe.len(), total: reports.len() },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::config::{Disk, Folder};
    use crate::engine::report::{Issue, Reason};
    use chrono::Duration;

    fn config(disks: &[&str]) -> Config {
        Config {
            disks: disks
                .iter()
                .map(|name| Disk { volume_id: (*name).into(), name: (*name).into() })
                .collect(),
            folders: vec![Folder { source: "Documents".into(), destination: "Documents".into() }],
            ..Config::default()
        }
    }

    fn volume(id: &str, letter: &str) -> Volume {
        Volume {
            id: id.into(),
            name: id.into(),
            letter: letter.into(),
            root: letter.into(),
            free_bytes: 0,
        }
    }

    fn report(name: &str, failure: Option<Failure>, issues: usize) -> DiskReport {
        DiskReport {
            volume_id: name.into(),
            name: name.into(),
            failure,
            issues: vec![Issue { path: "a.txt".into(), reason: Reason::Locked }; issues],
            missing_folders: Vec::new(),
            links: Vec::new(),
            copied_files: 0,
            archived_files: 0,
        }
    }

    /// Days since the last backup of each disk.
    fn state(ages: &[(&str, i64)]) -> State {
        let mut state = State::default();
        for (disk, days) in ages {
            state.set_last_backup(disk, Local::now() - Duration::days(*days));
        }
        state
    }

    fn show(config: &Config, volumes: &[Volume], state: &State, end: Option<&End>) -> Screen {
        let now = Local::now();
        screen(&Situation {
            config: Some(config),
            volumes,
            state,
            running: None,
            end,
            updating: None,
            updated: None,
            now,
        })
    }

    fn after(reports: Vec<DiskReport>, started: &[&str], state: &State) -> BackupResult {
        let started = started.iter().map(|s| (*s).to_owned()).collect();
        let end = End::Reports { reports, started, had_changes: true };
        match show(&config(&["A", "B"]), &[], state, Some(&end)) {
            Screen::Ended { result, .. } => result,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn settings_to_do_or_unreadable() {
        let state = State::default();
        let situation = Situation {
            config: None,
            volumes: &[volume("A", "E:")],
            state: &state,
            running: None,
            end: None,
            updating: None,
            updated: None,
            now: Local::now(),
        };
        assert_eq!(screen(&situation), Screen::Unreadable);
        assert_eq!(show(&config(&[]), &[], &state, None), Screen::NotConfigured);
        let no_folder = Config { folders: Vec::new(), ..config(&["A"]) };
        assert_eq!(show(&no_folder, &[volume("A", "E:")], &state, None), Screen::NotConfigured);
    }

    #[test]
    fn connected_disks_are_shown_and_others_ignored() {
        for count in 1..=4 {
            let names = ["A", "B", "C", "D"];
            let mut volumes: Vec<_> = names[..count].iter().map(|n| volume(n, "E:")).collect();
            volumes.push(volume("STICK", "Z:"));
            // Even when their backup is old.
            let shown = show(&config(&names), &volumes, &state(&[("A", 40)]), None);
            let Screen::Ready(disks) = shown else { panic!("{shown:?}") };
            assert_eq!(disks.len(), count);
            assert!(disks[0].1.is_some() && disks[1..].iter().all(|d| d.1.is_none()));
        }
    }

    #[test]
    fn overdue_after_fourteen_days_for_the_most_recent_backup() {
        let overdue =
            |ages: &[(&str, i64)]| match show(&config(&["A", "B"]), &[], &state(ages), None) {
                Screen::NoDisk { overdue, disks } => {
                    assert_eq!(disks.len(), 2);
                    overdue
                }
                other => panic!("{other:?}"),
            };
        assert!(!overdue(&[]));
        assert!(!overdue(&[("A", 14), ("B", 60)]));
        assert!(overdue(&[("A", 15), ("B", 60)]));
        assert!(overdue(&[("A", 15)]));
    }

    #[test]
    fn disks_with_the_same_identity_block_everything() {
        let volumes = [volume("A", "E:"), volume("B", "F:"), volume("A", "G:")];
        let shown = show(&config(&["B", "A"]), &volumes, &State::default(), None);
        assert_eq!(shown, Screen::SameIdentity(vec![volumes[0].clone(), volumes[2].clone()]));
    }

    #[test]
    fn a_running_backup_hides_everything_else() {
        let state = State::default();
        let copying = Copying { disk: "A".into(), progress: 0.5, ..Copying::default() };
        let mut situation = Situation {
            config: None,
            volumes: &[],
            state: &state,
            running: Some(Running::Copying(&copying)),
            end: Some(&End::Crashed),
            updating: None,
            updated: Some(Updated::Failed),
            now: Local::now(),
        };
        assert_eq!(screen(&situation), Screen::Copying(copying.clone()));
        situation.running = Some(Running::Stopping);
        assert_eq!(screen(&situation), Screen::Stopping);
        let names = ["A".to_owned()];
        situation.running = Some(Running::Searching(&names));
        assert_eq!(screen(&situation), Screen::Searching(names.to_vec()));
    }

    #[test]
    fn result_of_an_update() {
        let state = State::default();
        let config = config(&["A"]);
        let volumes = [volume("A", "E:"), volume("A", "F:")];
        let mut situation = Situation {
            config: Some(&config),
            volumes: &volumes[..1],
            state: &state,
            running: None,
            end: None,
            updating: Some(Some(0.5)),
            updated: Some(Updated::Failed),
            now: Local::now(),
        };
        assert_eq!(screen(&situation), Screen::Updating(Some(0.5)));
        situation.updating = None;
        let Screen::Updated { updated: Updated::Failed, usual } = screen(&situation) else {
            panic!()
        };
        assert!(matches!(*usual, Screen::Ready(_)));
        // What prevents backups comes first.
        situation.volumes = &volumes;
        assert!(matches!(screen(&situation), Screen::SameIdentity(_)));
        situation.config = None;
        assert_eq!(screen(&situation), Screen::Unreadable);
    }

    #[test]
    fn a_crash_is_never_a_success() {
        let shown = show(&config(&["A"]), &[], &State::default(), Some(&End::Crashed));
        assert_eq!(
            shown,
            Screen::Ended {
                result: BackupResult::Crashed,
                next: Next::WaitForDisk(None),
                has_list: false
            }
        );
    }

    #[test]
    fn next_step_depends_on_the_connected_disks() {
        let end = End::Reports {
            reports: vec![report("A", Some(Failure::DiskLost), 0)],
            started: Vec::new(),
            had_changes: true,
        };
        let next = |volumes: &[Volume]| match show(
            &config(&["A", "B"]),
            volumes,
            &State::default(),
            Some(&end),
        ) {
            Screen::Ended { next, .. } => next,
            other => panic!("{other:?}"),
        };
        assert_eq!(next(&[]), Next::WaitForDisk(Some("A".into())));
        assert_eq!(next(&[volume("B", "E:")]), Next::BackUp);
    }

    #[test]
    fn results_of_one_disk() {
        let none = State::default();
        let with_link = DiskReport { links: vec!["link".into()], ..report("A", None, 0) };
        assert_eq!(
            after(vec![with_link], &["A"], &none),
            BackupResult::Success {
                disks: vec!["A".into()],
                links: 1,
                up_to_date: false,
                another: false
            }
        );
        let missing = DiskReport { missing_folders: vec!["Photos".into()], ..report("A", None, 1) };
        assert_eq!(
            after(vec![missing], &["A"], &none),
            BackupResult::Partial { disk: "A".into(), missed: 2 }
        );
    }

    #[test]
    fn disk_connected_during_a_successful_backup() {
        let end = End::Reports {
            reports: vec![report("A", None, 0)],
            started: Vec::new(),
            had_changes: true,
        };
        let another = |volumes: &[Volume]| match show(
            &config(&["A", "B"]),
            volumes,
            &State::default(),
            Some(&end),
        ) {
            Screen::Ended { result: BackupResult::Success { another, .. }, .. } => another,
            other => panic!("{other:?}"),
        };
        assert!(!another(&[volume("A", "E:")]));
        assert!(another(&[volume("A", "E:"), volume("B", "F:")]));
    }

    #[test]
    fn what_a_stopped_backup_did() {
        let extent = |started: &[&str], state: &State| {
            let reports = vec![
                report("A", Some(Failure::Cancelled), 0),
                report("B", Some(Failure::Cancelled), 0),
            ];
            match after(reports, started, state) {
                BackupResult::Failed { extent, .. } => extent,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(extent(&[], &State::default()), Extent::Nothing);
        assert_eq!(extent(&[], &state(&[("B", 3)])), Extent::PreviousIntact);
        assert_eq!(extent(&["B"], &state(&[("A", 3)])), Extent::Incomplete);
    }

    #[test]
    fn different_results() {
        let none = State::default();
        let short = Failure::NotEnoughSpace { missing_bytes: 5 };
        let full = Some(short);
        let verdict = |reports: Vec<DiskReport>| match after(reports, &[], &none) {
            BackupResult::Several { verdict, disks } => (verdict, disks),
            other => panic!("{other:?}"),
        };
        let (title, disks) = verdict(vec![report("A", None, 0), report("B", full, 0)]);
        assert_eq!(title, Verdict::OneOfTwo { safe: "A".into(), other: "B".into() });
        assert_eq!(disks[0].1, DiskResult::Success);
        assert_eq!(disks[1].1, DiskResult::Failed(short, Extent::Nothing));
        // A disk with items not copied must not be called safe.
        let (title, disks) = verdict(vec![report("A", None, 2), report("B", full, 0)]);
        assert_eq!((title, &disks[0].1), (Verdict::NotSafe, &DiskResult::Partial(2)));
        assert_eq!(
            verdict(vec![report("A", None, 1), report("B", None, 0)]).0,
            Verdict::AlmostSafe
        );
        let three = vec![report("A", None, 0), report("B", None, 0), report("C", full, 0)];
        assert_eq!(verdict(three).0, Verdict::SomeSafe { safe: 2, total: 3 });
        // The same failure on both disks still needs one line per disk.
        let lost = || Some(Failure::DiskLost);
        let (title, disks) = verdict(vec![report("A", lost(), 0), report("B", lost(), 0)]);
        assert_eq!((title, disks.len()), (Verdict::NotSafe, 2));
    }

    #[test]
    fn only_completed_disks_have_a_list() {
        let reports = [report("A", Some(Failure::DiskFull), 3), report("B", None, 0)];
        assert_eq!(listed(&reports).count(), 0);
        assert_eq!(listed(&[report("A", None, 1)]).count(), 1);
    }
}
