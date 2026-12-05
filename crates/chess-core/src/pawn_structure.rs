//! Named pawn structures (F13 G3, `session/brief/F13_G3_STRATEGY.md` D-SS.2 A): which of the
//! 15 textbook middlegame structures a position holds, and whose it is, plus "open centre"
//! (no d- or e-pawns), which is named but has no plans.
//!
//! The definitions are square-exact pawn patterns, seen from the structure's owner: "d4" means
//! White's d4 or Black's d5. A structure is only named in a middlegame (6+ knights, bishops,
//! rooks and queens on the board, both sides together). The first rule that fits wins, in the
//! order of [`Kind::ALL`], White before Black.
//!
//! A game [`held`] a structure when it stood for 4+ moves (8 plies) within moves 8–30.

use crate::board::{Color, Move, Position, Role};

/// The named structures, in the order they're tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// c4 + d4, no b- or e-pawn; they have no c- or d-pawn.
    HangingPawns,
    /// The isolated queen's pawn: d4, no c- or e-pawn; they have no d-pawn.
    Iqp,
    /// d4 + e2/e3, no c-pawn; they have d5 + c6/c7, no e-pawn.
    Carlsbad,
    /// d4 and a c-pawn, no e-pawn; they have c6 + e6, no d-pawn.
    CaroKann,
    /// d4 + e3 + f4.
    Stonewall,
    /// d4 + e5 against d5 + e6.
    FrenchChain,
    /// d5 + e4 against d6 + e5.
    KingsIndianChain,
    /// d5, no c-pawn; they have c5 + d6, no e-pawn.
    Benoni,
    /// c4 + e4, no d-pawn; they have b6 + d6 + e6, no c-pawn.
    Hedgehog,
    /// c4 + e4, no d-pawn; they have d6/d7, no c-pawn.
    MaroczyBind,
    /// The Sicilian ones: e4 and a c-pawn not on c4, no d-pawn; they have no c-pawn.
    /// Scheveningen: they have d6 + e6.
    Scheveningen,
    /// They have d6 + e5 (the Najdorf's or Sveshnikov's …e5).
    NajdorfE5,
    /// They have d6 + g6, the e-pawn at home.
    Dragon,
    /// Any other open Sicilian: they have d6 or d7.
    OpenSicilian,
    /// d4 + e4; they have no c- or d-pawn.
    GrunfeldCentre,
    /// No d- or e-pawns at all. Nobody's: named, with no plans.
    OpenCentre,
}

impl Kind {
    pub const ALL: [Kind; 16] = [
        Kind::HangingPawns,
        Kind::Iqp,
        Kind::Carlsbad,
        Kind::CaroKann,
        Kind::Stonewall,
        Kind::FrenchChain,
        Kind::KingsIndianChain,
        Kind::Benoni,
        Kind::Hedgehog,
        Kind::MaroczyBind,
        Kind::Scheveningen,
        Kind::NajdorfE5,
        Kind::Dragon,
        Kind::OpenSicilian,
        Kind::GrunfeldCentre,
        Kind::OpenCentre,
    ];

    /// A stable id for JSON and URLs (`carlsbad`, `kings-indian-chain`, …).
    pub fn id(self) -> &'static str {
        match self {
            Kind::HangingPawns => "hanging-pawns",
            Kind::Iqp => "iqp",
            Kind::Carlsbad => "carlsbad",
            Kind::CaroKann => "caro-kann",
            Kind::Stonewall => "stonewall",
            Kind::FrenchChain => "french-chain",
            Kind::KingsIndianChain => "kings-indian-chain",
            Kind::Benoni => "benoni",
            Kind::Hedgehog => "hedgehog",
            Kind::MaroczyBind => "maroczy-bind",
            Kind::Scheveningen => "scheveningen",
            Kind::NajdorfE5 => "najdorf-e5",
            Kind::Dragon => "dragon",
            Kind::OpenSicilian => "open-sicilian",
            Kind::GrunfeldCentre => "grunfeld-centre",
            Kind::OpenCentre => "open-centre",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.id() == s)
    }
}

/// A structure in a position: its kind and whose it is (the side with the isolani, the d4 pawn
/// of the Carlsbad, the bind, the e4 pawn of the Sicilian, …). `None` only for the open centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Structure {
    pub kind: Kind,
    pub owner: Option<Color>,
}

/// The middlegame: at least this many knights, bishops, rooks and queens on the board.
pub const MIN_PIECES: u32 = 6;
/// A game held a structure when it stood this many plies (4 moves) ...
pub const MIN_PLIES: u32 = 8;
/// ... within these plies (moves 8–30): from the position before White's 9th move up to, not
/// including, the position before White's 31st.
pub const FROM_PLY: u32 = 16;
pub const TO_PLY: u32 = 60;

const FILE: u64 = 0x0101_0101_0101_0101;

/// Pawns seen from one side: ranks counted from its own back rank.
struct View {
    own: u64,
    opp: u64,
    white: bool,
}

impl View {
    fn bit(&self, file: u8, rank: u8) -> u64 {
        let r = if self.white { rank - 1 } else { 8 - rank };
        1u64 << (r * 8 + file)
    }
    /// Own pawn on `file` (0 = a) and this side's `rank`.
    fn o(&self, file: u8, rank: u8) -> bool {
        self.own & self.bit(file, rank) != 0
    }
    /// Their pawn on `file`, on this side's `rank` (White's d5 view of Black's d5 pawn).
    fn t(&self, file: u8, rank: u8) -> bool {
        self.opp & self.bit(file, rank) != 0
    }
    /// Own pawn anywhere on `file`.
    fn of(&self, file: u8) -> bool {
        self.own & (FILE << file) != 0
    }
    /// Their pawn anywhere on `file`.
    fn tf(&self, file: u8) -> bool {
        self.opp & (FILE << file) != 0
    }

    /// The Sicilian family: e4 and a c-pawn not on c4, no d-pawn; they have no c-pawn.
    fn sicilian(&self) -> bool {
        self.o(E, 4) && !self.of(D) && self.of(C) && !self.o(C, 4) && !self.tf(C)
    }

    fn fits(&self, k: Kind) -> bool {
        match k {
            Kind::HangingPawns => {
                self.o(C, 4)
                    && self.o(D, 4)
                    && !self.of(B)
                    && !self.of(E)
                    && !self.tf(C)
                    && !self.tf(D)
            }
            Kind::Iqp => self.o(D, 4) && !self.of(C) && !self.of(E) && !self.tf(D),
            Kind::Carlsbad => {
                self.o(D, 4)
                    && (self.o(E, 2) || self.o(E, 3))
                    && !self.of(C)
                    && self.t(D, 5)
                    && (self.t(C, 6) || self.t(C, 7))
                    && !self.tf(E)
            }
            Kind::CaroKann => {
                self.o(D, 4)
                    && self.of(C)
                    && !self.of(E)
                    && self.t(C, 6)
                    && self.t(E, 6)
                    && !self.tf(D)
            }
            Kind::Stonewall => self.o(D, 4) && self.o(E, 3) && self.o(F, 4),
            Kind::FrenchChain => self.o(D, 4) && self.o(E, 5) && self.t(D, 5) && self.t(E, 6),
            Kind::KingsIndianChain => self.o(D, 5) && self.o(E, 4) && self.t(D, 6) && self.t(E, 5),
            Kind::Benoni => {
                self.o(D, 5) && !self.of(C) && self.t(C, 5) && self.t(D, 6) && !self.tf(E)
            }
            Kind::Hedgehog => {
                self.o(C, 4)
                    && self.o(E, 4)
                    && !self.of(D)
                    && self.t(B, 6)
                    && self.t(D, 6)
                    && self.t(E, 6)
                    && !self.tf(C)
            }
            Kind::MaroczyBind => {
                self.o(C, 4)
                    && self.o(E, 4)
                    && !self.of(D)
                    && (self.t(D, 6) || self.t(D, 7))
                    && !self.tf(C)
            }
            Kind::Scheveningen => self.sicilian() && self.t(D, 6) && self.t(E, 6),
            Kind::NajdorfE5 => self.sicilian() && self.t(D, 6) && self.t(E, 5),
            Kind::Dragon => self.sicilian() && self.t(D, 6) && self.t(G, 6) && self.t(E, 7),
            Kind::OpenSicilian => self.sicilian() && (self.t(D, 6) || self.t(D, 7)),
            Kind::GrunfeldCentre => self.o(D, 4) && self.o(E, 4) && !self.tf(C) && !self.tf(D),
            Kind::OpenCentre => !self.of(D) && !self.of(E) && !self.tf(D) && !self.tf(E),
        }
    }
}

const B: u8 = 1;
const C: u8 = 2;
const D: u8 = 3;
const E: u8 = 4;
const F: u8 = 5;
const G: u8 = 6;

/// Knights, bishops, rooks and queens on the board, both sides: under [`MIN_PIECES`] it's
/// past the middlegame (also the dashboard's "ending", F13 G4).
pub fn pieces(pos: &Position) -> u32 {
    [Color::White, Color::Black]
        .iter()
        .flat_map(|&c| {
            [Role::Knight, Role::Bishop, Role::Rook, Role::Queen].map(|r| pos.mask(r, c))
        })
        .map(u64::count_ones)
        .sum()
}

/// The named structure in `pos`, if any (only in a middlegame).
pub fn classify(pos: &Position) -> Option<Structure> {
    if pieces(pos) < MIN_PIECES {
        return None;
    }
    let w = pos.mask(Role::Pawn, Color::White);
    let b = pos.mask(Role::Pawn, Color::Black);
    let views = [
        (
            Color::White,
            View {
                own: w,
                opp: b,
                white: true,
            },
        ),
        (
            Color::Black,
            View {
                own: b,
                opp: w,
                white: false,
            },
        ),
    ];
    for kind in Kind::ALL {
        if kind == Kind::OpenCentre {
            return views[0]
                .1
                .fits(kind)
                .then_some(Structure { kind, owner: None });
        }
        for (color, view) in &views {
            if view.fits(kind) {
                return Some(Structure {
                    kind,
                    owner: Some(*color),
                });
            }
        }
    }
    None
}

/// Who carries out a plan: the structure's owner or the other side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum By {
    Owner,
    Them,
}

/// A structure's standard plan, known by its key move: a piece of `role` (of the side `by`)
/// arriving on `to`, a square written as if the owner were White (`"b4"` is Black's b5 when
/// Black owns the structure). The words are the caller's; this holds only the facts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    /// Unique within its structure (`minority-attack`).
    pub id: &'static str,
    pub by: By,
    pub role: Role,
    pub to: &'static str,
}

/// A plan's key move counts within this many plies (15 moves) of the structure arising.
pub const PLAN_WINDOW: u32 = 30;

const fn p(id: &'static str, by: By, role: Role, to: &'static str) -> Plan {
    Plan { id, by, role, to }
}

use By::{Owner as O, Them as T};
use Role::{Bishop as Bp, Knight as Nn, Pawn as Pn};

/// The candidate plans of each structure (the books' standard ones), in no order. Which are
/// shown, and their share, comes from the masters' table (D-SS.3 A: 10%+ of games).
pub fn plans(kind: Kind) -> &'static [Plan] {
    match kind {
        Kind::HangingPawns => {
            const P: &[Plan] = &[p("d5-push", O, Pn, "d5"), p("c5-push", O, Pn, "c5")];
            P
        }
        Kind::Iqp => {
            const P: &[Plan] = &[
                p("d5-break", O, Pn, "d5"),
                p("blockade", T, Nn, "d5"),
                p("e5-outpost", O, Nn, "e5"),
            ];
            P
        }
        Kind::Carlsbad => {
            const P: &[Plan] = &[
                p("minority-attack", O, Pn, "b4"),
                p("centre-break", O, Pn, "e4"),
                p("c5-break", T, Pn, "c5"),
                p("f5-kingside", T, Pn, "f5"),
            ];
            P
        }
        Kind::CaroKann => {
            const P: &[Plan] = &[
                p("c5-break", T, Pn, "c5"),
                p("e5-break", T, Pn, "e5"),
                p("c4-space", O, Pn, "c4"),
                p("d5-push", O, Pn, "d5"),
            ];
            P
        }
        Kind::Stonewall => {
            const P: &[Plan] = &[
                p("e5-outpost", O, Nn, "e5"),
                p("g4-storm", O, Pn, "g4"),
                p("e5-break", T, Pn, "e5"),
                p("c5-break", T, Pn, "c5"),
            ];
            P
        }
        Kind::FrenchChain => {
            const P: &[Plan] = &[
                p("c5-break", T, Pn, "c5"),
                p("f6-break", T, Pn, "f6"),
                p("f4-support", O, Pn, "f4"),
            ];
            P
        }
        Kind::KingsIndianChain => {
            const P: &[Plan] = &[
                p("f5-break", T, Pn, "f5"),
                p("c5-break", O, Pn, "c5"),
                p("b4-queenside", O, Pn, "b4"),
                p("f4-break", O, Pn, "f4"),
            ];
            P
        }
        Kind::Benoni => {
            const P: &[Plan] = &[
                p("e5-break", O, Pn, "e5"),
                p("f4-push", O, Pn, "f4"),
                p("b5-break", T, Pn, "b5"),
            ];
            P
        }
        Kind::Hedgehog => {
            const P: &[Plan] = &[
                p("b5-break", T, Pn, "b5"),
                p("d5-break", T, Pn, "d5"),
                p("f4-push", O, Pn, "f4"),
                p("g4-storm", O, Pn, "g4"),
            ];
            P
        }
        Kind::MaroczyBind => {
            const P: &[Plan] = &[
                p("b5-break", T, Pn, "b5"),
                p("f5-break", T, Pn, "f5"),
                p("b3-hold", O, Pn, "b3"),
            ];
            P
        }
        Kind::Scheveningen => {
            const P: &[Plan] = &[
                p("f5-push", O, Pn, "f5"),
                p("g4-keres", O, Pn, "g4"),
                p("e5-break", O, Pn, "e5"),
                p("d5-break", T, Pn, "d5"),
            ];
            P
        }
        Kind::NajdorfE5 => {
            const P: &[Plan] = &[
                p("d5-outpost", O, Nn, "d5"),
                p("d5-break", T, Pn, "d5"),
                p("f4-break", O, Pn, "f4"),
                p("b5-queenside", T, Pn, "b5"),
            ];
            P
        }
        Kind::Dragon => {
            const P: &[Plan] = &[
                p("h4-storm", O, Pn, "h4"),
                p("bh6-trade", O, Bp, "h6"),
                p("d5-break", T, Pn, "d5"),
                p("b5-queenside", T, Pn, "b5"),
            ];
            P
        }
        Kind::OpenSicilian => {
            const P: &[Plan] = &[
                p("f4-push", O, Pn, "f4"),
                p("g4-storm", O, Pn, "g4"),
                p("b5-queenside", T, Pn, "b5"),
                p("e5-push", T, Pn, "e5"),
            ];
            P
        }
        Kind::GrunfeldCentre => {
            const P: &[Plan] = &[
                p("d5-push", O, Pn, "d5"),
                p("e5-break", T, Pn, "e5"),
                p("f4-push", O, Pn, "f4"),
            ];
            P
        }
        Kind::OpenCentre => &[],
    }
}

impl Plan {
    /// Does `m`, played in `pos`, carry out this plan of the structure `owner` holds?
    pub fn played_by(&self, pos: &Position, m: Move, owner: Color) -> bool {
        let side = match self.by {
            By::Owner => owner,
            By::Them => !owner,
        };
        let b = self.to.as_bytes();
        let (file, rank) = (b[0] - b'a', b[1] - b'1');
        let rank = if owner == Color::White {
            rank
        } else {
            7 - rank
        };
        pos.turn() == side
            && pos.piece_at(m.from()) == Some((self.role, side))
            && m.to().index() == rank * 8 + file
    }
}

/// A plan's key move in a game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlanPlayed {
    pub plan: &'static Plan,
    /// The game ply of the move ([`ply_of`] of the position it was played in).
    pub ply: u32,
}

/// The plans of `held` whose key move was played within [`PLAN_WINDOW`] plies of it arising,
/// each at its first time, in game order. `positions[i]` is the position before `moves[i]`.
pub fn plans_played(positions: &[Position], moves: &[Move], held: &Held) -> Vec<PlanPlayed> {
    let Some(owner) = held.structure.owner else {
        return Vec::new();
    };
    let mut out: Vec<PlanPlayed> = Vec::new();
    for (pos, &m) in positions.iter().zip(moves) {
        let ply = ply_of(pos);
        if ply < held.from_ply {
            continue;
        }
        if ply >= held.from_ply + PLAN_WINDOW {
            break;
        }
        for plan in plans(held.structure.kind) {
            if !out.iter().any(|d| d.plan.id == plan.id) && plan.played_by(pos, m, owner) {
                out.push(PlanPlayed { plan, ply });
            }
        }
    }
    out
}

/// The game's ply at `pos`: 0 at the usual start, from the move number and the side to move.
pub fn ply_of(pos: &Position) -> u32 {
    (pos.fullmove().max(1) - 1) * 2 + u32::from(pos.turn() == Color::Black)
}

/// A structure that stood through part of a game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    pub structure: Structure,
    /// The game ply of the first position in it ([`ply_of`]).
    pub from_ply: u32,
    /// The game ply of the first position after it (or one past the game's last position).
    pub to_ply: u32,
}

/// The structure a game held: the longest stretch of one structure that covers at least
/// [`MIN_PLIES`] of plies [`FROM_PLY`]..[`TO_PLY`] (the earliest on a tie). `positions` are the
/// game's positions in order, the start first (as [`crate::positions`] gives them).
pub fn held(positions: &[Position]) -> Option<Held> {
    let mut best: Option<(u32, Held)> = None;
    let mut run: Option<Held> = None;
    let close = |r: Held, best: &mut Option<(u32, Held)>| {
        let lo = r.from_ply.max(FROM_PLY);
        let hi = r.to_ply.min(TO_PLY);
        let len = hi.saturating_sub(lo);
        if len >= MIN_PLIES && best.is_none_or(|(l, _)| len > l) {
            *best = Some((len, r));
        }
    };
    for pos in positions {
        let ply = ply_of(pos);
        let s = classify(pos);
        match (run.as_mut(), s) {
            (Some(r), Some(s)) if r.structure == s => r.to_ply = ply + 1,
            _ => {
                if let Some(r) = run.take() {
                    close(r, &mut best);
                }
                run = s.map(|structure| Held {
                    structure,
                    from_ply: ply,
                    to_ply: ply + 1,
                });
            }
        }
    }
    if let Some(r) = run {
        close(r, &mut best);
    }
    best.map(|(_, h)| h)
}

#[cfg(test)]
mod tests;
