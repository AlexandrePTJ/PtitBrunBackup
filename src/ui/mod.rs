//! Windows of the application, and the link between them, the engine and the disks.

mod app;
mod texts;
mod worker;

#[allow(clippy::all, clippy::pedantic)]
mod generated {
    slint::include_modules!();
}

pub use app::{App, FolderPicker, Paths};
pub use generated::{
    ConfigDisk, ConfigWindow, Dialog, DiskRow, MainWindow, Outcome, PrototypeWindow, ResultRow,
    Texts, Theme,
};
