//! What an owner's upload into a provider's own cloud library is made of: the file as it was read
//! from disk, the songs already in the library it is checked against, and what the provider
//! answers at each step. [`crate::features::LibraryUploads`] is the provider's side of it.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// A picked file as it was read from disk: its tags, its sound, its cover and the checksum of
/// its bytes. The bytes themselves are sent untouched.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UploadFile {
    pub title: String,
    pub artist: String,
    pub album_artist: String,
    pub album: String,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub lyrics: Option<String>,
    /// Seconds.
    pub duration: f64,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    /// Kilobits a second.
    pub bitrate: Option<u32>,
    pub channels: Option<u8>,
    /// Bytes, and the change time in milliseconds, as they were when the file was read, so a
    /// file changed since is noticed before it is sent.
    pub size: u64,
    pub modified: u64,
    /// The SHA-256 of the whole file, in lowercase hex.
    pub sha256: String,
    /// The cover drawn from the file or found beside it, copied where the app can show it.
    pub cover: Option<UploadCover>,
    /// What the owner should look at before this file goes up.
    pub notes: Vec<UploadNote>,
}

/// A cover ready to upload: a copy on disk and the extension it is stored with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UploadCover {
    pub path: PathBuf,
    pub ext: String,
    /// Where it came from: embedded in the file, or an image in the file's folder.
    pub embedded: bool,
}

/// Something about a file worth a look before it goes up. None of them stop it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UploadNote {
    /// No title tag, so the file's name stands in.
    NoTitle,
    NoArtist,
    NoAlbum,
    NoTrackNumber,
    NoCover,
}

/// A song already in the library, as the duplicate checks see it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LibrarySong {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album_artist: String,
    pub album: String,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub duration: f64,
    pub format: String,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    /// The checksum of its file, which older songs do not have.
    pub sha256: Option<String>,
}

/// Which file of an upload a link is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadPart {
    Audio,
    Cover,
}

/// What the provider answers when asked where to put one file.
#[derive(Clone, Debug, PartialEq)]
pub enum UploadGrant {
    /// Send the file to `url`, a signed link for `key`. `stored` is how many bytes storage
    /// already holds under `key` when the key was asked for again, and `None` when it holds
    /// nothing or did not say. The link is never kept.
    Send {
        key: String,
        url: String,
        stored: Option<u64>,
    },
    /// A library row already uses the file under `key`: the upload went through before.
    InLibrary { key: String, track_id: String },
}

impl UploadGrant {
    pub fn key(&self) -> &str {
        match self {
            Self::Send { key, .. } | Self::InLibrary { key, .. } => key,
        }
    }
}

/// Why sending a file to its link stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendFailure {
    Cancelled,
    /// The link ran out or storage refused it: ask for another.
    Refused(u16),
    Unreadable(String),
    Network(String),
}

impl std::fmt::Display for SendFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "the upload was cancelled"),
            Self::Refused(status) => write!(f, "storage refused the link ({status})"),
            Self::Unreadable(why) => write!(f, "the file cannot be read: {why}"),
            Self::Network(why) => write!(f, "storage could not be reached: {why}"),
        }
    }
}

impl std::error::Error for SendFailure {}

/// A library row to write once the files are in storage.
#[derive(Clone, Debug)]
pub struct UploadCommit<'a> {
    pub file: &'a UploadFile,
    pub audio_key: &'a str,
    pub cover_key: Option<&'a str>,
}

/// What writing the row came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Committed {
    /// The row for this upload: written now, or found already written by an earlier try.
    Row { track_id: String, already: bool },
    /// Another song in the library already holds exactly these bytes, so no row was written.
    ExactCopy { track_id: String },
}
