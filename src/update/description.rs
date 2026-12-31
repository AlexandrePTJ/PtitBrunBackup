//! Signed description of a published version.

use std::fmt::{self, Display, Formatter};

use ed25519_dalek::{Signature, VerifyingKey};
use serde::Deserialize;
use sha2::{Digest, Sha256};

const FORMAT: u32 = 1;
pub const MAX_SIZE: u64 = 4096;
pub const SIGNATURE_SIZE: u64 = 64;
/// Far above the size of the program, but it must fit in memory.
const MAX_PROGRAM_SIZE: u64 = 200 << 20;

/// Ed25519 public key.
pub type Key = [u8; 32];

/// The first one signs the releases. The second one replaces it if it is lost or stolen, see
/// `docs/releasing.md`.
pub const KEYS: [Key; 2] =
    [key(include_bytes!("../../keys/release.der")), key(include_bytes!("../../keys/spare.der"))];

/// The key is at the end of the DER format.
const fn key(der: &[u8; 44]) -> Key {
    let mut key = [0; 32];
    let mut index = 0;
    while index < 32 {
        key[index] = der[index + 12];
        index += 1;
    }
    key
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// Reads `1.2.3`, and nothing else.
    pub fn parse(text: &str) -> Option<Self> {
        let parts = text.split('.').map(|part| part.parse().ok()).collect::<Option<Vec<u32>>>()?;
        let [major, minor, patch] = parts[..] else { return None };
        let version = Self(major, minor, patch);
        // Excludes `+1` and `01`.
        (version.to_string() == text).then_some(version)
    }
}

impl Display for Version {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    pub version: Version,
    pub size: u64,
    sha256: String,
}

#[derive(Deserialize)]
struct Content {
    format: u32,
    version: String,
    size: u64,
    sha256: String,
}

impl Description {
    pub fn new(version: Version, program: &[u8]) -> Self {
        Self { version, size: program.len() as u64, sha256: sha256(program) }
    }

    /// Checks the signature before reading anything.
    pub fn verify(content: &[u8], signature: &[u8], keys: &[Key]) -> Option<Self> {
        let signature = Signature::from_slice(signature).ok()?;
        let is_signed_with = |key: &Key| {
            VerifyingKey::from_bytes(key)
                .is_ok_and(|k| k.verify_strict(content, &signature).is_ok())
        };
        if keys.iter().any(is_signed_with) { Self::parse(content) } else { None }
    }

    fn parse(content: &[u8]) -> Option<Self> {
        let content: Content = toml::from_str(std::str::from_utf8(content).ok()?).ok()?;
        let is_valid = content.format == FORMAT && (1..=MAX_PROGRAM_SIZE).contains(&content.size);
        let version = Version::parse(&content.version)?;
        is_valid.then_some(Self { version, size: content.size, sha256: content.sha256 })
    }

    pub fn matches(&self, program: &[u8]) -> bool {
        program.len() as u64 == self.size && sha256(program) == self.sha256
    }
}

/// Content of the description, before it is signed.
impl Display for Description {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        writeln!(f, "format = {FORMAT}")?;
        writeln!(f, "version = \"{}\"", self.version)?;
        writeln!(f, "size = {}", self.size)?;
        writeln!(f, "sha256 = \"{}\"", self.sha256)
    }
}

fn sha256(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(Version::parse("1.20.3"), Some(Version(1, 20, 3)));
        assert!(Version(0, 9, 9) < Version(0, 10, 0) && Version(0, 10, 0) < Version(1, 0, 0));
        for wrong in ["", "1", "1.2", "1.2.3.4", "v1.2.3", "1.2.3-beta", "+1.2.3", "01.2.3", "1..3"]
        {
            assert_eq!(Version::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn content_of_a_description() {
        let description = Description::new(Version(0, 2, 0), b"abc");
        let text = description.to_string();
        let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(text.contains(hash), "{text}");
        assert_eq!(Description::parse(text.as_bytes()), Some(description));
        for (from, to) in [
            ("format = 1", "format = 2"),
            ("format = 1", ""),
            ("0.2.0", "two"),
            ("size = 3", "size = 0"),
            ("size = 3", "size = -3"),
            ("size = 3", "size = 999999999999"),
            ("sha256", "md5"),
            ("format", "["),
        ] {
            assert_eq!(Description::parse(text.replace(from, to).as_bytes()), None, "{to}");
        }
        assert_eq!(Description::parse(&[0xFF]), None);
    }

    #[test]
    fn embedded_keys_are_valid_and_different() {
        for key in KEYS {
            assert!(VerifyingKey::from_bytes(&key).is_ok_and(|k| !k.is_weak()));
        }
        assert_ne!(KEYS[0], KEYS[1]);
    }
}
