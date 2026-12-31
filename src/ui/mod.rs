//! Window of the application, and the link between it, the engine and the disks.

mod app;
mod estimate;
mod pace;
mod screen;
mod texts;
mod updater;
mod worker;

#[allow(clippy::all, clippy::pedantic)]
mod generated {
    slint::include_modules!();
}

pub use app::{App, FolderPicker, Paths};
pub use generated::{
    ActionButton, Card, CardIcon, Command, ListRow, MainWindow, Page, Picture, ReviewRow,
    SettingsRow, Texts, Theme,
};
pub use updater::Updates;
