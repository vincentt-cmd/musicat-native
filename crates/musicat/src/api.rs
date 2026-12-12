//! The Musicat account's playlists, kept by the self-hosted Musicat API.
//!
//! The API keeps playlists and nothing else. Each is an ordered list of songs of other services,
//! every one named by its service and that service's own id, with the text the listener saw when
//! adding it, and holding each song once. Every song of a source the API keeps is listed as an
//! outside song of that service, so it can be named to remove or move it. Only a YouTube Music
//! video plays, through the YouTube Music guest engine, and a SoundCloud song is listed but does
//! not play. Every write sends back each song it does not change as it was. A write replaces the
//! whole list against the revision it was read at, so a change made elsewhere in between is
//! refused rather than overwritten.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow};
use async_trait::async_trait;
use music::features::{OutsideInPlaylists, PlaylistOrder};
use music::{
    Album, AlbumDetail, Artist, ArtistProfile, ArtistRef, Ask, Credit, Features, ItemId, MediaKind,
    MusicApi, Playlist, PlaylistDetail, ProviderSession, SavedArtist, Shape, SignInFailure,
    SignInProblem, Throttled, Track, TrackId, UserProfile,
};
use reqwest::header::ACCEPT;
use reqwest::{Client, Method, RequestBuilder, StatusCode};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sound::decode::Decoded;
use uuid::Uuid;

/// How long one request to the API may take, and how long it may take to connect.
const REQUEST_WAIT: Duration = Duration::from_secs(20);
const CONNECT_WAIT: Duration = Duration::from_secs(10);
/// The API's source for a YouTube Music song, and the app's kind for the service it plays from.
const YOUTUBE_MUSIC: &str = "youtube_music";
const YOUTUBE: &str = "youtube";
/// The API's source for a SoundCloud song, and the app's kind for that service.
const SOUNDCLOUD: &str = "soundcloud";
/// The longest text the API keeps, counted in UTF-16 units as it counts them.
const NAME_LENGTH: usize = 200;
const TITLE_LENGTH: usize = 500;
const ARTIST_LENGTH: usize = 200;
const ARTWORK_LENGTH: usize = 2048;
/// The most artists the API keeps for a song, and the most songs for a playlist.
const ARTISTS: usize = 50;
const SONGS: usize = 5000;
/// The most removed rows a session keeps for an Undo, the oldest going first.
const REMOVED: usize = SONGS;

/// A signed-in session of the Musicat account. Its library is its playlists, which hold songs of
/// other services only, so the account's own engine plays nothing.
pub(crate) fn session(account: identity::Account, config: identity::Config) -> ProviderSession {
    let profile = UserProfile {
        id: account.id.clone(),
        display_name: account.label().to_owned(),
        avatar: None,
    };
    let api = AccountApi(Arc::new(Inner {
        account,
        base: config.api,
        rejected: AtomicBool::new(false),
        removed: Mutex::default(),
    }));
    ProviderSession {
        profile,
        features: Features::default()
            .with::<dyn OutsideInPlaylists>(Arc::new(api.clone()))
            .with::<dyn PlaylistOrder>(Arc::new(api.clone())),
        api: Arc::new(api),
        playback: engine::factory(|_| NoSongs),
        shape: Shape::Saved,
        authenticated: true,
    }
}

/// The Musicat API as the signed-in account sees it. Clones share the account.
#[derive(Clone)]
struct AccountApi(Arc<Inner>);

struct Inner {
    account: identity::Account,
    /// The API's base address with no trailing slash.
    base: String,
    /// Whether the sign-in service or the API turned the account's credentials away, which
    /// makes the session stale so the app restores it, or asks for a new sign-in.
    rejected: AtomicBool,
    /// The rows this account's removals took out, kept so an Undo puts a song back exactly as it
    /// was, artist ids included, which the page's [`Track`] does not carry.
    removed: Mutex<Removed>,
}

/// Rows taken out of the account's playlists, each under its playlist, at most [`REMOVED`].
/// A row is handed back only for a song shown exactly as the row shows it, which is what an
/// Undo sends, and is then forgotten.
#[derive(Default)]
struct Removed(VecDeque<(Uuid, Row)>);

/// The account's playlists as `GET /playlists` lists them.
#[derive(Deserialize)]
struct Listing {
    playlists: Vec<Summary>,
}

#[derive(Deserialize)]
struct Summary {
    id: String,
    name: String,
    revision: u32,
    track_count: u32,
    updated_at: String,
}

/// A playlist with its songs, as the API answers for one.
#[derive(Deserialize)]
struct Sheet {
    id: String,
    name: String,
    revision: u32,
    updated_at: String,
    tracks: Vec<Row>,
}

/// One song of a playlist. `source` and `provider_id` are the song's identity, and the rest is
/// the text this playlist keeps for it. It is sent back as it came, less when it was added, which
/// the API keeps by itself.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
struct Row {
    source: String,
    provider_id: String,
    title: String,
    #[serde(default)]
    artists: Vec<Credited>,
    #[serde(default)]
    album: Option<String>,
    #[serde(default)]
    duration_ms: Option<u32>,
    #[serde(default)]
    artwork_url: Option<String>,
    #[serde(default, skip_serializing)]
    added_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
struct Credited {
    name: String,
    #[serde(default)]
    provider_id: Option<String>,
}

/// The body of `PUT /playlists/:id/tracks`.
#[derive(Serialize)]
struct Replace<'a> {
    base_revision: u32,
    tracks: &'a [Row],
}

/// What the API says when it refuses.
#[derive(Default, Deserialize)]
struct Refusal {
    #[serde(default)]
    error: String,
    #[serde(default)]
    message: String,
}

/// The engine of the account's own songs, of which there are none: every song of a playlist plays
/// through its own service's engine.
struct NoSongs;

impl AccountApi {
    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.send(http()?.get(self.url(path))).await
    }

    async fn write<T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: &impl Serialize,
    ) -> Result<T> {
        self.send(http()?.request(method, self.url(path)).json(body))
            .await
    }

    fn removed(&self) -> std::sync::MutexGuard<'_, Removed> {
        self.0
            .removed
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn url(&self, path: &str) -> String {
        format!("{}{path}", self.0.base)
    }

    /// Sends `request` with the account's access token and reads the answer, turning a refusal
    /// into an error that says why.
    async fn send<T: DeserializeOwned>(&self, request: RequestBuilder) -> Result<T> {
        let token = match self.0.account.bearer().await {
            Ok(token) => token,
            // the sign-in has ended, so the app asks for a new one
            Err(error) if identity::Problem::of(&error) == Some(identity::Problem::Refused) => {
                self.0.rejected.store(true, Ordering::Relaxed);
                return Err(error.context(SignInFailure(SignInProblem::Credentials)));
            }
            Err(error) => return Err(error.context("cannot sign in to the musicat api")),
        };
        let response = request
            .header(ACCEPT, "application/json")
            .bearer_auth(token)
            .send()
            .await
            .context("cannot reach the musicat api")?;
        let status = response.status();
        if status.is_success() {
            return response
                .json()
                .await
                .context("cannot read the musicat api's answer");
        }
        if matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN) {
            self.0.rejected.store(true, Ordering::Relaxed);
        }
        let refusal = response.json().await.unwrap_or_default();
        Err(refused(status, refusal))
    }

    async fn sheet(&self, id: Uuid) -> Result<Sheet> {
        self.get(&format!("/playlists/{id}"))
            .await
            .context("cannot read the musicat playlist")
    }

    /// Reads the playlist, lets `change` make its new list of songs, and writes that list
    /// against the revision it read. `None` from `change` leaves the playlist alone.
    async fn rewrite(
        &self,
        playlist_id: &str,
        change: impl FnOnce(Vec<Row>) -> Result<Option<Vec<Row>>>,
    ) -> Result<()> {
        let id = playlist_uuid(playlist_id)?;
        let sheet = self.sheet(id).await?;
        let Some(tracks) = change(sheet.tracks)? else {
            return Ok(());
        };
        anyhow::ensure!(
            tracks.len() <= SONGS,
            "a musicat playlist holds at most {SONGS} songs"
        );
        let _: Sheet = self
            .write(
                Method::PUT,
                &format!("/playlists/{id}/tracks"),
                &Replace {
                    base_revision: sheet.revision,
                    tracks: &tracks,
                },
            )
            .await
            .context("musicat did not save the playlist")?;
        Ok(())
    }

    fn listed(
        &self,
        id: String,
        name: String,
        revision: u32,
        track_count: u32,
        updated_at: &str,
    ) -> Playlist {
        Playlist {
            id: ItemId::provider(id),
            name,
            owner: self.0.account.label().to_owned(),
            owner_id: self.0.account.id.clone(),
            owned: true,
            track_count,
            modified_at: music::iso_8601_to_epoch(Some(updated_at)),
            revision: Some(revision.to_be_bytes().to_vec()),
            ..Playlist::default()
        }
    }

    fn detail(&self, sheet: Sheet) -> PlaylistDetail {
        let tracks: Vec<Track> = sheet.tracks.iter().map(Row::track).collect();
        let count = u32::try_from(tracks.len()).unwrap_or(u32::MAX);
        PlaylistDetail {
            playlist: self.listed(
                sheet.id,
                sheet.name,
                sheet.revision,
                count,
                &sheet.updated_at,
            ),
            tracks,
            continuation: None,
        }
    }
}

#[async_trait]
impl MusicApi for AccountApi {
    /// Stale once the credentials were turned away, so the heartbeat restores the session from
    /// the keychain. A request that only failed to get through leaves it alive.
    fn alive(&self) -> bool {
        !self.0.rejected.load(Ordering::Relaxed)
    }

    fn share_url(&self, _kind: MediaKind, _id: &str) -> Option<String> {
        None
    }

    async fn profile(&self) -> Result<UserProfile> {
        Ok(UserProfile {
            id: self.0.account.id.clone(),
            display_name: self.0.account.label().to_owned(),
            avatar: None,
        })
    }

    async fn artist(&self, _artist_id: &str) -> Result<Artist> {
        anyhow::bail!("the musicat account has no artist pages")
    }

    async fn artist_profile(&self, _artist_id: &str) -> Result<ArtistProfile> {
        anyhow::bail!("the musicat account has no artist pages")
    }

    async fn artist_images(&self, _ids: Vec<String>) -> Result<HashMap<String, String>> {
        Ok(HashMap::new())
    }

    /// The account keeps no liked songs.
    async fn saved_tracks(&self) -> Result<Vec<Track>> {
        Ok(Vec::new())
    }

    async fn set_track_saved(&self, _track_id: &str, _saved: bool) -> Result<()> {
        anyhow::bail!("the musicat account keeps no liked songs")
    }

    async fn track(&self, _track_id: &str) -> Result<Track> {
        anyhow::bail!("the musicat account has no songs of its own")
    }

    async fn credits(&self, _track_id: &str) -> Result<Vec<Credit>> {
        Ok(Vec::new())
    }

    async fn playlists(&self) -> Result<Vec<Playlist>> {
        let listing: Listing = self
            .get("/playlists")
            .await
            .context("cannot list the musicat playlists")?;
        Ok(listing
            .playlists
            .into_iter()
            .map(|summary| {
                self.listed(
                    summary.id,
                    summary.name,
                    summary.revision,
                    summary.track_count,
                    &summary.updated_at,
                )
            })
            .collect())
    }

    /// Makes the playlist under an id chosen here, so a request sent twice makes it once.
    async fn create_playlist(&self, name: &str) -> Result<String> {
        let name = fit(name, NAME_LENGTH);
        anyhow::ensure!(!name.is_empty(), "the playlist needs a name");
        let id = Uuid::new_v4().to_string();
        let sheet: Sheet = self
            .write(
                Method::POST,
                "/playlists",
                &serde_json::json!({ "id": id, "name": name }),
            )
            .await
            .context("musicat did not make the playlist")?;
        Ok(sheet.id)
    }

    async fn rename_playlist(&self, _playlist_id: &str, _name: &str) -> Result<()> {
        anyhow::bail!("the musicat api cannot rename a playlist yet")
    }

    async fn delete_playlist(&self, _playlist_id: &str) -> Result<()> {
        anyhow::bail!("the musicat api cannot delete a playlist yet")
    }

    async fn remove_playlist_from_library(&self, _playlist_id: &str) -> Result<()> {
        anyhow::bail!("every musicat playlist is the account's own")
    }

    async fn add_playlist_to_library(&self, _playlist_id: &str) -> Result<()> {
        anyhow::bail!("every musicat playlist is the account's own")
    }

    /// Songs go in with the text the listener saw, through [`OutsideInPlaylists::add_songs`],
    /// and the account has none of its own to add by id.
    async fn add_track_to_playlist(&self, _playlist_id: &str, _track_id: &str) -> Result<()> {
        anyhow::bail!("the musicat account has no songs of its own")
    }

    fn playlist_repeats(&self) -> bool {
        false
    }

    async fn remove_track_from_playlist(&self, playlist_id: &str, track_id: &str) -> Result<()> {
        self.remove_tracks_from_playlist(playlist_id, &[track_id.to_owned()])
            .await
    }

    async fn remove_tracks_from_playlist(
        &self,
        playlist_id: &str,
        track_ids: &[String],
    ) -> Result<()> {
        let gone: Vec<TrackId> = track_ids
            .iter()
            .map(|id| TrackId::from(id.as_str()))
            .collect();
        let mut taken = Vec::new();
        self.rewrite(playlist_id, |rows| {
            taken = rows
                .iter()
                .filter(|row| row.track_id().is_some_and(|id| gone.contains(&id)))
                .cloned()
                .collect();
            Ok(without(rows, &gone))
        })
        .await?;
        let id = playlist_uuid(playlist_id)?;
        self.removed().keep(id, taken);
        Ok(())
    }

    async fn saved_albums(&self) -> Result<Vec<Album>> {
        Ok(Vec::new())
    }

    async fn set_album_saved(&self, _album_id: &str, _saved: bool) -> Result<()> {
        anyhow::bail!("the musicat account keeps no albums")
    }

    async fn saved_artists(&self) -> Result<Vec<SavedArtist>> {
        Ok(Vec::new())
    }

    async fn set_artist_saved(&self, _artist_id: &str, _saved: bool) -> Result<()> {
        anyhow::bail!("the musicat account keeps no artists")
    }

    async fn album(&self, _album_id: &str) -> Result<AlbumDetail> {
        anyhow::bail!("the musicat account has no album pages")
    }

    async fn album_tracks(&self, _album_id: &str) -> Result<Vec<Track>> {
        anyhow::bail!("the musicat account has no album pages")
    }

    async fn playlist(&self, playlist_id: &str) -> Result<PlaylistDetail> {
        Ok(self.detail(self.sheet(playlist_uuid(playlist_id)?).await?))
    }

    async fn playlist_tracks(&self, playlist_id: &str) -> Result<Vec<Track>> {
        Ok(self.playlist(playlist_id).await?.tracks)
    }

    async fn playlist_covers(&self, playlist_id: &str, wanted: usize) -> Result<Vec<String>> {
        let tracks = self.playlist_tracks(playlist_id).await?;
        Ok(music::distinct_covers(&tracks, wanted))
    }

    async fn search(&self, _query: &str) -> Result<Vec<Track>> {
        anyhow::bail!("the musicat account has no catalog to search")
    }
}

#[async_trait]
impl OutsideInPlaylists for AccountApi {
    fn takes(&self, service: &str) -> bool {
        service == YOUTUBE
    }

    /// Adds the songs in one write. A song the playlist holds already keeps its place, and the
    /// first song refused stops the list there, with the ones before it still going in.
    /// A song shown exactly as a row this session removed from the playlist goes back as that
    /// row, which is how an Undo returns it whole.
    async fn add_songs(&self, playlist_id: &str, tracks: &[Track]) -> Result<()> {
        let id = playlist_uuid(playlist_id)?;
        let mut rows = Vec::with_capacity(tracks.len());
        let mut refused = None;
        for track in tracks {
            let kept = self.removed().find(id, track);
            match kept.map_or_else(|| Row::of(track), Ok) {
                Ok(row) => rows.push(row),
                Err(error) => {
                    refused = Some(error);
                    break;
                }
            }
        }
        if !rows.is_empty() {
            let back = rows.clone();
            self.rewrite(playlist_id, |held| Ok(appended(held, rows)))
                .await?;
            self.removed().forget(id, &back);
        }
        refused.map_or(Ok(()), Err)
    }
}

#[async_trait]
impl PlaylistOrder for AccountApi {
    async fn reorder_playlist(
        &self,
        playlist_id: &str,
        seen: &[String],
        wanted: &[String],
    ) -> Result<()> {
        self.rewrite(playlist_id, |rows| reordered(rows, seen, wanted).map(Some))
            .await
    }
}

#[async_trait]
impl engine::Fetch for NoSongs {
    type Loaded = ();

    fn name(&self) -> &'static str {
        music::MUSICAT_ACCOUNT
    }

    async fn load(&self, _id: &TrackId, _ask: Ask) -> Result<()> {
        anyhow::bail!("the musicat account has no songs of its own to play")
    }

    fn open(&self, _id: &TrackId, _loaded: &(), _at: Duration) -> Option<Decoded> {
        None
    }
}

impl Row {
    /// The app's id for the song: an outside song of the row's service by the service's own id,
    /// whether or not it plays, so it can be named to remove or move it. `None` only for a source
    /// the app does not know.
    fn track_id(&self) -> Option<TrackId> {
        let service = match self.source.as_str() {
            YOUTUBE_MUSIC => YOUTUBE,
            SOUNDCLOUD => SOUNDCLOUD,
            _ => return None,
        };
        (!self.provider_id.is_empty()).then(|| TrackId::outside(service, &self.provider_id))
    }

    /// Whether the song plays: only a YouTube Music song by its exact video id does.
    fn plays(&self) -> bool {
        self.source == YOUTUBE_MUSIC && video_id(&self.provider_id)
    }

    fn track(&self) -> Track {
        let id = self.track_id();
        let artists: Vec<ArtistRef> = self
            .artists
            .iter()
            .map(|artist| ArtistRef {
                name: artist.name.clone(),
                ..ArtistRef::default()
            })
            .collect();
        let line = artists
            .iter()
            .map(|artist| artist.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        Track {
            playable: id.is_some() && self.plays(),
            id,
            name: self.title.clone(),
            artists: line.into(),
            artist_refs: artists.into(),
            album: self.album.clone().unwrap_or_default().into(),
            cover: self.artwork_url.as_deref().map(Into::into),
            duration: Duration::from_millis(self.duration_ms.unwrap_or(0).into()),
            added_at: music::iso_8601_to_epoch(self.added_at.as_deref()),
            ..Track::default()
        }
    }

    /// The row the API takes for an outside YouTube song, with the text the listener sees cut to
    /// what the API keeps. A cover the API would refuse is left out rather than the song. A
    /// SoundCloud song goes back as the row it was read from, so an Undo can return one, but
    /// [`OutsideInPlaylists::takes`] never offers SoundCloud for a new add.
    fn of(track: &Track) -> Result<Self> {
        let Some(TrackId::Outside(song)) = &track.id else {
            anyhow::bail!("a musicat playlist holds only songs of other services");
        };
        let source = match song.service.as_str() {
            YOUTUBE if video_id(&song.id) => YOUTUBE_MUSIC,
            SOUNDCLOUD if !song.id.is_empty() => SOUNDCLOUD,
            _ => {
                anyhow::bail!("a musicat playlist takes only youtube music songs by their video id")
            }
        };
        let title = fit(&track.name, TITLE_LENGTH);
        anyhow::ensure!(
            !title.is_empty(),
            "a song needs its title to go in a musicat playlist"
        );
        let mut artists: Vec<Credited> = track
            .artist_refs
            .iter()
            .map(|artist| fit(&artist.name, ARTIST_LENGTH))
            .filter(|name| !name.is_empty())
            .take(ARTISTS)
            .map(|name| Credited {
                name,
                provider_id: None,
            })
            .collect();
        let line = fit(&track.artists, ARTIST_LENGTH);
        if artists.is_empty() && !line.is_empty() {
            artists.push(Credited {
                name: line,
                provider_id: None,
            });
        }
        let album = fit(&track.album, TITLE_LENGTH);
        let duration_ms = u32::try_from(track.duration.as_millis())
            .ok()
            .filter(|ms| (1..=i32::MAX as u32).contains(ms));
        let artwork_url = track
            .cover
            .as_deref()
            .filter(|cover| artwork(cover))
            .map(str::to_owned);
        Ok(Self {
            source: source.to_owned(),
            provider_id: song.id.clone(),
            title,
            artists,
            album: (!album.is_empty()).then_some(album),
            duration_ms,
            artwork_url,
            added_at: None,
        })
    }

    /// Whether `track` is this row as the playlist's page lists it, leaving out when it was added.
    fn shows(&self, track: &Track) -> bool {
        Track {
            added_at: None,
            ..track.clone()
        } == self.track()
    }

    /// Whether two rows are the same song, which a playlist holds once.
    fn same(&self, other: &Self) -> bool {
        self.source == other.source && self.provider_id == other.provider_id
    }
}

impl Removed {
    /// Keeps `rows` as just removed from `playlist`, each in place of any older copy of it.
    fn keep(&mut self, playlist: Uuid, rows: Vec<Row>) {
        for row in rows {
            self.0
                .retain(|(held, kept)| *held != playlist || !kept.same(&row));
            self.0.push_back((
                playlist,
                Row {
                    added_at: None,
                    ..row
                },
            ));
        }
        while self.0.len() > REMOVED {
            self.0.pop_front();
        }
    }

    /// The row removed from `playlist` that `track` shows exactly, as the page listed it. A
    /// SoundCloud row is never added any other way, so it is matched by its id alone: a page that
    /// went stale after a failed read of the library still names the song the listener removed.
    fn find(&self, playlist: Uuid, track: &Track) -> Option<Row> {
        self.0
            .iter()
            .find(|(held, row)| {
                *held == playlist
                    && match row.source == SOUNDCLOUD {
                        true => row.track_id().is_some() && row.track_id() == track.id,
                        false => row.shows(track),
                    }
            })
            .map(|(_, row)| row.clone())
    }

    /// Forgets the rows of `playlist` that went back in.
    fn forget(&mut self, playlist: Uuid, back: &[Row]) {
        self.0
            .retain(|(held, kept)| *held != playlist || !back.iter().any(|row| row.same(kept)));
    }
}

/// The client every request goes through: no redirects, so the token never follows one, and
/// bounded waits.
fn http() -> Result<&'static Client> {
    static CLIENT: OnceLock<std::result::Result<Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            music::tls::preconfigure(Client::builder())
                .redirect(reqwest::redirect::Policy::none())
                .connect_timeout(CONNECT_WAIT)
                .timeout(REQUEST_WAIT)
                .build()
                .map_err(|error| error.to_string())
        })
        .as_ref()
        .map_err(|error| anyhow!("cannot build the musicat api client: {error}"))
}

/// A playlist id as the API names one, so nothing else ever reaches the request's path.
fn playlist_uuid(id: &str) -> Result<Uuid> {
    Uuid::parse_str(id).context("not a musicat playlist id")
}

/// What a refusal of the API means, as an error a caller can act on.
fn refused(status: StatusCode, refusal: Refusal) -> anyhow::Error {
    let said = anyhow!(
        "the musicat api answered {status}: {} {}",
        refusal.error,
        refusal.message
    );
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
            said.context(SignInFailure(SignInProblem::Credentials))
        }
        StatusCode::NOT_FOUND => said.context("musicat has no such playlist"),
        StatusCode::CONFLICT => {
            said.context("the playlist changed somewhere else, so nothing was saved")
        }
        StatusCode::TOO_MANY_REQUESTS => said.context(Throttled),
        _ => said,
    }
}

/// `rows` with `added` at the end, each song the list holds already left where it is. `None`
/// when nothing is new.
fn appended(mut rows: Vec<Row>, added: Vec<Row>) -> Option<Vec<Row>> {
    let held = rows.len();
    for row in added {
        if !rows.iter().any(|kept| kept.same(&row)) {
            rows.push(row);
        }
    }
    (rows.len() > held).then_some(rows)
}

/// `rows` without the songs `gone` names. `None` when it names none of them.
fn without(mut rows: Vec<Row>, gone: &[TrackId]) -> Option<Vec<Row>> {
    let held = rows.len();
    rows.retain(|row| row.track_id().is_none_or(|id| !gone.contains(&id)));
    (rows.len() < held).then_some(rows)
}

/// `rows` in the order `wanted` names them. It refuses when the playlist no longer lists exactly
/// `seen`, or holds a song of a source the app does not know, whose place `wanted` could not say.
fn reordered(rows: Vec<Row>, seen: &[String], wanted: &[String]) -> Result<Vec<Row>> {
    let mut named = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(id) = row.track_id() else {
            anyhow::bail!(
                "a musicat playlist with a song of an unknown source cannot be reordered"
            );
        };
        named.push((id.to_string(), row));
    }
    anyhow::ensure!(
        named.iter().map(|(id, _)| id).eq(seen.iter()),
        "the musicat playlist changed somewhere else, so the order was not saved"
    );
    anyhow::ensure!(
        wanted.len() == named.len(),
        "the new order does not name the playlist's songs"
    );
    let mut by_id: HashMap<String, Row> = named.into_iter().collect();
    wanted
        .iter()
        .map(|id| {
            by_id
                .remove(id)
                .context("the new order does not name the playlist's songs")
        })
        .collect()
}

/// Text as the API keeps it: no control characters, trimmed, and at most `limit` UTF-16 units.
fn fit(text: &str, limit: usize) -> String {
    let mut units = 0;
    let text: String = text
        .trim()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take_while(|c| {
            units += c.len_utf16();
            units <= limit
        })
        .collect();
    text.trim().to_owned()
}

/// Whether the API takes `url` as a song's artwork.
fn artwork(url: &str) -> bool {
    url.encode_utf16().count() <= ARTWORK_LENGTH
        && url.strip_prefix("https://").is_some_and(|rest| {
            !rest.is_empty() && !rest.chars().any(|c| c.is_whitespace() || c.is_control())
        })
}

/// Whether `id` has the form of a YouTube video id.
fn video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(source: &str, id: &str) -> Row {
        Row {
            source: source.to_owned(),
            provider_id: id.to_owned(),
            title: format!("song {id}"),
            artists: Vec::new(),
            album: None,
            duration_ms: None,
            artwork_url: None,
            added_at: Some("2026-12-01T00:00:00.000Z".to_owned()),
        }
    }

    fn ids(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|row| row.provider_id.as_str()).collect()
    }

    fn named(id: &str) -> String {
        TrackId::outside(YOUTUBE, id).to_string()
    }

    /// Only a YouTube Music video id plays, through the YouTube guest engine. A SoundCloud song
    /// keeps its own service's id, never passed off as a YouTube song, and does not play.
    #[test]
    fn only_a_youtube_music_video_plays() {
        let youtube = row(YOUTUBE_MUSIC, "dQw4w9WgXcQ").track();
        assert_eq!(youtube.id, Some(TrackId::outside(YOUTUBE, "dQw4w9WgXcQ")));
        assert!(youtube.playable);
        let soundcloud = row(SOUNDCLOUD, "dQw4w9WgXcQ").track();
        assert_eq!(
            soundcloud.id,
            Some(TrackId::outside(SOUNDCLOUD, "dQw4w9WgXcQ"))
        );
        assert!(!soundcloud.playable);
        let odd = row(YOUTUBE_MUSIC, "not a video").track();
        assert_eq!(odd.id, Some(TrackId::outside(YOUTUBE, "not a video")));
        assert!(!odd.playable);
        assert_eq!(row("bandcamp", "1").track().id, None);
    }

    /// A playlist mixing both sources is named whole by the ids its page shows, so a SoundCloud
    /// song can be removed or moved, and every song keeps its source and its text.
    #[test]
    fn a_mixed_playlist_removes_and_reorders_by_the_ids_it_shows() {
        let mut soundcloud = row(SOUNDCLOUD, "293:track/1");
        soundcloud.album = Some("Tape".to_owned());
        soundcloud.artwork_url = Some("https://i1.sndcdn.com/a.jpg".to_owned());
        let rows = vec![soundcloud.clone(), row(YOUTUBE_MUSIC, "aaaaaaaaaaa")];
        let shown: Vec<String> = rows
            .iter()
            .map(|row| row.track().id.unwrap().to_string())
            .collect();
        let wanted = [shown[1].clone(), shown[0].clone()];
        let moved = reordered(rows.clone(), &shown, &wanted).unwrap();
        assert_eq!(ids(&moved), ["aaaaaaaaaaa", "293:track/1"]);
        assert_eq!(moved[1], soundcloud);
        let gone = [TrackId::from(shown[0].as_str())];
        assert_eq!(ids(&without(rows, &gone).unwrap()), ["aaaaaaaaaaa"]);
    }

    /// A write sends back every song it does not change, including one that does not play, and
    /// never the date the API keeps by itself.
    #[test]
    fn a_song_that_does_not_play_survives_every_write() {
        let rows = vec![row(SOUNDCLOUD, "123"), row(YOUTUBE_MUSIC, "aaaaaaaaaaa")];
        let added = appended(rows.clone(), vec![row(YOUTUBE_MUSIC, "bbbbbbbbbbb")]).unwrap();
        assert_eq!(ids(&added), ["123", "aaaaaaaaaaa", "bbbbbbbbbbb"]);
        let left = without(
            rows,
            &[
                TrackId::outside(YOUTUBE, "aaaaaaaaaaa"),
                TrackId::from("123"),
            ],
        )
        .unwrap();
        assert_eq!(ids(&left), ["123"]);
        let sent = serde_json::to_value(&left[0]).unwrap();
        assert!(sent.get("added_at").is_none());
    }

    /// The API holds each song once, so a song already in keeps its place and a write that
    /// changes nothing is not sent.
    #[test]
    fn a_song_goes_in_once() {
        let rows = vec![row(YOUTUBE_MUSIC, "aaaaaaaaaaa")];
        assert_eq!(
            appended(rows.clone(), vec![row(YOUTUBE_MUSIC, "aaaaaaaaaaa")]),
            None
        );
        let added = appended(
            rows.clone(),
            vec![
                row(YOUTUBE_MUSIC, "bbbbbbbbbbb"),
                row(YOUTUBE_MUSIC, "bbbbbbbbbbb"),
            ],
        )
        .unwrap();
        assert_eq!(ids(&added), ["aaaaaaaaaaa", "bbbbbbbbbbb"]);
        assert_eq!(
            without(rows, &[TrackId::outside(YOUTUBE, "ccccccccccc")]),
            None
        );
    }

    #[test]
    fn a_reorder_lands_only_on_the_list_the_listener_saw() {
        let rows = vec![
            row(YOUTUBE_MUSIC, "aaaaaaaaaaa"),
            row(YOUTUBE_MUSIC, "bbbbbbbbbbb"),
        ];
        let seen = [named("aaaaaaaaaaa"), named("bbbbbbbbbbb")];
        let wanted = [named("bbbbbbbbbbb"), named("aaaaaaaaaaa")];
        let moved = reordered(rows.clone(), &seen, &wanted).unwrap();
        assert_eq!(ids(&moved), ["bbbbbbbbbbb", "aaaaaaaaaaa"]);
        assert!(reordered(rows.clone(), &wanted, &seen).is_err());
        assert!(reordered(rows.clone(), &seen, &[named("aaaaaaaaaaa")]).is_err());
        assert!(reordered(rows, &seen, &[named("aaaaaaaaaaa"), named("aaaaaaaaaaa")]).is_err());
        let unknown = vec![row("bandcamp", "1"), row(YOUTUBE_MUSIC, "aaaaaaaaaaa")];
        assert!(reordered(unknown, &[], &[]).is_err());
    }

    /// Text is cut by the UTF-16 units the API counts, never inside a character.
    #[test]
    fn text_fits_what_the_api_keeps() {
        assert_eq!(fit("  a\u{0}b\n ", 10), "a b");
        assert_eq!(fit("😀😀", 3), "😀");
        assert_eq!(fit(&"x".repeat(250), NAME_LENGTH).len(), NAME_LENGTH);
    }

    /// An Undo puts a removed SoundCloud song back as the row it was, still not playing.
    #[test]
    fn an_undo_puts_a_soundcloud_song_back_as_it_was() {
        let mut kept = row(SOUNDCLOUD, "293:track/1");
        kept.artists = vec![Credited {
            name: "Someone".to_owned(),
            provider_id: None,
        }];
        kept.album = Some("Tape".to_owned());
        kept.duration_ms = Some(3000);
        kept.artwork_url = Some("https://i1.sndcdn.com/a.jpg".to_owned());
        let shown = kept.track();
        let back = Row::of(&shown).unwrap();
        assert_eq!(
            back,
            Row {
                added_at: None,
                ..kept
            }
        );
        assert!(!back.track().playable);
    }

    /// An Undo hands back the removed row whole, artist ids included, but only for the song
    /// shown as the row was (a SoundCloud song by its id alone), only in its own playlist, and
    /// only once.
    #[test]
    fn an_undo_keeps_the_artist_ids_of_the_removed_row() {
        let playlist = Uuid::from_u128(1);
        let mut kept = row(SOUNDCLOUD, "293:track/1");
        kept.artists = vec![Credited {
            name: "Someone".to_owned(),
            provider_id: Some("soundcloud:users:42".to_owned()),
        }];
        let shown = kept.track();
        assert_eq!(shown.artist_refs[0].id, None);
        let mut removed = Removed::default();
        removed.keep(playlist, vec![kept.clone()]);

        assert_eq!(removed.find(Uuid::from_u128(2), &shown), None);
        let stale = Track {
            name: "Other title".to_owned(),
            ..shown.clone()
        };
        let other = Track {
            id: Some(TrackId::outside(SOUNDCLOUD, "293:track/2")),
            ..shown.clone()
        };
        assert_eq!(removed.find(playlist, &other), None);
        assert_eq!(removed.find(Uuid::from_u128(2), &stale), None);
        let stale_back = removed.find(playlist, &stale).unwrap();
        assert_eq!(
            stale_back.artists[0].provider_id.as_deref(),
            Some("soundcloud:users:42")
        );
        let back = removed.find(playlist, &shown).unwrap();
        assert_eq!(
            back,
            Row {
                added_at: None,
                ..kept
            }
        );
        removed.forget(playlist, &[back]);
        assert_eq!(removed.find(playlist, &shown), None);

        let video = row(YOUTUBE_MUSIC, "aaaaaaaaaaa");
        removed.keep(playlist, vec![video.clone()]);
        let renamed = Track {
            name: "Other title".to_owned(),
            ..video.track()
        };
        assert_eq!(removed.find(playlist, &renamed), None);
        assert!(removed.find(playlist, &video.track()).is_some());
    }

    #[test]
    fn only_a_youtube_song_with_a_title_goes_in() {
        let mut track = Track {
            id: Some(TrackId::outside(YOUTUBE, "aaaaaaaaaaa")),
            name: "Song".to_owned(),
            artists: "Someone".into(),
            cover: Some("http://example.com/cover.jpg".into()),
            duration: Duration::from_secs(3),
            ..Track::default()
        };
        let made = Row::of(&track).unwrap();
        assert_eq!(made.source, YOUTUBE_MUSIC);
        assert_eq!(made.artists[0].name, "Someone");
        assert_eq!(made.duration_ms, Some(3000));
        assert_eq!(made.artwork_url, None);
        track.name = " ".to_owned();
        assert!(Row::of(&track).is_err());
        track.name = "Song".to_owned();
        track.id = Some(TrackId::outside("tidal", "aaaaaaaaaaa"));
        assert!(Row::of(&track).is_err());
        track.id = Some(TrackId::from("upload"));
        assert!(Row::of(&track).is_err());
    }

    #[test]
    fn a_playlist_id_never_reaches_the_path_unchecked() {
        assert!(playlist_uuid("../me").is_err());
        assert!(playlist_uuid("2f1c2a4e-8b0a-4d3e-9a43-0f6f1f0a9b11").is_ok());
    }
}
