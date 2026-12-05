//! Structure and move-order search (SEARCH.md part 4, D-SR.2 A): replay a game's main line
//! from its packed moves and find the first position that matches a [`Query`].
//!
//! - **Same pawns:** both sides' pawns on exactly the same squares.
//! - **Same pawn files:** each side has the same number of pawns on each file.
//! - **Same material:** the same number of each kind of piece on each side.
//! - **Pattern:** the pieces placed are on their squares, the squares marked are empty, and
//!   the files named have no pawn of that colour; everything else is "don't care".
//! - **Move order:** moves played in this order, any moves between them. A move is matched by
//!   side, piece and destination square (castling is the king's move to g1/c1, g8/c8).

use std::fmt;

use crate::board::{Color, Move, Position, Role, Square};
use crate::packed::PackedMove;

const COLORS: [Color; 2] = [Color::White, Color::Black];
const ROLES: [Role; 6] = [
    Role::Pawn,
    Role::Knight,
    Role::Bishop,
    Role::Rook,
    Role::Queen,
    Role::King,
];

/// The looser matches taken from a position: "like this one".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Like {
    Pawns,
    Files,
    Material,
}

impl Like {
    /// `pawns`, `files` or `material`.
    pub fn parse(s: &str) -> Option<Like> {
        match s {
            "pawns" => Some(Like::Pawns),
            "files" => Some(Like::Files),
            "material" => Some(Like::Material),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Like::Pawns => "pawns",
            Like::Files => "files",
            Like::Material => "material",
        }
    }

    fn sig(self, pos: &Position) -> Sig {
        match self {
            Like::Pawns => Sig::Pawns(COLORS.map(|c| pos.mask(Role::Pawn, c))),
            Like::Files => Sig::Files(COLORS.map(|c| {
                let pawns = pos.mask(Role::Pawn, c);
                // Four bits a file: a file holds at most six pawns of one colour.
                (0..8).fold(0u32, |acc, f| {
                    acc | (((pawns & (FILE_A << f)).count_ones()) << (4 * f))
                })
            })),
            Like::Material => {
                let mut n = [0u8; 10];
                for (i, c) in COLORS.iter().enumerate() {
                    for (j, r) in ROLES[..5].iter().enumerate() {
                        n[i * 5 + j] = pos.mask(*r, *c).count_ones() as u8;
                    }
                }
                Sig::Material(n)
            }
        }
    }
}

const FILE_A: u64 = 0x0101_0101_0101_0101;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Sig {
    Pawns([u64; 2]),
    Files([u32; 2]),
    Material([u8; 10]),
}

/// Pieces on squares (D-SR.8 A). Kings are allowed but not needed; the pattern need not be a
/// legal position.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pattern {
    /// Per colour, per role (Pawn … King): the squares that must hold that piece.
    need: [[u64; 6]; 2],
    /// Squares that must be empty.
    empty: u64,
    /// Per colour: files (bit 0 = a) with no pawn of that colour.
    no_pawn: [u8; 2],
}

impl Pattern {
    /// `placement` as in FEN (`8/8/8/3N4/…`), with `x` for a square that must be empty;
    /// `no_white` and `no_black` are file letters (`c`, `cd`) with no pawn of that colour.
    /// A blank placement is all "don't care". `None` if any part is malformed, or the
    /// pattern asks for nothing at all.
    pub fn parse(placement: &str, no_white: &str, no_black: &str) -> Option<Pattern> {
        let mut p = Pattern::default();
        let placement = placement.trim();
        if !placement.is_empty() {
            let ranks: Vec<&str> = placement.split('/').collect();
            if ranks.len() != 8 {
                return None;
            }
            for (i, row) in ranks.iter().enumerate() {
                let rank = 7 - i as u8;
                let mut file = 0u8;
                for c in row.chars() {
                    if let Some(n) = c.to_digit(10).filter(|n| (1..=8).contains(n)) {
                        file += n as u8;
                    } else {
                        if file >= 8 {
                            return None;
                        }
                        let bit = 1u64 << (rank * 8 + file);
                        if c == 'x' || c == 'X' {
                            p.empty |= bit;
                        } else {
                            let r = Role::from_char(c)?;
                            let color = usize::from(!c.is_ascii_uppercase());
                            p.need[color][role_index(r)] |= bit;
                        }
                        file += 1;
                    }
                    if file > 8 {
                        return None;
                    }
                }
                if file != 8 {
                    return None;
                }
            }
        }
        for (i, files) in [no_white, no_black].iter().enumerate() {
            for c in files.trim().chars() {
                if !('a'..='h').contains(&c) {
                    return None;
                }
                p.no_pawn[i] |= 1 << (c as u8 - b'a');
            }
        }
        // A file that must have no pawn of a colour can't also need one there.
        for (i, mask) in p.no_pawn.iter().enumerate() {
            for f in 0..8 {
                if mask & (1 << f) != 0 && p.need[i][0] & (FILE_A << f) != 0 {
                    return None;
                }
            }
        }
        let anything =
            p.empty != 0 || p.no_pawn != [0, 0] || p.need.iter().flatten().any(|m| *m != 0);
        anything.then_some(p)
    }

    /// A pattern from its parts, as the pattern editor holds them; `None` as for
    /// [`Pattern::parse`].
    pub fn from_parts(
        pieces: &[(Square, Role, Color)],
        empty: &[Square],
        no_white: &str,
        no_black: &str,
    ) -> Option<Pattern> {
        let mut board = [None; 64];
        for (sq, r, c) in pieces {
            let ch = if c.is_white() {
                r.upper_char()
            } else {
                r.char()
            };
            board[usize::from(sq.index())] = Some(ch);
        }
        for sq in empty {
            board[usize::from(sq.index())] = Some('x');
        }
        let mut s = String::new();
        for rank in (0..8usize).rev() {
            let mut gap = 0u8;
            for file in 0..8 {
                match board[rank * 8 + file] {
                    None => gap += 1,
                    Some(c) => {
                        if gap > 0 {
                            s.push(char::from(b'0' + gap));
                            gap = 0;
                        }
                        s.push(c);
                    }
                }
            }
            if gap > 0 {
                s.push(char::from(b'0' + gap));
            }
            if rank > 0 {
                s.push('/');
            }
        }
        Pattern::parse(&s, no_white, no_black)
    }

    /// The pieces that must be where they are.
    pub fn pieces(&self) -> Vec<(Square, Role, Color)> {
        let mut out = Vec::new();
        for (i, roles) in self.need.iter().enumerate() {
            for (j, m) in roles.iter().enumerate() {
                for sq in squares(*m) {
                    out.push((sq, ROLES[j], COLORS[i]));
                }
            }
        }
        out.sort_by_key(|(sq, _, _)| *sq);
        out
    }

    /// The squares that must be empty.
    pub fn empty_squares(&self) -> Vec<Square> {
        squares(self.empty)
    }

    /// The placement part, as [`Pattern::parse`] reads it (`x` for empty squares).
    pub fn placement(&self) -> String {
        let mut s = String::new();
        for rank in (0..8u8).rev() {
            let mut gap = 0;
            for file in 0..8u8 {
                let bit = 1u64 << (rank * 8 + file);
                let c = self.char_at(bit);
                match c {
                    None => gap += 1,
                    Some(c) => {
                        if gap > 0 {
                            s.push(char::from(b'0' + gap));
                            gap = 0;
                        }
                        s.push(c);
                    }
                }
            }
            if gap > 0 {
                s.push(char::from(b'0' + gap));
            }
            if rank > 0 {
                s.push('/');
            }
        }
        s
    }

    fn char_at(&self, bit: u64) -> Option<char> {
        if self.empty & bit != 0 {
            return Some('x');
        }
        for (i, roles) in self.need.iter().enumerate() {
            for (j, m) in roles.iter().enumerate() {
                if m & bit != 0 {
                    let c = ROLES[j].char();
                    return Some(if i == 0 { c.to_ascii_uppercase() } else { c });
                }
            }
        }
        None
    }

    /// The files with no pawn of `color`, as letters.
    pub fn no_pawn_files(&self, color: Color) -> String {
        let m = self.no_pawn[usize::from(!color.is_white())];
        (0..8u8)
            .filter(|f| m & (1 << f) != 0)
            .map(|f| char::from(b'a' + f))
            .collect()
    }

    fn matches(&self, pos: &Position) -> bool {
        if pos.occupied_mask() & self.empty != 0 {
            return false;
        }
        for (i, c) in COLORS.iter().enumerate() {
            for (j, r) in ROLES.iter().enumerate() {
                let need = self.need[i][j];
                if need != 0 && pos.mask(*r, *c) & need != need {
                    return false;
                }
            }
            let no = self.no_pawn[i];
            if no != 0 {
                let pawns = pos.mask(Role::Pawn, *c);
                for f in 0..8 {
                    if no & (1 << f) != 0 && pawns & (FILE_A << f) != 0 {
                        return false;
                    }
                }
            }
        }
        true
    }
}

fn squares(mask: u64) -> Vec<Square> {
    (0..64u8)
        .filter(|i| mask & (1 << i) != 0)
        .filter_map(Square::new)
        .collect()
}

fn role_index(r: Role) -> usize {
    ROLES.iter().position(|x| *x == r).unwrap_or(0)
}

/// One move of a move order: this side moved this kind of piece to this square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub color: Color,
    pub role: Role,
    pub to: Square,
}

/// The most moves a move order may hold.
pub const STEPS_MAX: usize = 8;

impl Step {
    /// The step `m` is, played from `pos`.
    pub fn of(pos: &Position, m: Move) -> Step {
        let (role, color) = pos.piece_at(m.from()).unwrap_or((Role::Pawn, pos.turn()));
        Step {
            color,
            role,
            to: m.to(),
        }
    }

    /// `wNf3`, `bd5`: the side (`w`/`b`), the piece (`K Q R B N`, none for a pawn), the square.
    pub fn parse(s: &str) -> Option<Step> {
        let s = s.trim();
        let mut cs = s.chars();
        let color = match cs.next()? {
            'w' => Color::White,
            'b' => Color::Black,
            _ => return None,
        };
        let rest: String = cs.collect();
        let (role, sq) = match rest.len() {
            2 => (Role::Pawn, rest.as_str()),
            3 => {
                let c = rest.chars().next()?;
                if !c.is_ascii_uppercase() || c == 'P' {
                    return None;
                }
                (Role::from_char(c)?, &rest[1..])
            }
            _ => return None,
        };
        Some(Step {
            color,
            role,
            to: sq.parse().ok()?,
        })
    }

    /// A comma-separated list of steps, 1 to [`STEPS_MAX`].
    pub fn parse_list(s: &str) -> Option<Vec<Step>> {
        let steps: Option<Vec<Step>> = s.split(',').map(Step::parse).collect();
        steps.filter(|v| (1..=STEPS_MAX).contains(&v.len()))
    }

    /// A move order as people type it (BOARD_STRUCTURE D-BS.4): moves in SAN, a Black move
    /// marked by a leading `…` or `...` (`…Nd7 …f5`, `Nf3 …d5 c4`), move numbers allowed
    /// (`12.Nf3`, `12...Nd7`), split by spaces or commas. Captures, checks, `!?` and the
    /// promotion piece are ignored, and so is a disambiguating file or rank (`Nbd7`);
    /// `O-O` / `O-O-O` are the king's move. 1 to [`STEPS_MAX`] moves; `Err` holds the first
    /// word that isn't a move.
    pub fn parse_typed(text: &str) -> Result<Vec<Step>, String> {
        let mut steps = Vec::new();
        // "12..." on its own: the move after it is Black's.
        let mut black_next = false;
        for word in text.split(|c: char| c.is_whitespace() || c == ',') {
            if word.is_empty() {
                continue;
            }
            // A move number: digits, then dots; three dots (or …) mean Black.
            let digits = word.trim_start_matches(|c: char| c.is_ascii_digit());
            let numbered = digits.len() < word.len();
            let black = digits.starts_with("...")
                || digits.starts_with('…')
                || std::mem::take(&mut black_next);
            let rest = digits.trim_start_matches(['.', '…']);
            if rest.is_empty() && (numbered || black) {
                black_next = black;
                continue;
            }
            if numbered && digits.len() == rest.len() {
                return Err(word.to_owned());
            }
            let color = if black { Color::Black } else { Color::White };
            let san = rest
                .trim_end_matches(['+', '#', '!', '?'])
                .split('=')
                .next()
                .unwrap_or_default();
            let step = match san {
                "O-O" | "0-0" => Some((Role::King, if black { "g8" } else { "g1" })),
                "O-O-O" | "0-0-0" => Some((Role::King, if black { "c8" } else { "c1" })),
                _ => None,
            };
            let (role, to) = match step {
                Some((r, sq)) => (r, sq.parse().ok()),
                None => {
                    let first = san.chars().next();
                    let role = match first {
                        Some(c) if c.is_ascii_uppercase() && c != 'P' => Role::from_char(c),
                        Some(c) if c.is_ascii_lowercase() => Some(Role::Pawn),
                        _ => None,
                    };
                    let to = san
                        .len()
                        .checked_sub(2)
                        .and_then(|i| san.get(i..))
                        .and_then(|sq| sq.parse().ok());
                    // What's between the piece and the square: a capture or one file or rank.
                    let skip = usize::from(role.is_some_and(|r| r != Role::Pawn));
                    let middle = san.get(skip..san.len().saturating_sub(2)).unwrap_or("x");
                    let fits = middle
                        .chars()
                        .all(|c| c == 'x' || ('a'..='h').contains(&c) || ('1'..='8').contains(&c))
                        && middle.len() <= 3;
                    (
                        role.filter(|_| fits).unwrap_or(Role::King),
                        to.filter(|_| fits && role.is_some()),
                    )
                }
            };
            let Some(to) = to else {
                return Err(word.to_owned());
            };
            steps.push(Step { color, role, to });
        }
        if steps.is_empty() {
            return Err(String::new());
        }
        if steps.len() > STEPS_MAX {
            return Err(text
                .split_whitespace()
                .nth(STEPS_MAX)
                .unwrap_or_default()
                .to_owned());
        }
        Ok(steps)
    }

    fn played(self, pos: &Position, m: Move) -> bool {
        m.to() == self.to && pos.piece_at(m.from()) == Some((self.role, self.color))
    }
}

/// `wNf3`, `bd5`, as [`Step::parse`] reads them.
impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let side = if self.color.is_white() { 'w' } else { 'b' };
        match self.role {
            Role::Pawn => write!(f, "{side}{}", self.to),
            r => write!(f, "{side}{}{}", r.upper_char(), self.to),
        }
    }
}

/// What to look for in a game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Query(Kind);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Kind {
    Like(Sig),
    Pattern(Pattern),
    Moves(Vec<Step>),
}

/// Where a game first matched: after `ply` moves of its main line (0 = its start), the
/// position there, and the move played next (`None` where the line ends).
#[derive(Clone, Debug)]
pub struct Hit {
    pub ply: usize,
    pub position: Position,
    pub next: Option<Move>,
}

impl Query {
    /// Positions like `pos` in the way `like` says.
    pub fn like(like: Like, pos: &Position) -> Query {
        Query(Kind::Like(like.sig(pos)))
    }

    pub fn pattern(p: Pattern) -> Query {
        Query(Kind::Pattern(p))
    }

    /// `steps` must not be empty.
    pub fn moves(steps: Vec<Step>) -> Query {
        Query(Kind::Moves(steps))
    }

    /// The first match in the line `moves` from `start`. A move that isn't legal ends the line
    /// there (stored lines are legal; this only guards against a damaged one).
    pub fn scan(
        &self,
        start: &Position,
        moves: impl IntoIterator<Item = PackedMove>,
    ) -> Option<Hit> {
        let mut pos = start.clone();
        let mut moves = moves.into_iter();
        let mut step = 0;
        let mut ply = 0;
        loop {
            if let Kind::Like(_) | Kind::Pattern(_) = &self.0
                && self.holds(&pos)
            {
                let next = moves.next().and_then(|m| m.to_move(&pos).ok());
                return Some(Hit {
                    ply,
                    position: pos,
                    next,
                });
            }
            let m = moves.next()?.to_move(&pos).ok()?;
            if let Kind::Moves(steps) = &self.0
                && steps[step].played(&pos, m)
            {
                step += 1;
                if step == steps.len() {
                    pos.play_unchecked(m);
                    let next = moves.next().and_then(|n| n.to_move(&pos).ok());
                    return Some(Hit {
                        ply: ply + 1,
                        position: pos,
                        next,
                    });
                }
            }
            pos.play_unchecked(m);
            ply += 1;
        }
    }

    fn holds(&self, pos: &Position) -> bool {
        match &self.0 {
            Kind::Like(sig) => match sig {
                Sig::Pawns(_) => Like::Pawns.sig(pos) == *sig,
                Sig::Files(_) => Like::Files.sig(pos) == *sig,
                Sig::Material(_) => Like::Material.sig(pos) == *sig,
            },
            Kind::Pattern(p) => p.matches(pos),
            Kind::Moves(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {

    /// Typed move orders (D-BS.4), hand-written: Black marked by `…`/`...`, numbers, captures,
    /// checks and disambiguation ignored; castling is the king's move.
    #[test]
    fn typed_move_orders_read_as_people_write_them() {
        let t = |s: &str| {
            Step::parse_typed(s)
                .map(|v| v.iter().map(Step::to_string).collect::<Vec<_>>().join(","))
        };
        assert_eq!(t("…Nd7 …f5"), Ok("bNd7,bf5".into()));
        assert_eq!(t("...Nd7, ...f5"), Ok("bNd7,bf5".into()));
        assert_eq!(t("Nf3 …d5 c4"), Ok("wNf3,bd5,wc4".into()));
        assert_eq!(t("12.Nf3 12...Nbd7 13.exd5+"), Ok("wNf3,bNd7,wd5".into()));
        assert_eq!(t("12. Nf3 12... Nd7"), Ok("wNf3,bNd7".into()));
        assert_eq!(t("… Nd7 f5"), Ok("bNd7,wf5".into()));
        assert_eq!(t("O-O …O-O-O"), Ok("wKg1,bKc8".into()));
        assert_eq!(t("e8=Q# R1e2!?"), Ok("we8,wRe2".into()));
        assert_eq!(t("Nf3 Zz9"), Err("Zz9".into()));
        assert_eq!(t("Nf3 hello"), Err("hello".into()));
        assert_eq!(t("   "), Err(String::new()));
        assert!(
            t("a3 a4 a5 a6 b3 b4 b5 b6 c3").is_err(),
            "nine moves is too many"
        );
    }

    use super::*;
    use crate::replay::replay_san;

    /// The packed main line of `sans` from the usual start.
    fn line(sans: &str) -> Vec<PackedMove> {
        replay_san(sans.split_whitespace())
            .expect("legal")
            .into_iter()
            .map(PackedMove::pack)
            .collect()
    }

    fn at(sans: &str) -> Position {
        let mut p = Position::default();
        for m in replay_san(sans.split_whitespace()).expect("legal") {
            p.play_unchecked(m);
        }
        p
    }

    // A Najdorf with 6.Nd5 (plies: 1 e4, 2 c5, 3 Nf3, 4 d6, 5 d4, 6 cxd4, 7 Nxd4, 8 Nf6,
    // 9 Nc3, 10 a6, 11 Nd5, 12 e6).
    const NAJDORF: &str = "e4 c5 Nf3 d6 d4 cxd4 Nxd4 Nf6 Nc3 a6 Nd5 e6";

    #[test]
    fn same_pawns_ignores_where_the_pieces_are() {
        // Asked from 1.e4 e5 2.Nf3 Nc6: pawns e4 and e5, the rest at home.
        let q = Query::like(Like::Pawns, &at("e4 e5 Nf3 Nc6"));
        // Another game has those pawns from its second ply, knights still at home.
        let hit = q
            .scan(&Position::default(), line("e4 e5 Nc3 Nf6"))
            .expect("match");
        assert_eq!(hit.ply, 2);
        assert_eq!(hit.next.map(|m| m.to_string()), Some("b1c3".to_owned()));
        // 1.d4 d5 never has a pawn on e4.
        assert!(q.scan(&Position::default(), line("d4 d5 c4 e6")).is_none());
    }

    #[test]
    fn same_pawn_files_counts_pawns_per_file() {
        // The Najdorf after 3...cxd4: White has no d-pawn, Black no c-pawn but two d-pawns.
        let q = Query::like(Like::Files, &at("e4 c5 Nf3 d6 d4 cxd4"));
        // The Najdorf itself matches at ply 6 (4.Nxd4 then takes the second d-pawn).
        let hit = q.scan(&Position::default(), line(NAJDORF)).expect("match");
        assert_eq!(hit.ply, 6);
        assert!(
            q.scan(&Position::default(), line("e4 e5 Nf3 Nc6"))
                .is_none()
        );
    }

    #[test]
    fn same_material_after_a_pawn_trade() {
        // After 1.e4 d5 2.exd5 Qxd5: each side has lost one pawn.
        let q = Query::like(Like::Material, &at("e4 d5 exd5 Qxd5"));
        // The Najdorf's 3...cxd4 4.Nxd4 also trades one pawn each: equal at ply 7.
        let hit = q.scan(&Position::default(), line(NAJDORF)).expect("match");
        assert_eq!(hit.ply, 7);
        assert_eq!(hit.next.map(|m| m.to_string()), Some("g8f6".to_owned()));
    }

    #[test]
    fn a_pattern_needs_only_its_own_pieces() {
        // A white knight on d5 and no black c-pawn.
        let p = Pattern::parse("8/8/8/3N4/8/8/8/8", "", "c").expect("pattern");
        let hit = Query::pattern(p.clone())
            .scan(&Position::default(), line(NAJDORF))
            .expect("match");
        assert_eq!(hit.ply, 11);
        assert_eq!(hit.next.map(|m| m.to_string()), Some("e7e6".to_owned()));
        // With the black c-pawn still there, an early Nd5 doesn't match.
        assert!(
            Query::pattern(p)
                .scan(&Position::default(), line("e4 c5 Nc3 a6 Nd5 e6"))
                .is_none()
        );
        // A square that must be empty: d4 is empty only until 3.d4.
        let e = Pattern::parse("8/8/8/8/3x4/8/8/8", "", "").expect("pattern");
        assert_eq!(
            Query::pattern(e)
                .scan(&Position::default(), line(NAJDORF))
                .map(|h| h.ply),
            Some(0)
        );
    }

    #[test]
    fn a_pattern_reads_back_as_written() {
        let p = Pattern::parse("8/8/3p4/3N4/2x5/8/8/8", "", "c").expect("pattern");
        assert_eq!(p.placement(), "8/8/3p4/3N4/2x5/8/8/8");
        assert_eq!(p.no_pawn_files(Color::Black), "c");
        assert_eq!(p.no_pawn_files(Color::White), "");
        assert!(Pattern::parse("", "", "").is_none(), "asks for nothing");
        assert!(
            Pattern::parse("8/8/8/8/8/8/8", "", "").is_none(),
            "seven ranks"
        );
        assert!(
            Pattern::parse("8/8/8/8/8/8/2P5/8", "c", "").is_none(),
            "needs and forbids"
        );
        assert!(Pattern::parse("", "", "i").is_none());
    }

    #[test]
    fn a_pattern_from_its_parts() {
        let sq = |s: &str| s.parse::<Square>().unwrap();
        let p = Pattern::from_parts(
            &[
                (sq("d5"), Role::Knight, Color::White),
                (sq("d6"), Role::Pawn, Color::Black),
            ],
            &[sq("c4")],
            "",
            "c",
        )
        .expect("pattern");
        assert_eq!(p.placement(), "8/8/3p4/3N4/2x5/8/8/8");
        assert_eq!(
            p.pieces(),
            [
                (sq("d5"), Role::Knight, Color::White),
                (sq("d6"), Role::Pawn, Color::Black)
            ]
        );
        assert_eq!(p.empty_squares(), [sq("c4")]);
        assert!(Pattern::from_parts(&[], &[], "", "").is_none());
    }

    #[test]
    fn a_move_order_allows_moves_between() {
        let steps = Step::parse_list("bNf6,wNd5").expect("steps");
        let hit = Query::moves(steps)
            .scan(&Position::default(), line(NAJDORF))
            .expect("match");
        // 4...Nf6 (ply 8), then 6.Nd5 (ply 11): the position after it.
        assert_eq!(hit.ply, 11);
        assert_eq!(hit.next.map(|m| m.to_string()), Some("e7e6".to_owned()));
        // The other order never happens.
        let back = Step::parse_list("wNd5,bNf6").expect("steps");
        assert!(
            Query::moves(back)
                .scan(&Position::default(), line(NAJDORF))
                .is_none()
        );
    }

    #[test]
    fn castling_is_the_kings_move() {
        let steps = Step::parse_list("wKg1").expect("steps");
        let hit = Query::moves(steps)
            .scan(&Position::default(), line("e4 e5 Nf3 Nc6 Bc4 Bc5 O-O Nf6"))
            .expect("match");
        assert_eq!(hit.ply, 7);
    }

    #[test]
    fn steps_read_back_as_written() {
        let s = Step::parse_list("wNf3, bd5,bKg8").expect("steps");
        let back: Vec<String> = s.iter().map(Step::to_string).collect();
        assert_eq!(back, ["wNf3", "bd5", "bKg8"]);
        assert!(Step::parse("wPe4").is_none());
        assert!(Step::parse("xNf3").is_none());
        assert!(Step::parse_list("").is_none());
        assert!(Step::parse_list(&["wd4"; STEPS_MAX + 1].join(",")).is_none());
    }
}
