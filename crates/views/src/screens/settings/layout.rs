//! Where settings put things inside their dialog. The dialog stands centred over the window,
//! with the categories and the search in a column of their own beside the pages, or a rail of
//! category icons under the search where the dialog is narrow. Each page has a fixed title row
//! with the close button, and one content column centred under it scrolls on its own. The
//! dialog, the pages and the equalizer all work the places out here from the same numbers.

use gpui::prelude::*;
use gpui::{AnyElement, App, Div, Entity, Pixels, SharedString, Size, Window, div, px, size};
use router::{Destination, SettingsPage};
use ui::{ActiveTheme as _, Button, Label, Room, Scrollbar, Scroller, effects};

use crate::chrome::Chrome;

/// How wide the content column grows at most.
const COLUMN: Pixels = px(760.);
/// How far the rows dissolve as they scroll under the title row, which is also how far below it
/// a revealed setting stops.
const FADE_TAIL: Pixels = px(16.);
/// How wide the dialog grows at most, in covers.
const DIALOG_WIDTH: f32 = 7.;
/// How tall the dialog grows at most, in covers.
const DIALOG_HEIGHT: f32 = 5.4;
/// How wide the edge of the surface the page stands on is, its one-pixel border.
const PANE_EDGE: Pixels = px(1.);
/// How wide the column of categories beside the pages stands, in list rows.
const NAV_COLUMN: f32 = 4.2;

/// How the dialog shows its categories.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Nav {
    /// A column beside the pages, with the search above the categories' names.
    Column,
    /// The search across the top and a rail of category icons, named by tooltips, for a dialog
    /// too narrow to give the names a column.
    Rail,
}

/// The places of the settings parts in their dialog.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Layout {
    /// The dialog's own size, which stops short of the window's edges on a small window.
    pub(crate) dialog: Size<Pixels>,
    /// How the dialog shows its categories.
    pub(crate) nav: Nav,
    /// How wide the categories stand beside the pages.
    pub(crate) side: Pixels,
    /// How far the content column and the title row keep from the pane's sides.
    pub(crate) margin: Pixels,
    /// How wide the content column is.
    pub(crate) width: Pixels,
}

impl Layout {
    /// The places for the dialog over the window as it is now. The dialog keeps the window's
    /// inset all round and the title bar clear above it, as every dialog does, and grows no
    /// larger than `DIALOG_WIDTH` by `DIALOG_HEIGHT` covers. The content column is as wide as
    /// the pane beside the categories leaves after the margins, up to `COLUMN`.
    pub(crate) fn of(window: &Window, cx: &App) -> Self {
        let metrics = cx.theme().metrics;
        let room = metrics.inset * 2.;
        let width = (Chrome::window_width(window) - room)
            .min(metrics.cover * DIALOG_WIDTH)
            .max(Pixels::ZERO);
        let height = (window.viewport_size().height - metrics.title_bar - room)
            .min(metrics.cover * DIALOG_HEIGHT)
            .max(Pixels::ZERO);
        let (nav, side) = match Room::of(width).fits(Room::Wide) {
            true => (Nav::Column, metrics.list_row * NAV_COLUMN),
            false => (Nav::Rail, metrics.control + metrics.pad * 2.),
        };
        // the page stands on a surface inset by the pad all round, inside its own edge
        let pane = (width - side - metrics.pad * 2. - PANE_EDGE * 2.).max(Pixels::ZERO);
        let margin = match Room::of(pane) {
            Room::Tight | Room::Snug => metrics.pad * 2.,
            Room::Roomy | Room::Wide | Room::Vast | Room::Grand => metrics.inset,
        };

        Self {
            dialog: size(width, height),
            nav,
            side,
            margin,
            width: (pane - margin * 2.).clamp(Pixels::ZERO, COLUMN),
        }
    }

    /// The ladder step of the content column, which the pages lay their rows and cards out by.
    pub(crate) fn room(&self) -> Room {
        Room::of(self.width)
    }

    /// How far below the top of the scrolling page content stands clear of the fade, which is
    /// where a revealed setting or section is put.
    pub(crate) fn clear(&self) -> Pixels {
        FADE_TAIL
    }

    /// Dissolves the rows as they scroll up under the title row.
    pub(crate) fn fade<E: Styled>(&self, element: E) -> E {
        match effects() {
            true => element.fade_edges(self.clear(), Pixels::ZERO),
            false => element,
        }
    }
}

/// The top of a page: the back link to the tab a drill-in opened from, and the title, which is
/// `named` when given and otherwise the name of the tab's first page or the drill-in's own,
/// with `trailing` at its end, as the switch that turns the page's feature on.
fn title(
    destination: &Destination,
    named: Option<SharedString>,
    trailing: Option<AnyElement>,
    cx: &App,
) -> Div {
    let theme = cx.theme();
    let (parent, page) = match destination {
        Destination::Equalizer => (Some(SettingsPage::Sound), "settings-equalizer"),
        Destination::Settings(page) => match page.parent() {
            Some(parent) => (Some(parent), page.key()),
            None => (None, page.tab().lead().key()),
        },
        _ => (None, "nav-settings"),
    };

    div()
        .flex()
        .flex_col()
        .items_start()
        .children(parent.map(|parent| {
            Button::new("settings-back")
                .ghost()
                .small()
                .icon("icons/chevron-left.svg")
                .label(i18n::lookup(parent.tab().key(), None))
                .tint(theme.muted_foreground)
                .ml(-theme.metrics.pad)
                .on_click(move |_, _, cx| router::up(Destination::Settings(parent), cx))
        }))
        .child(headline(
            named.unwrap_or_else(|| i18n::lookup(page, None)),
            trailing,
            cx,
        ))
}

/// The title a later page of a tab opens on, a step smaller than the tab's own so the fixed
/// title row stays the page's heading, with `trailing` at its end.
pub(crate) fn section_title(page: SettingsPage, trailing: Option<AnyElement>, cx: &App) -> Div {
    let label = i18n::lookup(page.key(), None);
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .min_h(cx.theme().metrics.control)
        .child(
            Label::new(label.clone())
                .text_size(cx.theme().text(ui::Text::Large))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .heading(SharedString::from(format!("settings-title-{label}")), 1),
        )
        .children(trailing)
}

/// A page's large title, standing as tall as a field, and the top heading screen readers find on
/// the page, with `trailing` at the far end of its line.
fn headline(label: SharedString, trailing: Option<AnyElement>, cx: &App) -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .h(cx.theme().metrics.field)
        .child(
            Label::new(label.clone())
                .title()
                .heading(SharedString::from(format!("settings-title-{label}")), 1),
        )
        .children(trailing)
}

/// A settings page laid out in its pane of the dialog: the title row with the close button fixed
/// at the top, and the children in a column centred under it, scrolling on their own and
/// dissolving as they pass under the title row. The title is the page's own name unless `named`
/// gives another.
#[derive(IntoElement)]
pub(crate) struct SettingsFrame {
    id: &'static str,
    scrollbar: Entity<Scrollbar>,
    destination: Destination,
    named: Option<SharedString>,
    trailing: Option<AnyElement>,
    children: Vec<AnyElement>,
}

impl SettingsFrame {
    pub(crate) fn new(
        id: &'static str,
        scrollbar: &Entity<Scrollbar>,
        destination: Destination,
    ) -> Self {
        Self {
            id,
            scrollbar: scrollbar.clone(),
            destination,
            named: None,
            trailing: None,
            children: Vec::new(),
        }
    }

    /// Titles the page `named` in place of its own name, as while a search shows its results.
    pub(crate) fn named(mut self, named: SharedString) -> Self {
        self.named = Some(named);
        self
    }

    /// Stands `trailing` at the title's end, as the switch that turns the page's feature on.
    pub(crate) fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }
}

impl ParentElement for SettingsFrame {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for SettingsFrame {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let layout = Layout::of(window, cx);
        let theme = *cx.theme();
        // the title keeps clear of the dialog's close button in the pane's corner
        let header = div()
            .flex_none()
            .flex()
            .justify_center()
            .px(layout.margin)
            .pt(layout.margin)
            .pb(theme.metrics.pad)
            .child(
                div()
                    .w(layout.width)
                    .pr(theme.metrics.control_small)
                    .child(title(&self.destination, self.named, self.trailing, cx)),
            );

        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div().relative().flex_1().min_h_0().child(
                    layout
                        .fade(Scroller::new(self.id, &self.scrollbar))
                        .flex()
                        .flex_col()
                        .items_center()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_none()
                                .w(layout.width)
                                .pt(theme.metrics.pad)
                                .pb(layout.margin)
                                .children(self.children),
                        ),
                ),
            )
    }
}
