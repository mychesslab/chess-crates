//! The two PGN readers side by side (T-091, REVIEW_CODE_HEALTH M5): the sanitiser's
//! ([`chess_core::pgn::read_games`], the explorer's keys) and the annotated game's
//! ([`chess_core::game::read_pgn`], the library's, the board's). F13 and F17 compare a saved game
//! with the explorer position by position, so where both read a game they must agree on its
//! tags, main line, result and positions.
//!
//! Where only one reads a game, the reason must be one the readers mean to differ on:
//! - a `FEN`/`SetUp` start or a `Variant` (the sanitiser keeps standard chess only, brief 6.2);
//! - no moves (the sanitiser has nothing to index);
//! - a `%` escape line, or queenside castling written with zeros (`0-0-0`): the sanitiser's
//!   strict pass refuses both (D-T29.2, its contract as `chess-diff`'s reference pins; no TWIC
//!   game has either); the annotated game reads them;
//! - a null move `--` in the main line (the annotated game keeps ChessBase's null moves);
//! - a fault outside the main line, e.g. an illegal move in a variation (the annotated game
//!   reads variations and comments; the sanitiser drops them): its main line alone reads.

use chess_core::game::{self, Ply};
use chess_core::pgn::{self, PgnError};
use chess_core::{PosKey, Position};

/// Every disagreement in a file, as "record N: what".
pub fn disagreements(bytes: &[u8]) -> (usize, Vec<String>) {
    let strict = pgn::read_games(bytes);
    let tree = game::read_pgn(bytes).games;
    let mut out = vec![];
    if strict.len() != tree.len() {
        out.push(format!(
            "records: {} by the sanitiser's reader, {} by the game reader",
            strict.len(),
            tree.len()
        ));
    }
    let mut both = 0;
    for (i, (s, t)) in strict.iter().zip(&tree).enumerate() {
        let n = i + 1;
        match (s, t) {
            (Ok(s), Ok(t)) => {
                both += 1;
                if s.tags != t.tags {
                    out.push(format!("record {n}: tags {:?} vs {:?}", s.tags, t.tags));
                }
                let main: Vec<_> = t
                    .line
                    .nodes
                    .iter()
                    .map_while(|n| match n.ply {
                        Ply::Move(m) => Some(m),
                        Ply::Null => None,
                    })
                    .collect();
                if s.moves != main {
                    let at = s
                        .moves
                        .iter()
                        .zip(&main)
                        .take_while(|(a, b)| a == b)
                        .count();
                    out.push(format!(
                        "record {n}: main lines differ from ply {at} ({} vs {} plies)",
                        s.moves.len(),
                        main.len()
                    ));
                    continue;
                }
                if s.outcome != t.result {
                    out.push(format!(
                        "record {n}: result {:?} vs {:?}",
                        s.outcome, t.result
                    ));
                }
                // The explorer's positions are the main line's; the library's index holds them
                // all (and, with variations, more).
                let mut pos = Position::default();
                let mut keys = vec![PosKey::of(&pos)];
                for m in &s.moves {
                    pos.play_unchecked(*m);
                    keys.push(PosKey::of(&pos));
                }
                let indexed = t.keys();
                if let Some(k) = keys.iter().find(|k| indexed.binary_search(k).is_err()) {
                    out.push(format!(
                        "record {n}: position {k:?} not in the library's index"
                    ));
                }
                let has_variations = t.line.nodes.iter().any(|n| !n.variations.is_empty());
                keys.sort_unstable();
                keys.dedup();
                if !has_variations && keys != indexed {
                    out.push(format!(
                        "record {n}: {} positions vs {} in the library's index",
                        keys.len(),
                        indexed.len()
                    ));
                }
            }
            (Err(e), Ok(t)) => {
                let meant = match e {
                    PgnError::NonStandardStart => true,
                    PgnError::NoMovetext => t.line.nodes.is_empty(),
                    PgnError::Parse(pgn::ParseError::Token(tok)) => {
                        tok.starts_with('%') || tok.starts_with("O-O-O")
                    }
                    PgnError::IllegalMove(_) | PgnError::Parse(_) => {
                        t.line.nodes.iter().any(|n| n.ply == Ply::Null)
                    }
                };
                if !meant {
                    out.push(format!("record {n}: only the game reader reads it ({e:?})"));
                }
            }
            (Ok(s), Err(e)) => {
                if !main_line_reads(&s.moves) {
                    out.push(format!(
                        "record {n}: only the sanitiser's reader reads it ({e:?})"
                    ));
                }
            }
            (Err(_), Err(_)) => {}
        }
    }
    (both, out)
}

/// The game reader reads these moves written as a bare main line: what it refused was elsewhere.
fn main_line_reads(moves: &[chess_core::Move]) -> bool {
    let mut pos = Position::default();
    let mut text = String::new();
    for m in moves {
        text.push_str(&pos.san(*m));
        text.push(' ');
        pos.play_unchecked(*m);
    }
    text.push('*');
    let file = game::read_pgn(text.as_bytes());
    matches!(file.games.as_slice(), [Ok(g)] if g.line.nodes.len() == moves.len())
}
