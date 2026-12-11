use gpui::prelude::*;
use gpui::{App, Div, Interactivity, Pixels, SharedString, StyleRefinement, Window, div, px};

use crate::metrics::Text;
use crate::theme::ActiveTheme as _;

const THICKNESS: Pixels = px(1.);

#[derive(Clone, Copy, PartialEq)]
enum Axis {
    Horizontal,
    Vertical,
}

#[derive(IntoElement)]
pub struct Separator {
    base: Div,
    axis: Axis,
    /// A word drawn in the middle of a horizontal rule, such as "or" between two ways in.
    label: Option<SharedString>,
}

impl Separator {
    #[track_caller]
    pub fn horizontal() -> Self {
        Self {
            base: div(),
            axis: Axis::Horizontal,
            label: None,
        }
    }

    #[track_caller]
    pub fn vertical() -> Self {
        Self {
            base: div(),
            axis: Axis::Vertical,
            label: None,
        }
    }

    /// Breaks a horizontal rule around `label`, drawn small and muted in its middle. A vertical
    /// rule draws no label.
    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl Styled for Separator {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for Separator {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl RenderOnce for Separator {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            mut base,
            axis,
            label,
        } = self;
        let theme = cx.theme();
        let overrides = std::mem::take(base.style());

        if let Some(label) = label.filter(|_| axis == Axis::Horizontal) {
            let rule = || div().flex_1().h(THICKNESS).bg(theme.border);
            let mut row = base
                .flex()
                .items_center()
                .gap_3()
                .w_full()
                .child(rule())
                .child(
                    div()
                        .flex_none()
                        .text_size(theme.text(Text::Tiny))
                        .text_color(theme.muted_foreground)
                        .child(label),
                )
                .child(rule());
            row.style().refine(&overrides);
            return row.into_any_element();
        }

        let mut separator = base.flex_none().bg(theme.border).when_else(
            axis == Axis::Horizontal,
            |this| this.h(THICKNESS),
            |this| this.w(THICKNESS),
        );
        separator.style().refine(&overrides);
        separator.into_any_element()
    }
}
