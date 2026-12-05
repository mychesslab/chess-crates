//! PGN reading for the sanitiser (`session/spec/SANITISER.md`, D-T29.1–4).
//!
//! Three steps, each a stored contract:
//! 1. [`split_records`]: our own line-based record boundaries. They fix `n` in
//!    the natural ID `twic:<issue>:<n>` (brief 6.3), so they never depend on a
//!    parser's recovery behaviour (D-T29.1).
//! 2. [`parse_record`]: one record alone, read by our game reader
//!    (`pgn/reader.rs`), cross-checked by a strict token pass so no movetext
//!    token is silently skipped (D-T29.2).
//!    Tag values that aren't UTF-8 are decoded as Windows-1252 (D-T29.4).
//! 3. [`Record::replay`]: the mainline with full legality.
//!
//! Variations and comments are discarded.

mod reader;
pub(crate) mod san;
pub mod write;

use std::borrow::Cow;

use crate::{Color, Move, Position};

/// Record boundaries (D-T29.1). A record starts at a tag line (first
/// non-blank byte `[`) that follows movetext, when it is outside a `{}`
/// comment **or** follows a blank line: an unterminated comment then damages
/// only its own record, not the rest of the file. Lines that are neither tags
/// nor blank are movetext. A trailing run of blank lines is not a record.
/// Returns each record's bytes, in file order.
pub fn split_records(buf: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut pos = 0;
    let mut has_tags = false;
    let mut has_movetext = false;
    let mut depth = 0u32;
    let mut after_blank = false;
    for line in buf.split_inclusive(|&b| b == b'\n') {
        let t = line.trim_ascii();
        if (depth == 0 || after_blank) && t.first() == Some(&b'[') {
            depth = 0;
            if has_movetext {
                out.push(&buf[start..pos]);
                start = pos;
                has_movetext = false;
            }
            has_tags = true;
        } else if !t.is_empty() {
            has_movetext = true;
            for &b in t {
                match b {
                    b'{' => depth += 1,
                    b'}' => depth = depth.saturating_sub(1),
                    // A `;` comment runs to the end of the line.
                    b';' if depth == 0 => break,
                    _ => {}
                }
            }
        }
        after_blank = t.is_empty();
        pos += line.len();
    }
    if has_tags || has_movetext {
        out.push(&buf[start..]);
    }
    out
}

/// The result token of a game's movetext.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// `1-0` or `0-1`.
    Decisive { winner: Color },
    /// `1/2-1/2`.
    Draw,
    /// `*`.
    Unknown,
}

/// One parsed record: tags plus mainline SAN, not yet replayed.
#[derive(Debug, Clone)]
pub struct Record {
    /// Tags in file order.
    pub tags: Vec<(String, String)>,
    /// Mainline SAN, normalised (`O-O` for `0-0`, suffixes as written).
    pub sans: Vec<String>,
    /// `None` when the movetext has no result token.
    pub outcome: Option<Outcome>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The game reader failed (unterminated tag or comment) or the record
    /// held more than one game.
    Reader(String),
    /// A mainline token that is not a move number, NAG, glyph, SAN or the
    /// final result (D-T29.2). Holds the first such token.
    Token(String),
}

impl Record {
    pub fn tag(&self, name: &str) -> Option<&str> {
        self.tags
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Brief 6.2: a `FEN` or `SetUp` tag, or a `Variant` other than standard,
    /// is not standard chess.
    pub fn is_standard(&self) -> bool {
        self.tags.iter().all(|(k, v)| match k.as_str() {
            "FEN" | "SetUp" => false,
            "Variant" => matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "standard" | "chess" | ""
            ),
            _ => true,
        })
    }

    /// Replay the mainline from the start position with full legality.
    pub fn replay(&self) -> Result<Vec<Move>, IllegalMove> {
        let mut pos = Position::default();
        let mut moves = Vec::with_capacity(self.sans.len());
        for (ply, san) in self.sans.iter().enumerate() {
            let m = pos.parse_san(san).map_err(|_| IllegalMove {
                ply,
                san: san.clone(),
            })?;
            pos.play_unchecked(m);
            moves.push(m);
        }
        Ok(moves)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IllegalMove {
    /// 0-based ply of the move that failed.
    pub ply: usize,
    pub san: String,
}

/// Parse one record from [`split_records`]. Blank lines are dropped first, so
/// a blank line inside movetext can't end the game early (issue 966 #3694).
pub fn parse_record(rec: &[u8]) -> Result<Record, ParseError> {
    let mut tags = Vec::new();
    let mut movetext = Vec::new();
    let mut in_movetext = false;
    for line in rec.split(|&b| b == b'\n') {
        let t = line.trim_ascii();
        if t.is_empty() {
            continue;
        }
        if !in_movetext && t[0] == b'[' {
            tags.extend_from_slice(t);
            tags.push(b'\n');
        } else {
            in_movetext = true;
            movetext.extend_from_slice(t);
            movetext.push(b'\n');
        }
    }
    let mut bytes = tags;
    bytes.push(b'\n');
    bytes.extend_from_slice(&movetext);

    let mut reader = reader::Reader::new(&bytes);
    let reader_err = |e: &str| ParseError::Reader(e.into());
    let game = reader
        .read_game()
        .map_err(reader_err)?
        .ok_or_else(|| ParseError::Reader("empty record".into()))?;
    if reader.read_game().map_err(reader_err)?.is_some() {
        return Err(ParseError::Reader("more than one game in record".into()));
    }
    let record = Record {
        tags: game
            .tags
            .iter()
            .map(|(k, v)| (decode_tag(k).into_owned(), decode_tag(v).into_owned()))
            .collect(),
        sans: game.sans,
        outcome: game.outcome,
    };

    let strict = strict_sans(&String::from_utf8_lossy(&movetext))?;
    let theirs = &record.sans;
    if strict != *theirs {
        let i = strict
            .iter()
            .zip(theirs)
            .take_while(|(a, b)| a == b)
            .count();
        let tok = strict.get(i).or(theirs.get(i)).cloned().unwrap_or_default();
        return Err(ParseError::Token(tok));
    }
    Ok(record)
}

/// The strict token pass (D-T29.2): returns the mainline SAN, normalised, or
/// the first token that is none of move number, NAG, glyph, SAN or result.
///
/// The first result-like token (`1-0`, `0-1`, `1/2-1/2`, `*`, or any other
/// token with `-` or `/` that isn't SAN, e.g. `-`, `1-O`, `0-2`, `1/2`) ends
/// the mainline; anything after it is ignored. Moves after a result still fail
/// the cross-check, because the game reader reads them.
fn strict_sans(movetext: &str) -> Result<Vec<String>, ParseError> {
    let mut sans = Vec::new();
    let (mut brace, mut paren) = (0u32, 0u32);
    let mut tok = String::new();
    let mut tokens = Vec::new();
    let mut line_comment = false;
    for ch in movetext.chars() {
        if line_comment {
            line_comment = ch != '\n';
            continue;
        }
        let boundary = match ch {
            '{' => {
                brace += 1;
                true
            }
            '}' if brace > 0 => {
                brace -= 1;
                true
            }
            _ if brace > 0 => continue,
            ';' => {
                line_comment = true;
                true
            }
            '(' => {
                paren += 1;
                true
            }
            ')' if paren > 0 => {
                paren -= 1;
                true
            }
            _ if paren > 0 => continue,
            c if c.is_whitespace() => true,
            c => {
                tok.push(c);
                false
            }
        };
        if boundary && !tok.is_empty() {
            tokens.push(std::mem::take(&mut tok));
        }
    }
    if !tok.is_empty() {
        tokens.push(tok);
    }
    for t in &tokens {
        // A move number, possibly glued to the move ("12.e4", "12...Nf6").
        let rest = t.trim_start_matches(|c: char| c.is_ascii_digit());
        let rest = if rest.len() < t.len() && rest.starts_with('.') || rest.is_empty() {
            rest.trim_start_matches('.')
        } else {
            t.trim_start_matches('.')
        };
        let rest = rest.trim_end_matches(['!', '?']);
        if rest.is_empty() || rest.starts_with('$') {
            continue;
        }
        // Castling written with zeros, as the game reader reads it. Every zero,
        // not each "0-0": `0-0-0` must become `O-O-O`, not `O-O-0` (T-232).
        let castle = rest.replace('0', "O");
        let rest = if rest.starts_with("0-0") {
            castle.as_str()
        } else {
            rest
        };
        match san::full(rest.as_bytes()) {
            Some(san) => sans.push(san),
            None if rest == "*" || rest.contains(['-', '/']) => break,
            None => return Err(ParseError::Token(t.clone())),
        }
    }
    Ok(sans)
}

/// Windows-1252 bytes 0x80–0x9F (WHATWG; the five undefined bytes map to the
/// C1 control of the same value). 0xA0–0xFF equal Latin-1.
const CP1252_80: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// D-T29.4: UTF-8 as-is, otherwise Windows-1252.
pub fn decode_tag(bytes: &[u8]) -> Cow<'_, str> {
    match std::str::from_utf8(bytes) {
        Ok(s) => Cow::Borrowed(s),
        Err(_) => Cow::Owned(
            bytes
                .iter()
                .map(|&b| match b {
                    0x80..=0x9f => CP1252_80[usize::from(b - 0x80)],
                    _ => char::from(b),
                })
                .collect(),
        ),
    }
}

/// A game that passed parse, standard-start and replay.
#[derive(Debug, Clone)]
pub struct PgnGame {
    pub tags: Vec<(String, String)>,
    pub moves: Vec<Move>,
    pub outcome: Option<Outcome>,
}

impl PgnGame {
    pub fn tag(&self, name: &str) -> Option<&str> {
        self.tags
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PgnError {
    Parse(ParseError),
    NoMovetext,
    /// A `FEN` / `SetUp` tag or a `Variant` other than standard.
    NonStandardStart,
    IllegalMove(IllegalMove),
}

/// Every record of a file, each parsed and replayed or rejected, in brief 6.2
/// order. The sanitiser adds its own data rules between these steps; this is
/// for tests and tools that only need the chess rules.
pub fn read_games(buf: &[u8]) -> Vec<Result<PgnGame, PgnError>> {
    split_records(buf)
        .into_iter()
        .map(|rec| {
            let r = parse_record(rec).map_err(PgnError::Parse)?;
            if r.sans.is_empty() {
                return Err(PgnError::NoMovetext);
            }
            if !r.is_standard() {
                return Err(PgnError::NonStandardStart);
            }
            let moves = r.replay().map_err(PgnError::IllegalMove)?;
            Ok(PgnGame {
                tags: r.tags,
                moves,
                outcome: r.outcome,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mainline_and_rejects_setups() {
        let pgn = br#"[Event "A"]
[White "x"]

1. e4 {comment} e5 (1... c5 2. Nf3) 2. Nf3 1-0

[Event "B"]
[SetUp "1"]
[FEN "8/8/8/8/8/8/8/K6k w - - 0 1"]

1. Kb2 *

[Event "C"]

1. e4 e5 2. Ke3 *
"#;
        let games = read_games(&pgn[..]);
        assert_eq!(games.len(), 3);
        let a = games[0].as_ref().unwrap();
        assert_eq!(a.tag("White"), Some("x"));
        assert_eq!(a.moves.len(), 3);
        assert!(a.outcome.is_some());
        assert_eq!(games[1].as_ref().unwrap_err(), &PgnError::NonStandardStart);
        assert!(matches!(
            games[2].as_ref().unwrap_err(),
            PgnError::IllegalMove(IllegalMove { ply: 2, .. })
        ));
    }

    #[test]
    fn split_counts_records_not_parser_games() {
        // A blank line inside movetext (TWIC 966 #3694) is one record.
        let pgn = b"[Event \"A\"]\n\n1. e4 c5 2. f3\n\nNc6 3. d4 0-1\n\n[Event \"B\"]\n\n1/2-1/2\n";
        let recs = split_records(pgn);
        assert_eq!(recs.len(), 2);
        let a = parse_record(recs[0]).unwrap();
        assert_eq!(a.sans.len(), 5);
        assert!(parse_record(recs[1]).unwrap().sans.is_empty());
        // A `[` inside a multi-line comment does not start a record.
        let pgn =
            b"[Event \"A\"]\n\n1. e4 {see\n[Event \"x\"] here} e5 *\n[Event \"B\"]\n\n1. d4 *\n";
        let recs = split_records(pgn);
        assert_eq!(recs.len(), 2);
        assert_eq!(parse_record(recs[0]).unwrap().sans.len(), 2);
        // An unterminated comment ends at a blank line + tag line.
        let pgn = b"[Event \"A\"]\n\n1. e4 {open *\n\n[Event \"B\"]\n\n1. d4 *\n";
        let recs = split_records(pgn);
        assert_eq!(recs.len(), 2);
        assert!(parse_record(recs[0]).is_err());
        assert_eq!(parse_record(recs[1]).unwrap().sans.len(), 1);
        // CRLF, leading and trailing blank lines.
        let pgn = b"\r\n[Event \"A\"]\r\n\r\n1. e4 *\r\n\r\n\r\n";
        assert_eq!(split_records(pgn).len(), 1);
        assert!(split_records(b"\n\n").is_empty());
    }

    #[test]
    fn strict_tokens() {
        let sans = |m: &str| parse_record(format!("[Event \"x\"]\n\n{m}\n").as_bytes());
        // Truncated move (TWIC 1047 #885, 1110 #1434): parse error, not skipped.
        assert_eq!(
            sans("1. e4 e6 2. N Nf6 *").unwrap_err(),
            ParseError::Token("N".into())
        );
        assert_eq!(
            sans("25. Rae1 Nd5 26. N 1/2-1/2")
                .map(|r| r.sans.len())
                .ok(),
            None
        );
        // Malformed results at the end keep the moves (D-T29.2).
        for end in ["-", "1-O", "0-2", "1/2 1/2", "1-0 ff", "(+)-(-)"] {
            let r = sans(&format!("1. e4 e5 2. Nf3 {end}")).unwrap();
            assert_eq!(r.sans.len(), 3, "{end}");
        }
        // Glued move numbers, glyphs, NAGs, nested variations, `;` comments.
        let r =
            sans("1.e4 e5! 2.Nf3?! $1 Nc6 (2... d6 (2... f5) 3. d4) ; note\n3.Bb5 a6 1-0").unwrap();
        let got: Vec<String> = r.sans.iter().map(ToString::to_string).collect();
        assert_eq!(got, ["e4", "e5", "Nf3", "Nc6", "Bb5", "a6"]);
        // Zero castling is castling.
        assert_eq!(
            sans("1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5 4. 0-0 *")
                .unwrap()
                .sans
                .len(),
            7
        );
        // Zero queenside castling is castling, and the moves after it count.
        let r = sans("1. d4 d5 2. Nc3 Nc6 3. Bf4 Bf5 4. Qd2 Qd7 5. 0-0-0 0-0-0+ 6. a3 *").unwrap();
        let got: Vec<String> = r.sans.iter().map(ToString::to_string).collect();
        assert_eq!(&got[8..], ["O-O-O", "O-O-O+", "a3"]);
        // Moves after a result are an error.
        assert!(sans("1. e4 1-0 e5").is_err());
    }

    #[test]
    fn windows_1252_tags() {
        assert_eq!(decode_tag("Lechería".as_bytes()), "Lechería");
        assert_eq!(decode_tag(b"Lecher\xeda VEN"), "Lechería VEN");
        assert_eq!(decode_tag(b"Dj\x9eukin"), "Djžukin");
        let r = parse_record(b"[Site \"Lecher\xeda VEN\"]\n\n1. e4 *\n").unwrap();
        assert_eq!(r.tag("Site"), Some("Lechería VEN"));
    }
}
