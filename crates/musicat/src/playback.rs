//! Playback for Musicat: what [`engine`] needs that is Musicat's own.
//!
//! A track plays from the upload itself or from an Opus copy of it, at the level the listener
//! chose. The media function signs an address for the file in storage once it has checked the
//! account may see the track, and the stream takes the bytes as they come. A signed address stops
//! working after six hours, so a seek that has to start a second download asks for a fresh one
//! when the address it holds is refused, and refuses one that names another file.
//!
//! A track that played whole is kept in the vault on the account's own shelf, from the bytes that
//! played, and the next play of it at that level starts from the copy with no request at all.
//! Once it is playing, the media function is asked in the background whether it still serves
//! that file. A cached copy of a song it no longer serves, or serves from another file, is let
//! go. A download of a song it no longer serves is removed, and a download of an older file is
//! fetched again on the next play that reaches the network, at the level it was downloaded at.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::Result;
use async_trait::async_trait;
use engine::{self, Fetch};
use music::vault::{Recording, Shelf};
use music::{Ask, Encoding, Offer, PlaybackFactory, Quality, TrackId};
use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};
use sound::aac::Aac;
use sound::decode::{Decoded, Media};
use sound::mp4::{Input, Prepared, Remote};
use sound::ranged::{self, Address, Reach};
use sound::stream::{Plain, Stream};

use crate::client::{MusicatClient, Row, Unserved, lost};

/// The levels the media function serves, best first. The Opus copies are made after upload, so
/// a track without one at a level plays the copy nearest it, or the upload when it has none.
pub const QUALITIES: &[Offer] = &[
    Offer {
        quality: Quality::Original,
        encoding: Encoding::Other,
        up_to: false,
    },
    Offer {
        quality: Quality::VeryHigh,
        encoding: Encoding::Opus { kbps: 320 },
        up_to: false,
    },
    Offer {
        quality: Quality::High,
        encoding: Encoding::Opus { kbps: 160 },
        up_to: false,
    },
    Offer {
        quality: Quality::Normal,
        encoding: Encoding::Opus { kbps: 96 },
        up_to: false,
    },
    Offer {
        quality: Quality::Low,
        encoding: Encoding::Opus { kbps: 32 },
        up_to: false,
    },
];

/// The tier the media function asks for the upload by.
const UPLOAD: &str = "lossless";

/// A track downloading, and what its row says about its length and encoding.
#[derive(Clone)]
pub struct Loaded {
    stream: Stream,
    prepared: Prepared,
    /// What a seek past the download fetches the file through, when storage said how long the
    /// file is and that it answers ranges.
    file: Option<Arc<ranged::File>>,
    duration: Option<Duration>,
    encoding: Option<Encoding>,
}

/// What a kept copy needs to play again with no request: its length and encoding, and the
/// storage path it came from, which tells whether the media function still serves that file.
#[derive(Serialize, Deserialize)]
struct Facts {
    duration_ms: Option<u64>,
    encoding: Option<Encoding>,
    path: String,
    /// The tier the copy was fetched at, which a download keeps whatever level plays later.
    #[serde(default)]
    tier: Option<String>,
}

/// Starts the playback engine for a session, signed in or played offline from the kept
/// sign-in. Tracks are kept on the shelf of the account the client is for. Only an engine that
/// is `online` asks the media function about kept copies as they play, so one started offline,
/// offline mode included, never reaches the network for a kept song.
pub fn factory(client: MusicatClient, online: bool) -> Arc<dyn PlaybackFactory> {
    engine::factory(move |config| Musicat {
        client: client.clone(),
        media: ranged::media("musicat", || client.http().clone()),
        shelf: client.shelf_in(config.vault.as_ref()),
        replaced: Arc::default(),
        online,
    })
}

struct Musicat {
    client: MusicatClient,
    /// What the file is fetched with, which gives up on a stalled request sooner than the api
    /// client and sends storage no token, since the address is signed.
    media: reqwest::Client,
    /// Where the account's tracks are kept, when the app keeps any.
    shelf: Option<Shelf>,
    /// The downloads the media function now serves from another file, with the tier each was
    /// downloaded at. The next play fetches that file and keeps it as the download.
    replaced: Replaced,
    /// Whether this engine runs for a signed-in session, which may ask about kept copies.
    online: bool,
}

/// Downloads to fetch again, by track id, with the tier to fetch them at.
type Replaced = Arc<Mutex<HashMap<String, &'static str>>>;

impl Musicat {
    /// The kept copy of track `id` at `tier`, ready to decode. A copy that no longer opens is
    /// passed over, and the track is fetched again.
    async fn recall(&self, id: &str, tier: &'static str) -> Option<Loaded> {
        let shelf = self.shelf.as_ref()?;
        let kept = shelf.find(id, tier).await?;
        let facts = serde_json::from_slice::<Facts>(&kept.facts)
            .inspect_err(|error| {
                log::warn!("playback: the kept facts of {id} do not read: {error}")
            })
            .ok()?;
        let mut stream = Stream::pulling(kept.source, Some(kept.length), Plain)
            .primed()
            .await
            .inspect_err(|error| log::warn!("playback: the kept copy of {id} broke: {error:#}"))
            .ok()?;
        let prepared = Prepared::load(&mut stream, None)
            .await
            .inspect_err(|error| log::warn!("playback: the kept copy of {id} broke: {error:#}"))
            .ok()?;
        // a download is found before any cached copy, so a song downloaded played from it, at
        // the tier it was downloaded at; a cached copy is only ever found at the tier asked
        let pinned = shelf.holds(id);
        let kept = match pinned {
            true => facts.tier.as_deref().and_then(named),
            false => Some(tier),
        };
        log::debug!("playback: musicat {id} started from the vault at {kept:?}");
        if self.online {
            self.recheck(shelf.clone(), id, tier, kept, facts.path, pinned);
        }
        Some(Loaded {
            stream,
            prepared,
            file: None,
            duration: facts.duration_ms.map(Duration::from_millis),
            encoding: facts.encoding,
        })
    }

    /// Asks the media function, behind the play, whether it still serves the file a kept copy
    /// came from, at the tier `kept` it was fetched at. A song it no longer serves to this
    /// account loses its cached copy; its download goes when the list of downloads next asks the
    /// account, which keeps that list in step. A song now served from another file loses
    /// its cached copy, and a download of the older file is fetched again on the next play that
    /// reaches the network. No answer, as with no network, keeps everything. A download whose
    /// tier is not known is only checked for whether the song is still served.
    fn recheck(
        &self,
        shelf: Shelf,
        id: &str,
        asked: &'static str,
        kept: Option<&'static str>,
        path: String,
        pinned: bool,
    ) {
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let (client, id, replaced) = (self.client.clone(), id.to_owned(), self.replaced.clone());
        drop(runtime.spawn(async move {
            match client.link(&id, kept.unwrap_or(asked)).await {
                Ok(link) if kept.is_none() || stored(&link.audio) == path => {}
                Ok(_) if pinned => {
                    log::info!("playback: the download of musicat {id} is of an older file, fetching it again next time");
                    if let Some(kept) = kept {
                        replaced
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .insert(id.clone(), kept);
                    }
                }
                Ok(_) => {
                    log::info!("playback: musicat now serves another file for {id}, letting the kept copy go");
                    shelf.forget_cached(&id, asked);
                }
                Err(error) if error.downcast_ref::<Unserved>().is_some() => {
                    log::info!("playback: musicat no longer serves {id}, letting the kept copy go");
                    shelf.forget_cached(&id, asked);
                }
                Err(error) => log::debug!("playback: cannot recheck the kept copy of {id}: {error:#}"),
            }
        }));
    }

    /// Fetches track `id` at `tier` from storage, keeping it as it arrives: as the download when
    /// `renew` is set, since the one kept is of a file no longer served, or else in the cache.
    async fn fetch(&self, id: &str, tier: &'static str, renew: bool) -> Result<Loaded> {
        let asked = Instant::now();
        let (link, row) = tokio::join!(self.client.link(id, tier), self.client.row(id));
        let linked = asked.elapsed();
        let link = link?;
        let row = row
            .inspect_err(|error| log::warn!("playback: no musicat row for {id}: {error:#}"))
            .ok();
        // the upload is described by its row, an Opus copy by what the media function served
        let served = link.copy.map(|kbps| Encoding::Opus { kbps });
        let response = self.media.get(&link.audio).send().await.map_err(lost)?;
        let status = response.status();
        if !status.is_success() {
            anyhow::bail!("musicat storage answered {status} for {id}");
        }
        let answered = asked.elapsed();
        let total = response.content_length();
        let remote = Remote::new(&response);
        let seekable = ranged::ranges(&response);

        let duration = row.as_ref().and_then(Row::length);
        let encoding = served.or_else(|| row.as_ref().and_then(encoding));
        let audio = match self.shelf.as_ref().filter(|_| !self.client.left()) {
            Some(shelf) => {
                let facts = Facts {
                    duration_ms: duration.map(|duration| duration.as_millis() as u64),
                    encoding,
                    path: stored(&link.audio).to_owned(),
                    tier: Some(tier.to_owned()),
                };
                // the newer file lands as the download, and stops being owed once it is whole
                let replaced = self.replaced.clone();
                let owed = id.to_owned();
                let client = self.client.clone();
                // Signing out marks the client before it clears the cache, so a keep that began
                // after the clear sees the mark here and is not kept.
                let describe = move || {
                    if client.left() {
                        return None;
                    }
                    if renew {
                        replaced
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .remove(&owed);
                    }
                    serde_json::to_vec(&facts).ok()
                };
                let marked = renew && !shelf.is_wanted(id);
                if marked {
                    shelf.want(id, None);
                }
                let recording = shelf.keep(id, tier, describe, response);
                if marked {
                    shelf.unwant(id);
                }
                recording
            }
            None => Recording::through(response),
        };
        let mut stream = Stream::pulling(audio, total, Plain).primed().await?;
        let prepared = Prepared::load(
            &mut stream,
            remote.as_ref().map(|remote| (&self.media, remote)),
        )
        .await?;
        let file = seekable
            .then(|| {
                let renewal: Arc<dyn ranged::Renew> = Arc::new(Renewal {
                    client: self.client.clone(),
                    id: id.to_owned(),
                    tier,
                    path: stored(&link.audio).to_owned(),
                });
                let (media, url) = (self.media.clone(), link.audio.clone());
                let reach = Reach::new("musicat", id, move |_| {
                    let address = Address::new("musicat", media.clone(), url.clone());
                    (address.renewed(renewal.clone()), Plain)
                });
                ranged::File::detect(&stream, reach)
            })
            .flatten();
        log::info!(
            "playback: musicat {id} asked at {tier} plays {} of {} bytes, ranges {seekable}:              link after {} ms, storage answered after {} ms, ready to decode after {} ms",
            match link.copy {
                Some(kbps) => format!("an opus copy at {kbps} kbps"),
                None => "the upload".to_owned(),
            },
            total.unwrap_or(0),
            linked.as_millis(),
            answered.as_millis(),
            asked.elapsed().as_millis()
        );
        Ok(Loaded {
            stream,
            prepared,
            file,
            duration,
            encoding,
        })
    }
}

/// Asks the media function for a fresh address of the file one track is playing from, at the
/// tier it was loaded at.
struct Renewal {
    client: MusicatClient,
    id: String,
    tier: &'static str,
    /// The storage path of the file being played, which a fresh address has to name too. A copy
    /// made or removed since would otherwise splice another file's bytes into this one.
    path: String,
}

#[async_trait]
impl ranged::Renew for Renewal {
    async fn url(&self) -> Result<(String, HeaderMap)> {
        let audio = self.client.link(&self.id, self.tier).await?.audio;
        if stored(&audio) != self.path {
            anyhow::bail!(
                "musicat now serves another file for {} at {}, not splicing it into this one",
                self.id,
                self.tier
            );
        }
        Ok((audio, HeaderMap::new()))
    }
}

/// Every tier Musicat serves, and so caches a copy under.
const TIERS: [&str; 5] = [UPLOAD, "veryhigh", "high", "normal", "low"];

/// The tier the media function knows a level by, after it is moved onto one Musicat serves.
fn tier(quality: Quality) -> &'static str {
    match quality.within(QUALITIES) {
        Quality::Low => "low",
        Quality::Normal => "normal",
        Quality::High => "high",
        Quality::VeryHigh => "veryhigh",
        Quality::Original | Quality::Lossless | Quality::HiRes => UPLOAD,
    }
}

/// The tier a kept copy names, when it is one Musicat serves.
fn named(tier: &str) -> Option<&'static str> {
    TIERS.into_iter().find(|known| *known == tier)
}

/// A signed address without its query, which names the file in storage and not the signature.
fn stored(address: &str) -> &str {
    address.split('?').next().unwrap_or(address)
}

/// What the row says the upload is encoded as.
fn encoding(row: &Row) -> Option<Encoding> {
    let depth = row.bit_depth.map_or(16, |depth| depth as u8);
    let kbps = row.bitrate.map_or(0, |kbps| kbps as u32);
    let lossless = row.lossless.unwrap_or(false);
    Some(match row.format.as_deref()?.to_ascii_lowercase().as_str() {
        "flac" => Encoding::Flac {
            depth,
            rate: row.sample_rate.map_or(44_100, |rate| rate as u32),
        },
        "wav" => Encoding::Pcm { depth },
        "mp3" => Encoding::Mp3 { kbps },
        "m4a" | "aac" if lossless => Encoding::Alac { depth },
        "m4a" | "aac" => Encoding::Aac { kbps },
        "ogg" => Encoding::Vorbis { kbps },
        "opus" => Encoding::Opus { kbps },
        _ => Encoding::Other,
    })
}

#[async_trait]
impl Fetch for Musicat {
    type Loaded = Loaded;

    fn name(&self) -> &'static str {
        "musicat"
    }

    fn shelf(&self) -> Option<&Shelf> {
        self.shelf.as_ref()
    }

    /// A kept copy plays offline at the level it was kept at, with no server asked first.
    fn variant(&self, ask: Ask) -> Option<String> {
        self.shelf.as_ref().map(|_| tier(ask.quality).to_owned())
    }

    /// A removed download stays in the cache at the tier it was downloaded at.
    fn variants(&self) -> Vec<String> {
        TIERS.iter().map(|tier| (*tier).to_owned()).collect()
    }

    fn kept_variant(&self, facts: &[u8]) -> Option<String> {
        serde_json::from_slice::<Facts>(facts).ok()?.tier
    }

    /// Plays a kept copy at the level asked when there is one. Otherwise asks for the signed
    /// address and the row at the same time, then opens the file, keeping it as it arrives. An
    /// MP4 file whose index sits at its end fetches that index by a range request before the
    /// rest arrives. A download of a file the media function no longer serves is fetched again
    /// at its own tier and kept as the download, and plays from the older file when the network
    /// cannot be reached.
    async fn load(&self, track: &TrackId, ask: Ask) -> Result<Loaded> {
        let id = track.require_provider()?;
        // only a song still downloaded is renewed; one removed since is owed nothing
        let downloaded = self
            .shelf
            .as_ref()
            .is_some_and(|shelf| shelf.holds(id) && !shelf.demoting(id));
        let renewing = {
            let mut replaced = self.replaced.lock().unwrap_or_else(PoisonError::into_inner);
            match downloaded {
                true => replaced.get(id).copied(),
                false => {
                    replaced.remove(id);
                    None
                }
            }
        };
        let Some(tier) = renewing else {
            let tier = tier(ask.quality);
            if let Some(loaded) = self.recall(id, tier).await {
                return Ok(loaded);
            }
            // an engine started offline never reaches the network, even for a copy that broke
            if !self.online {
                anyhow::bail!("the kept copy of {id} does not open, and playback is offline");
            }
            return self.fetch(id, tier, false).await;
        };
        match self.fetch(id, tier, true).await {
            Ok(loaded) => Ok(loaded),
            Err(error) => match self.recall(id, tier).await {
                Some(loaded) => Ok(loaded),
                None => Err(error),
            },
        }
    }

    fn length(&self, loaded: &Loaded) -> Option<Duration> {
        loaded.duration
    }

    fn encoding(&self, loaded: &Loaded) -> Option<Encoding> {
        loaded.encoding
    }

    fn gated(&self, error: &anyhow::Error) -> bool {
        error.downcast_ref::<music::SignInFailure>().is_some()
    }

    async fn downloaded(&self, loaded: &Loaded) {
        loaded.stream.finished().await;
    }

    fn progress(&self, loaded: &Loaded) -> Option<f32> {
        let total = loaded.stream.total().filter(|total| *total > 0)?;
        Some(loaded.stream.arrived() as f32 / total as f32)
    }

    /// Opens a decoder over a stream whose metadata was prepared on the cancellable load task,
    /// and places it at `at`.
    fn open(&self, track: &TrackId, loaded: &Loaded, at: Duration) -> Option<Decoded> {
        let id = track.provider()?;
        let total = loaded.stream.total();
        let mut builder = rodio::Decoder::builder()
            .with_symphonia_decoder::<Aac>()
            .with_data(Media::new(loaded.prepared.reader(&loaded.stream)));
        if let Some(total) = total {
            builder = builder.with_byte_len(total);
        }
        let mut decoder = match builder
            .with_seekable(loaded.prepared.seekable(total, &loaded.stream))
            .build()
        {
            Ok(decoder) => decoder,
            Err(error) => {
                log::warn!("playback: cannot decode the musicat track {id}: {error}");
                return None;
            }
        };
        if !at.is_zero()
            && let Err(error) = rodio::Source::try_seek(&mut decoder, at)
        {
            log::warn!(
                "playback: cannot start the musicat track {id} at {}s: {error}",
                at.as_secs()
            );
        }
        Some(Decoded::new(decoder))
    }

    /// Opens the track at `at`, from a download started near `at` when the main one is far from
    /// it and the file allows that. Otherwise the decoder waits for the main download to get
    /// there, as [`open`](Fetch::open) does.
    fn open_near(
        &self,
        track: &TrackId,
        loaded: &Loaded,
        at: Duration,
    ) -> Option<(Decoded, Duration)> {
        let id = track.provider()?;
        let file = loaded.file.as_ref().zip(loaded.duration);
        let entered = file.and_then(|(file, length)| {
            file.enter(&loaded.stream, length, at, |reader| {
                ranged::forward("musicat", id, Input::spliced(reader))
            })
        });
        entered
            .map(|(decoder, start)| (Decoded::new(decoder), start))
            .or_else(|| self.open(track, loaded, at).map(|source| (source, at)))
    }

    /// A decoder opened before its track finished arriving may only read forward, so every seek
    /// starts a fresh one that can seek freely once the download has ended.
    fn reopen_to_seek(&self) -> bool {
        true
    }
}
