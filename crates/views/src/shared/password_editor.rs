//! The dialog that changes the signed-in account's password: the current one, then the new one
//! twice. `state::Session` makes the change and keeps why one failed, which shows in the form.

use gpui::prelude::*;
use gpui::{App, Context, Entity, FocusHandle, Global, SharedString, Window, div};
use i18n::t;
use music::Declined;
use state::{PasswordChange, Session, Sonora};
use ui::{ActiveTheme as _, Button, Dismiss, FORM_CONTEXT, Field, Form, Input, Modal, Submit};

pub(crate) struct PasswordEditor {
    session: Entity<Session>,
    current: Entity<Input>,
    new: Entity<Input>,
    again: Entity<Input>,
    shown: bool,
    /// Set once the change went out, so the dialog closes when it goes through.
    sent: bool,
    focus: FocusHandle,
    restore: Option<FocusHandle>,
}

struct Installed(Entity<PasswordEditor>);

impl Global for Installed {}

impl PasswordEditor {
    pub fn entity(cx: &mut App) -> Entity<Self> {
        if cx.try_global::<Installed>().is_none() {
            let editor = cx.new(|cx| {
                let session = Sonora::global(cx).session.clone();
                cx.observe(&session, |_, _, cx| cx.notify()).detach();
                let field = |name: &'static str, cx: &mut Context<Self>| {
                    let input = cx.new(|cx| Input::new("", cx).name(name).masked());
                    cx.observe(&input, |_, _, cx| cx.notify()).detach();
                    input
                };
                Self {
                    session,
                    current: field("settings-password-current", cx),
                    new: field("settings-password-new", cx),
                    again: field("settings-password-again", cx),
                    shown: false,
                    sent: false,
                    focus: cx.focus_handle(),
                    restore: None,
                }
            });
            cx.set_global(Installed(editor));
        }
        cx.global::<Installed>().0.clone()
    }

    pub fn open(window: &mut Window, cx: &mut App) {
        let editor = Self::entity(cx);
        editor.update(cx, |this, cx| this.show(window, cx));
    }

    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.restore = window.focused(cx);
        self.empty(cx);
        self.session
            .update(cx, |session, cx| session.settle_password(cx));
        self.current.update(cx, |input, cx| input.focus(window, cx));
        self.shown = true;
        self.sent = false;
        cx.notify();
    }

    fn empty(&mut self, cx: &mut Context<Self>) {
        for input in [&self.current, &self.new, &self.again] {
            input.update(cx, |input, cx| input.set_text("", cx));
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = false;
        self.sent = false;
        self.empty(cx);
        self.session
            .update(cx, |session, cx| session.settle_password(cx));
        if let Some(focus) = self.restore.take() {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    /// Whether every field is filled in and the new password was typed the same twice.
    fn ready(&self, cx: &App) -> bool {
        let new = self.new.read(cx).text();
        !self.current.read(cx).text().is_empty()
            && !new.is_empty()
            && self.again.read(cx).text() == new
    }

    /// Whether the second typing of the new password agrees with the first so far. An empty
    /// one has nothing to disagree with yet.
    fn matches(&self, cx: &App) -> bool {
        let again = self.again.read(cx).text();
        again.is_empty() || again == self.new.read(cx).text()
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        if !self.ready(cx) || self.changing(cx) {
            return;
        }
        let current = self.current.read(cx).text().to_owned();
        let new = self.new.read(cx).text().to_owned();
        self.sent = true;
        self.session
            .update(cx, |session, cx| session.change_password(current, new, cx));
    }

    fn changing(&self, cx: &App) -> bool {
        self.session.read(cx).password_change() == Some(&PasswordChange::Changing)
    }
}

impl Render for PasswordEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.shown {
            return div().into_any_element();
        }
        let session = self.session.read(cx);
        let outcome = session.password_change().cloned();
        // a change that went through leaves nothing behind, and its toast says so; an account
        // that signed out meanwhile takes the dialog with it
        if (self.sent && outcome.is_none()) || !session.changes_password() {
            cx.defer_in(window, |this, window, cx| this.close(window, cx));
        }
        let changing = outcome == Some(PasswordChange::Changing);
        let (wrong, refused) = match &outcome {
            Some(PasswordChange::Wrong) => (Some(t!("settings-password-wrong")), None),
            Some(PasswordChange::Declined(declined)) => (None, Some(declined_words(declined))),
            Some(PasswordChange::Failed) => (None, Some(t!("settings-password-failed"))),
            _ => (None, None),
        };
        let mismatch = (!self.matches(cx)).then(|| t!("settings-password-mismatch"));
        let ready = self.ready(cx) && !changing;

        div()
            .absolute()
            .inset_0()
            .key_context(FORM_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| {
                cx.stop_propagation();
                this.close(window, cx);
            }))
            .on_action(cx.listener(|this, _: &Submit, _, cx| {
                cx.stop_propagation();
                this.apply(cx);
            }))
            .child(
                Modal::new("password-editor", t!("settings-password-title"))
                    .w(cx.theme().metrics.cover * 2.8)
                    .child(
                        Form::new("password-form")
                            .field(
                                Field::new(&self.current, cx)
                                    .label(t!("settings-password-current"))
                                    .error(wrong),
                            )
                            .field(
                                Field::new(&self.new, cx)
                                    .label(t!("settings-password-new"))
                                    .error(refused),
                            )
                            .field(
                                Field::new(&self.again, cx)
                                    .label(t!("settings-password-again"))
                                    .error(mismatch),
                            ),
                    )
                    .action(
                        Button::new("cancel-password")
                            .ghost()
                            .label(t!("common-cancel"))
                            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                    )
                    .action(
                        Button::new("apply-password")
                            .primary()
                            .disabled(!ready)
                            .label(match changing {
                                true => t!("settings-password-changing"),
                                false => t!("settings-password-change"),
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.apply(cx))),
                    )
                    .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .into_any_element()
    }
}

/// What to tell the account's owner about a new password the service turned down. The service's
/// own words are shown as they came, since they are written for them.
fn declined_words(declined: &Declined) -> SharedString {
    match declined {
        Declined::Said(words) => SharedString::from(words.clone()),
        Declined::Incomplete => t!("settings-password-failed"),
        Declined::ShortPassword { least } => t!("welcome-invite-short-password", count = *least),
    }
}
