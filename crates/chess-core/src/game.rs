//! The annotated game (WORKSPACE F2): a move tree with variations nested to
//! any depth, comments, NAGs and `[%…]` commands, read from and written to
//! PGN under the written normal form (`session/brief/PGN_NORMAL_FORM.md`,
//! D-PN.1–3).
//!
//! This is the board's and the library's path. The TWIC/sanitiser path
//! ([`crate::pgn`]) stays mainline-only on purpose, and nothing here changes
//! what it accepts.
//!
//! Comments are kept as their exact text: every `[%…]` command in them,
//! known or not, survives a round trip byte for byte (ruling #14). The known
//! commands are read from that text on demand ([`command`]).

pub mod command;
mod edit;
mod headers;
mod read;
mod write;

pub use edit::{Path, plain_text};
pub use headers::{
    HEADER_VALUE_CHARS, HeaderError, check_header, header_name_ok, pgn_date, read_tags, set_header,
};
pub use read::{Encoding, GameError, Limits, PgnFile, Warning, read_pgn, read_pgn_with};
pub use write::{write_game, write_games};

use crate::pgn::Outcome;
use crate::{Move, PackedMove, PosKey, Position};

/// What a node plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ply {
    Move(Move),
    /// `--`: the turn passes (ChessBase writes these in variations).
    Null,
}

/// One move in a line, with what is written around it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// Comments written before the move (a game's or a variation's opening
    /// comment, or one that followed the previous move's variations).
    pub before: Vec<String>,
    pub ply: Ply,
    /// Standard SAN from the position before the move (`--` for a null move).
    pub san: String,
    /// NAG numbers, in the order read (`!` is 1, `?` is 2, …).
    pub nags: Vec<u8>,
    /// Comments written after the move (and its NAGs), before its variations.
    pub comments: Vec<String>,
    /// Alternatives to this move, each starting from the position before it.
    pub variations: Vec<Line>,
}

impl Node {
    /// The node for `ply` played from `pos`, or `None` when it isn't legal
    /// there (a null move while in check). `pos` is moved on past it.
    pub fn play(pos: &mut Position, ply: Ply) -> Option<Node> {
        let san = match ply {
            Ply::Move(m) => {
                let san = pos.san(m);
                pos.play_unchecked(m);
                san
            }
            Ply::Null => {
                if !pos.play_null() {
                    return None;
                }
                "--".into()
            }
        };
        Some(Node {
            before: Vec::new(),
            ply,
            san,
            nags: Vec::new(),
            comments: Vec::new(),
            variations: Vec::new(),
        })
    }

    /// Every `[%…]` command in the comments after the move, in order.
    pub fn commands(&self) -> impl Iterator<Item = command::Command<'_>> {
        self.comments.iter().flat_map(|c| command::commands(c))
    }

    /// `%clk`: the mover's clock after the move, in milliseconds.
    pub fn clock(&self) -> Option<u64> {
        self.find("clk").and_then(command::duration)
    }

    /// `%emt`: the time the move took, in milliseconds.
    pub fn elapsed(&self) -> Option<u64> {
        self.find("emt").and_then(command::duration)
    }

    /// `%eval`: the evaluation after the move.
    pub fn eval(&self) -> Option<command::Eval> {
        self.find("eval").and_then(command::eval)
    }

    /// `%cal`: arrows, from every `%cal` after the move.
    pub fn arrows(&self) -> Vec<command::Arrow> {
        self.commands()
            .filter(|c| c.name == "cal")
            .flat_map(|c| command::arrows(c.args))
            .collect()
    }

    /// `%csl`: coloured squares, from every `%csl` after the move.
    pub fn highlights(&self) -> Vec<command::Highlight> {
        self.commands()
            .filter(|c| c.name == "csl")
            .flat_map(|c| command::highlights(c.args))
            .collect()
    }

    fn find(&self, name: &str) -> Option<&str> {
        self.commands().find(|c| c.name == name).map(|c| c.args)
    }
}

/// A run of moves: the mainline, or one variation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub nodes: Vec<Node>,
    /// Comments after the line's last move and its variations.
    pub trailing: Vec<String>,
}

/// One game: tags, start position, move tree, termination marker.
#[derive(Clone, Debug, Default)]
pub struct Game {
    /// Tags in file order, duplicates kept.
    pub tags: Vec<(String, String)>,
    /// From the `FEN` tag, or the standard start.
    pub start: Position,
    pub line: Line,
    /// The termination marker in the movetext, if there was one.
    pub result: Option<Outcome>,
}

impl Game {
    /// A new game from a FEN (FEN in): the `SetUp` and `FEN` tags are set.
    pub fn from_fen(fen: &str) -> Result<Game, crate::FenError> {
        let start = Position::from_fen(fen)?;
        Ok(Game {
            tags: vec![("SetUp".into(), "1".into()), ("FEN".into(), start.fen())],
            start,
            ..Game::default()
        })
    }

    /// The first tag of that name.
    pub fn tag(&self, name: &str) -> Option<&str> {
        self.tags
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Every position in the game, variations included, each once and in key order: the
    /// library's position index (WORKSPACE F7, F9). A line is followed up to a null move (`--`)
    /// only: what comes after one can't arise in a game.
    pub fn keys(&self) -> Vec<PosKey> {
        fn walk(line: &Line, mut pos: Position, keys: &mut Vec<PosKey>) {
            for node in &line.nodes {
                for v in &node.variations {
                    walk(v, pos.clone(), keys);
                }
                match node.ply {
                    Ply::Move(m) => pos.play_unchecked(m),
                    Ply::Null => return,
                }
                keys.push(PosKey::of(&pos));
            }
        }
        let mut keys = vec![PosKey::of(&self.start)];
        walk(&self.line, self.start.clone(), &mut keys);
        keys.sort_unstable();
        keys.dedup();
        keys
    }

    /// The library's position index with the move played (SEARCH.md part 1): every position
    /// in the game, variations included, with each move played from it (`None` where a line
    /// ends there, or passes with a null move) and whether that is on the main line. One row
    /// per (position, move), in order; a move on the main line and in a variation is `main`.
    /// The positions are exactly [`Game::keys`].
    pub fn index_rows(&self) -> Vec<IndexRow> {
        fn walk(line: &Line, mut pos: Position, main: bool, rows: &mut Vec<IndexRow>) {
            for node in &line.nodes {
                for v in &node.variations {
                    walk(v, pos.clone(), false, rows);
                }
                let key = PosKey::of(&pos);
                match node.ply {
                    Ply::Move(m) => {
                        rows.push(IndexRow {
                            key,
                            next: Some(PackedMove::pack(m)),
                            main,
                        });
                        pos.play_unchecked(m);
                    }
                    Ply::Null => {
                        rows.push(IndexRow {
                            key,
                            next: None,
                            main,
                        });
                        return;
                    }
                }
            }
            rows.push(IndexRow {
                key: PosKey::of(&pos),
                next: None,
                main,
            });
        }
        let mut rows = Vec::new();
        walk(&self.line, self.start.clone(), true, &mut rows);
        rows.sort_unstable_by_key(|a| (a.key, a.next, !a.main));
        rows.dedup_by(|b, a| a.key == b.key && a.next == b.next);
        rows
    }

    /// The main line's moves, packed (16 bits each), up to a null move: what a scan replays
    /// from [`Game::start`] (SEARCH.md D-SR.2 A).
    pub fn main_line_packed(&self) -> Vec<PackedMove> {
        self.line
            .nodes
            .iter()
            .map_while(|n| match n.ply {
                Ply::Move(m) => Some(PackedMove::pack(m)),
                Ply::Null => None,
            })
            .collect()
    }
}

/// One row of [`Game::index_rows`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IndexRow {
    pub key: PosKey,
    /// The move played from the position; `None` where the line ends there.
    pub next: Option<PackedMove>,
    /// On the main line (else only in a variation).
    pub main: bool,
}

/// `1-0`, `0-1`, `1/2-1/2` or `*`.
pub fn outcome_str(o: Outcome) -> &'static str {
    match o {
        Outcome::Decisive { winner } if winner.is_white() => "1-0",
        Outcome::Decisive { .. } => "0-1",
        Outcome::Draw => "1/2-1/2",
        Outcome::Unknown => "*",
    }
}
