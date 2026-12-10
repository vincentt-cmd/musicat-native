use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result};
use async_trait::async_trait;
use music::vault::Shelf;
use music::{
    Album, AlbumDetail, Artist, ArtistCatalogue, ArtistProfile, ArtistRef, HomeFeed, ItemId,
    MediaKind, MusicApi, Playlist, PlaylistDetail, ReleaseDate, SavedArtist, SignInFailure,
    SignInProblem, Track, TrackId, UserProfile,
};
use reqwest::header::AUTHORIZATION;
use reqwest::{Method, StatusCode};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::auth::{self, Credentials};

/// The header a Supabase project reads the publishable key from.
pub(crate) const APIKEY: &str = "apikey";
/// The columns Musicat Desktop lists a track with, which row-level security lets any signed-in
/// account read for the tracks it may see.
pub(crate) const COLUMNS: &str = "id,title,artist,album_artist,album,track_no,disc_no,duration,format,\
                       lossless,sample_rate,bit_depth,bitrate,explicit,year,created_at";
/// The artist credits a track row embeds, which a project with artist profiles keeps.
const CREDITS: &str = "track_artists(role,position,artist_id,credited_as)";
/// How many rows one listing request asks for, the page Musicat Desktop reads by.
const PAGE: usize = 1000;
/// How many ids one lookup of tracks by id sends, which keeps its address well under any limit.
const BY_ID: usize = 100;
/// How long a listing is reused before the project is asked again.
const LISTING_AGE: Duration = Duration::from_secs(60);
/// How long before an access token runs out it is swapped for a fresh one.
const TOKEN_MARGIN: i64 = 60;
/// What an album id starts with. Musicat keeps no album rows, so an album is made from the
/// names its tracks carry.
const ALBUM: &str = "al:";
/// What the id of an artist starts with on a project without artist profiles, ahead of the
/// name its tracks credit.
pub(crate) const ARTIST: &str = "ar:";
/// What the id of an artist Musicat keeps a profile of starts with, ahead of the profile's
/// stable id, which outlives renames, splits and corrections.
pub(crate) const PROFILE: &str = "ma:";
/// What the id of an artist of another service starts with, ahead of the service, its own id
/// for the artist (empty when it gave none) and the name, parted by [`PART`].
pub(crate) const OUTSIDE: &str = "ox:";
/// What parts the pieces of an album id or an outside artist id.
pub(crate) const PART: char = '\u{1f}';
/// Whether the project keeps artist credits: not asked yet, yes, or no.
const CREDITS_UNKNOWN: u8 = 0;
const CREDITS_KEPT: u8 = 1;
const CREDITS_NONE: u8 = 2;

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
    email: String,
    /// The sign-in as it is kept, tokens included. Held across a refresh so only one runs.
    kept: tokio::sync::Mutex<Credentials>,
    /// The last listing of every track the account may see, and when it was read.
    listing: Mutex<Option<(Instant, Arc<Vec<Row>>)>>,
    /// Set once the project has answered that it has no `add_playlist_item` function, so the
    /// adds after it go straight to the table.
    no_item_call: AtomicBool,
    /// Set once the project has answered that it keeps no songs of other services in
    /// playlists, so they are not asked for again.
    no_externals: AtomicBool,
    /// Whether the profile last read says this account is the library's owner. Only decides
    /// what is offered: the project checks the owner again on every change.
    owner: AtomicBool,
    /// Where the account's songs are kept, once an engine has started with a vault.
    shelf: Mutex<Option<Shelf>>,
    /// Set as the account signs out, after which nothing more of it is kept.
    left: AtomicBool,
    /// Whether the project keeps artist credits, asked once a session.
    credits: AtomicU8,
}

/// The media function served no address for a track, because it is gone or this account may no
/// longer play it. A kept copy of it is let go.
#[derive(Debug)]
pub(crate) struct Unserved(pub String);

impl std::fmt::Display for Unserved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "musicat has no track {}, or it is not shared", self.0)
    }
}

impl std::error::Error for Unserved {}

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
    /// When the song was uploaded, as Supabase writes the time.
    pub created_at: Option<String>,
    /// Who the song is credited to, by artist profile, on a project that keeps profiles.
    track_artists: Vec<Credit>,
}

/// One artist credit of a track: the role (`primary` for the track's artist, `album` for the
/// album's), its place among credits of the role, the profile and the name the song carried.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Credit {
    role: String,
    position: i32,
    pub artist_id: String,
    pub credited_as: String,
}

/// Where one track plays from, as the media function's `play-batch` answers. Both addresses are
/// signed and stop working after six hours.
#[derive(Clone, Debug)]
pub(crate) struct Link {
    pub audio: String,
    /// The bit rate of the Opus copy `audio` is, in kilobits a second, or `None` when `audio` is
    /// the upload itself.
    pub copy: Option<u32>,
}

/// One link as the media function writes it, checked into a [`Link`] by [`Client::link`].
#[derive(Deserialize)]
struct Served {
    audio: String,
    /// Whether `audio` is the upload rather than an Opus copy. The media function calls the
    /// upload `lossless`, though it can be a lossy file.
    lossless: bool,
    #[serde(default)]
    kbps: Option<u32>,
}

/// What `play-batch` answers. `links` is required, so an answer without it is an error rather
/// than one that serves nothing.
#[derive(Deserialize)]
struct Links {
    links: HashMap<String, Served>,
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
    #[serde(default)]
    role: Option<String>,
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
            email: credentials.email.clone(),
            kept: tokio::sync::Mutex::new(credentials.clone()),
            listing: Mutex::new(None),
            no_item_call: AtomicBool::new(false),
            no_externals: AtomicBool::new(false),
            owner: AtomicBool::new(false),
            shelf: Mutex::new(None),
            left: AtomicBool::new(false),
            credits: AtomicU8::new(CREDITS_UNKNOWN),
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

    /// Ends the session of the account `slug` in this process and removes the songs it kept in
    /// the cache: a keep still arriving is refused at once, and the files go off the main
    /// thread. Other accounts' caches are not touched. Its downloads stay, sealed under this
    /// account.
    pub fn sign_out(slug: &str) {
        // the kept sign-in names the account when this run never opened it
        let held = Self::kept(slug);
        Self::close(slug);
        let Some(client) = held else {
            return;
        };
        client.0.left.store(true, Ordering::SeqCst);
        let shelf = client
            .0
            .shelf
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .or_else(|| {
                music::vault::Vault::shared()
                    .map(|vault| vault.shelf("musicat").within(client.identity()))
            });
        // this account's cache alone, refused to every keep still in flight from here on
        if let Some(shelf) = shelf {
            shelf.forget_cache();
        }
    }

    /// The shelf this account's songs are kept on, for the engine that starts now. `None` once
    /// the account has signed out.
    pub(crate) fn shelf_in(&self, vault: Option<&Arc<music::vault::Vault>>) -> Option<Shelf> {
        if self.left() {
            return None;
        }
        let shelf = vault.map(|vault| vault.shelf("musicat").within(self.identity()))?;
        *self.0.shelf.lock().unwrap_or_else(PoisonError::into_inner) = Some(shelf.clone());
        Some(shelf)
    }

    /// Whether the account has signed out, so nothing more of it may be kept.
    pub(crate) fn left(&self) -> bool {
        self.0.left.load(Ordering::SeqCst)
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
    /// about to run out. A refresh runs on a task of its own, so a caller that stops waiting,
    /// such as an upload the queue halts, never cuts one short after the service spent the old
    /// refresh token.
    async fn token(&self) -> Result<String> {
        {
            let kept = self.0.kept.lock().await;
            if kept.expires_at - now() > TOKEN_MARGIN {
                return Ok(kept.access_token.clone());
            }
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return self.refreshed().await;
        };
        let this = self.clone();
        runtime
            .spawn(async move { this.refreshed().await })
            .await
            .context("the musicat token refresh stopped")?
    }

    /// The access token held, while it still works without a refresh, for a read nobody asked
    /// for yet that would rather not happen than renew the sign-in.
    pub(crate) async fn held_token(&self) -> Option<String> {
        let kept = self.0.kept.lock().await;
        (kept.expires_at - now() > TOKEN_MARGIN).then(|| kept.access_token.clone())
    }

    /// The access token after a refresh, unless another caller refreshed it while this one
    /// waited. The fresh pair is written to disk before it is used, since the old refresh token
    /// is spent.
    async fn refreshed(&self) -> Result<String> {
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
        let replaced = std::mem::replace(&mut kept.refresh_token, granted.refresh_token);
        kept.expires_at = now() + granted.expires_in;
        kept.access_token = granted.access_token;
        if let Err(error) = auth::store_after(&self.0.slug, &replaced, &kept) {
            log::warn!("musicat: cannot keep the refreshed session: {error:#}");
        }
        Ok(kept.access_token.clone())
    }

    /// Reads rows of `table` through PostgREST, which answers only what row-level security
    /// lets this account see.
    pub(crate) async fn rows<T: DeserializeOwned>(
        &self,
        table: &str,
        query: &[(&str, String)],
    ) -> Result<Vec<T>> {
        self.rows_as(table, query, None).await
    }

    /// Reads rows as [`Self::rows`] does, with `token` when given instead of one renewed as
    /// needed, so the read fails rather than renews the sign-in once that token runs out.
    pub(crate) async fn rows_as<T: DeserializeOwned>(
        &self,
        table: &str,
        query: &[(&str, String)],
        token: Option<&str>,
    ) -> Result<Vec<T>> {
        self.send_as(Method::GET, table, query, None, None, token)
            .await?
            .json()
            .await
            .with_context(|| format!("cannot read what musicat answered for {table}"))
    }

    /// Sends one PostgREST request as this account: `path` under `/rest/v1`, with an optional
    /// json body and `Prefer` header. A refusal comes back as a [`Refused`] in the error.
    pub(crate) async fn send(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<serde_json::Value>,
        prefer: Option<&str>,
    ) -> Result<reqwest::Response> {
        self.send_as(method, path, query, body, prefer, None).await
    }

    /// Sends a request as [`Self::send`] does, with `token` when given instead of one renewed
    /// as needed.
    async fn send_as(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<serde_json::Value>,
        prefer: Option<&str>,
        token: Option<&str>,
    ) -> Result<reqwest::Response> {
        let token = match token {
            Some(token) => token.to_owned(),
            None => self.token().await?,
        };
        let mut request = self
            .0
            .http
            .request(method, format!("{}/rest/v1/{path}", self.0.server))
            .query(query)
            .header(APIKEY, &self.0.key)
            .header(AUTHORIZATION, format!("Bearer {token}"));
        if let Some(prefer) = prefer {
            request = request.header("Prefer", prefer);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        checked(request.send().await.map_err(lost)?, path).await
    }

    /// Whether the project may have the `add_playlist_item` function.
    pub(crate) fn has_item_call(&self) -> bool {
        !self.0.no_item_call.load(Ordering::Relaxed)
    }

    /// Where it is noted that the project has no `add_playlist_item` function.
    pub(crate) fn item_call_missing(&self) -> &AtomicBool {
        &self.0.no_item_call
    }

    /// Whether the project may keep songs of other services in playlists.
    pub(crate) fn has_externals(&self) -> bool {
        !self.0.no_externals.load(Ordering::Relaxed)
    }

    /// Where it is noted that the project keeps no songs of other services in playlists.
    pub(crate) fn externals_missing(&self) -> &AtomicBool {
        &self.0.no_externals
    }

    /// Whether the account is the library's owner, as its profile said when last read.
    pub(crate) fn owner(&self) -> bool {
        self.0.owner.load(Ordering::Relaxed)
    }

    /// The id of the signed-in account.
    pub(crate) fn user_id(&self) -> &str {
        &self.0.user_id
    }

    /// The email the account signs in with.
    pub(crate) fn email(&self) -> &str {
        &self.0.email
    }

    pub(crate) fn server(&self) -> &str {
        &self.0.server
    }

    pub(crate) fn key(&self) -> &str {
        &self.0.key
    }

    /// An access token that still works, bought with the refresh token when needed.
    pub(crate) async fn access_token(&self) -> Result<String> {
        self.token().await
    }

    /// Takes the tokens of a fresh sign-in of the same account as the ones to use from now on,
    /// and keeps them on disk while this session is still the one kept there.
    pub(crate) async fn adopt(&self, fresh: Credentials) {
        let mut kept = self.0.kept.lock().await;
        let replaced = std::mem::replace(&mut kept.refresh_token, fresh.refresh_token);
        kept.access_token = fresh.access_token;
        kept.expires_at = fresh.expires_at;
        if let Err(error) = auth::store_after(&self.0.slug, &replaced, &kept) {
            log::warn!("musicat: cannot keep the new session: {error:#}");
        }
    }

    /// What the account is called where a name is shown.
    pub(crate) async fn label(&self) -> String {
        self.0.kept.lock().await.label()
    }

    /// Calls the `media` function with `body`, the one endpoint Musicat's clients ask for
    /// links and lyrics.
    pub(crate) async fn media(&self, body: serde_json::Value) -> Result<reqwest::Response> {
        self.function("media", body).await
    }

    /// Calls the project's edge function `name` with `body`, as this account.
    pub(crate) async fn function(
        &self,
        name: &str,
        body: serde_json::Value,
    ) -> Result<reqwest::Response> {
        let token = self.token().await?;
        self.0
            .http
            .post(format!("{}/functions/v1/{name}", self.0.server))
            .header(APIKEY, &self.0.key)
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .json(&body)
            .send()
            .await
            .map_err(lost)
    }

    /// Where track `id` plays from at `tier`, signed for this account: the Opus copy nearest
    /// that tier's bit rate, or the upload for the original tier or a track with no copy. The
    /// media function leaves out a track the account may not see, which reads here as an error.
    pub(crate) async fn link(&self, id: &str, tier: &str) -> Result<Link> {
        let body = serde_json::json!({
            "action": "play-batch",
            "trackIds": [id],
            "quality": tier,
        });
        let response = checked(self.media(body).await?, "play-batch").await?;
        let mut answer: Links = response
            .json()
            .await
            .context("cannot read the musicat links")?;
        let served = answer
            .links
            .remove(id)
            .ok_or_else(|| Unserved(id.to_owned()))?;
        let copy = match (served.lossless, served.kbps) {
            (true, _) => None,
            (false, Some(kbps)) if kbps > 0 => Some(kbps),
            (false, _) => {
                anyhow::bail!("musicat served a copy of {id} at {tier} without its bit rate")
            }
        };
        Ok(Link {
            audio: served.audio,
            copy,
        })
    }

    /// Every track the account may see, in the order of their ids, read a page at a time.
    pub(crate) async fn listing(&self) -> Result<Arc<Vec<Row>>> {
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
        let columns = self.columns().await;
        let mut rows: Vec<Row> = Vec::new();
        loop {
            let page: Vec<Row> = self
                .rows(
                    "tracks",
                    &[
                        ("select", columns.clone()),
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

    /// The columns a track row is read with: [`COLUMNS`], and the artist credits when the
    /// project keeps them. Whether it does is asked once a session; a project without the table,
    /// or one that forbids reading it, has none, while an unreachable or busy one is asked again
    /// next time.
    pub(crate) async fn columns(&self) -> String {
        self.columns_as(None).await
    }

    /// The columns as [`Self::columns`] answers them, asking with `token` when given.
    pub(crate) async fn columns_as(&self, token: Option<&str>) -> String {
        let kept = match self.0.credits.load(Ordering::Relaxed) {
            CREDITS_KEPT => true,
            CREDITS_NONE => false,
            _ => {
                let asked = self
                    .rows_as::<serde_json::Value>(
                        "track_artists",
                        &[
                            ("select", "artist_id".to_owned()),
                            ("limit", "1".to_owned()),
                        ],
                        token,
                    )
                    .await;
                match asked {
                    Ok(_) => {
                        self.0.credits.store(CREDITS_KEPT, Ordering::Relaxed);
                        true
                    }
                    Err(error)
                        if Refused::of(&error)
                            .is_some_and(|refused| refused.missing() || refused.forbidden()) =>
                    {
                        self.0.credits.store(CREDITS_NONE, Ordering::Relaxed);
                        false
                    }
                    Err(error) => {
                        log::warn!("musicat: cannot ask for artist credits: {error:#}");
                        false
                    }
                }
            }
        };
        match kept {
            true => format!("{COLUMNS},{CREDITS}"),
            false => COLUMNS.to_owned(),
        }
    }

    /// Drops the last listing, so the next one reads a song added since.
    pub(crate) fn forget_listing(&self) {
        *self
            .0
            .listing
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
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
                &[("select", self.columns().await), ("id", format!("eq.{id}"))],
            )
            .await?;
        found
            .into_iter()
            .next()
            .with_context(|| format!("musicat has no track {id}, or it is not shared"))
    }

    /// The public cover of a track, which the `cover` function serves for shared tracks without
    /// a token, so the address stays the same from one launch to the next.
    pub(crate) fn cover(&self, id: &str) -> String {
        format!("{}/functions/v1/cover?id={id}", self.0.server)
    }

    pub(crate) fn track_of(&self, row: &Row) -> Track {
        let artist = row.artist.clone().unwrap_or_default();
        let album_artist = row.album_artist();
        // The artist link opens the song's own artist, so a compilation's song does not open
        // "Various Artists". A credit that starts with the album artist, as "A feat. B" on A's
        // album does, opens the album artist, whose page holds the song.
        let page = match artist
            .to_lowercase()
            .starts_with(&album_artist.to_lowercase())
        {
            true => album_artist.clone(),
            false => artist.clone(),
        };
        Track {
            id: Some(TrackId::Provider(row.id.clone())),
            name: row.title.clone().unwrap_or_default(),
            playable: true,
            artist_refs: match row.credited("primary").as_slice() {
                [] => vec![ArtistRef {
                    name: artist.clone(),
                    id: (!page.trim().is_empty())
                        .then(|| ItemId::provider(format!("{ARTIST}{page}"))),
                    channel: false,
                }],
                credits => credits.iter().map(|credit| credit.artist_ref()).collect(),
            }
            .into(),
            artists: artist.into(),
            album: row.album.clone().unwrap_or_default().into(),
            album_id: Some(ItemId::provider(row.album_id())),
            album_artist: album_artist.into(),
            cover: Some(self.cover(&row.id).into()),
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
    pub(crate) fn albums_of(&self, rows: &[Row]) -> Vec<Album> {
        let mut albums: Vec<Album> = Vec::new();
        for row in rows {
            let id = ItemId::provider(row.album_id());
            match albums.iter_mut().find(|album| album.id == id) {
                Some(album) => album.track_count += 1,
                None => {
                    let artist = row.album_artist();
                    albums.push(Album {
                        id,
                        name: row.album.clone().unwrap_or_default(),
                        artist_refs: match row.credited("album").as_slice() {
                            [] => vec![ArtistRef {
                                name: artist.clone(),
                                id: Some(ItemId::provider(format!("{ARTIST}{artist}"))),
                                channel: false,
                            }],
                            credits => credits.iter().map(|credit| credit.artist_ref()).collect(),
                        },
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

impl Credit {
    pub(crate) fn artist_ref(&self) -> ArtistRef {
        ArtistRef {
            name: self.credited_as.clone(),
            id: Some(ItemId::provider(format!("{PROFILE}{}", self.artist_id))),
            channel: false,
        }
    }
}

impl Row {
    /// The track's own artist as the row names it.
    pub(crate) fn artist(&self) -> Option<&str> {
        self.artist.as_deref()
    }

    /// The credits of `role`, in their order.
    pub(crate) fn credited(&self, role: &str) -> Vec<&Credit> {
        let mut credits: Vec<&Credit> = self
            .track_artists
            .iter()
            .filter(|credit| credit.role == role && !credit.artist_id.is_empty())
            .collect();
        credits.sort_by_key(|credit| credit.position);
        credits
    }

    /// Whether any credit of the row names the profile `artist_id`.
    pub(crate) fn credits(&self, artist_id: &str) -> bool {
        self.track_artists
            .iter()
            .any(|credit| credit.artist_id == artist_id)
    }

    /// The name the row credits the profile `artist_id` by, the track's own credit first.
    pub(crate) fn credited_name(&self, artist_id: &str) -> Option<&str> {
        let mut credits: Vec<&Credit> = self
            .track_artists
            .iter()
            .filter(|credit| credit.artist_id == artist_id)
            .collect();
        credits.sort_by_key(|credit| (credit.role != "primary", credit.position));
        credits.first().map(|credit| credit.credited_as.as_str())
    }

    pub(crate) fn length(&self) -> Option<Duration> {
        self.duration
            .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
            .map(Duration::from_secs_f64)
    }

    /// Who the album is credited to, which is the track's own artist when the row names no
    /// album artist.
    pub(crate) fn album_artist(&self) -> String {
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

    /// Whether every word of `needle`, which is already lowercase, is in one of the names the
    /// row carries, as Musicat Desktop matches: `coffee beabadoobee` finds the song by its title
    /// and its artist together.
    fn mentions(&self, needle: &str) -> bool {
        let names: Vec<String> = [&self.title, &self.artist, &self.album, &self.album_artist]
            .into_iter()
            .flatten()
            .map(|text| text.to_lowercase())
            .collect();
        every_word(needle, &names)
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

    /// Musicat keeps no credits beyond a track's artist yet.
    async fn credits(&self, _track_id: &str) -> Result<Vec<music::Credit>> {
        Ok(Vec::new())
    }

    /// The account's profile row, which also proves the kept session still works.
    async fn home(&self) -> Result<HomeFeed> {
        self.home_feed().await
    }

    async fn profile(&self) -> Result<UserProfile> {
        let rows: Vec<ProfileRow> = self
            .rows(
                "profiles",
                &[
                    ("select", "display_name,role".to_owned()),
                    ("id", format!("eq.{}", self.0.user_id)),
                ],
            )
            .await
            .context("cannot reach the musicat account")?;
        let mut kept = self.0.kept.lock().await;
        let row = rows.into_iter().next();
        let owner = row.as_ref().and_then(|row| row.role.as_deref()) == Some("owner");
        self.0.owner.store(owner, Ordering::Relaxed);
        let named = row.and_then(|row| row.display_name);
        if named.is_some() && named != kept.name {
            kept.name = named;
            if let Err(error) = auth::store_after(&self.0.slug, &kept.refresh_token, &kept) {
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
        self.artist_page(artist_id).await
    }

    async fn artist_catalogue(&self, artist_id: &str, _known: &[Track]) -> Result<ArtistCatalogue> {
        self.artist_rest(artist_id).await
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

    async fn saved_tracks(&self) -> Result<Vec<Track>> {
        self.liked().await
    }

    async fn all_tracks(&self) -> Result<Vec<Track>> {
        let rows = self.listing().await?;
        Ok(rows.iter().map(|row| self.track_of(row)).collect())
    }

    async fn set_track_saved(&self, track_id: &str, saved: bool) -> Result<()> {
        self.set_liked(track_id, saved).await
    }

    async fn track(&self, track_id: &str) -> Result<Track> {
        Ok(self.track_of(&self.row(track_id).await?))
    }

    /// Asks for the songs a hundred ids a request and fails when any request does or answers a
    /// row it was not asked for, so a song left out of the answer is one the account may no
    /// longer play. An id no upload could have is never sent.
    async fn tracks_by_id(&self, ids: &[String]) -> Result<HashMap<String, Track>> {
        let ids: Vec<&str> = ids
            .iter()
            .map(String::as_str)
            .filter(|id| upload_id(id))
            .collect();
        let mut found = HashMap::with_capacity(ids.len());
        for chunk in ids.chunks(BY_ID) {
            let rows: Vec<Row> = self
                .rows(
                    "tracks",
                    &[
                        ("select", COLUMNS.to_owned()),
                        ("id", format!("in.({})", chunk.join(","))),
                    ],
                )
                .await
                .context("cannot look up musicat tracks")?;
            // a row naming no song asked for is a broken answer, not a song left out
            if let Some(row) = rows.iter().find(|row| !chunk.contains(&row.id.as_str())) {
                anyhow::bail!(
                    "musicat answered a track it was not asked for: {:?}",
                    row.id
                );
            }
            found.extend(rows.iter().map(|row| (row.id.clone(), self.track_of(row))));
        }
        Ok(found)
    }

    async fn playlists(&self) -> Result<Vec<Playlist>> {
        self.listed_playlists().await
    }

    async fn create_playlist(&self, name: &str) -> Result<String> {
        self.new_playlist(name).await
    }

    /// `playlist_tracks` is keyed by the playlist and the track, so a track is in a playlist once.
    fn playlist_repeats(&self) -> bool {
        false
    }

    async fn rename_playlist(&self, playlist_id: &str, name: &str) -> Result<()> {
        self.name_playlist(playlist_id, name).await
    }

    async fn delete_playlist(&self, playlist_id: &str) -> Result<()> {
        self.drop_playlist(playlist_id).await
    }

    /// Every playlist the account may open is listed, so none can be taken out of the list.
    async fn remove_playlist_from_library(&self, _playlist_id: &str) -> Result<()> {
        anyhow::bail!("musicat lists every playlist shared with the account")
    }

    async fn add_playlist_to_library(&self, _playlist_id: &str) -> Result<()> {
        anyhow::bail!("musicat lists every playlist shared with the account")
    }

    async fn add_track_to_playlist(&self, playlist_id: &str, track_id: &str) -> Result<()> {
        self.add_to_playlist(playlist_id, track_id).await
    }

    async fn remove_track_from_playlist(&self, playlist_id: &str, track_id: &str) -> Result<()> {
        self.take_from_playlist(playlist_id, track_id).await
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
            let (id, name) = match row.credited("album").first() {
                Some(credit) => (
                    ItemId::provider(format!("{PROFILE}{}", credit.artist_id)),
                    credit.credited_as.clone(),
                ),
                None => {
                    let name = row.album_artist();
                    (ItemId::provider(format!("{ARTIST}{name}")), name)
                }
            };
            if name.is_empty() || artists.iter().any(|artist| artist.id == id) {
                continue;
            }
            artists.push(SavedArtist {
                id,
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
            .find(|album| album.id.as_str() == album_id)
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
        self.opened_playlist(playlist_id).await
    }

    async fn playlist_tracks(&self, playlist_id: &str) -> Result<Vec<Track>> {
        Ok(self.opened_playlist(playlist_id).await?.tracks)
    }

    async fn playlist_covers(&self, playlist_id: &str, wanted: usize) -> Result<Vec<String>> {
        let tracks = self.opened_playlist(playlist_id).await?.tracks;
        Ok(music::distinct_covers(&tracks, wanted))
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
                let names = [album.name.to_lowercase(), album.artists.to_lowercase()];
                every_word(&needle, &names)
            })
            .collect())
    }
}

/// Whether `needle` has a word and each of its words is in one of `names`. Both are lowercase.
fn every_word(needle: &str, names: &[String]) -> bool {
    let mut words = needle.split_whitespace().peekable();
    words.peek().is_some() && words.all(|word| names.iter().any(|name| name.contains(word)))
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
    let body = response.json::<serde_json::Value>().await.ok();
    let text = |key: &str| {
        let value = body.as_ref()?.get(key)?;
        value.as_str().map(str::to_owned)
    };
    Err(Refused {
        status,
        code: text("code"),
        said: text("error").or_else(|| text("message")),
    }
    .into())
}

/// What the project refused a request with: the status, the code PostgREST or Postgres names
/// the reason by, and what it said.
#[derive(Debug)]
pub(crate) struct Refused {
    status: StatusCode,
    code: Option<String>,
    said: Option<String>,
}

impl Refused {
    /// The refusal behind `error`, when the project answered and refused.
    pub(crate) fn of(error: &anyhow::Error) -> Option<&Self> {
        error.chain().find_map(|cause| cause.downcast_ref())
    }

    fn coded(&self, codes: &[&str]) -> bool {
        self.code
            .as_deref()
            .is_some_and(|code| codes.contains(&code))
    }

    /// The table, relation or function asked for is not on this project, as before one of
    /// Musicat's database updates is applied.
    pub(crate) fn missing(&self) -> bool {
        self.coded(&["PGRST200", "PGRST202", "PGRST205", "42P01", "42883"])
    }

    /// The row is already there.
    pub(crate) fn duplicate(&self) -> bool {
        self.coded(&["23505"]) || self.status == StatusCode::CONFLICT
    }

    /// Row-level security or the function itself says this account may not.
    pub(crate) fn forbidden(&self) -> bool {
        self.coded(&["42501", "P0002"]) || self.status == StatusCode::FORBIDDEN
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.said {
            Some(said) => write!(f, "musicat answered {}: {said}", self.status),
            None => write!(f, "musicat answered {}", self.status),
        }
    }
}

impl std::error::Error for Refused {}

/// A request that never got an answer, without the address it went to.
pub(crate) fn lost(error: reqwest::Error) -> anyhow::Error {
    anyhow::Error::new(error.without_url()).context("could not reach musicat")
}

/// Whether `id` has the shape of an upload's id, a uuid, so it can go into a request as it is.
fn upload_id(id: &str) -> bool {
    id.len() == 36
        && id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(title: &str, artist: &str, album: &str) -> Row {
        Row {
            title: Some(title.to_owned()),
            artist: Some(artist.to_owned()),
            album: Some(album.to_owned()),
            ..Row::default()
        }
    }

    #[test]
    fn every_word_may_come_from_a_different_name() {
        let coffee = row("Coffee (Live in London)", "beabadoobee", "Live in London");
        assert!(coffee.mentions("coffee beabadoobee"));
        assert!(coffee.mentions("beabadoobee london coffee"));
        assert!(coffee.mentions("coffee (live"));
        assert!(!coffee.mentions("coffee george"));
        assert!(!coffee.mentions("   "));
    }
}
