//! What the application remembers by itself: the last completed backup of each disk.

use std::collections::BTreeMap;
use std::path::Path;
use std::{fs, io};

use chrono::{DateTime, Local, SecondsFormat};
use serde::{Deserialize, Serialize};

use super::fsutil::write_atomic;

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct State {
    /// RFC 3339 dates indexed by volume identifier.
    #[serde(default)]
    last_backups: BTreeMap<String, String>,
}

impl State {
    /// Loads the state. It only holds dates, so an unusable file is the same as no backup yet.
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|text| toml::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        write_atomic(path, &toml::to_string(self).map_err(io::Error::other)?)
    }

    pub fn last_backup(&self, volume_id: &str) -> Option<DateTime<Local>> {
        let date = DateTime::parse_from_rfc3339(self.last_backups.get(volume_id)?).ok()?;
        Some(date.with_timezone(&Local))
    }

    pub fn set_last_backup(&mut self, volume_id: &str, date: DateTime<Local>) {
        let text = date.to_rfc3339_opts(SecondsFormat::Secs, false);
        self.last_backups.insert(volume_id.to_owned(), text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn round_trip_with_two_disks() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("state.toml");
        let first = Local.with_ymd_and_hms(2026, 12, 25, 9, 0, 0).unwrap();
        let second = Local.with_ymd_and_hms(2026, 12, 10, 18, 30, 0).unwrap();
        let mut state = State::load(&file);
        state.set_last_backup("7A3F-19C2", first);
        state.set_last_backup("B214-88E0", second);
        state.save(&file).unwrap();

        let loaded = State::load(&file);
        assert_eq!(loaded.last_backup("7A3F-19C2"), Some(first));
        assert_eq!(loaded.last_backup("B214-88E0"), Some(second));
        assert_eq!(loaded.last_backup("0000-0000"), None);
    }

    #[test]
    fn damaged_state_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("state.toml");
        fs::write(&file, "oops [").unwrap();
        assert_eq!(State::load(&file), State::default());
    }
}
