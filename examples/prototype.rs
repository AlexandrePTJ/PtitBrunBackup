//! Shows the prototype of the new design, to check it on Windows.
//!
//! `cargo run --example prototype` opens the window.
//! `cargo run --example prototype -- <folder>` writes PPM images to the folder instead.

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::cell::RefCell;
use std::error::Error;
use std::fs;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use ptitbrun_backup::ui::{PrototypeWindow, Theme};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint::{ComponentHandle, PhysicalSize, Rgb8Pixel};

thread_local! {
    static WINDOW: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) };
}

struct Headless;

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        WINDOW.with_borrow_mut(|w| *w = Some(window.clone()));
        Ok(window)
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    if let Some(folder) = std::env::args().nth(1) {
        return snapshots(Path::new(&folder));
    }
    let window = PrototypeWindow::new()?;
    window.on_close_requested(|| {
        let _ = slint::quit_event_loop();
    });
    window.run()?;
    Ok(())
}

fn snapshots(folder: &Path) -> Result<(), Box<dyn Error>> {
    slint::platform::set_platform(Box::new(Headless))?;
    let window = PrototypeWindow::new()?;
    slint::select_bundled_translation("fr")?;
    window.set_running(false);
    window.show()?;
    for (name, waiting, size) in [
        ("copy", false, (560, 520)),
        ("copy-small", false, (440, 440)),
        ("copy-large", false, (960, 720)),
        ("waiting", true, (560, 520)),
    ] {
        window.set_waiting(waiting);
        draw(&window, size, &folder.join(format!("{name}.ppm")))?;
    }
    window.set_waiting(false);
    window.global::<Theme>().invoke_toggle_dark();
    draw(&window, (560, 520), &folder.join("copy-dark.ppm"))?;
    Ok(())
}

fn draw(window: &PrototypeWindow, size: (u32, u32), file: &Path) -> Result<(), Box<dyn Error>> {
    window.window().set_size(PhysicalSize::new(size.0, size.1));
    std::thread::sleep(Duration::from_millis(120));
    slint::platform::update_timers_and_animations();
    let mut pixels = vec![Rgb8Pixel::default(); (size.0 * size.1) as usize];
    WINDOW.with_borrow(|w| {
        let w = w.as_ref().expect("created with the component");
        for _ in 0..3 {
            w.request_redraw();
            w.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, size.0 as usize);
            });
        }
    });
    let mut image = format!("P6 {} {} 255\n", size.0, size.1).into_bytes();
    image.extend(pixels.iter().flat_map(|p| [p.r, p.g, p.b]));
    fs::write(file, image)?;
    Ok(())
}
