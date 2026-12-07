use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result};
use async_trait::async_trait;
use music::{
    Album, AlbumDetail, Artist, ArtistProfile, ArtistRef, MediaKind, MusicApi, Playlist,
    PlaylistDetail, ReleaseDate, SavedArtist, SignInFailure, SignInProblem, Track, TrackId,
    UserProfile,
};
use reqwest::StatusCode;
use reqwest::header::AUTHORIZATION;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::auth::{self, Credentials};

/// The header a Supabase project reads the publishable key from.
const APIKEY: &str = "apikey";
/// The columns Musicat Desktop lists a track with, which row-level security lets any signed-in
/// account read for the tracks it may see.
const COLUMNS: &str = "id,title,artist,album_artist,album,track_no,disc_no,duration,format,\
                       lossless,sample_rate,bit_depth,bitrate,explicit,year";
/// How many rows one listing request asks for, the page Musicat Desktop reads by.
const PAGE: usize = 1000;
/// How long a listing is reused before the project is asked again.
const LISTING_AGE: Duration = Duration::from_secs(60);
/// How long before an access token runs out it is swapped for a fresh one.
const TOKEN_MARGIN: i64 = 60;
/// The quality that asks the media function for the upload itself rather than an Opus copy.
const ORIGINAL: &str = "lossless";
/// What an album or artist id starts with. Musicat keeps neither as a row, so both are made
/// from the names its tracks carry.
const ALBUM: &str = "al:";
const ARTIST: &str = "ar:";
/// What parts the artist from the album in an album id.
const PART: char = '\u{1f}';

/// The sessions open in this process, by account slug, so the library, playback and lyrics of
/// one account share one pair of tokens. A refresh token works once, so two holders refreshing
/// apart would sign each other out.
static OPEN: Mutex<Vec<(String, MusicatClient)>> = Mutex::new(Vec::new());

/// A signed-in Musicat account. Every request names the project's publishable key and carries
/// the account's access token, which row-level security and the media function decide by.
#[derive(Clone)]
pub struct MusicatClient(Arc<Shared>);

struct Shared {
    http: reqwest::Client,
    slug: String,
    server: String,
    key: String,
    user_id: String,
    /// The sign-in as it is kept, tokens included. Held across a refresh so only one runs.
    kept: tokio::sync::Mutex<Credentials>,
    /// The last listing of every track the account may see, and when it was read.
    listing: Mutex<Option<(Instant, Arc<Vec<Row>>)>>,
}

/// One row of `tracks`. Duration is in seconds and bitrate in kilobits a second.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Row {
    pub id: String,
    title: Option<String>,
    artist: Option<String>,
    album_artist: Option<String>,
    album: Option<String>,
    track_no: Option<f64>,
    disc_no: Option<f64>,
    pub duration: Option<f64>,
    pub format: Option<String>,
    pub lossless: Option<bool>,
    pub sample_rate: Option<f64>,
    pub bit_depth: Option<f64>,
    pub bitrate: Option<f64>,
    explicit: Option<bool>,
    year: Option<f64>,
}

/// Where one track plays from, as the media function's `play-batch` answers. Both addresses are
/// signed and stop working after six hours.
#[derive(Clone, Debug, Deserialize)]
pub(crate) struct Link {
    pub audio: String,
    /// Whether `audio` is the upload itself rather than an Opus copy of it.
    #[serde(default)]
    pub lossless: bool,
}

#[derive(Deserialize)]
struct Links {
    #[serde(default)]
    links: HashMap<String, Link>,
}

/// What Supabase Auth answers a sign-in or a refresh with.
#[derive(Deserialize)]
pub(crate) struct Granted {
    access_token: String,
    refresh_token: String,
    #[serde(default)]
    expires_in: i64,
    #[serde(default)]
    user: GrantedUser,
}

#[derive(Default, Deserialize)]
struct GrantedUser {
    #[serde(default)]
    id: String,
    #[serde(default)]
    email: Option<String>,
}

#[derive(Deserialize)]
struct ProfileRow {
    #[serde(default)]
    display_name: Option<String>,
}

/// Signs in with an email and password by `POST /auth/v1/token?grant_type=password`, the call
/// supabase-js makes for Musicat Desktop, and answers what the account is to be kept as. A
/// refused password says so plainly, apart from an unreachable project.
pub async fn authenticate(
    server: &str,
    key: &str,
    email: &str,
    password: &str,
) -> Result<Credentials> {
    let response = reqwest::Client::new()
        .post(format!("{server}/auth/v1/token?grant_type=password"))
        .header(APIKEY, key)
        .header(AUTHORIZATION, format!("Bearer {key}"))
        .json(&serde_json::json!({ "email": email, "password": password }))
        .send()
        .await
        .map_err(lost)?;
    let status = response.status();
    log::info!("musicat: the sign-in answered {status}");
    if matches!(
        status,
        StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
    ) {
        return Err(SignInFailure(SignInProblem::Password).into());
    }
    if !status.is_success() {
        anyhow::bail!("musicat answered the sign-in with {status}");
    }
    let granted: Granted = response
        .json()
        .await
        .context("the musicat sign-in answered something other than a session")?;
    if granted.user.id.is_empty() || granted.access_token.is_empty() {
        anyhow::bail!("the musicat sign-in answered without a user id or access token");
    }
    Ok(Credentials {
        server: server.to_owned(),
        key: key.to_owned(),
        user_id: granted.user.id.clone(),
        email: granted
            .user
            .email
            .clone()
            .unwrap_or_else(|| email.to_owned()),
        name: None,
        expires_at: now() + granted.expires_in,
        access_token: granted.access_token,
        refresh_token: granted.refresh_token,
    })
}

impl MusicatClient {
    /// The session of the account `slug` for `credentials`, the one already open in this
    /// process when it is the same account on the same project, so its tokens stay shared.
    pub fn open(slug: &str, credentials: &Credentials) -> Self {
        let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        let held = open.iter().find(|(held, client)| {
            held == slug
                && client.0.user_id == credentials.user_id
                && client.0.server == credentials.server
        });
        if let Some((_, client)) = held {
            return client.clone();
        }
        let client = Self(Arc::new(Shared {
            http: reqwest::Client::new(),
            slug: slug.to_owned(),
            server: credentials.server.clone(),
            key: credentials.key.clone(),
            user_id: credentials.user_id.clone(),
            kept: tokio::sync::Mutex::new(credentials.clone()),
            listing: Mutex::new(None),
        }));
        open.retain(|(held, _)| held != slug);
        open.push((slug.to_owned(), client.clone()));
        client
    }

    /// The session of the account `slug`, opened from the kept sign-in when this process has
    /// not opened it yet. `None` when nothing is kept.
    pub fn kept(slug: &str) -> Option<Self> {
        let held = OPEN
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(held, _)| held == slug)
            .map(|(_, client)| client.clone());
        held.or_else(|| auth::load(slug).map(|credentials| Self::open(slug, &credentials)))
    }

    /// Drops the session of the account `slug` from this process.
    pub fn close(slug: &str) {
        OPEN.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(held, _)| held != slug);
    }

    pub(crate) fn http(&self) -> &reqwest::Client {
        &self.0.http
    }

    /// The account and project this client plays from.
    pub fn identity(&self) -> String {
        format!("{}@{}", self.0.user_id, self.0.server)
    }

    /// An access token that still works, bought with the refresh token when the one held is
    /// about to run out. The fresh pair is written to disk before it is used, since the old
    /// refresh token is spent.
    async fn token(&self) -> Result<String> {
        let mut kept = self.0.kept.lock().await;
        if kept.expires_at - now() > TOKEN_MARGIN {
            return Ok(kept.access_token.clone());
        }
        let response = self
            .0
            .http
            .post(format!(
                "{}/auth/v1/token?grant_type=refresh_token",
                self.0.server
            ))
            .header(APIKEY, &self.0.key)
            .header(AUTHORIZATION, format!("Bearer {}", self.0.key))
            .json(&serde_json::json!({ "refresh_token": kept.refresh_token }))
            .send()
            .await
            .map_err(lost)?;
        let status = response.status();
        log::info!("musicat: the token refresh answered {status}");
        if matches!(
            status,
            StatusCode::BAD_REQUEST | StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN
        ) {
            return Err(
                anyhow::Error::new(SignInFailure(SignInProblem::Credentials))
                    .context("musicat no longer accepts the kept session"),
            );
        }
        if !status.is_success() {
            anyhow::bail!("musicat answered the token refresh with {status}");
        }
        let granted: Granted = response
            .json()
            .await
            .context("the musicat token refresh answered something other than a session")?;
        kept.expires_at = now() + granted.expires_in;
        kept.access_token = granted.access_token;
        kept.refresh_token = granted.refresh_token;
        if let Err(error) = auth::store(&self.0.slug, &kept) {
            log::warn!("musicat: cannot keep the refreshed session: {error:#}");
        }
        Ok(kept.access_token.clone())
    }

    /// Reads rows of `table` through PostgREST, which answers only what row-level security
    /// lets this account see.
    async fn rows<T: DeserializeOwned>(
        &self,
        table: &str,
        query: &[(&str, String)],
    ) -> Result<Vec<T>> {
        let token = self.token().await?;
        let response = self
            .0
            .http
            .get(format!("{}/rest/v1/{table}", self.0.server))
            .query(query)
            .header(APIKEY, &self.0.key)
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .send()
            .await
            .map_err(lost)?;
        checked(response, table)
            .await?
            .json()
            .await
            .with_context(|| format!("cannot read what musicat answered for {table}"))
    }

    /// Calls the `media` function with `body`, the one endpoint Musicat's clients ask for
    /// links and lyrics.
    pub(crate) async fn media(&self, body: serde_json::Value) -> Result<reqwest::Response> {
        let token = self.token().await?;
        self.0
            .http
            .post(format!("{}/functions/v1/media", self.0.server))
            .header(APIKEY, &self.0.key)
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .json(&body)
            .send()
            .await
            .map_err(lost)
    }

    /// Where the upload of track `id` plays from, signed for this account. The media function
    /// leaves out a track the account may not see, which reads here as an error.
    pub(crate) async fn link(&self, id: &str) -> Result<Link> {
        let body = serde_json::json!({
            "action": "play-batch",
            "trackIds": [id],
            "quality": ORIGINAL,
        });
        let response = checked(self.media(body).await?, "play-batch").await?;
        let mut answer: Links = response
            .json()
            .await
            .context("cannot read the musicat links")?;
        answer
            .links
            .remove(id)
            .with_context(|| format!("musicat has no track {id}, or it is not shared"))
    }

    /// Every track the account may see, in the order of their ids, read a page at a time.
    async fn listing(&self) -> Result<Arc<Vec<Row>>> {
        let held = self
            .0
            .listing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some((read, rows)) = held
            && read.elapsed() < LISTING_AGE
        {
            return Ok(rows);
        }
        let mut rows: Vec<Row> = Vec::new();
        loop {
            let page: Vec<Row> = self
                .rows(
                    "tracks",
                    &[
                        ("select", COLUMNS.to_owned()),
                        ("order", "id.asc".to_owned()),
                        ("offset", rows.len().to_string()),
                        ("limit", PAGE.to_string()),
                    ],
                )
                .await
                .context("cannot load the musicat tracks")?;
            let last = page.len() < PAGE;
            rows.extend(page);
            if last {
                break;
            }
        }
        log::info!("musicat: the account sees {} tracks", rows.len());
        let rows = Arc::new(rows);
        *self
            .0
            .listing
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), rows.clone()));
        Ok(rows)
    }

    /// The row of track `id`, from the listing when it is there and from the project otherwise.
    pub(crate) async fn row(&self, id: &str) -> Result<Row> {
        let held = self
            .0
            .listing
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .and_then(|(_, rows)| rows.iter().find(|row| row.id == id).cloned());
        if let Some(row) = held {
            return Ok(row);
        }
        let found: Vec<Row> = self
            .rows(
                "tracks",
                &[("select", COLUMNS.to_owned()), ("id", format!("eq.{id}"))],
            )
            .await?;
        found
            .into_iter()
            .next()
            .with_context(|| format!("musicat has no track {id}, or it is not shared"))
    }

    /// The public cover of a track, which the `cover` function serves for shared tracks without
    /// a token, so the address stays the same from one launch to the next.
    fn cover(&self, id: &str) -> String {
        format!("{}/functions/v1/cover?id={id}", self.0.server)
    }

    fn track_of(&self, row: &Row) -> Track {
        let artist = row.artist.clone().unwrap_or_default();
        let album_artist = row.album_artist();
        Track {
            id: Some(TrackId::Provider(row.id.clone())),
            name: row.title.clone().unwrap_or_default(),
            playable: true,
            artist_refs: vec![ArtistRef {
                name: artist.clone(),
                id: Some(format!("{ARTIST}{album_artist}")),
                channel: false,
            }],
            artists: artist,
            album: row.album.clone().unwrap_or_default(),
            album_id: Some(row.album_id()),
            album_artist,
            cover: Some(self.cover(&row.id)),
            duration: row.length().unwrap_or_default(),
            release_date: row.year(),
            explicit: row.explicit.unwrap_or(false),
            track_number: row.track_no.map_or(0, |number| number as u32),
            disc_number: row.disc_no.map_or(0, |number| number as u32),
            ..Track::default()
        }
    }

    /// The albums the rows make, grouped by album artist and album name the way Musicat Desktop
    /// builds them, in the order of those names.
    fn albums_of(&self, rows: &[Row]) -> Vec<Album> {
        let mut albums: Vec<Album> = Vec::new();
        for row in rows {
            let id = row.album_id();
            match albums.iter_mut().find(|album| album.id == id) {
                Some(album) => album.track_count += 1,
                None => {
                    let artist = row.album_artist();
                    albums.push(Album {
                        id,
                        name: row.album.clone().unwrap_or_default(),
                        artist_refs: vec![ArtistRef {
                            name: artist.clone(),
                            id: Some(format!("{ARTIST}{artist}")),
                            channel: false,
                        }],
                        artists: artist,
                        cover: Some(self.cover(&row.id)),
                        cover_large: Some(self.cover(&row.id)),
                        year: row.year.map_or(0, |year| year as i32),
                        release_date: row.year(),
                        track_count: 1,
                        ..Album::default()
                    });
                }
            }
        }
        albums.sort_by(|a, b| (&a.artists, &a.name).cmp(&(&b.artists, &b.name)));
        albums
    }

    /// The tracks of the rows of one album, in the order it is heard in.
    fn album_songs(&self, rows: &[Row], album_id: &str) -> Vec<Track> {
        let mut tracks: Vec<Track> = rows
            .iter()
            .filter(|row| row.album_id() == album_id)
            .map(|row| self.track_of(row))
            .collect();
        tracks.sort_by(|a, b| {
            (a.disc_number, a.track_number, &a.name).cmp(&(b.disc_number, b.track_number, &b.name))
        });
        tracks
    }
}

impl Row {
    pub(crate) fn length(&self) -> Option<Duration> {
        self.duration
            .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
            .map(Duration::from_secs_f64)
    }

    /// Who the album is credited to, which is the track's own artist when the row names no
    /// album artist.
    fn album_artist(&self) -> String {
        self.album_artist
            .clone()
            .filter(|name| !name.trim().is_empty())
            .or_else(|| self.artist.clone())
            .unwrap_or_default()
    }

    fn album_id(&self) -> String {
        format!(
            "{ALBUM}{}{PART}{}",
            self.album_artist(),
            self.album.as_deref().unwrap_or_default()
        )
    }

    fn year(&self) -> Option<ReleaseDate> {
        self.year
            .and_then(|year| ReleaseDate::from_parts(year as i32, 0, 0))
    }

    /// Whether any of the names the row carries holds `needle`, which is already lowercase.
    fn mentions(&self, needle: &str) -> bool {
        [&self.title, &self.artist, &self.album, &self.album_artist]
            .into_iter()
            .flatten()
            .any(|text| text.to_lowercase().contains(needle))
    }
}

#[async_trait]
impl MusicApi for MusicatClient {
    /// Musicat has no public pages to link to, so a link names the track in a scheme of the
    /// app's own, which only this provider reads back. Albums and artists have no id on the
    /// project and get no link.
    fn share_url(&self, kind: MediaKind, id: &str) -> Option<String> {
        matches!(kind, MediaKind::Track).then(|| format!("{}{id}", crate::TRACK_LINK))
    }

    /// The account's profile row, which also proves the kept session still works.
    async fn profile(&self) -> Result<UserProfile> {
        let rows: Vec<ProfileRow> = self
            .rows(
                "profiles",
                &[
                    ("select", "display_name".to_owned()),
                    ("id", format!("eq.{}", self.0.user_id)),
                ],
            )
            .await
            .context("cannot reach the musicat account")?;
        let mut kept = self.0.kept.lock().await;
        let named = rows.into_iter().next().and_then(|row| row.display_name);
        if named.is_some() && named != kept.name {
            kept.name = named;
            if let Err(error) = auth::store(&self.0.slug, &kept) {
                log::warn!("musicat: cannot keep the account's name: {error:#}");
            }
        }
        Ok(UserProfile {
            id: kept.user_id.clone(),
            display_name: kept.label(),
            avatar: None,
        })
    }

    async fn artist(&self, artist_id: &str) -> Result<Artist> {
        let name = artist_id.strip_prefix(ARTIST).unwrap_or(artist_id);
        let rows = self.listing().await?;
        let theirs: Vec<Row> = rows
            .iter()
            .filter(|row| row.album_artist() == name || row.artist.as_deref() == Some(name))
            .cloned()
            .collect();
        if theirs.is_empty() {
            anyhow::bail!("musicat has no artist {name}");
        }
        Ok(Artist {
            name: name.to_owned(),
            cover_large: theirs.first().map(|row| self.cover(&row.id)),
            banner: None,
            biography: None,
            monthly_listeners: None,
            followers: None,
            top_tracks: theirs.iter().map(|row| self.track_of(row)).collect(),
            albums: self.albums_of(&theirs),
            upcoming_release: None,
        })
    }

    async fn artist_profile(&self, artist_id: &str) -> Result<ArtistProfile> {
        let artist = self.artist(artist_id).await?;
        Ok(ArtistProfile {
            name: artist.name,
            cover_large: artist.cover_large,
            biography: None,
        })
    }

    async fn artist_images(&self, _ids: Vec<String>) -> Result<HashMap<String, String>> {
        Ok(HashMap::new())
    }

    /// Musicat's likes are not read yet, so nothing is starred.
    async fn saved_tracks(&self) -> Result<Vec<Track>> {
        Ok(Vec::new())
    }

    async fn all_tracks(&self) -> Result<Vec<Track>> {
        let rows = self.listing().await?;
        Ok(rows.iter().map(|row| self.track_of(row)).collect())
    }

    async fn set_track_saved(&self, _track_id: &str, _saved: bool) -> Result<()> {
        anyhow::bail!("the musicat prototype does not change likes")
    }

    async fn track(&self, track_id: &str) -> Result<Track> {
        Ok(self.track_of(&self.row(track_id).await?))
    }

    async fn playlists(&self) -> Result<Vec<Playlist>> {
        Ok(Vec::new())
    }

    async fn create_playlist(&self, _name: &str) -> Result<String> {
        anyhow::bail!("the musicat prototype has no playlists")
    }

    async fn rename_playlist(&self, _playlist_id: &str, _name: &str) -> Result<()> {
        anyhow::bail!("the musicat prototype has no playlists")
    }

    async fn delete_playlist(&self, _playlist_id: &str) -> Result<()> {
        anyhow::bail!("the musicat prototype has no playlists")
    }

    async fn remove_playlist_from_library(&self, _playlist_id: &str) -> Result<()> {
        anyhow::bail!("the musicat prototype has no playlists")
    }

    async fn add_playlist_to_library(&self, _playlist_id: &str) -> Result<()> {
        anyhow::bail!("the musicat prototype has no playlists")
    }

    async fn add_track_to_playlist(&self, _playlist_id: &str, _track_id: &str) -> Result<()> {
        anyhow::bail!("the musicat prototype has no playlists")
    }

    async fn remove_track_from_playlist(&self, _playlist_id: &str, _track_id: &str) -> Result<()> {
        anyhow::bail!("the musicat prototype has no playlists")
    }

    async fn saved_albums(&self) -> Result<Vec<Album>> {
        Ok(Vec::new())
    }

    async fn all_albums(&self) -> Result<Vec<Album>> {
        let rows = self.listing().await?;
        Ok(self.albums_of(&rows))
    }

    async fn set_album_saved(&self, _album_id: &str, _saved: bool) -> Result<()> {
        anyhow::bail!("the musicat prototype does not change likes")
    }

    async fn saved_artists(&self) -> Result<Vec<SavedArtist>> {
        Ok(Vec::new())
    }

    async fn all_artists(&self) -> Result<Vec<SavedArtist>> {
        let rows = self.listing().await?;
        let mut artists: Vec<SavedArtist> = Vec::new();
        for row in rows.iter() {
            let name = row.album_artist();
            if name.is_empty() || artists.iter().any(|artist| artist.name == name) {
                continue;
            }
            artists.push(SavedArtist {
                id: format!("{ARTIST}{name}"),
                name,
                cover: Some(self.cover(&row.id)),
                added_at: None,
            });
        }
        artists.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(artists)
    }

    async fn set_artist_saved(&self, _artist_id: &str, _saved: bool) -> Result<()> {
        anyhow::bail!("the musicat prototype does not change likes")
    }

    async fn album(&self, album_id: &str) -> Result<AlbumDetail> {
        let rows = self.listing().await?;
        let album = self
            .albums_of(&rows)
            .into_iter()
            .find(|album| album.id == album_id)
            .with_context(|| format!("musicat has no album {album_id}"))?;
        Ok(AlbumDetail {
            tracks: self.album_songs(&rows, album_id),
            album,
            release_at: None,
        })
    }

    async fn album_tracks(&self, album_id: &str) -> Result<Vec<Track>> {
        let rows = self.listing().await?;
        Ok(self.album_songs(&rows, album_id))
    }

    async fn playlist(&self, playlist_id: &str) -> Result<PlaylistDetail> {
        anyhow::bail!("musicat has no playlist {playlist_id}")
    }

    async fn playlist_tracks(&self, _playlist_id: &str) -> Result<Vec<Track>> {
        Ok(Vec::new())
    }

    async fn playlist_covers(&self, _playlist_id: &str, _wanted: usize) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    /// Searches the listing itself, as Musicat Desktop does, since the project has no search
    /// endpoint.
    async fn search(&self, query: &str) -> Result<Vec<Track>> {
        let needle = query.trim().to_lowercase();
        let rows = self.listing().await?;
        Ok(rows
            .iter()
            .filter(|row| !needle.is_empty() && row.mentions(&needle))
            .map(|row| self.track_of(row))
            .collect())
    }

    async fn search_albums(&self, query: &str) -> Result<Vec<Album>> {
        let needle = query.trim().to_lowercase();
        let rows = self.listing().await?;
        Ok(self
            .albums_of(&rows)
            .into_iter()
            .filter(|album| {
                !needle.is_empty()
                    && (album.name.to_lowercase().contains(&needle)
                        || album.artists.to_lowercase().contains(&needle))
            })
            .collect())
    }
}

/// Unix seconds now.
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// Passes a successful response through. A refused token asks for the sign-in again, and any
/// other refusal carries the `{"error": …}` text Musicat answers with.
pub(crate) async fn checked(response: reqwest::Response, what: &str) -> Result<reqwest::Response> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    log::warn!("musicat: {what} answered {status}");
    if status == StatusCode::UNAUTHORIZED {
        return Err(
            anyhow::Error::new(SignInFailure(SignInProblem::Credentials))
                .context("musicat asked to sign in again"),
        );
    }
    let said = response
        .json::<serde_json::Value>()
        .await
        .ok()
        .and_then(|body| {
            let text = body.get("error").or_else(|| body.get("message"))?;
            text.as_str().map(str::to_owned)
        });
    match said {
        Some(said) => Err(anyhow::anyhow!("musicat answered {status}: {said}")),
        None => Err(anyhow::anyhow!("musicat answered {status}")),
    }
}

/// A request that never got an answer, without the address it went to.
pub(crate) fn lost(error: reqwest::Error) -> anyhow::Error {
    anyhow::Error::new(error.without_url()).context("could not reach musicat")
}
