//! Musicat's own radio: a station grown from one upload, out of the uploads the account may see.
//!
//! This is a first heuristic, kept replaceable. [`station`] ranks the catalogue from what the
//! listing says of each track and from the listener's likes and plays, and the [`Radio`] wiring
//! around it only reads those and pages the answer, so the scorer of the recommendation research
//! (`docs/research/recommendations.md`) can take its place without touching the wiring. Nothing
//! here is random or reads the clock: one seed over the same catalogue and signals always plays
//! the same station. Sonora has no setting that leaves explicit songs out, so none are.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result};
use async_trait::async_trait;
use music::features::Radio;
use music::{MusicApi as _, Track};
use reqwest::Method;
use serde::Deserialize;

use crate::client::{MusicatClient, Refused};

/// How many tracks one stretch of a station holds.
const STRETCH: usize = 25;
/// The most tracks one station deals out before it ends.
const STATION_LENGTH: usize = 250;
/// No more than [`ARTIST_CAP`] tracks of one artist in any [`ARTIST_WINDOW`] in a row, while a
/// track of another artist is left to play.
const ARTIST_WINDOW: usize = 5;
const ARTIST_CAP: usize = 2;
/// How many of the listener's latest played tracks count as heard just now.
const RECENT_PLAYS: usize = 10;
/// How many tracks the listener must have played before the latest ones are held back. A
/// listener who played only a few has nothing to vary away from.
const RECENT_FLOOR: usize = 40;
/// From how many plays a track counts as heard a lot.
const HEAVY_PLAYS: u64 = 25;
/// How long likes, plays and genres are reused before they are read again. A station asks for
/// its stretches minutes apart, and a blended radio asks for several at once.
const SIGNALS_AGE: Duration = Duration::from_secs(300);
/// How many rows one request for play counts asks for.
const PAGE: usize = 1000;

/// What each likeness between the seed and a track adds to the track's score.
const SAME_ARTIST: i64 = 40;
const SAME_ALBUM: i64 = 30;
const SAME_ALBUM_ARTIST: i64 = 20;
const SAME_GENRE: i64 = 25;
const SAME_YEAR: i64 = 15;
const NEAR_YEAR: i64 = 10;
const CLOSE_YEAR: i64 = 5;
const NEAR_LENGTH: i64 = 6;
const CLOSE_LENGTH: i64 = 3;
/// What the listener's own listening adds to a track's score, or takes from it.
const LIKED: i64 = 20;
const PLAYED: i64 = 4;
const PLAYED_EXTRA: u64 = 8;
const JUST_HEARD: i64 = -15;
const HEARD_A_LOT: i64 = -8;

/// Musicat's [`Radio`]: the catalogue and the listener's signals read through the client and
/// ranked by [`station`].
pub(crate) struct MusicatRadio {
    client: MusicatClient,
    /// The last signals read, and when.
    known: Mutex<Option<(Instant, Arc<Known>)>>,
}

/// What the radio reads besides the listing.
struct Known {
    signals: Signals,
    /// The genre of every track that has one, by track id.
    genres: HashMap<String, String>,
}

/// What the listener's own listening says about tracks, by Musicat track id.
#[derive(Clone, Debug, Default)]
pub(crate) struct Signals {
    liked: HashSet<String>,
    played: HashMap<String, Played>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Played {
    plays: u64,
    /// Among the listener's [`RECENT_PLAYS`] latest played tracks.
    recent: bool,
}

/// One row of Musicat's `my_play_stats`.
#[derive(Deserialize)]
struct Stat {
    track_id: String,
    #[serde(default)]
    plays: u64,
    #[serde(default)]
    last_played: Option<String>,
}

#[derive(Deserialize)]
struct Genre {
    id: String,
    #[serde(default)]
    genre: Option<String>,
}

impl MusicatRadio {
    pub(crate) fn new(client: MusicatClient) -> Self {
        Self {
            client,
            known: Mutex::new(None),
        }
    }

    /// The likes, plays and genres, reused for [`SIGNALS_AGE`]. One that cannot be read is left
    /// out, so the radio still plays from the listing alone.
    async fn known(&self) -> Arc<Known> {
        let kept = self
            .known
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some((read, known)) = kept
            && read.elapsed() < SIGNALS_AGE
        {
            return known;
        }
        let (liked, plays, genres) = tokio::join!(
            self.client.saved_tracks(),
            self.client.play_stats(),
            self.client.genres()
        );
        let liked = liked.unwrap_or_else(|error| {
            log::warn!("musicat: the radio goes without likes: {error:#}");
            Vec::new()
        });
        let plays = plays.unwrap_or_else(|error| {
            log::warn!("musicat: the radio goes without play counts: {error:#}");
            Vec::new()
        });
        let genres = genres.unwrap_or_else(|error| {
            log::warn!("musicat: the radio goes without genres: {error:#}");
            HashMap::new()
        });
        let liked = liked
            .into_iter()
            .filter_map(|track| track.provider_id().map(str::to_owned));
        let known = Arc::new(Known {
            signals: Signals::new(liked, &plays),
            genres,
        });
        *self.known.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((Instant::now(), known.clone()));
        known
    }
}

#[async_trait]
impl Radio for MusicatRadio {
    /// The station [`station`] ranks for `track_id`, a stretch at a time. The continuation is
    /// how far into the station the next stretch starts.
    async fn track_radio(
        &self,
        track_id: &str,
        from: Option<&str>,
    ) -> Result<(Vec<Track>, Option<String>)> {
        let (catalogue, known) = tokio::join!(self.client.all_tracks(), self.known());
        let mut catalogue = catalogue.context("cannot load the musicat tracks for a radio")?;
        for track in &mut catalogue {
            if let Some(genre) = track.provider_id().and_then(|id| known.genres.get(id)) {
                track.genres = vec![genre.clone()];
            }
        }
        let seed = match catalogue.iter().find(|track| track.has_id(track_id)) {
            Some(seed) => seed.clone(),
            None => self.client.track(track_id).await?,
        };
        let order = station(&seed, &catalogue, &known.signals);
        let (range, next) = stretch(order.len(), from);
        let tracks = order[range]
            .iter()
            .map(|&at| catalogue[at].clone())
            .collect();
        Ok((tracks, next))
    }
}

impl MusicatClient {
    /// The listener's own play count and last play of every track they played, as Unix seconds,
    /// through Musicat's `my_play_stats`. A project without it answers none.
    async fn play_stats(&self) -> Result<Vec<(String, u64, Option<i64>)>> {
        let mut stats: Vec<Stat> = Vec::new();
        loop {
            let query = [
                ("order", "track_id.asc".to_owned()),
                ("offset", stats.len().to_string()),
                ("limit", PAGE.to_string()),
            ];
            let called = self
                .send(
                    Method::POST,
                    "rpc/my_play_stats",
                    &query,
                    Some(serde_json::json!({})),
                    None,
                )
                .await;
            let page: Vec<Stat> = match called {
                Ok(response) => response
                    .json()
                    .await
                    .context("cannot read the musicat play counts")?,
                Err(error) if Refused::of(&error).is_some_and(Refused::missing) => {
                    return Ok(Vec::new());
                }
                Err(error) => return Err(error.context("cannot load the musicat play counts")),
            };
            let last = page.len() < PAGE;
            stats.extend(page);
            if last {
                break;
            }
        }
        Ok(stats
            .into_iter()
            .map(|stat| {
                let last = music::iso_8601_to_epoch(stat.last_played.as_deref());
                (stat.track_id, stat.plays, last)
            })
            .collect())
    }

    /// The genre of every track the account may see that has one, by track id.
    async fn genres(&self) -> Result<HashMap<String, String>> {
        let rows: Vec<Genre> = self
            .every(
                "tracks",
                &[
                    ("select", "id,genre".to_owned()),
                    ("genre", "not.is.null".to_owned()),
                    ("order", "id.asc".to_owned()),
                ],
            )
            .await
            .context("cannot load the musicat genres")?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                let genre = row.genre?.trim().to_owned();
                (!genre.is_empty()).then_some((row.id, genre))
            })
            .collect())
    }
}

impl Signals {
    /// The signals of the tracks `liked` names and of `plays`, each a track id with its play
    /// count and its last play in Unix seconds.
    pub(crate) fn new(
        liked: impl IntoIterator<Item = String>,
        plays: &[(String, u64, Option<i64>)],
    ) -> Self {
        let mut latest: Vec<(i64, &str)> = plays
            .iter()
            .filter_map(|(id, _, last)| Some(((*last)?, id.as_str())))
            .collect();
        latest.sort_unstable_by(|a, b| b.cmp(a));
        let recent: HashSet<&str> = match plays.len() > RECENT_FLOOR {
            true => latest
                .iter()
                .take(RECENT_PLAYS)
                .map(|(_, id)| *id)
                .collect(),
            false => HashSet::new(),
        };
        let played = plays
            .iter()
            .map(|(id, plays, _)| {
                let recent = recent.contains(id.as_str());
                (
                    id.clone(),
                    Played {
                        plays: *plays,
                        recent,
                    },
                )
            })
            .collect();
        Self {
            liked: liked.into_iter().collect(),
            played,
        }
    }
}

/// The station grown from `seed`, as places in `catalogue`, best first and at most
/// [`STATION_LENGTH`] long. It leaves out the seed, any other upload of the same song, every
/// track that does not play and every repeat, and spreads artists out as [`spread`] does. Ties
/// are broken by a hash of the seed's and the track's ids, so the order depends on nothing but
/// what it is handed, not even the order of `catalogue`.
pub(crate) fn station(seed: &Track, catalogue: &[Track], signals: &Signals) -> Vec<usize> {
    let seed_id = seed.provider_id().unwrap_or_default();
    let mut ranked: Vec<(Reverse<i64>, u64, &str, usize)> = catalogue
        .iter()
        .enumerate()
        .filter(|(_, track)| track.playable)
        .filter_map(|(at, track)| {
            let id = track.provider_id().filter(|id| *id != seed_id)?;
            Some((
                Reverse(score(seed, track, signals)),
                tie(seed_id, id),
                id,
                at,
            ))
        })
        .collect();
    ranked.sort_unstable();
    let mut seen = HashSet::from([song_key(seed)]);
    let candidates = ranked
        .into_iter()
        .map(|(.., at)| at)
        .filter(|&at| seen.insert(song_key(&catalogue[at])))
        .collect();
    spread(candidates, catalogue)
}

/// How well `track` follows `seed`, from what the listing says of both and from what the
/// listener did.
fn score(seed: &Track, track: &Track, signals: &Signals) -> i64 {
    let mut score = 0;
    let artist = artist_key(seed);
    if !artist.is_empty() && artist == artist_key(track) {
        score += SAME_ARTIST;
    }
    let album_artist = seed.album_artist.trim().to_lowercase();
    if !album_artist.is_empty() && album_artist == track.album_artist.trim().to_lowercase() {
        score += SAME_ALBUM_ARTIST;
    }
    if !seed.album.trim().is_empty() && seed.album_id.is_some() && seed.album_id == track.album_id {
        score += SAME_ALBUM;
    }
    if shares_genre(seed, track) {
        score += SAME_GENRE;
    }
    if let (Some(a), Some(b)) = (seed.release_date, track.release_date) {
        score += match a.year().abs_diff(b.year()) {
            0 => SAME_YEAR,
            1..=2 => NEAR_YEAR,
            3..=5 => CLOSE_YEAR,
            _ => 0,
        };
    }
    if !seed.duration.is_zero() && !track.duration.is_zero() {
        score += match seed.duration.abs_diff(track.duration).as_secs() {
            0..=30 => NEAR_LENGTH,
            31..=90 => CLOSE_LENGTH,
            _ => 0,
        };
    }
    let id = track.provider_id().unwrap_or_default();
    if signals.liked.contains(id) {
        score += LIKED;
    }
    if let Some(played) = signals.played.get(id) {
        if played.plays > 0 {
            score += PLAYED + played.plays.min(PLAYED_EXTRA) as i64;
        }
        if played.recent {
            score += JUST_HEARD;
        }
        if played.plays >= HEAVY_PLAYS {
            score += HEARD_A_LOT;
        }
    }
    score
}

/// Puts the `ranked` places in order so that no more than [`ARTIST_CAP`] tracks of one artist
/// fall in any [`ARTIST_WINDOW`] in a row, taking for each place the best track that fits it.
/// Once only tracks that do not fit are left, the best of them goes next anyway, so a catalogue
/// of few artists still plays on.
fn spread(ranked: Vec<usize>, catalogue: &[Track]) -> Vec<usize> {
    let mut left: Vec<(usize, String)> = ranked
        .into_iter()
        .map(|at| (at, artist_key(&catalogue[at])))
        .collect();
    let mut dealt: Vec<usize> = Vec::new();
    let mut artists: Vec<String> = Vec::new();
    while !left.is_empty() && dealt.len() < STATION_LENGTH {
        let window = &artists[artists.len().saturating_sub(ARTIST_WINDOW - 1)..];
        let fits = |artist: &str| {
            artist.is_empty()
                || window
                    .iter()
                    .filter(|other| other.as_str() == artist)
                    .count()
                    < ARTIST_CAP
        };
        let pick = left
            .iter()
            .position(|(_, artist)| fits(artist.as_str()))
            .unwrap_or(0);
        let (at, artist) = left.remove(pick);
        dealt.push(at);
        artists.push(artist);
    }
    dealt
}

/// Which stretch of a station `len` tracks long the continuation `from` asks for, and the
/// continuation after it, `None` once the station is dealt out. No continuation, or one this
/// did not write, starts from the top.
fn stretch(len: usize, from: Option<&str>) -> (Range<usize>, Option<String>) {
    let start = from
        .and_then(|from| from.parse::<usize>().ok())
        .unwrap_or(0)
        .min(len);
    let end = (start + STRETCH).min(len);
    (start..end, (end < len).then(|| end.to_string()))
}

/// Whether the seed and the track share a genre.
fn shares_genre(seed: &Track, track: &Track) -> bool {
    seed.genres.iter().any(|genre| {
        let genre = genre.trim();
        !genre.is_empty()
            && track
                .genres
                .iter()
                .any(|other| other.trim().eq_ignore_ascii_case(genre))
    })
}

/// The track's artist as it is compared.
fn artist_key(track: &Track) -> String {
    track.artists.trim().to_lowercase()
}

/// What makes two uploads the same song: their title and artist, or the id of one without a
/// title.
fn song_key(track: &Track) -> String {
    let name = track.name.trim().to_lowercase();
    match name.is_empty() {
        true => format!("\u{1f}{}", track.provider_id().unwrap_or_default()),
        false => format!("{name}\u{1f}{}", artist_key(track)),
    }
}

/// A hash of the seed's and the track's ids that is the same on every run and build (FNV-1a),
/// so ties fall the same way each time but differently for each seed.
fn tie(seed: &str, track: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in seed.bytes().chain([0x1f]).chain(track.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use music::{ItemId, ReleaseDate, TrackId};

    use super::*;

    fn song(id: &str, artist: &str, album: &str) -> Track {
        Track {
            id: Some(TrackId::Provider(id.to_owned())),
            name: format!("Song {id}"),
            playable: true,
            artists: artist.into(),
            album_artist: artist.into(),
            album: album.into(),
            album_id: Some(ItemId::provider(format!("{artist}/{album}"))),
            duration: Duration::from_secs(200),
            release_date: ReleaseDate::from_parts(2020, 0, 0),
            ..Track::default()
        }
    }

    /// Eight artists with five songs each, two albums apiece.
    fn catalogue() -> Vec<Track> {
        (0..40)
            .map(|n| {
                let artist = format!("Artist {}", n % 8);
                song(&format!("t{n:02}"), &artist, &format!("Album {}", n % 2))
            })
            .collect()
    }

    fn ids(order: &[usize], catalogue: &[Track]) -> Vec<String> {
        order
            .iter()
            .map(|&at| catalogue[at].provider_id().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn a_station_is_the_same_for_the_same_seed_and_catalogue() {
        let catalogue = catalogue();
        let seed = catalogue[0].clone();
        let signals = Signals::default();
        let first = ids(&station(&seed, &catalogue, &signals), &catalogue);
        assert_eq!(
            first,
            ids(&station(&seed, &catalogue, &signals), &catalogue)
        );
        let reversed: Vec<Track> = catalogue.iter().rev().cloned().collect();
        assert_eq!(first, ids(&station(&seed, &reversed, &signals), &reversed));
        assert_eq!(
            &*catalogue[station(&seed, &catalogue, &signals)[0]].artists,
            "Artist 0"
        );
    }

    #[test]
    fn a_station_leaves_out_its_seed_and_other_uploads_of_it() {
        let mut catalogue = catalogue();
        let seed = catalogue[0].clone();
        catalogue.push(Track {
            id: Some(TrackId::Provider("again".to_owned())),
            ..seed.clone()
        });
        let order = ids(&station(&seed, &catalogue, &Signals::default()), &catalogue);
        assert!(!order.iter().any(|id| id == "t00" || id == "again"));
        assert_eq!(order.len(), 39);
    }

    #[test]
    fn no_track_comes_twice_across_stretches() {
        let catalogue = catalogue();
        let order = station(&catalogue[3], &catalogue, &Signals::default());
        let mut dealt = Vec::new();
        let mut from: Option<String> = None;
        loop {
            let (range, next) = stretch(order.len(), from.as_deref());
            dealt.extend(ids(&order[range], &catalogue));
            match next {
                Some(next) => from = Some(next),
                None => break,
            }
        }
        let unique: HashSet<&String> = dealt.iter().collect();
        assert_eq!(dealt.len(), 39);
        assert_eq!(unique.len(), dealt.len());
    }

    #[test]
    fn no_artist_plays_more_than_twice_in_five() {
        let catalogue = catalogue();
        let order = station(&catalogue[0], &catalogue, &Signals::default());
        let artists: Vec<&str> = order[..STRETCH]
            .iter()
            .map(|&at| &*catalogue[at].artists)
            .collect();
        for window in artists.windows(ARTIST_WINDOW) {
            for artist in window {
                let count = window.iter().filter(|other| *other == artist).count();
                assert!(count <= ARTIST_CAP, "{window:?}");
            }
        }
    }

    #[test]
    fn one_artist_still_plays_every_song() {
        let catalogue: Vec<Track> = (0..6)
            .map(|n| song(&format!("s{n}"), "Solo", "Only"))
            .collect();
        let order = station(&catalogue[0], &catalogue, &Signals::default());
        assert_eq!(order.len(), 5);
    }

    #[test]
    fn liked_and_played_songs_come_first() {
        let catalogue = vec![
            song("seed", "Seed", "S"),
            song("plain", "A", "A"),
            song("played", "B", "B"),
            song("liked", "C", "C"),
        ];
        let plays = [("played".to_owned(), 5, Some(1_000))];
        let signals = Signals::new(["liked".to_owned()], &plays);
        let order = ids(&station(&catalogue[0], &catalogue, &signals), &catalogue);
        assert_eq!(order, ["liked", "played", "plain"]);
    }

    #[test]
    fn a_song_heard_just_now_waits() {
        let catalogue = vec![
            song("seed", "Seed", "S"),
            song("earlier", "A", "A"),
            song("now", "B", "B"),
        ];
        let mut plays: Vec<(String, u64, Option<i64>)> = (0..RECENT_FLOOR as i64)
            .map(|n| (format!("other{n}"), 1, Some(n)))
            .collect();
        plays.push(("earlier".to_owned(), 3, Some(-1)));
        plays.push(("now".to_owned(), 3, Some(10_000)));
        let signals = Signals::new(Vec::<String>::new(), &plays);
        let order = ids(&station(&catalogue[0], &catalogue, &signals), &catalogue);
        assert_eq!(order, ["earlier", "now"]);
    }

    #[test]
    fn stretches_end_with_no_continuation() {
        assert_eq!(stretch(60, None), (0..25, Some("25".to_owned())));
        assert_eq!(stretch(60, Some("25")), (25..50, Some("50".to_owned())));
        assert_eq!(stretch(60, Some("50")), (50..60, None));
        assert_eq!(stretch(25, None), (0..25, None));
        assert_eq!(stretch(10, Some("40")), (10..10, None));
    }

    #[test]
    fn an_empty_catalogue_is_an_empty_station() {
        let seed = song("seed", "Seed", "S");
        let order = station(&seed, &[], &Signals::default());
        assert!(order.is_empty());
        assert_eq!(stretch(order.len(), None), (0..0, None));
    }
}
