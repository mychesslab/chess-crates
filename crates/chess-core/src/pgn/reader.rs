//! The PGN game reader: tag pairs, then the movetext's mainline SAN and result
//! (D-T29.2). Variations, comments, NAGs and `%` escape lines are skipped.
//!
//! Its recovery rules are the ones the sanitiser has always read TWIC with
//! (`CHESS_LAYER.md` §2): a token it can't read is skipped here, and the strict
//! token pass in [`super::parse_record`] turns any such skip into a reject.
//! Changing a rule here changes which records are accepted, so the sanitiser
//! digest (`crates/sanitiser/examples/digest.rs`) must stay identical.

use std::borrow::Cow;

use super::{Outcome, san};
use crate::Color;

/// A tag pair as read: name and value bytes, escapes undone, not decoded.
pub(crate) type RawTag = (Vec<u8>, Vec<u8>);

/// One game as read: raw tag pairs (escapes undone, not yet decoded), the
/// mainline SAN (normalised) and the last result token, if any.
pub(crate) struct Game {
    pub tags: Vec<RawTag>,
    pub sans: Vec<String>,
    pub outcome: Option<Outcome>,
}

/// Bytes that end a movetext token.
fn is_token_end(b: u8) -> bool {
    matches!(
        b,
        b' ' | b'\t'
            | b'\n'
            | b'\r'
            | b'{'
            | b'}'
            | b'('
            | b')'
            | b'!'
            | b'?'
            | b'$'
            | b';'
            | b'.'
            | b'*'
    )
}

pub(crate) struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Reader<'a> {
        Reader { data, pos: 0 }
    }

    fn rest(&self) -> &'a [u8] {
        &self.data[self.pos..]
    }

    fn peek(&self) -> Option<u8> {
        self.data.get(self.pos).copied()
    }

    fn bump(&mut self) {
        self.pos += 1;
    }

    fn eat(&mut self, bytes: &[u8]) -> bool {
        let hit = self.rest().starts_with(bytes);
        if hit {
            self.pos += bytes.len();
        }
        hit
    }

    /// `-`, or an en or em dash.
    fn eat_dash(&mut self) -> bool {
        self.eat(b"-") || self.eat("–".as_bytes()) || self.eat("—".as_bytes())
    }

    /// Up to `needle` (left in place), or to the end.
    fn skip_until(&mut self, needle: u8) {
        self.pos = self
            .rest()
            .iter()
            .position(|&b| b == needle)
            .map_or(self.data.len(), |i| self.pos + i);
    }

    /// Past `needle`, or to the end.
    fn skip_until_after(&mut self, needle: u8) {
        self.skip_until(needle);
        self.pos = (self.pos + 1).min(self.data.len());
    }

    /// Up to the next token end, or to the end.
    fn skip_token(&mut self) {
        self.pos = self
            .rest()
            .iter()
            .position(|&b| is_token_end(b))
            .map_or(self.data.len(), |i| self.pos + i);
    }

    /// Whitespace and `%` escape lines (a `%` after any line break).
    fn skip_whitespace(&mut self, mut new_line: bool) {
        while let Some(b) = self.peek() {
            match b {
                b' ' | b'\t' | b'\r' => self.bump(),
                b'\n' => {
                    new_line = true;
                    self.bump();
                }
                b'%' if new_line => {
                    self.bump();
                    self.skip_until_after(b'\n');
                }
                _ => return,
            }
        }
    }

    /// The rest of a tag line after its value: spaces, then `]` or a line break.
    fn skip_ket(&mut self) {
        while let Some(b) = self.peek() {
            match b {
                b' ' | b'\t' | b'\r' => self.bump(),
                b']' => {
                    self.bump();
                    return self.skip_whitespace(false);
                }
                b'\n' => {
                    self.bump();
                    return self.skip_whitespace(true);
                }
                _ => return,
            }
        }
    }

    /// Digits, then any run of `.` and spaces.
    fn skip_move_number(&mut self) {
        let rest = self.rest();
        let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
        let dots = rest[digits..]
            .iter()
            .take_while(|&&b| b == b'.' || b == b' ')
            .count();
        self.pos += digits + dots;
    }

    /// Read one game. `Ok(None)` when only whitespace is left.
    pub fn read_game(&mut self) -> Result<Option<Game>, &'static str> {
        // A byte order mark. Unreachable through `parse_record` (its input
        // starts with `[` or a line break); kept for reading whole files.
        if self.rest().starts_with(b"\xef\xbb\xbf") {
            self.pos += 3;
        }
        self.skip_whitespace(true);
        if self.peek().is_none() {
            return Ok(None);
        }
        let tags = self.read_tags()?;
        let mut game = Game {
            tags,
            sans: Vec::new(),
            outcome: None,
        };
        self.read_movetext(&mut game)?;
        Ok(Some(game))
    }

    fn read_tags(&mut self) -> Result<Vec<RawTag>, &'static str> {
        let mut tags = Vec::new();
        while self.peek() == Some(b'[') {
            self.bump();
            let line = self.rest();
            let left_quote = match line.iter().position(|&b| matches!(b, b'"' | b'\n' | b']')) {
                Some(q) if line[q] == b'"' => q,
                // No value: skip the line.
                Some(eol) => {
                    self.pos += eol + 1;
                    self.skip_ket();
                    continue;
                }
                None => return Err("unterminated tag"),
            };
            // The name is what precedes the quote, less one space.
            let name_end = if left_quote > 0 && line[left_quote - 1] == b' ' {
                left_quote - 1
            } else {
                left_quote
            };
            let start = left_quote + 1;
            let mut right_quote = start;
            // A line break ends the value too (left in place).
            let consumed = loop {
                match line[right_quote..]
                    .iter()
                    .position(|&b| matches!(b, b'\\' | b'"' | b'\n'))
                {
                    Some(d) if line[right_quote + d] == b'"' => {
                        right_quote += d;
                        break right_quote + 1;
                    }
                    Some(d) if line[right_quote + d] == b'\n' => {
                        right_quote += d;
                        break right_quote;
                    }
                    // A backslash escapes the next byte.
                    Some(d) => right_quote = (right_quote + d + 2).min(line.len()),
                    None => return Err("unterminated tag"),
                }
            };
            tags.push((
                line[..name_end].to_vec(),
                unescape(&line[start..right_quote]).into_owned(),
            ));
            self.pos += consumed;
            self.skip_ket();
        }
        Ok(tags)
    }

    fn read_movetext(&mut self, game: &mut Game) -> Result<(), &'static str> {
        while let Some(b) = self.peek() {
            match b {
                b'{' => {
                    self.bump();
                    match self.rest().iter().position(|&b| b == b'}') {
                        Some(i) => self.pos += i + 1,
                        None => return Err("unterminated comment"),
                    }
                }
                b'\n' => {
                    self.bump();
                    match self.peek() {
                        Some(b'%') => {
                            self.bump();
                            self.skip_until(b'\n');
                        }
                        // A tag line or a blank line ends the game.
                        Some(b'[' | b'\n') => break,
                        Some(b'\r') => {
                            self.bump();
                            if self.peek() == Some(b'\n') {
                                break;
                            }
                        }
                        _ => {}
                    }
                }
                b';' => {
                    self.bump();
                    self.skip_until(b'\n');
                }
                b'0' => {
                    self.bump();
                    if self.eat_dash() {
                        if self.eat(b"1") {
                            game.outcome = Some(Outcome::Decisive {
                                winner: Color::Black,
                            });
                        } else if self.eat(b"0") {
                            // Castling written with zeros.
                            let mut san = if self.eat_dash() && self.eat(b"0") {
                                String::from("O-O-O")
                            } else {
                                String::from("O-O")
                            };
                            if let Some(c @ (b'+' | b'#')) = self.peek() {
                                self.bump();
                                san.push(char::from(c));
                            }
                            game.sans.push(san);
                        }
                    }
                }
                b'1' => {
                    self.bump();
                    if self.eat_dash() {
                        if self.eat(b"0") {
                            game.outcome = Some(Outcome::Decisive {
                                winner: Color::White,
                            });
                        }
                    } else if self.eat(b"/2") && self.eat_dash() && self.eat(b"1/2") {
                        game.outcome = Some(Outcome::Draw);
                    } else {
                        self.skip_move_number();
                    }
                }
                b'\xc2' => {
                    // ½-½
                    self.bump();
                    if self.eat(b"\xbd") && self.eat_dash() && self.eat("½".as_bytes()) {
                        game.outcome = Some(Outcome::Draw);
                    }
                }
                b'2'..=b'9' => {
                    self.bump();
                    self.skip_move_number();
                }
                b'(' => {
                    self.bump();
                    self.skip_variation();
                }
                b'*' => {
                    self.bump();
                    game.outcome = Some(Outcome::Unknown);
                }
                b'$' => {
                    // A NAG.
                    self.bump();
                    self.skip_token();
                }
                b'!' | b'?' => {
                    // A glyph: one or two of `!` and `?`.
                    self.bump();
                    if let Some(b'!' | b'?') = self.peek() {
                        self.bump();
                    }
                }
                b' ' | b'\t' | b'\r' | b'.' | b')' => self.bump(),
                _ => match san::prefix(self.rest()) {
                    Some((san, len)) => {
                        self.pos += len;
                        // Glued to more text, it is not a move.
                        if self.peek().is_none_or(is_token_end) {
                            game.sans.push(san);
                        }
                    }
                    None => {
                        self.bump();
                        self.skip_token();
                    }
                },
            }
        }
        Ok(())
    }

    /// A variation after its `(`, nested ones included. Stops before the
    /// closing `)`, or before a tag line or blank line.
    fn skip_variation(&mut self) {
        let mut depth = 0usize;
        while let Some(b) = self.peek() {
            match b {
                b'(' => {
                    self.bump();
                    depth += 1;
                }
                b')' => match depth.checked_sub(1) {
                    Some(d) => {
                        self.bump();
                        depth = d;
                    }
                    None => return,
                },
                b'{' => {
                    self.bump();
                    self.skip_until_after(b'}');
                }
                b';' => {
                    self.bump();
                    self.skip_until(b'\n');
                }
                b'\n' => match self.data.get(self.pos + 1) {
                    Some(b'%') => {
                        self.pos += 2;
                        self.skip_until(b'\n');
                    }
                    Some(b'[' | b'\n') => return,
                    Some(b'\r') if self.data.get(self.pos + 2) == Some(&b'\n') => return,
                    _ => self.bump(),
                },
                _ => self.bump(),
            }
        }
    }
}

/// Tag value escapes: a backslash before `"` or `\` is dropped.
fn unescape(v: &[u8]) -> Cow<'_, [u8]> {
    let mut head = 0;
    let mut out = Vec::new();
    for (i, _) in v.iter().enumerate().filter(|&(_, &b)| b == b'\\') {
        if let Some(b'\\' | b'"') = v.get(i + 1) {
            out.extend_from_slice(&v[head..i]);
            head = i + 1;
        }
    }
    if head == 0 {
        Cow::Borrowed(v)
    } else {
        out.extend_from_slice(&v[head..]);
        Cow::Owned(out)
    }
}
