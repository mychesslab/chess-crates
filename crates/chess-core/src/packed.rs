//! 16-bit move packing (brief 5.4 "move"): the same encoding in L1, L2 and L3.
//!
//! Layout: bits 0–5 `from`, bits 6–11 `to`, bits 12–14 promotion
//! (0 none, 1 N, 2 B, 3 R, 4 Q), bit 15 clear. Squares are 0 = a1 … 63 = h8.
//! Castling is the king's move (`e1g1`). `END` (0xFFFF) marks a game's final
//! position. Decoding needs no move generator.

use std::fmt;

use crate::{Move, Position, Role, Square};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PackedMove(pub u16);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackError {
    /// A value no packed move can take, or `END` where a move was needed.
    Invalid(u16),
    /// Well-formed, but not legal in the given position.
    Illegal(u16),
}

impl fmt::Display for PackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PackError::Invalid(v) => write!(f, "invalid packed move {v:#06x}"),
            PackError::Illegal(v) => write!(f, "packed move {v:#06x} is illegal here"),
        }
    }
}

impl std::error::Error for PackError {}

impl PackedMove {
    pub const END: PackedMove = PackedMove(0xFFFF);

    /// Infallible: a [`Move`] is always a standard-chess move.
    pub fn pack(m: Move) -> PackedMove {
        let promo = match m.promotion() {
            None => 0,
            Some(Role::Knight) => 1,
            Some(Role::Bishop) => 2,
            Some(Role::Rook) => 3,
            Some(Role::Queen) => 4,
            Some(Role::Pawn | Role::King) => unreachable!("not a promotion role"),
        };
        PackedMove(u16::from(m.from().index()) | (u16::from(m.to().index()) << 6) | (promo << 12))
    }

    pub fn is_end(self) -> bool {
        self == PackedMove::END
    }

    /// `(from, to, promotion)`; `None` for `END` and invalid values.
    pub fn unpack(self) -> Option<(Square, Square, Option<Role>)> {
        let v = self.0;
        if v & 0x8000 != 0 {
            return None;
        }
        let from = Square::new((v & 0x3F) as u8)?;
        let to = Square::new(((v >> 6) & 0x3F) as u8)?;
        let promotion = match v >> 12 {
            0 => None,
            1 => Some(Role::Knight),
            2 => Some(Role::Bishop),
            3 => Some(Role::Rook),
            4 => Some(Role::Queen),
            _ => return None,
        };
        (from != to).then_some((from, to, promotion))
    }

    pub fn to_move(self, pos: &Position) -> Result<Move, PackError> {
        let (from, to, promotion) = self.unpack().ok_or(PackError::Invalid(self.0))?;
        pos.find_move(from, to, promotion)
            .map_err(|_| PackError::Illegal(self.0))
    }
}

impl fmt::Display for PackedMove {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.unpack() {
            Some((from, to, promotion)) => {
                write!(f, "{from}{to}")?;
                promotion.map_or(Ok(()), |r| write!(f, "{}", r.char()))
            }
            None if self.is_end() => f.write_str("END"),
            None => write!(f, "?{:#06x}", self.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(fen: &str) -> Position {
        Position::from_fen(fen).unwrap()
    }

    /// Every legal move in a spread of positions packs, unpacks to the same
    /// move, and never collides with another legal move or `END`.
    #[test]
    fn round_trip_all_legal_moves() {
        let fens = [
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            // Both castlings available.
            "r3k2r/pppqbppp/2n1bn2/3pp3/3PP3/2N1BN2/PPPQBPPP/R3K2R w KQkq - 0 1",
            "r3k2r/pppqbppp/2n1bn2/3pp3/3PP3/2N1BN2/PPPQBPPP/R3K2R b KQkq - 0 1",
            // Promotions, plain and capturing, both colours.
            "1n2k3/P6P/8/8/8/8/p6p/1N2K3 w - - 0 1",
            "1n2k3/P6P/8/8/8/8/p6p/1N2K3 b - - 0 1",
            // Legal en passant.
            "rnbqkb1r/ppp1pppp/5n2/3pP3/8/8/PPPP1PPP/RNBQKBNR w KQkq d6 0 3",
        ];
        let mut promos = 0;
        for fen in fens {
            let p = pos(fen);
            let mut seen = std::collections::HashSet::new();
            for m in p.legal_moves() {
                let packed = PackedMove::pack(m);
                assert!(!packed.is_end());
                assert!(seen.insert(packed), "{fen}: duplicate {packed}");
                assert_eq!(packed.to_move(&p).unwrap(), m, "{fen}: {packed}");
                promos += usize::from(m.promotion().is_some());
            }
        }
        assert_eq!(
            promos,
            4 * 3 * 2,
            "4 roles × (2 pushes + 1 capture) × 2 sides"
        );
    }

    #[test]
    fn layout_is_pinned() {
        let p = pos("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1");
        let e4 = p.parse_uci("e2e4").unwrap();
        // e2 = 12, e4 = 28: 12 | 28 << 6.
        assert_eq!(PackedMove::pack(e4), PackedMove(12 | (28 << 6)));

        let castle = pos("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
        let oo = castle.parse_uci("e1g1").unwrap();
        assert_eq!(PackedMove::pack(oo), PackedMove(4 | (6 << 6)));

        let promo = pos("8/P6k/8/8/8/8/8/K7 w - - 0 1");
        let a8n = promo.parse_uci("a7a8n").unwrap();
        assert_eq!(
            PackedMove::pack(a8n),
            PackedMove(48 | (56 << 6) | (1 << 12))
        );
        assert_eq!(PackedMove::END.to_string(), "END");
    }

    #[test]
    fn invalid_values_do_not_decode() {
        assert_eq!(PackedMove::END.unpack(), None);
        assert_eq!(PackedMove(0).unpack(), None, "from == to");
        assert_eq!(PackedMove(12 | (28 << 6) | (5 << 12)).unpack(), None);
        let p = Position::default();
        assert_eq!(PackedMove::END.to_move(&p), Err(PackError::Invalid(0xFFFF)));
        // e2e5 is well-formed but illegal.
        assert!(matches!(
            PackedMove(12 | (36 << 6)).to_move(&p),
            Err(PackError::Illegal(_))
        ));
    }
}
