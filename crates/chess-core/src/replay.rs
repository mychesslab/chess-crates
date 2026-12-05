//! SAN replay from the standard start position (set-up FENs and variants are
//! rejected at sanitise time, brief 5.2).

use std::fmt;

use crate::{Move, Position};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayError {
    /// 0-based ply of the move that failed.
    pub ply: usize,
    pub san: String,
    pub reason: String,
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ply {}: {:?}: {}", self.ply, self.san, self.reason)
    }
}

impl std::error::Error for ReplayError {}

/// Replay SAN tokens (check/mate suffixes allowed) into legal moves.
pub fn replay_san<'a, I>(sans: I) -> Result<Vec<Move>, ReplayError>
where
    I: IntoIterator<Item = &'a str>,
{
    let mut pos = Position::default();
    let mut moves = Vec::new();
    for (ply, token) in sans.into_iter().enumerate() {
        let fail = |reason: String| ReplayError {
            ply,
            san: token.to_owned(),
            reason,
        };
        let m = pos.parse_san(token).map_err(|e| fail(e.to_string()))?;
        pos.play_unchecked(m);
        moves.push(m);
    }
    Ok(moves)
}

/// Positions `p0 … pn` visited by a legal move list from the start position.
pub fn positions(moves: &[Move]) -> Vec<Position> {
    let mut pos = Position::default();
    let mut out = Vec::with_capacity(moves.len() + 1);
    out.push(pos.clone());
    for m in moves {
        pos.play_unchecked(*m);
        out.push(pos.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_illegal_and_ambiguous() {
        let err = replay_san(["e4", "e5", "Ke3"]).unwrap_err();
        assert_eq!(err.ply, 2);
        // Knights on b3 and f3 can both reach d2, so plain "Nd2" is ambiguous.
        let err =
            replay_san(["d4", "d5", "Nf3", "Nf6", "Nbd2", "e6", "Nb3", "c5", "Nd2"]).unwrap_err();
        assert_eq!(err.ply, 8);
        assert!(replay_san(["e4", "e5", "Qh5", "Nc6", "Bc4", "Nf6", "Qxf7#"]).is_ok());
    }
}
