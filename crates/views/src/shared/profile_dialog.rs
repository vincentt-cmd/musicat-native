//! The listener's own profile, opened from the account button: who is signed in, then what they
//! listen to, read from their library, their history and the track playing. It only shows what
//! the app already holds for the account. The name and picture come from the Musicat account and
//! cannot be changed from here, so the dialog leads to the Account category of settings instead.

use std::collections::{HashMap, HashSet};

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, FontWeight, Global, SharedString, Window, div};
use i18n::t;
use music::{Playlist, Track};
use router::{Destination, SettingsPage, navigate};
use state::{HistoryState, LibraryState, Session, SessionState, Sonora};
use ui::{
    ActiveTheme as _, Avatar, Button, Card, Fact, InfoCard, Initials, Label, Modal, ModalFocus,
    Skeleton, Text, Vacancy,
};

/// How many covers wide the dialog is.
const WIDTH: f32 = 4.;
/// How many covers wide the picture in the identity header stands.
const PICTURE: f32 = 0.6;
/// How many recent tracks and playlists the dialog lists.
const LISTED: usize = 5;

/// The profile dialog, drawn by the root over whichever shell is up. Its links close it before
/// they move, so one that leads to the page already beneath still takes it away, and any other
/// move to another page closes it too.
pub(crate) struct ProfileDialog {
    session: Entity<Session>,
    shown: bool,
    focus: ModalFocus,
}

struct Installed(Entity<ProfileDialog>);

impl Global for Installed {}

impl ProfileDialog {
    pub fn entity(cx: &mut App) -> Entity<Self> {
        if cx.try_global::<Installed>().is_none() {
            let dialog = cx.new(|cx| {
                let sonora = Sonora::global(cx);
                let (session, library, history, playback) = (
                    sonora.session.clone(),
                    sonora.library.clone(),
                    sonora.history.clone(),
                    sonora.playback.clone(),
                );
                cx.observe(&session, |_, _, cx| cx.notify()).detach();
                cx.observe(&library, |_, _, cx| cx.notify()).detach();
                cx.observe(&history, |_, _, cx| cx.notify()).detach();
                cx.observe(&playback, |_, _, cx| cx.notify()).detach();
                // a move to another page, a card's or Back's, takes the dialog away
                cx.observe(&router::trail(cx), |this: &mut Self, _, cx| {
                    if this.shown {
                        this.shown = false;
                        this.focus.clear();
                        cx.notify();
                    }
                })
                .detach();
                Self {
                    session,
                    shown: false,
                    focus: ModalFocus::new(cx),
                }
            });
            cx.set_global(Installed(dialog));
        }
        cx.global::<Installed>().0.clone()
    }

    /// Opens the dialog and asks for the history again, so its recent tracks are current.
    pub fn open(window: &mut Window, cx: &mut App) {
        let history = Sonora::global(cx).history.clone();
        history.update(cx, |history, cx| history.refresh(cx));
        Self::entity(cx).update(cx, |this, cx| {
            this.shown = true;
            this.focus.take_own(window, cx);
            cx.notify();
        });
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = false;
        self.focus.release(window, cx);
        cx.notify();
    }

    /// Closes the dialog, handing focus back, and then opens `destination`. Moving to the page
    /// already on show changes nothing in history, so the dialog cannot wait to hear of the move.
    fn leave_for(destination: Destination, window: &mut Window, cx: &mut App) {
        Self::entity(cx).update(cx, |this, cx| this.close(window, cx));
        navigate(destination, cx);
    }

    /// The picture, the name, and which account they come from. The account's email stays out,
    /// since it is how the account signs in rather than who the listener is.
    fn identity(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let picture = theme.metrics.cover * PICTURE;
        let profile = match self.session.read(cx).state() {
            SessionState::SignedIn(profile) => Some(profile.clone()),
            _ => None,
        };
        let provider = self
            .session
            .read(cx)
            .providers()
            .find(|info| info.active)
            .map(|info| info.name.to_string());

        div()
            .flex()
            .items_center()
            .gap(theme.metrics.pad * 2.)
            .child(match &profile {
                Some(profile) => match &profile.avatar {
                    Some(avatar) => Avatar::new(Some(avatar.clone()))
                        .size(picture)
                        .into_any_element(),
                    None => Initials::new(profile.display_name.clone(), picture).into_any_element(),
                },
                None => Skeleton::new().size(picture).circle().into_any_element(),
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(match &profile {
                        Some(profile) => Label::new(profile.display_name.clone())
                            .spoken("profile-name")
                            .text_size(theme.text(Text::Heading))
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .into_any_element(),
                        None => Skeleton::new()
                            .w(picture * 2.)
                            .h(theme.text(Text::Heading))
                            .into_any_element(),
                    })
                    .children(provider.map(|provider| {
                        Label::new(t!("profile-account", provider = provider))
                            .spoken("profile-account")
                            .text_color(theme.muted_foreground)
                            .text_size(theme.text(Text::Small))
                    }))
                    .child(
                        Label::new(t!("profile-identity-note"))
                            .spoken("profile-identity-note")
                            .text_color(theme.muted_foreground)
                            .text_size(theme.text(Text::Small)),
                    )
                    .child(
                        div().pt_1().child(
                            Button::new("profile-account-settings")
                                .outline()
                                .small()
                                .icon("icons/settings.svg")
                                .label(t!("profile-account-settings"))
                                .on_click(|_, window, cx| {
                                    let account = Destination::Settings(SettingsPage::Account);
                                    Self::leave_for(account, window, cx)
                                }),
                        ),
                    ),
            )
            .into_any_element()
    }

    /// How much the listener keeps in the library they play from, counted from what it holds.
    fn library(&self, cx: &mut Context<Self>) -> AnyElement {
        let shelf = self.session.read(cx).primary_shelf();
        let library = Sonora::global(cx).library.read(cx);
        let card = InfoCard::new(t!("profile-library")).spoken("profile-library-card");
        let counts = match library.state(shelf) {
            LibraryState::Ready(_) => {
                let state = library.state(shelf);
                [
                    ("profile-fact-songs", "nav-songs", state.tracks().len()),
                    (
                        "profile-fact-playlists",
                        "nav-playlists",
                        state.playlists().len(),
                    ),
                    ("profile-fact-albums", "nav-albums", state.albums().len()),
                    ("profile-fact-artists", "nav-artists", state.artists().len()),
                ]
            }
            LibraryState::Loading => {
                return card
                    .child(Skeleton::new().w_full().h(cx.theme().metrics.list_row))
                    .into_any_element();
            }
            LibraryState::Empty | LibraryState::Failed(_) => {
                return card
                    .child(Vacancy::new(t!("profile-library-none")).spoken("profile-library-none"))
                    .into_any_element();
            }
        };

        card.child(
            div()
                .flex()
                .flex_col()
                .children(
                    counts
                        .into_iter()
                        .enumerate()
                        .map(|(index, (id, key, count))| {
                            Fact::new(i18n::lookup(key, None), count.to_string())
                                .striped(index % 2 == 1)
                                .spoken(id)
                        }),
                ),
        )
        .into_any_element()
    }

    /// The track playing now, which opens its page, or a line saying nothing plays.
    fn now_playing(&self, cx: &mut Context<Self>) -> AnyElement {
        let track = Sonora::global(cx).playback.read(cx).track().cloned();
        let card = InfoCard::new(t!("profile-now-playing")).spoken("profile-now-playing-card");
        match track {
            Some(track) => {
                let key = occurrence_keys(std::slice::from_ref(&track)).remove(0);
                card.child(track_card("profile-now", key, 0, 1, &track))
            }
            None => card.child(Vacancy::new(t!("profile-nothing-playing")).spoken("profile-idle")),
        }
        .into_any_element()
    }

    /// The last tracks the listener played, newest first, each opening its page.
    fn recent(&self, cx: &mut Context<Self>) -> AnyElement {
        let history = Sonora::global(cx).history.read(cx);
        let card = InfoCard::new(t!("profile-recent")).spoken("profile-recent-card");
        // the card lists songs rather than plays, so one played twice lists once, at its latest
        let mut seen = HashSet::new();
        let tracks: Vec<Track> = history
            .tracks()
            .iter()
            .filter(|track| track.id.as_ref().is_none_or(|id| seen.insert(id.clone())))
            .take(LISTED)
            .cloned()
            .collect();
        let rows = match (history.state(), tracks.is_empty()) {
            (_, false) => {
                let count = tracks.len();
                tracks
                    .iter()
                    .zip(occurrence_keys(&tracks))
                    .enumerate()
                    .map(|(index, (track, key))| {
                        track_card("profile-recent", key, index, count, track)
                    })
                    .collect::<Vec<_>>()
            }
            (HistoryState::Loading, true) => vec![
                Skeleton::new()
                    .w_full()
                    .h(cx.theme().metrics.list_row)
                    .into_any_element(),
            ],
            (HistoryState::Failed, true) => vec![
                Vacancy::new(t!("profile-recent-failed"))
                    .spoken("profile-recent-failed")
                    .into_any_element(),
            ],
            (HistoryState::Ready, true) => vec![
                Vacancy::new(t!("profile-recent-none"))
                    .spoken("profile-recent-none")
                    .into_any_element(),
            ],
        };
        card.child(div().flex().flex_col().children(rows))
            .into_any_element()
    }

    /// The first playlists of the library, each opening its page.
    fn playlists(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shelf = self.session.read(cx).primary_shelf();
        let playlists: Vec<Playlist> = Sonora::global(cx)
            .library
            .read(cx)
            .state(shelf)
            .playlists()
            .iter()
            .take(LISTED)
            .cloned()
            .collect();
        if playlists.is_empty() {
            return None;
        }
        let count = playlists.len();
        Some(
            InfoCard::new(t!("nav-playlists"))
                .spoken("profile-playlists-card")
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .children(playlists.into_iter().enumerate().map(|(index, playlist)| {
                            let id = SharedString::from(playlist.id.text());
                            let detail = match playlist.track_count {
                                0 => SharedString::default(),
                                count => t!("profile-playlist-tracks", count = count),
                            };
                            Card::new(
                                SharedString::from(format!("profile-playlist-{id}")),
                                playlist.name,
                            )
                            .cover(playlist.cover)
                            .fallback("icons/list-music.svg")
                            .meta(detail)
                            .aria_position_in_set(index + 1)
                            .aria_size_of_set(count)
                            .press(move |_, window, cx| {
                                Self::leave_for(Destination::Playlist(id.clone()), window, cx)
                            })
                        })),
                )
                .into_any_element(),
        )
    }
}

impl Render for ProfileDialog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // the dialog belongs to the account signed in when it opened
        let signed_in = matches!(self.session.read(cx).state(), SessionState::SignedIn(_));
        if !self.shown || !signed_in {
            return div().into_any_element();
        }
        let identity = self.identity(cx);
        let library = self.library(cx);
        let now_playing = self.now_playing(cx);
        let recent = self.recent(cx);
        let playlists = self.playlists(cx);

        Modal::new("profile-dialog", t!("account-profile"))
            .w(cx.theme().metrics.cover * WIDTH)
            .focus(self.focus.handle())
            .close_button()
            .child(identity)
            .child(library)
            .child(now_playing)
            .child(recent)
            .when_some(playlists, |modal, playlists| modal.child(playlists))
            .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .into_any_element()
    }
}

/// One track as a card with its cover and artists, opening the track's page, its element id
/// made of `kind` and `key`. A track with no id to open draws the same card with nothing to press.
fn track_card(
    kind: &'static str,
    key: SharedString,
    index: usize,
    count: usize,
    track: &Track,
) -> AnyElement {
    let id = track
        .id
        .as_ref()
        .map(|id| SharedString::from(id.to_string()));
    Card::new(
        SharedString::from(format!("{kind}-{key}")),
        track.name.clone(),
    )
    .cover(track.cover.as_deref().map(str::to_owned))
    .fallback("icons/music.svg")
    .meta(SharedString::from(track.artists.to_string()))
    .aria_position_in_set(index + 1)
    .aria_size_of_set(count)
    .when_some(id, |card, id| {
        card.press(move |_, window, cx| {
            ProfileDialog::leave_for(Destination::Song(id.clone()), window, cx)
        })
    })
    .into_any_element()
}

/// A key for each of `tracks` that names the play rather than its place in the list: the track's
/// id, or its name when it has none, with the time it was played. A key met again gets a count
/// after it, so every key stays unique and keeps to its track from frame to frame.
fn occurrence_keys(tracks: &[Track]) -> Vec<SharedString> {
    let mut met: HashMap<String, usize> = HashMap::new();
    tracks
        .iter()
        .map(|track| {
            let name = match &track.id {
                Some(id) => id.to_string(),
                None => format!("untitled:{}", track.name),
            };
            let played = track.added_at.map(|at| at.to_string()).unwrap_or_default();
            let base = format!("{name}@{played}");
            let seen = met.entry(base.clone()).or_default();
            *seen += 1;
            match *seen {
                1 => SharedString::from(base),
                repeat => SharedString::from(format!("{base}#{repeat}")),
            }
        })
        .collect()
}
