//! `<SetupBoard>`: the board of the position setup editor (WORKSPACE F1,
//! `session/brief/SETUP_EDITOR.md`). It draws a [`Setup`], legal or not, and reports presses;
//! the caller changes the setup. Its own small component, so the analysis board's code stays
//! as it is and the editor's code downloads only with the editor.

use chess_core::{Color, Role, Setup, Square};
use leptos::{prelude::*, svg::Svg};
use wasm_bindgen::JsCast;

use crate::geometry::{square_at, xy};
use crate::{colour_class, piece_art};

/// What a press on the board does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupTool {
    /// Drag pieces about, or off the board to take them off.
    Hand,
    /// A tap puts this piece on the square (the caller decides what a second tap does).
    Piece(Role, Color),
    /// A tap empties the square.
    Erase,
}

/// The square under a point on the screen (`client` coordinates), for a piece dragged in from
/// outside the board.
pub fn square_at_client(svg: &web_sys::Element, x: f64, y: f64, flip: bool) -> Option<Square> {
    let r = svg.get_bounding_client_rect();
    if r.width() <= 0.0 {
        return None;
    }
    square_at(
        (x - r.left()) / r.width() * 8.0,
        (y - r.top()) / r.height() * 8.0,
        flip,
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Drag {
    from: Square,
    x: f64,
    y: f64,
    x0: f64,
    y0: f64,
    started: bool,
    touch: bool,
}

#[component]
pub fn SetupBoard(
    #[prop(into)] setup: Signal<Setup>,
    #[prop(into)] tool: Signal<SetupTool>,
    /// A press on a square with a piece or the eraser picked.
    on_tap: Callback<Square>,
    /// A piece dragged with the hand: from, and to (`None`: off the board).
    on_shift: Callback<(Square, Option<Square>)>,
    #[prop(into, default = Color::White.into())] orientation: Signal<Color>,
    #[prop(into, default = true.into())] coordinates: Signal<bool>,
    #[prop(into, default = None.into())] piece_set: Signal<Option<String>>,
    /// The board's `<svg>`, for drops from outside ([`square_at_client`]).
    #[prop(optional)]
    node_ref: Option<NodeRef<Svg>>,
) -> impl IntoView {
    let svg_ref = node_ref.unwrap_or_default();
    let flip = Memo::new(move |_| orientation.get() == Color::Black);
    let drag = RwSignal::new(None::<Drag>);

    let point = move |ev: &web_sys::PointerEvent| -> Option<(f64, f64)> {
        let el: web_sys::Element = svg_ref.get_untracked()?.unchecked_into();
        let r = el.get_bounding_client_rect();
        Some((
            (f64::from(ev.client_x()) - r.left()) / r.width() * 8.0,
            (f64::from(ev.client_y()) - r.top()) / r.height() * 8.0,
        ))
    };
    let on_down = move |ev: web_sys::PointerEvent| {
        if ev.button() != 0 {
            return;
        }
        let Some((x, y)) = point(&ev) else { return };
        let Some(sq) = square_at(x, y, flip.get_untracked()) else {
            return;
        };
        ev.prevent_default();
        if tool.get_untracked() != SetupTool::Hand {
            on_tap.run(sq);
            return;
        }
        if setup.with_untracked(|s| s.piece_at(sq)).is_some() {
            if let Some(el) = svg_ref.get_untracked() {
                let el: web_sys::Element = el.unchecked_into();
                let _ = el.set_pointer_capture(ev.pointer_id());
            }
            drag.set(Some(Drag {
                from: sq,
                x,
                y,
                x0: x,
                y0: y,
                started: false,
                touch: ev.pointer_type() == "touch",
            }));
        }
    };
    let on_move = move |ev: web_sys::PointerEvent| {
        let Some(mut d) = drag.get_untracked() else {
            return;
        };
        let Some((x, y)) = point(&ev) else { return };
        let limit = if d.touch { 0.2 } else { 0.08 };
        d.started |= ((x - d.x0).powi(2) + (y - d.y0).powi(2)).sqrt() > limit;
        d.x = x;
        d.y = y;
        drag.set(Some(d));
    };
    let on_up = move |ev: web_sys::PointerEvent| {
        let Some(d) = drag.get_untracked() else {
            return;
        };
        drag.set(None);
        if !d.started {
            return;
        }
        let Some((x, y)) = point(&ev) else { return };
        let to = square_at(x, y, flip.get_untracked());
        if to != Some(d.from) {
            on_shift.run((d.from, to));
        }
    };

    let lifted = Memo::new(move |_| drag.get().filter(|d| d.started).map(|d| d.from));
    let squares = move || {
        let flip = flip.get();
        (0..64u8)
            .map(|i| {
                let sq = Square::new(i).expect("0..64");
                let (x, y) = xy(sq, flip);
                let dark = (sq.file() + sq.rank()).is_multiple_of(2);
                view! {
                    <rect x=x y=y width="1" height="1" class=if dark { "sq dark" } else { "sq light" }/>
                }
            })
            .collect_view()
    };
    let coords = move || {
        if !coordinates.get() {
            return Vec::new();
        }
        let flip = flip.get();
        (0..8u8)
            .flat_map(|i| {
                let file = if flip { 7 - i } else { i };
                let rank = if flip { i + 1 } else { 8 - i };
                [
                    view! {
                        <text x=f64::from(i) + 0.95 y="7.95" class="coord f">{char::from(b'a' + file).to_string()}</text>
                    }
                    .into_any(),
                    view! { <text x="0.04" y=f64::from(i) + 0.2 class="coord r">{rank.to_string()}</text> }
                        .into_any(),
                ]
            })
            .collect::<Vec<_>>()
    };
    let hover = Memo::new(move |_| {
        drag.get()
            .filter(|d| d.started)
            .and_then(|d| square_at(d.x, d.y, flip.get()))
    });
    let marks = move || {
        hover.get().map(|sq| {
            let (x, y) = xy(sq, flip.get());
            view! { <rect x=x y=y width="1" height="1" class="mark hover"/> }
        })
    };
    let pieces = move || {
        let flip = flip.get();
        let lifted = lifted.get();
        let base = piece_set.get();
        setup.with(|s| {
            (0..64u8)
                .filter_map(|i| {
                    let sq = Square::new(i)?;
                    let (role, color) = s.piece_at(sq)?;
                    let (x, y) = xy(sq, flip);
                    let ghost = if lifted == Some(sq) { " ghost" } else { "" };
                    Some(view! {
                        <g class=format!("pc snap {}{ghost}", colour_class(color))
                            style=format!("transform:translate({x}px,{y}px)")>
                            {piece_art(role, color, base.as_deref())}
                        </g>
                    })
                })
                .collect_view()
        })
    };
    let dragged = move || {
        let from = lifted.get()?;
        let (role, color) = setup.with(|s| s.piece_at(from))?;
        let touch = drag.with_untracked(|d| d.is_some_and(|d| d.touch));
        let (scale, lift) = if touch { (1.8, -0.7) } else { (1.15, 0.0) };
        let style = move || {
            let (x, y) = drag.get().map_or((0.0, 0.0), |d| (d.x, d.y + lift));
            format!("transform:translate({x}px,{y}px) scale({scale}) translate(-0.5px,-0.5px)")
        };
        let art = piece_set.with_untracked(|b| piece_art(role, color, b.as_deref()));
        Some(view! { <g class=format!("pc lifted {}", colour_class(color)) style=style>{art}</g> })
    };
    let class = move || match tool.get() {
        SetupTool::Hand => "board",
        _ => "board placing",
    };

    view! {
        <div class="mcl-board">
            <svg node_ref=svg_ref class=class viewBox="0 0 8 8" role="img"
                aria-label="Board being set up"
                on:pointerdown=on_down on:pointermove=on_move on:pointerup=on_up
                on:pointercancel=move |_| drag.set(None)
                on:contextmenu=|e| e.prevent_default()>
                {squares}
                {marks}
                {coords}
                {pieces}
                {dragged}
            </svg>
        </div>
    }
}
