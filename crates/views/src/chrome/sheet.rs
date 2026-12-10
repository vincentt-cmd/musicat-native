use gpui::prelude::*;
use gpui::{
    App, BorderStyle, Bounds, Corners, Edges, Global, Hsla, PathBuilder, Pixels, Point, Window,
    canvas, fill, linear_color_stop, linear_gradient, point, quad,
};
use ui::ActiveTheme as _;

use super::Chrome;

/// The width of the sheet's edge, matching the sidebars' borders.
pub(crate) const SHEET_EDGE: Pixels = gpui::px(1.);
/// How many straight pieces the cut outside a corner's curve is made of.
const SEGMENTS: usize = 16;

/// A colour a page lays over the top of the sheet it lies on, fading into the page colour. The
/// sheet paints it in place of its own fill there, so on a see-through window the two do not
/// stack their alpha, and it reaches the sheet's edges whatever margins the page keeps.
#[derive(Clone, Copy)]
pub(crate) struct SheetTint {
    /// Where the tint starts, in window coordinates. It may lie above the sheet once scrolled.
    pub(crate) top: Pixels,
    /// How far below `top` the tint has faded into the page colour.
    pub(crate) fade: Pixels,
    /// The colour at `top`, with the page colour's alpha.
    pub(crate) color: Hsla,
}

/// The tint laid for the frame being drawn.
#[derive(Default)]
struct Tinted(Option<SheetTint>);

impl Global for Tinted {}

impl SheetTint {
    /// Asks the sheet to paint this tint in the frame being drawn. Call it from prepaint, which
    /// runs before the sheet paints. A frame that lays none paints the plain page colour.
    pub(crate) fn lay(self, cx: &mut App) {
        cx.set_global(Tinted(Some(self)));
    }

    /// Forgets the tint of the last frame. The workspace calls it as it renders, before any page
    /// inside it prepaints, so a tint laid under a sheet that was hidden, or by a page since left,
    /// never reaches a later frame.
    pub(crate) fn clear(cx: &mut App) {
        if cx
            .try_global::<Tinted>()
            .is_some_and(|tinted| tinted.0.is_some())
        {
            cx.set_global(Tinted(None));
        }
    }

    /// The tint laid for this frame, forgotten once read.
    fn take(cx: &mut App) -> Option<Self> {
        cx.try_global::<Tinted>()?;
        cx.global_mut::<Tinted>().0.take()
    }
}

/// The sheet's own fill in `page`, rounded at `corners`, with the tint a page laid this frame
/// faded into it from the top. Lay it as the sheet's first child, filling it.
pub(crate) fn sheet_fill(page: Hsla, corners: Corners<Pixels>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, cx| {
            let background = match SheetTint::take(cx) {
                Some(tint) if bounds.size.height > Pixels::ZERO => {
                    let height = bounds.size.height;
                    let from = (tint.top - bounds.top()) / height;
                    let to = (tint.top + tint.fade - bounds.top()) / height;
                    linear_gradient(
                        180.,
                        linear_color_stop(tint.color, from),
                        linear_color_stop(page, to),
                    )
                }
                _ => page.into(),
            };
            window.paint_quad(fill(bounds, background).corner_radii(corners));
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .right_0()
    .bottom_0()
}

/// Draws the page's frame as a sheet lying on the chrome: an edge with rounded corners wherever
/// it meets the chrome and the chrome's colour outside each rounded corner, so whatever the page
/// paints there is cut along the curve. Lay it over the page as its last child, filling it. It
/// takes its shape from `Chrome::sheet_shape` rather than the published sheet, so it can follow a
/// sliding sidebar frame by frame.
pub(crate) fn sheet_frame(
    corners: Corners<Pixels>,
    edges: Edges<Pixels>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let edge = theme.sidebar_border;
    let backing = theme.sidebar;
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| paint(bounds, corners, edges, edge, backing, window),
    )
    .absolute()
    .top_0()
    .left_0()
    .right_0()
    .bottom_0()
}

/// The corners a page's own fill takes where it meets the sheet's top corners: the sheet's
/// radius less its edge, so the fill's curve runs along the inside of the edge's.
pub(crate) fn inner_corners(cx: &App) -> Corners<Pixels> {
    let corners = Chrome::sheet_corners(cx);
    Corners {
        top_left: (corners.top_left - SHEET_EDGE).max(Pixels::ZERO),
        top_right: (corners.top_right - SHEET_EDGE).max(Pixels::ZERO),
        ..Corners::default()
    }
}

/// Cuts each rounded corner with `backing`, then draws the edge.
fn paint(
    bounds: Bounds<Pixels>,
    corners: Corners<Pixels>,
    edges: Edges<Pixels>,
    edge: Hsla,
    backing: Hsla,
    window: &mut Window,
) {
    for (corner, toward, radius) in [
        (bounds.origin, point(1f32, 1.), corners.top_left),
        (bounds.top_right(), point(-1., 1.), corners.top_right),
        (bounds.bottom_left(), point(1., -1.), corners.bottom_left),
        (bounds.bottom_right(), point(-1., -1.), corners.bottom_right),
    ] {
        if radius > Pixels::ZERO {
            cut(corner, toward, radius, backing, window);
        }
    }
    window.paint_quad(quad(
        bounds,
        corners,
        // Clear, but in the edge's own colour, so the border's inner antialiasing fades the edge
        // out instead of darkening it towards black, which made the curve look thinner and
        // dimmer than the straight edges it joins.
        edge.opacity(0.),
        edges,
        edge,
        BorderStyle::Solid,
    ));
}

/// Fills what lies outside the curve of the corner at `corner`, whose sheet opens towards
/// `toward` (1 or -1 on each axis). The cut runs along the middle of the edge, so the edge's own
/// antialiasing covers the cut's.
fn cut(
    corner: Point<Pixels>,
    toward: Point<f32>,
    radius: Pixels,
    backing: Hsla,
    window: &mut Window,
) {
    let centre = point(corner.x + radius * toward.x, corner.y + radius * toward.y);
    let along = radius - SHEET_EDGE / 2.;
    let mut outline = vec![point(corner.x, centre.y), corner, point(centre.x, corner.y)];
    outline.extend((0..=SEGMENTS).rev().map(|step| {
        let angle = std::f32::consts::FRAC_PI_2 * step as f32 / SEGMENTS as f32;
        point(
            centre.x - along * angle.cos() * toward.x,
            centre.y - along * angle.sin() * toward.y,
        )
    }));
    let mut path = PathBuilder::fill();
    path.add_polygon(&outline, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, backing);
    }
}
