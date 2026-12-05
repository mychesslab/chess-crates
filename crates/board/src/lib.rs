//! `<Board>`: an SVG chess board as a Leptos component (T-043 step 2, `session/brief/BOARD.md`).
//! Legality comes from `chess-core`; the board only reports a chosen legal move through
//! `on_move`, and the caller decides what the position becomes.
//!
//! Behaviours taken from chessground (what it does, never its code; D-S.3), checklist in
//! `SPIKE_RUST_UI.md` §8:
//! - **Moves:** click-click or drag (mouse, pen, touch via pointer events); legal-move hints
//!   (dots, rings for captures); promotion picker; a king dropped on its own rook castles.
//! - **Motion:** each piece is one keyed node, so a position change only touches the pieces
//!   that changed: they slide (CSS transition), matched by kind and nearest square
//!   (castling, stepping back and list jumps all animate); captured pieces fade. A drop and
//!   a flip don't slide. Reduced motion is respected (CSS).
//! - **Drag polish:** a threshold before a drag starts (a tap never jitters), the square
//!   under the pointer outlined, on touch the piece lifted larger above the finger.
//! - **Marks:** last move, selection, a glow on the king in check.
//! - **Drawing:** right-drag (or Ctrl/⌘ + drag, for touchpads and Macs) draws an arrow, a
//!   click without moving a circle; Shift red, Alt blue, Shift+Alt yellow, else green. In
//!   `draw_mode` every drag or tap draws with `brush`. Drawing a shape again removes it; a
//!   plain left click or a new position clears them. Knight arrows are L-shaped.
//!
//! Styles: `board.css` ([`BOARD_CSS`]). Pieces: a set of SVG files at a base URL (`piece_set`
//! prop: `{base}/wK.svg` … `{base}/bP.svg`, as in `pieces/<set>/`), or Unicode glyphs.

mod geometry;
mod setup;

use std::sync::atomic::{AtomicU32, Ordering};

pub use chess_core::{Color, Move, Position, Role, Setup, Square};
use geometry::{Placed, arrow_points, centre, plan, square_at, xy};
use leptos::{prelude::*, svg::Svg};
pub use setup::{SetupBoard, SetupTool, square_at_client};
use wasm_bindgen::JsCast;

/// The board's styles, for hosts that can't link `board.css` (a web component's shadow root).
pub const BOARD_CSS: &str = include_str!("../board.css");

/// The piece-set list lives in `crates/pieces` (D-SH.2); the art is in `pieces/<id>/` here.
pub use pieces::{DEFAULT_PIECE_SET, PIECE_SETS, PieceSet, piece_set};

/// Who may move pieces.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Movable {
    /// A display board: no moves (shapes can still be drawn).
    None,
    /// The side to move plays legal moves (an analysis board).
    #[default]
    Legal,
    /// Only this colour, and only on its turn (playing against someone).
    Only(Color),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brush {
    Green,
    Red,
    Blue,
    Yellow,
    /// A suggestion from outside the board (a hovered explorer move).
    Preview,
    /// The engine's best move: blue and faint, so it never reads as an arrow someone drew.
    Engine,
}

impl Brush {
    /// The brushes a user draws with.
    pub const PALETTE: [Brush; 4] = [Brush::Green, Brush::Red, Brush::Blue, Brush::Yellow];

    pub fn name(self) -> &'static str {
        match self {
            Brush::Green => "green",
            Brush::Red => "red",
            Brush::Blue => "blue",
            Brush::Yellow => "yellow",
            Brush::Preview => "preview",
            Brush::Engine => "engine",
        }
    }

    /// The brush the modifier keys choose; `base` when none is held.
    fn of(ev: &web_sys::PointerEvent, base: Brush) -> Brush {
        match (ev.shift_key(), ev.alt_key()) {
            (true, true) => Brush::Yellow,
            (true, false) => Brush::Red,
            (false, true) => Brush::Blue,
            (false, false) => base,
        }
    }
}

/// A drawn shape: an arrow, or a circle when `from == to`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub from: Square,
    pub to: Square,
    pub brush: Brush,
}

/// Filled glyphs for both colours, forced to text presentation (never emoji on phones).
fn glyph(role: Role) -> &'static str {
    match role {
        Role::King => "\u{265A}\u{FE0E}",
        Role::Queen => "\u{265B}\u{FE0E}",
        Role::Rook => "\u{265C}\u{FE0E}",
        Role::Bishop => "\u{265D}\u{FE0E}",
        Role::Knight => "\u{265E}\u{FE0E}",
        Role::Pawn => "\u{265F}\u{FE0E}",
    }
}

/// File name of a piece in a set: `wK.svg` … `bP.svg`.
pub fn piece_file(role: Role, color: Color) -> String {
    format!(
        "{}{}.svg",
        if color.is_white() { 'w' } else { 'b' },
        role.upper_char()
    )
}

/// A piece drawn in the unit square at the origin: the set's SVG, or a glyph. Set files are
/// drawn at their own 45 × 45 size inside a scaling `<svg>`, so they need no `viewBox`.
pub fn piece_art(role: Role, color: Color, base: Option<&str>) -> AnyView {
    match base {
        Some(base) => view! {
            <svg width="1" height="1" viewBox="0 0 45 45">
                <image href=format!("{base}/{}", piece_file(role, color)) width="45" height="45"/>
            </svg>
        }
        .into_any(),
        None => view! { <text x="0.5" y="0.56">{glyph(role)}</text> }.into_any(),
    }
}

fn colour_class(c: Color) -> &'static str {
    if c.is_white() { "white" } else { "black" }
}

fn role_name(r: Role) -> &'static str {
    match r {
        Role::Pawn => "pawn",
        Role::Knight => "knight",
        Role::Bishop => "bishop",
        Role::Rook => "rook",
        Role::Queen => "queen",
        Role::King => "king",
    }
}

/// One piece as drawn. The signals are `Arc` ones, owned by the piece rather than by
/// whichever effect created it (Leptos disposes owned state when an effect re-runs).
#[derive(Clone)]
struct Piece {
    id: u32,
    role: Role,
    color: Color,
    sq: ArcRwSignal<Square>,
    /// Captured: fading out, gone at the next change.
    fading: ArcRwSignal<bool>,
    /// Jump to the next square without sliding (a drop).
    snap: ArcRwSignal<bool>,
}

static NEXT_ID: AtomicU32 = AtomicU32::new(0);

impl Piece {
    fn new(sq: Square, role: Role, color: Color) -> Piece {
        Piece {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            role,
            color,
            sq: ArcRwSignal::new(sq),
            fading: ArcRwSignal::new(false),
            snap: ArcRwSignal::new(false),
        }
    }
}

fn pieces_of(p: &Position) -> Vec<(Square, Role, Color)> {
    (0..64)
        .filter_map(|i| {
            let sq = Square::new(i)?;
            let (role, color) = p.piece_at(sq)?;
            Some((sq, role, color))
        })
        .collect()
}

/// One piece being dragged: origin square, pointer now and at the start (board units),
/// whether it has passed the threshold, and whether it is a finger.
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

/// A square's mark on the piece layer (D-PS.4): one element, moved by a transform, hidden when
/// there is no square.
fn sqmark(kind: &'static str, sq: Signal<Option<Square>>, flip: Memo<bool>) -> impl IntoView {
    let style = move || match sq.get() {
        Some(sq) => {
            let (x, y) = xy(sq, flip.get());
            format!("transform:translate({}%,{}%)", x * 100.0, y * 100.0)
        }
        None => "display:none".to_owned(),
    };
    view! { <div class=format!("sqmark {kind}") style=style></div> }
}

fn shape_view(s: Shape, flip: bool, knight_l: bool) -> AnyView {
    let class = format!("shape {}", s.brush.name());
    if s.from == s.to {
        let (cx, cy) = centre(s.from, flip);
        view! { <circle cx=cx cy=cy r="0.44" class=class/> }.into_any()
    } else {
        view! {
            <polyline points=arrow_points(s.from, s.to, flip, knight_l) class=class
                marker-end=format!("url(#mcl-head-{})", s.brush.name())/>
        }
        .into_any()
    }
}

#[component]
pub fn Board(
    /// The position shown.
    #[prop(into)]
    position: Signal<Position>,
    /// Called with each legal move the user makes; the caller updates `position`.
    on_move: Callback<Move>,
    /// Highlighted as the last move.
    #[prop(into, default = None.into())]
    last_move: Signal<Option<Move>>,
    /// The colour at the bottom.
    #[prop(into, default = Color::White.into())]
    orientation: Signal<Color>,
    #[prop(into, default = Movable::Legal.into())] movable: Signal<Movable>,
    /// The user's shapes; pass a signal to read or set them from outside.
    #[prop(optional)]
    shapes: Option<RwSignal<Vec<Shape>>>,
    /// Shapes from outside the board (previews), drawn above the user's.
    #[prop(into, default = Vec::new().into())]
    auto_shapes: Signal<Vec<Shape>>,
    /// Every drag or tap draws (for touch screens).
    #[prop(into, default = false.into())]
    draw_mode: Signal<bool>,
    /// The brush in draw mode.
    #[prop(into, default = Brush::Green.into())]
    brush: Signal<Brush>,
    #[prop(into, default = true.into())] knight_l: Signal<bool>,
    #[prop(into, default = true.into())] coordinates: Signal<bool>,
    /// Base URL of a piece set (`/pieces/cburnett`); `None` draws glyphs.
    #[prop(into, default = None.into())]
    piece_set: Signal<Option<String>>,
    /// Called when the selected square changes.
    #[prop(optional)]
    on_select: Option<Callback<Option<Square>>>,
) -> impl IntoView {
    let shapes = shapes.unwrap_or_else(|| RwSignal::new(Vec::new()));
    let flip = Memo::new(move |_| orientation.get() == Color::Black);
    let selected = RwSignal::new(None::<Square>);
    let drag = RwSignal::new(None::<Drag>);
    // Pending promotion: the candidate moves.
    let promo = RwSignal::new(None::<Vec<Move>>);
    // A shape being drawn.
    let drawing = RwSignal::new(None::<Shape>);
    // The target square of a drop, so that piece doesn't slide.
    let dropped = StoredValue::new(None::<Square>);
    let svg_ref = NodeRef::<Svg>::new();
    // The pointer is over a piece that may move (the grab cursor; the pieces take no pointer).
    let grab = RwSignal::new(false);

    let drawn = pieces_of(&position.get_untracked());
    let pieces = RwSignal::new(
        drawn
            .iter()
            .map(|&(sq, role, color)| Piece::new(sq, role, color))
            .collect::<Vec<_>>(),
    );

    // A new position: move, add and fade pieces; clear selection, promotion and shapes.
    Effect::new(move |first: Option<()>| {
        let new = position.with(pieces_of);
        if first.is_none() {
            // The position can change between the board being made and this first run (a game
            // that loads at once): then draw it as it is, without sliding.
            if new != drawn {
                pieces.set(
                    new.into_iter()
                        .map(|(sq, role, color)| Piece::new(sq, role, color))
                        .collect(),
                );
            }
            return;
        }
        selected.set(None);
        promo.set(None);
        shapes.set(Vec::new());
        let drop_to = dropped.get_value();
        dropped.set_value(None);
        pieces.update(|v| {
            v.retain(|p| !p.fading.get_untracked());
            for p in v.iter() {
                p.snap.set(false);
            }
            let old: Vec<Placed> = v
                .iter()
                .map(|p| Placed {
                    id: p.id,
                    sq: p.sq.get_untracked(),
                    role: p.role,
                    color: p.color,
                })
                .collect();
            let plan = plan(&old, &new);
            for (id, to) in plan.moved {
                if let Some(p) = v.iter().find(|p| p.id == id) {
                    p.snap.set(drop_to == Some(to));
                    p.sq.set(to);
                }
            }
            for id in plan.removed {
                if let Some(p) = v.iter().find(|p| p.id == id) {
                    p.fading.set(true);
                }
            }
            v.extend(
                plan.added
                    .into_iter()
                    .map(|(sq, role, color)| Piece::new(sq, role, color)),
            );
        });
    });
    if let Some(cb) = on_select {
        Effect::new(move |_| cb.run(selected.get()));
    }

    let capture_pointer = move |ev: &web_sys::PointerEvent| {
        if let Some(el) = svg_ref.get_untracked() {
            let el: web_sys::Element = el.unchecked_into();
            let _ = el.set_pointer_capture(ev.pointer_id());
        }
    };
    let point = move |ev: &web_sys::PointerEvent| -> Option<(f64, f64)> {
        let el: web_sys::Element = svg_ref.get_untracked()?.unchecked_into();
        let r = el.get_bounding_client_rect();
        Some((
            (f64::from(ev.client_x()) - r.left()) / r.width() * 8.0,
            (f64::from(ev.client_y()) - r.top()) / r.height() * 8.0,
        ))
    };
    let may_move = move |color: Color| {
        let turn = position.with_untracked(Position::turn);
        color == turn
            && match movable.get_untracked() {
                Movable::None => false,
                Movable::Legal => true,
                Movable::Only(c) => c == turn,
            }
    };
    let targets = move |from: Square| -> Vec<Move> {
        position.with_untracked(|p| {
            p.legal_moves()
                .into_iter()
                .filter(|m| m.from() == from)
                .collect()
        })
    };
    // Play from → to if legal (a king onto its own rook castles); several = promotion.
    let try_move = move |from: Square, to: Square| -> bool {
        let mut cands: Vec<Move> = targets(from).into_iter().filter(|m| m.to() == to).collect();
        if cands.is_empty()
            && let Ok(m) = position.with_untracked(|p| p.find_move(from, to, None))
        {
            cands.push(m);
        }
        selected.set(None);
        match cands.len() {
            0 => false,
            1 => {
                on_move.run(cands[0]);
                true
            }
            _ => {
                promo.set(Some(cands));
                true
            }
        }
    };

    let on_down = move |ev: web_sys::PointerEvent| {
        if promo.get_untracked().is_some() {
            return;
        }
        let Some((x, y)) = point(&ev) else { return };
        let Some(sq) = square_at(x, y, flip.get_untracked()) else {
            return;
        };
        let draw = ev.button() == 2
            || (ev.button() == 0 && (draw_mode.get_untracked() || ev.ctrl_key() || ev.meta_key()));
        if draw {
            let base = if draw_mode.get_untracked() {
                brush.get_untracked()
            } else {
                Brush::Green
            };
            drawing.set(Some(Shape {
                from: sq,
                to: sq,
                brush: Brush::of(&ev, base),
            }));
            capture_pointer(&ev);
            ev.prevent_default();
            return;
        }
        if ev.button() != 0 {
            return;
        }
        shapes.set(Vec::new());
        if let Some(from) = selected.get_untracked()
            && from != sq
            && try_move(from, sq)
        {
            return;
        }
        match position.with_untracked(|p| p.piece_at(sq)) {
            Some((_, color)) if may_move(color) => {
                selected.set(Some(sq));
                drag.set(Some(Drag {
                    from: sq,
                    x,
                    y,
                    x0: x,
                    y0: y,
                    started: false,
                    touch: ev.pointer_type() == "touch",
                }));
                capture_pointer(&ev);
                ev.prevent_default();
            }
            _ => selected.set(None),
        }
    };
    let on_pointer_move = move |ev: web_sys::PointerEvent| {
        let Some((x, y)) = point(&ev) else { return };
        if ev.pointer_type() == "mouse" {
            let over = square_at(x, y, flip.get_untracked())
                .and_then(|sq| position.with_untracked(|p| p.piece_at(sq)))
                .is_some_and(|(_, c)| may_move(c));
            if over != grab.get_untracked() {
                grab.set(over);
            }
        }
        if let Some(mut s) = drawing.get_untracked()
            && let Some(sq) = square_at(x, y, flip.get_untracked())
            && sq != s.to
        {
            s.to = sq;
            drawing.set(Some(s));
        }
        if let Some(mut d) = drag.get_untracked() {
            // Threshold before a drag starts: larger for a finger.
            let limit = if d.touch { 0.2 } else { 0.08 };
            d.started |= ((x - d.x0).powi(2) + (y - d.y0).powi(2)).sqrt() > limit;
            d.x = x;
            d.y = y;
            drag.set(Some(d));
        }
    };
    let on_up = move |ev: web_sys::PointerEvent| {
        if let Some(s) = drawing.get_untracked() {
            drawing.set(None);
            shapes.update(
                |v| match v.iter().position(|o| o.from == s.from && o.to == s.to) {
                    Some(i) if v[i].brush == s.brush => {
                        v.remove(i);
                    }
                    Some(i) => v[i] = s,
                    None => v.push(s),
                },
            );
            return;
        }
        let Some(d) = drag.get_untracked() else {
            return;
        };
        drag.set(None);
        if !d.started {
            return; // a tap: the piece stays selected for click-click
        }
        let Some((x, y)) = point(&ev) else { return };
        if let Some(to) = square_at(x, y, flip.get_untracked())
            && to != d.from
        {
            dropped.set_value(Some(to));
            if !try_move(d.from, to) {
                dropped.set_value(None);
            }
        }
    };

    // Derived once per change, so pieces don't re-render on every pointer move.
    let lifted = Memo::new(move |_| drag.get().filter(|d| d.started).map(|d| d.from));
    let hover = Memo::new(move |_| {
        drag.get()
            .filter(|d| d.started)
            .and_then(|d| square_at(d.x, d.y, flip.get()))
    });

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
    let marks = move || {
        let flip = flip.get();
        let mut v = Vec::new();
        if let Some(k) = position.with(Position::checked_king) {
            let (cx, cy) = centre(k, flip);
            v.push(view! { <circle cx=cx cy=cy r="0.5" class="check"/> }.into_any());
        }
        v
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
    let hints = move || {
        let flip = flip.get();
        let Some(from) = selected.get() else {
            return Vec::new();
        };
        let p = position.get();
        let mut seen = Vec::new();
        targets(from)
            .into_iter()
            .filter_map(|m| {
                if seen.contains(&m.to()) {
                    return None;
                }
                seen.push(m.to());
                let (cx, cy) = centre(m.to(), flip);
                Some(if p.is_capture(m) {
                    view! { <circle cx=cx cy=cy r="0.46" class="hint cap"/> }.into_any()
                } else {
                    view! { <circle cx=cx cy=cy r="0.16" class="hint"/> }.into_any()
                })
            })
            .collect::<Vec<_>>()
    };
    // Keyed by piece: a position change only touches the pieces that changed. A flip
    // rebuilds the layer, so nothing slides across the board.
    let piece_layer = move || {
        flip.track();
        view! {
            <For each=move || pieces.get() key=|p| p.id let(p)>
                {
                    let Piece { role, color, sq, fading, snap, .. } = p;
                    // The piece being dragged is this same element following the pointer: it is
                    // already drawn on its own layer, so lifting it draws nothing new (a fresh
                    // element took ~15 ms more to lift at 6× slower CPU; D-PS.4).
                    let (sq_lift, fading_c, fading_h) = (sq.clone(), fading.clone(), fading);
                    let held = Memo::new(move |_| {
                        !fading_h.get() && lifted.get() == Some(sq_lift.get())
                    });
                    let class = move || {
                        let mut c = format!("pc {}", colour_class(color));
                        if fading_c.get() {
                            c.push_str(" fade");
                        } else if held.get() {
                            c.push_str(" lifted");
                            if drag.with_untracked(|d| d.is_some_and(|d| d.touch)) {
                                c.push_str(" touch");
                            }
                        }
                        if snap.get() {
                            c.push_str(" snap");
                        }
                        c
                    };
                    // In squares: the element is one square, so 100% is one square. Held: centred
                    // on the pointer and enlarged; on touch, larger still and above the finger.
                    let style = move || {
                        if held.get()
                            && let Some(d) = drag.get()
                        {
                            let (scale, lift) = if d.touch { (1.8, -0.7) } else { (1.15, 0.0) };
                            return format!(
                                "transform:translate({}%,{}%) scale({scale}) translate(-50%,-50%)",
                                d.x * 100.0,
                                (d.y + lift) * 100.0
                            );
                        }
                        let (x, y) = xy(sq.get(), flip.get_untracked());
                        format!("transform:translate({}%,{}%)", x * 100.0, y * 100.0)
                    };
                    view! {
                        <div class=class style=style>
                            <svg viewBox="0 0 1 1">
                                {move || piece_set.with(|b| piece_art(role, color, b.as_deref()))}
                            </svg>
                        </div>
                    }
                }
            </For>
        }
    };
    let drawn = move || {
        let (flip, kl) = (flip.get(), knight_l.get());
        let mut v: Vec<AnyView> = shapes
            .get()
            .into_iter()
            .map(|s| shape_view(s, flip, kl))
            .collect();
        v.extend(drawing.get().map(|s| shape_view(s, flip, kl)));
        v.extend(
            auto_shapes
                .get()
                .into_iter()
                .map(|s| shape_view(s, flip, kl)),
        );
        v
    };
    let label = move || {
        let white = position.with(|p| p.turn().is_white());
        format!(
            "Chess board, {} to move",
            if white { "White" } else { "Black" }
        )
    };
    let picker = move || {
        let cands = promo.get()?;
        let color = position.with_untracked(Position::turn);
        let buttons = cands
            .into_iter()
            .filter_map(|m| m.promotion().map(|r| (m, r)))
            .map(|(m, role)| {
                view! {
                    <button class=format!("pc {}", colour_class(color))
                        aria-label=format!("promote to {}", role_name(role))
                        on:click=move |_| {
                            promo.set(None);
                            on_move.run(m);
                        }>
                        {match piece_set.get_untracked() {
                            Some(base) => view! {
                                <img src=format!("{base}/{}", piece_file(role, color)) alt=""/>
                            }
                            .into_any(),
                            None => glyph(role).into_any(),
                        }}
                    </button>
                }
            })
            .collect_view();
        Some(view! {
            <div class="promo" role="dialog" aria-label="Choose a promotion piece">
                {buttons}
                <button class="cancel" aria-label="cancel" on:click=move |_| promo.set(None)>"✕"</button>
            </div>
        })
    };
    let markers = ["green", "red", "blue", "yellow", "preview", "engine"]
        .into_iter()
        .map(|b| {
            view! {
                <marker id=format!("mcl-head-{b}") viewBox="0 0 10 10" refX="3" refY="5"
                    markerWidth="3" markerHeight="3" orient="auto">
                    <path d="M0,0 L10,5 L0,10 z" class=format!("head {b}")/>
                </marker>
            }
        })
        .collect_view();

    view! {
        // Three layers (PUZZLES.md D-PS.4): the squares and marks in one SVG; the pieces as HTML
        // elements above it, each its own compositor layer, so a drag or a slide moves a layer
        // and repaints nothing (the dragged piece in the SVG repainted ~35% of the board per
        // frame); and the shapes in a clear SVG on top, which also takes the pointer.
        <div class="mcl-board">
            <svg class="board" viewBox="0 0 8 8" aria-hidden="true">
                {squares}
                {marks}
                {coords}
                {hints}
            </svg>
            <div class="pcs">
                // The last move, the selected square and the square under a dragged piece: here,
                // not in the SVG, so a move, a selection or crossing squares repaints nothing.
                // Fixed elements that move (or hide), so none is made per move.
                {sqmark("last", Signal::derive(move || last_move.get().map(|m| m.from())), flip)}
                {sqmark("last", Signal::derive(move || last_move.get().map(|m| m.to())), flip)}
                {sqmark("sel", selected.into(), flip)}
                {sqmark("hover", hover.into(), flip)}
                {piece_layer}
            </div>
            <svg node_ref=svg_ref class="board-top" class:grab=grab viewBox="0 0 8 8" role="img" aria-label=label
                on:pointerdown=on_down on:pointermove=on_pointer_move on:pointerup=on_up
                on:pointercancel=move |_| {
                    drag.set(None);
                    drawing.set(None);
                }
                on:pointerleave=move |_| grab.set(false)
                on:contextmenu=|e| e.prevent_default()>
                <defs>
                    {markers}
                    <radialGradient id="mcl-check-glow">
                        <stop offset="0%" stop-color="#ff0000" stop-opacity="1"/>
                        <stop offset="25%" stop-color="#e70000" stop-opacity="1"/>
                        <stop offset="90%" stop-color="#a90000" stop-opacity="0"/>
                    </radialGradient>
                </defs>
                {drawn}
            </svg>
            {picker}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::square;

    /// Every listed set ships its 12 pieces and its notices, and nothing unlisted ships.
    #[test]
    fn piece_sets_match_their_folders() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("pieces");
        assert!(piece_set(DEFAULT_PIECE_SET).is_some());
        for set in PIECE_SETS {
            let dir = root.join(set.id);
            for c in [Color::White, Color::Black] {
                for r in [
                    Role::King,
                    Role::Queen,
                    Role::Rook,
                    Role::Bishop,
                    Role::Knight,
                    Role::Pawn,
                ] {
                    let f = dir.join(piece_file(r, c));
                    assert!(f.is_file(), "{} missing", f.display());
                }
            }
            for notice in ["LICENSE", "SOURCE.md"] {
                assert!(dir.join(notice).is_file(), "{}/{notice} missing", set.id);
            }
        }
        for entry in std::fs::read_dir(&root).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            assert!(
                piece_set(&name).is_some(),
                "pieces/{name} is not in PIECE_SETS"
            );
        }
    }

    #[test]
    fn pieces_of_start_position() {
        let v = pieces_of(&Position::default());
        assert_eq!(v.len(), 32);
        assert!(v.contains(&(square(4, 0), Role::King, Color::White)));
        assert!(v.contains(&(square(3, 7), Role::Queen, Color::Black)));
    }
}
