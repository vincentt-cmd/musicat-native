//! Home's feed and complete playlist pages, kept in `cache.sqlite` between runs so a revisit or
//! a restart shows them at once while the provider is asked again behind them. Each is filed
//! under the provider and the signed-in account, so another account never reads them, and a
//! Musicat account's id is its project's own user id, so two projects never share one.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use music::ItemId;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use storage::Cache;

use crate::{Session, SessionState};

/// Where Home's feed is kept, ahead of `<provider>/<account>`.
const HOME: &str = "home-feed-v1/";
/// Where complete playlists are kept, ahead of `<provider>/<account>/<playlist>`.
const PLAYLISTS: &str = "playlist-v1/";

/// How long a kept feed may stand in for the provider's, and how long one nobody opened stays.
const HOME_KEEP: Duration = Duration::from_secs(14 * 24 * 60 * 60);
/// How many feeds stay on disk at most, one per provider and account.
const HOME_COUNT: usize = 8;
/// How long a playlist nobody opened stays on disk.
const PLAYLIST_KEEP: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// How many playlists stay on disk at most, the ones opened last.
const PLAYLIST_COUNT: usize = 100;
/// How much text every kept feed together, and every kept playlist together, may take.
const BYTES: usize = 32 * 1024 * 1024;
/// A single page larger than this is not kept: a playlist of several thousand songs is asked
/// for whole every time rather than crowd the others out.
const ENTRY_BYTES: usize = 4 * 1024 * 1024;

/// Moves on every time pages are dropped, so a write asked for before that is turned away.
static EPOCH: AtomicU64 = AtomicU64::new(0);
/// Held across every write and drop, so a write that passed the epoch check lands before a drop
/// that comes after it.
static WRITES: Mutex<()> = Mutex::new(());

/// One kept page: where it is filed and the epoch it was asked for in.
#[derive(Clone)]
pub(crate) struct Kept {
    cache: Cache,
    key: String,
    /// The provider and account the page belongs to, which is what signing out drops.
    scope: String,
    epoch: u64,
}

/// A page as it is written, with the time it was read from the provider.
#[derive(Serialize, Deserialize)]
struct Stamped<T> {
    saved: i64,
    value: T,
}

impl Kept {
    /// Home's feed for the signed-in account. `None` signed out or on a local-only run.
    pub(crate) fn home(session: &Session) -> Option<Self> {
        let scope = scope(session)?;
        Some(Self::new(format!("{HOME}{scope}"), scope))
    }

    /// The playlist `id` of the signed-in account. `None` signed out, for a local playlist, or
    /// on a local-only run.
    pub(crate) fn playlist(session: &Session, id: &ItemId) -> Option<Self> {
        if id.is_local() {
            return None;
        }
        let scope = scope(session)?;
        Some(Self::new(
            format!("{PLAYLISTS}{scope}/{}", id.as_str()),
            scope,
        ))
    }

    fn new(key: String, scope: String) -> Self {
        Self {
            cache: Cache::standard(),
            key,
            scope,
            epoch: EPOCH.load(Ordering::SeqCst),
        }
    }

    /// The provider and account the page belongs to.
    pub(crate) fn scope(&self) -> &str {
        &self.scope
    }

    /// Whether nothing was dropped since the page was asked for, so what was read for it may
    /// still go on screen.
    pub(crate) fn current(&self) -> bool {
        EPOCH.load(Ordering::SeqCst) == self.epoch
    }

    /// The page as it was kept, with the time it was read, unless it is older than its kind
    /// allows or no longer parses. This blocks on sqlite.
    pub(crate) fn read<T: DeserializeOwned>(&self) -> Option<(i64, T)> {
        let read = self.cache.read(&self.key, |text| {
            serde_json::from_str::<Stamped<T>>(text).ok()
        });
        let stamped = match read {
            Ok(found) => found.flatten()?,
            Err(error) => {
                log::warn!("kept pages: cannot read {}: {error:#}", self.kind());
                return None;
            }
        };
        let keep = match self.key.starts_with(HOME) {
            true => HOME_KEEP,
            false => PLAYLIST_KEEP,
        };
        (now().saturating_sub(stamped.saved) < keep.as_secs() as i64)
            .then_some((stamped.saved, stamped.value))
    }

    /// Keeps `value` as the page, then drops what the limits leave no room for, unless pages
    /// were dropped since this one was asked for. This blocks on sqlite.
    pub(crate) fn keep<T: Serialize>(&self, value: &T) {
        let saved = now();
        let text = match serde_json::to_string(&Stamped { saved, value }) {
            Ok(text) => text,
            Err(error) => {
                log::warn!("kept pages: cannot write {}: {error:#}", self.kind());
                return;
            }
        };
        let _writing = WRITES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !self.current() {
            return;
        }
        if text.len() > ENTRY_BYTES {
            self.drop_entry();
            return;
        }
        let (prefix, keep, count) = match self.key.starts_with(HOME) {
            true => (HOME, HOME_KEEP, HOME_COUNT),
            false => (PLAYLISTS, PLAYLIST_KEEP, PLAYLIST_COUNT),
        };
        let written = self.cache.write(&self.key, &text, saved).and_then(|()| {
            self.cache
                .trim(prefix, saved - keep.as_secs() as i64, count, BYTES)
        });
        if let Err(error) = written {
            log::warn!("kept pages: cannot keep {}: {error:#}", self.kind());
        }
    }

    /// Drops the page, which an edit, a deletion or a removal from the library calls for. This
    /// blocks on sqlite.
    pub(crate) fn forget(&self) {
        let _writing = WRITES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        self.drop_entry();
    }

    fn drop_entry(&self) {
        if let Err(error) = self.cache.forget_exactly(&self.key) {
            log::warn!("kept pages: cannot drop {}: {error:#}", self.kind());
        }
    }

    fn kind(&self) -> &'static str {
        match self.key.starts_with(HOME) {
            true => "a home feed",
            false => "a playlist",
        }
    }
}

/// The feed kept last for the provider whose stored account is still signing back in, or could
/// not be reached, before the account is known. Signing out drops an account's feed, so the one
/// kept last belongs to an account that never signed out: the stored one. Home checks it against
/// the account once it is known.
#[derive(Clone)]
pub(crate) struct LatestHome {
    cache: Cache,
    prefix: String,
    epoch: u64,
}

impl LatestHome {
    /// `None` unless the session is restoring a stored account or carrying on offline with one.
    pub(crate) fn of(session: &Session) -> Option<Self> {
        let pending = matches!(
            session.state(),
            SessionState::Restoring | SessionState::Offline(_)
        );
        if !pending || session.local_only() {
            return None;
        }
        let provider = session.provider_slug()?;
        Some(Self {
            cache: Cache::standard(),
            prefix: format!("{HOME}{provider}/"),
            epoch: EPOCH.load(Ordering::SeqCst),
        })
    }

    /// Whether nothing was dropped since the feed was asked for.
    pub(crate) fn current(&self) -> bool {
        EPOCH.load(Ordering::SeqCst) == self.epoch
    }

    /// The feed kept last with the scope it was kept for, unless it is too old or no longer
    /// parses. This blocks on sqlite.
    pub(crate) fn read<T: DeserializeOwned>(&self) -> Option<(String, T)> {
        let read = self.cache.read_latest(&self.prefix, |text| {
            serde_json::from_str::<Stamped<T>>(text).ok()
        });
        let (key, stamped) = match read {
            Ok(found) => {
                let (key, stamped) = found?;
                (key, stamped?)
            }
            Err(error) => {
                log::warn!("kept pages: cannot read a home feed: {error:#}");
                return None;
            }
        };
        let fresh = now().saturating_sub(stamped.saved) < HOME_KEEP.as_secs() as i64;
        let scope = key.strip_prefix(HOME)?.to_owned();
        fresh.then_some((scope, stamped.value))
    }
}

/// A playlist kept for the stored account while it signs back in or carries on offline, before
/// the account is known. Like [`LatestHome`], the account is the one whose pages were kept last,
/// since signing out drops an account's pages.
#[derive(Clone)]
pub(crate) struct StoredPlaylist {
    cache: Cache,
    provider: String,
    id: String,
    epoch: u64,
}

impl StoredPlaylist {
    /// `None` unless the session is restoring a stored account or carrying on offline with one,
    /// and for a local playlist.
    pub(crate) fn of(session: &Session, id: &ItemId) -> Option<Self> {
        let pending = matches!(
            session.state(),
            SessionState::Restoring | SessionState::Offline(_)
        );
        if !pending || session.local_only() || id.is_local() {
            return None;
        }
        Some(Self {
            cache: Cache::standard(),
            provider: session.provider_slug()?.to_owned(),
            id: id.as_str().to_owned(),
            epoch: EPOCH.load(Ordering::SeqCst),
        })
    }

    /// The kept playlist and where it is filed, unless none was kept for the stored account, it
    /// is too old or it no longer parses. This blocks on sqlite.
    pub(crate) fn read<T: DeserializeOwned>(&self) -> Option<(Kept, T)> {
        let scope = self.scope()?;
        let kept = Kept {
            cache: self.cache.clone(),
            key: format!("{PLAYLISTS}{scope}/{}", self.id),
            scope,
            epoch: self.epoch,
        };
        let (_, value) = kept.read()?;
        Some((kept, value))
    }

    /// `<provider>/<account>` of the page this provider kept last: its feed, or else a playlist.
    fn scope(&self) -> Option<String> {
        let latest = |prefix: String| match self.cache.read_latest(&prefix, |_| ()) {
            Ok(found) => found.map(|(key, ())| key),
            Err(error) => {
                log::warn!("kept pages: cannot read a kept page: {error:#}");
                None
            }
        };
        if let Some(key) = latest(format!("{HOME}{}/", self.provider)) {
            return key.strip_prefix(HOME).map(str::to_owned);
        }
        // `playlist-v1/<provider>/<account>/<playlist>`: an account id holds no slash
        let key = latest(format!("{PLAYLISTS}{}/", self.provider))?;
        let rest = key.strip_prefix(PLAYLISTS)?.strip_prefix(&self.provider)?;
        let account = rest.strip_prefix('/')?.split('/').next()?;
        Some(format!("{}/{account}", self.provider))
    }
}

/// Turns away every write asked for until now, at once, and answers the drop of the pages of
/// `scope`, or of every page when it is `None`, to run off the main thread. Signing out passes
/// the account's scope and clearing the cache passes `None`.
pub(crate) fn forget(scope: Option<String>) -> impl FnOnce() + Send + 'static {
    EPOCH.fetch_add(1, Ordering::SeqCst);
    move || {
        let cache = Cache::standard();
        let _writing = WRITES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let prefixes = match &scope {
            Some(scope) => vec![format!("{HOME}{scope}"), format!("{PLAYLISTS}{scope}/")],
            None => vec![HOME.to_owned(), PLAYLISTS.to_owned()],
        };
        for prefix in prefixes {
            if let Err(error) = cache.forget_exactly(&prefix) {
                log::warn!("kept pages: cannot drop kept pages: {error:#}");
            }
        }
    }
}

/// `<provider>/<account>` for the signed-in account of a streaming run.
fn scope(session: &Session) -> Option<String> {
    if session.local_only() {
        return None;
    }
    let provider = session.provider_slug()?;
    let account = session.account_id()?;
    Some(format!("{provider}/{account}"))
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
