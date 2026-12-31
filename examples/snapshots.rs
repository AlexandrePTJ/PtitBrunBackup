//! Draws the main states of the windows in both languages, without displaying anything.
//!
//! `cargo run --example snapshots -- <folder>` writes PPM images to the folder.

use std::cell::RefCell;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use chrono::Local;
use ptitbrun_backup::engine::config::{Config, Disk};
use ptitbrun_backup::engine::state::State;
use ptitbrun_backup::platform::fake::FakePlatform;
use ptitbrun_backup::ui::{App, Dialog, Paths};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint::{ComponentHandle, Model, PhysicalSize, Rgb8Pixel};

thread_local! {
    static WINDOWS: RefCell<Vec<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(Vec::new()) };
}

struct Headless;

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        WINDOWS.with_borrow_mut(|list| list.push(window.clone()));
        Ok(window)
    }
}

fn draw(component: &impl ComponentHandle, size: (u32, u32), file: &Path) {
    let _ = component.show();
    component.window().set_size(PhysicalSize::new(size.0, size.1));
    // Conditional elements are created on the first pass and laid out on the next ones.
    std::thread::sleep(Duration::from_millis(20));
    slint::platform::update_timers_and_animations();
    WINDOWS.with_borrow(|list| {
        let same = |w: &&Rc<MinimalSoftwareWindow>| std::ptr::eq(w.window(), component.window());
        let window = list.iter().find(same).expect("window created by this platform");
        let mut pixels = vec![Rgb8Pixel::default(); (size.0 * size.1) as usize];
        for _ in 0..3 {
            window.request_redraw();
            window.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, size.0 as usize);
            });
        }
        let mut image = format!("P6 {} {} 255\n", size.0, size.1).into_bytes();
        image.extend(pixels.iter().flat_map(|p| [p.r, p.g, p.b]));
        fs::write(file, image).unwrap();
    });
}

fn wait(app: &App, condition: impl Fn(&App) -> bool) {
    while !condition(app) {
        std::thread::sleep(Duration::from_millis(5));
        app.tick();
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let out = PathBuf::from(std::env::args().nth(1).ok_or("missing output folder")?);
    slint::platform::set_platform(Box::new(Headless))?;
    for language in ["en", "fr"] {
        snapshots(&out, language)?;
    }
    Ok(())
}

fn snapshots(out: &Path, language: &str) -> Result<(), Box<dyn Error>> {
    const MAIN: (u32, u32) = (560, 520);
    const SETTINGS: (u32, u32) = (640, 640);
    let file = |name: &str| out.join(format!("{name}-{language}.ppm"));
    let dir = tempfile::tempdir()?;
    let path = |name: &str| dir.path().join(name);
    for sub in ["pc/Documents", "pc/Photos", "disks", "settings"] {
        fs::create_dir_all(path(sub))?;
    }
    let start = || {
        let platform =
            FakePlatform { disks_dir: path("disks"), language: Some(language.to_owned()) };
        let paths =
            Paths { config: path("settings/config.toml"), state: path("settings/state.toml") };
        App::new(Arc::new(platform), paths, Box::new(|_, _| {}))
    };
    let connected = |count| {
        move |app: &App| app.main.get_disks().iter().filter(|d| d.connected).count() == count
    };

    draw(&start()?.main, MAIN, &file("1-not-configured"));

    let mut config = Config::default();
    for name in ["BACKUP 1", "BACKUP 2"] {
        config.disks.push(Disk { volume_id: name.into(), name: name.into() });
    }
    config.add_folder(&path("pc/Documents"), &[]).unwrap();
    config.add_folder(&path("pc/Photos"), &[]).unwrap();
    config.save(&path("settings/config.toml"))?;
    let mut state = State::default();
    state.set_last_backup("BACKUP 1", Local::now() - chrono::Duration::days(6));
    state.set_last_backup("BACKUP 2", Local::now() - chrono::Duration::days(21));
    state.save(&path("settings/state.toml"))?;

    let app = start()?;
    draw(&app.main, MAIN, &file("2-no-disk"));
    fs::create_dir(path("disks/BACKUP 1"))?;
    wait(&app, connected(1));
    draw(&app.main, MAIN, &file("3-one-disk"));
    fs::create_dir(path("disks/BACKUP 2"))?;
    wait(&app, connected(2));
    draw(&app.main, MAIN, &file("4-two-disks"));

    let write_all = |text: &str| {
        (0..60).try_for_each(|n| fs::write(path(&format!("pc/Documents/{n}.txt")), text))
    };
    write_all("1")?;
    app.main.invoke_back_up();
    wait(&app, |app| !app.main.get_running());
    draw(&app.main, MAIN, &file("5-success"));

    write_all("22")?;
    fs::remove_dir(path("pc/Photos"))?;
    app.main.invoke_back_up();
    wait(&app, |app| app.main.get_dialog() == Dialog::Massive);
    draw(&app.main, MAIN, &file("6-massive"));
    app.main.window().dispatch_event(slint::platform::WindowEvent::CloseRequested);
    draw(&app.main, MAIN, &file("7-closing"));
    app.main.invoke_answer(false);
    app.main.invoke_answer(false);
    wait(&app, |app| app.main.get_dialog() == Dialog::Massive);
    app.main.invoke_answer(true);
    wait(&app, |app| !app.main.get_running());
    draw(&app.main, MAIN, &file("8-problems"));
    app.main.invoke_show_details(1);
    draw(&app.main, MAIN, &file("9-details"));
    app.main.invoke_answer(true);

    fs::write(path("pc/Documents/large.bin"), vec![1u8; 400 << 20])?;
    app.main.invoke_back_up();
    // The first disk still has the changes refused above.
    wait(&app, |app| app.main.get_dialog() == Dialog::Massive);
    app.main.invoke_answer(true);
    wait(&app, |app| app.main.get_progress_known() && app.main.get_progress() > 0.3);
    draw(&app.main, MAIN, &file("10-running"));
    wait(&app, |app| !app.main.get_running());

    fs::create_dir(path("disks/USB STICK"))?;
    app.main.invoke_configure();
    wait(&app, |app| app.settings.get_disks().row_count() == 3);
    app.settings.invoke_remove_folder(1);
    draw(&app.settings, SETTINGS, &file("11-settings"));
    Ok(())
}
