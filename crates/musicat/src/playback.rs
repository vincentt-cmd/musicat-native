//! Playback for Musicat: what [`engine`] needs that is Musicat's own.
//!
//! A track plays from the upload itself or from an Opus copy of it, at the level the listener
//! chose. The media function signs an address for the file in storage once it has checked the
//! account may see the track, and the stream takes the bytes as they come. A signed address stops
//! working after six hours, so a seek that has to start a second download asks for a fresh one
//! when the address it holds is refused, and refuses one that names another file.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use async_trait::async_trait;
use engine::{self, Fetch};
use music::vault::Recording;
use music::{Ask, Encoding, Offer, PlaybackFactory, Quality, TrackId};
use reqwest::header::HeaderMap;
use sound::aac::Aac;
use sound::decode::{Decoded, Media};
use sound::mp4::{Input, Prepared, Remote};
use sound::ranged::{self, Address, Reach};
use sound::stream::{Plain, Stream};

use crate::client::{MusicatClient, Row, lost};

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

/// Starts the playback engine for a signed-in session.
pub fn factory(client: MusicatClient) -> Arc<dyn PlaybackFactory> {
    engine::factory(move |_| Musicat {
        client: client.clone(),
        media: ranged::media("musicat", || client.http().clone()),
    })
}

struct Musicat {
    client: MusicatClient,
    /// What the file is fetched with, which gives up on a stalled request sooner than the api
    /// client and sends storage no token, since the address is signed.
    media: reqwest::Client,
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

    /// Asks for the signed address and the row at the same time, then opens the file. An MP4
    /// file whose index sits at its end fetches that index by a range request before the rest
    /// arrives.
    async fn load(&self, track: &TrackId, ask: Ask) -> Result<Loaded> {
        let id = track.require_provider()?;
        let tier = tier(ask.quality);
        let asked = Instant::now();
        let (link, row) = tokio::join!(self.client.link(id, tier), self.client.row(id));
        let linked = asked.elapsed();
        let link = link?;
        let row = row
            .inspect_err(|error| log::warn!("playback: no musicat row for {id}: {error:#}"))
            .ok();
        // the upload is described by its row, an Opus copy by what the media function served
        let served = match link.original {
            true => None,
            false => Some(Encoding::Opus {
                kbps: link.kbps.unwrap_or(0),
            }),
        };
        let response = self.media.get(&link.audio).send().await.map_err(lost)?;
        let status = response.status();
        if !status.is_success() {
            anyhow::bail!("musicat storage answered {status} for {id}");
        }
        let answered = asked.elapsed();
        let total = response.content_length();
        let remote = Remote::new(&response);
        let seekable = ranged::ranges(&response);

        let mut stream = Stream::pulling(Recording::through(response), total, Plain)
            .primed()
            .await?;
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
            match link.kbps.filter(|_| !link.original) {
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
            duration: row.as_ref().and_then(Row::length),
            encoding: served.or_else(|| row.as_ref().and_then(encoding)),
        })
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
