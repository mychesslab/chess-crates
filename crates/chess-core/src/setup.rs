//! A position being set up by hand (WORKSPACE F1, `session/brief/SETUP_EDITOR.md`): any
//! placement, legal or not, with the side to move, castling rights, en passant and the move
//! number. [`Setup::position`] checks it with the same rules as [`Position::from_fen`].

use crate::board::{Placement, parse_castling, parse_placement, validate};
use crate::{Color, FenError, Position, Role, Square};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Setup {
    board: Placement,
    turn: Color,
    /// `[white, black]` × `[short, long]`.
    castling: [[bool; 2]; 2],
    ep: Option<Square>,
    fullmoves: u32,
}

impl Default for Setup {
    /// The start position.
    fn default() -> Setup {
        Setup::of(&Position::default())
    }
}

impl Setup {
    /// An empty board, White to move.
    pub fn empty() -> Setup {
        Setup {
            board: [None; 64],
            turn: Color::White,
            castling: [[false; 2]; 2],
            ep: None,
            fullmoves: 1,
        }
    }

    /// A legal position, to edit.
    pub fn of(p: &Position) -> Setup {
        let mut board = [None; 64];
        for (i, b) in board.iter_mut().enumerate() {
            *b = p.piece_at(Square::at(i as u8 & 7, i as u8 >> 3));
        }
        Setup {
            board,
            turn: p.turn(),
            castling: p.castling(),
            ep: p.legal_ep_square(),
            fullmoves: p.fullmove(),
        }
    }

    /// Reads a FEN's fields without checking the position (a board with no kings reads), so a
    /// pasted FEN can be put right in the editor. The halfmove clock is read and dropped.
    pub fn from_fen(fen: &str) -> Result<Setup, FenError> {
        let bad = |why: &str| FenError(format!("{fen}: {why}"));
        let mut f = fen.split_ascii_whitespace();
        let board = parse_placement(f.next().ok_or_else(|| bad("empty"))?)
            .ok_or_else(|| bad("bad piece placement"))?;
        let turn = match f.next() {
            None | Some("w") => Color::White,
            Some("b") => Color::Black,
            Some(_) => return Err(bad("bad side to move")),
        };
        let castling =
            parse_castling(f.next().unwrap_or("-")).ok_or_else(|| bad("bad castling field"))?;
        let ep = match f.next().unwrap_or("-") {
            "-" => None,
            s => Some(
                s.parse::<Square>()
                    .map_err(|_| bad("bad en-passant field"))?,
            ),
        };
        if let Some(h) = f.next() {
            h.parse::<u32>().map_err(|_| bad("bad halfmove clock"))?;
        }
        let fullmoves = match f.next() {
            None => 1,
            Some(s) => s
                .parse::<u32>()
                .map_err(|_| bad("bad fullmove number"))?
                .max(1),
        };
        if f.next().is_some() {
            return Err(bad("trailing fields"));
        }
        Ok(Setup {
            board,
            turn,
            castling,
            ep,
            fullmoves,
        })
    }

    /// The FEN as it stands, legal or not (halfmove clock 0).
    pub fn fen(&self) -> String {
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
        s.push_str(if self.turn.is_white() { " w " } else { " b " });
        let mut any = false;
        for (c, side, ch) in [(0, 0, 'K'), (0, 1, 'Q'), (1, 0, 'k'), (1, 1, 'q')] {
            if self.castling[c][side] {
                s.push(ch);
                any = true;
            }
        }
        if !any {
            s.push('-');
        }
        s.push(' ');
        match self.ep {
            Some(e) => s.push_str(&e.to_string()),
            None => s.push('-'),
        }
        s.push_str(&format!(" 0 {}", self.fullmoves));
        s
    }

    /// The position, if it is legal; otherwise the first rule it breaks.
    pub fn position(&self) -> Result<Position, &'static str> {
        validate(&self.board, self.turn, self.castling, self.ep)?;
        Position::from_fen(&self.fen()).map_err(|_| "rejected by the move generator")
    }

    pub fn piece_at(&self, s: Square) -> Option<(Role, Color)> {
        self.board[usize::from(s.index())]
    }

    pub fn turn(&self) -> Color {
        self.turn
    }

    pub fn fullmove(&self) -> u32 {
        self.fullmoves
    }

    /// Whether `color` may castle on that side (`long` = queen's side).
    pub fn castling(&self, color: Color, long: bool) -> bool {
        self.castling[usize::from(!color.is_white())][usize::from(long)]
    }

    pub fn en_passant(&self) -> Option<Square> {
        self.ep
    }

    /// Puts a piece on `s`, or empties it. Rights the new board can't have are dropped.
    pub fn put(&mut self, s: Square, piece: Option<(Role, Color)>) {
        self.board[usize::from(s.index())] = piece;
        self.tidy();
    }

    /// Moves what is on `from` to `to` (over whatever is there).
    pub fn shift(&mut self, from: Square, to: Square) {
        if from != to {
            let p = self.board[usize::from(from.index())].take();
            self.board[usize::from(to.index())] = p;
            self.tidy();
        }
    }

    pub fn set_turn(&mut self, c: Color) {
        self.turn = c;
        self.tidy();
    }

    /// Sets a castling right; one the board can't have ([`Setup::can_castle`]) stays off.
    pub fn set_castling(&mut self, color: Color, long: bool, on: bool) {
        self.castling[usize::from(!color.is_white())][usize::from(long)] =
            on && self.can_castle(color, long);
    }

    /// Sets the en-passant square: one of [`Setup::ep_choices`], or none.
    pub fn set_en_passant(&mut self, ep: Option<Square>) {
        self.ep = ep.filter(|e| self.ep_choices().contains(e));
    }

    pub fn set_fullmove(&mut self, n: u32) {
        self.fullmoves = n.max(1);
    }

    /// The king on its start square and that side's rook in its corner.
    pub fn can_castle(&self, color: Color, long: bool) -> bool {
        let home = if color.is_white() { 0 } else { 7 };
        self.piece_at(Square::at(4, home)) == Some((Role::King, color))
            && self.piece_at(Square::at(if long { 0 } else { 7 }, home))
                == Some((Role::Rook, color))
    }

    /// The en-passant squares worth offering: a pawn of the side not to move that could have
    /// just made a double push past it, and a pawn of the side to move beside it to take.
    pub fn ep_choices(&self) -> Vec<Square> {
        let them = !self.turn;
        let (ep_rank, to_rank, from_rank) = if self.turn.is_white() {
            (5, 4, 6)
        } else {
            (2, 3, 1)
        };
        (0..8)
            .filter(|&f| {
                let at = |file: u8, rank: u8| self.piece_at(Square::at(file, rank));
                at(f, to_rank) == Some((Role::Pawn, them))
                    && at(f, ep_rank).is_none()
                    && at(f, from_rank).is_none()
                    && [f.wrapping_sub(1), f + 1]
                        .into_iter()
                        .any(|g| g < 8 && at(g, to_rank) == Some((Role::Pawn, self.turn)))
            })
            .map(|f| Square::at(f, ep_rank))
            .collect()
    }

    /// The same position with the colours swapped: the board turned upside down, White's
    /// pieces made Black's and the other way round, the other side to move.
    pub fn swap_colours(&mut self) {
        let mut board = [None; 64];
        for (i, p) in self.board.iter().enumerate() {
            let s = Square::at(i as u8 & 7, 7 - (i as u8 >> 3));
            board[usize::from(s.index())] = p.map(|(r, c)| (r, !c));
        }
        self.board = board;
        self.turn = !self.turn;
        self.castling.swap(0, 1);
        self.ep = self.ep.map(|e| Square::at(e.file(), 7 - e.rank()));
        self.tidy();
    }

    /// Drops castling rights and an en-passant square the board no longer allows.
    fn tidy(&mut self) {
        for color in [Color::White, Color::Black] {
            for long in [false, true] {
                if !self.can_castle(color, long) {
                    self.castling[usize::from(!color.is_white())][usize::from(long)] = false;
                }
            }
        }
        if self.ep.is_some_and(|e| !self.ep_choices().contains(&e)) {
            self.ep = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sq(s: &str) -> Square {
        s.parse().unwrap()
    }

    #[test]
    fn start_position_round_trips() {
        let s = Setup::default();
        assert_eq!(
            s.fen(),
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"
        );
        assert_eq!(s.position().unwrap().fen(), Position::default().fen());
    }

    #[test]
    fn an_empty_board_reads_and_says_why() {
        let s = Setup::empty();
        assert_eq!(s.fen(), "8/8/8/8/8/8/8/8 w - - 0 1");
        assert_eq!(
            s.position().unwrap_err(),
            "each side needs exactly one king"
        );
        assert_eq!(Setup::from_fen("8/8/8/8/8/8/8/8 w - - 0 1").unwrap(), s);
    }

    #[test]
    fn moving_a_rook_drops_its_right() {
        let mut s = Setup::default();
        s.shift(sq("h1"), sq("h4"));
        assert!(!s.castling(Color::White, false));
        assert!(s.castling(Color::White, true));
        // Putting it back doesn't give the right back: that is the owner's tick.
        s.shift(sq("h4"), sq("h1"));
        assert!(!s.castling(Color::White, false));
        s.set_castling(Color::White, false, true);
        assert!(s.castling(Color::White, false));
        // Not without the king at home.
        s.put(sq("e1"), None);
        s.set_castling(Color::White, true, true);
        assert!(!s.castling(Color::White, true));
    }

    #[test]
    fn en_passant_only_where_a_pawn_can_take() {
        // White's e5 pawn stands between Black's d5 and f5: either could have just come from
        // two squares back, so d6 and f6 are both offered.
        let mut s = Setup::from_fen("rnbqkbnr/ppp1p1pp/8/3pPp2/8/8/PPPP1PPP/RNBQKBNR w KQkq - 0 3")
            .unwrap();
        assert_eq!(s.ep_choices(), vec![sq("d6"), sq("f6")]);
        s.set_en_passant(Some(sq("f6")));
        assert_eq!(s.en_passant(), Some(sq("f6")));
        assert!(s.position().unwrap().fen().contains(" f6 "));
        // Not a square with no pawn beside.
        s.set_en_passant(Some(sq("a6")));
        assert_eq!(s.en_passant(), None);
        // Taking away the e5 pawn takes the choice away.
        s.set_en_passant(Some(sq("f6")));
        s.put(sq("e5"), None);
        assert_eq!(s.en_passant(), None);
        assert!(s.ep_choices().is_empty());
    }

    #[test]
    fn swapping_colours_mirrors_the_board() {
        let mut s = Setup::from_fen("4k3/8/8/8/8/8/4P3/R3K3 w Q - 0 12").unwrap();
        s.swap_colours();
        assert_eq!(s.fen(), "r3k3/4p3/8/8/8/8/8/4K3 b q - 0 12");
        assert!(s.position().is_ok());
        s.swap_colours();
        assert_eq!(s.fen(), "4k3/8/8/8/8/8/4P3/R3K3 w Q - 0 12");
    }

    #[test]
    fn illegal_positions_say_the_rule() {
        let cases = [
            (
                "4k3/8/8/8/8/8/8/4K2K w - - 0 1",
                "each side needs exactly one king",
            ),
            ("P3k3/8/8/8/8/8/8/4K3 w - - 0 1", "pawn on a back rank"),
            (
                "4k3/4Q3/8/8/8/8/8/4K3 w - - 0 1",
                "the side not to move is in check",
            ),
        ];
        for (fen, why) in cases {
            assert_eq!(
                Setup::from_fen(fen).unwrap().position().unwrap_err(),
                why,
                "{fen}"
            );
        }
    }

    #[test]
    fn a_legal_setup_keeps_its_move_number() {
        let mut s = Setup::from_fen("4k3/8/8/8/8/8/8/4K3 b - - 7 40").unwrap();
        assert_eq!(s.fullmove(), 40);
        s.set_fullmove(0);
        assert_eq!(s.fullmove(), 1);
        s.set_turn(Color::White);
        assert_eq!(s.position().unwrap().fen(), "4k3/8/8/8/8/8/8/4K3 w - - 0 1");
    }

    #[test]
    fn bad_fen_text_is_refused() {
        assert!(Setup::from_fen("nonsense").is_err());
        assert!(Setup::from_fen("8/8/8/8/8/8/8/8 x").is_err());
    }
}
