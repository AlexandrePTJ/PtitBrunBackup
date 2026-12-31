// No console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::error::Error;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ptitbrun_backup::engine::CONFIG_FILE;
use ptitbrun_backup::platform::simulated::{
    Arguments, SimulatedPlatform, UPDATED, parse_arguments,
};
use ptitbrun_backup::platform::{InstanceLock, Platform};
use ptitbrun_backup::ui::{App, FolderPicker, Paths, Updates};
use ptitbrun_backup::update::{self, Installer, Source};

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
    let arguments = parse_arguments(std::env::args_os().skip(1))?;
    let Arguments { disks, duration, .. } = &arguments;
    let app_data = std::env::var_os("APPDATA").ok_or("APPDATA is not defined")?;
    let app_data = Path::new(&app_data);
    if disks.is_empty() {
        if arguments.has_duration {
            return Err("--simulate-duration requires --simulate-disk".into());
        }
        let activate = || activate_window("PtitBrunBackup");
        let data_dir = app_data.join("PtitBrunBackup");
        let platform = Arc::new(WindowsPlatform);
        return start(&data_dir, platform, Box::new(pick_folder), &arguments, activate);
    }
    let platform = SimulatedPlatform {
        disks: disks.clone(),
        system: Box::new(WindowsPlatform),
        duration: *duration,
    };
    let activate = || activate_window("PtitBrunBackup (simulation)");
    // The real settings must neither be used nor changed.
    let data_dir = app_data.join("PtitBrunBackup-simulation");
    start(&data_dir, Arc::new(platform), Box::new(pick_folder), &arguments, activate)
}

#[cfg(not(windows))]
fn run() -> Result<(), Box<dyn Error>> {
    use ptitbrun_backup::platform::fake::FakePlatform;
    let arguments = parse_arguments(std::env::args_os().skip(1))?;
    let (disks, duration) = (arguments.disks.clone(), arguments.duration);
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
    start(&settings, platform, dev_picker(dir.join("pc")), &arguments, || {
        eprintln!("Already running");
    })
}

fn start(
    data_dir: &Path,
    platform: Arc<dyn Platform>,
    picker: FolderPicker,
    arguments: &Arguments,
    activate_running_instance: impl FnOnce(),
) -> Result<(), Box<dyn Error>> {
    let lock_path = data_dir.join("instance.lock");
    let Some(lock) = InstanceLock::acquire(&lock_path)? else {
        activate_running_instance();
        return Ok(());
    };
    let paths = Paths { config: data_dir.join(CONFIG_FILE), state: data_dir.join("state.toml") };
    let app = App::new(platform, paths, picker)?;
    let simulation = !arguments.disks.is_empty();
    app.main.set_simulation(simulation);

    let program = std::env::current_exe()?;
    if arguments.updated {
        let (program, data_dir) = (program.clone(), data_dir.to_owned());
        app.show_updated(move || {
            // Without it, the previous version comes back: nothing else can be done here.
            if update::confirm(&data_dir).is_ok() {
                update::clean_up(program);
            }
        });
    } else {
        update::clean_up(program.clone());
    }
    // Kept until the end if there is no update.
    let mut lock = Some(lock);
    if let Some(source) = update_source(arguments) {
        let given = std::env::args_os().skip(1).filter(|a| a != UPDATED);
        app.enable_updates(Updates {
            source,
            keys: update::KEYS.to_vec(),
            current: update::current_version(),
            installer: Installer {
                program,
                data_dir: data_dir.to_owned(),
                arguments: given.chain([UPDATED.into()]).collect(),
                lock: Mutex::new(lock.take()),
                lock_path,
                patience: Duration::from_secs(30),
            },
            open_page,
        });
    }
    app.run()?;
    Ok(())
}

/// A trial with simulated disks does not use the network.
fn update_source(arguments: &Arguments) -> Option<Box<dyn Source>> {
    if let Some(folder) = &arguments.update_from {
        return Some(Box::new(update::Folder(folder.clone())));
    }
    #[cfg(windows)]
    if arguments.disks.is_empty() {
        return Some(Box::new(update::GitHub));
    }
    None
}

fn open_page() {
    #[cfg(windows)]
    ptitbrun_backup::platform::windows::open_page(update::PAGE);
    #[cfg(not(windows))]
    eprintln!("{}", update::PAGE);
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
