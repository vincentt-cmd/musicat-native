//! The owner's upload queue for the signed-in provider's own cloud library: the files picked,
//! what the duplicate checks made of each, and how far each upload got. Every step is written to
//! the app's database before the next one starts, so after a crash or a restart an upload carries
//! on under the same storage key, and a file storage already holds or a row the library already
//! wrote is found rather than made twice.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result};
use futures::FutureExt as _;
use futures::stream::{FuturesUnordered, StreamExt};
use gpui::{AsyncApp, Context, Entity, Task, WeakEntity};
use music::features::LibraryUploads;
use music::uploads::{
    Committed, LibrarySong, SendFailure, UploadCommit, UploadFile, UploadGrant, UploadPart,
};
use music::{SignInFailure, trouble};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use storage::Database;
use tokio::sync::oneshot;

use crate::{Io, Library, Outcome, Session, SessionEvent, Shelf, Toasts, join};

/// The extension of the files this queue takes.
const FLAC: &str = "flac";
/// Extensions of other audio files, counted when a picked folder holds them so the owner knows
/// they were left out.
const OTHER_AUDIO: [&str; 8] = ["mp3", "m4a", "aac", "ogg", "opus", "wav", "aiff", "wma"];
/// How often the bar of the file being sent is redrawn.
const PROGRESS_TICK: Duration = Duration::from_millis(250);
/// How many times one file asks for a new link after storage refused the last, as one that ran
/// out mid-upload is.
const LINK_TRIES: usize = 3;
/// How many picked files are read at once: enough to keep the disk busy, few enough to leave
/// the blocking threads for the rest of the app.
const READ_PARALLEL: usize = 3;
/// How many tracks Studio can send to storage at once.
const UPLOAD_PARALLEL: usize = 2;
/// How often a library write waiting on the network looks whether the queue stopped it.
const CANCEL_POLL: Duration = Duration::from_millis(100);
/// How often files read during a restore look whether the saved queue is back yet.
const RESTORE_WAIT: Duration = Duration::from_millis(50);

/// How often a long run of uploads has the library read again, so new songs show up while the
/// rest are still on their way without reading a big library after every song.
const LIBRARY_REFRESH: Duration = Duration::from_secs(60);

/// One picked file and how far its upload got. Kept whole in the database, never with a link or
/// a token.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UploadItem {
    pub id: String,
    pub path: PathBuf,
    pub file: UploadFile,
    pub verdict: Verdict,
    /// What the owner chose. `None` only for a possible duplicate still waiting for a choice.
    pub decision: Option<Decision>,
    pub step: Step,
    /// The storage keys this upload was given. Kept from the moment they are given, so a retry
    /// asks for the same key again.
    #[serde(default)]
    pub audio_key: Option<String>,
    #[serde(default)]
    pub cover_key: Option<String>,
    /// Whether storage accepted each file.
    #[serde(default)]
    pub audio_stored: bool,
    #[serde(default)]
    pub cover_stored: bool,
}

/// What the duplicate checks made of a file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Verdict {
    New,
    /// The library, or a file picked before it, holds exactly these bytes.
    ExactCopy(Match),
    /// A song with the same album artist, album, disc, track number and title is already there.
    /// It may be another master or release, so the owner decides.
    Possible(Match),
    /// The file could not be read as FLAC.
    Unreadable,
}

/// The song a file was matched with: one in the library, or another file of the queue.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Match {
    /// The library's song, `None` when the match is another file in the queue.
    pub track_id: Option<String>,
    pub title: String,
    pub album: String,
    pub duration: f64,
    pub format: String,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Decision {
    /// Upload it, beside any possible duplicate.
    Upload,
    Skip,
}

/// How far one upload got.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Step {
    /// Picked, waiting for the owner to look it over and start.
    Review,
    /// Started, waiting its turn.
    Waiting,
    /// Its files are being sent.
    Sending,
    /// Storage holds its files, and its library row is being written.
    Stored,
    /// Its row is in the library.
    Done {
        track_id: String,
    },
    /// Left out: the owner skipped it, or the library already held exactly these bytes.
    Skipped {
        copy_of: Option<String>,
    },
    Failed(Failure),
}

/// Why an upload stopped. Retrying starts it again from what is already stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Failure {
    /// The file changed or went away after it was picked.
    Changed,
    Missing,
    /// Storage refused the file.
    Storage,
    /// The library row was refused.
    Library,
}

/// What stopped the whole queue, rather than one upload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Halt {
    /// The service could not be reached. Resume when it can.
    Offline,
    /// The sign-in ran out.
    SignIn,
    /// The library could not be read, so new files could not be checked for duplicates.
    Library,
    /// The service says this account may not upload.
    NotOwner,
    /// The service handed out a new key for one this queue kept, so it cannot resume an upload.
    CannotResume,
}

/// What the last pick added.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Picked {
    pub added: usize,
    /// Audio files of another kind that were left out.
    pub unsupported: usize,
    /// Files already in the queue.
    pub queued: usize,
}

/// An upload in flight: which item, and how much of its file has gone.
pub struct Running {
    pub id: String,
    sha256: String,
    pub sent: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
}

/// Whether the queue takes new work: the pause, the halt behind one, and the uploads in flight
/// that a pause has to wait for before the queue may go again.
#[derive(Default)]
struct Flow {
    /// Paused after a restart left work unfinished, or by the owner, or by a halt.
    paused: bool,
    halt: Option<Halt>,
    running: Vec<Running>,
}

impl Flow {
    /// Takes no new work and tells every transfer to let go. Their keys stay.
    fn pause(&mut self) {
        self.paused = true;
        for running in &self.running {
            running.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Stops the whole queue at once, keeping the first reason given.
    fn halt(&mut self, halt: Halt) {
        self.halt.get_or_insert(halt);
        self.pause();
    }

    /// Whether a paused queue is still waiting for its transfers to let go. `draining` says the
    /// run that holds them has not wound down yet.
    fn stopping(&self, draining: bool) -> bool {
        self.paused && (draining || !self.running.is_empty())
    }

    /// Lets the queue take work again, unless its transfers are still stopping. Answers whether
    /// it did.
    fn release(&mut self, draining: bool) -> bool {
        if self.stopping(draining) {
            return false;
        }
        self.paused = false;
        self.halt = None;
        true
    }

    /// Marks `item` as in flight, unless the queue is paused or the same item or the same bytes
    /// are already on their way.
    fn reserve(&mut self, item: &UploadItem) -> Option<(Arc<AtomicU64>, Arc<AtomicBool>)> {
        if self.paused || !self.free(item) {
            return None;
        }
        let sent = Arc::new(AtomicU64::new(0));
        let cancel = Arc::new(AtomicBool::new(false));
        self.running.push(Running {
            id: item.id.clone(),
            sha256: item.file.sha256.clone(),
            sent: sent.clone(),
            cancel: cancel.clone(),
        });
        Some((sent, cancel))
    }

    /// Whether neither this item nor another copy of its bytes is in flight.
    fn free(&self, item: &UploadItem) -> bool {
        !self
            .running
            .iter()
            .any(|running| running.id == item.id || running.sha256 == item.file.sha256)
    }
}

/// The upload queue of the signed-in account. It holds nothing, and offers nothing, unless the
/// provider lets this account upload.
pub struct Uploads {
    session: Entity<Session>,
    library: Entity<Library>,
    database: Database,
    disk_tail: Option<oneshot::Receiver<()>>,
    io: Io,
    /// The account and project the queue belongs to, while one that uploads is signed in.
    destination: Option<String>,
    items: Vec<UploadItem>,
    flow: Flow,
    /// Set when the queue came back from an earlier run with work left.
    restored: bool,
    picked: Option<Picked>,
    /// Files of the current pick still being read.
    reading: usize,
    pick_task: Option<Task<()>>,
    run_task: Option<Task<()>>,
    load_task: Option<Task<()>>,
    tick_task: Option<Task<()>>,
    /// Counts the times files joined or left the queue, so a view can keep what it works out
    /// from the queue's order until that changes.
    shape: u64,
    /// Songs that reached the library since it was last read again, and when that was.
    added: usize,
    refreshed_at: Instant,
}

impl Uploads {
    pub fn new(
        session: Entity<Session>,
        library: Entity<Library>,
        database: Database,
        io: Io,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(&session, |this, _, event, cx| match event {
            SessionEvent::SignedIn | SessionEvent::Reconnected => this.load(cx),
            SessionEvent::SignedOut => this.close(cx),
            SessionEvent::WentOffline | SessionEvent::LocalChanged => {}
        })
        .detach();
        let mut uploads = Self {
            session,
            library,
            database,
            disk_tail: None,
            io,
            destination: None,
            items: Vec::new(),
            flow: Flow::default(),
            restored: false,
            picked: None,
            reading: 0,
            pick_task: None,
            run_task: None,
            load_task: None,
            tick_task: None,
            shape: 0,
            added: 0,
            refreshed_at: Instant::now(),
        };
        uploads.load(cx);
        uploads
    }

    /// Whether the signed-in account may upload, which is what shows the Studio settings.
    pub fn available(&self, cx: &gpui::App) -> bool {
        self.feature(cx).is_some()
    }

    pub fn items(&self) -> &[UploadItem] {
        &self.items
    }

    /// Changes whenever files join or leave the queue or it is read again, and only then.
    pub fn shape(&self) -> u64 {
        self.shape
    }

    pub fn paused(&self) -> bool {
        self.flow.paused
    }

    /// Whether a paused or halted queue is still waiting for its uploads to let go. Neither
    /// starting nor resuming takes until they have.
    pub fn stopping(&self) -> bool {
        self.flow.stopping(self.run_task.is_some())
    }

    /// Whether the queue came back from an earlier run with uploads left to finish.
    pub fn restored(&self) -> bool {
        self.restored
    }

    pub fn halt(&self) -> Option<Halt> {
        self.flow.halt
    }

    pub fn picked(&self) -> Option<Picked> {
        self.picked
    }

    /// How many picked files are still being read.
    pub fn reading(&self) -> usize {
        self.reading
    }

    pub fn running(&self, id: &str) -> Option<&Running> {
        self.flow.running.iter().find(|running| running.id == id)
    }

    /// Whether uploads are going through now.
    pub fn active(&self) -> bool {
        self.run_task.is_some()
    }

    /// Reads the picked files and folders, every FLAC inside a folder included, and adds what
    /// is not queued yet for review, checked against the library and the queue.
    pub fn pick(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let Some(feature) = self.feature(cx) else {
            return;
        };
        if self.pick_task.is_some() {
            return;
        }
        let queued = self.queued_paths();
        let io = self.io.clone();
        self.flow.halt = self.flow.halt.filter(|halt| *halt != Halt::Library);
        self.picked = None;
        let scan = io.spawn_blocking(move || {
            let mut found = Vec::new();
            let mut unsupported = 0;
            for path in paths {
                gather(&path, &mut found, &mut unsupported);
            }
            let total = found.len();
            found.retain(|path| !queued.contains(&comparable(path)));
            let queued = total - found.len();
            Ok((found, unsupported, queued))
        });
        let library = io.spawn({
            let feature = feature.clone();
            async move { feature.library_songs().await }
        });
        self.pick_task = Some(cx.spawn(async move |this, cx| {
            let scanned = join(scan).await;
            let Ok((found, unsupported, queued)) = scanned else {
                return;
            };
            this.update(cx, |this, cx| {
                this.reading = found.len();
                cx.notify();
            })
            .ok();
            let library = match join(library).await {
                Ok(library) => library,
                Err(error) => {
                    log::warn!("uploads: cannot read the library: {error:#}");
                    this.update(cx, |this, cx| {
                        this.reading = 0;
                        this.pick_task = None;
                        this.flow.halt = Some(Halt::Library);
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };
            let covers = covers_dir();
            let mut read = Vec::with_capacity(found.len());
            for batch in found.chunks(READ_PARALLEL) {
                let handles: Vec<_> = batch
                    .iter()
                    .cloned()
                    .map(|path| {
                        let feature = feature.clone();
                        let covers = covers.clone();
                        io.spawn_blocking(move || {
                            let file = feature.read_file(&path, &covers);
                            Ok((path, file))
                        })
                    })
                    .collect();
                for handle in handles {
                    if let Ok(done) = join(handle).await {
                        read.push(done);
                    }
                }
                this.update(cx, |this, cx| {
                    this.reading = this.reading.saturating_sub(batch.len());
                    cx.notify();
                })
                .ok();
            }
            // files read while the account's saved queue is still coming back wait for it, so
            // the restore never drops them and the checks below see the whole queue. They stay
            // counted as being read until then
            while this
                .update(cx, |this, cx| {
                    let restoring = this.load_task.is_some();
                    if restoring && this.reading != read.len() {
                        this.reading = read.len();
                        cx.notify();
                    }
                    restoring
                })
                .unwrap_or(false)
            {
                cx.background_executor().timer(RESTORE_WAIT).await;
            }
            this.update(cx, |this, cx| {
                this.pick_task = None;
                this.reading = 0;
                // the restore may have brought back some of these files
                let queued_now = this.queued_paths();
                let before = read.len();
                read.retain(|(path, _)| !queued_now.contains(&comparable(path)));
                let queued = queued + (before - read.len());
                let added = this.add(read, &library, cx);
                this.picked = Some(Picked {
                    added,
                    unsupported,
                    queued,
                });
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Sets what to do with one file under review.
    pub fn decide(&mut self, id: &str, decision: Decision, cx: &mut Context<Self>) {
        let Some(item) = self.items.iter_mut().find(|item| item.id == id) else {
            return;
        };
        if item.step != Step::Review || matches!(item.verdict, Verdict::Unreadable) {
            return;
        }
        // exact bytes can't be kept twice: the library refuses a second copy
        if matches!(item.verdict, Verdict::ExactCopy(_)) && decision == Decision::Upload {
            return;
        }
        item.decision = Some(decision);
        let item = item.clone();
        self.keep(&item, cx);
        cx.notify();
    }

    /// Sets what to do with every possible duplicate still waiting for a choice. One already
    /// chosen file by file keeps its choice.
    pub fn decide_possible(&mut self, decision: Decision, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .items
            .iter()
            .filter(|item| {
                item.step == Step::Review
                    && matches!(item.verdict, Verdict::Possible(_))
                    && item.decision.is_none()
            })
            .map(|item| item.id.clone())
            .collect();
        for id in ids {
            self.decide(&id, decision, cx);
        }
    }

    /// Starts every reviewed file the owner chose to upload, skips the ones they chose to leave
    /// out, and leaves possible duplicates with no choice yet under review. Does nothing while a
    /// paused queue is still stopping.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        if !self.flow.release(self.run_task.is_some()) {
            return;
        }
        let mut changed = Vec::new();
        for item in &mut self.items {
            if item.step != Step::Review {
                continue;
            }
            match (item.decision, &item.verdict) {
                (_, Verdict::Unreadable) | (None, _) => continue,
                (Some(Decision::Skip), verdict) => {
                    item.step = Step::Skipped {
                        copy_of: match verdict {
                            Verdict::ExactCopy(found) => found.track_id.clone(),
                            _ => None,
                        },
                    };
                }
                (Some(Decision::Upload), _) => item.step = Step::Waiting,
            }
            changed.push(item.clone());
        }
        for item in &changed {
            self.keep(item, cx);
        }
        self.restored = false;
        self.run(cx);
        cx.notify();
    }

    /// Stops the active transfers. Their keys stay, so resuming carries on with them.
    pub fn pause(&mut self, cx: &mut Context<Self>) {
        self.flow.pause();
        cx.notify();
    }

    /// Lets a paused or halted queue go again once its uploads have let go.
    pub fn resume(&mut self, cx: &mut Context<Self>) {
        if !self.flow.release(self.run_task.is_some()) {
            return;
        }
        self.restored = false;
        self.run(cx);
        cx.notify();
    }

    /// Queues a failed upload again. What storage already holds for it is kept. A file that
    /// changed after it was added is read and checked again, as if it were added anew.
    pub fn retry(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.running(id).is_some() {
            return;
        }
        let Some(index) = self.items.iter().position(|item| item.id == id) else {
            return;
        };
        match self.items[index].step {
            Step::Failed(Failure::Changed) => {
                if self.pick_task.is_some() {
                    return;
                }
                let item = self.items.remove(index);
                self.shape += 1;
                self.forget(&item, cx);
                self.pick(vec![item.path], cx);
                cx.notify();
                return;
            }
            Step::Failed(_) => {}
            _ => return,
        }
        let item = &mut self.items[index];
        item.step = Step::Waiting;
        let item = item.clone();
        self.keep(&item, cx);
        if !self.flow.paused {
            self.run(cx);
        }
        cx.notify();
    }

    /// Takes a file off the queue. One that is being sent stays until it lets go. A file
    /// storage holds for an upload that never reached the library is noted as left over.
    pub fn remove(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.running(id).is_some() {
            return;
        }
        let Some(index) = self.items.iter().position(|item| item.id == id) else {
            return;
        };
        let item = self.items.remove(index);
        self.shape += 1;
        self.forget(&item, cx);
        cx.notify();
    }

    /// Takes the uploaded and skipped files off the queue.
    pub fn clear_finished(&mut self, cx: &mut Context<Self>) {
        let (finished, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.items)
            .into_iter()
            .partition(|item| {
                self.running(&item.id).is_none()
                    && matches!(item.step, Step::Done { .. } | Step::Skipped { .. })
            });
        self.items = kept;
        self.shape += 1;
        for item in &finished {
            self.forget(item, cx);
        }
        cx.notify();
    }

    /// The files the queue still holds work for, as two picks of one file compare.
    fn queued_paths(&self) -> HashSet<PathBuf> {
        self.items
            .iter()
            .filter(|item| !matches!(item.step, Step::Done { .. } | Step::Skipped { .. }))
            .map(|item| comparable(&item.path))
            .collect()
    }

    fn feature(&self, cx: &gpui::App) -> Option<Arc<dyn LibraryUploads>> {
        self.session
            .read(cx)
            .features_of(Shelf::Streaming)
            .get::<dyn LibraryUploads>()
    }

    /// Reads the queue the signed-in account left, once it is one that uploads. Uploads that
    /// were under way come back waiting, and the queue paused until the owner resumes it.
    fn load(&mut self, cx: &mut Context<Self>) {
        let Some(feature) = self.feature(cx) else {
            self.close(cx);
            return;
        };
        let destination = feature.destination();
        if self.destination.as_deref() == Some(destination.as_str()) {
            return;
        }
        self.close(cx);
        self.destination = Some(destination.clone());
        let database = self.database.clone();
        let read = self.on_disk(move || read_queue(&database, &destination));
        self.load_task = Some(cx.spawn(async move |this, cx| {
            let loaded = join(read).await;
            this.update(cx, |this, cx| {
                this.load_task = None;
                let items = match loaded {
                    Ok(items) => items,
                    Err(error) => {
                        log::warn!("uploads: cannot read the saved queue: {error:#}");
                        return;
                    }
                };
                this.items = items
                    .into_iter()
                    .map(|mut item| {
                        if matches!(item.step, Step::Sending | Step::Stored) {
                            item.step = Step::Waiting;
                        }
                        item
                    })
                    .collect();
                this.shape += 1;
                this.restored = this.items.iter().any(|item| item.step == Step::Waiting);
                this.flow.paused = this.restored;
                if this.restored {
                    log::info!("uploads: an earlier run left uploads to finish");
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Lets go of the queue as its account signs out. Nothing is deleted: it comes back when
    /// the same account signs in again.
    fn close(&mut self, cx: &mut Context<Self>) {
        self.flow.pause();
        self.flow = Flow::default();
        self.destination = None;
        self.items.clear();
        self.shape += 1;
        self.run_task = None;
        self.pick_task = None;
        self.load_task = None;
        self.tick_task = None;
        self.reading = 0;
        self.restored = false;
        self.picked = None;
        cx.notify();
    }

    /// Adds files that were read, checked against the library and the queue, in album order.
    fn add(
        &mut self,
        read: Vec<(PathBuf, Result<UploadFile>)>,
        library: &[LibrarySong],
        cx: &mut Context<Self>,
    ) -> usize {
        let mut added: Vec<UploadItem> = read
            .into_iter()
            .map(|(path, file)| {
                let (file, verdict) = match file {
                    Ok(file) => (file, Verdict::New),
                    Err(error) => {
                        log::info!("uploads: cannot read {}: {error:#}", path.display());
                        let title = path
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let file = UploadFile {
                            title,
                            ..UploadFile::default()
                        };
                        (file, Verdict::Unreadable)
                    }
                };
                UploadItem {
                    id: fresh_id(),
                    path,
                    file,
                    verdict,
                    decision: None,
                    step: Step::Review,
                    audio_key: None,
                    cover_key: None,
                    audio_stored: false,
                    cover_stored: false,
                }
            })
            .collect();
        added.sort_by_key(|item| album_order(&item.file));

        let by_sum: HashMap<&str, &LibrarySong> = library
            .iter()
            .filter_map(|song| Some((song.sha256.as_deref()?, song)))
            .collect();
        let by_tags: HashMap<String, &LibrarySong> =
            library.iter().map(|song| (song_key(song), song)).collect();
        // the files already queued and the ones added before this one, as candidates too
        let mut queued_sums: HashMap<String, Match> = HashMap::new();
        let mut queued_tags: HashMap<String, Match> = HashMap::new();
        for item in self.items.iter().filter(|item| live(item)) {
            queued_sums.insert(item.file.sha256.clone(), queue_match(&item.file));
            queued_tags.insert(file_key(&item.file), queue_match(&item.file));
        }
        for item in &mut added {
            if item.verdict == Verdict::Unreadable {
                continue;
            }
            let sum = item.file.sha256.as_str();
            let tags = file_key(&item.file);
            item.verdict = if let Some(song) = by_sum.get(sum) {
                Verdict::ExactCopy(library_match(song))
            } else if let Some(found) = queued_sums.get(sum) {
                Verdict::ExactCopy(found.clone())
            } else if let Some(song) = by_tags.get(&tags) {
                Verdict::Possible(library_match(song))
            } else if let Some(found) = queued_tags.get(&tags) {
                Verdict::Possible(found.clone())
            } else {
                Verdict::New
            };
            item.decision = match item.verdict {
                Verdict::New => Some(Decision::Upload),
                Verdict::ExactCopy(_) => Some(Decision::Skip),
                Verdict::Possible(_) | Verdict::Unreadable => None,
            };
            if !matches!(item.verdict, Verdict::ExactCopy(_)) {
                queued_sums.insert(sum.to_owned(), queue_match(&item.file));
                queued_tags.insert(tags, queue_match(&item.file));
            }
        }
        let count = added.len();
        let start = self.items.len();
        self.items.extend(added);
        self.shape += 1;
        let fresh: Vec<UploadItem> = self.items[start..].to_vec();
        if let Some(destination) = self.destination.clone() {
            let database = self.database.clone();
            let offset = start;
            drop(self.on_disk(move || {
                write_items(&database, &destination, offset, &fresh)
                    .inspect_err(|error| log::warn!("uploads: cannot save the queue: {error:#}"))
            }));
        }
        cx.notify();
        count
    }

    /// Saves one item as it is now. The returned handle finishes once it is on disk.
    fn keep(
        &mut self,
        item: &UploadItem,
        cx: &mut Context<Self>,
    ) -> tokio::task::JoinHandle<Result<()>> {
        if let Some(held) = self.items.iter_mut().find(|held| held.id == item.id) {
            *held = item.clone();
        }
        cx.notify();
        let position = self
            .items
            .iter()
            .position(|held| held.id == item.id)
            .unwrap_or(self.items.len());
        let destination = self.destination.clone().unwrap_or_default();
        let database = self.database.clone();
        let item = item.clone();
        self.on_disk(move || {
            write_items(
                &database,
                &destination,
                position,
                std::slice::from_ref(&item),
            )
            .inspect_err(|error| log::warn!("uploads: cannot save an upload: {error:#}"))
        })
    }

    /// Drops an item from the saved queue, noting any file storage holds for it that no row
    /// uses.
    fn forget(&mut self, item: &UploadItem, _cx: &mut Context<Self>) {
        let destination = self.destination.clone().unwrap_or_default();
        let database = self.database.clone();
        let left = left_over(item);
        let id = item.id.clone();
        drop(self.on_disk(move || {
            delete_item(&database, &destination, &id, &left)
                .inspect_err(|error| log::warn!("uploads: cannot drop an upload: {error:#}"))
        }));
    }

    /// Notes a storage key no library row will use, so it can be cleaned up later.
    fn orphan(&mut self, key: String) {
        let destination = self.destination.clone().unwrap_or_default();
        let database = self.database.clone();
        drop(self.on_disk(move || {
            note_orphans(&database, &destination, &[key])
                .inspect_err(|error| log::warn!("uploads: cannot note a left-over file: {error:#}"))
        }));
    }

    /// Keeps writes in queue order even when two uploads reach a checkpoint together.
    fn on_disk<T: Send + 'static>(
        &mut self,
        operation: impl FnOnce() -> Result<T> + Send + 'static,
    ) -> tokio::task::JoinHandle<Result<T>> {
        let (finished, next) = oneshot::channel();
        let previous = self.disk_tail.replace(next);
        let io = self.io.clone();
        self.io.spawn(async move {
            if let Some(previous) = previous {
                let _ = previous.await;
            }
            let result = join(io.spawn_blocking(operation)).await;
            let _ = finished.send(());
            result
        })
    }

    /// Keeps up to two uploads in flight and drains them before stopping a paused queue.
    fn run(&mut self, cx: &mut Context<Self>) {
        if self.run_task.is_some() || self.flow.paused {
            return;
        }
        let Some(feature) = self.feature(cx) else {
            return;
        };
        let io = self.io.clone();
        self.run_task = Some(cx.spawn(async move |this, cx| {
            let mut active = FuturesUnordered::new();
            loop {
                while active.len() < UPLOAD_PARALLEL {
                    let next = this
                        .update(cx, |this, cx| this.begin_next(cx))
                        .ok()
                        .flatten();
                    let Some((item, sent, cancel)) = next else {
                        break;
                    };
                    let feature = feature.clone();
                    let io = io.clone();
                    let this = this.clone();
                    let mut upload_cx = cx.clone();
                    active.push(async move {
                        let id = item.id.clone();
                        let outcome =
                            upload(&feature, &io, item, sent, cancel, &this, &mut upload_cx).await;
                        (id, outcome)
                    });
                }
                let Some((id, outcome)) = active.next().await else {
                    break;
                };
                if this
                    .update(cx, |this, cx| this.end(&id, outcome, cx))
                    .is_err()
                {
                    return;
                }
            }
            this.update(cx, |this, cx| {
                this.run_task = None;
                this.flow.running.clear();
                this.tick_task = None;
                if !this.flow.paused
                    && this
                        .items
                        .iter()
                        .all(|item| !matches!(item.step, Step::Waiting | Step::Sending))
                    && this
                        .items
                        .iter()
                        .any(|item| matches!(item.step, Step::Done { .. }))
                {
                    Toasts::show(Outcome::Done, "toast-uploads-finished", cx);
                }
                this.refresh_library(cx);
                cx.notify();
            })
            .ok();
        }));
    }

    /// Reserves the next waiting upload. Exact copies keep their original queue order.
    fn begin_next(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<(UploadItem, Arc<AtomicU64>, Arc<AtomicBool>)> {
        if self.flow.paused {
            return None;
        }
        let item = self
            .items
            .iter()
            .find(|item| item.step == Step::Waiting && self.flow.free(item))?
            .clone();
        let (sent, cancel) = self.flow.reserve(&item)?;
        if self.tick_task.is_none() {
            self.tick_task = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(PROGRESS_TICK).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }));
        }
        Some((item, sent, cancel))
    }

    /// Has the library read again when songs reached it since the last time, so they show up on
    /// its pages without a manual refresh.
    fn refresh_library(&mut self, cx: &mut Context<Self>) {
        if self.added == 0 {
            return;
        }
        self.added = 0;
        self.refreshed_at = Instant::now();
        self.library
            .update(cx, |library, cx| library.refresh(Shelf::Streaming, cx));
    }

    /// Applies one upload's result and stops its peers if the queue must halt.
    fn end(&mut self, id: &str, outcome: Ended, cx: &mut Context<Self>) {
        if self
            .items
            .iter()
            .any(|item| item.id == id && matches!(item.step, Step::Done { .. }))
        {
            self.added += 1;
            if self.refreshed_at.elapsed() >= LIBRARY_REFRESH {
                self.refresh_library(cx);
            }
        }
        self.flow.running.retain(|running| running.id != id);
        if let Ended::Halted(halt) = outcome {
            // the upload halted the queue when it found the halt: this only keeps the reason
            self.flow.halt(halt);
        }
        cx.notify();
    }

    /// Stops the queue the moment one upload finds what stops them all: no new upload starts
    /// and its peers are told to let go before that upload saves where it got to.
    fn halt_now(&mut self, halt: Halt, cx: &mut Context<Self>) {
        log::info!("uploads: halting the queue ({halt:?})");
        self.flow.halt(halt);
        cx.notify();
    }
}

/// How one upload ended for the queue.
enum Ended {
    /// It reached the library, was skipped, or failed on its own: go on with the next.
    Finished,
    /// Something that stops every upload: the queue pauses.
    Halted(Halt),
    /// The owner paused it. It is waiting again with what it had stored.
    Cancelled,
    /// The queue let go of it.
    Gone,
}

/// Takes one upload as far as it goes: the file is checked, an earlier try's row is looked for,
/// then the cover and the audio are stored under the keys kept for them, and the row is written.
/// Every step is on disk before the next begins.
async fn upload(
    feature: &Arc<dyn LibraryUploads>,
    io: &Io,
    mut item: UploadItem,
    sent: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    this: &WeakEntity<Uploads>,
    cx: &mut AsyncApp,
) -> Ended {
    match carry(feature, io, &mut item, sent, cancel, this, cx).await {
        Ok(ended) => ended,
        Err(Stop::Gone) => Ended::Gone,
        Err(Stop::Cancelled) => {
            item.step = Step::Waiting;
            save(this, &item, cx).await.ok();
            Ended::Cancelled
        }
        Err(Stop::Halt(halt)) => {
            // the peer is signalled before this checkpoint is awaited. The keys stay, and a row
            // whose write was already sent is found by `committed` when the upload goes again
            this.update(cx, |this, cx| this.halt_now(halt, cx)).ok();
            item.step = Step::Waiting;
            save(this, &item, cx).await.ok();
            Ended::Halted(halt)
        }
        Err(Stop::Fail(failure)) => {
            item.step = Step::Failed(failure);
            save(this, &item, cx).await.ok();
            Ended::Finished
        }
    }
}

/// Why an upload stopped short.
enum Stop {
    Gone,
    Cancelled,
    Halt(Halt),
    Fail(Failure),
}

async fn carry(
    feature: &Arc<dyn LibraryUploads>,
    io: &Io,
    item: &mut UploadItem,
    sent: Arc<AtomicU64>,
    cancel: Arc<AtomicBool>,
    this: &WeakEntity<Uploads>,
    cx: &mut AsyncApp,
) -> std::result::Result<Ended, Stop> {
    check_cancelled(&cancel)?;
    // the file is still the one that was picked and checked
    match std::fs::metadata(&item.path) {
        Ok(meta) if meta.len() == item.file.size && unchanged(&meta, item.file.modified) => {}
        Ok(_) => return Err(Stop::Fail(Failure::Changed)),
        Err(_) => return Err(Stop::Fail(Failure::Missing)),
    }
    item.step = Step::Sending;
    save(this, item, cx).await?;

    // an earlier try may have written the row before its answer was lost
    if let Some(key) = item.audio_key.clone() {
        let found = network(io, {
            let feature = feature.clone();
            async move { feature.committed(&key).await }
        })
        .await?;
        if let Some(track_id) = found {
            log::info!("uploads: an earlier try already wrote {}", item.id);
            item.step = Step::Done { track_id };
            save(this, item, cx).await?;
            return Ok(Ended::Finished);
        }
    }

    if let Some(cover) = item.file.cover.clone()
        && !item.cover_stored
    {
        let size = std::fs::metadata(&cover.path).map(|meta| meta.len()).ok();
        match size {
            Some(size) => {
                let content = match cover.ext.as_str() {
                    "png" => "image/png",
                    _ => "image/jpeg",
                };
                let part = Part {
                    part: UploadPart::Cover,
                    ext: cover.ext.clone(),
                    path: cover.path.clone(),
                    size,
                    content,
                };
                if let Some(track_id) =
                    store(feature, io, item, &part, None, cancel.clone(), this, cx).await?
                {
                    item.step = Step::Done { track_id };
                    save(this, item, cx).await?;
                    return Ok(Ended::Finished);
                }
            }
            // a cover that went away since the pick is left out rather than failing the song
            None => item.file.cover = None,
        }
    }

    if !item.audio_stored {
        let part = Part {
            part: UploadPart::Audio,
            ext: FLAC.to_owned(),
            path: item.path.clone(),
            size: item.file.size,
            content: "audio/flac",
        };
        if let Some(track_id) = store(
            feature,
            io,
            item,
            &part,
            Some(sent),
            cancel.clone(),
            this,
            cx,
        )
        .await?
        {
            item.step = Step::Done { track_id };
            save(this, item, cx).await?;
            return Ok(Ended::Finished);
        }
    }
    item.step = Step::Stored;
    save(this, item, cx).await?;

    check_cancelled(&cancel)?;
    let audio_key = item.audio_key.clone().ok_or(Stop::Fail(Failure::Storage))?;
    let write = {
        let feature = feature.clone();
        let file = item.file.clone();
        let cover_key = item.cover_key.clone().filter(|_| item.cover_stored);
        async move {
            feature
                .commit(UploadCommit {
                    file: &file,
                    audio_key: &audio_key,
                    cover_key: cover_key.as_deref(),
                })
                .await
        }
    };
    let committed = network_until_stopped(io, &cancel, write, cx).await;
    match committed {
        Ok(Committed::Row { track_id, already }) => {
            if already {
                log::info!("uploads: the library already held the row for {}", item.id);
            }
            item.step = Step::Done { track_id };
        }
        Ok(Committed::ExactCopy { track_id }) => {
            this.update(cx, |this, _| {
                for key in [item.audio_key.clone(), item.cover_key.clone()]
                    .into_iter()
                    .flatten()
                {
                    this.orphan(key);
                }
            })
            .map_err(|_| Stop::Gone)?;
            item.step = Step::Skipped {
                copy_of: Some(track_id),
            };
        }
        Err(Stop::Fail(_)) => return Err(Stop::Fail(Failure::Library)),
        Err(stop) => return Err(stop),
    }
    save(this, item, cx).await?;
    Ok(Ended::Finished)
}

/// One file of an upload on its way to storage.
struct Part {
    part: UploadPart,
    ext: String,
    path: PathBuf,
    size: u64,
    content: &'static str,
}

/// Stores one file under the key kept for it, asking for that key again on a retry. Storage
/// that already holds the whole file is not sent it again. Answers the library row's id when
/// the service says one already uses the key.
#[allow(clippy::too_many_arguments)]
async fn store(
    feature: &Arc<dyn LibraryUploads>,
    io: &Io,
    item: &mut UploadItem,
    part: &Part,
    sent: Option<Arc<AtomicU64>>,
    cancel: Arc<AtomicBool>,
    this: &WeakEntity<Uploads>,
    cx: &mut AsyncApp,
) -> std::result::Result<Option<String>, Stop> {
    for _ in 0..LINK_TRIES {
        check_cancelled(&cancel)?;
        let kept = match part.part {
            UploadPart::Audio => item.audio_key.clone(),
            UploadPart::Cover => item.cover_key.clone(),
        };
        let grant = network(io, {
            let feature = feature.clone();
            let (kind, ext, again) = (part.part, part.ext.clone(), kept.clone());
            async move { feature.grant(kind, &ext, again.as_deref()).await }
        })
        .await?;
        let (key, url, stored) = match grant {
            UploadGrant::InLibrary { track_id, .. } => return Ok(Some(track_id)),
            UploadGrant::Send { key, url, stored } => (key, url, stored),
        };
        if kept.as_deref() != Some(key.as_str()) {
            // a service older than resuming ignores the kept key and hands out a new one. Sending
            // there would leave what storage holds under the kept key behind, so the upload keeps
            // its key and the queue waits for a service that can resume it
            if let Some(old) = kept {
                log::warn!("uploads: musicat cannot resume {old}, it answered another key");
                return Err(Stop::Halt(Halt::CannotResume));
            }
            match part.part {
                UploadPart::Audio => item.audio_key = Some(key.clone()),
                UploadPart::Cover => item.cover_key = Some(key.clone()),
            }
            // kept before a byte is sent, so a crash from here on resumes under this key
            save(this, item, cx).await?;
        }
        check_cancelled(&cancel)?;
        if stored == Some(part.size) {
            log::info!("uploads: storage already holds {key}");
        } else {
            let file = part.path.clone();
            let size = part.size;
            let content = part.content;
            let report: Arc<dyn Fn(u64) + Send + Sync> = match sent.clone() {
                Some(sent) => {
                    sent.store(0, Ordering::Relaxed);
                    Arc::new(move |bytes| sent.store(bytes, Ordering::Relaxed))
                }
                None => Arc::new(|_| {}),
            };
            let sending = io.spawn_blocking({
                let feature = feature.clone();
                let cancel = cancel.clone();
                move || Ok(feature.send(&url, &file, size, content, report, cancel))
            });
            match join(sending).await {
                Ok(Ok(())) => {}
                Ok(Err(SendFailure::Cancelled)) => return Err(Stop::Cancelled),
                Ok(Err(SendFailure::Refused(status))) => {
                    log::warn!("uploads: storage refused {key} ({status}), asking for a new link");
                    continue;
                }
                Ok(Err(SendFailure::Unreadable(why))) => {
                    log::warn!("uploads: cannot read {}: {why}", file_name(&part.path));
                    return Err(Stop::Fail(Failure::Missing));
                }
                Ok(Err(SendFailure::Network(why))) => {
                    log::warn!("uploads: storage could not be reached: {why}");
                    return Err(Stop::Halt(Halt::Offline));
                }
                Err(error) => {
                    log::warn!("uploads: the upload stopped: {error:#}");
                    return Err(Stop::Fail(Failure::Storage));
                }
            }
        }
        match part.part {
            UploadPart::Audio => item.audio_stored = true,
            UploadPart::Cover => item.cover_stored = true,
        }
        save(this, item, cx).await?;
        return Ok(None);
    }
    Err(Stop::Fail(Failure::Storage))
}

fn check_cancelled(cancel: &AtomicBool) -> std::result::Result<(), Stop> {
    if cancel.load(Ordering::Relaxed) {
        return Err(Stop::Cancelled);
    }
    Ok(())
}

/// Runs a request on tokio and sorts its failure into what it means for the queue.
async fn network<T: Send + 'static>(
    io: &Io,
    work: impl Future<Output = Result<T>> + Send + 'static,
) -> std::result::Result<T, Stop> {
    sorted(join(io.spawn(work)).await)
}

/// Runs a library write like `network`, but lets go of it once `cancel` is set before it
/// answers. A write let go of before it was sent never reaches the library; one that may have
/// is found by its saved audio key when the upload goes again. A token refresh it was waiting
/// for still finishes, on a task of its own.
async fn network_until_stopped<T: Send + 'static>(
    io: &Io,
    cancel: &AtomicBool,
    work: impl Future<Output = Result<T>> + Send + 'static,
    cx: &mut AsyncApp,
) -> std::result::Result<T, Stop> {
    let request = io.spawn(work);
    let abort = request.abort_handle();
    let executor = cx.background_executor().clone();
    let answered = join(request).fuse();
    let stopped = async {
        while !cancel.load(Ordering::Relaxed) {
            executor.timer(CANCEL_POLL).await;
        }
    }
    .fuse();
    futures::pin_mut!(answered, stopped);
    futures::select_biased! {
        answer = answered => sorted(answer),
        () = stopped => {
            abort.abort();
            Err(Stop::Cancelled)
        }
    }
}

/// What a request's answer means for the queue.
fn sorted<T>(answer: Result<T>) -> std::result::Result<T, Stop> {
    match answer {
        Ok(value) => Ok(value),
        Err(error) => {
            let text = format!("{error:#}");
            log::warn!("uploads: {text}");
            if error
                .chain()
                .any(|cause| cause.downcast_ref::<SignInFailure>().is_some())
            {
                Err(Stop::Halt(Halt::SignIn))
            } else if trouble::offline(&text) {
                Err(Stop::Halt(Halt::Offline))
            } else if text.contains("403 Forbidden") {
                Err(Stop::Halt(Halt::NotOwner))
            } else {
                Err(Stop::Fail(Failure::Storage))
            }
        }
    }
}

/// Puts the item's current state in the queue and waits until it is on disk.
async fn save(
    this: &WeakEntity<Uploads>,
    item: &UploadItem,
    cx: &mut AsyncApp,
) -> std::result::Result<(), Stop> {
    let written = this
        .update(cx, |this, cx| {
            this.destination.as_ref()?;
            Some(this.keep(item, cx))
        })
        .map_err(|_| Stop::Gone)?
        .ok_or(Stop::Gone)?;
    join(written)
        .await
        .map_err(|_| Stop::Fail(Failure::Storage))
}

/// The FLAC files under `path`, a file or a folder searched all the way down, counting audio
/// files of other kinds into `unsupported`.
fn gather(path: &Path, found: &mut Vec<PathBuf>, unsupported: &mut usize) {
    if path.is_dir() {
        let Ok(entries) = std::fs::read_dir(path) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            gather(&path, found, unsupported);
        }
        return;
    }
    let ext = path
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext == FLAC {
        found.push(path.to_path_buf());
    } else if OTHER_AUDIO.contains(&ext.as_str()) {
        *unsupported += 1;
    }
}

/// A path as two picks of the same file compare: whole, and in one case on Windows.
fn comparable(path: &Path) -> PathBuf {
    let whole = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    match cfg!(windows) {
        true => PathBuf::from(whole.to_string_lossy().to_lowercase()),
        false => whole,
    }
}

/// Whether an item still stands for its file in the duplicate checks of a later pick.
fn live(item: &UploadItem) -> bool {
    !matches!(item.verdict, Verdict::Unreadable | Verdict::ExactCopy(_))
        && !matches!(item.step, Step::Skipped { .. })
}

/// The order Musicat lists an album in: album artist, album, disc, track, title.
fn album_order(file: &UploadFile) -> (String, String, u32, u32, String) {
    (
        file.album_artist.to_lowercase(),
        file.album.to_lowercase(),
        file.disc_no.unwrap_or(1),
        file.track_no.unwrap_or(u32::MAX),
        file.title.to_lowercase(),
    )
}

/// The tags two copies of one song share: album artist, album, disc, track number and title,
/// case and spacing aside. A disc left untagged counts as the first.
fn tag_key(
    album_artist: &str,
    album: &str,
    disc: Option<u32>,
    track: Option<u32>,
    title: &str,
) -> String {
    let fold = |text: &str| {
        text.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    format!(
        "{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
        fold(album_artist),
        fold(album),
        disc.unwrap_or(1),
        track.map_or(String::new(), |track| track.to_string()),
        fold(title),
    )
}

fn file_key(file: &UploadFile) -> String {
    tag_key(
        &file.album_artist,
        &file.album,
        file.disc_no,
        file.track_no,
        &file.title,
    )
}

fn song_key(song: &LibrarySong) -> String {
    tag_key(
        &song.album_artist,
        &song.album,
        song.disc_no,
        song.track_no,
        &song.title,
    )
}

fn library_match(song: &LibrarySong) -> Match {
    Match {
        track_id: Some(song.id.clone()),
        title: song.title.clone(),
        album: song.album.clone(),
        duration: song.duration,
        format: song.format.clone(),
        sample_rate: song.sample_rate,
        bit_depth: song.bit_depth,
    }
}

fn queue_match(file: &UploadFile) -> Match {
    Match {
        track_id: None,
        title: file.title.clone(),
        album: file.album.clone(),
        duration: file.duration,
        format: "FLAC".to_owned(),
        sample_rate: file.sample_rate,
        bit_depth: file.bit_depth,
    }
}

/// Whether the file's change time is the one it was read with, to the millisecond.
fn unchanged(meta: &std::fs::Metadata, modified: u64) -> bool {
    let now = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| since.as_millis() as u64);
    now.abs_diff(modified) <= 1
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A new id for an item, unique enough for one queue.
fn fresh_id() -> String {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    format!("{stamp:x}-{:016x}", fastrand::u64(..))
}

/// Where covers drawn out of picked files are kept to show and upload.
fn covers_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join(instance::Instance::current().folder())
        .join("upload-covers")
}

/// The saved queue of `destination`, in its order.
fn read_queue(database: &Database, destination: &str) -> Result<Vec<UploadItem>> {
    let connection = database.open()?;
    let mut statement = connection
        .prepare("SELECT item FROM uploads WHERE destination = ?1 ORDER BY position, rowid")?;
    let rows = statement
        .query_map([destination], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|text| {
            serde_json::from_str(&text)
                .inspect_err(|error| log::warn!("uploads: a saved upload cannot be read: {error}"))
                .ok()
        })
        .collect())
}

/// Saves `items` at their places from `offset`, in one transaction.
fn write_items(
    database: &Database,
    destination: &str,
    offset: usize,
    items: &[UploadItem],
) -> Result<()> {
    let mut connection = database.open()?;
    let transaction = connection.transaction()?;
    for (index, item) in items.iter().enumerate() {
        let text = serde_json::to_string(item).context("cannot write an upload")?;
        transaction.execute(
            "INSERT INTO uploads (id, destination, position, item) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (id) DO UPDATE SET item = excluded.item",
            params![item.id, destination, (offset + index) as i64, text],
        )?;
    }
    transaction.commit()?;
    Ok(())
}

fn delete_item(database: &Database, destination: &str, id: &str, left: &[String]) -> Result<()> {
    database
        .open()?
        .execute("DELETE FROM uploads WHERE id = ?1", [id])?;
    note_orphans(database, destination, left)
}

fn note_orphans(database: &Database, destination: &str, keys: &[String]) -> Result<()> {
    if keys.is_empty() {
        return Ok(());
    }
    let connection = database.open()?;
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    for key in keys {
        connection.execute(
            "INSERT OR IGNORE INTO upload_orphans (key, destination, at) VALUES (?1, ?2, ?3)",
            params![key, destination, at],
        )?;
    }
    Ok(())
}

/// The storage keys a dropped item leaves that no library row uses. Once its audio is stored,
/// the row may already be written even though the answer never came back, so its keys are
/// left out rather than marked for cleanup.
fn left_over(item: &UploadItem) -> Vec<String> {
    if matches!(item.step, Step::Done { .. }) || item.audio_stored {
        return Vec::new();
    }
    [item.audio_key.clone(), item.cover_key.clone()]
        .into_iter()
        .flatten()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, sha256: &str) -> UploadItem {
        UploadItem {
            id: id.to_owned(),
            path: PathBuf::from(format!("{id}.flac")),
            file: UploadFile {
                sha256: sha256.to_owned(),
                ..UploadFile::default()
            },
            verdict: Verdict::New,
            decision: Some(Decision::Upload),
            step: Step::Waiting,
            audio_key: None,
            cover_key: None,
            audio_stored: false,
            cover_stored: false,
        }
    }

    #[test]
    fn a_halt_cancels_every_peer_and_takes_no_new_work() {
        let mut flow = Flow::default();
        let (_, first) = flow.reserve(&item("a", "1")).unwrap();
        let (_, second) = flow.reserve(&item("b", "2")).unwrap();

        flow.halt(Halt::Offline);
        flow.halt(Halt::SignIn);

        assert!(first.load(Ordering::Relaxed));
        assert!(second.load(Ordering::Relaxed));
        assert_eq!(flow.halt, Some(Halt::Offline));
        assert!(flow.reserve(&item("c", "3")).is_none());
    }

    #[test]
    fn a_stopping_queue_cannot_be_released_until_its_uploads_settle() {
        let mut flow = Flow::default();
        flow.reserve(&item("a", "1")).unwrap();
        flow.reserve(&item("b", "2")).unwrap();
        flow.halt(Halt::Offline);

        assert!(!flow.release(true));
        flow.running.retain(|running| running.id != "a");
        assert!(!flow.release(true));
        assert!(flow.paused);
        assert!(flow.reserve(&item("c", "3")).is_none());

        flow.running.clear();
        // the run that held them has not wound down yet
        assert!(!flow.release(true));
        assert!(flow.release(false));
        assert!(!flow.paused);
        assert_eq!(flow.halt, None);
        assert!(flow.reserve(&item("c", "3")).is_some());
    }

    #[test]
    fn the_same_bytes_are_never_sent_twice_at_once() {
        let mut flow = Flow::default();
        flow.reserve(&item("a", "same")).unwrap();
        assert!(flow.reserve(&item("b", "same")).is_none());
        assert!(flow.reserve(&item("c", "other")).is_some());
    }

    #[test]
    fn a_removed_upload_whose_row_may_exist_leaves_no_keys_for_cleanup() {
        let mut item = item("a", "aa");
        item.audio_key = Some("audio/a.flac".into());
        item.cover_key = Some("cover/a.jpg".into());
        item.step = Step::Waiting;
        assert_eq!(left_over(&item), ["audio/a.flac", "cover/a.jpg"]);
        // a stop after the library write was sent leaves it waiting with its audio stored
        item.audio_stored = true;
        assert!(left_over(&item).is_empty());
    }
}
