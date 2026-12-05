//! Reading PGN files into [`Game`]s (WORKSPACE F2).
//!
//! Forgiving at the file level, strict inside a game: records are split by
//! the sanitiser's boundary rule ([`crate::pgn::split_records`]), so a bad
//! game is reported with its line and the rest of the file reads on. Inside a
//! game every token must be understood and every move legal.

use std::borrow::Cow;

use super::{Game, Line, Node, Ply, command, outcome_str};
use crate::pgn::{Outcome, decode_tag, san, split_records};
use crate::{Color, Position};

/// How the file's bytes were decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    /// Not valid UTF-8: each line that isn't valid UTF-8 is read as
    /// Windows-1252 (D-T29.4's table; Latin-1 is a subset), the rest as UTF-8,
    /// as the sanitiser reads each tag (T-091: a TWIC issue mixes the two).
    /// ChessBase and older tools write this.
    Windows1252,
    Utf16Le,
    Utf16Be,
}

/// Size limits inside a file (WORKSPACE F2 "What we accept"). Over a limit,
/// that game is refused and reported.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// One game's text, in bytes.
    pub game: usize,
    /// One comment, in bytes.
    pub comment: usize,
    /// One command that isn't in [`command::KNOWN`], in bytes.
    pub unknown_command: usize,
    /// Variations inside variations.
    pub depth: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            game: 1 << 20,
            comment: 20 * 1024,
            unknown_command: 1024,
            // No real game nests this deep; the cap keeps the reader's and
            // writer's recursion off the end of a small (WebAssembly) stack.
            depth: 100,
        }
    }
}

/// A game that was refused: where, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameError {
    /// 1-based line in the decoded file.
    pub line: usize,
    pub message: String,
}

/// Something worth telling the user about a game that was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Warning {
    /// 0-based index of the game in the file.
    pub game: usize,
    pub line: usize,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct PgnFile {
    pub encoding: Encoding,
    /// Every record of the file, read or refused, in file order.
    pub games: Vec<Result<Game, GameError>>,
    pub warnings: Vec<Warning>,
}

/// [`read_pgn_with`] under the default limits.
pub fn read_pgn(bytes: &[u8]) -> PgnFile {
    read_pgn_with(bytes, &Limits::default())
}

/// Every game of a PGN file. Line ends become LF (normal form rule 1).
pub fn read_pgn_with(bytes: &[u8], limits: &Limits) -> PgnFile {
    let (text, encoding) = decode(bytes);
    let text = text.replace("\r\n", "\n");
    let mut file = PgnFile {
        encoding,
        games: Vec::new(),
        warnings: Vec::new(),
    };
    let base = text.as_ptr() as usize;
    for rec in split_records(text.as_bytes()) {
        let offset = rec.as_ptr() as usize - base;
        let first_line = 1 + text.as_bytes()[..offset]
            .iter()
            .filter(|&&b| b == b'\n')
            .count();
        // Records split at line starts, so each is whole UTF-8.
        let rec = &text[offset..offset + rec.len()];
        let index = file.games.len();
        let mut p = Parser {
            s: rec,
            pos: 0,
            first_line,
            limits,
        };
        let read = if rec.len() > limits.game {
            Err(p.error(0, format!("game is over {} KB", limits.game / 1024)))
        } else {
            p.game()
        };
        file.games.push(read.map(|(game, warnings)| {
            file.warnings
                .extend(warnings.into_iter().map(|(line, message)| Warning {
                    game: index,
                    line,
                    message,
                }));
            game
        }));
    }
    file
}

fn decode(bytes: &[u8]) -> (Cow<'_, str>, Encoding) {
    let utf16 = |rest: &[u8], le: bool| {
        let units = rest.chunks(2).map(|c| {
            let pair = [c[0], c.get(1).copied().unwrap_or(0)];
            if le {
                u16::from_le_bytes(pair)
            } else {
                u16::from_be_bytes(pair)
            }
        });
        char::decode_utf16(units)
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect::<String>()
    };
    if let Some(rest) = bytes.strip_prefix(b"\xff\xfe") {
        return (Cow::Owned(utf16(rest, true)), Encoding::Utf16Le);
    }
    if let Some(rest) = bytes.strip_prefix(b"\xfe\xff") {
        return (Cow::Owned(utf16(rest, false)), Encoding::Utf16Be);
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => (Cow::Borrowed(s), Encoding::Utf8),
        Err(_) => (
            Cow::Owned(
                bytes
                    .split_inclusive(|&b| b == b'\n')
                    .map(decode_tag)
                    .collect(),
            ),
            Encoding::Windows1252,
        ),
    }
}

/// An error at a byte offset in the record.
struct Err0 {
    at: usize,
    message: String,
}

type Res<T> = Result<T, Err0>;

fn err<T>(at: usize, message: impl Into<String>) -> Res<T> {
    Err(Err0 {
        at,
        message: message.into(),
    })
}

enum Tok<'a> {
    Comment(String),
    Open,
    Close,
    Nag(u8),
    Word(&'a str),
}

/// What ended a line.
enum End {
    Close,
    Result(Outcome),
    Eof,
}

struct Parser<'a> {
    s: &'a str,
    pos: usize,
    first_line: usize,
    limits: &'a Limits,
}

/// `!` 1, `?` 2, `!!` 3, `??` 4, `!?` 5, `?!` 6.
fn glyph(g: &str) -> Option<u8> {
    ["!", "?", "!!", "??", "!?", "?!"]
        .iter()
        .position(|&x| x == g)
        .and_then(|i| u8::try_from(i + 1).ok())
}

fn termination(word: &str) -> Option<Outcome> {
    Some(match word {
        "1-0" => Outcome::Decisive {
            winner: Color::White,
        },
        "0-1" => Outcome::Decisive {
            winner: Color::Black,
        },
        "1/2-1/2" | "½-½" => Outcome::Draw,
        "*" => Outcome::Unknown,
        _ => return None,
    })
}

impl<'a> Parser<'a> {
    fn line_of(&self, at: usize) -> usize {
        self.first_line
            + self.s.as_bytes()[..at]
                .iter()
                .filter(|&&b| b == b'\n')
                .count()
    }

    fn error(&self, at: usize, message: String) -> GameError {
        GameError {
            line: self.line_of(at),
            message,
        }
    }

    fn rest(&self) -> &'a str {
        &self.s[self.pos..]
    }

    /// Whitespace and `%` escape lines (a `%` in a line's first column). Every whitespace
    /// character, as a word ends at one: a form feed or a no-break space skipped as a space
    /// (T-091: left unskipped, it was an empty word and the reader never moved on).
    fn skip_space(&mut self) {
        let b = self.s.as_bytes();
        while let Some(c) = self.rest().chars().next() {
            match c {
                '%' if self.pos == 0 || b[self.pos - 1] == b'\n' => {
                    self.pos = self.rest().find('\n').map_or(b.len(), |i| self.pos + i);
                }
                c if c.is_whitespace() => self.pos += c.len_utf8(),
                _ => return,
            }
        }
    }

    fn game(&mut self) -> Result<(Game, Vec<(usize, String)>), GameError> {
        self.game_inner().map_err(|e| self.error(e.at, e.message))
    }

    fn game_inner(&mut self) -> Res<(Game, Vec<(usize, String)>)> {
        let mut game = Game::default();
        self.skip_space();
        while self.rest().starts_with('[') {
            let at = self.pos;
            game.tags
                .push(self.tag().ok_or(()).or_else(|()| err(at, "bad tag line"))?);
            self.skip_space();
        }
        // Standard chess, maybe from a set position: Lichess names that "From Position" (its
        // `FEN` is read below, PGN_NORMAL_FORM "not standard chess").
        if let Some(v) = game.tag("Variant")
            && !matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "standard" | "chess" | "from position" | ""
            )
        {
            return err(0, format!("not standard chess (Variant \"{v}\")"));
        }
        if let Some(fen) = game.tag("FEN") {
            game.start = Position::from_fen(fen.trim()).or_else(|e| err(0, e.0))?;
        }
        let movetext = self.pos;
        let (line, end) = self.line(game.start.clone(), 0)?;
        game.line = line;
        match end {
            End::Result(o) => {
                game.result = Some(o);
                self.skip_space();
                if !self.rest().is_empty() {
                    return err(self.pos, "text after the result");
                }
            }
            End::Eof => {}
            End::Close => unreachable!("depth 0 refuses `)`"),
        }
        let mut warnings = Vec::new();
        if let (Some(o), Some(tag)) = (game.result, game.tag("Result"))
            && tag != outcome_str(o)
        {
            warnings.push((
                self.line_of(movetext),
                format!(
                    "result {} differs from the Result tag \"{tag}\"",
                    outcome_str(o)
                ),
            ));
        }
        Ok((game, warnings))
    }

    /// `[Name "value"]` on one line; `\"` and `\\` are escapes in the value.
    fn tag(&mut self) -> Option<(String, String)> {
        let line_end = self.rest().find('\n').unwrap_or(self.rest().len());
        let line = &self.rest()[1..line_end];
        let (name, rest) = line.split_once('"')?;
        let name = name.trim();
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return None;
        }
        let mut value = String::new();
        let mut chars = rest.char_indices();
        let close = loop {
            match chars.next()? {
                (_, '\\') => value.push(chars.next()?.1),
                (i, '"') => break i,
                (_, c) => value.push(c),
            }
        };
        if rest[close + 1..].trim() != "]" {
            return None;
        }
        self.pos += line_end;
        Some((name.into(), value))
    }

    /// The next movetext token and its offset, or `None` at the end.
    fn token(&mut self) -> Res<Option<(usize, Tok<'a>)>> {
        self.skip_space();
        let at = self.pos;
        let rest = self.rest();
        let Some(c) = rest.chars().next() else {
            return Ok(None);
        };
        let tok = match c {
            '{' => {
                let Some(end) = rest.find('}') else {
                    return err(at, "comment not closed with }");
                };
                self.pos += end + 1;
                Tok::Comment(rest[1..end].into())
            }
            ';' => {
                let end = rest.find('\n').unwrap_or(rest.len());
                self.pos += end;
                Tok::Comment(rest[1..end].into())
            }
            '(' => {
                self.pos += 1;
                Tok::Open
            }
            ')' => {
                self.pos += 1;
                Tok::Close
            }
            '$' => {
                let n = rest[1..].bytes().take_while(u8::is_ascii_digit).count();
                self.pos += 1 + n;
                match rest[1..=n].parse() {
                    Ok(nag) => Tok::Nag(nag),
                    Err(_) => return err(at, format!("bad NAG {}", &rest[..=n])),
                }
            }
            '!' | '?' => {
                let n = rest
                    .bytes()
                    .take_while(|b| matches!(b, b'!' | b'?'))
                    .count();
                self.pos += n;
                match glyph(&rest[..n]) {
                    Some(nag) => Tok::Nag(nag),
                    None => return err(at, format!("bad annotation {}", &rest[..n])),
                }
            }
            '[' => return err(at, "tag inside the movetext"),
            '}' => return err(at, "} with no comment open"),
            _ => {
                let n = rest
                    .find(|c: char| c.is_whitespace() || "{}();$!?".contains(c))
                    .unwrap_or(rest.len());
                if n == 0 {
                    // Never an empty word: the reader must move on (T-091).
                    return err(at, format!("unexpected {c:?}"));
                }
                self.pos += n;
                Tok::Word(&rest[..n])
            }
        };
        Ok(Some((at, tok)))
    }

    fn comment(&self, at: usize, text: &str) -> Res<()> {
        if text.len() > self.limits.comment {
            return err(
                at,
                format!("comment is over {} KB", self.limits.comment / 1024),
            );
        }
        for c in command::commands(text) {
            if !command::KNOWN.contains(&c.name) && c.raw.len() > self.limits.unknown_command {
                return err(
                    at,
                    format!(
                        "[%{}] is over {} bytes",
                        c.name, self.limits.unknown_command
                    ),
                );
            }
        }
        Ok(())
    }

    /// One line from `pos`, up to its `)` (depth > 0) or the result or the
    /// end (depth 0).
    fn line(&mut self, mut pos: Position, depth: usize) -> Res<(Line, End)> {
        let mut line = Line::default();
        let mut pending: Vec<String> = Vec::new();
        // The position before the last node, for its variations.
        let mut before_last: Option<Position> = None;
        // Comments after a variation wait for the next move.
        let mut after_variation = false;
        loop {
            let Some((at, tok)) = self.token()? else {
                if depth > 0 {
                    return err(self.s.len(), "variation not closed with )");
                }
                line.trailing = pending;
                return Ok((line, End::Eof));
            };
            match tok {
                Tok::Comment(text) => {
                    self.comment(at, &text)?;
                    if text.is_empty() {
                        continue;
                    }
                    match line.nodes.last_mut() {
                        Some(node) if !after_variation => node.comments.push(text),
                        _ => pending.push(text),
                    }
                }
                Tok::Nag(nag) => match line.nodes.last_mut() {
                    Some(node) if !after_variation => node.nags.push(nag),
                    _ => return err(at, "annotation with no move before it"),
                },
                Tok::Open => {
                    let Some(start) = before_last.clone() else {
                        return err(at, "variation with no move before it");
                    };
                    if depth + 1 > self.limits.depth {
                        return err(
                            at,
                            format!("variations nested over {} deep", self.limits.depth),
                        );
                    }
                    let (var, _) = self.line(start, depth + 1)?;
                    let node = line.nodes.last_mut().expect("before_last implies a node");
                    node.variations.push(var);
                    after_variation = true;
                }
                Tok::Close => {
                    if depth == 0 {
                        return err(at, ") with no variation open");
                    }
                    line.trailing = pending;
                    return Ok((line, End::Close));
                }
                Tok::Word(word) => {
                    if let Some(o) = termination(word) {
                        if depth > 0 {
                            return err(at, "result inside a variation");
                        }
                        line.trailing = pending;
                        return Ok((line, End::Result(o)));
                    }
                    let Some(ply) = self.ply(at, word, &pos)? else {
                        continue;
                    };
                    let prev = pos.clone();
                    let Some(mut node) = Node::play(&mut pos, ply) else {
                        return err(at, "null move while in check");
                    };
                    node.before = std::mem::take(&mut pending);
                    line.nodes.push(node);
                    before_last = Some(prev);
                    after_variation = false;
                }
            }
        }
    }

    /// A word that is a move (possibly with a move number glued on), or
    /// `None` for a bare move number.
    fn ply(&self, at: usize, word: &str, pos: &Position) -> Res<Option<Ply>> {
        let digits = word.bytes().take_while(u8::is_ascii_digit).count();
        let mut w = word;
        if word[digits..].starts_with('.') || (digits > 0 && digits == word.len()) {
            w = word[digits..].trim_start_matches('.');
        } else if digits == 0 {
            w = word.trim_start_matches('.');
        }
        if w.is_empty() {
            return Ok(None);
        }
        // Castling written with zeros.
        let zeros = w.replace('0', "O");
        let w = if w.starts_with("0-0") {
            zeros.as_str()
        } else {
            w
        };
        let Some(text) = san::full(w.as_bytes()) else {
            return err(at, format!("not a move: {word}"));
        };
        if text == "--" {
            return Ok(Some(Ply::Null));
        }
        match pos.parse_san(&text) {
            Ok(m) => Ok(Some(Ply::Move(m))),
            Err(_) => err(at, format!("{word} is not legal here")),
        }
    }
}
