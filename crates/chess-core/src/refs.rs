//! Position refs, last visit per game (brief 6.5, D-5.2).

use crate::{Move, PackedMove, PosKey, replay::positions};

/// One game's contribution to one position: the move that left it the last
/// time the game was there, or `END` at the final position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ref {
    pub key: PosKey,
    pub mv: PackedMove,
    /// Plies played before reaching the position (0 = start position).
    pub ply: u16,
}

/// For positions `p0 … pn` and moves `m1 … mn`:
/// 1. emit `(pn, END)` and mark `pn` seen;
/// 2. for `i = n−1` down to `0`, if `pi` is unseen, emit `(pi, m(i+1))` and
///    mark it seen.
///
/// Each distinct position appears once, with exactly one `END` per game, even
/// when the final position occurred earlier. Returned in ascending ply order.
pub fn last_visit_refs(moves: &[Move]) -> Vec<Ref> {
    let keys: Vec<PosKey> = positions(moves).iter().map(PosKey::of).collect();
    let n = moves.len();
    let ply = |i: usize| u16::try_from(i).expect("game longer than 65535 plies");

    let mut seen = std::collections::HashSet::with_capacity(n + 1);
    let mut out = Vec::with_capacity(n + 1);
    seen.insert(keys[n]);
    out.push(Ref {
        key: keys[n],
        mv: PackedMove::END,
        ply: ply(n),
    });
    for i in (0..n).rev() {
        if seen.insert(keys[i]) {
            out.push(Ref {
                key: keys[i],
                mv: PackedMove::pack(moves[i]),
                ply: ply(i),
            });
        }
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay_san;

    fn refs(sans: &[&str]) -> Vec<(u16, String)> {
        let moves = replay_san(sans.iter().copied()).unwrap();
        last_visit_refs(&moves)
            .iter()
            .map(|r| (r.ply, r.mv.to_string()))
            .collect()
    }

    #[test]
    fn game_ending_in_repetition_has_one_end_at_the_start_position() {
        let r = refs(&["Nf3", "Nf6", "Ng1", "Ng8", "Nf3", "Nf6", "Ng1", "Ng8"]);
        assert_eq!(
            r,
            [
                (5, "g8f6".into()),
                (6, "f3g1".into()),
                (7, "f6g8".into()),
                (8, "END".into()),
            ]
        );
    }

    #[test]
    fn repeat_then_deviate_credits_the_deviation() {
        let r = refs(&["Nf3", "Nf6", "Ng1", "Ng8", "e4", "e5"]);
        assert_eq!(r[0], (1, "g8f6".into()));
        assert!(
            r.contains(&(4, "e2e4".into())),
            "start position left by e4, not Nf3"
        );
        assert_eq!(r.len(), 6);
    }

    #[test]
    fn empty_game_is_just_end() {
        let r = refs(&[]);
        assert_eq!(r, [(0, "END".into())]);
    }
}
