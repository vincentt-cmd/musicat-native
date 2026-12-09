//! The listener's profile, opened from the account button: who they are, then cards of what they
//! listen to that they arrange, hide and keep for friends, with an editor for the name, handle,
//! bio and picture beside it, and a demo of the social side.
//!
//! What Musicat can answer is real: the account's name, the library, the history kept on this
//! computer and the song playing. What it cannot store yet stays on this computer for the
//! account it was made under, until Musicat quits: the edited identity, the cards' order, ranges
//! and audience. Friends, requests, presence of others and sharing have no backend at all, so
//! they show on a made-up profile under a demo banner, and nothing done there leaves the dialog.

mod cards;
mod demo;

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, Focusable as _, FontWeight, Global, PathPromptOptions,
    Pixels, ScrollHandle, SharedString, Task, Window, div, point,
};
use i18n::t;
use logic::profile::{BIO_MAX, CardKind, Draft, DraftError, Layout, NAME_MAX, Range, Visibility};
use music::{ItemId, UserProfile};
use router::{Destination, SettingsPage, navigate};
use state::{Session, SessionState, Sonora};
use ui::{
    ActiveTheme as _, Avatar, Badge, Button, Field, Form, Initials, Input, Label, MenuItem, Modal,
    ModalFocus, Picker, Popovers, Room, Text,
};

use crate::chrome::Chrome;
use demo::Friendship;

/// How wide the profile stands at most, in covers.
const WIDTH: f32 = 6.;
/// How wide the editor beside the profile stands, in covers.
const EDITOR: f32 = 2.6;
/// How tall the dialog grows at most, in covers.
const HEIGHT: f32 = 5.6;
/// How large the picture in the identity header stands, in covers.
const PICTURE: f32 = 0.62;
/// How large the presence dot on the picture is, as a share of the picture.
const DOT: f32 = 0.22;

/// The profile dialog, drawn by the root over whichever shell is up. Every opening starts at the
/// top of the listener's own profile with nothing open in it, while what they kept stays.
pub(crate) struct ProfileDialog {
    session: Entity<Session>,
    shown: bool,
    focus: ModalFocus,
    /// The menus of the cards and of the demo's friendship.
    popovers: Popovers,
    scroll: ScrollHandle,
    editor_scroll: ScrollHandle,
    view: View,
    /// The editor while it is open, with the picture it holds.
    editing: Option<Editing>,
    /// Whether the pinned playlists card lists the library's playlists to choose from.
    choosing: bool,
    /// What each account kept on this computer, by account id, so one account never shows what
    /// another arranged.
    kept: HashMap<String, Kept>,
    name: Entity<Input>,
    handle: Entity<Input>,
    bio: Entity<Input>,
    picking: Option<Task<()>>,
}

/// Whose profile the dialog shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    /// The listener's own.
    Own,
    /// The made-up listener of the social demo, seen as a visitor.
    Demo(Friendship),
}

/// The editor's picture, which the fields do not hold.
struct Editing {
    picture: Option<String>,
    /// Whether Save was pressed with a field left wrong, so the fields say what is wrong.
    tried: bool,
}

/// What one account kept on this computer for its profile, until Musicat quits.
#[derive(Clone, Default)]
struct Kept {
    saved: Option<Draft>,
    layout: Layout,
    ranges: HashMap<CardKind, Range>,
    visibility: HashMap<CardKind, Visibility>,
    pinned: Option<Vec<ItemId>>,
}

/// The identity the header draws.
struct Identity {
    name: SharedString,
    handle: Option<SharedString>,
    bio: Option<SharedString>,
    picture: Option<String>,
}

/// Where the dialog puts its parts at the window's size.
#[derive(Clone, Copy)]
struct Frame {
    width: Pixels,
    height: Pixels,
    editor: Pixels,
    /// Whether the editor fits beside the profile, rather than in its place.
    beside: bool,
    /// Whether the cards stand in two columns.
    columns: bool,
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
                let name = cx.new(|cx| Input::new("profile-edit-name-placeholder", cx));
                let handle = cx.new(|cx| Input::new("profile-edit-handle-placeholder", cx));
                let bio = cx.new(|cx| Input::new("profile-edit-bio-placeholder", cx));
                // the profile beside the editor follows what is typed
                for input in [&name, &handle, &bio] {
                    cx.observe(input, |_, _, cx| cx.notify()).detach();
                }
                Self {
                    session,
                    shown: false,
                    focus: ModalFocus::new(cx),
                    popovers: Popovers::default(),
                    scroll: ScrollHandle::new(),
                    editor_scroll: ScrollHandle::new(),
                    view: View::Own,
                    editing: None,
                    choosing: false,
                    kept: HashMap::new(),
                    name,
                    handle,
                    bio,
                    picking: None,
                }
            });
            cx.set_global(Installed(dialog));
        }
        cx.global::<Installed>().0.clone()
    }

    /// Opens the dialog at the top of the listener's own profile, with no editor, chooser, menu
    /// or demo left open from before, and asks for the history again so its plays are current.
    pub fn open(window: &mut Window, cx: &mut App) {
        let history = Sonora::global(cx).history.clone();
        history.update(cx, |history, cx| history.refresh(cx));
        Self::entity(cx).update(cx, |this, cx| {
            this.reset();
            this.shown = true;
            this.focus.take_own(window, cx);
            cx.notify();
        });
    }

    /// Puts the dialog back to how every opening starts. What the account kept stays.
    fn reset(&mut self) {
        self.view = View::Own;
        self.editing = None;
        self.choosing = false;
        self.picking = None;
        self.popovers.close();
        self.scroll.set_offset(point(Pixels::ZERO, Pixels::ZERO));
        self.editor_scroll
            .set_offset(point(Pixels::ZERO, Pixels::ZERO));
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = false;
        self.reset();
        self.focus.release(window, cx);
        cx.notify();
    }

    /// Steps out of the topmost thing open in the dialog, a menu, the playlist chooser or the
    /// editor, and closes the dialog once nothing is.
    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.popovers.any() {
            self.popovers.close();
        } else if self.choosing {
            self.choosing = false;
        } else if self.editing.is_some() {
            self.cancel_edit(window, cx);
        } else {
            self.close(window, cx);
            return;
        }
        cx.notify();
    }

    /// Closes the dialog, handing focus back, and then opens `destination`. Moving to the page
    /// already on show changes nothing in history, so the dialog cannot wait to hear of the move.
    fn leave_for(destination: Destination, window: &mut Window, cx: &mut App) {
        Self::entity(cx).update(cx, |this, cx| this.close(window, cx));
        navigate(destination, cx);
    }

    /// The signed-in account, whose profile the dialog belongs to.
    fn account(&self, cx: &App) -> Option<UserProfile> {
        match self.session.read(cx).state() {
            SessionState::SignedIn(profile) => Some(profile.clone()),
            _ => None,
        }
    }

    /// What the signed-in account kept, or the defaults when it kept nothing.
    fn kept(&self, cx: &App) -> Kept {
        self.account(cx)
            .and_then(|account| self.kept.get(&account.id).cloned())
            .unwrap_or_default()
    }

    /// Changes what the signed-in account keeps.
    fn keep(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Kept)) {
        let Some(account) = self.account(cx) else {
            return;
        };
        change(self.kept.entry(account.id).or_default());
        cx.notify();
    }

    /// The draft the editor's fields and picture hold now.
    fn draft(&self, cx: &App) -> Draft {
        Draft {
            name: self.name.read(cx).text().to_owned(),
            handle: self.handle.read(cx).text().to_owned(),
            bio: self.bio.read(cx).text().to_owned(),
            picture: self
                .editing
                .as_ref()
                .and_then(|editing| editing.picture.clone()),
        }
    }

    /// The identity the header shows: the editor's draft while it is open, then what the account
    /// kept on this computer, then the account's own name and picture.
    fn identity(&self, cx: &App) -> Option<Identity> {
        let account = self.account(cx)?;
        let draft = match self.editing.is_some() {
            true => Some(self.draft(cx).tidied()),
            false => self.kept(cx).saved,
        };
        let text = |text: String| Some(SharedString::from(text)).filter(|text| !text.is_empty());
        Some(match draft {
            Some(draft) => Identity {
                name: text(draft.name).unwrap_or_else(|| account.display_name.clone().into()),
                handle: text(draft.handle),
                bio: text(draft.bio),
                picture: draft.picture,
            },
            None => Identity {
                name: account.display_name.clone().into(),
                handle: None,
                bio: None,
                picture: account.avatar,
            },
        })
    }

    fn start_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(account) = self.account(cx) else {
            return;
        };
        let draft = self.kept(cx).saved.unwrap_or_else(|| Draft {
            name: account.display_name.clone(),
            handle: String::new(),
            bio: String::new(),
            picture: account.avatar,
        });
        for (input, text) in [
            (&self.name, draft.name),
            (&self.handle, draft.handle),
            (&self.bio, draft.bio),
        ] {
            input.update(cx, |input, cx| input.set_text(text, cx));
        }
        self.editing = Some(Editing {
            picture: draft.picture,
            tried: false,
        });
        self.popovers.close();
        self.editor_scroll
            .set_offset(point(Pixels::ZERO, Pixels::ZERO));
        let target = self.name.read(cx).focus_handle(cx);
        self.focus.take(&target, window, cx);
        cx.notify();
    }

    fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.picking = None;
        let own = self.focus.handle().clone();
        self.focus.take(&own, window, cx);
        cx.notify();
    }

    /// Keeps the draft on this computer for the account, once every field is right.
    fn save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_none() {
            return;
        }
        let draft = self.draft(cx);
        if !draft.errors().is_empty() {
            if let Some(editing) = self.editing.as_mut() {
                editing.tried = true;
            }
            cx.notify();
            return;
        }
        let draft = draft.tidied();
        self.keep(cx, |kept| kept.saved = Some(draft));
        self.cancel_edit(window, cx);
    }

    /// Asks for a picture on this computer for the editor's draft.
    fn choose_picture(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        self.picking = Some(cx.spawn(async move |this, cx| {
            let picked = match receiver.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                _ => None,
            };
            this.update(cx, |this, cx| {
                if let (Some(path), Some(editing)) = (picked, this.editing.as_mut()) {
                    editing.picture = Some(format!("file://{}", path.display()));
                }
                this.picking = None;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Where the parts go at the window's size: the dialog keeps the window's inset all round
    /// and the title bar clear, the editor stands beside the profile while the profile keeps
    /// room enough, and the cards take two columns on a wide profile.
    fn frame(&self, window: &Window, cx: &App) -> Frame {
        let metrics = cx.theme().metrics;
        let room = metrics.inset * 2.;
        let available = (Chrome::window_width(window) - room).max(Pixels::ZERO);
        let height = (window.viewport_size().height - metrics.title_bar - room)
            .min(metrics.cover * HEIGHT)
            .max(Pixels::ZERO);
        let editor = metrics.cover * EDITOR;
        let profile = metrics.cover * WIDTH;
        let editing = self.editing.is_some();
        let beside = editing && Room::of(available - editor).fits(Room::Roomy);
        let width = match beside {
            true => (profile + editor).min(available),
            false => profile.min(available),
        };
        let shown = match (editing, beside) {
            (true, true) => width - editor,
            _ => width,
        };
        Frame {
            width,
            height,
            editor: match beside {
                true => editor,
                false => width,
            },
            beside,
            columns: Room::of(shown).fits(Room::Wide),
        }
    }

    /// The row on top of the profile: its name, the demo's badge, and the close button.
    fn title_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px(theme.metrics.inset)
            .pt(theme.metrics.pad * 2.)
            .pb(theme.metrics.pad)
            .child(
                Label::new(t!("account-profile"))
                    .heading("profile-title", 2)
                    .text_size(theme.text(Text::Heading))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .when(matches!(self.view, View::Demo(_)), |row| {
                row.child(Badge::text(t!("profile-demo-badge")))
            })
            .child(div().flex_1())
            .child(
                Button::new("profile-close")
                    .icon("icons/x.svg")
                    .small()
                    .ghost()
                    .tooltip("profile-close")
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .into_any_element()
    }

    /// The picture, with the presence dot when the listener is online.
    fn picture(identity: &Identity, online: bool, size: Pixels, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let dot = size * DOT;
        div()
            .relative()
            .flex_none()
            .size(size)
            .child(match &identity.picture {
                Some(picture) => Avatar::new(Some(picture.clone()))
                    .size(size)
                    .into_any_element(),
                None => Initials::new(identity.name.clone(), size).into_any_element(),
            })
            .when(online, |this| {
                this.child(
                    div()
                        .absolute()
                        .right(Pixels::ZERO)
                        .bottom(Pixels::ZERO)
                        .size(dot)
                        .rounded_full()
                        .bg(theme.status_success)
                        .border_2()
                        .border_color(theme.background),
                )
            })
            .into_any_element()
    }

    /// The name, the handle, the presence line and the bio beside the picture.
    fn identity_block(
        &self,
        identity: &Identity,
        presence: SharedString,
        online: bool,
        cx: &App,
    ) -> AnyElement {
        let theme = cx.theme();
        let picture = theme.metrics.cover * PICTURE;
        div()
            .flex()
            .gap(theme.metrics.pad * 2.)
            .min_w_0()
            .child(Self::picture(identity, online, picture, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        Label::new(identity.name.clone())
                            .spoken("profile-name")
                            .text_size(theme.text(Text::Title))
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate(),
                    )
                    .children(identity.handle.clone().map(|handle| {
                        Label::new(t!("profile-handle", handle = handle.to_string()))
                            .spoken("profile-handle")
                            .text_color(theme.muted_foreground)
                            .truncate()
                    }))
                    .child(
                        Label::new(presence)
                            .spoken("profile-presence")
                            .text_color(theme.muted_foreground)
                            .text_size(theme.text(Text::Small)),
                    )
                    .children(identity.bio.clone().map(|bio| {
                        div().pt_1().line_clamp(3).child(
                            Label::new(bio)
                                .spoken("profile-bio")
                                .text_size(theme.text(Text::Small)),
                        )
                    })),
            )
            .into_any_element()
    }

    /// The listener's own header: who they are, then their actions, side by side on a wide
    /// profile and one under the other on a narrow one.
    fn own_header(&self, frame: Frame, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let Some(identity) = self.identity(cx) else {
            return div().into_any_element();
        };
        let playing = matches!(
            Sonora::global(cx).playback.read(cx).state(),
            state::PlaybackState::Playing
        );
        let presence = match playing {
            true => t!("profile-presence-listening"),
            false => t!("profile-presence-online"),
        };
        let provider = self
            .session
            .read(cx)
            .providers()
            .find(|info| info.active)
            .map(|info| info.name.to_string());
        let kept_locally = self.editing.is_none() && self.kept(cx).saved.is_some();

        let actions = div()
            .flex()
            .flex_col()
            .gap_2()
            .when(frame.columns, |this| this.items_end())
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("profile-share")
                            .outline()
                            .small()
                            .icon("icons/link.svg")
                            .label(t!("profile-share"))
                            .tooltip("profile-share-unavailable")
                            .disabled(true),
                    )
                    .when(self.editing.is_none(), |row| {
                        row.child(
                            Button::new("profile-edit")
                                .outline()
                                .small()
                                .icon("icons/pencil.svg")
                                .label(t!("profile-edit"))
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.start_edit(window, cx)),
                                ),
                        )
                    })
                    .child(
                        Button::new("profile-account-settings")
                            .ghost()
                            .small()
                            .icon("icons/settings.svg")
                            .label(t!("profile-account-settings"))
                            .on_click(|_, window, cx| {
                                let account = Destination::Settings(SettingsPage::Account);
                                Self::leave_for(account, window, cx)
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Label::new(t!("profile-friends-unavailable"))
                            .spoken("profile-friends-unavailable")
                            .text_color(theme.muted_foreground)
                            .text_size(theme.text(Text::Small)),
                    )
                    .child(
                        Button::new("profile-demo-open")
                            .ghost()
                            .small()
                            .icon("icons/users-round-collaboration.svg")
                            .label(t!("profile-demo-open"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.view = View::Demo(Friendship::None);
                                this.popovers.close();
                                this.scroll.set_offset(point(Pixels::ZERO, Pixels::ZERO));
                                cx.notify();
                            })),
                    ),
            );

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .gap(theme.metrics.inset)
                    .when(!frame.columns, |this| this.flex_col())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.identity_block(&identity, presence, true, cx)),
                    )
                    .child(actions),
            )
            .children(provider.map(|provider| {
                Label::new(t!("profile-account", provider = provider))
                    .spoken("profile-account")
                    .text_color(theme.muted_foreground)
                    .text_size(theme.text(Text::Small))
            }))
            .when(kept_locally, |this| {
                this.child(
                    Label::new(t!("profile-kept-locally"))
                        .spoken("profile-kept-locally")
                        .text_color(theme.muted_foreground)
                        .text_size(theme.text(Text::Small)),
                )
            })
            .into_any_element()
    }

    /// The demo's banner and the made-up listener's header, with the friend request controls
    /// that move through the demo's states and send nothing.
    fn demo_header(
        &self,
        friendship: Friendship,
        frame: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let identity = Identity {
            name: demo::NAME.into(),
            handle: Some(demo::HANDLE.into()),
            bio: Some(demo::BIO.into()),
            picture: None,
        };
        let set = |friendship: Friendship| {
            move |this: &mut Self, _: &gpui::ClickEvent, _: &mut Window, cx: &mut Context<Self>| {
                this.view = View::Demo(friendship);
                cx.notify();
            }
        };
        let request = match friendship {
            Friendship::None => div().child(
                Button::new("profile-demo-add")
                    .primary()
                    .small()
                    .label(t!("profile-friend-add"))
                    .on_click(cx.listener(set(Friendship::Sent))),
            ),
            Friendship::Sent => div().child(
                Button::new("profile-demo-sent")
                    .outline()
                    .small()
                    .icon("icons/clock.svg")
                    .label(t!("profile-friend-sent"))
                    .tooltip("profile-friend-cancel")
                    .on_click(cx.listener(set(Friendship::None))),
            ),
            Friendship::Received => div()
                .flex()
                .gap_2()
                .child(
                    Button::new("profile-demo-accept")
                        .primary()
                        .small()
                        .icon("icons/check.svg")
                        .label(t!("profile-friend-accept"))
                        .on_click(cx.listener(set(Friendship::Friends))),
                )
                .child(
                    Button::new("profile-demo-decline")
                        .outline()
                        .small()
                        .icon("icons/x.svg")
                        .tooltip("profile-friend-decline")
                        .on_click(cx.listener(set(Friendship::None))),
                ),
            Friendship::Friends => {
                let me = cx.entity().downgrade();
                div().child(
                    Picker::new(
                        "profile-demo-friend",
                        &self.popovers,
                        t!("profile-friend-status"),
                    )
                    .name(t!("profile-friend-status"))
                    .item(
                        MenuItem::new("profile-demo-remove", t!("profile-friend-remove"))
                            .icon("icons/x.svg")
                            .on_click(move |_, _, cx| {
                                me.update(cx, |this, cx| {
                                    this.view = View::Demo(Friendship::None);
                                    cx.notify();
                                })
                                .ok();
                            }),
                    ),
                )
            }
        };
        let me = cx.entity().downgrade();
        let states = Friendship::ALL.into_iter().map(move |state| {
            let me = me.clone();
            MenuItem::new(
                SharedString::from(format!("profile-demo-state-{}", state.key())),
                i18n::lookup(state.key(), None),
            )
            .checked(state == friendship)
            .on_click(move |_, _, cx| {
                me.update(cx, |this, cx| {
                    this.view = View::Demo(state);
                    cx.notify();
                })
                .ok();
            })
        });
        let friends =
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Label::new(t!("profile-friends", count = demo::FRIEND_COUNT))
                        .spoken("profile-demo-friends")
                        .text_color(theme.muted_foreground)
                        .text_size(theme.text(Text::Small)),
                )
                .child(div().flex().children(demo::FRIENDS.iter().enumerate().map(
                    |(index, name)| {
                        div()
                            .when(index > 0, |this| this.ml(-theme.metrics.pad))
                            .rounded_full()
                            .border_2()
                            .border_color(theme.background)
                            .child(Initials::new(*name, theme.metrics.control_small))
                    },
                )));

        div()
            .flex()
            .flex_col()
            .gap(theme.metrics.inset)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p(theme.metrics.pad * 2.)
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.secondary.opacity(0.45))
                    .child(
                        Label::new(t!("profile-demo-title"))
                            .spoken("profile-demo-title")
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        Label::new(t!("profile-demo-detail"))
                            .spoken("profile-demo-detail")
                            .text_color(theme.muted_foreground)
                            .text_size(theme.text(Text::Small)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                Button::new("profile-demo-back")
                                    .outline()
                                    .small()
                                    .icon("icons/chevron-left.svg")
                                    .label(t!("profile-demo-back"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.view = View::Own;
                                        this.popovers.close();
                                        this.scroll.set_offset(point(Pixels::ZERO, Pixels::ZERO));
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Picker::new(
                                    "profile-demo-state",
                                    &self.popovers,
                                    i18n::lookup(friendship.key(), None),
                                )
                                .name(t!("profile-demo-state"))
                                .width(Picker::WIDE)
                                .items(states),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(theme.metrics.inset)
                    .when(!frame.columns, |this| this.flex_col())
                    .child(div().flex_1().min_w_0().child(self.identity_block(
                        &identity,
                        t!("profile-presence-listening"),
                        true,
                        cx,
                    )))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .when(frame.columns, |this| this.items_end())
                            .child(friends)
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(
                                        Button::new("profile-demo-share")
                                            .outline()
                                            .small()
                                            .icon("icons/link.svg")
                                            .label(t!("profile-share"))
                                            .tooltip("profile-share-unavailable")
                                            .disabled(true),
                                    )
                                    .child(request),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// The editor: the picture, the fields with what is wrong with them, a note that the edit
    /// stays on this computer, and Cancel and Save. A narrow dialog puts a preview of the
    /// identity on top, since the profile it edits is not beside it.
    fn editor(&self, frame: Frame, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let Some(editing) = &self.editing else {
            return div().into_any_element();
        };
        let draft = self.draft(cx);
        let errors = match editing.tried {
            true => draft.errors(),
            false => draft
                .errors()
                .into_iter()
                .filter(|error| !matches!(error, DraftError::NameEmpty))
                .collect(),
        };
        let has = |error: DraftError| errors.contains(&error);
        let name_error = match (has(DraftError::NameEmpty), has(DraftError::NameLong)) {
            (true, _) => Some(t!("profile-edit-name-empty")),
            (_, true) => Some(t!("profile-edit-name-long", max = NAME_MAX)),
            _ => None,
        };
        let handle_error =
            has(DraftError::HandleInvalid).then(|| t!("profile-edit-handle-invalid"));
        let bio_error =
            has(DraftError::BioLong).then(|| t!("profile-edit-bio-long", max = BIO_MAX));
        let picture = theme.metrics.cover * PICTURE;
        let preview = (!frame.beside)
            .then(|| self.identity(cx))
            .flatten()
            .map(|identity| self.identity_block(&identity, t!("profile-edit-preview"), false, cx));

        let body = div()
            .flex()
            .flex_col()
            .gap(theme.metrics.inset)
            .p(theme.metrics.inset)
            .children(preview)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme.metrics.pad * 2.)
                    .child(Self::picture(
                        &Identity {
                            name: draft.name.clone().into(),
                            handle: None,
                            bio: None,
                            picture: draft.picture.clone(),
                        },
                        false,
                        picture,
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                Button::new("profile-edit-picture")
                                    .outline()
                                    .small()
                                    .icon("icons/image.svg")
                                    .label(t!("profile-edit-picture"))
                                    .disabled(self.picking.is_some())
                                    .on_click(
                                        cx.listener(|this, _, _, cx| this.choose_picture(cx)),
                                    ),
                            )
                            .child(
                                Button::new("profile-edit-picture-remove")
                                    .ghost()
                                    .small()
                                    .label(t!("profile-edit-picture-remove"))
                                    .disabled(draft.picture.is_none())
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(editing) = this.editing.as_mut() {
                                            editing.picture = None;
                                        }
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
            .child(
                Form::new("profile-form")
                    .field(
                        Field::new(&self.name, cx)
                            .label(t!("profile-edit-name"))
                            .error(name_error),
                    )
                    .field(
                        Field::new(&self.handle, cx)
                            .label(t!("profile-edit-handle"))
                            .error(handle_error),
                    )
                    .field(
                        Field::new(&self.bio, cx)
                            .label(t!("profile-edit-bio"))
                            .error(bio_error),
                    ),
            )
            .child(
                Label::new(t!(
                    "profile-edit-counts",
                    name = draft.name.trim().chars().count(),
                    name_max = NAME_MAX,
                    bio = draft.bio.trim().chars().count(),
                    bio_max = BIO_MAX
                ))
                .spoken("profile-edit-counts")
                .text_color(theme.muted_foreground)
                .text_size(theme.text(Text::Small)),
            )
            .child(
                Label::new(t!("profile-edit-local-note"))
                    .spoken("profile-edit-local-note")
                    .text_color(theme.muted_foreground)
                    .text_size(theme.text(Text::Small)),
            );

        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(frame.editor)
            .h_full()
            .when(frame.beside, |this| {
                this.border_l_1().border_color(theme.border)
            })
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .px(theme.metrics.inset)
                    .pt(theme.metrics.pad * 2.)
                    .pb(theme.metrics.pad)
                    .child(
                        Label::new(t!("profile-edit-title"))
                            .heading("profile-edit-title", 2)
                            .text_size(theme.text(Text::Heading))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .when(!frame.beside, |row| {
                        row.child(div().flex_1()).child(
                            Button::new("profile-edit-close")
                                .icon("icons/x.svg")
                                .small()
                                .ghost()
                                .tooltip("profile-close")
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.close(window, cx)),
                                ),
                        )
                    }),
            )
            .child(
                div()
                    .id("profile-editor-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.editor_scroll)
                    .child(body),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .gap_2()
                    .p(theme.metrics.inset)
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        Button::new("profile-edit-cancel")
                            .ghost()
                            .label(t!("common-cancel"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.cancel_edit(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("profile-edit-save")
                            .primary()
                            .label(t!("profile-edit-save"))
                            .disabled(!draft.errors().is_empty())
                            .on_click(
                                cx.listener(|this, _, window, cx| this.save_edit(window, cx)),
                            ),
                    ),
            )
            .into_any_element()
    }
}

impl Render for ProfileDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // the dialog belongs to the account signed in when it opened
        if !self.shown || self.account(cx).is_none() {
            return div().into_any_element();
        }
        let theme = *cx.theme();
        let frame = self.frame(window, cx);
        let profile_shown = self.editing.is_none() || frame.beside;

        let content = match self.view {
            View::Own => div()
                .flex()
                .flex_col()
                .gap(theme.metrics.inset)
                .child(self.own_header(frame, cx))
                .child(self.own_cards(frame, cx))
                .children(self.hidden_shelf(cx)),
            View::Demo(friendship) => div()
                .flex()
                .flex_col()
                .gap(theme.metrics.inset)
                .child(self.demo_header(friendship, frame, cx))
                .child(self.demo_cards(friendship, frame, cx)),
        };
        let profile = profile_shown.then(|| {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(self.title_row(cx))
                .child(
                    div()
                        .id("profile-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .child(
                            div()
                                .px(theme.metrics.inset)
                                .pb(theme.metrics.inset)
                                .child(content),
                        ),
                )
        });
        let editor = self.editing.is_some().then(|| self.editor(frame, cx));

        let pane = div()
            .id("profile-pane")
            .role(Role::Group)
            .aria_label(t!("account-profile"))
            .size_full()
            .flex()
            .children(profile)
            .children(editor);

        Modal::new("profile-dialog", t!("account-profile"))
            .focus(self.focus.handle())
            .pane(pane)
            .w(frame.width)
            .h(frame.height)
            .on_dismiss(cx.listener(|this, _, window, cx| this.dismiss(window, cx)))
            .on_submit(cx.listener(|this, _, window, cx| this.save_edit(window, cx)))
            .into_any_element()
    }
}

/// Now, in Unix seconds, which the ranges of the top lists count back from.
fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs() as i64)
        .unwrap_or_default()
}
