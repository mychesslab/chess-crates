//! The board and its types: `chess-core`'s own public API (T-039, D-CL.1).
//!
//! No dependency's type appears here, so the move generator underneath can be
//! swapped without touching any consumer. Standard chess only: castling is
//! the king's move (`e1g1`), no variants, no drops.
//!
//! `cozy-chess` (MIT) does legal move generation and making moves, and
//! nothing else. FEN parsing and validation, FEN printing, SAN, UCI and the
//! move counters are ours.

use std::{fmt, hash, str::FromStr};

use cozy_chess as cz;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Color {
    White,
    Black,
}

impl Color {
    pub fn is_white(self) -> bool {
        self == Color::White
    }
}

impl std::ops::Not for Color {
    type Output = Color;

    fn not(self) -> Color {
        match self {
            Color::White => Color::Black,
            Color::Black => Color::White,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    Pawn,
    Knight,
    Bishop,
    Rook,
    Queen,
    King,
}

impl Role {
    /// Lower-case letter as in UCI promotions (`p n b r q k`).
    pub fn char(self) -> char {
        match self {
            Role::Pawn => 'p',
            Role::Knight => 'n',
            Role::Bishop => 'b',
            Role::Rook => 'r',
            Role::Queen => 'q',
            Role::King => 'k',
        }
    }

    /// Upper-case letter as in SAN and white FEN pieces (`P N B R Q K`).
    pub fn upper_char(self) -> char {
        self.char().to_ascii_uppercase()
    }

    pub(crate) fn from_char(c: char) -> Option<Role> {
        Some(match c.to_ascii_lowercase() {
            'p' => Role::Pawn,
            'n' => Role::Knight,
            'b' => Role::Bishop,
            'r' => Role::Rook,
            'q' => Role::Queen,
            'k' => Role::King,
            _ => return None,
        })
    }
}

/// A square, 0 = a1 … 63 = h8.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Square(u8);

impl Square {
    pub fn new(index: u8) -> Option<Square> {
        (index < 64).then_some(Square(index))
    }

    pub fn index(self) -> u8 {
        self.0
    }

    /// 0 = file a … 7 = file h.
    pub fn file(self) -> u8 {
        self.0 & 7
    }

    /// 0 = rank 1 … 7 = rank 8.
    pub fn rank(self) -> u8 {
        self.0 >> 3
    }

    pub(crate) fn at(file: u8, rank: u8) -> Square {
        Square(rank * 8 + file)
    }
}

impl fmt::Display for Square {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}{}",
            char::from(b'a' + self.file()),
            char::from(b'1' + self.rank())
        )
    }
}

impl FromStr for Square {
    type Err = MoveError;

    fn from_str(s: &str) -> Result<Square, MoveError> {
        match s.as_bytes() {
            &[f @ b'a'..=b'h', r @ b'1'..=b'8'] => Ok(Square((r - b'1') * 8 + (f - b'a'))),
            _ => Err(MoveError(format!("bad square {s:?}"))),
        }
    }
}

/// A legal move in the position it came from. Made only by [`Position`]
/// (or [`crate::PackedMove::to_move`]), so it is always standard chess.
/// Equality and hashing use `(from, to, promotion)`.
#[derive(Clone, Copy, Debug)]
pub struct Move {
    from: Square,
    to: Square,
    promotion: Option<Role>,
    /// The engine's move: castling is the king taking its own rook (`e1h1`).
    inner: cz::Move,
}

impl Move {
    pub fn from(self) -> Square {
        self.from
    }

    pub fn to(self) -> Square {
        self.to
    }

    pub fn promotion(self) -> Option<Role> {
        self.promotion
    }

    /// `castle`: the engine move is the king taking its own rook.
    fn of(inner: cz::Move, castle: bool) -> Move {
        let from = sq(inner.from);
        let to = if castle {
            let file = if inner.to > inner.from { 6 } else { 2 };
            Square::at(file, from.rank())
        } else {
            sq(inner.to)
        };
        Move {
            from,
            to,
            promotion: inner.promotion.map(role),
            inner,
        }
    }

    /// Castling (the king's two-square move).
    pub fn is_castle(self) -> bool {
        self.to != sq(self.inner.to)
    }
}

impl PartialEq for Move {
    fn eq(&self, other: &Move) -> bool {
        (self.from, self.to, self.promotion) == (other.from, other.to, other.promotion)
    }
}

impl Eq for Move {}

impl hash::Hash for Move {
    fn hash<H: hash::Hasher>(&self, state: &mut H) {
        (self.from, self.to, self.promotion).hash(state);
    }
}

/// UCI: `e2e4`, `e1g1`, `a7a8q`.
impl fmt::Display for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.from, self.to)?;
        match self.promotion {
            Some(r) => write!(f, "{}", r.char()),
            None => Ok(()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FenError(pub String);

impl fmt::Display for FenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid FEN: {}", self.0)
    }
}

impl std::error::Error for FenError {}

/// A move that doesn't parse, or isn't legal in the position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveError(pub String);

impl fmt::Display for MoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MoveError {}

/// A legal standard-chess position. `Default` is the start position.
#[derive(Clone, Debug)]
pub struct Position {
    board: cz::Board,
    /// Plies since the last capture or pawn move; unbounded (the engine's
    /// own clock stops at 100).
    halfmoves: u32,
    fullmoves: u32,
}

impl Default for Position {
    fn default() -> Position {
        Position {
            board: cz::Board::default(),
            halfmoves: 0,
            fullmoves: 1,
        }
    }
}

/// A board as parsed from FEN, before it is checked.
pub(crate) type Placement = [Option<(Role, Color)>; 64];

impl Position {
    /// A full FEN. Every field after the placement may be left out (they
    /// default to `w - - 0 1`); a fullmove number of 0 is read as 1, and the
    /// castling field may use Shredder-FEN's `HAha`. Rejected: anything but
    /// one king each, pawns on the back ranks, more material than promotions
    /// allow, castling rights
    /// without the king on e1/e8 and the rook in its corner, an en-passant
    /// square no double push could have left, the side not to move in check,
    /// and checks no legal move could have given.
    pub fn from_fen(fen: &str) -> Result<Position, FenError> {
        let bad = |why: &str| FenError(format!("{fen}: {why}"));
        let mut fields = fen.split_ascii_whitespace();
        let placement = parse_placement(fields.next().ok_or_else(|| bad("empty"))?)
            .ok_or_else(|| bad("bad piece placement"))?;
        let turn = match fields.next() {
            None | Some("w") => Color::White,
            Some("b") => Color::Black,
            Some(_) => return Err(bad("bad side to move")),
        };
        let castling = parse_castling(fields.next().unwrap_or("-"))
            .ok_or_else(|| bad("bad castling field"))?;
        let ep = match fields.next().unwrap_or("-") {
            "-" => None,
            s => Some(
                s.parse::<Square>()
                    .map_err(|_| bad("bad en-passant field"))?,
            ),
        };
        let halfmoves = match fields.next() {
            None => 0,
            Some(s) => s.parse().map_err(|_| bad("bad halfmove clock"))?,
        };
        // A fullmove number of 0, seen in the wild, is read as 1.
        let fullmoves = match fields.next() {
            None => 1,
            Some(s) => s
                .parse::<u32>()
                .map_err(|_| bad("bad fullmove number"))?
                .max(1),
        };
        if fields.next().is_some() {
            return Err(bad("trailing fields"));
        }
        validate(&placement, turn, castling, ep).map_err(bad)?;

        let mut b = cz::BoardBuilder::empty();
        for (i, p) in placement.iter().enumerate() {
            b.board[i] = p.map(|(r, c)| (cz_role(r), cz_color(c)));
        }
        b.side_to_move = cz_color(turn);
        for (i, color) in [Color::White, Color::Black].into_iter().enumerate() {
            let [short, long] = castling[i];
            b.castle_rights[cz_color(color) as usize] = cz::CastleRights {
                short: short.then_some(cz::File::H),
                long: long.then_some(cz::File::A),
            };
        }
        b.en_passant = ep.map(cz_sq);
        b.halfmove_clock = 0;
        b.fullmove_number = 1;
        let board = b
            .build()
            .map_err(|e| bad(&format!("rejected by the move generator: {e:?}")))?;
        Ok(Position {
            board,
            halfmoves,
            fullmoves,
        })
    }

    /// Full FEN, en-passant square only when the capture is legal.
    pub fn fen(&self) -> String {
        format!("{} {} {}", self.fen4(), self.halfmoves, self.fullmoves)
    }

    /// Placement, side to move, castling, legal en-passant square.
    pub(crate) fn fen4(&self) -> String {
        let mut s = String::with_capacity(80);
        for rank in (0..8).rev() {
            let mut empty = 0;
            for file in 0..8 {
                match self.piece_at(Square::at(file, rank)) {
                    None => empty += 1,
                    Some((r, c)) => {
                        if empty > 0 {
                            s.push(char::from(b'0' + empty));
                            empty = 0;
                        }
                        s.push(if c.is_white() {
                            r.upper_char()
                        } else {
                            r.char()
                        });
                    }
                }
            }
            if empty > 0 {
                s.push(char::from(b'0' + empty));
            }
            if rank > 0 {
                s.push('/');
            }
        }
        s.push(' ');
        s.push(if self.turn().is_white() { 'w' } else { 'b' });
        s.push(' ');
        let rights = self.castling();
        let letters = [(0, 0, 'K'), (0, 1, 'Q'), (1, 0, 'k'), (1, 1, 'q')];
        let mut any = false;
        for (c, side, ch) in letters {
            if rights[c][side] {
                s.push(ch);
                any = true;
            }
        }
        if !any {
            s.push('-');
        }
        s.push(' ');
        match self.legal_ep_square() {
            Some(sq) => s.push_str(&sq.to_string()),
            None => s.push('-'),
        }
        s
    }

    pub fn turn(&self) -> Color {
        color(self.board.side_to_move())
    }

    /// The piece on `s`, if any.
    pub fn piece_at(&self, s: Square) -> Option<(Role, Color)> {
        let c = cz_sq(s);
        Some((
            role(self.board.piece_on(c)?),
            color(self.board.color_on(c)?),
        ))
    }

    /// The squares holding `role` of `color`: bit n is square n (structure search).
    pub(crate) fn mask(&self, role: Role, color: Color) -> u64 {
        self.board.colored_pieces(cz_color(color), cz_role(role)).0
    }

    /// Every occupied square: bit n is square n.
    pub(crate) fn occupied_mask(&self) -> u64 {
        self.board.occupied().0
    }

    /// `[white, black]` × `[short, long]`: rights as in FEN, whether or not
    /// castling is possible right now.
    pub(crate) fn castling(&self) -> [[bool; 2]; 2] {
        [cz::Color::White, cz::Color::Black].map(|c| {
            let r = self.board.castle_rights(c);
            [r.short.is_some(), r.long.is_some()]
        })
    }

    /// Either side still has a castling right (endgame tables cover only positions without).
    pub fn has_castling_rights(&self) -> bool {
        self.castling().iter().flatten().any(|&r| r)
    }

    /// The en-passant target square, only if a legal capture lands there.
    pub(crate) fn legal_ep_square(&self) -> Option<Square> {
        let file = self.board.en_passant()?;
        let us = self.board.side_to_move();
        let target = cz::Square::new(file, cz::Rank::Sixth.relative_to(us));
        // The target is empty, so a pawn move to it is the capture.
        let pawns = self.board.colored_pieces(us, cz::Piece::Pawn);
        self.board
            .generate_moves_for(pawns, |pm| pm.to.has(target))
            .then_some(sq(target))
    }

    pub fn legal_moves(&self) -> Vec<Move> {
        let ours = self.board.colors(self.board.side_to_move());
        let mut out = Vec::with_capacity(48);
        self.board.generate_moves(|pm| {
            let king = pm.piece == cz::Piece::King;
            out.extend(pm.into_iter().map(|m| Move::of(m, king && ours.has(m.to))));
            false
        });
        out
    }

    /// Plays `m`, which must have come from this position (from
    /// [`Position::legal_moves`] or a parse against it); otherwise the result
    /// is unspecified.
    pub fn play_unchecked(&mut self, m: Move) {
        let us = self.board.side_to_move();
        let pawn = self.board.piece_on(m.inner.from) == Some(cz::Piece::Pawn);
        let capture = self.board.color_on(m.inner.to) == Some(!us);
        self.halfmoves = if pawn || capture {
            0
        } else {
            self.halfmoves.saturating_add(1)
        };
        if us == cz::Color::Black {
            self.fullmoves = self.fullmoves.saturating_add(1);
        }
        self.board.play_unchecked(m.inner);
    }

    /// Passes the move to the other side (a null move, as ChessBase writes in
    /// variations). Refused, returning `false`, when the side to move is in check.
    pub fn play_null(&mut self) -> bool {
        let Some(board) = self.board.null_move() else {
            return false;
        };
        if self.board.side_to_move() == cz::Color::Black {
            self.fullmoves = self.fullmoves.saturating_add(1);
        }
        self.halfmoves = self.halfmoves.saturating_add(1);
        self.board = board;
        true
    }

    /// The fullmove number: 1 at the start, up by one after each black move.
    pub fn fullmove(&self) -> u32 {
        self.fullmoves
    }

    /// The legal move from `from` to `to` (with `promotion`), if there is one.
    /// Castling is the king's two-square move (`e1g1`); the king taking its
    /// own rook (`e1h1`) is accepted too.
    pub fn find_move(
        &self,
        from: Square,
        to: Square,
        promotion: Option<Role>,
    ) -> Result<Move, MoveError> {
        let illegal = || {
            let p = promotion.map_or(String::new(), |r| r.char().to_string());
            MoveError(format!("{from}{to}{p} is not legal here"))
        };
        let us = self.board.side_to_move();
        let king_move = self.board.piece_on(cz_sq(from)) == Some(cz::Piece::King)
            && self.board.color_on(cz_sq(from)) == Some(us);
        let home = if us == cz::Color::White { 0 } else { 7 };
        let mut inner_to = cz_sq(to);
        if king_move
            && from == Square::at(4, home)
            && to.rank() == home
            && from.file().abs_diff(to.file()) == 2
        {
            inner_to = cz_sq(Square::at(if to.file() > 4 { 7 } else { 0 }, home));
        }
        let inner = cz::Move {
            from: cz_sq(from),
            to: inner_to,
            promotion: promotion.map(cz_role),
        };
        if !self.board.is_legal(inner) {
            return Err(illegal());
        }
        let castle = king_move && self.board.colors(us).has(inner.to);
        Ok(Move::of(inner, castle))
    }

    /// A UCI move (`e2e4`, `e1g1`, `a7a8q`), checked for legality.
    pub fn parse_uci(&self, uci: &str) -> Result<Move, MoveError> {
        let bad = || MoveError(format!("bad UCI move {uci:?}"));
        if !(4..=5).contains(&uci.len()) || !uci.is_ascii() {
            return Err(bad());
        }
        let from = uci[0..2].parse()?;
        let to = uci[2..4].parse()?;
        let promotion = match uci.as_bytes().get(4) {
            None => None,
            Some(b'n') => Some(Role::Knight),
            Some(b'b') => Some(Role::Bishop),
            Some(b'r') => Some(Role::Rook),
            Some(b'q') => Some(Role::Queen),
            Some(_) => return Err(bad()),
        };
        self.find_move(from, to, promotion)
    }

    /// A SAN move, with or without `+` / `#` (not checked). Castling is
    /// `O-O` / `O-O-O` (the PGN reader maps `0-0` before it gets here).
    ///
    /// Any of the origin's file and rank may be given, needed or not; the
    /// `x` must be present exactly when the move captures; a promotion needs
    /// the `=` (`e8=Q`; `e8Q` is rejected). The move must be the only legal
    /// one that fits.
    pub fn parse_san(&self, san: &str) -> Result<Move, MoveError> {
        let bad = || MoveError(format!("bad SAN {san:?}"));
        let s = san.trim_end_matches(['+', '#']);
        let side = match s {
            "O-O" => Some(6),
            "O-O-O" => Some(2),
            _ => None,
        };
        if let Some(file) = side {
            return self
                .legal_moves()
                .into_iter()
                .find(|m| m.is_castle() && m.to.file() == file)
                .ok_or_else(|| MoveError(format!("{s} is not legal here")));
        }
        let san = parse_san_text(s).ok_or_else(bad)?;
        // Only the named kind of piece is asked for moves (this runs once per
        // ply in the sanitiser). A king onto its own rook is castling, which
        // SAN writes as `O-O`, so such a square names nothing.
        let us = self.board.side_to_move();
        let target = cz_sq(san.to);
        let mut found = None;
        let mut n = 0;
        if !self.board.colors(us).has(target) {
            let pieces = self.board.colored_pieces(us, cz_role(san.role));
            self.board.generate_moves_for(pieces, |pm| {
                let from = sq(pm.from);
                if !pm.to.has(target)
                    || san.file.is_some_and(|f| f != from.file())
                    || san.rank.is_some_and(|r| r != from.rank())
                {
                    return false;
                }
                for inner in pm {
                    let m = Move::of(inner, false);
                    if m.to == san.to
                        && m.promotion == san.promotion
                        && self.is_capture(m) == san.capture
                    {
                        found = Some(m);
                        n += 1;
                    }
                }
                n > 1
            });
        }
        match (found, n) {
            (Some(m), 1) => Ok(m),
            (Some(_), _) => Err(MoveError(format!("{s} is ambiguous here"))),
            (None, _) => Err(MoveError(format!("{s} is not legal here"))),
        }
    }

    /// SAN with `+` / `#`: the origin's file, rank or both only when another
    /// piece of the same kind could also go there (file first); pawn captures
    /// always name the file.
    pub fn san(&self, m: Move) -> String {
        let mut s = String::with_capacity(8);
        if m.is_castle() {
            s.push_str(if m.to.file() == 6 { "O-O" } else { "O-O-O" });
        } else {
            let r = self.piece_at(m.from).map_or(Role::Pawn, |(r, _)| r);
            let capture = self.is_capture(m);
            if r == Role::Pawn {
                if capture {
                    s.push(char::from(b'a' + m.from.file()));
                }
            } else {
                s.push(r.upper_char());
                let (mut ambiguous, mut same_file, mut same_rank) = (false, false, false);
                for o in self.legal_moves() {
                    if o.from != m.from
                        && o.to == m.to
                        && !o.is_castle()
                        && self.piece_at(o.from).map(|(r, _)| r) == Some(r)
                    {
                        ambiguous = true;
                        same_file |= o.from.file() == m.from.file();
                        same_rank |= o.from.rank() == m.from.rank();
                    }
                }
                if ambiguous && (!same_file || same_rank) {
                    s.push(char::from(b'a' + m.from.file()));
                }
                if same_file {
                    s.push(char::from(b'1' + m.from.rank()));
                }
            }
            if capture {
                s.push('x');
            }
            s.push_str(&m.to.to_string());
            if let Some(p) = m.promotion {
                s.push('=');
                s.push(p.upper_char());
            }
        }
        let mut after = self.clone();
        after.play_unchecked(m);
        if !after.board.checkers().is_empty() {
            s.push(if after.has_legal_move() { '+' } else { '#' });
        }
        s
    }

    fn has_legal_move(&self) -> bool {
        self.board.generate_moves(|_| true)
    }

    /// The side to move is in check with no legal move.
    pub fn is_checkmate(&self) -> bool {
        !self.board.checkers().is_empty() && !self.has_legal_move()
    }

    /// The square of the side to move's king when it is in check.
    pub fn checked_king(&self) -> Option<Square> {
        if self.board.checkers().is_empty() {
            return None;
        }
        Some(sq(self.board.king(self.board.side_to_move())))
    }

    /// A capture, en passant included (a pawn changing file); castling isn't.
    pub fn is_capture(&self, m: Move) -> bool {
        !m.is_castle()
            && (self.board.color_on(m.inner.to).is_some()
                || self.board.piece_on(m.inner.from) == Some(cz::Piece::Pawn)
                    && m.from.file() != m.to.file())
    }

    /// Material by the usual count (pawn 1, knight 3, bishop 3, rook 5, queen 9), White's
    /// minus Black's: +2 when White is the exchange up (game review's "why" facts, F13).
    pub fn material(&self) -> i32 {
        let side = |c: cz::Color| -> i32 {
            [
                Role::Pawn,
                Role::Knight,
                Role::Bishop,
                Role::Rook,
                Role::Queen,
            ]
            .into_iter()
            .map(|r| role_value(r) * self.board.colored_pieces(c, cz_role(r)).len() as i32)
            .sum()
        };
        side(cz::Color::White) - side(cz::Color::Black)
    }

    /// The squares of `by`'s pieces that attack `s`, lowest square first. Attacks, not legal
    /// moves: a pinned piece still attacks, the king counts, and nothing sees through a piece
    /// (no x-rays). `s` may hold anything or nothing.
    pub fn attackers(&self, s: Square, by: Color) -> Vec<Square> {
        let (t, c, b) = (cz_sq(s), cz_color(by), &self.board);
        let occ = b.occupied();
        let ours = |p: cz::Piece| b.colored_pieces(c, p);
        let diag = ours(cz::Piece::Bishop) | ours(cz::Piece::Queen);
        let line = ours(cz::Piece::Rook) | ours(cz::Piece::Queen);
        let all = (cz::get_pawn_attacks(t, !c) & ours(cz::Piece::Pawn))
            | (cz::get_knight_moves(t) & ours(cz::Piece::Knight))
            | (cz::get_bishop_moves(t, occ) & diag)
            | (cz::get_rook_moves(t, occ) & line)
            | (cz::get_king_moves(t) & ours(cz::Piece::King));
        let mut out: Vec<Square> = all.into_iter().map(sq).collect();
        out.sort_by_key(|q| q.index());
        out
    }

    /// `side`'s pieces (not the king) that are loose: attacked by the other side, and either
    /// not defended or attacked by a cheaper piece. A plain board fact (no exchanges worked
    /// out, no x-rays), lowest square first: game review's "left your knight on f6 loose".
    pub fn loose_pieces(&self, side: Color) -> Vec<Square> {
        let value = |q: Square| self.piece_at(q).map_or(0, |(r, _)| role_value(r));
        let mut out = Vec::new();
        for i in 0..64 {
            let q = Square(i);
            let Some((r, c)) = self.piece_at(q) else {
                continue;
            };
            if c != side || r == Role::King {
                continue;
            }
            let att = self.attackers(q, !side);
            if att.is_empty() {
                continue;
            }
            let cheapest = att.iter().map(|&a| value(a)).min().unwrap_or(i32::MAX);
            if self.attackers(q, side).is_empty() || cheapest < role_value(r) {
                out.push(q);
            }
        }
        out
    }

    /// As [`Position::attackers`], with the piece on `removed` taken off the board first: a
    /// defender standing behind an attacking slider (a battery) shows up. Tactic names (F13 G2).
    pub fn attackers_without(&self, s: Square, by: Color, removed: Square) -> Vec<Square> {
        let (t, c, b) = (cz_sq(s), cz_color(by), &self.board);
        let gone = cz::BitBoard::from(cz_sq(removed));
        let occ = b.occupied() & !gone;
        let ours = |p: cz::Piece| b.colored_pieces(c, p) & !gone;
        let diag = ours(cz::Piece::Bishop) | ours(cz::Piece::Queen);
        let line = ours(cz::Piece::Rook) | ours(cz::Piece::Queen);
        let all = (cz::get_pawn_attacks(t, !c) & ours(cz::Piece::Pawn))
            | (cz::get_knight_moves(t) & ours(cz::Piece::Knight))
            | (cz::get_bishop_moves(t, occ) & diag)
            | (cz::get_rook_moves(t, occ) & line)
            | (cz::get_king_moves(t) & ours(cz::Piece::King));
        let mut out: Vec<Square> = all.into_iter().map(sq).collect();
        out.sort_by_key(|q| q.index());
        out
    }

    /// The squares the piece on `from` attacks, lowest first (empty if `from` is empty). Same
    /// rules as [`Position::attackers`]: sliders stop at the first piece; own pieces count.
    pub fn attacks(&self, from: Square) -> Vec<Square> {
        let Some((r, c)) = self.piece_at(from) else {
            return Vec::new();
        };
        let (f, occ) = (cz_sq(from), self.board.occupied());
        let bb = match r {
            Role::Pawn => cz::get_pawn_attacks(f, cz_color(c)),
            Role::Knight => cz::get_knight_moves(f),
            Role::Bishop => cz::get_bishop_moves(f, occ),
            Role::Rook => cz::get_rook_moves(f, occ),
            Role::Queen => cz::get_bishop_moves(f, occ) | cz::get_rook_moves(f, occ),
            Role::King => cz::get_king_moves(f),
        };
        let mut out: Vec<Square> = bb.into_iter().map(sq).collect();
        out.sort_by_key(|q| q.index());
        out
    }

    /// The pieces giving check to the side to move, lowest square first.
    pub fn checkers(&self) -> Vec<Square> {
        let mut out: Vec<Square> = self.board.checkers().into_iter().map(sq).collect();
        out.sort_by_key(|q| q.index());
        out
    }

    /// `side`'s pieces pinned to its own king, each with the piece pinning it: `(pinned,
    /// pinner)`, by the pinned square. A pin is a slider of the other side on a line with the
    /// king and exactly one piece between them, that piece being `side`'s.
    pub fn pins(&self, side: Color) -> Vec<(Square, Square)> {
        let b = &self.board;
        let k = b.king(cz_color(side));
        let them = |p: cz::Piece| b.colored_pieces(cz_color(!side), p);
        let empty = cz::BitBoard::EMPTY;
        let snipers = (cz::get_bishop_moves(k, empty)
            & (them(cz::Piece::Bishop) | them(cz::Piece::Queen)))
            | (cz::get_rook_moves(k, empty) & (them(cz::Piece::Rook) | them(cz::Piece::Queen)));
        let mut out = Vec::new();
        for s in snipers {
            let mid = cz::get_between_rays(s, k) & b.occupied();
            if mid.len() == 1 {
                let p = mid.into_iter().next().expect("one square");
                if b.color_on(p) == Some(cz_color(side)) {
                    out.push((sq(p), sq(s)));
                }
            }
        }
        out.sort_by_key(|(p, _)| p.index());
        out
    }
}

/// Every square of the whole rank, file or diagonal through `a` and `b` (both included), lowest
/// first; empty when they don't share one. A pin's line (tactic names, F13 G2).
pub fn line_through(a: Square, b: Square) -> Vec<Square> {
    let mut out: Vec<Square> = cz::get_line_rays(cz_sq(a), cz_sq(b))
        .into_iter()
        .map(sq)
        .collect();
    out.sort_by_key(|q| q.index());
    out
}

/// The squares strictly between `a` and `b` on a rank, file or diagonal, from `a` towards `b`;
/// empty when they don't share a line (or are neighbours).
pub fn between(a: Square, b: Square) -> Vec<Square> {
    let mut out: Vec<Square> = cz::get_between_rays(cz_sq(a), cz_sq(b))
        .into_iter()
        .map(sq)
        .collect();
    out.sort_by_key(|q| q.index());
    if b.index() < a.index() {
        out.reverse();
    }
    out
}

/// A piece's value in the usual count; the king is never cheaper than anything (100).
pub fn role_value(r: Role) -> i32 {
    match r {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 100,
    }
}

pub(crate) fn parse_placement(s: &str) -> Option<Placement> {
    let mut out = [None; 64];
    let ranks: Vec<&str> = s.split('/').collect();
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
                let r = Role::from_char(c)?;
                if file >= 8 {
                    return None;
                }
                let color = if c.is_ascii_uppercase() {
                    Color::White
                } else {
                    Color::Black
                };
                out[usize::from(Square::at(file, rank).0)] = Some((r, color));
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
    Some(out)
}

/// `[white, black]` × `[short, long]`. `-` or letters from `KQkq`, any order;
/// Shredder-FEN's `HAha` mean the same (other rook files are Chess960).
pub(crate) fn parse_castling(s: &str) -> Option<[[bool; 2]; 2]> {
    let mut out = [[false; 2]; 2];
    if s == "-" {
        return Some(out);
    }
    for c in s.chars() {
        let (i, j) = match c {
            'K' | 'H' => (0, 0),
            'Q' | 'A' => (0, 1),
            'k' | 'h' => (1, 0),
            'q' | 'a' => (1, 1),
            _ => return None,
        };
        out[i][j] = true;
    }
    Some(out)
}

/// The position rules [`Position::from_fen`] lists.
pub(crate) fn validate(
    p: &Placement,
    turn: Color,
    castling: [[bool; 2]; 2],
    ep: Option<Square>,
) -> Result<(), &'static str> {
    let at = |s: Square| p[usize::from(s.0)];
    let squares = || (0..64).map(Square);
    let count = |pred: &dyn Fn(Square, Role, Color) -> bool| {
        squares()
            .filter(|&s| at(s).is_some_and(|(r, c)| pred(s, r, c)))
            .count()
    };
    let mut kings = [None, None];
    for (i, color) in [Color::White, Color::Black].into_iter().enumerate() {
        let ks: Vec<Square> = squares()
            .filter(|&s| at(s) == Some((Role::King, color)))
            .collect();
        if ks.len() != 1 {
            return Err("each side needs exactly one king");
        }
        kings[i] = Some(ks[0]);
        // Every piece beyond the starting set is a promoted pawn.
        let n = |r: Role| count(&|_, rr, cc| rr == r && cc == color);
        let bishops_on = |light: bool| {
            count(&|s, rr, cc| {
                rr == Role::Bishop && cc == color && (s.file() + s.rank()) % 2 == u8::from(light)
            })
        };
        let promoted = n(Role::Queen).saturating_sub(1)
            + n(Role::Rook).saturating_sub(2)
            + n(Role::Knight).saturating_sub(2)
            + bishops_on(true).saturating_sub(1)
            + bishops_on(false).saturating_sub(1);
        if n(Role::Pawn) + promoted > 8 {
            return Err("more material than promotions allow");
        }
    }
    if count(&|s, r, _| r == Role::Pawn && (s.rank() == 0 || s.rank() == 7)) > 0 {
        return Err("pawn on a back rank");
    }
    for (i, color) in [Color::White, Color::Black].into_iter().enumerate() {
        let home = if color.is_white() { 0 } else { 7 };
        let [short, long] = castling[i];
        let king_home = at(Square::at(4, home)) == Some((Role::King, color));
        let rook = |file| at(Square::at(file, home)) == Some((Role::Rook, color));
        if short && !(king_home && rook(7)) || long && !(king_home && rook(0)) {
            return Err("castling rights without king and rook at home");
        }
    }
    let (our_king, their_king) = match turn {
        Color::White => (kings[0].unwrap(), kings[1].unwrap()),
        Color::Black => (kings[1].unwrap(), kings[0].unwrap()),
    };
    let occupied = |s: Square| at(s).is_some();
    if !attackers(p, their_king, turn, &occupied).is_empty() {
        return Err("the side not to move is in check");
    }
    let pushed = match ep {
        None => None,
        Some(e) => {
            let (ep_rank, to_rank, from_rank) = if turn.is_white() {
                (5, 4, 6)
            } else {
                (2, 3, 1)
            };
            let to = Square::at(e.file(), to_rank);
            let from = Square::at(e.file(), from_rank);
            if e.rank() != ep_rank
                || at(to) != Some((Role::Pawn, !turn))
                || occupied(e)
                || occupied(from)
            {
                return Err("en-passant square without a double push");
            }
            Some((from, to))
        }
    };
    let checkers = attackers(p, our_king, !turn, &occupied);
    let steppers = checkers
        .iter()
        .filter(|&&s| matches!(at(s), Some((Role::Pawn | Role::Knight | Role::King, _))))
        .count();
    let impossible = match (checkers.as_slice(), pushed) {
        ([], _) | ([_], None) => false,
        ([a], Some((from, to))) => {
            // The pushed pawn gives check, or uncovered a check by moving.
            let before = |s: Square| s == from || s != to && occupied(s);
            *a != to && !attackers(p, our_king, !turn, &before).is_empty()
        }
        (_, Some(_)) => true,
        ([a, b], None) => aligned(*a, our_king, *b),
        _ => true,
    };
    if impossible || steppers > 1 {
        return Err("a check no legal move could have given");
    }
    Ok(())
}

/// Squares of `by`'s pieces attacking `target`, with occupancy `occupied`
/// (sliders stop at occupied squares; the pieces themselves come from `p`).
fn attackers(
    p: &Placement,
    target: Square,
    by: Color,
    occupied: &dyn Fn(Square) -> bool,
) -> Vec<Square> {
    let at = |f: i8, r: i8| {
        ((0..8).contains(&f) && (0..8).contains(&r)).then(|| Square::at(f as u8, r as u8))
    };
    let (tf, tr) = (target.file() as i8, target.rank() as i8);
    let mut out = Vec::new();
    let mut hit = |s: Square, roles: &[Role]| {
        if let Some((r, c)) = p[usize::from(s.0)]
            && c == by
            && roles.contains(&r)
        {
            out.push(s);
        }
    };
    for (df, dr) in [
        (1, 2),
        (2, 1),
        (2, -1),
        (1, -2),
        (-1, -2),
        (-2, -1),
        (-2, 1),
        (-1, 2),
    ] {
        if let Some(s) = at(tf + df, tr + dr) {
            hit(s, &[Role::Knight]);
        }
    }
    for df in -1..=1 {
        for dr in -1..=1 {
            if (df, dr) == (0, 0) {
                continue;
            }
            if let Some(s) = at(tf + df, tr + dr) {
                hit(s, &[Role::King]);
            }
            let slider = if df == 0 || dr == 0 {
                [Role::Rook, Role::Queen]
            } else {
                [Role::Bishop, Role::Queen]
            };
            let (mut f, mut r) = (tf + df, tr + dr);
            while let Some(s) = at(f, r) {
                if occupied(s) {
                    if p[usize::from(s.0)].is_some() {
                        hit(s, &slider);
                    }
                    break;
                }
                f += df;
                r += dr;
            }
        }
    }
    // A pawn attacks diagonally forward: a white attacker sits a rank below.
    let dr = if by.is_white() { -1 } else { 1 };
    for df in [-1, 1] {
        if let Some(s) = at(tf + df, tr + dr) {
            hit(s, &[Role::Pawn]);
        }
    }
    out
}

/// `b` lies on the line through `a` and `c` (rank, file or diagonal).
fn aligned(a: Square, b: Square, c: Square) -> bool {
    let d = |x: Square, y: Square| {
        (
            i16::from(y.file()) - i16::from(x.file()),
            i16::from(y.rank()) - i16::from(x.rank()),
        )
    };
    let ((x1, y1), (x2, y2)) = (d(a, b), d(a, c));
    (x1 == 0 || y1 == 0 || x1.abs() == y1.abs()) && x1 * y2 == x2 * y1
}

struct SanText {
    role: Role,
    file: Option<u8>,
    rank: Option<u8>,
    capture: bool,
    to: Square,
    promotion: Option<Role>,
}

/// `[NBRQK]? [a-h]? [1-8]? x? <square> (= <piece letter, either case>)?`,
/// nothing else.
fn parse_san_text(s: &str) -> Option<SanText> {
    let b = s.as_bytes();
    let (role, i) = match b.first()? {
        c @ (b'N' | b'B' | b'R' | b'Q' | b'K') => (Role::from_char(char::from(*c))?, 1),
        _ => (Role::Pawn, 0),
    };
    let mut end = b.len();
    let mut promotion = None;
    if let [.., b'=', c] = b {
        promotion = Some(Role::from_char(char::from(*c))?);
        end -= 2;
    }
    if end < i + 2 {
        return None;
    }
    let to: Square = s.get(end - 2..end)?.parse().ok()?;
    let mut mid = &b[i..end - 2];
    let capture = mid.last() == Some(&b'x');
    if capture {
        mid = &mid[..mid.len() - 1];
    }
    let mut file = None;
    let mut rank = None;
    if let Some(&c @ b'a'..=b'h') = mid.first() {
        file = Some(c - b'a');
        mid = &mid[1..];
    }
    if let Some(&c @ b'1'..=b'8') = mid.first() {
        rank = Some(c - b'1');
        mid = &mid[1..];
    }
    mid.is_empty().then_some(SanText {
        role,
        file,
        rank,
        capture,
        to,
        promotion,
    })
}

fn sq(s: cz::Square) -> Square {
    Square(s as u8)
}

fn cz_sq(s: Square) -> cz::Square {
    cz::Square::index(usize::from(s.0))
}

fn color(c: cz::Color) -> Color {
    match c {
        cz::Color::White => Color::White,
        cz::Color::Black => Color::Black,
    }
}

fn cz_color(c: Color) -> cz::Color {
    match c {
        Color::White => cz::Color::White,
        Color::Black => cz::Color::Black,
    }
}

fn role(r: cz::Piece) -> Role {
    match r {
        cz::Piece::Pawn => Role::Pawn,
        cz::Piece::Knight => Role::Knight,
        cz::Piece::Bishop => Role::Bishop,
        cz::Piece::Rook => Role::Rook,
        cz::Piece::Queen => Role::Queen,
        cz::Piece::King => Role::King,
    }
}

fn cz_role(r: Role) -> cz::Piece {
    match r {
        Role::Pawn => cz::Piece::Pawn,
        Role::Knight => cz::Piece::Knight,
        Role::Bishop => cz::Piece::Bishop,
        Role::Rook => cz::Piece::Rook,
        Role::Queen => cz::Piece::Queen,
        Role::King => cz::Piece::King,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(name: &str) -> Square {
        let b = name.as_bytes();
        Square::at(b[0] - b'a', b[1] - b'1')
    }

    #[test]
    fn material_counts() {
        // Worked by hand: equal at the start; 1.e4 d5 2.exd5 is a pawn up for White; a rook
        // against a bishop is the exchange (+2); Black's lone queen is -9.
        let m = |fen: &str| Position::from_fen(fen).unwrap().material();
        assert_eq!(Position::default().material(), 0);
        assert_eq!(
            m("rnbqkbnr/ppp1pppp/8/3P4/8/8/PPPP1PPP/RNBQKBNR b KQkq - 0 2"),
            1
        );
        assert_eq!(m("4k3/b7/8/8/8/8/8/R3K3 w - - 0 1"), 2);
        assert_eq!(m("4k3/8/8/8/3q4/8/8/4K3 w - - 0 1"), -9);
    }

    #[test]
    fn attackers_of_a_square() {
        // d5: the knight on c3 and the rook on d1 (d2-d4 empty) attack it for White; the
        // bishop on c6 for Black. The e8 king is two files away.
        let p = Position::from_fen("4k3/8/2b5/3p4/8/2N5/8/3RK3 w - - 0 1").unwrap();
        assert_eq!(
            p.attackers(at("d5"), Color::White),
            vec![at("d1"), at("c3")]
        );
        assert_eq!(p.attackers(at("d5"), Color::Black), vec![at("c6")]);
        // The rook stops at the first piece: nothing of White's reaches d6 through d5.
        assert_eq!(p.attackers(at("d6"), Color::White), Vec::<Square>::new());
        // A pinned piece still attacks: the e2 knight is pinned by the e8 rook, yet attacks d4.
        let pin = Position::from_fen("4r1k1/8/8/8/3p4/8/4N3/4K3 w - - 0 1").unwrap();
        assert_eq!(pin.attackers(at("d4"), Color::White), vec![at("e2")]);
    }

    #[test]
    fn loose_pieces() {
        // The d5 pawn: defended by the c6 bishop and attacked only by dearer pieces: not loose.
        let held = Position::from_fen("4k3/8/2b5/3p4/8/2N5/8/3RK3 w - - 0 1").unwrap();
        assert_eq!(held.loose_pieces(Color::Black), Vec::<Square>::new());
        // Undefended and attacked by the knight: loose.
        let bare = Position::from_fen("4k3/8/8/3p4/8/2N5/8/4K3 w - - 0 1").unwrap();
        assert_eq!(bare.loose_pieces(Color::Black), vec![at("d5")]);
        // The queen is defended by the e6 pawn but attacked by a knight (3 < 9): loose. The
        // kings are never listed, and White's own knight isn't attacked.
        let queen = Position::from_fen("4k3/8/4p3/3q4/8/2N5/8/4K3 w - - 0 1").unwrap();
        assert_eq!(queen.loose_pieces(Color::Black), vec![at("d5")]);
        assert_eq!(queen.loose_pieces(Color::White), Vec::<Square>::new());
    }

    #[test]
    fn attacks_from_a_square() {
        // The c3 knight, lowest square first: b1 d1 a2 e2 a4 e4 b5 d5 (d1 holds its own rook:
        // still counted).
        let p = Position::from_fen("4k3/8/2b5/3p4/8/2N5/8/3RK3 w - - 0 1").unwrap();
        assert_eq!(
            p.attacks(at("c3")),
            ["b1", "d1", "a2", "e2", "a4", "e4", "b5", "d5"]
                .map(at)
                .to_vec()
        );
        // The d1 rook: a1 b1 c1 to the left, e1 (its own king) to the right, then up the d-file
        // d2 d3 d4 d5 (it stops at the d5 pawn).
        assert_eq!(
            p.attacks(at("d1")),
            ["a1", "b1", "c1", "e1", "d2", "d3", "d4", "d5"]
                .map(at)
                .to_vec()
        );
        // A black pawn attacks downwards: d5 hits c4 and e4.
        assert_eq!(p.attacks(at("d5")), vec![at("c4"), at("e4")]);
        assert_eq!(p.attacks(at("a8")), Vec::<Square>::new());
    }

    #[test]
    fn attackers_without_a_piece() {
        // White's queen d1 behind its rook d2 on the d-file, Black's rook on d8. Without the
        // d2 rook the queen reaches d5; with it, only the rook does.
        let p = Position::from_fen("3rk3/8/8/8/8/8/3R4/3QK3 w - - 0 1").unwrap();
        assert_eq!(p.attackers(at("d5"), Color::White), vec![at("d2")]);
        assert_eq!(
            p.attackers_without(at("d5"), Color::White, at("d2")),
            vec![at("d1")]
        );
        // Taking off a piece of the other side: Black's d8 rook stops counting for Black.
        assert_eq!(
            p.attackers_without(at("d5"), Color::Black, at("d8")),
            Vec::<Square>::new()
        );
    }

    #[test]
    fn checkers_and_pins() {
        // Black to move: the b5 bishop checks the e8 king (c6, d7 empty).
        let chk = Position::from_fen("4k3/8/8/1B6/8/8/8/4K3 b - - 0 1").unwrap();
        assert_eq!(chk.checkers(), vec![at("b5")]);
        // The c6 knight sits between the b5 bishop and the e8 king (d7 empty): pinned. The
        // e-file rook pins the e5 pawn to the e8 king (e6, e7 empty). The h5 bishop doesn't
        // pin the g6 pawn: f7 also stands between.
        let p = Position::from_fen("4k3/5p2/2n3p1/1B2p2B/8/8/8/4RK2 b - - 0 1").unwrap();
        assert_eq!(
            p.pins(Color::Black),
            vec![(at("e5"), at("e1")), (at("c6"), at("b5"))]
        );
        assert_eq!(p.pins(Color::White), Vec::<(Square, Square)>::new());
        // Two pieces between: no pin.
        let two = Position::from_fen("4k3/3p4/2n5/1B6/8/8/8/4K3 b - - 0 1").unwrap();
        assert_eq!(two.pins(Color::Black), Vec::<(Square, Square)>::new());
    }

    #[test]
    fn squares_between() {
        assert_eq!(between(at("a1"), at("d4")), vec![at("b2"), at("c3")]);
        assert_eq!(between(at("d4"), at("a1")), vec![at("c3"), at("b2")]);
        assert_eq!(between(at("e1"), at("e4")), vec![at("e2"), at("e3")]);
        assert_eq!(between(at("a1"), at("b3")), Vec::<Square>::new());
        assert_eq!(between(at("a1"), at("b2")), Vec::<Square>::new());
        // The whole line: the e-file from e1 to e8; the long diagonal; none for a knight's hop.
        assert_eq!(
            line_through(at("e3"), at("e5")),
            ["e1", "e2", "e3", "e4", "e5", "e6", "e7", "e8"]
                .map(at)
                .to_vec()
        );
        assert_eq!(
            line_through(at("c3"), at("b2")),
            ["a1", "b2", "c3", "d4", "e5", "f6", "g7", "h8"]
                .map(at)
                .to_vec()
        );
        assert_eq!(line_through(at("a1"), at("b3")), Vec::<Square>::new());
    }

    #[test]
    fn checkmate() {
        // Fool's mate: 1. f3 e5 2. g4 Qh4#. White is in check with no move.
        let mated =
            Position::from_fen("rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3")
                .unwrap();
        assert!(mated.is_checkmate());
        // In check but with moves (1. e4 f6 2. Qh5+): not mate.
        let check =
            Position::from_fen("rnbqkbnr/ppppp1pp/5p2/7Q/4P3/8/PPPP1PPP/RNB1KBNR b KQkq - 1 2")
                .unwrap();
        assert!(check.checked_king().is_some() && !check.is_checkmate());
        // Stalemate (black king a8, white queen b6, white king c8... black to move): no check.
        let stale = Position::from_fen("k7/8/1Q6/8/8/8/8/2K5 b - - 0 1").unwrap();
        assert!(!stale.is_checkmate() && stale.legal_moves().is_empty());
        assert!(!Position::default().is_checkmate());
    }

    #[test]
    fn board_queries() {
        let p = Position::default();
        assert_eq!(
            p.piece_at("e1".parse().unwrap()),
            Some((Role::King, Color::White))
        );
        assert_eq!(
            p.piece_at("d8".parse().unwrap()),
            Some((Role::Queen, Color::Black))
        );
        assert_eq!(p.piece_at("e4".parse().unwrap()), None);
        assert_eq!(p.checked_king(), None);
        assert!(!p.is_capture(p.parse_san("e4").unwrap()));

        // 1.e4 d5 2.exd5 Qxd5 3.Nc3 Qe5+: White in check, king on e1.
        let c = Position::from_fen("rnb1kbnr/ppp1pppp/8/4q3/8/2N5/PPPP1PPP/R1BQKBNR w KQkq - 2 4")
            .unwrap();
        assert_eq!(c.checked_king(), Some("e1".parse().unwrap()));

        // En passant is a capture though the target square is empty; castling isn't.
        let ep =
            Position::from_fen("rnbqkb1r/ppp1pppp/5n2/3pP3/8/8/PPPP1PPP/RNBQKBNR w KQkq d6 0 3")
                .unwrap();
        assert!(ep.is_capture(ep.parse_san("exd6").unwrap()));
        assert!(ep.is_capture(ep.parse_san("exf6").unwrap()));
        assert!(!ep.is_capture(ep.parse_san("e6").unwrap()));
        let c = Position::from_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1").unwrap();
        assert!(!c.is_capture(c.parse_san("O-O").unwrap()));
        assert!(c.is_capture(c.parse_san("Rxa8+").unwrap()));
    }

    #[test]
    fn squares() {
        assert_eq!("e4".parse::<Square>().unwrap().index(), 28);
        assert_eq!(Square::new(63).unwrap().to_string(), "h8");
        assert!(Square::new(64).is_none());
        assert!("i1".parse::<Square>().is_err());
    }

    #[test]
    fn moves_parse_and_print() {
        let p = Position::default();
        let e4 = p.parse_uci("e2e4").unwrap();
        assert_eq!(p.parse_san("e4").unwrap(), e4);
        assert_eq!(p.san(e4), "e4");
        assert_eq!(e4.to_string(), "e2e4");
        assert!(p.parse_uci("e2e5").is_err());
        assert!(p.parse_san("Ke2").is_err());

        let c = Position::from_fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1").unwrap();
        let oo = c.parse_san("O-O").unwrap();
        assert_eq!(oo.to_string(), "e1g1");
        assert_eq!(c.san(oo), "O-O");
        assert_eq!(c.parse_uci("e1g1").unwrap(), oo);
        assert_eq!(c.parse_uci("e1h1").unwrap(), oo, "king takes own rook");
        assert!(
            c.parse_san("Kg1").is_err(),
            "castling is O-O, not a king move"
        );
    }

    #[test]
    fn san_text_grammar() {
        let p = Position::default();
        assert!(p.parse_san("Ng1f3").is_ok(), "over-disambiguated");
        assert!(p.parse_san("e2e4").is_ok());
        for bad in ["", "x", "Nf", "Nxf3", "Pe4", "e4x", "N@f3", "--", "nf3"] {
            assert!(p.parse_san(bad).is_err(), "{bad:?}");
        }
        let q = Position::from_fen("8/P6k/8/8/8/8/8/K7 w - - 0 1").unwrap();
        assert_eq!(q.parse_san("a8=Q").unwrap().to_string(), "a7a8q");
        assert_eq!(q.parse_san("a8=n").unwrap().to_string(), "a7a8n");
        assert!(q.parse_san("a8N").is_err(), "promotion needs the =");
        assert!(q.parse_san("a8").is_err(), "promotion missing");
        assert!(q.parse_san("a8=K").is_err());
    }

    #[test]
    fn counters_follow_play() {
        let mut p = Position::from_fen("4k3/8/8/8/8/8/4P3/4K2R w K - 120 60").unwrap();
        let m = p.parse_san("Rh2").unwrap();
        p.play_unchecked(m);
        assert_eq!(p.fen(), "4k3/8/8/8/8/8/4P2R/4K3 b - - 121 60");
        let m = p.parse_san("Kd7").unwrap();
        p.play_unchecked(m);
        let m = p.parse_san("e4").unwrap();
        p.play_unchecked(m);
        assert_eq!(p.fen(), "8/3k4/8/8/4P3/8/7R/4K3 b - - 0 61");
    }
}
