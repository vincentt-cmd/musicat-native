//! What the account keeps on Musicat: its likes and its playlists.
//!
//! Likes are rows of `likes`, and a playlist is a row of `playlists` with its uploads in
//! `playlist_tracks`, in `position` order. These are the rows Musicat's own apps read and write,
//! and row-level security decides who may read or change them. A project with Musicat's playlist
//! update also keeps songs of other services in `playlist_external_tracks`, sharing the
//! `position` numbering of the uploads. Each is the service's own id in `external_tracks` with
//! the text the account that added it saw. A YouTube song is listed as an outside song by its
//! exact video id, so it plays through the YouTube Music guest engine and can be added, moved and
//! removed here. A song of any other service stays a row that does not play.

use std::sync::atomic::Ordering;

use anyhow::{Context as _, Result};
use async_trait::async_trait;
use music::features::{OutsideInPlaylists, PlaylistAhead, PlaylistOrder};
use music::{ItemId, Playlist, PlaylistDetail, Track, TrackId};
use reqwest::Method;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::client::{MusicatClient, Refused, Row};

/// How many rows one listing request asks for, the page Musicat Desktop reads by.
const PAGE: usize = 1000;
/// The columns a playlist is listed with.
const PLAYLIST: &str = "id,name,owner_id,shared,collaborative";
/// The longest name Musicat's apps give a playlist.
const NAME_LENGTH: usize = 100;
/// The columns of a song of another service, as the account that added it saw it.
const EXTERNAL: &str = "external_track_id,position,added_at,title,artists,artist_list,album,\
                        duration_ms,cover_url,explicit,external_tracks(provider,provider_id)";
/// The outside service whose songs a playlist can hold and play, by the name both Musicat's
/// `external_tracks.provider` and the app's YouTube Music provider give it.
const YOUTUBE: &str = "youtube";
/// The longest text Musicat keeps for a title, an artist line or an album of an outside song.
const TEXT_LENGTH: usize = 300;
/// The most credited artists a playlist keeps of a song of another service, as the project allows.
const ARTISTS: usize = 20;
/// The longest song Musicat keeps a duration for, a day in milliseconds.
const LONGEST_MS: u128 = 86_400_000;

#[derive(Deserialize)]
struct Liked {
    created_at: String,
    /// `None` for a like on a track the account may no longer see.
    tracks: Option<Row>,
}

#[derive(Deserialize)]
struct PlaylistRow {
    id: String,
    name: String,
    owner_id: String,
    #[serde(default)]
    shared: bool,
    #[serde(default)]
    collaborative: bool,
    #[serde(default)]
    playlist_tracks: Vec<Count>,
    #[serde(default)]
    playlist_external_tracks: Vec<Count>,
}

#[derive(Deserialize)]
struct Count {
    count: u32,
}

/// One upload in a playlist.
#[derive(Deserialize)]
struct Entry {
    track_id: String,
    position: i64,
    added_at: String,
    /// `None` for an upload made private since it was added.
    tracks: Option<Row>,
}

/// One song of another service in a playlist.
#[derive(Deserialize)]
struct External {
    /// The song's row in `external_tracks`, which a reorder names it by.
    #[serde(default)]
    external_track_id: Option<String>,
    /// The service and its own id for the song. `None` where the project hides the row.
    #[serde(default)]
    external_tracks: Option<Identity>,
    position: i64,
    added_at: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    artists: String,
    /// Each credited artist apart, by name, as the account that added the song saw them.
    #[serde(default)]
    artist_list: Option<Vec<Listed>>,
    #[serde(default)]
    album: Option<String>,
    #[serde(default)]
    duration_ms: Option<u64>,
    #[serde(default)]
    cover_url: Option<String>,
    #[serde(default)]
    explicit: bool,
}

/// One artist of an outside song as a playlist keeps it: the name, and the service's own id
/// for the artist when the song was saved with one. A credit saved without an id stays
/// provisional, a page of the name alone, rather than joining every artist of that name.
#[derive(Deserialize)]
struct Listed {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: String,
}

/// Which service an outside song belongs to, and that service's own id for it.
#[derive(Deserialize)]
struct Identity {
    provider: String,
    provider_id: String,
}

impl Identity {
    /// The app's id for the song: an outside song of the service, by its exact id. Only a
    /// YouTube video id of the form Musicat checks is read as one.
    fn track_id(&self) -> Option<TrackId> {
        (self.provider == YOUTUBE && video_id(&self.provider_id))
            .then(|| TrackId::outside(YOUTUBE, &self.provider_id))
    }
}

#[derive(Deserialize)]
struct Identified {
    id: String,
}

/// One row of a playlist, an upload or a song of another service, in the playlist's order.
struct Item {
    position: i64,
    /// Whether it is a song of another service, which comes after an upload of the same place.
    external: bool,
    added_at: String,
    /// What a reorder names it by: the upload's id or the `external_tracks` row.
    key: Option<Key>,
    track: Track,
}

/// What `reorder_playlist_items` names one row by.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Key {
    Upload(String),
    External(String),
}

impl Key {
    fn json(&self) -> serde_json::Value {
        match self {
            Self::Upload(id) => serde_json::json!({ "kind": "upload", "id": id }),
            Self::External(id) => serde_json::json!({ "kind": "external", "id": id }),
        }
    }
}

#[derive(Deserialize)]
struct Placed {
    position: i64,
}

/// How a read made ahead of a press is held back: to at most `most` rows, every one asked for
/// with `token`, the access token held as the read started, so the read fails rather than
/// renews the sign-in.
#[derive(Clone, Copy)]
struct Bound<'a> {
    most: usize,
    token: &'a str,
}

impl Bound<'_> {
    /// The bound left once `taken` rows are read, at most `most` of them.
    fn less(self, taken: usize) -> Self {
        Self {
            most: self.most - taken,
            ..self
        }
    }
}

impl MusicatClient {
    /// Reads every row a query answers, a page at a time.
    pub(crate) async fn every<T: DeserializeOwned>(
        &self,
        table: &str,
        query: &[(&str, String)],
    ) -> Result<Vec<T>> {
        Ok(self.within(table, query, None).await?.unwrap_or_default())
    }

    /// Reads every row a query answers, a page at a time, or with a `bound` `None` as soon as
    /// it answers more than the bound allows, asking for no more than one row past it.
    async fn within<T: DeserializeOwned>(
        &self,
        table: &str,
        query: &[(&str, String)],
        bound: Option<Bound<'_>>,
    ) -> Result<Option<Vec<T>>> {
        let mut rows: Vec<T> = Vec::new();
        loop {
            let limit = bound.map_or(PAGE, |bound| PAGE.min(bound.most + 1 - rows.len()));
            let mut paged = query.to_vec();
            paged.push(("offset", rows.len().to_string()));
            paged.push(("limit", limit.to_string()));
            let token = bound.map(|bound| bound.token);
            let page: Vec<T> = self.rows_as(table, &paged, token).await?;
            let last = page.len() < limit;
            rows.extend(page);
            if bound.is_some_and(|bound| rows.len() > bound.most) {
                return Ok(None);
            }
            if last {
                return Ok(Some(rows));
            }
        }
    }

    /// The tracks the account liked, newest like first, each dated by when it was liked. A
    /// liked track the account may no longer see is left out.
    pub(crate) async fn liked(&self) -> Result<Vec<Track>> {
        let rows: Vec<Liked> = self
            .every(
                "likes",
                &[
                    (
                        "select",
                        format!("track_id,created_at,tracks({})", self.columns().await),
                    ),
                    ("user_id", format!("eq.{}", self.user_id())),
                    ("order", "created_at.desc,track_id.asc".to_owned()),
                ],
            )
            .await
            .context("cannot load the musicat likes")?;
        Ok(rows
            .into_iter()
            .filter_map(|liked| {
                let mut track = self.track_of(&liked.tracks?);
                track.added_at = music::iso_8601_to_epoch(Some(&liked.created_at));
                Some(track)
            })
            .collect())
    }

    /// Likes or unlikes a track for the account. A track the account may not see is refused
    /// before anything is written, and liking one already liked changes nothing.
    pub(crate) async fn set_liked(&self, track_id: &str, liked: bool) -> Result<()> {
        upload_id(track_id)?;
        if !liked {
            let query = [
                ("user_id", format!("eq.{}", self.user_id())),
                ("track_id", format!("eq.{track_id}")),
            ];
            self.send(Method::DELETE, "likes", &query, None, None)
                .await
                .context("musicat did not remove the like")?;
            return Ok(());
        }
        self.row(track_id)
            .await
            .context("the track is not in this account's musicat library")?;
        self.send(
            Method::POST,
            "likes",
            &[("on_conflict", "user_id,track_id".to_owned())],
            Some(serde_json::json!({ "track_id": track_id })),
            Some("resolution=ignore-duplicates,return=minimal"),
        )
        .await
        .context("musicat did not keep the like")?;
        Ok(())
    }

    /// The playlists the account may open: its own, then the shared and collaborative ones of
    /// others, each group oldest first.
    pub(crate) async fn listed_playlists(&self) -> Result<Vec<Playlist>> {
        let list = |counted: &str| {
            let query = [
                ("select", format!("{PLAYLIST},{counted}")),
                ("order", "created_at.asc".to_owned()),
            ];
            async move { self.rows::<PlaylistRow>("playlists", &query).await }
        };
        let rows = match self.has_externals() {
            false => list("playlist_tracks(count)").await,
            true => match list("playlist_tracks(count),playlist_external_tracks(count)").await {
                // before the playlist update, the other services' songs are no relation of a
                // playlist
                Err(error) if Refused::of(&error).is_some_and(Refused::missing) => {
                    self.externals_missing().store(true, Ordering::Relaxed);
                    list("playlist_tracks(count)").await
                }
                answer => answer,
            },
        }
        .context("cannot load the musicat playlists")?;
        let label = self.label().await;
        let mut playlists: Vec<Playlist> = rows
            .into_iter()
            .map(|row| {
                let count = |counts: &[Count]| counts.first().map_or(0, |count| count.count);
                let tracks = count(&row.playlist_tracks) + count(&row.playlist_external_tracks);
                self.playlist_of(row, tracks, &label)
            })
            .collect();
        // a stable sort, so each group keeps the order it was listed in
        playlists.sort_by_key(|playlist| !playlist.owned);
        Ok(playlists)
    }

    fn playlist_of(&self, row: PlaylistRow, track_count: u32, label: &str) -> Playlist {
        let owned = row.owner_id == self.user_id();
        Playlist {
            id: ItemId::provider(row.id),
            name: row.name,
            // only the account's own name is known here
            owner: match owned {
                true => label.to_owned(),
                false => String::new(),
            },
            owner_id: row.owner_id,
            owned,
            collaborative: row.collaborative,
            public: row.shared,
            track_count,
            ..Playlist::default()
        }
    }

    /// The uploads of a playlist in order.
    async fn entries(&self, playlist_id: &str) -> Result<Vec<Entry>> {
        Ok(self
            .entries_within(playlist_id, None)
            .await?
            .unwrap_or_default())
    }

    /// The uploads of a playlist in order, or `None` when there are more than `bound` allows.
    async fn entries_within(
        &self,
        playlist_id: &str,
        bound: Option<Bound<'_>>,
    ) -> Result<Option<Vec<Entry>>> {
        let columns = self.columns_as(bound.map(|bound| bound.token)).await;
        self.within(
            "playlist_tracks",
            &[
                (
                    "select",
                    format!("track_id,position,added_at,tracks({columns})"),
                ),
                ("playlist_id", format!("eq.{playlist_id}")),
                ("order", "position.asc,track_id.asc".to_owned()),
            ],
            bound,
        )
        .await
    }

    /// The songs of other services in a playlist, in order, or none on a project without
    /// Musicat's playlist update.
    async fn externals(&self, playlist_id: &str) -> Result<Vec<External>> {
        Ok(self
            .externals_within(playlist_id, None)
            .await?
            .unwrap_or_default())
    }

    /// The songs of other services in a playlist, in order, or `None` when there are more than
    /// `bound` allows.
    async fn externals_within(
        &self,
        playlist_id: &str,
        bound: Option<Bound<'_>>,
    ) -> Result<Option<Vec<External>>> {
        if !self.has_externals() {
            return Ok(Some(Vec::new()));
        }
        let read = self
            .within(
                "playlist_external_tracks",
                &[
                    ("select", EXTERNAL.to_owned()),
                    ("playlist_id", format!("eq.{playlist_id}")),
                    ("order", "position.asc,external_track_id.asc".to_owned()),
                ],
                bound,
            )
            .await;
        match read {
            Err(error) if Refused::of(&error).is_some_and(Refused::missing) => {
                self.externals_missing().store(true, Ordering::Relaxed);
                Ok(Some(Vec::new()))
            }
            answer => answer,
        }
    }

    /// A playlist with its songs in order. An upload made private since it was added stays in
    /// the list as a row that does not play, for its owner to remove, and so does a song of
    /// another service.
    pub(crate) async fn opened_playlist(&self, playlist_id: &str) -> Result<PlaylistDetail> {
        self.playlist_within(playlist_id, None)
            .await?
            .with_context(|| format!("musicat answered no songs for playlist {playlist_id}"))
    }

    /// The playlist as [`Self::opened_playlist`] reads it, or `None` once it shows more songs,
    /// uploads and songs of other services together, than `bound` allows.
    async fn playlist_within(
        &self,
        playlist_id: &str,
        bound: Option<Bound<'_>>,
    ) -> Result<Option<PlaylistDetail>> {
        let head: Vec<PlaylistRow> = self
            .rows_as(
                "playlists",
                &[
                    ("select", PLAYLIST.to_owned()),
                    ("id", format!("eq.{playlist_id}")),
                ],
                bound.map(|bound| bound.token),
            )
            .await
            .context("cannot load the musicat playlist")?;
        // the query went through, so no row means the playlist is deleted or hidden from the
        // account, not out of reach
        let row = head
            .into_iter()
            .next()
            .ok_or(music::Gone)
            .with_context(|| format!("musicat has no playlist {playlist_id}"))?;
        let (entries, externals) = match bound {
            // the two collections are read side by side when nothing bounds them
            None => {
                let (entries, externals) = tokio::join!(
                    self.entries_within(playlist_id, None),
                    self.externals_within(playlist_id, None)
                );
                let entries = entries.context("cannot load the musicat playlist's tracks")?;
                let externals =
                    externals.context("cannot load the musicat playlist's other songs")?;
                (entries.unwrap_or_default(), externals.unwrap_or_default())
            }
            // a bounded read takes the other songs only within what the uploads left of it, so
            // the two together never ask for more than one row past the bound
            Some(bound) => {
                let Some(entries) = self
                    .entries_within(playlist_id, Some(bound))
                    .await
                    .context("cannot load the musicat playlist's tracks")?
                else {
                    return Ok(None);
                };
                let Some(externals) = self
                    .externals_within(playlist_id, Some(bound.less(entries.len())))
                    .await
                    .context("cannot load the musicat playlist's other songs")?
                else {
                    return Ok(None);
                };
                (entries, externals)
            }
        };
        let tracks: Vec<Track> = self
            .ordered(entries, externals)
            .into_iter()
            .map(|item| item.track)
            .collect();
        let label = self.label().await;
        let count = u32::try_from(tracks.len()).unwrap_or(u32::MAX);
        Ok(Some(PlaylistDetail {
            playlist: self.playlist_of(row, count, &label),
            tracks,
            continuation: None,
        }))
    }

    /// The rows of a playlist in its order. Uploads come first on a tie, as Musicat Desktop
    /// orders them. An upload made private since it was added keeps only its id, and a YouTube
    /// song plays by its exact video id.
    fn ordered(&self, entries: Vec<Entry>, externals: Vec<External>) -> Vec<Item> {
        let mut items: Vec<Item> = Vec::with_capacity(entries.len() + externals.len());
        for entry in entries {
            let mut track = match &entry.tracks {
                Some(row) => self.track_of(row),
                None => Track {
                    id: Some(TrackId::Provider(entry.track_id.clone())),
                    ..Track::default()
                },
            };
            track.added_at = music::iso_8601_to_epoch(Some(&entry.added_at));
            items.push(Item {
                position: entry.position,
                external: false,
                added_at: entry.added_at,
                key: Some(Key::Upload(entry.track_id)),
                track,
            });
        }
        items.extend(externals.into_iter().map(outside_item));
        in_order(items)
    }

    /// Makes a new, private playlist of the account and answers its id.
    pub(crate) async fn new_playlist(&self, name: &str) -> Result<String> {
        let name = named(name)?;
        let made: Vec<Identified> = self
            .send(
                Method::POST,
                "playlists",
                &[("select", "id".to_owned())],
                Some(serde_json::json!({ "name": name })),
                Some("return=representation"),
            )
            .await
            .context("musicat did not create the playlist")?
            .json()
            .await
            .context("cannot read the playlist musicat created")?;
        let made = made
            .into_iter()
            .next()
            .context("musicat created the playlist without an id")?;
        Ok(made.id)
    }

    /// Renames one of the account's own playlists.
    pub(crate) async fn name_playlist(&self, playlist_id: &str, name: &str) -> Result<()> {
        let name = named(name)?;
        let changed = self
            .owned(
                Method::PATCH,
                playlist_id,
                Some(serde_json::json!({ "name": name })),
            )
            .await
            .context("musicat did not rename the playlist")?;
        match changed {
            true => Ok(()),
            false => anyhow::bail!("only the owner can rename this musicat playlist"),
        }
    }

    /// Deletes one of the account's own playlists, and its songs with it.
    pub(crate) async fn drop_playlist(&self, playlist_id: &str) -> Result<()> {
        let deleted = self
            .owned(Method::DELETE, playlist_id, None)
            .await
            .context("musicat did not delete the playlist")?;
        match deleted {
            true => Ok(()),
            false => anyhow::bail!("only the owner can delete this musicat playlist"),
        }
    }

    /// Changes or deletes the playlist `playlist_id` if the account owns it, and says whether
    /// it did. A playlist of someone else matches no row, so nothing happens to it.
    async fn owned(
        &self,
        method: Method,
        playlist_id: &str,
        body: Option<serde_json::Value>,
    ) -> Result<bool> {
        let query = [
            ("id", format!("eq.{playlist_id}")),
            ("owner_id", format!("eq.{}", self.user_id())),
            ("select", "id".to_owned()),
        ];
        let touched: Vec<Identified> = self
            .send(
                method,
                "playlists",
                &query,
                body,
                Some("return=representation"),
            )
            .await?
            .json()
            .await
            .context("cannot read what musicat changed")?;
        Ok(!touched.is_empty())
    }

    /// Adds an upload to the end of a playlist. A track the account may not see is refused
    /// before anything is written, and one already in the playlist stays where it is, since a
    /// Musicat playlist holds a track once.
    pub(crate) async fn add_to_playlist(&self, playlist_id: &str, track_id: &str) -> Result<()> {
        upload_id(track_id)?;
        self.row(track_id)
            .await
            .context("the track is not in this account's musicat library")?;
        // one locked step on the database, where the project has the playlist update
        if self.has_item_call() {
            let body = serde_json::json!({
                "p_playlist": playlist_id,
                "p_item": { "kind": "upload", "id": track_id },
            });
            let called = self
                .send(Method::POST, "rpc/add_playlist_item", &[], Some(body), None)
                .await;
            match called {
                Ok(_) => return Ok(()),
                Err(error) if Refused::of(&error).is_some_and(Refused::missing) => {
                    self.item_call_missing().store(true, Ordering::Relaxed);
                }
                Err(error) => return Err(refused_add(error)),
            }
        }
        // before the update: after the last song, as Musicat's own app adds one
        let last: Vec<Placed> = self
            .rows(
                "playlist_tracks",
                &[
                    ("select", "position".to_owned()),
                    ("playlist_id", format!("eq.{playlist_id}")),
                    ("order", "position.desc".to_owned()),
                    ("limit", "1".to_owned()),
                ],
            )
            .await
            .context("cannot read the musicat playlist")?;
        let position = last.first().map_or(0, |placed| placed.position + 1);
        let body = serde_json::json!({
            "playlist_id": playlist_id,
            "track_id": track_id,
            "position": position,
        });
        let inserted = self
            .send(
                Method::POST,
                "playlist_tracks",
                &[],
                Some(body),
                Some("return=minimal"),
            )
            .await;
        match inserted {
            Ok(_) => Ok(()),
            Err(error) if Refused::of(&error).is_some_and(Refused::duplicate) => Ok(()),
            Err(error) => Err(refused_add(error)),
        }
    }

    /// Takes one upload out of a playlist. On a collaborative playlist of someone else only
    /// what the account added itself comes out.
    pub(crate) async fn take_from_playlist(&self, playlist_id: &str, track_id: &str) -> Result<()> {
        if let TrackId::Outside(song) = TrackId::from(track_id) {
            return self.take_outside(playlist_id, &song).await;
        }
        let query = [
            ("playlist_id", format!("eq.{playlist_id}")),
            ("track_id", format!("eq.{track_id}")),
            ("select", "track_id".to_owned()),
        ];
        let removed: Vec<serde_json::Value> = self
            .send(
                Method::DELETE,
                "playlist_tracks",
                &query,
                None,
                Some("return=representation"),
            )
            .await
            .context("musicat did not remove the track")?
            .json()
            .await
            .context("cannot read what musicat removed")?;
        match removed.is_empty() {
            false => Ok(()),
            true => anyhow::bail!("this account cannot remove that track from the playlist"),
        }
    }
}

impl MusicatClient {
    /// Takes one outside song out of a playlist, found by the service's own id. On a
    /// collaborative playlist of someone else only a song the account added itself comes out.
    async fn take_outside(&self, playlist_id: &str, song: &music::OutsideSong) -> Result<()> {
        if song.service != YOUTUBE {
            anyhow::bail!("a musicat playlist holds no {} songs", song.service);
        }
        let known: Vec<Identified> = self
            .rows(
                "external_tracks",
                &[
                    ("select", "id".to_owned()),
                    ("provider", format!("eq.{YOUTUBE}")),
                    ("provider_id", format!("eq.{}", song.id)),
                ],
            )
            .await
            .context("cannot read the musicat playlist's other songs")?;
        let Some(known) = known.into_iter().next() else {
            anyhow::bail!("the musicat playlist does not hold that song");
        };
        let query = [
            ("playlist_id", format!("eq.{playlist_id}")),
            ("external_track_id", format!("eq.{}", known.id)),
            ("select", "external_track_id".to_owned()),
        ];
        let removed: Vec<serde_json::Value> = self
            .send(
                Method::DELETE,
                "playlist_external_tracks",
                &query,
                None,
                Some("return=representation"),
            )
            .await
            .context("musicat did not remove the song")?
            .json()
            .await
            .context("cannot read what musicat removed")?;
        match removed.is_empty() {
            false => Ok(()),
            true => anyhow::bail!("this account cannot remove that song from the playlist"),
        }
    }

    /// Adds one outside song to the end of a playlist with the text the listener sees, through
    /// `add_playlist_item`, which takes the playlist's lock. A song already there stays put.
    async fn add_outside(&self, playlist_id: &str, track: &Track) -> Result<()> {
        let body = serde_json::json!({
            "p_playlist": playlist_id,
            "p_item": outside_item_json(track)?,
        });
        match self
            .send(Method::POST, "rpc/add_playlist_item", &[], Some(body), None)
            .await
        {
            Ok(_) => Ok(()),
            Err(error) if Refused::of(&error).is_some_and(Refused::missing) => {
                self.item_call_missing().store(true, Ordering::Relaxed);
                Err(error.context("this musicat project cannot keep songs of other services yet"))
            }
            Err(error) => Err(refused_add(error)),
        }
    }

    /// Writes a whole playlist's order in one step through `reorder_playlist_items`, which
    /// refuses a list that is not the playlist as it is now.
    async fn reorder_items(&self, playlist_id: &str, keys: &[Key]) -> Result<()> {
        let body = serde_json::json!({
            "p_playlist": playlist_id,
            "p_items": keys.iter().map(Key::json).collect::<Vec<_>>(),
        });
        match self
            .send(
                Method::POST,
                "rpc/reorder_playlist_items",
                &[],
                Some(body),
                None,
            )
            .await
        {
            Ok(_) => Ok(()),
            // the add function may well be there, so its flag is left alone: clearing it would
            // number new uploads against the uploads alone, ahead of the songs after them
            Err(error) if Refused::of(&error).is_some_and(Refused::missing) => {
                Err(error.context("this musicat project cannot reorder songs of other services"))
            }
            Err(error) => Err(error.context("musicat did not keep the order")),
        }
    }
}

#[async_trait]
impl OutsideInPlaylists for MusicatClient {
    /// YouTube songs, on a project with Musicat's playlist update, which is asked the first time
    /// and remembered once it is found missing.
    fn takes(&self, service: &str) -> bool {
        service == YOUTUBE && self.has_externals() && self.has_item_call()
    }

    async fn add_songs(&self, playlist_id: &str, tracks: &[Track]) -> Result<()> {
        for track in tracks {
            match &track.id {
                Some(TrackId::Outside(_)) => self.add_outside(playlist_id, track).await?,
                Some(TrackId::Provider(id)) => self.add_to_playlist(playlist_id, id).await?,
                Some(TrackId::Local(_) | TrackId::Station(_)) | None => {
                    anyhow::bail!("a musicat playlist holds only uploads and youtube songs")
                }
            }
        }
        Ok(())
    }
}

#[async_trait]
impl PlaylistOrder for MusicatClient {
    /// Numbers the playlist's rows in the order `wanted`. It refuses when the playlist no
    /// longer lists exactly `seen`. A playlist with songs of other services is written in one
    /// step that numbers both tables, and is refused while one of them is a song of a service
    /// this cannot name, whose place would be lost.
    async fn reorder_playlist(
        &self,
        playlist_id: &str,
        seen: &[String],
        wanted: &[String],
    ) -> Result<()> {
        let (entries, externals) =
            tokio::join!(self.entries(playlist_id), self.externals(playlist_id));
        let entries = entries.context("cannot read the musicat playlist")?;
        let externals = externals.context("cannot read the musicat playlist's other songs")?;
        let mixed = !externals.is_empty();
        let items = self.ordered(entries, externals);
        let listed: Vec<String> = items
            .iter()
            .map(|item| {
                item.track
                    .id
                    .as_ref()
                    .map(TrackId::to_string)
                    .unwrap_or_default()
            })
            .collect();
        if listed != seen {
            anyhow::bail!(
                "the musicat playlist changed somewhere else, so the order was not saved"
            );
        }
        let mut sorted: (Vec<&String>, Vec<&String>) =
            (seen.iter().collect(), wanted.iter().collect());
        sorted.0.sort();
        sorted.1.sort();
        if sorted.0 != sorted.1 {
            anyhow::bail!("the new order does not name the playlist's tracks");
        }
        if mixed {
            let keys = keys_in_order(&items, wanted)?;
            return self.reorder_items(playlist_id, &keys).await;
        }
        let rows: Vec<serde_json::Value> = wanted
            .iter()
            .enumerate()
            .map(|(position, track_id)| {
                serde_json::json!({
                    "playlist_id": playlist_id,
                    "track_id": track_id,
                    "position": position,
                })
            })
            .collect();
        if rows.is_empty() {
            return Ok(());
        }
        self.send(
            Method::POST,
            "playlist_tracks",
            &[("on_conflict", "playlist_id,track_id".to_owned())],
            Some(serde_json::Value::Array(rows)),
            Some("resolution=merge-duplicates,return=minimal"),
        )
        .await
        .context("musicat did not keep the order")?;
        Ok(())
    }
}

/// A playlist name as Musicat keeps one: trimmed, at most [`NAME_LENGTH`] characters, not empty.
fn named(name: &str) -> Result<String> {
    let name: String = name.trim().chars().take(NAME_LENGTH).collect();
    match name.is_empty() {
        true => anyhow::bail!("the playlist needs a name"),
        false => Ok(name),
    }
}

/// A song of another service as a row of the playlist. Only a YouTube song has an id the app
/// plays it by, and a row the project hides the identity of keeps none.
fn outside_item(external: External) -> Item {
    let id = external
        .external_tracks
        .as_ref()
        .and_then(Identity::track_id);
    let service = external
        .external_tracks
        .as_ref()
        .map(|identity| identity.provider.clone());
    let artist_refs: Vec<music::ArtistRef> = match (&service, &external.artist_list) {
        (Some(service), Some(listed)) => listed
            .iter()
            .filter(|artist| !artist.name.trim().is_empty())
            .map(|artist| crate::artists::outside_ref(service, artist.id.as_deref(), &artist.name))
            .collect(),
        _ => Vec::new(),
    };
    let track = Track {
        playable: id.is_some(),
        id,
        name: external.title,
        artist_refs: artist_refs.into(),
        artists: external.artists.into(),
        album: external.album.unwrap_or_default().into(),
        cover: external.cover_url.map(Into::into),
        duration: std::time::Duration::from_millis(external.duration_ms.unwrap_or(0)),
        explicit: external.explicit,
        added_at: music::iso_8601_to_epoch(Some(&external.added_at)),
        ..Track::default()
    };
    Item {
        position: external.position,
        external: true,
        added_at: external.added_at,
        key: external.external_track_id.map(Key::External),
        track,
    }
}

/// `items` in the playlist's order: by place, an upload before a song of another service at
/// the same place, then by when each went in. The sort is stable, so equal rows keep the order
/// the project listed them in.
fn in_order(mut items: Vec<Item>) -> Vec<Item> {
    items.sort_by(|a, b| {
        (a.position, a.external, &a.added_at).cmp(&(b.position, b.external, &b.added_at))
    });
    items
}

/// The keys of `items` in the order `wanted` names their ids. Every row needs a key and an id
/// of its own, or its place could not be written, so a playlist with a row of an unknown
/// service is refused rather than reordered without it.
fn keys_in_order(items: &[Item], wanted: &[String]) -> Result<Vec<Key>> {
    let mut keyed: Vec<(String, Key)> = Vec::with_capacity(items.len());
    for item in items {
        let (Some(id), Some(key)) = (&item.track.id, &item.key) else {
            anyhow::bail!(
                "a musicat playlist with a song of an unknown service cannot be reordered"
            );
        };
        keyed.push((id.to_string(), key.clone()));
    }
    wanted
        .iter()
        .map(|id| {
            keyed
                .iter()
                .find(|(listed, _)| listed == id)
                .map(|(_, key)| key.clone())
                .context("the new order does not name the playlist's tracks")
        })
        .collect()
}

/// What `add_playlist_item` takes for an outside song: the service's own id with the text the
/// listener sees, cut to what Musicat keeps. A cover from a host Musicat does not load covers
/// from is left out rather than refused with the song.
fn outside_item_json(track: &Track) -> Result<serde_json::Value> {
    let Some(TrackId::Outside(song)) = &track.id else {
        anyhow::bail!("only an outside song is added this way");
    };
    if song.service != YOUTUBE || !video_id(&song.id) {
        anyhow::bail!("a musicat playlist takes only youtube songs by their video id");
    }
    let title = plain(&track.name);
    if title.is_empty() {
        anyhow::bail!("an outside song needs its title to go in a musicat playlist");
    }
    let artist_list: Vec<serde_json::Value> = track
        .artist_refs
        .iter()
        .filter(|artist| !plain(&artist.name).is_empty())
        .take(ARTISTS)
        .map(|artist| {
            let id = artist
                .id
                .as_ref()
                .and_then(|id| crate::artists::outside_source(id, YOUTUBE));
            serde_json::json!({ "id": id, "name": plain(&artist.name) })
        })
        .collect();
    let album = plain(&track.album);
    let duration = track.duration.as_millis();
    Ok(serde_json::json!({
        "kind": "external",
        "provider": YOUTUBE,
        "provider_id": song.id,
        "title": title,
        "artists": plain(&track.artists),
        "artist_list": artist_list,
        "album": (!album.is_empty()).then_some(album),
        "duration_ms": (duration > 0 && duration <= LONGEST_MS).then_some(duration),
        "cover_url": track.cover.as_deref().filter(|cover| cover_host(cover)),
        "explicit": track.explicit,
    }))
}

/// Text as Musicat keeps it for an outside song: no control characters, trimmed, cut to
/// [`TEXT_LENGTH`] characters.
fn plain(text: &str) -> String {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    text.trim().chars().take(TEXT_LENGTH).collect()
}

/// Whether `id` has the form of a YouTube video id, the one form Musicat keeps.
fn video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Whether a cover comes from one of the YouTube image hosts Musicat accepts for a playlist.
fn cover_host(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let Some((host, path)) = rest.split_once('/') else {
        return false;
    };
    let numbered = |prefix: &str, suffix: &str| {
        host.strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(suffix))
            .is_some_and(|digit| digit.len() == 1 && digit.bytes().all(|b| b.is_ascii_digit()))
    };
    let known = host == "i.ytimg.com"
        || numbered("i", ".ytimg.com")
        || numbered("lh", ".googleusercontent.com")
        || numbered("yt", ".googleusercontent.com")
        || numbered("yt", ".ggpht.com");
    known
        && url.len() <= 1000
        && !path.is_empty()
        && !path
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '\\'))
}

/// Refuses an id that is not an upload's, so an outside song or a file never reaches an upload
/// table or a like.
fn upload_id(track_id: &str) -> Result<()> {
    match TrackId::from(track_id) {
        TrackId::Provider(_) => Ok(()),
        _ => anyhow::bail!("only a musicat upload can be liked or added as an upload"),
    }
}

/// Why an add was refused, said plainly when the account may not add to the playlist.
fn refused_add(error: anyhow::Error) -> anyhow::Error {
    match Refused::of(&error).is_some_and(Refused::forbidden) {
        true => error.context("this account cannot add tracks to that musicat playlist"),
        false => error.context("musicat did not add the track"),
    }
}

#[async_trait]
impl PlaylistAhead for MusicatClient {
    async fn playlist_ahead(&self, id: &str, rows: usize) -> Result<Option<PlaylistDetail>> {
        // a renewal spends the refresh token and cannot be called back, so a read nobody asked
        // for yet asks with the token held as it starts, and fails rather than renews it
        let Some(token) = self.held_token().await else {
            return Ok(None);
        };
        let bound = Bound {
            most: rows,
            token: &token,
        };
        self.playlist_within(id, Some(bound)).await
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader, Write as _};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::auth::Credentials;

    /// A request the stand-in project answered: its table, the rows it asked for at most, and
    /// the token it named.
    type Asked = Arc<Mutex<Vec<(String, usize, String)>>>;

    /// A stand-in project on a local port whose playlist holds `uploads` uploads and `others`
    /// songs of other services, answering each read with the rows its offset and limit ask for.
    fn project(uploads: usize, others: usize) -> (String, Asked) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        let asked = Asked::default();
        let heard = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                let target = line.split(' ').nth(1).unwrap_or_default().to_owned();
                let mut token = String::new();
                loop {
                    let mut header = String::new();
                    reader.read_line(&mut header).unwrap();
                    if header.trim().is_empty() {
                        break;
                    }
                    if let Some(value) = header.strip_prefix("authorization: ") {
                        token = value.trim().to_owned();
                    }
                }
                let (path, query) = target.split_once('?').unwrap_or((&target, ""));
                let param = |name: &str| {
                    query
                        .split('&')
                        .find_map(|pair| pair.strip_prefix(&format!("{name}=")))
                        .and_then(|value| value.parse::<usize>().ok())
                };
                let (offset, limit) = (param("offset").unwrap_or(0), param("limit").unwrap_or(0));
                let table = path.trim_start_matches("/rest/v1/").to_owned();
                let rows = |total: usize, row: &dyn Fn(usize) -> String| {
                    let rows: Vec<String> = (offset..total.min(offset + limit)).map(row).collect();
                    format!("[{}]", rows.join(","))
                };
                let body = match table.as_str() {
                    "playlists" => r#"[{"id":"p","name":"P","owner_id":"u"}]"#.to_owned(),
                    "playlist_tracks" => rows(uploads, &|at| {
                        format!(
                            r#"{{"track_id":"t{at}","position":{at},"added_at":"2026-01-01T00:00:00Z","tracks":null}}"#
                        )
                    }),
                    "playlist_external_tracks" => rows(others, &|at| {
                        format!(r#"{{"position":{at},"added_at":"2026-01-01T00:00:00Z"}}"#)
                    }),
                    _ => "[]".to_owned(),
                };
                heard.lock().unwrap().push((table, limit, token));
                write!(
                    stream,
                    "HTTP/1.1 200 OK
content-type: application/json
content-length: {}
connection: close

{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        (server, asked)
    }

    fn client(server: String, slug: &str, expires_at: i64) -> MusicatClient {
        MusicatClient::open(
            slug,
            &Credentials {
                server,
                key: "key".to_owned(),
                user_id: "u".to_owned(),
                email: String::new(),
                name: None,
                access_token: "held".to_owned(),
                refresh_token: "refresh".to_owned(),
                expires_at,
            },
        )
    }

    fn block_on<T>(future: impl std::future::Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(future)
    }

    /// A playlist read ahead stops one row past its bound across uploads and songs of other
    /// services together, and asks with the token it started with.
    #[test]
    fn a_read_ahead_stops_past_its_bound_on_its_own_token() {
        rustls::crypto::ring::default_provider()
            .install_default()
            .ok();
        let (server, asked) = project(300, 300);
        let client = client(server, "ahead-bound", i64::MAX / 2);

        let read = block_on(client.playlist_ahead("p", 500)).unwrap();

        assert!(read.is_none());
        let asked = asked.lock().unwrap();
        let limit = |table: &str| {
            asked
                .iter()
                .filter(|(asked, ..)| asked == table)
                .map(|(_, limit, _)| *limit)
                .sum::<usize>()
        };
        assert_eq!(limit("playlist_tracks"), 501);
        assert_eq!(limit("playlist_external_tracks"), 201);
        assert!(asked.iter().all(|(.., token)| token == "Bearer held"));
    }

    /// A read ahead never renews the sign-in, so one whose token has run out reads nothing.
    #[test]
    fn a_read_ahead_on_a_spent_token_asks_nothing() {
        let (server, asked) = project(10, 0);
        let client = client(server, "ahead-spent", 0);

        let read = block_on(client.playlist_ahead("p", 500)).unwrap();

        assert!(read.is_none());
        assert!(asked.lock().unwrap().is_empty());
    }

    #[test]
    fn a_name_is_trimmed_and_cut_to_length() {
        assert_eq!(named("  Road trip ").unwrap(), "Road trip");
        assert_eq!(
            named(&"x".repeat(150)).unwrap().chars().count(),
            NAME_LENGTH
        );
        assert!(named("   ").is_err());
    }

    #[test]
    fn a_playlist_row_reads_with_and_without_the_other_services_count() {
        let with: PlaylistRow = serde_json::from_str(
            r#"{"id":"p","name":"Mix","owner_id":"u","shared":true,"collaborative":false,
                "playlist_tracks":[{"count":3}],"playlist_external_tracks":[{"count":2}]}"#,
        )
        .unwrap();
        assert_eq!(
            with.playlist_tracks[0].count + with.playlist_external_tracks[0].count,
            5
        );
        let without: PlaylistRow = serde_json::from_str(
            r#"{"id":"p","name":"Mix","owner_id":"u","playlist_tracks":[{"count":1}]}"#,
        )
        .unwrap();
        assert!(without.playlist_external_tracks.is_empty() && !without.shared);
    }

    fn external(json: &str) -> External {
        serde_json::from_str(json).unwrap()
    }

    fn upload(id: &str, position: i64) -> Item {
        Item {
            position,
            external: false,
            added_at: "2026-12-01T10:00:00+00:00".to_owned(),
            key: Some(Key::Upload(id.to_owned())),
            track: Track {
                id: Some(TrackId::Provider(id.to_owned())),
                playable: true,
                ..Track::default()
            },
        }
    }

    const VIDEO: &str = r#"{"external_track_id":"e1","position":1,
        "added_at":"2026-12-02T10:00:00+00:00","title":"Song","artists":"Someone",
        "external_tracks":{"provider":"youtube","provider_id":"dQw4w9WgXcQ"}}"#;

    /// The answer a PostgREST 16.7 gave to this module's `EXTERNAL` select once Musicat's
    /// playlist update was applied, verbatim from a disposable local check: the embedded
    /// `external_tracks` comes back as one object, not a list.
    const POSTGREST_LISTING: &str = r#"[{"external_track_id": "42d4e60f-974b-4c44-a2c9-d18d74595b16", "position": 1, "added_at": "2026-12-08T14:19:21.260229-08:00", "title": "Fixture video", "artists": "Fixture artist", "album": null, "duration_ms": 212000, "cover_url": "https://i.ytimg.com/vi/x/hq.jpg", "explicit": false, "external_tracks": {"provider": "youtube", "provider_id": "dQw4w9WgXcQ"}}]"#;

    #[test]
    fn a_postgrest_listing_of_the_playlist_update_reads_as_playable_videos() {
        let rows: Vec<External> = serde_json::from_str(POSTGREST_LISTING).unwrap();
        let item = outside_item(rows.into_iter().next().unwrap());
        assert_eq!(
            item.track.id,
            Some(TrackId::outside("youtube", "dQw4w9WgXcQ"))
        );
        assert!(item.track.playable);
        assert_eq!(
            item.key,
            Some(Key::External(
                "42d4e60f-974b-4c44-a2c9-d18d74595b16".to_owned()
            ))
        );
        assert_eq!(
            item.track.duration,
            std::time::Duration::from_millis(212_000)
        );
        assert_eq!(item.position, 1);
    }

    #[test]
    fn a_youtube_row_plays_by_its_exact_video_id() {
        let item = outside_item(external(VIDEO));
        assert_eq!(
            item.track.id,
            Some(TrackId::outside("youtube", "dQw4w9WgXcQ"))
        );
        assert!(item.track.playable);
        assert_eq!(item.key, Some(Key::External("e1".to_owned())));
        assert_eq!(item.track.name, "Song");
    }

    #[test]
    fn a_row_of_another_service_or_a_hidden_identity_stays_listed_without_playing() {
        let cloud = outside_item(external(
            r#"{"external_track_id":"e2","position":0,"added_at":"2026-12-02T10:00:00+00:00",
                "title":"Cloud","external_tracks":{"provider":"soundcloud","provider_id":"123"}}"#,
        ));
        assert!(cloud.track.id.is_none() && !cloud.track.playable);
        assert_eq!(cloud.track.name, "Cloud");
        // a project before the identity was readable answers the row without it
        let hidden = outside_item(external(
            r#"{"position":0,"added_at":"2026-12-02T10:00:00+00:00","title":"Hidden"}"#,
        ));
        assert!(hidden.track.id.is_none() && hidden.key.is_none());
        // an id Musicat would not have kept for a video is not played as one
        let odd = outside_item(external(
            r#"{"position":0,"added_at":"x","title":"Odd",
                "external_tracks":{"provider":"youtube","provider_id":"short"}}"#,
        ));
        assert!(odd.track.id.is_none());
    }

    #[test]
    fn uploads_and_videos_keep_one_order_with_uploads_first_on_a_tie() {
        let items = in_order(vec![
            outside_item(external(VIDEO)),
            upload("u2", 2),
            upload("u1", 1),
            upload("u0", 0),
        ]);
        let order: Vec<String> = items
            .iter()
            .map(|item| item.track.id.as_ref().unwrap().to_string())
            .collect();
        assert_eq!(
            order,
            [
                "u0".to_owned(),
                "u1".to_owned(),
                TrackId::outside("youtube", "dQw4w9WgXcQ").to_string(),
                "u2".to_owned(),
            ]
        );
    }

    #[test]
    fn a_reorder_names_every_row_by_its_key_and_refuses_an_unnamed_one() {
        let items = in_order(vec![upload("u0", 0), outside_item(external(VIDEO))]);
        let video = TrackId::outside("youtube", "dQw4w9WgXcQ").to_string();
        let keys = keys_in_order(&items, &[video, "u0".to_owned()]).unwrap();
        assert_eq!(
            keys,
            [Key::External("e1".to_owned()), Key::Upload("u0".to_owned())]
        );
        assert_eq!(
            keys[0].json(),
            serde_json::json!({ "kind": "external", "id": "e1" })
        );

        let mut cloudy = items;
        cloudy.push(outside_item(external(
            r#"{"external_track_id":"e2","position":5,"added_at":"x","title":"Cloud",
                "external_tracks":{"provider":"soundcloud","provider_id":"1"}}"#,
        )));
        assert!(keys_in_order(&cloudy, &["u0".to_owned()]).is_err());
    }

    #[test]
    fn a_reloaded_credit_keeps_its_artist_apart_from_namesakes() {
        let item = outside_item(external(
            r#"{"external_track_id":"e1","position":0,"added_at":"x","title":"Song",
                "artist_list":[{"id":"UCone","name":"Twin"},{"id":null,"name":"Twin"},
                               {"id":"bad id","name":"Twin"}],
                "external_tracks":{"provider":"youtube","provider_id":"dQw4w9WgXcQ"}}"#,
        ));
        let ids: Vec<Option<ItemId>> = item
            .track
            .artist_refs
            .iter()
            .map(|a| a.id.clone())
            .collect();
        let saved = crate::artists::outside_ref("youtube", Some("UCone"), "Twin").id;
        let provisional = crate::artists::outside_ref("youtube", None, "Twin").id;
        assert_eq!(ids[0], saved);
        // a credit saved without an id opens a page of the name alone, never the one above
        assert_eq!(ids[1], provisional);
        assert_ne!(ids[0], ids[1]);
        // an id the service could not have given links nowhere rather than to a namesake
        assert_eq!(ids[2], None);
    }

    #[test]
    fn an_added_video_carries_its_id_and_only_text_musicat_keeps() {
        let track = Track {
            id: Some(TrackId::outside("youtube", "dQw4w9WgXcQ")),
            name: format!(" Song\n{} ", "x".repeat(400)),
            artists: "Someone".into(),
            artist_refs: vec![
                crate::artists::outside_ref("youtube", Some("UCartist"), "Someone"),
                crate::artists::outside_ref("youtube", None, "Guest"),
                music::ArtistRef {
                    id: Some(ItemId::provider("UCforeign")),
                    name: "Foreign".into(),
                    ..music::ArtistRef::default()
                },
            ]
            .into(),
            cover: Some("https://lh3.googleusercontent.com/abc=w120".into()),
            duration: std::time::Duration::from_secs(200),
            ..Track::default()
        };
        let item = outside_item_json(&track).unwrap();
        assert_eq!(item["kind"], "external");
        assert_eq!(item["provider"], "youtube");
        assert_eq!(item["provider_id"], "dQw4w9WgXcQ");
        let title = item["title"].as_str().unwrap();
        assert!(title.starts_with("Song ") && title.chars().count() == TEXT_LENGTH);
        assert_eq!(item["duration_ms"], 200_000);
        assert_eq!(
            item["cover_url"],
            "https://lh3.googleusercontent.com/abc=w120"
        );
        // only the service's own id an outside artist credit carries is kept beside the name;
        // a credit without one, or an id this provider did not mint, keeps none
        assert_eq!(item["artist_list"][0]["id"], "UCartist");
        assert_eq!(item["artist_list"][1]["id"], serde_json::Value::Null);
        assert_eq!(item["artist_list"][2]["id"], serde_json::Value::Null);
        assert_eq!(item["artist_list"][2]["name"], "Foreign");
        assert_eq!(item["album"], serde_json::Value::Null);

        let elsewhere = Track {
            cover: Some("https://example.com/cover.jpg".into()),
            ..track.clone()
        };
        assert_eq!(
            outside_item_json(&elsewhere).unwrap()["cover_url"],
            serde_json::Value::Null
        );
        let untitled = Track {
            name: "  ".to_owned(),
            ..track.clone()
        };
        assert!(outside_item_json(&untitled).is_err());
        let upload = Track {
            id: Some(TrackId::Provider("u".to_owned())),
            ..track
        };
        assert!(outside_item_json(&upload).is_err());
    }

    #[test]
    fn only_an_upload_reaches_a_like_or_the_upload_table() {
        assert!(upload_id("6b1f5c4e-0000-4000-8000-000000000000").is_ok());
        let video = TrackId::outside("youtube", "dQw4w9WgXcQ").to_string();
        assert!(upload_id(&video).is_err());
    }

    #[test]
    fn a_like_on_a_hidden_track_reads_without_its_row() {
        let liked: Vec<Liked> = serde_json::from_str(
            r#"[{"track_id":"a","created_at":"2026-12-01T10:00:00+00:00","tracks":null},
                {"track_id":"b","created_at":"2026-12-02T10:00:00+00:00","tracks":{"id":"b","title":"B"}}]"#,
        )
        .unwrap();
        assert!(liked[0].tracks.is_none());
        assert_eq!(liked[1].tracks.as_ref().unwrap().id, "b");
        assert!(music::iso_8601_to_epoch(Some(&liked[1].created_at)).is_some());
    }
}
