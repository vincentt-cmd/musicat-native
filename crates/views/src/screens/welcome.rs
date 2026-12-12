//! Musicat's front door: the screen that stands in for the whole app while no Musicat account is
//! signed in, after Musicat Desktop's sign-in page. The dithered cat fills the left half and the
//! right half asks for an email and a password, or for an invite code to join with. The sign-in
//! itself is the session's, the same one every provider goes through, so a kept session opens
//! straight into the library and signing out comes back here. The account it opens is the first
//! provider's that takes invites, so the view never names a provider.
//!
//! A run configured for the Musicat account signed in through the system browser has that
//! account in place of the invite-taking provider. The right half then holds only a heading and
//! Continue in browser, which signs in through the same session and opens the browser on the
//! address the sign-in asks for.

use gpui::Focusable as _;
use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, ObjectFit, Pixels, Render, ScrollHandle,
    SharedString, Window, div, img, px, relative,
};
use i18n::t;
use music::{Declined, Invite, SignIn, SignInProblem, SignInPrompt};
use state::{Failure, Session, SessionEvent, SessionState};
use ui::ActiveTheme as _;
use ui::{Button, Field, Form, Input, LEADING, Room, Scrollbar, Scroller, Text};

use super::login::LoginView;
use crate::chrome::Chrome;

/// The dithered cat, one for dark themes (light dots) and one for light themes (dark dots),
/// registered by the binary's asset source.
const ART_DARK: &str = "brand/musicat-welcome-dark.png";
const ART_LIGHT: &str = "brand/musicat-welcome-light.png";
/// The share of the window's width the artwork takes, as on Musicat Desktop (1.05 to 1).
const ART_SHARE: f32 = 1.05 / 2.05;
/// How wide the form's column stands.
const COLUMN: Pixels = px(360.);

pub struct WelcomeView {
    session: Entity<Session>,
    /// The provider the welcome signs in to: the Musicat account signed in through the browser,
    /// or else the first that takes invites. With none, the welcome is Sonora's own sign-in
    /// screen.
    slug: Option<&'static str>,
    /// Whether `slug` signs in through the system browser, which leaves the form out.
    browser: bool,
    /// The address the browser was last opened on, so a prompt redrawn is not opened twice.
    opened: Option<String>,
    /// Sonora's own sign-in screen, shown only when no provider takes invites. With Musicat
    /// there, no other provider or the music folders open the app without its account.
    others: Entity<LoginView>,
    /// Whether the form asks for an invite code to make an account, rather than signing in.
    joining: bool,
    email: Entity<Input>,
    password: Entity<Input>,
    code: Entity<Input>,
    name: Entity<Input>,
    /// Whether the session's sign-in failure belongs to what this form last sent, so a failure
    /// from the other form never shows under this one.
    signed_here: bool,
    /// The bar of the form's column, which scrolls on a window too short for it.
    scrollbar: Entity<Scrollbar>,
}

impl WelcomeView {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        let id = cx.entity_id();
        cx.observe(&session, |this, _, cx| {
            this.open_browser(cx);
            cx.notify();
        })
        .detach();
        let chrome = Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();
        let (slug, browser) = {
            let providers: Vec<_> = session.read(cx).providers().collect();
            match providers.iter().find(|info| info.browser) {
                Some(info) => (Some(info.slug), true),
                None => (
                    providers
                        .iter()
                        .find(|info| info.invites)
                        .map(|info| info.slug),
                    false,
                ),
            }
        };
        let others = cx.new(|cx| LoginView::new(session.clone(), cx));
        let email = cx.new(|cx| Input::new("", cx).name("welcome-email"));
        let password = cx.new(|cx| Input::new("", cx).name("welcome-password").masked());
        let code = cx.new(|cx| Input::new("welcome-code-hint", cx).name("welcome-code"));
        let name = cx.new(|cx| Input::new("", cx).name("welcome-name"));
        // a field marked as missing loses the mark as soon as something is typed into it
        for field in [&email, &password, &code, &name] {
            cx.observe(field, |_, field, cx| {
                if !field.read(cx).text().trim().is_empty() {
                    field.update(cx, |input, cx| input.set_invalid(false, cx));
                }
            })
            .detach();
        }
        // A password is spent once an account signs in, so the form a sign-out comes back to
        // never holds it. A failed sign-in signs nothing in and keeps it for the retry.
        cx.subscribe(&session, {
            let password = password.clone();
            move |this, _, event, cx| {
                if matches!(event, SessionEvent::SignedIn) {
                    this.signed_here = false;
                    password.update(cx, |input, cx| input.set_text("", cx));
                }
            }
        })
        .detach();
        Self {
            session,
            slug,
            browser,
            opened: None,
            others,
            joining: false,
            email,
            password,
            code,
            name,
            signed_here: false,
            scrollbar: cx.new(|_| {
                Scrollbar::new(ScrollHandle::new())
                    .watching(id)
                    .labelled("welcome-scroll")
            }),
        }
    }

    fn text(field: &Entity<Input>, cx: &App) -> String {
        field.read(cx).text().to_string()
    }

    /// Marks the empty fields among `needed` and moves the focus to the first of them. Returns
    /// whether every one of them holds something.
    fn filled(needed: &[&Entity<Input>], window: &mut Window, cx: &mut App) -> bool {
        let empty: Vec<&Entity<Input>> = needed
            .iter()
            .copied()
            .filter(|field| field.read(cx).text().trim().is_empty())
            .collect();
        for field in &empty {
            field.update(cx, |input, cx| input.set_invalid(true, cx));
        }
        if let Some(first) = empty.first() {
            let focus = first.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
        }
        empty.is_empty()
    }

    /// Whether a sign-in is under way, so another does not start while it runs.
    fn busy(&self, cx: &App) -> bool {
        self.session.read(cx).is_pending()
    }

    /// Opens the system browser on the address the browser sign-in asks for, once per address.
    fn open_browser(&mut self, cx: &mut Context<Self>) {
        if !self.browser {
            return;
        }
        let session = self.session.read(cx);
        let ours = session
            .providers()
            .any(|info| info.pending && Some(info.slug) == self.slug);
        let url = match session.state() {
            SessionState::Authorizing(Some(SignInPrompt::Url(url))) if ours => url.clone(),
            _ => return,
        };
        if self.opened.as_ref() == Some(&url) {
            return;
        }
        cx.open_url(&url);
        self.opened = Some(url);
    }

    /// Signs in to the Musicat account through the system browser, through the session.
    fn continue_in_browser(&mut self, cx: &mut Context<Self>) {
        let Some(slug) = self.slug else {
            return;
        };
        if self.busy(cx) {
            return;
        }
        self.signed_here = true;
        self.opened = None;
        self.session
            .update(cx, |session, cx| session.sign_in(slug, SignIn::Default, cx));
    }

    /// Whether an invite already made the account, so trying again only signs in and never
    /// spends the code twice.
    fn joined(&self, cx: &App) -> bool {
        self.slug
            .is_some_and(|slug| self.session.read(cx).invite_redeemed(slug))
    }

    /// Signs in to Musicat with the email and password typed, through the session. The project
    /// is the one the app is configured with, so nothing else is asked for.
    fn sign_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy(cx) || !Self::filled(&[&self.email, &self.password], window, cx) {
            return;
        }
        let (email, password) = (Self::text(&self.email, cx), Self::text(&self.password, cx));
        self.start(email, password, cx);
    }

    fn start(&mut self, email: String, password: String, cx: &mut Context<Self>) {
        let Some(slug) = self.slug else {
            return;
        };
        self.signed_here = true;
        let method = SignIn::Credentials {
            server: String::new(),
            username: email.trim().to_owned(),
            password,
        };
        self.session
            .update(cx, |session, cx| session.sign_in(slug, method, cx));
    }

    /// Makes the account with the invite code, then signs in to it, both through the session.
    /// Once the account exists, a second try only signs in.
    fn join(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(slug) = self.slug else {
            return;
        };
        if self.busy(cx) {
            return;
        }
        let joined = self.joined(cx);
        let needed = match joined {
            true => vec![&self.email, &self.password],
            false => vec![&self.code, &self.name, &self.email, &self.password],
        };
        if !Self::filled(&needed, window, cx) {
            return;
        }
        let (email, password) = (Self::text(&self.email, cx), Self::text(&self.password, cx));
        if joined {
            self.start(email, password, cx);
            return;
        }
        let invite = Invite {
            code: Self::text(&self.code, cx),
            name: Self::text(&self.name, cx),
            email,
            password,
        };
        self.signed_here = true;
        self.session
            .update(cx, |session, cx| session.redeem_invite(slug, invite, cx));
    }

    /// Switches between signing in and joining with an invite. The email and password carry
    /// over, and a refusal belongs to the form it came from.
    fn switch(&mut self, cx: &mut Context<Self>) {
        self.joining = !self.joining;
        self.signed_here = false;
        cx.notify();
    }

    /// Why the last sign-in or invite failed: in the provider's own words when it gave some,
    /// in the welcome's words for a refused invite or a wrong email or password, and as the app
    /// says it for anything else, such as a lost connection.
    fn failure(&self, cx: &App) -> Option<AnyElement> {
        if !self.signed_here {
            return None;
        }
        let slug = self.slug?;
        let failure: Failure = self
            .session
            .read(cx)
            .providers()
            .find(|info| info.slug == slug)?
            .error?;
        if self.browser {
            return Some(alert("welcome-failure", browser_problem(&failure), cx));
        }
        if let Some(declined) = &failure.declined {
            return Some(alert("welcome-failure", declined_words(declined), cx));
        }
        if failure.problem == Some(SignInProblem::Password) {
            return Some(alert("welcome-failure", t!("welcome-wrong-password"), cx));
        }
        Some(crate::shared::trouble::trouble(failure, false, cx))
    }

    /// The heading and the line under it.
    fn heading(&self, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        let (title, intro) = match self.joining {
            true => (t!("welcome-join-title"), Some(t!("welcome-join-intro"))),
            false => (
                t!("welcome-title"),
                (!self.browser).then(|| t!("welcome-intro")),
            ),
        };
        div()
            .flex()
            .flex_col()
            .gap_2()
            .mb_5()
            .child(
                div()
                    .id("welcome-title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(title.clone())
                    .text_size(theme.text(Text::Title))
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(relative(1.15))
                    .child(title),
            )
            .when_some(intro, |this, intro| {
                this.child(
                    div()
                        .text_size(theme.text(Text::Body))
                        .line_height(relative(LEADING))
                        .text_color(theme.muted_foreground)
                        .child(intro),
                )
            })
    }

    /// The fields, the error if there is one, and the button that sends them.
    fn form(&self, busy: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let joining = self.joining;
        // once the invite made the account, its code and name are spent and only shown
        let spent = self.joined(cx);
        let mut form = Form::new(match joining {
            true => "welcome-join",
            false => "welcome-sign-in",
        })
        .gap_3();
        if joining {
            form = form
                .field(
                    Field::new(&self.code, cx)
                        .label(t!("welcome-code"))
                        .when(spent, |this| this.note(t!("welcome-joined-note"))),
                )
                .field(Field::new(&self.name, cx).label(t!("welcome-name")));
        }
        form = form
            .field(Field::new(&self.email, cx).label(t!("welcome-email")))
            .field(Field::new(&self.password, cx).label(match joining {
                true => t!("welcome-new-password"),
                false => t!("welcome-password"),
            }))
            .on_submit(cx.listener(move |this, _, window, cx| match joining {
                true => this.join(window, cx),
                false => this.sign_in(window, cx),
            }));

        let signing = self.session.read(cx).is_pending();
        let label = match (joining, signing) {
            (false, false) => t!("welcome-sign-in"),
            (false, true) => t!("welcome-signing-in"),
            (true, false) => t!("welcome-join"),
            (true, true) => t!("welcome-joining"),
        };
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(form)
            .children(self.failure(cx))
            .child(
                Button::new("welcome-submit")
                    .primary()
                    .large()
                    .w_full()
                    .label(label)
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, window, cx| match joining {
                        true => this.join(window, cx),
                        false => this.sign_in(window, cx),
                    })),
            )
    }

    /// Continue in browser and what stands under it: what the browser is waiting on with a way
    /// to cancel, or why the last attempt failed with a way to try again.
    fn browser(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tint = cx.theme().muted_foreground;
        let busy = self.busy(cx);
        let waiting = matches!(self.session.read(cx).state(), SessionState::Authorizing(_));
        let failure = self.failure(cx);
        let label = match (busy, failure.is_some()) {
            (true, _) => t!("welcome-browser-waiting"),
            (false, true) => t!("welcome-browser-retry"),
            (false, false) => t!("welcome-browser"),
        };
        let note = t!("welcome-browser-note");
        div()
            .flex()
            .flex_col()
            .gap_3()
            .children(failure.filter(|_| !busy))
            .child(
                Button::new("welcome-browser")
                    .primary()
                    .large()
                    .w_full()
                    .icon("icons/external-link.svg")
                    .label(label)
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.continue_in_browser(cx))),
            )
            .when(waiting, |this| {
                this.child(
                    div()
                        .id("welcome-browser-note")
                        .role(Role::Status)
                        .aria_label(note.clone())
                        .text_size(cx.theme().text(Text::Small))
                        .line_height(relative(LEADING))
                        .text_color(tint)
                        .child(note),
                )
                .child(
                    Button::new("welcome-browser-cancel")
                        .ghost()
                        .small()
                        .tint(tint)
                        .label(t!("common-cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.session
                                .update(cx, |session, cx| session.cancel_sign_in(cx));
                        })),
                )
            })
    }

    /// The link under the form to the other form, signing in or joining with an invite.
    fn links(&self, busy: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let tint = cx.theme().muted_foreground;
        let switch = match self.joining {
            true => t!("welcome-have-account"),
            false => t!("welcome-have-invite"),
        };
        div().flex().flex_col().items_start().gap_1().mt_3().child(
            Button::new("welcome-switch")
                .ghost()
                .small()
                .tint(tint)
                .label(switch)
                .disabled(busy)
                .on_click(cx.listener(|this, _, _, cx| this.switch(cx))),
        )
    }
}

impl Render for WelcomeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        if self.slug.is_none() {
            return self.others.clone().into_any_element();
        }
        let busy = self.busy(cx);
        // on a narrow window the artwork steps aside and the form has the window alone
        let wide = Chrome::room(window, cx).fits(Room::Wide);
        let art = match theme.background.l < 0.5 {
            true => ART_DARK,
            false => ART_LIGHT,
        };
        div()
            .id("welcome")
            .relative()
            .flex()
            .size_full()
            .overflow_hidden()
            .bg(theme.background)
            .when(wide, |this| {
                this.child(
                    div()
                        .relative()
                        .h_full()
                        .w(relative(ART_SHARE))
                        .flex_none()
                        .overflow_hidden()
                        .child(
                            img(art)
                                .absolute()
                                .inset_0()
                                .size_full()
                                .object_fit(ObjectFit::Cover),
                        ),
                )
            })
            .child(
                // A window too short for the form scrolls it the way every page scrolls.
                div().flex_1().h_full().min_w_0().child(
                    Scroller::new("welcome-form", &self.scrollbar).child(
                        // it never shrinks below its content, so a form taller than the window
                        // scrolls from its top rather than being clipped around its middle
                        div()
                            .min_h_full()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .p(theme.metrics.inset)
                            .pt(theme.metrics.title_bar)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .w_full()
                                    .max_w(COLUMN)
                                    .child(self.heading(cx))
                                    .map(|this| match self.browser {
                                        true => this.child(self.browser(cx)),
                                        false => this
                                            .child(self.form(busy, cx))
                                            .child(self.links(busy, cx)),
                                    }),
                            ),
                    ),
                ),
            )
            .into_any_element()
    }
}

/// An error under the form, read out as soon as it shows.
fn alert(id: &'static str, words: SharedString, cx: &App) -> AnyElement {
    let theme = cx.theme();
    div()
        .id(id)
        .role(Role::Alert)
        .aria_label(words.clone())
        .text_size(theme.text(Text::Small))
        .line_height(relative(LEADING))
        // the theme's danger, lifted toward the text so it reads on a dark page as well
        .text_color(ui::mix(theme.danger, theme.foreground, 0.3))
        .child(words)
        .into_any_element()
}

/// What to tell the person about a browser sign-in that ended without an account.
fn browser_problem(failure: &Failure) -> SharedString {
    if failure.offline() {
        return t!("welcome-browser-unreachable");
    }
    match failure.problem {
        Some(SignInProblem::Cancelled) => t!("welcome-browser-declined"),
        Some(SignInProblem::Refused) => t!("welcome-browser-refused"),
        Some(SignInProblem::Network) => t!("welcome-browser-unreachable"),
        Some(SignInProblem::Credentials) => t!("welcome-browser-rejected"),
        _ => t!("welcome-browser-failed"),
    }
}

/// What to tell the person joining about an invite the provider turned down. The provider's own
/// words are shown as they came, since they are written for them.
fn declined_words(declined: &Declined) -> SharedString {
    match declined {
        Declined::Said(words) => SharedString::from(words.clone()),
        Declined::Incomplete => t!("welcome-invite-missing"),
        Declined::ShortPassword { least } => t!("welcome-invite-short-password", count = *least),
    }
}
