//! Where the files of a release come from. They are not trusted: see `Description::verify`.

use std::fs::File;
use std::io::{self, Read};
use std::path::PathBuf;

use super::{DESCRIPTION, PROGRAM, SIGNATURE, Version};

#[derive(Debug, Clone, Copy)]
pub enum Asset {
    /// Of the latest published version.
    Description,
    Signature,
    /// Of a given version, since another one may have been published in the meantime.
    Program(Version),
}

impl Asset {
    fn file(self) -> &'static str {
        match self {
            Self::Description => DESCRIPTION,
            Self::Signature => SIGNATURE,
            Self::Program(_) => PROGRAM,
        }
    }
}

pub trait Source: Send + Sync {
    fn open(&self, asset: Asset) -> io::Result<Box<dyn Read>>;
}

/// Files of a release in a folder, to try it before it is published.
pub struct Folder(pub PathBuf);

impl Source for Folder {
    fn open(&self, asset: Asset) -> io::Result<Box<dyn Read>> {
        Ok(Box::new(File::open(self.0.join(asset.file()))?))
    }
}

/// Published releases. These addresses ignore drafts and need no account.
#[cfg(windows)]
pub struct GitHub;

#[cfg(windows)]
impl Source for GitHub {
    fn open(&self, asset: Asset) -> io::Result<Box<dyn Read>> {
        let folder = match asset {
            Asset::Description | Asset::Signature => "latest/download".to_owned(),
            Asset::Program(version) => format!("download/v{version}"),
        };
        let path = format!("/AlexandrePTJ/PtitBrunBackup/releases/{folder}/{}", asset.file());
        let response = crate::platform::windows::download("github.com", &path)?;
        Ok(Box::new(response))
    }
}
