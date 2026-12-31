//! Updates of the application, published as GitHub releases. No window here.

use std::io::{self, Read};

mod description;
mod install;
mod source;

pub use description::{Description, KEYS, Key, Version};
pub use install::{Installer, clean_up, confirm};
#[cfg(windows)]
pub use source::GitHub;
pub use source::{Asset, Folder, Source};

/// Name of the program in a release.
pub const PROGRAM: &str = "ptitbrun-backup.exe";
const DESCRIPTION: &str = "update.toml";
const SIGNATURE: &str = "update.toml.sig";
/// Page where the program can be downloaded by hand.
pub const PAGE: &str = "https://github.com/AlexandrePTJ/PtitBrunBackup/releases/latest";

/// Version of this program.
pub fn current_version() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("checked by a test")
}

/// Looks for a version newer than `current`. Any problem means that there is none.
pub fn check(source: &dyn Source, keys: &[Key], current: Version) -> Option<Description> {
    let content = read(source, Asset::Description, description::MAX_SIZE).ok()?;
    let signature = read(source, Asset::Signature, description::SIGNATURE_SIZE).ok()?;
    let description = Description::verify(&content, &signature, keys)?;
    (description.version > current).then_some(description)
}

/// Returns the program if it is the one described. `progress` receives a value from 0 to 1, and
/// returns `false` to stop. Nothing is written on the PC.
pub fn download(
    source: &dyn Source,
    description: &Description,
    mut progress: impl FnMut(f32) -> bool,
) -> io::Result<Vec<u8>> {
    let mut reader = source.open(Asset::Program(description.version))?;
    let mut program = Vec::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        if !progress((program.len() as f64 / description.size as f64) as f32) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        program.extend_from_slice(&buffer[..read]);
        if program.len() as u64 > description.size {
            break;
        }
    }
    if description.matches(&program) {
        Ok(program)
    } else {
        Err(io::Error::new(io::ErrorKind::InvalidData, "not the published program"))
    }
}

fn read(source: &dyn Source, asset: Asset, max_size: u64) -> io::Result<Vec<u8>> {
    let mut content = Vec::new();
    // One more byte, to notice a file that is too long.
    source.open(asset)?.take(max_size + 1).read_to_end(&mut content)?;
    if content.len() as u64 > max_size {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(content)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use ed25519_dalek::{Signer, SigningKey};
    use tempfile::TempDir;

    use super::*;

    const OLD: Version = Version(0, 1, 0);

    fn key(seed: u8) -> SigningKey {
        SigningKey::from_bytes(&[seed; 32])
    }

    fn keys() -> [Key; 2] {
        [1, 2].map(|seed| key(seed).verifying_key().to_bytes())
    }

    /// Files of a release, signed with the key of a seed.
    fn release(version: &str, program: &[u8], seed: u8) -> (TempDir, Folder) {
        let dir = tempfile::tempdir().unwrap();
        let description = Description::new(Version::parse(version).unwrap(), program).to_string();
        fs::write(dir.path().join(PROGRAM), program).unwrap();
        fs::write(dir.path().join(DESCRIPTION), &description).unwrap();
        sign(dir.path(), description.as_bytes(), seed);
        let folder = Folder(dir.path().to_owned());
        (dir, folder)
    }

    fn sign(dir: &Path, content: &[u8], seed: u8) {
        fs::write(dir.join(SIGNATURE), key(seed).sign(content).to_bytes()).unwrap();
    }

    #[test]
    fn only_a_newer_version_is_offered() {
        for (version, offered) in
            [("0.2.0", true), ("0.1.1", true), ("0.10.0", true), ("0.1.0", false), ("0.0.9", false)]
        {
            let (_dir, source) = release(version, b"program", 1);
            assert_eq!(check(&source, &keys(), OLD).is_some(), offered, "{version}");
        }
    }

    #[test]
    fn both_keys_are_trusted_and_no_other() {
        for (seed, trusted) in [(1, true), (2, true), (3, false)] {
            let (_dir, source) = release("0.2.0", b"program", seed);
            assert_eq!(check(&source, &keys(), OLD).is_some(), trusted, "{seed}");
        }
    }

    #[test]
    fn an_altered_description_is_ignored() {
        let (dir, source) = release("0.2.0", b"program", 1);
        let path = dir.path().join(DESCRIPTION);
        let content = fs::read_to_string(&path).unwrap();
        fs::write(&path, content.replace("0.2.0", "0.3.0")).unwrap();
        assert_eq!(check(&source, &keys(), OLD), None);
        fs::write(&path, content).unwrap();
        assert!(check(&source, &keys(), OLD).is_some());

        let signature = dir.path().join(SIGNATURE);
        let bytes = fs::read(&signature).unwrap();
        for wrong in [&bytes[..63], &[bytes.as_slice(), &[0]].concat(), &[]] {
            fs::write(&signature, wrong).unwrap();
            assert_eq!(check(&source, &keys(), OLD), None);
        }
        fs::remove_file(&signature).unwrap();
        assert_eq!(check(&source, &keys(), OLD), None);
    }

    #[test]
    fn a_description_too_long_is_ignored_even_if_signed() {
        let (dir, source) = release("0.2.0", b"program", 1);
        let path = dir.path().join(DESCRIPTION);
        let mut content = fs::read(&path).unwrap();
        content.resize(description::MAX_SIZE as usize + 1, b'\n');
        fs::write(&path, &content).unwrap();
        sign(dir.path(), &content, 1);
        assert_eq!(check(&source, &keys(), OLD), None);
    }

    #[test]
    fn download_of_the_right_program_only() {
        let program = vec![7; 200_000];
        let (dir, source) = release("0.2.0", &program, 1);
        let description = check(&source, &keys(), OLD).unwrap();
        let mut steps = Vec::new();
        let result = download(&source, &description, |step| {
            steps.push(step);
            true
        });
        assert_eq!(result.unwrap(), program);
        assert!(steps[0] == 0.0 && steps.is_sorted() && steps.last() == Some(&1.0), "{steps:?}");

        let mut other = program.clone();
        other[1000] = 8;
        for wrong in [&other[..], &program[1..], &[&program[..], &[7]].concat(), &[]] {
            fs::write(dir.path().join(PROGRAM), wrong).unwrap();
            let error = download(&source, &description, |_| true).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        }
        fs::remove_file(dir.path().join(PROGRAM)).unwrap();
        assert!(download(&source, &description, |_| true).is_err());
    }

    #[test]
    fn a_download_can_be_stopped() {
        let (_dir, source) = release("0.2.0", &vec![7; 200_000], 1);
        let description = check(&source, &keys(), OLD).unwrap();
        let error = download(&source, &description, |step| step < 0.5).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    }

    #[test]
    fn this_version_can_be_compared() {
        assert_eq!(current_version().to_string(), env!("CARGO_PKG_VERSION"));
    }
}
