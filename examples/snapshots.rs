//! Draws the states of the window without displaying anything, to compare them with the mockups.
//!
//! `cargo run --example snapshots -- <folder> [language] [group]` writes PPM images to the folder.

use std::cell::RefCell;
use std::error::Error;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use chrono::Local;
use ptitbrun_backup::engine::config::{Config, Disk};
use ptitbrun_backup::engine::state::State;
use ptitbrun_backup::platform::fake::FakePlatform;
use ptitbrun_backup::ui::{App, Command, MainWindow, Page, Paths, Picture, Texts, Theme};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint::{ComponentHandle, Model, PhysicalSize, Rgb8Pixel};

const NORMAL: (u32, u32) = (560, 520);
const SMALL: (u32, u32) = (440, 440);
const LARGE: (u32, u32) = (960, 720);
const LONG_NAME: &str = "COMPTABILITE_DEVIS_ET_FACTURES_1";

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

type Group = fn(&Path, &str);

/// A folder with its own settings and disks, removed at the end.
struct Scene {
    dir: tempfile::TempDir,
    out: PathBuf,
    language: String,
}

impl Scene {
    /// `disks` are authorized, with the age in days of their last backup.
    fn new(out: &Path, language: &str, disks: &[(&str, i64)]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let scene = Self { dir, out: out.to_owned(), language: language.to_owned() };
        for sub in ["pc/Documents", "pc/Pictures", "disks", "settings"] {
            fs::create_dir_all(scene.path(sub)).unwrap();
        }
        let mut config = Config::default();
        let mut state = State::default();
        for (name, days) in disks {
            config.disks.push(Disk { volume_id: (*name).into(), name: (*name).into() });
            if *days >= 0 {
                state.set_last_backup(name, Local::now() - chrono::Duration::days(*days));
            }
        }
        if !disks.is_empty() {
            config.add_folder(&scene.path("pc/Documents"), &[]).unwrap();
            config.add_folder(&scene.path("pc/Pictures"), &[]).unwrap();
            config.save(&scene.path("settings/config.toml")).unwrap();
            state.save(&scene.path("settings/state.toml")).unwrap();
        }
        scene
    }

    fn path(&self, relative: &str) -> PathBuf {
        self.dir.path().join(relative)
    }

    fn connect(&self, disk: &str) {
        fs::create_dir(self.path("disks").join(disk)).unwrap();
    }

    fn start(&self) -> Rc<App> {
        let platform = FakePlatform {
            disks_dir: self.path("disks"),
            language: Some(self.language.clone()),
            duration: None,
        };
        let paths = Paths {
            config: self.path("settings/config.toml"),
            state: self.path("settings/state.toml"),
        };
        let quotes = self.path("pc/Documents/Quotes");
        let picker = Box::new(move |_: &slint::Window, result: Sender<Option<PathBuf>>| {
            result.send(Some(quotes.clone())).unwrap();
        });
        let app = App::new(Arc::new(platform), paths, picker).unwrap();
        // The first list of disks arrives at once.
        std::thread::sleep(Duration::from_millis(60));
        app.tick();
        app
    }

    fn draw(&self, app: &App, name: &str, size: (u32, u32)) {
        draw(&app.main, size, &self.out.join(format!("{name}-{}.ppm", self.language)));
    }

    fn write_documents(&self, text: &str) {
        for n in 0..60 {
            fs::write(self.path(&format!("pc/Documents/{n}.txt")), text).unwrap();
        }
    }
}

fn draw(main: &MainWindow, size: (u32, u32), file: &Path) {
    let _ = main.show();
    main.window().set_size(PhysicalSize::new(size.0, size.1));
    std::thread::sleep(Duration::from_millis(20));
    slint::platform::update_timers_and_animations();
    WINDOWS.with_borrow(|list| {
        let same = |w: &&Rc<MinimalSoftwareWindow>| std::ptr::eq(w.window(), main.window());
        let window = list.iter().find(same).expect("window created by this platform");
        let mut pixels = vec![Rgb8Pixel::default(); (size.0 * size.1) as usize];
        // Conditional elements are created on the first pass and laid out on the next ones.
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

fn wait(app: &App, what: &str, condition: impl Fn(&MainWindow) -> bool) {
    let start = Instant::now();
    while !condition(&app.main) {
        assert!(start.elapsed() < Duration::from_secs(20), "timeout: {what}");
        std::thread::sleep(Duration::from_millis(2));
        app.tick();
    }
}

fn back_up(app: &App) {
    app.main.invoke_run(Command::BackUp);
    if review(app) {
        app.main.invoke_start_copy();
    }
    wait(app, "the end of the backup", |main| !main.get_busy());
}

/// Waits for the end of the search. Returns whether there is something to review.
fn review(app: &App) -> bool {
    wait(app, "the end of the search", |main| main.get_page() == Page::Review || !main.get_busy());
    app.main.get_page() == Page::Review
}

fn main() -> Result<(), Box<dyn Error>> {
    let out = PathBuf::from(std::env::args().nth(1).ok_or("missing output folder")?);
    let language = std::env::args().nth(2).unwrap_or("fr".into());
    slint::platform::set_platform(Box::new(Headless))?;
    // One group per run lets a script draw them at the same time.
    let group = std::env::args().nth(3).unwrap_or_default();
    let groups: [(&str, Group); 7] = [
        ("waiting", waiting),
        ("everyday", everyday),
        ("reviews", reviews),
        ("problems", problems),
        ("questions", questions),
        ("motion", motion),
        ("updates", updates),
    ];
    for (_, draw) in groups.iter().filter(|(name, _)| group.is_empty() || group == *name) {
        draw(&out, &language);
    }
    Ok(())
}

fn waiting(out: &Path, language: &str) {
    let both = [("MAISON", 6), ("BUREAU", 21)];
    let scene = Scene::new(out, language, &both);
    let app = scene.start();
    scene.draw(&app, "G1", NORMAL);
    app.main.global::<Theme>().invoke_force_dark(true);
    scene.draw(&app, "G1-dark", NORMAL);
    let scene = Scene::new(out, language, &[("MAISON", 21), ("BUREAU", 65)]);
    scene.draw(&scene.start(), "G7", NORMAL);

    scene_connected(out, language, &both[..1], "G2");
    scene_connected(out, language, &both, "G3");
    let four = [("MAISON", 6), ("BUREAU", 21), (LONG_NAME, 65), ("PHOTOS", -1)];
    scene_connected(out, language, &four, "S1");
    scene_connected(out, language, &[(LONG_NAME, 21)], "S2");

    let scene = Scene::new(out, language, &[]);
    scene.draw(&scene.start(), "H5", NORMAL);
    fs::write(scene.path("settings/config.toml"), "damaged [").unwrap();
    scene.draw(&scene.start(), "H6", NORMAL);
    let scene = Scene::new(out, language, &both);
    for disk in ["MAISON", "CLONE"] {
        scene.connect(disk);
    }
    fs::write(scene.path("disks/CLONE/.volume-id"), "MAISON").unwrap();
    scene.draw(&scene.start(), "H7", NORMAL);
}

fn scene_connected(out: &Path, language: &str, disks: &[(&str, i64)], name: &str) {
    let scene = Scene::new(out, language, disks);
    for (disk, _) in disks {
        scene.connect(disk);
    }
    let app = scene.start();
    scene.draw(&app, name, NORMAL);
    scene.draw(&app, &format!("{name}-small"), SMALL);
    scene.draw(&app, &format!("{name}-large"), LARGE);
    app.main.global::<Theme>().invoke_force_dark(true);
    scene.draw(&app, &format!("{name}-dark"), NORMAL);
}

fn everyday(out: &Path, language: &str) {
    let scene = Scene::new(out, language, &[("MAISON", 6), ("BUREAU", 21)]);
    scene.connect("MAISON");
    let app = scene.start();
    fs::write(scene.path("pc/Documents/a.txt"), "1").unwrap();
    // Enough data to draw the window before the end.
    fs::write(scene.path("pc/Documents/large.bin"), vec![1u8; 1500 << 20]).unwrap();
    app.main.invoke_run(Command::BackUp);
    scene.draw(&app, "G4", NORMAL);
    review(&app);
    app.main.invoke_start_copy();
    wait(&app, "progress", |main| main.get_progress() > 0.1);
    scene.draw(&app, "G5", NORMAL);
    app.main.invoke_request_close();
    scene.draw(&app, "Q3", NORMAL);
    scene.draw(&app, "Q3-small", SMALL);
    app.main.invoke_answer_stop(false);
    wait(&app, "the end", |main| !main.get_busy());
    fs::write(scene.path("pc/Documents/large.bin"), vec![2u8; 1000 << 20]).unwrap();
    app.main.invoke_run(Command::BackUp);
    review(&app);
    app.main.invoke_start_copy();
    wait(&app, "the copy", |main| main.get_progress() > 0.01);
    app.main.invoke_stop();
    app.main.invoke_answer_stop(true);
    wait(&app, "the end", |main| !main.get_busy());
    scene.draw(&app, "cancelled", NORMAL);
    fs::remove_file(scene.path("pc/Documents/large.bin")).unwrap();
    back_up(&app);
    scene.draw(&app, "G6", NORMAL);
    app.main.global::<Theme>().invoke_force_dark(true);
    scene.draw(&app, "G6-dark", NORMAL);
}

fn reviews(out: &Path, language: &str) {
    let scene = Scene::new(out, language, &[("MAISON", 6), ("BUREAU", 21), (LONG_NAME, 65)]);
    scene.connect("MAISON");
    let app = scene.start();
    let create = |name: String, size: u64| {
        File::create(scene.path("pc").join(name)).unwrap().set_len(size).unwrap();
    };
    for n in 0..200 {
        create(format!("Documents/{n}.txt"), 10);
    }
    back_up(&app);
    for n in 0..12 {
        create(format!("Documents/{n}.txt"), 5 << 20);
    }
    for n in 0..3 {
        fs::remove_file(scene.path(&format!("pc/Documents/{}.txt", n + 100))).unwrap();
    }
    for n in 0..34 {
        create(format!("Documents/new {n}.txt"), 5 << 20);
    }
    // Takes no room on the PC.
    for n in 0..86 {
        create(format!("Pictures/{n}.jpg"), 19 << 20);
    }
    let draw_all = |name: &str| {
        scene.draw(&app, name, NORMAL);
        scene.draw(&app, &format!("{name}-small"), SMALL);
    };
    app.main.invoke_run(Command::BackUp);
    assert!(review(&app));
    draw_all("G8");
    scene.draw(&app, "G8-large", LARGE);
    let theme = app.main.global::<Theme>();
    theme.set_keyboard(true);
    theme.invoke_force_dark(true);
    scene.draw(&app, "G8-dark", NORMAL);
    theme.invoke_force_dark(false);
    theme.set_keyboard(false);
    app.main.invoke_cancel_review();

    scene.connect("BUREAU");
    wait(&app, "two disks", |main| main.get_picture() == Picture::Two);
    app.main.invoke_run(Command::BackUp);
    assert!(review(&app));
    draw_all("G9");
    app.main.invoke_cancel_review();
    scene.connect(LONG_NAME);
    wait(&app, "three disks", |main| main.get_picture() == Picture::Several);
    app.main.invoke_run(Command::BackUp);
    assert!(review(&app));
    draw_all("G9-three");
    app.main.invoke_cancel_review();

    let scene = Scene::new(out, language, &[("MAISON", 6)]);
    scene.connect("MAISON");
    fs::write(scene.path("pc/Documents/a.txt"), "1").unwrap();
    let app = scene.start();
    back_up(&app);
    app.main.invoke_run(Command::BackUp);
    assert!(!review(&app));
    scene.draw(&app, "G10", NORMAL);
    scene.draw(&app, "G10-small", SMALL);
}

/// The box closing at the end of a copy, then the copy without animations.
fn motion(out: &Path, language: &str) {
    let scene = Scene::new(out, language, &[("MAISON", 6)]);
    scene.connect("MAISON");
    let app = scene.start();
    // `tick` is not called: only what the pictures do matters here.
    app.main.set_picture(Picture::Copying);
    scene.draw(&app, "closing-0", NORMAL);
    app.main.set_picture(Picture::Done);
    let start = Instant::now();
    for n in 1..=8 {
        scene.draw(&app, &format!("closing-{n}"), NORMAL);
        println!("closing-{n}: {:?}", start.elapsed());
        std::thread::sleep(Duration::from_millis(80));
    }
    let theme = app.main.global::<Theme>();
    theme.set_reduced_motion(true);
    theme.set_keyboard(true);
    app.main.set_picture(Picture::Copying);
    scene.draw(&app, "still", NORMAL);

    fs::write(scene.path("pc/Documents/large.bin"), vec![1u8; 900 << 20]).unwrap();
    app.main.invoke_run(Command::BackUp);
    review(&app);
    app.main.invoke_start_copy();
    wait(&app, "the copy", |main| main.get_progress() > 0.1);
    let texts = app.main.global::<Texts>();
    app.main.set_files(texts.invoke_file_position("12 312".into(), "12 340".into()));
    app.main.set_time_left(texts.invoke_minutes_left(25));
    scene.draw(&app, "copy", NORMAL);
    app.main.set_current_file(
        "Compte rendu de la réunion du conseil d’école, version finale corrigée.docx".into(),
    );
    scene.draw(&app, "copy-small", SMALL);
    theme.invoke_force_dark(true);
    scene.draw(&app, "copy-dark", NORMAL);
    app.main.invoke_stop();
    app.main.invoke_answer_stop(true);
    wait(&app, "the end", |main| !main.get_busy());
}

fn problems(out: &Path, language: &str) {
    let disks = [("MAISON", 6), ("BUREAU", 21)];
    let scene = Scene::new(out, language, &disks);
    scene.connect("MAISON");
    let app = scene.start();
    // Takes no room on the PC.
    let huge = scene.path("pc/Documents/huge.bin");
    File::create(&huge).unwrap().set_len(422 << 30).unwrap();
    back_up(&app);
    scene.draw(&app, "H3", NORMAL);
    fs::remove_file(&huge).unwrap();

    fs::remove_dir_all(scene.path("pc/Pictures")).unwrap();
    let long = "pc/Documents/Farm/School visits/School year 2026-2027/Nursery and primary";
    fs::create_dir_all(scene.path(long)).unwrap();
    fs::write(scene.path(long).join("Booking.txt"), "x").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = scene.path(long).join("Booking.txt");
        fs::set_permissions(file, fs::Permissions::from_mode(0o000)).unwrap();
        std::os::unix::fs::symlink("/", scene.path("pc/Documents/Shortcut")).unwrap();
    }
    back_up(&app);
    scene.draw(&app, "H1", NORMAL);
    scene.draw(&app, "H1-small", SMALL);
    app.main.invoke_run(Command::SeeList);
    scene.draw(&app, "L1", NORMAL);
    scene.draw(&app, "L1-small", SMALL);
    app.main.invoke_leave_list();
    fs::remove_dir_all(scene.path("disks/MAISON")).unwrap();
    app.main.invoke_run(Command::BackUp);
    wait(&app, "the loss of the disk", |main| !main.get_busy());
    wait(&app, "its disconnection", |main| main.get_buttons().row_count() == 0);
    scene.draw(&app, "H2", NORMAL);
    scene.draw(&app, "S3", SMALL);

    let scene = Scene::new(out, language, &disks);
    scene.connect("MAISON");
    scene.connect("BUREAU");
    // A file in place of the backup folder prevents writing.
    fs::write(scene.path("disks/BUREAU/PtitBrunBackup"), "").unwrap();
    let app = scene.start();
    back_up(&app);
    scene.draw(&app, "H4", NORMAL);
    scene.draw(&app, "H4-small", SMALL);
    app.main.global::<Theme>().invoke_force_dark(true);
    scene.draw(&app, "H4-dark", NORMAL);
}

fn questions(out: &Path, language: &str) {
    let scene = Scene::new(out, language, &[("MAISON", 6), ("BUREAU", 21)]);
    scene.connect("MAISON");
    scene.connect("PHOTOS");
    let app = scene.start();
    scene.write_documents("1");
    fs::write(scene.path("pc/Pictures/a.png"), "1").unwrap();
    back_up(&app);
    scene.write_documents("22");
    fs::remove_file(scene.path("pc/Pictures/a.png")).unwrap();
    app.main.invoke_run(Command::BackUp);
    wait(&app, "the question", |main| main.get_page() == Page::Question);
    scene.draw(&app, "Q1", NORMAL);
    scene.draw(&app, "Q1-small", SMALL);
    app.main.invoke_answer(true);
    scene.draw(&app, "Q2", NORMAL);
    app.main.invoke_answer(false);
    wait(&app, "the end", |main| main.get_page() == Page::State && !main.get_busy());
    scene.draw(&app, "refused", NORMAL);

    fs::create_dir(scene.path("pc/Documents/Quotes")).unwrap();
    app.main.invoke_run(Command::OpenSettings);
    app.main.invoke_add_folder();
    app.tick();
    scene.draw(&app, "R1", (560, 1048));
    scene.draw(&app, "R1-small", SMALL);
    app.main.global::<Theme>().invoke_force_dark(true);
    scene.draw(&app, "R1-dark", NORMAL);
}

fn updates(out: &Path, language: &str) {
    let scene = Scene::new(out, language, &[("HOME", 3), ("OFFICE", 9)]);
    scene.connect("HOME");
    let app = scene.start();
    app.main.set_can_update(true);
    scene.draw(&app, "update-link", NORMAL);
    scene.draw(&app, "update-link-small", SMALL);
    app.show_updated(|| {});
    scene.draw(&app, "updated", NORMAL);
    scene.draw(&app, "updated-small", SMALL);

    // The texts come from the application, but nothing is downloaded.
    let texts = app.main.global::<Texts>();
    app.main.set_can_update(false);
    app.main.set_can_open_settings(false);
    app.main.set_state_title(texts.invoke_updating());
    app.main.set_state_sentence(texts.invoke_updating_help());
    app.main.set_picture(Picture::Searching);
    app.main.set_buttons(slint::ModelRc::default());
    app.main.set_busy(true);
    app.main.set_can_stop(true);
    app.main.set_progress(0.5);
    app.main.set_progress_text(texts.invoke_percentage(50));
    scene.draw(&app, "updating", NORMAL);
    scene.draw(&app, "updating-small", SMALL);
}
