//! Board geometry and the piece diff: pure functions, tested natively.
//!
//! Board units: the board is 8 × 8, `(0, 0)` its top-left corner as drawn.

use chess_core::{Color, Role, Square};

/// A square from file and rank (0–7 each).
pub(crate) fn square(file: u8, rank: u8) -> Square {
    Square::new(rank * 8 + file).expect("file and rank are 0..8")
}

/// Top-left corner of `sq` as drawn, `flip` = Black at the bottom.
pub(crate) fn xy(sq: Square, flip: bool) -> (f64, f64) {
    let (f, r) = (f64::from(sq.file()), f64::from(sq.rank()));
    if flip { (7.0 - f, r) } else { (f, 7.0 - r) }
}

pub(crate) fn centre(sq: Square, flip: bool) -> (f64, f64) {
    let (x, y) = xy(sq, flip);
    (x + 0.5, y + 0.5)
}

/// The square under board point `(x, y)`, if it is on the board.
pub(crate) fn square_at(x: f64, y: f64, flip: bool) -> Option<Square> {
    if !(0.0..8.0).contains(&x) || !(0.0..8.0).contains(&y) {
        return None;
    }
    let (c, r) = (x as u8, y as u8);
    Some(if flip {
        square(7 - c, r)
    } else {
        square(c, 7 - r)
    })
}

/// Chebyshev distance: king steps between two squares.
fn distance(a: Square, b: Square) -> u8 {
    a.file().abs_diff(b.file()).max(a.rank().abs_diff(b.rank()))
}

/// A piece on the board as drawn, with a stable id so its DOM node survives moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    pub id: u32,
    pub sq: Square,
    pub role: Role,
    pub color: Color,
}

/// How to get from the pieces drawn to a new position (chessground-like motion):
/// each piece that is no longer where it was is matched to the nearest appearing piece
/// of the same kind and moves there (it slides); appearing pieces with no match are
/// added; vanished pieces with no match are removed (they fade).
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    pub moved: Vec<(u32, Square)>,
    pub added: Vec<(Square, Role, Color)>,
    pub removed: Vec<u32>,
}

pub(crate) fn plan(old: &[Placed], new: &[(Square, Role, Color)]) -> Plan {
    let mut vanished: Vec<Placed> = old
        .iter()
        .filter(|p| !new.contains(&(p.sq, p.role, p.color)))
        .copied()
        .collect();
    let mut out = Plan::default();
    for &(sq, role, color) in new {
        if old
            .iter()
            .any(|p| (p.sq, p.role, p.color) == (sq, role, color))
        {
            continue;
        }
        let nearest = vanished
            .iter()
            .enumerate()
            .filter(|(_, p)| (p.role, p.color) == (role, color))
            .min_by_key(|(_, p)| distance(p.sq, sq))
            .map(|(i, _)| i);
        match nearest {
            Some(i) => out.moved.push((vanished.remove(i).id, sq)),
            None => out.added.push((sq, role, color)),
        }
    }
    out.removed = vanished.iter().map(|p| p.id).collect();
    out
}

/// Polyline points of an arrow, stopping short of the target centre so the head sits
/// inside its square. Knight jumps bend at a right angle (long leg first) if `knight_l`.
pub(crate) fn arrow_points(from: Square, to: Square, flip: bool, knight_l: bool) -> String {
    let (x1, y1) = centre(from, flip);
    let (x2, y2) = centre(to, flip);
    let (dx, dy) = (x2 - x1, y2 - y1);
    let knight = matches!(
        ((dx.abs() + 0.5) as i32, (dy.abs() + 0.5) as i32),
        (1, 2) | (2, 1)
    );
    let mut pts = vec![(x1, y1)];
    if knight && knight_l {
        pts.push(if dx.abs() > dy.abs() {
            (x2, y1)
        } else {
            (x1, y2)
        });
    }
    let (px, py) = pts[pts.len() - 1];
    let len = ((x2 - px).powi(2) + (y2 - py).powi(2)).sqrt().max(0.001);
    pts.push((x2 - (x2 - px) / len * 0.3, y2 - (y2 - py) / len * 0.3));
    pts.iter()
        .map(|(x, y)| format!("{x:.3},{y:.3}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use Color::{Black, White};
    use Role::*;

    fn sq(s: &str) -> Square {
        s.parse().unwrap()
    }

    #[test]
    fn squares_round_trip_both_ways_up() {
        assert_eq!(xy(sq("a1"), false), (0.0, 7.0));
        assert_eq!(xy(sq("h8"), false), (7.0, 0.0));
        assert_eq!(xy(sq("a1"), true), (7.0, 0.0));
        for i in 0..64 {
            let s = Square::new(i).unwrap();
            for flip in [false, true] {
                let (x, y) = centre(s, flip);
                assert_eq!(square_at(x, y, flip), Some(s));
            }
        }
        assert_eq!(square_at(-0.1, 3.0, false), None);
        assert_eq!(square_at(3.0, 8.0, false), None);
    }

    fn placed(v: &[(u32, &str, Role, Color)]) -> Vec<Placed> {
        v.iter()
            .map(|&(id, s, role, color)| Placed {
                id,
                sq: sq(s),
                role,
                color,
            })
            .collect()
    }

    #[test]
    fn plan_simple_move_capture_castle_promotion() {
        // e2-e4: one piece slides.
        let old = placed(&[(1, "e2", Pawn, White), (2, "e1", King, White)]);
        let new = [(sq("e4"), Pawn, White), (sq("e1"), King, White)];
        assert_eq!(
            plan(&old, &new),
            Plan {
                moved: vec![(1, sq("e4"))],
                ..Plan::default()
            }
        );

        // Nxd5 takes a pawn: the knight slides, the pawn fades.
        let old = placed(&[(1, "c3", Knight, White), (2, "d5", Pawn, Black)]);
        let new = [(sq("d5"), Knight, White)];
        assert_eq!(
            plan(&old, &new),
            Plan {
                moved: vec![(1, sq("d5"))],
                removed: vec![2],
                ..Plan::default()
            }
        );

        // O-O: king and rook both slide.
        let old = placed(&[
            (1, "e1", King, White),
            (2, "h1", Rook, White),
            (3, "a1", Rook, White),
        ]);
        let new = [
            (sq("g1"), King, White),
            (sq("f1"), Rook, White),
            (sq("a1"), Rook, White),
        ];
        assert_eq!(
            plan(&old, &new).moved,
            vec![(1, sq("g1")), (2, sq("f1"))],
            "the h1 rook moves, the a1 rook stays"
        );

        // e8=Q: the pawn fades, a queen appears.
        let old = placed(&[(1, "e7", Pawn, White)]);
        let new = [(sq("e8"), Queen, White)];
        assert_eq!(
            plan(&old, &new),
            Plan {
                added: vec![(sq("e8"), Queen, White)],
                removed: vec![1],
                ..Plan::default()
            }
        );

        // Two knights swap places in a jump through the move list: each goes to the nearest.
        let old = placed(&[(1, "b1", Knight, White), (2, "g1", Knight, White)]);
        let new = [(sq("c3"), Knight, White), (sq("f3"), Knight, White)];
        assert_eq!(plan(&old, &new).moved, vec![(1, sq("c3")), (2, sq("f3"))]);
    }

    #[test]
    fn knight_arrows_bend_long_leg_first() {
        // g1-f3: long leg up the g-file to g3, then left.
        let pts = arrow_points(sq("g1"), sq("f3"), false, true);
        assert!(pts.starts_with("6.500,7.500 6.500,5.500 "), "{pts}");
        let straight = arrow_points(sq("g1"), sq("f3"), false, false);
        assert_eq!(straight.split(' ').count(), 2);
        assert_eq!(
            arrow_points(sq("e2"), sq("e4"), false, true)
                .split(' ')
                .count(),
            2
        );
    }
}
