use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{AnyElement, AnyView, App, Context, Entity, FocusHandle, Render, Window, div};
use i18n::t;
use router::{Destination, SettingsPage, SettingsTab, navigate};
use ui::{ActiveTheme as _, Button, Modal};

use super::layout::Nav;
use super::{Layout, SettingsView};
use crate::screens::equalizer::EqualizerView;
use crate::shared::nav::{nav_icon, nav_row};

/// The dialog settings open in, centred over the page they were opened on: the search and the
/// categories in a column of their own, and the page of the category on show beside them. A
/// dialog too narrow for that column puts the search across its top and the categories in a
/// rail of icons. Escape, the close button and a click outside step out of whatever is open
/// inside it first, and close it once nothing is, back onto the page beneath.
pub struct SettingsModal {
    view: Entity<SettingsView>,
    /// The equalizer's page, which opens from Sound in the same pane.
    equalizer: Entity<EqualizerView>,
    /// The category clicked last, kept free of the hover shade until the pointer leaves it, so
    /// the change of selection never flashes.
    calm: Option<SettingsTab>,
    /// What holds the keyboard while the equalizer is on show, since its page has no focus of
    /// its own to hold it in the dialog.
    focus: FocusHandle,
}

impl SettingsModal {
    pub fn new(
        view: Entity<SettingsView>,
        equalizer: Entity<EqualizerView>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        cx.observe(&router::trail(cx), |_, _, cx| cx.notify())
            .detach();
        Self {
            view,
            equalizer,
            calm: None,
            focus: cx.focus_handle(),
        }
    }

    /// What holds the keyboard while settings are open, so keys and Tab stay in the dialog: the
    /// settings page's own focus, or the dialog's while the equalizer is on show.
    pub(crate) fn dialog_focus(&self, cx: &App) -> FocusHandle {
        match router::trail(cx).read(cx).current() {
            Destination::Equalizer => self.focus.clone(),
            _ => self.view.read(cx).dialog_focus(),
        }
    }

    /// The categories as buttons, the one on show chosen. A search chooses none, since its
    /// results come from all of them.
    fn categories(&self, nav: Nav, cx: &mut Context<Self>) -> Vec<Button> {
        let theme = *cx.theme();
        let chosen = match self.view.read(cx).searching() {
            true => None,
            false => router::trail(cx)
                .read(cx)
                .current()
                .settings_page()
                .map(SettingsPage::tab),
        };
        let calm = self.calm;
        // Studio holds the library owner's tools, so only an account that may use them sees it
        let studio = super::studio::uploads_open(cx);
        let tabs: Vec<SettingsTab> = SettingsTab::ALL
            .into_iter()
            .filter(|tab| *tab != SettingsTab::Studio || studio)
            .collect();
        let count = tabs.len();
        let accent = theme.sidebar_accent;

        tabs.into_iter()
            .enumerate()
            .map(|(index, tab)| {
                let button = match nav {
                    Nav::Column => nav_row(tab.id(), tab.key(), theme.muted_foreground, accent)
                        .icon(tab.icon())
                        .w_full(),
                    Nav::Rail => nav_icon(
                        tab.id(),
                        tab.key(),
                        tab.icon(),
                        theme.muted_foreground,
                        accent,
                    ),
                };
                button
                    .tab()
                    .selected(chosen == Some(tab))
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(count)
                    .when(calm == Some(tab), Button::hoverless)
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if !hovered && this.calm == Some(tab) {
                            this.calm = None;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.calm = Some(tab);
                        this.view.update(cx, |view, cx| view.clear_search(cx));
                        navigate(Destination::Settings(tab.lead()), cx);
                    }))
            })
            .collect()
    }
}

impl Render for SettingsModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = Layout::of(window, cx);
        let theme = *cx.theme();
        let search = self
            .view
            .update(cx, |view, cx| view.search_field(window, cx));
        let categories = self.categories(layout.nav, cx);
        let list = div()
            .id("settings-categories")
            .role(Role::TabList)
            .aria_label(t!("nav-settings"))
            .flex()
            .flex_col()
            .gap_px()
            .min_h_0()
            .overflow_y_scroll()
            .children(categories);
        let page: AnyView = match router::trail(cx).read(cx).current() {
            Destination::Equalizer => self.equalizer.clone().into(),
            _ => self.view.clone().into(),
        };
        let pad = theme.metrics.pad;
        let close = {
            let (view, equalizer) = (self.view.clone(), self.equalizer.clone());
            Button::new("settings-close")
                .icon("icons/x.svg")
                .small()
                .ghost()
                .tooltip("settings-close")
                .on_click(move |_, _, cx| dismiss(&view, &equalizer, cx))
        };
        let pane = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(page)
            .child(div().absolute().top(pad).right(pad).child(close));

        let body: AnyElement = match layout.nav {
            Nav::Column => div()
                .flex()
                .size_full()
                .child(
                    div()
                        .flex_none()
                        .w(layout.side)
                        .h_full()
                        .flex()
                        .flex_col()
                        .gap(pad * 2.)
                        .p(pad * 2.)
                        .border_r_1()
                        .border_color(theme.border)
                        .child(search)
                        .child(list.flex_1()),
                )
                .child(pane)
                .into_any_element(),
            Nav::Rail => div()
                .flex()
                .flex_col()
                .size_full()
                .child(
                    div()
                        .flex_none()
                        .p(pad * 2.)
                        .border_b_1()
                        .border_color(theme.border)
                        .child(search),
                )
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_h_0()
                        .child(
                            div()
                                .flex_none()
                                .w(layout.side)
                                .h_full()
                                .flex()
                                .flex_col()
                                .items_center()
                                .py(pad)
                                .border_r_1()
                                .border_color(theme.border)
                                .child(list),
                        )
                        .child(pane),
                )
                .into_any_element(),
        };

        let view = self.view.clone();
        let equalizer = self.equalizer.clone();
        Modal::new("settings-dialog", t!("nav-settings"))
            .pane(div().size_full().track_focus(&self.focus).child(body))
            .on_dismiss(move |_, _, cx| dismiss(&view, &equalizer, cx))
            .w(layout.dialog.width)
            .h(layout.dialog.height)
    }
}

/// Steps out of whatever is open in the page on show, a dialog, a menu, the search or a shortcut
/// being recorded, and closes settings once nothing is. The equalizer's own menus go first, then
/// the search the dialog shares across its pages.
fn dismiss(view: &Entity<SettingsView>, equalizer: &Entity<EqualizerView>, cx: &mut App) {
    let equalized = match router::trail(cx).read(cx).current() {
        Destination::Equalizer => equalizer.update(cx, |view, cx| {
            let stepped = view.escape();
            if stepped {
                cx.notify();
            }
            stepped
        }),
        _ => false,
    };
    let stepped = equalized || view.update(cx, |view, cx| view.escape(cx));
    if !stepped {
        router::close_settings(cx);
    }
}
