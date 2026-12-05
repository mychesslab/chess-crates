//! Editing a game's headers (WORKSPACE F7 "Edit headers"; LIBRARY.md D-LB.16): the rules the
//! library's server and the board share, so an edit means the same thing on both.
//!
//! - `Result` also sets the movetext's closing marker, so the PGN stays one game.
//! - `Date` is kept as PGN writes it (`YYYY.MM.DD`, `?` for unknown parts); `YYYY-MM-DD`,
//!   `YYYY` and `YYYY.MM` are taken too.
//! - `FEN` and `SetUp` can't be edited here: the moves depend on them.

use super::Game;
use crate::Color;
use crate::pgn::Outcome;

/// A header's value, in characters.
pub const HEADER_VALUE_CHARS: usize = 200;
/// Headers the start position lives in.
const START_HEADERS: [&str; 2] = ["FEN", "SetUp"];

/// Why a header edit was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderError {
    /// Not a PGN tag name (a letter, then letters, digits or `_`; up to 40).
    Name,
    /// Over [`HEADER_VALUE_CHARS`] or a control character.
    Value,
    Date,
    Result,
    /// `FEN` or `SetUp`.
    Fixed,
}

/// A header name as PGN allows it.
pub fn header_name_ok(k: &str) -> bool {
    let mut cs = k.chars();
    cs.next().is_some_and(|c| c.is_ascii_alphabetic())
        && cs.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && k.len() <= 40
}

/// A date as PGN writes it, from `YYYY.MM.DD` (any part `?`s), `YYYY-MM-DD`, `YYYY` or
/// `YYYY.MM`; blank is unknown (`????.??.??`). `None` if it isn't a date.
pub fn pgn_date(d: &str) -> Option<String> {
    let d = d.trim().replace('-', ".");
    if d.is_empty() {
        return Some("????.??.??".to_owned());
    }
    let mut parts: Vec<String> = d.split('.').map(str::to_owned).collect();
    if parts.len() > 3 {
        return None;
    }
    while parts.len() < 3 {
        parts.push("??".to_owned());
    }
    let ok = |p: &str, n: usize| {
        p.len() == n && (p.chars().all(|c| c.is_ascii_digit()) || p.chars().all(|c| c == '?'))
    };
    (ok(&parts[0], 4) && ok(&parts[1], 2) && ok(&parts[2], 2)).then(|| parts.join("."))
}

/// Whether `set_header` would take this name and value, without a game (a page that only has
/// the headers checks with this).
pub fn check_header(name: &str, value: Option<&str>) -> Result<(), HeaderError> {
    if !header_name_ok(name) {
        return Err(HeaderError::Name);
    }
    if START_HEADERS.contains(&name) {
        return Err(HeaderError::Fixed);
    }
    let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return Ok(());
    };
    if v.chars().count() > HEADER_VALUE_CHARS || v.chars().any(char::is_control) {
        return Err(HeaderError::Value);
    }
    match name {
        "Date" if pgn_date(v).is_none() => Err(HeaderError::Date),
        "Result" if !matches!(v, "1-0" | "0-1" | "1/2-1/2" | "½-½" | "*") => {
            Err(HeaderError::Result)
        }
        _ => Ok(()),
    }
}

/// The headers of a PGN text, read from its tag lines only (no moves read): for a page that
/// shows or edits them without the move reader. Escapes (`\"`, `\\`) are undone.
pub fn read_tags(pgn: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in pgn.lines().map(str::trim) {
        if line.is_empty() && !out.is_empty() {
            break;
        }
        let Some(inner) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) else {
            continue;
        };
        let Some((name, rest)) = inner.split_once(' ') else {
            continue;
        };
        let Some(quoted) = rest
            .trim()
            .strip_prefix('"')
            .and_then(|r| r.strip_suffix('"'))
        else {
            continue;
        };
        let mut value = String::with_capacity(quoted.len());
        let mut esc = false;
        for c in quoted.chars() {
            if esc || c != '\\' {
                value.push(c);
                esc = false;
            } else {
                esc = true;
            }
        }
        out.push((name.to_owned(), value));
    }
    out
}

/// Sets header `name` to `value`, or removes it (`None` or blank; a roster header then reads
/// as unknown). An existing header keeps its place; repeats of it go.
pub fn set_header(game: &mut Game, name: &str, value: Option<&str>) -> Result<(), HeaderError> {
    check_header(name, value)?;
    let value = value.map(str::trim).filter(|v| !v.is_empty());
    let value = match (name, value) {
        ("Date", Some(d)) => Some(pgn_date(d).ok_or(HeaderError::Date)?),
        ("Result", r) => {
            let outcome = match r.unwrap_or("*") {
                "1-0" => Outcome::Decisive {
                    winner: Color::White,
                },
                "0-1" => Outcome::Decisive {
                    winner: Color::Black,
                },
                "1/2-1/2" | "½-½" => Outcome::Draw,
                "*" => Outcome::Unknown,
                _ => return Err(HeaderError::Result),
            };
            game.result = Some(outcome);
            Some(super::outcome_str(outcome).to_owned())
        }
        (_, v) => v.map(str::to_owned),
    };
    match (game.tags.iter().position(|(n, _)| n == name), value) {
        (Some(i), Some(v)) => {
            game.tags[i].1 = v;
            let mut seen = false;
            game.tags
                .retain(|(n, _)| n != name || !std::mem::replace(&mut seen, true));
        }
        (None, Some(v)) => game.tags.push((name.to_owned(), v)),
        (_, None) => game.tags.retain(|(n, _)| n != name),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{read_pgn, write_game};

    fn game(pgn: &str) -> Game {
        read_pgn(pgn.as_bytes()).games.remove(0).unwrap()
    }

    #[test]
    fn result_sets_the_closing_marker() {
        let mut g = game("[White \"A\"]\n\n1. e4 e5 *\n");
        set_header(&mut g, "Result", Some("1/2-1/2")).unwrap();
        let pgn = write_game(&g);
        assert!(pgn.contains("[Result \"1/2-1/2\"]"), "{pgn}");
        assert!(pgn.trim_end().ends_with("1/2-1/2"), "{pgn}");
        assert_eq!(
            set_header(&mut g, "Result", Some("2-0")),
            Err(HeaderError::Result)
        );
    }

    #[test]
    fn tags_without_the_moves() {
        let t = read_tags("[Event \"A \\\"B\\\" C\"]\n[White \"x\\\\y\"]\n\n1. e4 [%clk 0:01] *\n");
        assert_eq!(
            t,
            [
                ("Event".to_owned(), "A \"B\" C".to_owned()),
                ("White".to_owned(), "x\\y".to_owned())
            ]
        );
        assert_eq!(check_header("Date", Some("2024.05")), Ok(()));
        assert_eq!(check_header("Date", Some("May")), Err(HeaderError::Date));
        assert_eq!(
            check_header("Result", Some("2-0")),
            Err(HeaderError::Result)
        );
        assert_eq!(check_header("SetUp", None), Err(HeaderError::Fixed));
    }

    #[test]
    fn dates() {
        assert_eq!(pgn_date("2024-05-01").as_deref(), Some("2024.05.01"));
        assert_eq!(pgn_date("2024").as_deref(), Some("2024.??.??"));
        assert_eq!(pgn_date("2024.05").as_deref(), Some("2024.05.??"));
        assert_eq!(pgn_date("").as_deref(), Some("????.??.??"));
        assert_eq!(pgn_date("2024.5.1"), None);
        assert_eq!(pgn_date("May 2024"), None);
    }

    #[test]
    fn set_add_remove_and_refuse() {
        let mut g = game("[White \"A\"]\n[Annotator \"X\"]\n[Annotator \"Y\"]\n\n1. e4 *\n");
        set_header(&mut g, "Annotator", Some("Z")).unwrap();
        assert_eq!(g.tags.iter().filter(|(k, _)| k == "Annotator").count(), 1);
        assert_eq!(g.tag("Annotator"), Some("Z"));
        set_header(&mut g, "WhiteElo", Some(" 1850 ")).unwrap();
        assert_eq!(g.tag("WhiteElo"), Some("1850"));
        set_header(&mut g, "Annotator", None).unwrap();
        assert_eq!(g.tag("Annotator"), None);
        assert_eq!(
            set_header(&mut g, "FEN", Some("x")),
            Err(HeaderError::Fixed)
        );
        assert_eq!(set_header(&mut g, "1x", Some("x")), Err(HeaderError::Name));
        assert_eq!(
            set_header(&mut g, "Event", Some("a\u{7}")),
            Err(HeaderError::Value)
        );
        let long = "x".repeat(201);
        assert_eq!(
            set_header(&mut g, "Event", Some(&long)),
            Err(HeaderError::Value)
        );
    }
}
