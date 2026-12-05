//! Position identity (brief 5.2, D-5.1).

use crate::{Color, Position, Role, Square, polyglot};
use xxhash_rust::xxh3::xxh3_64;

/// FEN4: piece placement, side to move, castling rights, and the en-passant
/// square only when an en-passant capture is actually legal. No move counters.
pub fn fen4(pos: &Position) -> String {
    pos.fen4()
}

/// The key of a position in every store: `(h64, check)`, both part of the
/// sort key, so two positions that share `h64` never merge (D-5.1).
///
/// - `h64`: Zobrist hash of FEN4 with Polyglot's keys (en passant counted only
///   when legal, so it differs from Polyglot only when the capturing pawn is
///   pinned).
/// - `check`: low 32 bits of XXH3-64 (seed 0) of the FEN4 text, an independent
///   second hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PosKey {
    pub h64: u64,
    pub check: u32,
}

impl PosKey {
    pub fn of(pos: &Position) -> PosKey {
        PosKey {
            h64: h64(pos),
            check: check_of_fen4(&fen4(pos)),
        }
    }
}

/// Polyglot's key (`polyglot.rs`), except that the en-passant file counts
/// only when the capture is legal, not whenever a pawn stands next to it.
fn h64(pos: &Position) -> u64 {
    let key = |i: usize| polyglot::KEYS[i];
    let mut h = 0;
    for i in 0..64 {
        let s = Square::new(i).expect("in range");
        if let Some((r, c)) = pos.piece_at(s) {
            let kind = 2 * (r as usize) + usize::from(c == Color::White);
            h ^= key(polyglot::PIECE + 64 * kind + usize::from(i));
        }
    }
    for (c, sides) in pos.castling().into_iter().enumerate() {
        for (side, on) in sides.into_iter().enumerate() {
            if on {
                h ^= key(polyglot::CASTLE + 2 * c + side);
            }
        }
    }
    if let Some(ep) = pos.legal_ep_square() {
        h ^= key(polyglot::EN_PASSANT + usize::from(ep.file()));
    }
    if pos.turn() == Color::White {
        h ^= key(polyglot::TURN);
    }
    h
}

// The piece kinds rely on `Role`'s order: pawn 0 … king 5.
const _: () = assert!(Role::Pawn as usize == 0 && Role::King as usize == 5);

pub(crate) fn check_of_fen4(fen4: &str) -> u32 {
    xxh3_64(fen4.as_bytes()) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(fen: &str) -> Position {
        Position::from_fen(fen).unwrap()
    }

    #[test]
    fn en_passant_only_when_legal() {
        // Black just played c7-c5; bxc6 e.p. would expose the king on a5 to the
        // rook on h5, so the square is dropped.
        let pinned = pos("7k/8/8/KPp4r/8/8/8/8 w - c6 0 2");
        assert_eq!(fen4(&pinned), "7k/8/8/KPp4r/8/8/8/8 w - -");
        let without = pos("7k/8/8/KPp4r/8/8/8/8 w - - 0 2");
        assert_eq!(PosKey::of(&pinned), PosKey::of(&without));

        // Same without the rook: the capture is legal and the square stays.
        let legal = pos("7k/8/8/KPp5/8/8/8/7r w - c6 0 2");
        assert_eq!(fen4(&legal), "7k/8/8/KPp5/8/8/8/7r w - c6");
        let legal_without = pos("7k/8/8/KPp5/8/8/8/7r w - - 0 2");
        assert_ne!(PosKey::of(&legal), PosKey::of(&legal_without));
    }

    #[test]
    fn move_counters_are_ignored() {
        let a = pos("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1");
        let b = pos("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 7 40");
        assert_eq!(PosKey::of(&a), PosKey::of(&b));
    }
}
