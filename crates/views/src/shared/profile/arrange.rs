//! Arranging the listener's own cards, laid out as Liner lays out a profile: the shown cards in a
//! two-column grid, then a dashed Hidden section only the owner sees, holding the hidden cards as
//! the same cards, faded. The owner drags a card to a new place in either: onto another card on
//! the same side they trade places, onto one across the hidden line it goes before it, and into
//! the room under a column it goes last there. The layout follows the pointer as it rests, the
//! card's place shows as an outline, and a drop outside the cards or Escape puts everything back.
//! Each card's menu still moves, shows and hides it for the keyboard.

use std::collections::HashMap;
use std::time::Duration;

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, Context, DragMoveEvent, Pixels, Point, SharedString, Task, WeakEntity,
    Window, div, point, px,
};
use i18n::t;
use logic::profile::{CardKind, Column, Drag, Layout, Over};
use ui::{ActiveTheme as _, Label, Text};

use super::cards::card_key;
use super::{Frame, ProfileDialog};

/// How long the pointer rests over a place before the layout makes room there, so passing over
/// cards on the way does not shuffle them.
const REST: Duration = Duration::from_millis(120);
/// How much of a hidden card shows, so it reads as set aside while staying legible.
const HIDDEN_FADE: f32 = 0.7;
/// The width of the Hidden section's dashed edge.
const BORDER: Pixels = px(1.);

/// A card in the owner's hand, as GPUI carries it.
#[derive(Clone, Copy)]
pub(super) struct DraggedCard(CardKind);

/// What the dialog keeps while a card is dragged.
pub(super) struct Dragging {
    drag: Drag,
    /// The layout on show, which a drop keeps.
    layout: Layout,
    /// Where each place a card can land was drawn at the last pointer move.
    zones: HashMap<Over, Bounds<Pixels>>,
    /// The place the pointer rests over, and the wait before the layout makes room there.
    resting: Over,
    /// Where the place the pointer rests over was drawn.
    resting_at: Option<Bounds<Pixels>>,
    settle: Option<Task<()>>,
    /// Where the last place the layout made room at was drawn. Cards of other heights shift
    /// under a pointer that stays put, so nothing else counts until the pointer leaves it.
    anchor: Option<Bounds<Pixels>>,
}

/// The card drawn under the pointer while it is dragged, lifted off the profile.
struct Lifted {
    dialog: WeakEntity<ProfileDialog>,
    kind: CardKind,
    width: Pixels,
}

impl Render for Lifted {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let kind = self.kind;
        let card = self
            .dialog
            .update(cx, |dialog, cx| dialog.own_card(kind, cx))
            .ok();
        div()
            .w(self.width)
            .font(crate::root::window_font(cx))
            .text_color(theme.foreground)
            .rounded(theme.radius)
            .bg(theme.popover)
            .shadow_lg()
            .children(card)
    }
}

impl ProfileDialog {
    /// The layout the owner sees: the one a drag shows while it is under way.
    pub(super) fn arranged(&self, cx: &App) -> Layout {
        match &self.dragging {
            Some(dragging) => dragging.layout.clone(),
            None => self.kept(cx).layout,
        }
    }

    /// Whether a card of the listener's own is being dragged.
    pub(super) fn dragging(&self) -> bool {
        self.dragging.is_some()
    }

    /// Lets go of a drag without keeping where it got to, for Escape.
    pub(super) fn cancel_drag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dragging = None;
        cx.stop_active_drag(window);
        cx.notify();
    }

    /// The owner's cards: the shown grid, or the room to drag one back to when none is shown,
    /// then the Hidden section. While the editor is open the cards stay put and the Hidden
    /// section steps away, as in Liner.
    pub(super) fn arrangement(&mut self, frame: Frame, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let gap = theme.metrics.pad * 2.;
        let layout = self.arranged(cx);
        let editable = self.editing.is_none();
        let held = self.dragging.is_some();
        // the width a lifted card is drawn at, which is a column's or the profile's
        let content = frame.profile - theme.metrics.inset * 2.;
        let shown_width = match frame.columns {
            true => (content - gap) / 2.,
            false => content,
        };
        let hidden_room = content - (theme.metrics.pad * 1.5 + BORDER) * 2.;
        let hidden_width = match frame.columns {
            true => (hidden_room - gap) / 2.,
            false => hidden_room,
        };

        let shown = match layout.nothing_shown() && editable {
            true => self.empty_zone(
                "profile-shown-empty",
                Column::shown(0),
                t!("profile-shown-empty"),
                cx,
            ),
            false => self.grid(
                split(&layout, false, frame.columns),
                editable,
                shown_width,
                theme.metrics.pad,
                cx,
            ),
        };
        let hidden = editable.then(|| {
            let count = layout.hidden.iter().map(Vec::len).sum::<usize>();
            let body = match count {
                0 => self.empty_zone(
                    "profile-hidden-empty",
                    Column::hidden(0),
                    t!("profile-hidden-empty"),
                    cx,
                ),
                _ => self.grid(
                    split(&layout, true, frame.columns),
                    true,
                    hidden_width,
                    theme.metrics.pad * 1.5,
                    cx,
                ),
            };
            div()
                .id("profile-hidden")
                .role(Role::Group)
                .aria_label(t!("profile-hidden"))
                .flex()
                .flex_col()
                .gap(theme.metrics.pad * 1.5)
                .p(theme.metrics.pad * 1.5)
                // the grid's room under its columns stands in for the padding at the foot
                .when(count > 0, |this| this.pb_0())
                .rounded(theme.radius)
                .border_1()
                .border_dashed()
                .border_color(match held {
                    true => theme.muted_foreground,
                    false => theme.border,
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(Label::new(t!("profile-hidden")).eyebrow())
                        .child(
                            Label::new(t!("profile-hidden-caption"))
                                .spoken("profile-hidden-caption")
                                .text_color(theme.muted_foreground)
                                .text_size(theme.text(Text::Small)),
                        ),
                )
                .child(body)
        });

        div()
            .id("profile-arrangement")
            .flex()
            .flex_col()
            // the shown grid's room under its columns is the space above the Hidden section
            .when(!editable || layout.nothing_shown(), |this| {
                this.gap(theme.metrics.inset)
            })
            .when(held, |this| this.cursor_grabbing())
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<DraggedCard>, _, cx| {
                    this.hover(event.event.position, cx)
                }),
            )
            .on_drop(cx.listener(|this, _: &DraggedCard, _, cx| this.drop_card(cx)))
            .child(shown)
            .children(hidden)
            .into_any_element()
    }

    /// Columns of cards, each with the room under its last card a card can land in, at least
    /// `foot` tall whether or not a card is held, so picking one up shifts nothing.
    fn grid(
        &mut self,
        columns: Vec<(Column, Vec<CardKind>)>,
        editable: bool,
        width: Pixels,
        foot: Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let gap = theme.metrics.pad * 2.;
        let mut built = Vec::new();
        for (column, kinds) in columns {
            let slots: Vec<AnyElement> = kinds
                .into_iter()
                .map(|kind| self.slot(kind, column.hidden, editable, width, cx))
                .collect();
            let tail = editable.then(|| {
                div()
                    .id(SharedString::from(format!(
                        "profile-tail-{}-{}",
                        match column.hidden {
                            true => "hidden",
                            false => "shown",
                        },
                        column.index
                    )))
                    .flex_1()
                    .min_h(foot)
                    .on_drag_move(cx.listener(
                        move |this, event: &DragMoveEvent<DraggedCard>, _, _| {
                            this.track(Over::ColumnEnd(column), event.bounds)
                        },
                    ))
            });
            built.push(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(gap)
                    .children(slots)
                    .children(tail),
            );
        }
        div().flex().gap(gap).children(built).into_any_element()
    }

    /// One card in its place, which the owner can pick up. The card being dragged leaves an
    /// outline where it will land, drawn around an invisible copy so the outline keeps its size.
    fn slot(
        &mut self,
        kind: CardKind,
        hidden: bool,
        editable: bool,
        width: Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let key = card_key(kind);
        let lifted = self
            .dragging
            .as_ref()
            .is_some_and(|dragging| dragging.drag.card == kind);
        let card = self.own_card(kind, cx);
        let me = cx.entity().downgrade();
        div()
            .id(SharedString::from(format!("{key}-slot")))
            .when(hidden && !lifted, |this| this.opacity(HIDDEN_FADE))
            .when(editable, |this| {
                this.cursor_grab()
                    .on_drag(DraggedCard(kind), move |dragged, _, _, cx| {
                        let kind = dragged.0;
                        me.update(cx, |this, cx| this.pick_up(kind, cx)).ok();
                        let dialog = me.clone();
                        cx.new(|cx| {
                            let released = dialog.clone();
                            cx.on_release(move |_: &mut Lifted, cx| {
                                released.update(cx, |this, cx| this.let_go(cx)).ok();
                            })
                            .detach();
                            Lifted {
                                dialog,
                                kind,
                                width,
                            }
                        })
                    })
                    .on_drag_move(cx.listener(
                        move |this, event: &DragMoveEvent<DraggedCard>, _, _| {
                            this.track(Over::Card(kind), event.bounds)
                        },
                    ))
            })
            .map(|this| match lifted {
                true => this.child(
                    div()
                        .rounded(theme.radius)
                        .border_1()
                        .border_dashed()
                        .border_color(theme.muted_foreground)
                        .bg(theme.secondary.opacity(0.3))
                        .child(
                            div()
                                .id(SharedString::from(format!("{key}-held")))
                                .opacity(0.)
                                .child(card),
                        ),
                ),
                false => this.child(card),
            })
            .into_any_element()
    }

    /// A dashed room standing in for an empty grid, which takes a dropped card into `column`.
    fn empty_zone(
        &mut self,
        id: &'static str,
        column: Column,
        text: SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let held = self.dragging.is_some();
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .min_h(theme.metrics.list_row * 2.)
            .px(theme.metrics.inset)
            .rounded(theme.radius)
            .border_1()
            .border_dashed()
            .border_color(match held {
                true => theme.muted_foreground,
                false => theme.border,
            })
            .on_drag_move(
                cx.listener(move |this, event: &DragMoveEvent<DraggedCard>, _, _| {
                    this.track(Over::ColumnEnd(column), event.bounds)
                }),
            )
            .child(
                Label::new(text)
                    .spoken(SharedString::from(format!("{id}-text")))
                    .text_color(match held {
                        true => theme.foreground,
                        false => theme.muted_foreground,
                    })
                    .text_size(theme.text(Text::Small)),
            )
            .into_any_element()
    }

    /// Starts a drag of `kind` from the layout the account kept.
    fn pick_up(&mut self, kind: CardKind, cx: &mut Context<Self>) {
        let start = self.kept(cx).layout;
        self.dragging = Some(Dragging {
            drag: Drag::new(kind, start.clone()),
            layout: start,
            zones: HashMap::new(),
            resting: Over::Nothing,
            resting_at: None,
            settle: None,
            anchor: None,
        });
        self.popovers.close();
        self.choosing = false;
        cx.notify();
    }

    /// Notes where a place a card can land is drawn.
    fn track(&mut self, over: Over, bounds: Bounds<Pixels>) {
        if let Some(dragging) = self.dragging.as_mut() {
            dragging.zones.insert(over, bounds);
        }
    }

    /// Follows the pointer: finds the place under it from where the places were drawn at the
    /// last move, waits for it to rest there, and scrolls the profile when it nears an edge.
    fn hover(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let theme = *cx.theme();
        let Some(dragging) = self.dragging.as_mut() else {
            return;
        };
        let found = dragging
            .zones
            .iter()
            .find(|(_, bounds)| bounds.contains(&position))
            .map(|(over, bounds)| (*over, *bounds));
        // the places note themselves again after this, each as it is drawn now
        dragging.zones.clear();
        match dragging.anchor {
            Some(anchor) if anchor.contains(&position) => {}
            Some(_) => {
                // out of the anchor, the place under the pointer counts afresh
                dragging.anchor = None;
                dragging.resting = Over::Nothing;
            }
            None => {}
        }
        let over = found.map(|(over, _)| over).unwrap_or(Over::Nothing);
        if dragging.anchor.is_none() && over != dragging.resting {
            dragging.resting = over;
            dragging.resting_at = found.map(|(_, bounds)| bounds);
            dragging.settle = dragging.drag.target(over).map(|_| {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(REST).await;
                    this.update(cx, |this, cx| this.settle(over, cx)).ok();
                })
            });
        }

        let view = self.scroll.bounds();
        let edge = theme.metrics.list_row;
        let step = theme.metrics.list_row / 3.;
        let offset = self.scroll.offset();
        let lowest = -self.scroll.max_offset().y;
        let next = match (
            position.y < view.top() + edge,
            position.y > view.bottom() - edge,
        ) {
            (true, _) => (offset.y + step).min(Pixels::ZERO),
            (_, true) => (offset.y - step).max(lowest),
            _ => offset.y,
        };
        if next != offset.y {
            self.scroll.set_offset(point(offset.x, next));
            cx.notify();
        }
    }

    /// Makes room where the pointer came to rest.
    fn settle(&mut self, over: Over, cx: &mut Context<Self>) {
        let Some(dragging) = self.dragging.as_mut() else {
            return;
        };
        if dragging.resting != over {
            return;
        }
        if let Some(layout) = dragging.drag.enter(over) {
            dragging.layout = layout;
            dragging.anchor = dragging.resting_at;
            cx.notify();
        }
    }

    /// Keeps where a card dropped over the cards got to.
    fn drop_card(&mut self, cx: &mut Context<Self>) {
        let Some(dragging) = self.dragging.take() else {
            return;
        };
        if dragging.layout != dragging.drag.start {
            self.keep(cx, |kept| kept.layout = dragging.layout);
        }
        cx.notify();
    }

    /// Ends a drag that was not dropped over the cards, putting everything back.
    fn let_go(&mut self, cx: &mut Context<Self>) {
        if self.dragging.take().is_some() {
            cx.notify();
        }
    }
}

/// The columns a grid draws for one side of the hidden line: both, or on a narrow profile one
/// read across their rows, whose room at the foot takes a card into the column holding the last
/// card, so it lands last.
fn split(layout: &Layout, hidden: bool, columns: bool) -> Vec<(Column, Vec<CardKind>)> {
    let column = |index| match hidden {
        true => Column::hidden(index),
        false => Column::shown(index),
    };
    if columns {
        return (0..2)
            .map(|index| (column(index), layout.column(column(index)).to_vec()))
            .collect();
    }
    let single = match hidden {
        true => layout.single_hidden(),
        false => layout.single(),
    };
    let last = single
        .last()
        .and_then(|kind| layout.locate(*kind))
        .map(|(column, _)| column.index)
        .unwrap_or(0);
    vec![(column(last), single)]
}
