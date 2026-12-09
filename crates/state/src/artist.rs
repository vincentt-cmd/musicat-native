use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{Context, Entity, EventEmitter, Task};
use music::features::{ArtistDossier, ArtistProfiles, Attributed};
use music::{Album, Artist, ArtistCatalogue, ItemId, Track};
use tokio::task::AbortHandle;

use crate::catalog::album_release_ended;
use crate::search::outside_song;
use crate::{Io, Library, LibraryEvent, Network, Session, SessionEvent, Shelf, Sonora, join};

/// How long a kept artist profile is shown without asking the provider again.
const DOSSIER_FRESH: Duration = Duration::from_secs(10 * 60);
/// How many times a profile the provider is still filling in is asked for again while its page
/// is shown, the first after `DOSSIER_WAIT` and each later one after twice the wait before.
/// Past the last, the page offers to check again rather than asking on its own.
const DOSSIER_ROUNDS: u32 = 5;
const DOSSIER_WAIT: Duration = Duration::from_secs(2);
/// How many artists' profiles are kept for going back to them.
const DOSSIERS_KEPT: usize = 64;

/// Where asking for the open artist's profile stands, so the page can say what it is waiting
/// for and offer to ask again once it has stopped asking on its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ProfileCheck {
    /// Nothing is out, and nothing more is expected.
    #[default]
    Idle,
    /// An ask is out, or waiting for its turn among the automatic ones.
    Asking,
    /// The automatic asks ran out while the provider was still filling the profile in.
    Waiting,
    /// The last ask failed, so the profile shown may be behind.
    Failed,
}

/// What an outside artist's own service says of them, read from its public catalog with no
/// account: the description and picture it shows, credited to the service, and its popular
/// songs as outside songs. Albums are left out, since their ids name pages of that service and
/// not of the account.
pub struct OutsidePage {
    pub biography: Option<Attributed>,
    pub portrait: Option<Attributed>,
    pub tracks: Vec<Track>,
}

pub enum ArtistDetailEvent {
    /// A local artist no longer has a page after the library changes.
    Gone(ItemId),
    /// The artist opened as `from` turned out to have a page of its own at `to`, which the
    /// page now goes by, keeping everything it has already shown.
    Moved { from: ItemId, to: ItemId },
}

pub struct ArtistDetail {
    id: Option<ItemId>,
    /// The id the page was opened as before it moved to the artist's own page, whose answers
    /// still belong to it.
    opened_as: Option<ItemId>,
    artist: Option<Arc<Artist>>,
    appears_on: Vec<Album>,
    loading: bool,
    error: Option<String>,
    session: Entity<Session>,
    io: Io,
    task: Option<Task<()>>,
    request: Option<AbortHandle>,
    filling: bool,
    fill: Option<Task<()>>,
    filling_request: Option<AbortHandle>,
    /// The quiet reload of the page once the countdown of its upcoming release ends.
    release: Option<Task<()>>,
    release_request: Option<AbortHandle>,
    /// What going offline cut short on a page whose overview had landed, so reconnecting asks
    /// for exactly that again.
    stopped: Stopped,
    /// The provider's own profile of the artist, for a provider that keeps one, filled in
    /// beside the overview and never holding it up.
    dossier: Option<Arc<ArtistDossier>>,
    dossier_task: Option<Task<()>>,
    dossier_request: Option<AbortHandle>,
    /// Profiles already read, by artist, and when, so going back to an artist shows its profile
    /// at once. Dropped whenever the account changes.
    dossiers: HashMap<ItemId, (Instant, Arc<ArtistDossier>)>,
    check: ProfileCheck,
    /// The artist's own page on the outside service their id names, shown at once beside
    /// whatever the library and the profile add later.
    outside: Option<Arc<OutsidePage>>,
    outside_task: Option<Task<()>>,
    outside_request: Option<AbortHandle>,
    /// Whether the page is on screen. A hidden page asks nothing on its own, and the asks
    /// leaving it stopped are taken up again when it comes back.
    shown: bool,
    /// Whether hiding the page stopped the automatic asks for its profile.
    paused: bool,
}

/// The parts of a landed artist page whose asks going offline stopped.
#[derive(Default)]
struct Stopped {
    fill: bool,
    dossier: bool,
    outside: bool,
}

impl EventEmitter<ArtistDetailEvent> for ArtistDetail {}

impl ArtistDetail {
    pub fn new(
        session: Entity<Session>,
        library: Entity<Library>,
        io: Io,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(&session, |this, _, event, cx| match event {
            SessionEvent::SignedIn => {
                this.dossiers.clear();
                if let Some(id) = this.id.clone().filter(|id| !id.is_local()) {
                    this.clear();
                    this.open(&id, cx);
                }
            }
            SessionEvent::SignedOut => {
                this.dossiers.clear();
                if !this.id.as_ref().is_some_and(ItemId::is_local) {
                    this.clear();
                    cx.notify();
                }
            }
            SessionEvent::Reconnected => this.resume(cx),
            // Offline sends nothing, so every streaming ask still waiting stops while what is on
            // screen stays.
            SessionEvent::WentOffline => {
                this.stop_streaming();
                cx.notify();
            }
            SessionEvent::LocalChanged => {
                if let Some(id) = this.id.clone().filter(ItemId::is_local) {
                    this.clear();
                    this.open(&id, cx);
                }
            }
        })
        .detach();

        cx.subscribe(&library, |this, _, event, cx| {
            let LibraryEvent::TracksHidden(ids) = event else {
                return;
            };
            let Some(artist) = this.artist.as_mut() else {
                return;
            };
            let before = artist.top_tracks.len();
            Arc::make_mut(artist)
                .top_tracks
                .retain(|track| !track.id.as_ref().is_some_and(|id| ids.contains(id)));
            if artist.top_tracks.len() != before {
                cx.notify();
            }
        })
        .detach();

        Self {
            id: None,
            opened_as: None,
            artist: None,
            appears_on: Vec::new(),
            loading: false,
            error: None,
            session,
            io,
            task: None,
            request: None,
            filling: false,
            fill: None,
            filling_request: None,
            release_request: None,
            stopped: Stopped::default(),
            release: None,
            dossier: None,
            dossier_task: None,
            dossier_request: None,
            dossiers: HashMap::new(),
            check: ProfileCheck::Idle,
            outside: None,
            outside_task: None,
            outside_request: None,
            shown: true,
            paused: false,
        }
    }

    /// The provider's own profile of the open artist, once it has answered.
    pub fn dossier(&self) -> Option<&ArtistDossier> {
        self.dossier.as_deref()
    }

    /// The biography the page shows, with whom to credit for it: the profile's, unless it rests
    /// on a best guess and the artist's own service described them, since that service is sure
    /// who they are. The owner's correction is the profile's and so always wins.
    pub fn biography(&self) -> Option<&Attributed> {
        prefer(
            self.dossier
                .as_deref()
                .and_then(|dossier| dossier.biography.as_ref()),
            self.outside
                .as_deref()
                .and_then(|outside| outside.biography.as_ref()),
        )
    }

    /// The portrait the page shows, chosen as `biography` is.
    pub fn portrait(&self) -> Option<&Attributed> {
        prefer(
            self.dossier
                .as_deref()
                .and_then(|dossier| dossier.portrait.as_ref()),
            self.outside
                .as_deref()
                .and_then(|outside| outside.portrait.as_ref()),
        )
    }

    /// Where asking for the open artist's profile stands.
    pub fn profile_check(&self) -> ProfileCheck {
        self.check
    }

    pub fn artist(&self) -> Option<&Artist> {
        self.artist.as_deref()
    }

    /// The name the page goes by: the profile's, which carries the owner's correction, once it
    /// has arrived, and the name the overview opened on until then. Songs keep their own credit.
    pub fn title(&self) -> Option<&str> {
        let artist = self.artist.as_deref()?;
        Some(
            self.dossier
                .as_deref()
                .map(|dossier| dossier.name.trim())
                .filter(|name| !name.is_empty())
                .unwrap_or(&artist.name),
        )
    }

    /// The picture of the artist, however the page was opened: their portrait, chosen as
    /// `portrait` chooses it, else the cover of one of their songs.
    pub fn cover(&self) -> Option<&str> {
        let artist = self.artist.as_deref()?;
        self.portrait()
            .map(|portrait| portrait.value.as_str())
            .or(artist.cover_large.as_deref())
    }

    pub fn id(&self) -> Option<&ItemId> {
        self.id.as_ref()
    }

    /// The songs the page lists: the library's, and the artist's popular songs on their own
    /// service while the library has none of theirs to show.
    pub fn tracks(&self) -> &[Track] {
        let own = self
            .artist
            .as_ref()
            .map(|artist| artist.top_tracks.as_slice())
            .unwrap_or_default();
        match (own.is_empty(), self.outside.as_deref()) {
            (true, Some(outside)) => &outside.tracks,
            _ => own,
        }
    }

    pub fn albums(&self) -> &[Album] {
        self.artist
            .as_ref()
            .map(|artist| artist.albums.as_slice())
            .unwrap_or_default()
    }

    /// What the artist guests on, filled in behind the overview.
    pub fn appears_on(&self) -> &[Album] {
        &self.appears_on
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    /// Whether the discography and the deeper popular tracks are still on their way, after
    /// the overview has already put the page up.
    pub fn is_filling(&self) -> bool {
        self.filling
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn open(&mut self, id: &ItemId, cx: &mut Context<Self>) {
        if self.id.as_ref() == Some(id) && (self.loading || self.artist.is_some()) {
            if std::mem::take(&mut self.paused) {
                self.enrich(id, cx);
                cx.notify();
            }
            return;
        }

        self.clear();
        self.id = Some(id.clone());

        let Some(catalog) = self.session.read(cx).catalog(Shelf::of(id)) else {
            if id.is_local() {
                // No local library exists at all, so the page can never come.
                self.clear();
                cx.emit(ArtistDetailEvent::Gone(id.to_owned()));
            }
            cx.notify();
            return;
        };
        self.enrich(id, cx);
        self.ask_outside(id, cx);
        if let Some(artist) = catalog.peek_artist(id.as_str()) {
            self.artist = Some(artist);
            let id = id.to_owned();
            self.fill(&id, cx);
            cx.notify();
            return;
        }
        self.load(id.to_owned(), false, cx);
    }

    /// Shows the kept profile of the artist at once and asks the provider for it when it keeps
    /// profiles and the kept one is old or still being filled in.
    fn enrich(&mut self, id: &ItemId, cx: &mut Context<Self>) {
        let Some(profiles) = self
            .session
            .read(cx)
            .features_of(Shelf::of(id))
            .get::<dyn ArtistProfiles>()
        else {
            return;
        };
        if let Some((read, kept)) = self.dossiers.get(id) {
            self.dossier = Some(kept.clone());
            if read.elapsed() < DOSSIER_FRESH && !kept.enrichment.is_pending() {
                return;
            }
        }
        self.ask_dossier(id.clone(), profiles, 0, cx);
    }

    /// Asks for the profile, after a wait on every round past the first. A profile still being
    /// filled in is asked for again, up to `DOSSIER_ROUNDS` times. A failed ask keeps whatever
    /// profile is already on screen.
    fn ask_dossier(
        &mut self,
        id: ItemId,
        profiles: Arc<dyn ArtistProfiles>,
        round: u32,
        cx: &mut Context<Self>,
    ) {
        let wait = round_wait(round);
        self.check = ProfileCheck::Asking;
        let request = self.io.spawn({
            let id = id.clone();
            let profiles = profiles.clone();
            async move {
                tokio::time::sleep(wait).await;
                profiles.artist_dossier(id.as_str()).await
            }
        });
        self.dossier_request = Some(request.abort_handle());
        self.dossier_task = Some(cx.spawn(async move |this, cx| {
            let answered = join(request).await;

            this.update(cx, |this, cx| {
                if !this.answers(&id) {
                    return;
                }
                this.dossier_request = None;
                match answered {
                    Ok(Some(dossier)) => {
                        let dossier = Arc::new(dossier);
                        let pending = dossier.enrichment.is_pending();
                        if this.dossiers.len() >= DOSSIERS_KEPT
                            && !this.dossiers.contains_key(&id)
                            && let Some(oldest) = this
                                .dossiers
                                .iter()
                                .min_by_key(|(_, (read, _))| *read)
                                .map(|(id, _)| id.clone())
                        {
                            this.dossiers.remove(&oldest);
                        }
                        this.dossiers
                            .insert(id.clone(), (Instant::now(), dossier.clone()));
                        this.dossier = Some(dossier.clone());
                        this.ask_outside(&id, cx);
                        this.settle(&id, &dossier, cx);
                        this.check = ProfileCheck::Idle;
                        match (pending, round < DOSSIER_ROUNDS, this.shown) {
                            (false, _, _) => {}
                            (true, true, true) => this.ask_dossier(id, profiles, round + 1, cx),
                            (true, true, false) => this.paused = true,
                            (true, false, _) => this.check = ProfileCheck::Waiting,
                        }
                    }
                    Ok(None) => {
                        this.dossier = None;
                        this.check = ProfileCheck::Idle;
                    }
                    Err(error) => {
                        log::warn!("artist: cannot read the artist's profile: {error:#}");
                        this.check = ProfileCheck::Failed;
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Asks for the open artist's profile again at once, past the kept one, after the automatic
    /// asks failed or ran out. Nothing is asked while another ask is out or the network is gone,
    /// and a profile still being filled in starts a fresh round of automatic asks.
    pub fn check_profile(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.id.clone().filter(|id| !id.is_local()) else {
            return;
        };
        if self.dossier_request.is_some() || self.artist.is_none() || Network::lost(cx) {
            return;
        }
        let Some(profiles) = self
            .session
            .read(cx)
            .features_of(Shelf::of(&id))
            .get::<dyn ArtistProfiles>()
        else {
            return;
        };
        self.paused = false;
        self.ask_dossier(id, profiles, 0, cx);
        cx.notify();
    }

    /// Says whether the page is on screen. Hiding it stops the automatic asks for its profile,
    /// and showing the same artist again takes them up from the first round.
    pub fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.shown == shown {
            return;
        }
        self.shown = shown;
        if !shown && self.check == ProfileCheck::Asking && self.dossier_request.is_some() {
            self.stop_dossier();
            self.check = ProfileCheck::Idle;
            self.paused = true;
            cx.notify();
        }
    }

    /// Drops the page and fetches it again from the provider, past the catalog cache, so it
    /// shows its loading state until the new overview lands.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.id.clone() else {
            return;
        };
        self.clear();
        self.dossiers.remove(&id);
        self.id = Some(id.clone());
        self.enrich(&id, cx);
        self.ask_outside(&id, cx);
        self.load(id, true, cx);
    }

    /// Fetches the artist again once the countdown of their upcoming release has ended, so the
    /// release joins the discography. The page keeps what it shows until the new overview and
    /// discography have both landed, and never goes back to its loading state.
    pub fn reload_released(&mut self, cx: &mut Context<Self>) {
        let Some(artist) = self.artist.as_mut().filter(|artist| {
            artist
                .upcoming_release
                .as_ref()
                .is_some_and(|release| album_release_ended(Some(release.release_at)))
        }) else {
            return;
        };
        Arc::make_mut(artist).upcoming_release = None;
        cx.notify();
        let Some(id) = self.id.clone() else {
            return;
        };
        let Some(catalog) = self.session.read(cx).catalog(Shelf::of(&id)) else {
            return;
        };
        let request = self.io.spawn({
            let id = id.clone();
            async move {
                catalog.invalidate_artist(id.as_str()).await;
                let artist = catalog.artist(id.as_str()).await?;
                // Nobody reads the batches, since the page swaps in only the finished discography.
                let (preview, _) = tokio::sync::mpsc::channel(1);
                let catalogue = catalog
                    .artist_catalogue(id.as_str(), &artist.top_tracks, preview)
                    .await;
                anyhow::Ok((artist, catalogue))
            }
        });
        self.release_request = Some(request.abort_handle());
        self.release = Some(cx.spawn(async move |this, cx| {
            let loaded = join(request).await;

            this.update(cx, |this, cx| {
                if !this.answers(&id) {
                    return;
                }
                match loaded {
                    Ok((artist, catalogue)) => {
                        this.artist = Some(artist);
                        match catalogue {
                            Ok(catalogue) => this.absorb(&catalogue),
                            Err(error) => log::warn!("artist: cannot fill the page: {error:#}"),
                        }
                    }
                    Err(error) => log::warn!("artist: cannot reload a release: {error:#}"),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Fetches the artist's overview and fills the rest of the page once it lands. A `fresh`
    /// load drops the cached artist first, so the provider is asked again.
    fn load(&mut self, id: ItemId, fresh: bool, cx: &mut Context<Self>) {
        let Some(catalog) = self.session.read(cx).catalog(Shelf::of(&id)) else {
            cx.notify();
            return;
        };

        self.loading = true;
        cx.notify();

        let local = id
            .is_local()
            .then(|| self.session.read(cx).local_client())
            .flatten();
        let request = self.io.spawn({
            let id = id.clone();
            async move {
                if let Some(client) = local
                    && !client
                        .all_artists()
                        .await?
                        .iter()
                        .any(|artist| artist.id == id)
                {
                    return Ok(None);
                }
                if fresh {
                    catalog.invalidate_artist(id.as_str()).await;
                }
                catalog.artist(id.as_str()).await.map(Some)
            }
        });
        self.request = Some(request.abort_handle());
        self.task = Some(cx.spawn(async move |this, cx| {
            let loaded = join(request).await;

            this.update(cx, |this, cx| {
                if !this.answers(&id) {
                    return;
                }

                this.loading = false;
                this.request = None;
                match crate::settled(loaded, cx) {
                    Ok(Some(artist)) => {
                        this.artist = Some(artist);
                        this.fill(&id, cx);
                    }
                    Ok(None) => {
                        this.clear();
                        cx.emit(ArtistDetailEvent::Gone(id));
                    }
                    Err(reason) => this.error = Some(reason),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Asks the provider for the rest of the page once its overview is up: the whole
    /// discography and the popular tracks only the discography can rank. A provider that
    /// answers everything in `artist` has nothing to add here and the page stays as it is.
    fn fill(&mut self, id: &ItemId, cx: &mut Context<Self>) {
        let Some(artist) = self.artist.clone() else {
            return;
        };
        let Some(catalog) = self.session.read(cx).catalog(Shelf::of(id)) else {
            return;
        };
        if let Some(catalogue) = catalog.peek_artist_catalogue(id.as_str()) {
            self.absorb(&catalogue);
            return;
        }

        self.filling = true;
        let id = id.to_owned();
        let (preview, mut batches) = tokio::sync::mpsc::channel(1);
        let request = self.io.spawn({
            let id = id.clone();
            let known = artist.top_tracks.clone();
            async move { catalog.artist_catalogue(id.as_str(), &known, preview).await }
        });
        self.filling_request = Some(request.abort_handle());
        self.fill = Some(cx.spawn(async move |this, cx| {
            while let Some(batch) = batches.recv().await {
                if this
                    .update(cx, |this, cx| {
                        if this.id.as_ref() == Some(&id) {
                            this.absorb(&batch);
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    return;
                }
            }
            let filled = join(request).await;

            this.update(cx, |this, cx| {
                if !this.answers(&id) {
                    return;
                }

                this.filling = false;
                this.filling_request = None;
                match filled {
                    Ok(catalogue) => this.absorb(&catalogue),
                    Err(error) => log::warn!("artist: cannot fill the page: {error:#}"),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Puts the catalogue over the overview. Every list replaces what the overview carried,
    /// and an empty one leaves that part of the page alone.
    fn absorb(&mut self, catalogue: &ArtistCatalogue) {
        let Some(artist) = self.artist.as_mut() else {
            return;
        };
        if catalogue.is_empty() {
            return;
        }
        let artist = Arc::make_mut(artist);
        if !catalogue.albums.is_empty() {
            artist.albums = catalogue.albums.clone();
        }
        if !catalogue.top_tracks.is_empty() {
            artist.top_tracks = catalogue.top_tracks.clone();
        }
        if !catalogue.appears_on.is_empty() {
            self.appears_on = catalogue.appears_on.clone();
        }
    }

    /// Asks the outside service an artist's id names for the artist's own page, through the
    /// service's public catalog with no account, so an artist of a song of that service shows
    /// who they are even before the profile is filled in. Nothing is asked for a credit that
    /// carried only a name, for a service without a public catalog, offline, or when the
    /// listener keeps outside catalogs off. A failed ask leaves the page as it is.
    fn ask_outside(&mut self, id: &ItemId, cx: &mut Context<Self>) {
        if self.outside.is_some() || self.outside_request.is_some() {
            return;
        }
        let session = self.session.read(cx);
        let profiles = session
            .features_of(Shelf::of(id))
            .get::<dyn ArtistProfiles>();
        // the credit's own id, else a link the profile made for sure, so a page opened from the
        // library shows the same as one opened from a song of that service
        let Some(source) = profiles
            .as_ref()
            .and_then(|profiles| profiles.outside_source(id))
            .or_else(|| {
                self.dossier
                    .as_deref()
                    .and_then(|dossier| dossier.sources.first().cloned())
            })
        else {
            return;
        };
        if session.local_only() || session.provider_kind() == Some(source.service.as_str()) {
            return;
        }
        let Some((outside, catalog)) = session
            .catalogs()
            .into_iter()
            .find(|(outside, _)| outside.kind == source.service)
        else {
            return;
        };
        if !Sonora::global(cx).settings.read(cx).outside_search() || Network::lost(cx) {
            self.stopped.outside = true;
            return;
        }
        let request = self
            .io
            .spawn(async move { catalog.artist(&source.id).await });
        self.outside_request = Some(request.abort_handle());
        let id = id.clone();
        self.outside_task = Some(cx.spawn(async move |this, cx| {
            let answered = join(request).await;

            this.update(cx, |this, cx| {
                if !this.answers(&id) {
                    return;
                }
                this.outside_request = None;
                match answered {
                    Ok(artist) => {
                        let told = |value: Option<String>| {
                            value
                                .filter(|value| !value.trim().is_empty())
                                .map(|value| Attributed {
                                    value,
                                    source: outside.name.to_owned(),
                                    ..Attributed::default()
                                })
                        };
                        this.outside = Some(Arc::new(OutsidePage {
                            biography: told(artist.biography),
                            portrait: told(artist.cover_large),
                            tracks: artist
                                .top_tracks
                                .into_iter()
                                .filter_map(|track| {
                                    outside_song(outside.kind, track, profiles.as_deref())
                                })
                                .collect(),
                        }));
                    }
                    Err(error) => {
                        log::warn!("artist: cannot read the artist's own page: {error:#}")
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Moves a page opened as another service's artist over to the artist's own page once the
    /// profile names it, keeping what is shown and every ask still out, so the route and what
    /// the page is pinned or followed as are the same however the artist was opened.
    fn settle(&mut self, id: &ItemId, dossier: &Arc<ArtistDossier>, cx: &mut Context<Self>) {
        let Some(page) = dossier.page.clone().filter(|page| page != id) else {
            return;
        };
        if self.id.as_ref() != Some(id) || self.opened_as.is_some() {
            return;
        }
        self.dossiers
            .insert(page.clone(), (Instant::now(), dossier.clone()));
        self.opened_as = Some(id.clone());
        self.id = Some(page.clone());
        cx.emit(ArtistDetailEvent::Moved {
            from: id.clone(),
            to: page,
        });
    }

    /// Whether an answer asked for as `id` is still the open page's.
    fn answers(&self, id: &ItemId) -> bool {
        self.id.as_ref() == Some(id) || self.opened_as.as_ref() == Some(id)
    }

    /// Stops an ask for the artist's own page on their outside service.
    fn stop_outside(&mut self) {
        self.outside_task = None;
        if let Some(request) = self.outside_request.take() {
            request.abort();
        }
    }

    /// Stops a profile ask that is waiting or out, along with the rounds it would ask again.
    fn stop_dossier(&mut self) {
        self.dossier_task = None;
        if self.check == ProfileCheck::Asking {
            self.check = ProfileCheck::Idle;
        }
        if let Some(request) = self.dossier_request.take() {
            request.abort();
        }
    }

    /// Stops every ask a streaming page still has out, the overview, its discography, a
    /// release reload and the profile, and keeps whatever already landed on screen. A local
    /// page reads no network and keeps loading.
    fn stop_streaming(&mut self) {
        if self.id.as_ref().is_none_or(ItemId::is_local) {
            self.stop_dossier();
            return;
        }
        self.stopped = Stopped {
            fill: self.stopped.fill || self.filling,
            dossier: self.stopped.dossier || self.dossier_task.is_some(),
            outside: self.stopped.outside || self.outside_request.is_some(),
        };
        self.stop_outside();
        self.stop_dossier();
        self.task = None;
        self.fill = None;
        self.release = None;
        for request in [
            self.request.take(),
            self.filling_request.take(),
            self.release_request.take(),
        ]
        .into_iter()
        .flatten()
        {
            request.abort();
        }
        self.loading = false;
        self.filling = false;
    }

    /// Asks again for what going offline cut short on a streaming page: the whole page when its
    /// overview never landed, otherwise only its discography or profile, keeping what is shown.
    fn resume(&mut self, cx: &mut Context<Self>) {
        let stopped = std::mem::take(&mut self.stopped);
        let Some(id) = self.id.clone().filter(|id| !id.is_local()) else {
            return;
        };
        if self.artist.is_none() {
            if !self.loading {
                self.open(&id, cx);
            }
            return;
        }
        if stopped.fill {
            self.fill(&id, cx);
        }
        if stopped.dossier {
            self.enrich(&id, cx);
        }
        if stopped.outside && self.outside.is_none() {
            self.ask_outside(&id, cx);
        }
        cx.notify();
    }

    fn clear(&mut self) {
        self.task = None;
        self.fill = None;
        self.release = None;
        self.dossier_task = None;
        self.dossier = None;
        self.check = ProfileCheck::Idle;
        self.paused = false;
        self.outside = None;
        self.stop_outside();
        for request in [
            self.request.take(),
            self.filling_request.take(),
            self.release_request.take(),
            self.dossier_request.take(),
        ]
        .into_iter()
        .flatten()
        {
            request.abort();
        }
        self.id = None;
        self.opened_as = None;
        self.artist = None;
        self.appears_on.clear();
        self.loading = false;
        self.filling = false;
        self.stopped = Stopped::default();
        self.error = None;
    }
}

/// The profile's piece over the artist's own service's, unless the profile's rests on a best
/// guess and the service has one.
fn prefer<'a>(
    profile: Option<&'a Attributed>,
    told: Option<&'a Attributed>,
) -> Option<&'a Attributed> {
    match (profile, told) {
        (Some(profile), Some(told)) if profile.tentative => Some(told),
        (profile, told) => profile.or(told),
    }
}

/// How long round `round` of the automatic asks for a profile waits before asking: nothing for
/// the first, then `DOSSIER_WAIT`, doubling each round.
fn round_wait(round: u32) -> Duration {
    match round {
        0 => Duration::ZERO,
        _ => DOSSIER_WAIT * 2u32.pow(round - 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The automatic asks wait longer each round and all of them together stay near a minute,
    /// so a profile that never fills in stops being asked for rather than polled forever.
    #[test]
    fn the_automatic_profile_asks_back_off_and_end() {
        let waits: Vec<_> = (0..=DOSSIER_ROUNDS).map(round_wait).collect();
        assert!(waits.windows(2).all(|pair| pair[0] < pair[1]));
        let total: Duration = waits.iter().sum();
        assert!(total <= Duration::from_secs(90), "{total:?}");
    }

    /// What the artist's own service says replaces only a best-guess profile, so an owner's
    /// correction or a confirmed match keeps its place and a wrong guess gives way.
    #[test]
    fn the_artists_own_service_beats_only_a_best_guess() {
        let piece = |source: &str, tentative| Attributed {
            value: source.to_owned(),
            source: source.to_owned(),
            tentative,
            ..Attributed::default()
        };
        let sure = piece("Wikipedia", false);
        let guess = piece("Wikipedia", true);
        let told = piece("YouTube Music", false);
        assert_eq!(prefer(Some(&sure), Some(&told)), Some(&sure));
        assert_eq!(prefer(Some(&guess), Some(&told)), Some(&told));
        assert_eq!(prefer(Some(&guess), None), Some(&guess));
        assert_eq!(prefer(None, Some(&told)), Some(&told));
    }
}
