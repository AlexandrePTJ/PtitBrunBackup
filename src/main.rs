// No console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use ptitbrun_backup::engine::CONFIG_FILE;
use ptitbrun_backup::platform::{InstanceLock, Platform};
use ptitbrun_backup::ui::{App, FolderPicker, Paths};

fn main() -> Result<(), Box<dyn Error>> {
    #[cfg(windows)]
    {
        use ptitbrun_backup::platform::windows::{WindowsPlatform, activate_window};
        let app_data = std::env::var_os("APPDATA").ok_or("APPDATA is not defined")?;
        let data_dir = Path::new(&app_data).join("PtitBrunBackup");
        let activate = || activate_window("PtitBrunBackup");
        start(&data_dir, Arc::new(WindowsPlatform), Box::new(pick_folder), activate)
    }
    #[cfg(not(windows))]
    {
        use ptitbrun_backup::platform::fake::FakePlatform;
        let dir = std::env::var_os("PTITBRUN_DEV_DIR").ok_or(
            "Only Windows is supported. For development, see PTITBRUN_DEV_DIR in README.md",
        )?;
        let dir = std::path::absolute(dir)?;
        let platform =
            FakePlatform { disks_dir: dir.join("disks"), language: std::env::var("LANG").ok() };
        let picker = dev_picker(dir.join("pc"));
        start(&dir.join("settings"), Arc::new(platform), picker, || {
            eprintln!("Already running");
        })
    }
}

fn start(
    data_dir: &Path,
    platform: Arc<dyn Platform>,
    picker: FolderPicker,
    activate_running_instance: impl FnOnce(),
) -> Result<(), Box<dyn Error>> {
    let Some(_lock) = InstanceLock::acquire(&data_dir.join("instance.lock"))? else {
        activate_running_instance();
        return Ok(());
    };
    let paths = Paths { config: data_dir.join(CONFIG_FILE), state: data_dir.join("state.toml") };
    App::new(platform, paths, picker)?.run()?;
    Ok(())
}

/// The picker of Windows blocks, hence the thread.
#[cfg(windows)]
fn pick_folder(
    window: &slint::Window,
    result: std::sync::mpsc::Sender<Option<std::path::PathBuf>>,
) {
    let dialog = rfd::FileDialog::new().set_parent(&window.window_handle());
    std::thread::spawn(move || {
        let _ = result.send(dialog.pick_folder());
    });
}

/// Picks the subfolders of `pc` one after the other.
#[cfg(not(windows))]
fn dev_picker(pc: std::path::PathBuf) -> FolderPicker {
    let next = std::cell::Cell::new(0);
    Box::new(move |_, result| {
        let mut folders: Vec<_> =
            std::fs::read_dir(&pc).into_iter().flatten().flatten().map(|i| i.path()).collect();
        folders.sort();
        let index = next.replace(next.get() + 1);
        let _ = result.send(folders.get(index % folders.len().max(1)).cloned());
    })
}
