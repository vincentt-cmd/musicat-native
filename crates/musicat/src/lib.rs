//! Musicat as a music source: the uploads an account may see, played from the upload itself,
//! with the lyrics Musicat keeps for each. It talks to Musicat's existing Supabase project the
//! way Musicat Desktop does and changes nothing there.

mod account;
mod api;
mod artists;
pub(crate) mod auth;
mod browser;
mod client;
mod collection;
mod home;
mod invite;
mod lyrics;
mod playback;
mod radio;
mod upload;

use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use music::features::{
    AccountSecurity, ArtistProfiles, Downloads, Invites, LibraryUploads, OutsideInPlaylists,
    PlaylistAhead, PlaylistOrder, WholeAnswers,
};
use music::{
    Catalog, Features, MediaKind, MusicApi as _, MusicProvider, PlaybackFactory, PromptSink,
    ProviderSession, Shape, SignIn, SignInFailure, SignInProblem,
};

pub use browser::BrowserProvider;
pub use client::MusicatClient;
pub use lyrics::MusicatLyrics;

/// The name the provider and its lyrics source go by. It is saved in settings and in the lyrics
/// cache, so it must not change.
pub(crate) const NAME: &str = "Musicat";
/// The slug of the provider and of its one account.
pub(crate) const SLUG: &str = "musicat";

/// What a link to one track starts with, ahead of the track's id.
pub(crate) const TRACK_LINK: &str = "musicat://track/";

/// The Musicat account. There is one project, so the provider keeps one account.
#[derive(Default)]
pub struct MusicatProvider;

impl MusicatProvider {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl MusicProvider for MusicatProvider {
    fn name(&self) -> &'static str {
        NAME
    }

    fn slug(&self) -> &'static str {
        SLUG
    }

    /// The server field of the dialog names the project, and the username field takes the
    /// account's email.
    fn sign_in_options(&self) -> Vec<SignIn> {
        vec![SignIn::Credentials {
            server: String::new(),
            username: String::new(),
            password: String::new(),
        }]
    }

    fn stored(&self) -> bool {
        auth::load(SLUG).is_some()
    }

    /// Only songs can be liked. Musicat keeps no liked albums or artists, and a playlist someone
    /// shared is in every listener's library already, with nothing to keep or let go.
    fn saves(&self, kind: MediaKind) -> bool {
        kind == MediaKind::Track
    }

    /// A new listener joins with an invite code an owner sent them.
    fn invites(&self) -> Option<Arc<dyn Invites>> {
        Some(Arc::new(invite::MusicatInvites))
    }

    /// The account of the stored sign-in, which is its profile id once signed in.
    fn stored_account(&self) -> Option<String> {
        auth::load(SLUG).map(|credentials| credentials.user_id)
    }

    fn account_name(&self) -> Option<String> {
        auth::load(SLUG).map(|credentials| credentials.label())
    }

    /// The project's host.
    fn reach(&self) -> Option<String> {
        let server = auth::load(SLUG)?.server;
        let host = server
            .split_once("://")
            .map_or(server.as_str(), |(_, rest)| rest);
        let host = host.split(['/', ':', '?']).next()?;
        (!host.is_empty()).then(|| host.to_owned())
    }

    fn link(&self, link: &str) -> Option<music::link::Linked> {
        let id = link.trim().strip_prefix(TRACK_LINK)?;
        (!id.is_empty()).then(|| music::link::Linked::Track(id.to_owned()))
    }

    /// Plays the kept songs of the account whose sign-in is stored, and no other account's,
    /// while the project is out of reach.
    fn offline_playback(&self) -> Option<Arc<dyn PlaybackFactory>> {
        MusicatClient::kept(SLUG).map(|client| playback::factory(client, false))
    }

    /// Opens the kept sign-in. A project that is only out of reach keeps the account, and one
    /// that refuses the session asks for the sign-in again.
    async fn restore(&self) -> Result<Option<ProviderSession>> {
        let Some(credentials) = auth::load(SLUG) else {
            return Ok(None);
        };
        let client = MusicatClient::open(SLUG, &credentials);
        match client.profile().await {
            Ok(profile) => Ok(Some(session(client, profile))),
            Err(error) if music::trouble::offline(&format!("{error:#}")) => Err(error),
            Err(error) if error.downcast_ref::<SignInFailure>().is_some() => {
                log::warn!("musicat: the project refused the stored session");
                Err(SignInFailure(SignInProblem::Credentials).into())
            }
            Err(error) => {
                log::warn!("musicat: the stored session is no longer usable: {error:#}");
                Ok(None)
            }
        }
    }

    /// Signs in with the account's email and password, the way Musicat Desktop does.
    async fn sign_in(
        &self,
        method: SignIn,
        _prompt: PromptSink,
        _input: music::InputSource,
    ) -> Result<ProviderSession> {
        let SignIn::Credentials {
            server,
            username,
            password,
        } = method
        else {
            anyhow::bail!("musicat signs in with an email and password")
        };
        let (server, key) = auth::project(&server)?;
        let credentials = client::authenticate(&server, &key, username.trim(), &password).await?;
        auth::store(SLUG, &credentials)?;
        MusicatClient::close(SLUG);
        let client = MusicatClient::open(SLUG, &credentials);
        let profile = client.profile().await?;
        Ok(session(client, profile))
    }

    /// Forgets the sign-in on this computer. The session is ended on the project afterwards,
    /// through [`AccountSecurity::revoke`], from the tokens the open client still holds.
    fn sign_out(&self) {
        MusicatClient::sign_out(SLUG);
        auth::forget(SLUG);
    }
}

/// A signed-in session. The library is everything the account may see, which only the owner
/// changes, and only by uploading, which is offered to the owner alone.
fn session(client: MusicatClient, profile: music::UserProfile) -> ProviderSession {
    let uploads = client.clone();
    ProviderSession {
        profile,
        features: Features::default()
            .with::<dyn PlaylistOrder>(Arc::new(client.clone()))
            .with::<dyn OutsideInPlaylists>(Arc::new(client.clone()))
            .with::<dyn AccountSecurity>(Arc::new(client.clone()))
            .with::<dyn ArtistProfiles>(Arc::new(client.clone()))
            .with::<dyn music::features::Radio>(Arc::new(radio::MusicatRadio::new(client.clone())))
            .with_if::<dyn LibraryUploads>(client.owner(), || Arc::new(uploads))
            .fact(music::features::Qualities(playback::QUALITIES))
            .fact(Downloads)
            .fact(WholeAnswers)
            // a playlist is a few plain reads, bounded by `PlaylistAhead`. An album is left out,
            // since reading one may read the whole listing again, and an artist too, since
            // opening one asks the `artists` function, which queues enrichment
            .fact(music::features::ReadsAhead(&[MediaKind::Playlist]))
            .with::<dyn PlaylistAhead>(Arc::new(client.clone())),
        api: Arc::new(client.clone()),
        playback: playback::factory(client, true),
        shape: Shape::Catalog(Catalog::Fixed),
        authenticated: true,
    }
}
