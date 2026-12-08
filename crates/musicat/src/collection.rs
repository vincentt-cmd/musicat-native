//! What the account keeps on Musicat: its likes and its playlists.
//!
//! Likes are rows of `likes`, and a playlist is a row of `playlists` with its uploads in
//! `playlist_tracks`, in `position` order. These are the rows Musicat's own apps read and write,
//! and row-level security decides who may read or change them. A project with Musicat's playlist
//! update also keeps songs of other services in `playlist_external_tracks`. Nothing here can
//! play those, so they are listed as rows that do not play and are never moved or removed.

use std::sync::atomic::Ordering;

use anyhow::{Context as _, Result};
use async_trait::async_trait;
use music::features::PlaylistOrder;
use music::{ItemId, Playlist, PlaylistDetail, Track, TrackId};
use reqwest::Method;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::client::{COLUMNS, MusicatClient, Refused, Row};

/// How many rows one listing request asks for, the page Musicat Desktop reads by.
const PAGE: usize = 1000;
/// The columns a playlist is listed with.
const PLAYLIST: &str = "id,name,owner_id,shared,collaborative";
/// The longest name Musicat's apps give a playlist.
const NAME_LENGTH: usize = 100;
/// The columns of a song of another service, as the account that added it saw it.
const EXTERNAL: &str = "position,added_at,title,artists,album,duration_ms,cover_url,explicit";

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
    position: i64,
    added_at: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    artists: String,
    #[serde(default)]
    album: Option<String>,
    #[serde(default)]
    duration_ms: Option<u64>,
    #[serde(default)]
    cover_url: Option<String>,
    #[serde(default)]
    explicit: bool,
}

#[derive(Deserialize)]
struct Identified {
    id: String,
}

#[derive(Deserialize)]
struct Placed {
    position: i64,
}

impl MusicatClient {
    /// Reads every row a query answers, a page at a time.
    pub(crate) async fn every<T: DeserializeOwned>(
        &self,
        table: &str,
        query: &[(&str, String)],
    ) -> Result<Vec<T>> {
        let mut rows: Vec<T> = Vec::new();
        loop {
            let mut paged = query.to_vec();
            paged.push(("offset", rows.len().to_string()));
            paged.push(("limit", PAGE.to_string()));
            let page: Vec<T> = self.rows(table, &paged).await?;
            let last = page.len() < PAGE;
            rows.extend(page);
            if last {
                return Ok(rows);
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
                    ("select", format!("track_id,created_at,tracks({COLUMNS})")),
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
        self.every(
            "playlist_tracks",
            &[
                (
                    "select",
                    format!("track_id,position,added_at,tracks({COLUMNS})"),
                ),
                ("playlist_id", format!("eq.{playlist_id}")),
                ("order", "position.asc,track_id.asc".to_owned()),
            ],
        )
        .await
    }

    /// The songs of other services in a playlist, in order, or none on a project without
    /// Musicat's playlist update.
    async fn externals(&self, playlist_id: &str) -> Result<Vec<External>> {
        if !self.has_externals() {
            return Ok(Vec::new());
        }
        let read = self
            .every(
                "playlist_external_tracks",
                &[
                    ("select", EXTERNAL.to_owned()),
                    ("playlist_id", format!("eq.{playlist_id}")),
                    ("order", "position.asc,external_track_id.asc".to_owned()),
                ],
            )
            .await;
        match read {
            Err(error) if Refused::of(&error).is_some_and(Refused::missing) => {
                self.externals_missing().store(true, Ordering::Relaxed);
                Ok(Vec::new())
            }
            answer => answer,
        }
    }

    /// A playlist with its songs in order. An upload made private since it was added stays in
    /// the list as a row that does not play, for its owner to remove, and so does a song of
    /// another service.
    pub(crate) async fn opened_playlist(&self, playlist_id: &str) -> Result<PlaylistDetail> {
        let head: Vec<PlaylistRow> = self
            .rows(
                "playlists",
                &[
                    ("select", PLAYLIST.to_owned()),
                    ("id", format!("eq.{playlist_id}")),
                ],
            )
            .await
            .context("cannot load the musicat playlist")?;
        let row = head
            .into_iter()
            .next()
            .with_context(|| format!("musicat has no playlist {playlist_id}"))?;
        let (entries, externals) =
            tokio::join!(self.entries(playlist_id), self.externals(playlist_id));
        let entries = entries.context("cannot load the musicat playlist's tracks")?;
        let externals = externals.context("cannot load the musicat playlist's other songs")?;

        // uploads come first on a tie, as Musicat Desktop orders them
        let mut ordered: Vec<(i64, bool, String, Track)> = Vec::new();
        for entry in entries {
            let mut track = match &entry.tracks {
                Some(row) => self.track_of(row),
                None => Track {
                    id: Some(TrackId::Provider(entry.track_id.clone())),
                    ..Track::default()
                },
            };
            track.added_at = music::iso_8601_to_epoch(Some(&entry.added_at));
            ordered.push((entry.position, false, entry.added_at, track));
        }
        for external in externals {
            let track = Track {
                name: external.title,
                artists: external.artists.into(),
                album: external.album.unwrap_or_default().into(),
                cover: external.cover_url.map(Into::into),
                duration: std::time::Duration::from_millis(external.duration_ms.unwrap_or(0)),
                explicit: external.explicit,
                added_at: music::iso_8601_to_epoch(Some(&external.added_at)),
                ..Track::default()
            };
            ordered.push((external.position, true, external.added_at, track));
        }
        ordered.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
        let tracks: Vec<Track> = ordered.into_iter().map(|(.., track)| track).collect();
        let label = self.label().await;
        let count = u32::try_from(tracks.len()).unwrap_or(u32::MAX);
        Ok(PlaylistDetail {
            playlist: self.playlist_of(row, count, &label),
            tracks,
            continuation: None,
        })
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

#[async_trait]
impl PlaylistOrder for MusicatClient {
    /// Numbers the playlist's uploads in the order `wanted`. It refuses when the playlist no
    /// longer lists exactly `seen`, and when it holds songs of other services, whose places
    /// among the uploads this cannot keep.
    async fn reorder_playlist(
        &self,
        playlist_id: &str,
        seen: &[String],
        wanted: &[String],
    ) -> Result<()> {
        let (entries, externals) =
            tokio::join!(self.entries(playlist_id), self.externals(playlist_id));
        if !externals?.is_empty() {
            anyhow::bail!(
                "a musicat playlist with songs of other services cannot be reordered here"
            );
        }
        let entries = entries.context("cannot read the musicat playlist")?;
        let listed: Vec<&str> = entries
            .iter()
            .map(|entry| entry.track_id.as_str())
            .collect();
        if listed != seen.iter().map(String::as_str).collect::<Vec<_>>() {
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

/// Why an add was refused, said plainly when the account may not add to the playlist.
fn refused_add(error: anyhow::Error) -> anyhow::Error {
    match Refused::of(&error).is_some_and(Refused::forbidden) {
        true => error.context("this account cannot add tracks to that musicat playlist"),
        false => error.context("musicat did not add the track"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
