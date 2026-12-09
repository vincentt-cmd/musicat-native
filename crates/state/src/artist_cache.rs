//! What artist pages showed, kept on disk in `cache.sqlite` so going back to an artist after a
//! restart shows them at once: the provider's profile of the artist and the artist's page on the
//! outside service they are linked to. Only text and addresses are kept, never audio, pictures or
//! addresses that expire, and every entry belongs to one account of one provider.

use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use music::ItemId;
use music::features::OutsideArtist;
use serde::Serialize;
use serde::de::DeserializeOwned;
use storage::{ArtistPageLimits, Cache};

/// The format entries are kept in. An entry of another format reads as absent and is dropped on
/// the next write.
const VERSION: u32 = 1;
/// How many artists are kept, how long one nobody opens stays, and how much text all of them
/// may hold.
const LIMITS: ArtistPageLimits = ArtistPageLimits {
    pages: 500,
    unused_secs: 30 * 24 * 60 * 60,
    bytes: 20 * 1024 * 1024,
};
/// How old a kept entry may be before the page asks again, still showing it meanwhile.
pub(crate) const FRESH_SECS: i64 = 24 * 60 * 60;

/// Counts the times kept pages were forgotten. Forgetting counts at once, on whatever thread
/// asks, and a write checks the count under `WRITES`, so an answer that arrives after a
/// sign-out never puts its page back.
static EPOCH: AtomicU64 = AtomicU64::new(0);
/// Taken by every write and every forgetting, so a write that passed the check lands before
/// the forgetting that follows it, which then drops it.
static WRITES: Mutex<()> = Mutex::new(());

/// Which account the kept pages are filed under, the provider's slug and the account's id, and
/// the cache they are kept in.
#[derive(Clone)]
pub(crate) struct Scope {
    name: String,
    cache: Cache,
}

/// Where one kept entry lives, and the times kept pages were forgotten when it was asked for.
#[derive(Clone)]
pub(crate) struct Entry {
    scope: Scope,
    key: String,
    epoch: u64,
}

impl Scope {
    pub(crate) fn of(provider: &str, account: &str) -> Self {
        Self::within(Cache::standard(), provider, account)
    }

    fn within(cache: Cache, provider: &str, account: &str) -> Self {
        Self {
            name: format!("{provider}/{account}"),
            cache,
        }
    }

    /// Where the provider's profile of `artist` is kept.
    pub(crate) fn profile(&self, artist: &ItemId) -> Entry {
        self.entry(format!("profile|{}", artist.as_str()))
    }

    /// Where the page of `artist` on their outside service is kept.
    pub(crate) fn outside(&self, artist: &OutsideArtist) -> Entry {
        self.entry(format!("{}|{}", artist.service, artist.id))
    }

    fn entry(&self, key: String) -> Entry {
        Entry {
            key: format!("{}|{key}", self.name),
            scope: self.clone(),
            epoch: epoch(),
        }
    }
}

impl Entry {
    /// What is kept here and when it was read. A missing, unreadable or outdated entry is
    /// absent rather than a failure. Blocks on the disk.
    pub(crate) fn read<T: DeserializeOwned>(&self) -> Option<(i64, T)> {
        let kept = self
            .scope
            .cache
            .artist_page(&self.key, VERSION, now())
            .inspect_err(|error| log::warn!("artist: cannot read a kept page: {error:#}"))
            .ok()??;
        serde_json::from_str(&kept.1)
            .inspect_err(|error| log::debug!("artist: a kept page no longer parses: {error:#}"))
            .ok()
            .map(|value| (kept.0, value))
    }

    /// Keeps `value`, read at `read_at`, unless the kept pages were forgotten since this entry
    /// was asked for. Blocks on the disk.
    pub(crate) fn keep<T: Serialize>(&self, read_at: i64, value: &T) {
        let Ok(text) = serde_json::to_string(value) else {
            return;
        };
        let _writing = WRITES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if epoch() != self.epoch {
            return;
        }
        let kept = self.scope.cache.keep_artist_page(
            &self.key,
            &self.scope.name,
            VERSION,
            read_at,
            &text,
            LIMITS,
        );
        if let Err(error) = kept {
            log::warn!("artist: cannot keep a page: {error:#}");
        }
    }

    /// Drops what is kept here, as when the artist is gone or linked elsewhere. Blocks on the
    /// disk.
    pub(crate) fn forget(&self) {
        if let Err(error) = self.scope.cache.drop_artist_page(&self.key) {
            log::warn!("artist: cannot drop a kept page: {error:#}");
        }
    }
}

/// Turns away at once every write asked for before, and answers the work that drops every page
/// kept for `scope`, or for every account when it is `None`, which blocks on the disk and so
/// runs on the blocking pool.
pub(crate) fn forget(scope: Option<Scope>) -> impl FnOnce() + Send + 'static {
    EPOCH.fetch_add(1, Ordering::SeqCst);
    move || {
        let _writing = WRITES
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let dropped = match &scope {
            Some(scope) => scope.cache.forget_artist_pages(Some(&scope.name)),
            None => Cache::standard().forget_artist_pages(None),
        };
        if let Err(error) = dropped {
            log::warn!("artist: cannot drop the kept pages: {error:#}");
        }
    }
}

/// The time now, in the seconds every kept entry is stamped with.
pub(crate) fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn epoch() -> u64 {
    EPOCH.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An answer asked for before a sign-out lands after it, and must not put the signed-out
    /// account's page back, while one asked for after it is kept.
    #[test]
    fn a_write_asked_for_before_forgetting_is_turned_away() {
        let path = std::env::temp_dir().join(format!(
            "sonora-artist-cache-test-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let scope = Scope::within(Cache::at(path), "musicat", "account");
        let artist = ItemId::provider("artist");

        let late = scope.profile(&artist);
        forget(Some(scope.clone()))();
        late.keep(10, &"late");
        assert!(scope.profile(&artist).read::<String>().is_none());

        scope.profile(&artist).keep(20, &"kept");
        let (read, value) = scope.profile(&artist).read::<String>().unwrap();
        assert_eq!((read, value.as_str()), (20, "kept"));
    }
}
