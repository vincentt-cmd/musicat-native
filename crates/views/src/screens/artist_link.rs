//! The owner's dialog for linking an artist to their page on another service, by that page's
//! link. Linking is `state::ArtistDetail`'s to do, and this only takes the link.

use gpui::prelude::*;
use gpui::{App, Context, Entity, Focusable as _, Render, Window, div};
use i18n::t;
use state::ArtistDetail;
use ui::{ActiveTheme as _, Button, Field, Form, Input, Modal, ModalFocus, single_line};

/// How wide the dialog is, in covers.
const WIDTH: f32 = 4.5;

/// Takes the link of the artist's page on another service, pasted or typed, while it is open.
pub(crate) struct ArtistLinkDialog {
    detail: Entity<ArtistDetail>,
    link: Entity<Input>,
    focus: ModalFocus,
    open: bool,
}

impl ArtistLinkDialog {
    pub(crate) fn new(detail: Entity<ArtistDetail>, cx: &mut Context<Self>) -> Self {
        let link = cx.new(|cx| Input::new("artist-link-hint", cx));
        cx.observe(&link, |_, _, cx| cx.notify()).detach();
        Self {
            detail,
            link,
            focus: ModalFocus::new(cx),
            open: false,
        }
    }

    pub(crate) fn show(&mut self, cx: &mut Context<Self>) {
        self.open = true;
        cx.notify();
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Puts the dialog away with the field emptied, as Escape does.
    pub(crate) fn hide(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        cx.notify();
    }

    /// The link in the field, when there is one.
    fn wanted(&self, cx: &App) -> Option<String> {
        let text = single_line(self.link.read(cx).text().trim());
        (!text.is_empty()).then_some(text)
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(link) = self.wanted(cx) else {
            return;
        };
        self.detail
            .update(cx, |detail, cx| detail.link_outside(link, cx));
        self.close(window, cx);
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.release(window, cx);
        self.link.update(cx, |input, cx| input.set_text("", cx));
        self.hide(cx);
    }
}

impl Render for ArtistLinkDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            if self.focus.leave(window, cx) {
                let link = self.link.clone();
                window.defer(cx, move |_, cx| {
                    link.update(cx, |input, cx| input.set_text("", cx))
                });
            }
            return div().into_any_element();
        }
        let target = self.link.read(cx).focus_handle(cx);
        self.focus.enter_with(&target, window, cx);

        let theme = *cx.theme();
        let ready = self.wanted(cx).is_some();

        Modal::new("artist-link", t!("artist-link-title"))
            .focus(self.focus.handle())
            .w(theme.metrics.cover * WIDTH)
            .detail(t!("artist-link-detail"))
            .child(Form::new("artist-link-form").field(Field::new(&self.link, cx)))
            .action(
                Button::new("cancel-artist-link")
                    .ghost()
                    .label(t!("common-cancel"))
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .action(
                Button::new("confirm-artist-link")
                    .primary()
                    .disabled(!ready)
                    .label(t!("artist-link-save"))
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
            .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .on_submit(cx.listener(|this, _, window, cx| this.save(window, cx)))
            .into_any_element()
    }
}
