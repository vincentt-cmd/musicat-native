//! The owner's uploads into the Musicat library, the way Musicat Desktop makes them: a signed
//! link from the media function for each file, the original bytes sent there untouched, then one
//! `tracks` row once the files are in place. The media function signs links for the owner alone,
//! and row-level security lets only the owner write `tracks`. Every song in the library is shared
//! with signed-in listeners, so a new row says so itself rather than rely on the column's default.

use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, ready};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result};
use async_trait::async_trait;
use bytes::Bytes;
use http_body::{Frame, SizeHint};
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::picture::{MimeType, PictureType};
use lofty::prelude::{Accessor, ItemKey};
use lofty::probe::Probe;
use lofty::tag::Tag;
use music::features::LibraryUploads;
use music::uploads::{
    Committed, LibrarySong, SendFailure, UploadCommit, UploadCover, UploadFile, UploadGrant,
    UploadNote, UploadPart,
};
use reqwest::Method;
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncRead as _, ReadBuf};

use crate::MusicatClient;
use crate::client::{Refused, checked};

/// The columns the duplicate checks read of every song in the library.
const LIBRARY_COLUMNS: &str = "id,title,artist,album_artist,album,track_no,disc_no,duration,\
                               format,sample_rate,bit_depth,content_sha256";
/// How many rows one request of the library asks for, the page Musicat Desktop reads by.
const PAGE: usize = 1000;
/// How much of a file is read at a time while it is checksummed or sent.
const CHUNK: usize = 256 * 1024;
/// How often a put waiting for storage's answer looks whether the queue stopped it.
const CANCEL_POLL: Duration = Duration::from_millis(100);
/// The names of a folder's cover image, in the order they are preferred.
const FOLDER_COVERS: [&str; 6] = [
    "cover.jpg",
    "cover.png",
    "folder.jpg",
    "folder.png",
    "front.jpg",
    "front.png",
];

/// What the media function answers an `upload` request with.
#[derive(Deserialize)]
struct Granted {
    key: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    stored: Option<u64>,
    #[serde(rename = "trackId", default)]
    track_id: Option<String>,
}

#[derive(Deserialize)]
struct Id {
    id: String,
}

/// One row of the library as the duplicate checks read it.
#[derive(Deserialize)]
struct LibraryRow {
    id: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    artist: Option<String>,
    #[serde(default)]
    album_artist: Option<String>,
    #[serde(default)]
    album: Option<String>,
    #[serde(default)]
    track_no: Option<f64>,
    #[serde(default)]
    disc_no: Option<f64>,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    sample_rate: Option<f64>,
    #[serde(default)]
    bit_depth: Option<f64>,
    #[serde(default)]
    content_sha256: Option<String>,
}

#[async_trait]
impl LibraryUploads for MusicatClient {
    fn destination(&self) -> String {
        self.identity()
    }

    fn read_file(&self, path: &Path, covers: &Path) -> Result<UploadFile> {
        read_flac(path, covers)
    }

    async fn library_songs(&self) -> Result<Vec<LibrarySong>> {
        let mut songs = Vec::new();
        loop {
            let page: Vec<LibraryRow> = self
                .rows(
                    "tracks",
                    &[
                        ("select", LIBRARY_COLUMNS.to_owned()),
                        ("order", "id.asc".to_owned()),
                        ("offset", songs.len().to_string()),
                        ("limit", PAGE.to_string()),
                    ],
                )
                .await
                .context("cannot read the musicat library")?;
            let last = page.len() < PAGE;
            songs.extend(page.into_iter().map(LibraryRow::song));
            if last {
                break;
            }
        }
        Ok(songs)
    }

    async fn grant(&self, part: UploadPart, ext: &str, again: Option<&str>) -> Result<UploadGrant> {
        let kind = match part {
            UploadPart::Audio => "audio",
            UploadPart::Cover => "cover",
        };
        let mut body = serde_json::json!({ "action": "upload", "kind": kind, "ext": ext });
        if let Some(again) = again {
            body["key"] = again.into();
        }
        let response = checked(self.media(body).await?, "upload").await?;
        let granted: Granted = response
            .json()
            .await
            .context("cannot read the musicat upload link")?;
        if let Some(track_id) = granted.track_id {
            return Ok(UploadGrant::InLibrary {
                key: granted.key,
                track_id,
            });
        }
        let url = granted
            .url
            .context("musicat answered the upload without a link")?;
        // a media function older than resuming ignores the key and hands out a new one, whose
        // storage it did not look at. The queue sees the other key and stops there
        let stored = granted
            .stored
            .filter(|_| again == Some(granted.key.as_str()));
        Ok(UploadGrant::Send {
            key: granted.key,
            url,
            stored,
        })
    }

    fn send(
        &self,
        url: &str,
        path: &Path,
        size: u64,
        content_type: &str,
        sent: Arc<dyn Fn(u64) + Send + Sync>,
        cancelled: Arc<AtomicBool>,
    ) -> std::result::Result<(), SendFailure> {
        send_file(url, path, size, content_type, sent, cancelled)
    }

    async fn committed(&self, audio_key: &str) -> Result<Option<String>> {
        let rows: Vec<Id> = self
            .rows(
                "tracks",
                &[
                    ("select", "id".to_owned()),
                    ("audio_key", format!("eq.{audio_key}")),
                ],
            )
            .await
            .context("cannot look for the uploaded song")?;
        let found = rows.into_iter().next().map(|row| row.id);
        if found.is_some() {
            self.forget_listing();
        }
        Ok(found)
    }

    async fn commit(&self, commit: UploadCommit<'_>) -> Result<Committed> {
        let file = commit.file;
        let row = serde_json::json!({
            "title": file.title,
            "artist": file.artist,
            "album_artist": file.album_artist,
            "album": file.album,
            "track_no": file.track_no,
            "disc_no": file.disc_no,
            "year": file.year,
            "genre": file.genre,
            "tags_read_at": now_iso(),
            "duration": file.duration,
            "format": "FLAC",
            "lossless": true,
            "sample_rate": file.sample_rate,
            "bit_depth": file.bit_depth,
            "bitrate": file.bitrate,
            "channels": file.channels,
            "size_bytes": file.size,
            "audio_key": commit.audio_key,
            "cover_key": commit.cover_key,
            "lyrics": file.lyrics,
            "content_sha256": file.sha256,
            "shared": true,
        });
        let written = self
            .send(
                Method::POST,
                "tracks",
                &[("select", "id".to_owned())],
                Some(row),
                Some("return=representation"),
            )
            .await;
        match written {
            Ok(response) => {
                let rows: Vec<Id> = response
                    .json()
                    .await
                    .context("cannot read the new song's id")?;
                let row = rows
                    .into_iter()
                    .next()
                    .context("musicat wrote the song without answering its id")?;
                self.forget_listing();
                Ok(Committed::Row {
                    track_id: row.id,
                    already: false,
                })
            }
            Err(error) if Refused::of(&error).is_some_and(Refused::duplicate) => {
                // an earlier try wrote this upload's row, or another song holds the same bytes
                if let Some(track_id) = self.committed(commit.audio_key).await? {
                    return Ok(Committed::Row {
                        track_id,
                        already: true,
                    });
                }
                let same: Vec<Id> = self
                    .rows(
                        "tracks",
                        &[
                            ("select", "id".to_owned()),
                            ("content_sha256", format!("eq.{}", file.sha256)),
                        ],
                    )
                    .await?;
                match same.into_iter().next() {
                    Some(row) => Ok(Committed::ExactCopy { track_id: row.id }),
                    None => Err(error.context("musicat refused the song as a duplicate")),
                }
            }
            Err(error) => Err(error.context("the files are uploaded but the song was not saved")),
        }
    }
}

impl LibraryRow {
    fn song(self) -> LibrarySong {
        LibrarySong {
            id: self.id,
            title: self.title.unwrap_or_default(),
            artist: self.artist.unwrap_or_default(),
            album_artist: self.album_artist.unwrap_or_default(),
            album: self.album.unwrap_or_default(),
            track_no: self.track_no.map(|number| number as u32),
            disc_no: self.disc_no.map(|number| number as u32),
            duration: self.duration.unwrap_or_default(),
            format: self.format.unwrap_or_default(),
            sample_rate: self.sample_rate.map(|rate| rate as u32),
            bit_depth: self.bit_depth.map(|depth| depth as u8),
            sha256: self.content_sha256.filter(|sum| !sum.is_empty()),
        }
    }
}

/// A file being sent, counting what storage has read and stopping once the upload is cancelled.
struct Counted {
    inner: tokio::fs::File,
    size: u64,
    sent: u64,
    chunk: Vec<u8>,
    report: Arc<dyn Fn(u64) + Send + Sync>,
    cancelled: Arc<AtomicBool>,
}

impl http_body::Body for Counted {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<io::Result<Frame<Bytes>>>> {
        let this = &mut *self;
        if this.cancelled.load(Ordering::Relaxed) {
            return Poll::Ready(Some(Err(io::Error::other("the upload was cancelled"))));
        }
        if this.chunk.is_empty() {
            this.chunk = vec![0; CHUNK];
        }
        let mut buffer = ReadBuf::new(&mut this.chunk);
        ready!(Pin::new(&mut this.inner).poll_read(cx, &mut buffer))?;
        let read = buffer.filled().len();
        if read == 0 {
            return Poll::Ready(None);
        }
        let mut chunk = std::mem::take(&mut this.chunk);
        chunk.truncate(read);
        this.sent += read as u64;
        (this.report)(this.sent);
        Poll::Ready(Some(Ok(Frame::data(Bytes::from(chunk)))))
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.size.saturating_sub(self.sent))
    }
}

/// Reads a FLAC file's tags, sound, cover and checksum.
fn read_flac(path: &Path, covers: &Path) -> Result<UploadFile> {
    let meta = std::fs::metadata(path).context("cannot read the file")?;
    let tagged = Probe::open(path)
        .context("cannot open the file")?
        .guess_file_type()
        .context("cannot read the file")?
        .read()
        .context("cannot read the file's tags")?;
    if tagged.file_type() != FileType::Flac {
        anyhow::bail!("the file is not a FLAC file");
    }
    let properties = tagged.properties();
    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
    let text = |value: Option<std::borrow::Cow<'_, str>>| {
        value
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
    };
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();

    let title = text(tag.and_then(Accessor::title));
    let artist = text(tag.and_then(Accessor::artist));
    let album_artist = tag
        .and_then(|tag| tag.get_string(ItemKey::AlbumArtist))
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty());
    let album = text(tag.and_then(Accessor::album));
    let track_no = tag.and_then(Accessor::track).filter(|number| *number > 0);
    let disc_no = tag.and_then(Accessor::disk).filter(|number| *number > 0);
    let cover = embedded_cover(tag, path, covers).or_else(|| folder_cover(path));

    let mut notes = Vec::new();
    for (missing, note) in [
        (title.is_none(), UploadNote::NoTitle),
        (artist.is_none(), UploadNote::NoArtist),
        (album.is_none(), UploadNote::NoAlbum),
        (track_no.is_none(), UploadNote::NoTrackNumber),
        (cover.is_none(), UploadNote::NoCover),
    ] {
        if missing {
            notes.push(note);
        }
    }
    let artist = artist.unwrap_or_else(|| "Unknown Artist".to_owned());
    Ok(UploadFile {
        title: title.unwrap_or(stem),
        album_artist: album_artist.unwrap_or_else(|| artist.clone()),
        artist,
        album: album.unwrap_or_else(|| "Unknown Album".to_owned()),
        track_no,
        disc_no,
        year: tag.and_then(year),
        genre: text(tag.and_then(Accessor::genre)),
        lyrics: tag
            .and_then(|tag| tag.get_string(ItemKey::Lyrics))
            .map(str::to_owned)
            .filter(|lyrics| !lyrics.trim().is_empty()),
        duration: properties.duration().as_secs_f64(),
        sample_rate: properties.sample_rate(),
        bit_depth: properties.bit_depth(),
        bitrate: properties.audio_bitrate(),
        channels: properties.channels(),
        size: meta.len(),
        modified: modified(&meta),
        sha256: checksum(path)?,
        cover,
        notes,
    })
}

/// The year of the recording or release date, from the first four digits that make one.
fn year(tag: &Tag) -> Option<i32> {
    [ItemKey::RecordingDate, ItemKey::ReleaseDate, ItemKey::Year]
        .into_iter()
        .find_map(|key| tag.get_string(key))
        .and_then(|date| date.trim().get(..4)?.parse().ok())
        .filter(|year| (1000..=2999).contains(year))
}

/// The front cover in the file's tag, or its first picture, copied into `covers` under the
/// checksum of its bytes, so every track of an album shares one copy.
fn embedded_cover(tag: Option<&Tag>, path: &Path, covers: &Path) -> Option<UploadCover> {
    let tag = tag?;
    let picture = tag
        .pictures()
        .iter()
        .find(|picture| picture.pic_type() == PictureType::CoverFront)
        .or_else(|| tag.pictures().first())?;
    let data = picture.data();
    if data.is_empty() {
        return None;
    }
    let ext = match picture.mime_type() {
        Some(MimeType::Png) => "png",
        Some(MimeType::Jpeg) | None => "jpg",
        Some(_) => {
            log::info!(
                "musicat: {} has a cover in a format musicat does not store",
                path.display()
            );
            return None;
        }
    };
    let digest = Sha256::digest(data);
    let name: String = digest.iter().take(16).map(|b| format!("{b:02x}")).collect();
    let dest = covers.join(format!("{name}.{ext}"));
    if !dest.exists() {
        std::fs::create_dir_all(covers).ok()?;
        let partial = dest.with_extension("part");
        std::fs::write(&partial, data)
            .and_then(|()| std::fs::rename(&partial, &dest))
            .inspect_err(|error| log::warn!("musicat: cannot keep a cover to upload: {error}"))
            .ok()?;
    }
    Some(UploadCover {
        path: dest,
        ext: ext.to_owned(),
        embedded: true,
    })
}

/// A cover image beside the file, by the names players look for.
fn folder_cover(path: &Path) -> Option<UploadCover> {
    let folder = path.parent()?;
    let names: Vec<_> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.path())
        .collect();
    FOLDER_COVERS.iter().find_map(|wanted| {
        let found = names.iter().find(|name| {
            name.file_name()
                .is_some_and(|file| file.to_string_lossy().eq_ignore_ascii_case(wanted))
        })?;
        let ext = wanted.rsplit('.').next()?.to_owned();
        Some(UploadCover {
            path: found.clone(),
            ext,
            embedded: false,
        })
    })
}

/// The SHA-256 of the whole file in lowercase hex.
fn checksum(path: &Path) -> Result<String> {
    let mut reader = BufReader::with_capacity(CHUNK, File::open(path)?);
    let mut hasher = Sha256::new();
    let mut buf = vec![0; CHUNK];
    loop {
        let read = reader.read(&mut buf).context("cannot read the file")?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// The change time in milliseconds since the epoch, or 0 when the system keeps none.
pub(crate) fn modified(meta: &std::fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_millis() as u64)
}

fn now_iso() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    jiff::Timestamp::from_second(now.as_secs() as i64)
        .map(|stamp| stamp.to_string())
        .unwrap_or_default()
}

/// Sends a file to a storage link on a runtime of its own that ends with this call, so a stop
/// drops the request and its connection at once, even once the whole body has gone and storage
/// holds its answer back. Nothing is left running to pile up over pauses, and the key stays kept
/// for a resume to ask what storage holds.
fn send_file(
    url: &str,
    path: &Path,
    size: u64,
    content_type: &str,
    report: Arc<dyn Fn(u64) + Send + Sync>,
    cancelled: Arc<AtomicBool>,
) -> std::result::Result<(), SendFailure> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| SendFailure::Network(error.to_string()))?;
    runtime.block_on(put(url, path, size, content_type, report, cancelled))
}

/// Sends a file to a storage link, giving up as soon as the upload is cancelled. Dropping the
/// request on a stop closes its connection, so a storage that never answers holds nothing.
async fn put(
    url: &str,
    path: &Path,
    size: u64,
    content_type: &str,
    report: Arc<dyn Fn(u64) + Send + Sync>,
    cancelled: Arc<AtomicBool>,
) -> std::result::Result<(), SendFailure> {
    let file = tokio::fs::File::open(path)
        .await
        .map_err(|error| SendFailure::Unreadable(error.to_string()))?;
    let body = Counted {
        inner: file,
        size,
        sent: 0,
        chunk: Vec::new(),
        report,
        cancelled: cancelled.clone(),
    };
    let client = reqwest::Client::builder()
        .build()
        .map_err(|error| SendFailure::Network(error.to_string()))?;
    let request = client
        .put(url)
        .header(reqwest::header::CONTENT_TYPE, content_type)
        .header(reqwest::header::CONTENT_LENGTH, size)
        .body(reqwest::Body::wrap(body))
        .send();
    let stopped = async {
        while !cancelled.load(Ordering::Relaxed) {
            tokio::time::sleep(CANCEL_POLL).await;
        }
    };
    let response = tokio::select! {
        biased;
        () = stopped => return Err(SendFailure::Cancelled),
        response = request => response,
    };
    if cancelled.load(Ordering::Relaxed) {
        return Err(SendFailure::Cancelled);
    }
    let response = response.map_err(|error| SendFailure::Network(format!("{error:#}")))?;
    let status = response.status();
    if status.is_success() {
        return Ok(());
    }
    log::warn!("musicat: storage answered the upload with {status}");
    Err(SendFailure::Refused(status.as_u16()))
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::time::Instant;

    use super::*;

    /// A put whose storage takes the whole file and never answers ends on a stop, and its
    /// connection goes with it, so pausing again and again leaves no request behind.
    #[test]
    fn a_stop_ends_a_put_storage_never_answers() {
        rustls::crypto::ring::default_provider()
            .install_default()
            .ok();
        let file = std::env::temp_dir().join(format!("musicat-put-{}.flac", std::process::id()));
        std::fs::write(&file, vec![7u8; 64 * 1024]).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/audio/song.flac", listener.local_addr().unwrap());
        let cancelled = Arc::new(AtomicBool::new(false));
        let held = std::thread::spawn({
            let cancelled = cancelled.clone();
            move || {
                let (mut socket, _) = listener.accept().unwrap();
                let mut read = Vec::new();
                let mut buffer = [0u8; 16 * 1024];
                while read.len() < 64 * 1024 {
                    let got = socket.read(&mut buffer).unwrap();
                    assert_ne!(got, 0, "the put closed before its body was sent");
                    read.extend_from_slice(&buffer[..got]);
                }
                cancelled.store(true, Ordering::Relaxed);
                socket
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                // the put closes its side once it is let go, without an answer ever written
                loop {
                    match socket.read(&mut buffer) {
                        Ok(0) => break true,
                        Ok(_) => {}
                        Err(_) => break false,
                    }
                }
            }
        });
        let started = Instant::now();
        let outcome = send_file(
            &url,
            &file,
            64 * 1024,
            "audio/flac",
            Arc::new(|_| {}),
            cancelled,
        );
        assert!(matches!(outcome, Err(SendFailure::Cancelled)));
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(
            held.join().unwrap(),
            "the held put kept its connection open"
        );
        std::fs::remove_file(file).ok();
    }
}
