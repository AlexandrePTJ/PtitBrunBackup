//! A complete backup: analysis of all disks, confirmations, then one disk after the other.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::{fs, io};

use chrono::{DateTime, Local};

use super::config::Folder;
use super::copy::{CopyError, copy_file, move_file};
use super::fsutil::{extended, is_within, write_atomic};
use super::plan::{FolderPlan, compare};
use super::report::{DiskReport, Failure, Issue, Reason};
use super::scan::{Tree, scan};
use super::{ARCHIVE_DIR, BACKUP_DIR, CONFIG_FILE, archive};

pub use super::copy::Step;

/// Largest file that FAT32 can store.
const FAT32_MAX_FILE: u64 = u32::MAX as u64;

/// A connected authorized disk.
#[derive(Debug, Clone)]
pub struct Target {
    pub volume_id: String,
    pub name: String,
    pub root: PathBuf,
    pub free_bytes: u64,
}

pub struct Job {
    pub folders: Vec<Folder>,
    pub retention_days: u32,
    /// Copied to each disk, to know where the folders came from.
    pub config_text: String,
    pub targets: Vec<Target>,
}

/// A folder whose copy would change massively.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MassiveChange {
    pub folder: PathBuf,
    pub affected_files: usize,
    pub existing_files: usize,
    pub source_emptied: bool,
}

/// What a backup is about to do to the copy of a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderSummary {
    pub folder: PathBuf,
    pub new_files: usize,
    pub changed_files: usize,
    pub deleted_files: usize,
    /// Size of the new and changed files.
    pub bytes: u64,
}

/// What a backup is about to do to a disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiskSummary {
    pub volume_id: String,
    pub name: String,
    pub free_bytes: u64,
    /// Without the folders that were not found.
    pub folders: Vec<FolderSummary>,
}

impl FolderSummary {
    pub fn files_to_copy(&self) -> usize {
        self.new_files + self.changed_files
    }

    pub fn is_up_to_date(&self) -> bool {
        self.files_to_copy() + self.deleted_files == 0
    }
}

impl DiskSummary {
    pub fn files_to_copy(&self) -> usize {
        self.folders.iter().map(FolderSummary::files_to_copy).sum()
    }

    pub fn deleted_files(&self) -> usize {
        self.folders.iter().map(|f| f.deleted_files).sum()
    }

    pub fn bytes(&self) -> u64 {
        self.folders.iter().map(|f| f.bytes).sum()
    }

    pub fn is_up_to_date(&self) -> bool {
        self.folders.iter().all(FolderSummary::is_up_to_date)
    }
}

/// What to do with a disk after a review.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Start,
    Cancel,
    /// The disk is no longer the one that was analyzed.
    DiskLost,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Analyzing,
    /// Writing to a disk starts.
    DiskStarted {
        name: String,
        /// Number of files to copy to this disk.
        files: usize,
    },
    /// Bytes processed over all disks.
    Progress {
        done: u64,
        total: u64,
    },
    /// The backup of a disk reached its end, possibly with files not copied.
    DiskCompleted {
        volume_id: String,
        at: DateTime<Local>,
    },
}

pub trait Observer {
    fn event(&self, event: Event);
    /// Asks whether to continue despite massive changes on a disk. Blocks until answered.
    fn confirm(&self, disk: &str, changes: &[MassiveChange]) -> bool;
    /// Shows what is about to be done to the disks that can be backed up. Nothing has been written
    /// yet. Blocks until decided, for each disk in the same order.
    fn review(&self, disks: &[DiskSummary]) -> Vec<Decision>;
    /// Called before each step of a file replacement. Lets tests interrupt any of them.
    fn step(&self, _step: Step, _source: &Path) {}
}

struct Source<'a> {
    folder: &'a Folder,
    root: PathBuf,
    /// `None` if the folder does not exist.
    tree: Option<Tree>,
}

/// What must be done on a disk.
struct DiskPlan {
    folders: Vec<(usize, FolderPlan)>,
    temp_files: Vec<PathBuf>,
}

pub fn run(
    job: &Job,
    now: &dyn Fn() -> DateTime<Local>,
    cancel: &AtomicBool,
    observer: &dyn Observer,
) -> Vec<DiskReport> {
    let cancelled = || cancel.load(Ordering::Relaxed);
    observer.event(Event::Analyzing);
    let sources: Vec<Source> = job.folders.iter().map(|f| read_source(f, job, cancel)).collect();

    let mut reports = Vec::new();
    let mut plans = Vec::new();
    for target in &job.targets {
        let mut report = new_report(target, &sources);
        let plan = analyze(target, &sources, cancel, &mut report);
        // An interrupted scan is incomplete, so its plan must not be used.
        plans.push(if cancelled() { Err(Failure::Cancelled) } else { plan });
        reports.push(report);
    }

    // All questions are asked before the first copy.
    for (target, plan) in job.targets.iter().zip(&mut plans) {
        let Ok(disk_plan) = plan else { continue };
        let changes = massive_changes(disk_plan, &sources);
        // Once cancelled, nobody is there to answer.
        let accepted =
            changes.is_empty() || (!cancelled() && observer.confirm(&target.name, &changes));
        if !accepted {
            *plan = Err(if cancelled() { Failure::Cancelled } else { Failure::Refused });
        }
    }

    review(job, &sources, &mut plans, cancel, observer);

    let sizes: Vec<u64> = plans.iter().map(|p| p.as_ref().map_or(0, DiskPlan::bytes)).collect();
    let total = sizes.iter().sum();
    let mut finished = 0;
    for (((target, plan), report), size) in
        job.targets.iter().zip(plans).zip(&mut reports).zip(sizes)
    {
        let result = plan.and_then(|plan| {
            if cancelled() {
                return Err(Failure::Cancelled);
            }
            let files = plan.folders.iter().map(|(_, folder)| folder.copies.len()).sum();
            observer.event(Event::DiskStarted { name: target.name.clone(), files });
            observer.event(Event::Progress { done: finished, total });
            let root = extended(&target.root);
            let base = root.join(BACKUP_DIR);
            let mut writer = Writer {
                archive: archive::new_folder(&base.join(ARCHIVE_DIR), now()),
                root,
                base,
                sources: &sources,
                observer,
                cancel,
                report,
                done: finished,
                total,
            };
            writer.execute(&plan)?;
            writer.finalize(job, now())?;
            observer.event(Event::DiskCompleted { volume_id: target.volume_id.clone(), at: now() });
            Ok(())
        });
        report.failure = result.err();
        finished += size;
    }
    if !cancelled() {
        observer.event(Event::Progress { done: total, total });
    }
    reports
}

/// Sets aside the disks that must not be written after all.
fn review(
    job: &Job,
    sources: &[Source],
    plans: &mut [Result<DiskPlan, Failure>],
    cancel: &AtomicBool,
    observer: &dyn Observer,
) {
    let summaries: Vec<_> = job
        .targets
        .iter()
        .zip(&*plans)
        .filter_map(|(target, plan)| Some(summary(target, plan.as_ref().ok()?, sources)))
        .collect();
    if summaries.is_empty() || cancel.load(Ordering::Relaxed) {
        return;
    }
    let mut decisions = observer.review(&summaries).into_iter();
    for plan in plans.iter_mut().filter(|p| p.is_ok()) {
        match decisions.next() {
            Some(Decision::Start) => {}
            Some(Decision::DiskLost) => *plan = Err(Failure::DiskLost),
            Some(Decision::Cancel) | None => *plan = Err(Failure::Cancelled),
        }
    }
}

fn summary(target: &Target, plan: &DiskPlan, sources: &[Source]) -> DiskSummary {
    let folders = plan.folders.iter().map(|(index, plan)| {
        let changed_files = plan.copies.iter().filter(|c| c.replaces.is_some()).count();
        FolderSummary {
            folder: sources[*index].folder.source.clone(),
            new_files: plan.copies.len() - changed_files,
            changed_files,
            deleted_files: plan.removals.len(),
            bytes: plan.bytes(),
        }
    });
    DiskSummary {
        volume_id: target.volume_id.clone(),
        name: target.name.clone(),
        free_bytes: target.free_bytes,
        folders: folders.collect(),
    }
}

fn read_source<'a>(folder: &'a Folder, job: &Job, cancel: &AtomicBool) -> Source<'a> {
    let root = extended(&folder.source);
    // A drive letter can end up designating a backup disk: never back it up onto itself.
    let on_target = job.targets.iter().any(|t| is_within(&folder.source, &t.root));
    let missing = on_target || is_missing(&root);
    let tree = (!missing).then(|| {
        let mut tree = scan(&root, cancel);
        // On the PC, these are files that happen to use our suffix.
        for (path, _) in std::mem::take(&mut tree.temp_files) {
            tree.issues.push(Issue { path, reason: Reason::Unsupported });
        }
        tree
    });
    Source { folder, root, tree }
}

fn is_missing(folder: &Path) -> bool {
    match fs::metadata(folder) {
        Ok(metadata) => !metadata.is_dir(),
        Err(e) => matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory),
    }
}

fn new_report(target: &Target, sources: &[Source]) -> DiskReport {
    // Shows paths as the user knows them, without the prefix for long paths.
    let shown = |source: &Source, path: &Path| match path.strip_prefix(&source.root) {
        Ok(rest) if rest.as_os_str().is_empty() => source.folder.source.clone(),
        Ok(rest) => source.folder.source.join(rest),
        Err(_) => path.to_owned(),
    };
    let mut report = DiskReport {
        volume_id: target.volume_id.clone(),
        name: target.name.clone(),
        failure: None,
        issues: Vec::new(),
        missing_folders: Vec::new(),
        links: Vec::new(),
        copied_files: 0,
        archived_files: 0,
    };
    for source in sources {
        let Some(tree) = &source.tree else {
            report.missing_folders.push(source.folder.source.clone());
            continue;
        };
        report.links.extend(tree.links.iter().map(|path| shown(source, path)));
        report.issues.extend(
            tree.issues.iter().map(|i| Issue { path: shown(source, &i.path), reason: i.reason }),
        );
    }
    report
}

/// Compares the sources with the copy of a disk, without writing anything.
fn analyze(
    target: &Target,
    sources: &[Source],
    cancel: &AtomicBool,
    report: &mut DiskReport,
) -> Result<DiskPlan, Failure> {
    let root = extended(&target.root);
    if !is_alive(&root) {
        return Err(Failure::DiskLost);
    }
    if sources.iter().all(|s| s.tree.is_none()) {
        return Err(Failure::NoFolderFound);
    }
    let mut plan = DiskPlan { folders: Vec::new(), temp_files: Vec::new() };
    let mut reclaimed = 0;
    for (index, source) in sources.iter().enumerate() {
        let Some(tree) = &source.tree else { continue };
        let copy_root = root.join(BACKUP_DIR).join(&source.folder.destination);
        let copy = match fs::symlink_metadata(&copy_root) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Tree::default(),
            _ => scan(&copy_root, cancel),
        };
        // Items of the copy that cannot be handled safely are left alone and reported.
        report.issues.extend(copy.issues.iter().cloned());
        report.issues.extend(
            copy.links.iter().map(|p| Issue { path: p.clone(), reason: Reason::Unsupported }),
        );
        for (path, size) in &copy.temp_files {
            plan.temp_files.push(path.clone());
            reclaimed += size;
        }
        plan.folders.push((index, compare(tree, &copy)));
    }
    if !is_alive(&root) {
        return Err(Failure::DiskLost);
    }
    let missing_bytes = plan.bytes().saturating_sub(target.free_bytes.saturating_add(reclaimed));
    if missing_bytes > 0 {
        return Err(Failure::NotEnoughSpace { missing_bytes });
    }
    Ok(plan)
}

impl DiskPlan {
    fn bytes(&self) -> u64 {
        self.folders.iter().map(|(_, plan)| plan.bytes()).sum()
    }
}

fn massive_changes(plan: &DiskPlan, sources: &[Source]) -> Vec<MassiveChange> {
    plan.folders
        .iter()
        .filter(|(_, plan)| plan.is_massive())
        .map(|(index, plan)| MassiveChange {
            folder: sources[*index].folder.source.clone(),
            affected_files: plan.affected_files(),
            existing_files: plan.existing_files,
            source_emptied: plan.source_emptied,
        })
        .collect()
}

fn is_alive(root: &Path) -> bool {
    fs::metadata(root).is_ok_and(|m| m.is_dir())
}

/// Brings one disk up to date.
struct Writer<'a> {
    root: PathBuf,
    base: PathBuf,
    archive: PathBuf,
    sources: &'a [Source<'a>],
    observer: &'a dyn Observer,
    cancel: &'a AtomicBool,
    report: &'a mut DiskReport,
    done: u64,
    total: u64,
}

impl Writer<'_> {
    fn execute(&mut self, plan: &DiskPlan) -> Result<(), Failure> {
        fs::create_dir_all(&self.base).map_err(|e| self.fatal(&e))?;
        for path in &plan.temp_files {
            let _ = fs::remove_file(path);
        }
        for (index, folder) in &plan.folders {
            let source = &self.sources[*index];
            let end = self.done + folder.bytes();
            // It may have disappeared since the analysis. Its copy is then left as it is.
            if !is_missing(&source.root) {
                self.update_folder(source, folder)?;
            }
            if is_missing(&source.root) {
                self.report.missing_folders.push(source.folder.source.clone());
                self.done = end;
                self.observer.event(Event::Progress { done: end, total: self.total });
            }
        }
        let is_untouched = self.report.copied_files + self.report.archived_files == 0;
        if is_untouched && self.report.missing_folders.len() == self.sources.len() {
            return Err(Failure::NoFolderFound);
        }
        Ok(())
    }

    fn update_folder(&mut self, source: &Source, plan: &FolderPlan) -> Result<(), Failure> {
        let destination = &source.folder.destination;
        let copy_root = self.base.join(destination);
        let archive_root = self.archive.join(destination);

        for path in &plan.removals {
            self.check_cancelled()?;
            let old = copy_root.join(path);
            match move_file(&old, &archive_root.join(path)) {
                Ok(()) => self.report.archived_files += 1,
                Err(e) => self.disk_error(&old, 0, &e)?,
            }
        }
        for path in &plan.removed_dirs {
            // Fails if something had to stay inside, which is what we want.
            let _ = fs::remove_dir(copy_root.join(path));
        }
        fs::create_dir_all(&copy_root).map_err(|e| self.fatal(&e))?;
        for path in &plan.new_dirs {
            if let Err(e) = fs::create_dir_all(copy_root.join(path)) {
                self.disk_error(&source.folder.source.join(path), 0, &e)?;
            }
        }

        for copy in &plan.copies {
            self.check_cancelled()?;
            let from = source.root.join(&copy.path);
            let shown = source.folder.source.join(&copy.path);
            let old = copy.replaces.as_ref().map(|p| (copy_root.join(p), archive_root.join(p)));
            let start = self.done;
            let result = copy_file(
                &from,
                &copy_root.join(&copy.path),
                old.as_ref().map(|(old, archived)| (old.as_path(), archived.as_path())),
                &|step| {
                    self.observer.step(step, &shown);
                    !self.cancel.load(Ordering::Relaxed)
                },
                &mut |bytes| {
                    // The file may have grown since the analysis.
                    let done = (self.done + bytes).min(start + copy.size);
                    self.done = done;
                    self.observer.event(Event::Progress { done, total: self.total });
                },
            );
            match result {
                Ok(()) => {
                    self.report.copied_files += 1;
                    self.report.archived_files += usize::from(old.is_some());
                }
                Err(CopyError::Cancelled) => return Err(Failure::Cancelled),
                // The whole folder is gone: `execute` reports it.
                Err(CopyError::Vanished | CopyError::Source(_)) if is_missing(&source.root) => {
                    return Ok(());
                }
                Err(CopyError::Vanished) => {}
                Err(CopyError::Source(reason)) => {
                    self.report.issues.push(Issue { path: shown, reason });
                }
                Err(CopyError::Disk(e)) => self.disk_error(&shown, copy.size, &e)?,
            }
            self.done = start + copy.size;
            self.observer.event(Event::Progress { done: self.done, total: self.total });
        }
        Ok(())
    }

    /// Last operations of a backup that reached its end.
    fn finalize(&mut self, job: &Job, now: DateTime<Local>) -> Result<(), Failure> {
        self.check_cancelled()?;
        write_atomic(&self.base.join(CONFIG_FILE), &job.config_text).map_err(|e| self.fatal(&e))?;
        archive::purge(&self.base.join(ARCHIVE_DIR), now.date_naive(), job.retention_days);
        if is_alive(&self.root) { Ok(()) } else { Err(Failure::DiskLost) }
    }

    fn check_cancelled(&self) -> Result<(), Failure> {
        if self.cancel.load(Ordering::Relaxed) { Err(Failure::Cancelled) } else { Ok(()) }
    }

    /// Reports an error limited to one file, or stops if the disk itself is at fault.
    fn disk_error(&mut self, path: &Path, size: u64, error: &io::Error) -> Result<(), Failure> {
        let full = error.kind() == io::ErrorKind::StorageFull;
        // Windows also answers "disk full" when a file exceeds the FAT32 limit.
        let reason = if full && size > FAT32_MAX_FILE { Reason::TooLarge } else { error.into() };
        if !is_alive(&self.root) || (full && reason != Reason::TooLarge) {
            return Err(self.fatal(error));
        }
        self.report.issues.push(Issue { path: path.to_owned(), reason });
        Ok(())
    }

    fn fatal(&self, error: &io::Error) -> Failure {
        if !is_alive(&self.root) {
            Failure::DiskLost
        } else if error.kind() == io::ErrorKind::StorageFull {
            Failure::DiskFull
        } else {
            Failure::NotWritable(error.into())
        }
    }
}
