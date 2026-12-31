// No console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use ptitbrun_backup::engine::CONFIG_FILE;
use ptitbrun_backup::platform::simulated::{Arguments, SimulatedPlatform, parse_arguments};
use ptitbrun_backup::platform::{InstanceLock, Platform};
use ptitbrun_backup::ui::{App, FolderPicker, Paths};

fn main() -> Result<(), Box<dyn Error>> {
    let result = run();
    // Nobody would see the error output, since there is no console.
    #[cfg(windows)]
    if let Err(error) = &result {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("PtitBrunBackup")
            .set_description(error.to_string())
            .show();
    }
    result
}

#[cfg(windows)]
fn run() -> Result<(), Box<dyn Error>> {
    use ptitbrun_backup::platform::windows::{WindowsPlatform, activate_window};
    let Arguments { disks, duration } = parse_arguments(std::env::args_os().skip(1))?;
    let app_data = std::env::var_os("APPDATA").ok_or("APPDATA is not defined")?;
    let app_data = Path::new(&app_data);
    if disks.is_empty() {
        if std::env::args_os().len() > 1 {
            return Err("--simulate-duration requires --simulate-disk".into());
        }
        let activate = || activate_window("PtitBrunBackup");
        let data_dir = app_data.join("PtitBrunBackup");
        return start(&data_dir, Arc::new(WindowsPlatform), Box::new(pick_folder), false, activate);
    }
    let platform = SimulatedPlatform { disks, system: Box::new(WindowsPlatform), duration };
    let activate = || activate_window("PtitBrunBackup (simulation)");
    // The real settings must neither be used nor changed.
    let data_dir = app_data.join("PtitBrunBackup-simulation");
    start(&data_dir, Arc::new(platform), Box::new(pick_folder), true, activate)
}

#[cfg(not(windows))]
fn run() -> Result<(), Box<dyn Error>> {
    use ptitbrun_backup::platform::fake::FakePlatform;
    let Arguments { disks, duration } = parse_arguments(std::env::args_os().skip(1))?;
    let dir = std::env::var_os("PTITBRUN_DEV_DIR")
        .ok_or("Only Windows is supported. For development, see PTITBRUN_DEV_DIR in README.md")?;
    let dir = std::path::absolute(dir)?;
    let language = std::env::var("LANG").ok();
    let simulation = !disks.is_empty();
    let system = FakePlatform { disks_dir: dir.join("disks"), language, duration };
    let platform: Arc<dyn Platform> = if simulation {
        Arc::new(SimulatedPlatform { disks, system: Box::new(system), duration })
    } else {
        Arc::new(system)
    };
    let settings = dir.join(if simulation { "settings-simulation" } else { "settings" });
    start(&settings, platform, dev_picker(dir.join("pc")), simulation, || {
        eprintln!("Already running");
    })
}

fn start(
    data_dir: &Path,
    platform: Arc<dyn Platform>,
    picker: FolderPicker,
    simulation: bool,
    activate_running_instance: impl FnOnce(),
) -> Result<(), Box<dyn Error>> {
    let Some(_lock) = InstanceLock::acquire(&data_dir.join("instance.lock"))? else {
        activate_running_instance();
        return Ok(());
    };
    let paths = Paths { config: data_dir.join(CONFIG_FILE), state: data_dir.join("state.toml") };
    let app = App::new(platform, paths, picker)?;
    app.main.set_simulation(simulation);
    app.run()?;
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
