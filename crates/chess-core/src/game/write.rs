//! Writing [`Game`]s as PGN under the normal form
//! (`session/brief/PGN_NORMAL_FORM.md`; rule numbers below are that page's).

use super::{Game, Line, Ply, outcome_str};
use crate::Position;

/// The seven-tag roster, in its order, with each tag's "unknown" value
/// (rules 4–5, D-PN.2 A). Result's comes from the termination marker.
const ROSTER: [(&str, &str); 7] = [
    ("Event", "?"),
    ("Site", "?"),
    ("Date", "????.??.??"),
    ("Round", "?"),
    ("White", "?"),
    ("Black", "?"),
    ("Result", "*"),
];

/// Movetext lines hold under 80 characters (rule 8).
const WIDTH: usize = 79;

/// Games one after another, a blank line between each (rule 2).
pub fn write_games(games: &[Game]) -> String {
    games.iter().map(write_game).collect::<Vec<_>>().join("\n")
}

/// One game: tags, a blank line, movetext, a line break.
pub fn write_game(game: &Game) -> String {
    let mut out = String::new();
    let marker = game
        .result
        .map(outcome_str)
        .or_else(|| {
            game.tag("Result")
                .filter(|r| ["1-0", "0-1", "1/2-1/2", "*"].contains(r))
        })
        .unwrap_or("*");
    // Rule 4 (D-PN.1 A): the roster first, then every other tag in file order.
    let mut used = vec![false; game.tags.len()];
    for (name, unknown) in ROSTER {
        let i = game.tags.iter().position(|(k, _)| k == name);
        let value = match i {
            Some(i) => {
                used[i] = true;
                game.tags[i].1.as_str()
            }
            None if name == "Result" => marker,
            None => unknown,
        };
        tag(&mut out, name, value);
    }
    for (i, (k, v)) in game.tags.iter().enumerate() {
        if !used[i] {
            tag(&mut out, k, v);
        }
    }
    out.push('\n');

    let mut toks = Toks::default();
    toks.line(&game.line, game.start.clone());
    toks.word(marker.into());
    out.push_str(&wrap(&toks.0));
    out.push('\n');
    out
}

/// Rule 3.
fn tag(out: &mut String, name: &str, value: &str) {
    out.push('[');
    out.push_str(name);
    out.push_str(" \"");
    for c in value.chars() {
        if matches!(c, '\\' | '"') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push_str("\"]\n");
}

/// A movetext token as written; a `;` comment must end its line.
struct Tok {
    text: String,
    ends_line: bool,
}

#[derive(Default)]
struct Toks(Vec<Tok>, Option<String>);

impl Toks {
    fn word(&mut self, mut text: String) {
        if let Some(glue) = self.1.take() {
            text.insert_str(0, &glue);
        }
        self.0.push(Tok {
            text,
            ends_line: false,
        });
    }

    /// Rule 16: `{…}`, or a `;` comment when the text holds `}`. Text with
    /// both `}` and line breaks is written line by line, each part by the
    /// same rule.
    fn comment(&mut self, text: &str) {
        if !text.contains('}') {
            return self.word(format!("{{{text}}}"));
        }
        if text.contains('\n') {
            return text.split('\n').for_each(|part| self.comment(part));
        }
        self.word(format!(";{text}"));
        self.0.last_mut().expect("just pushed").ends_line = true;
    }

    fn comments(&mut self, cs: &[String]) {
        for c in cs {
            self.comment(c);
        }
    }

    /// Rule 12: black's number only at the start of a line or after a
    /// comment or a variation.
    fn line(&mut self, line: &Line, mut pos: Position) {
        let mut interrupted = true;
        for node in &line.nodes {
            if !node.before.is_empty() {
                self.comments(&node.before);
                interrupted = true;
            }
            let n = pos.fullmove();
            // A move number stays on its move's line (rule 8).
            if pos.turn().is_white() {
                self.glue(&format!("{n}. "));
            } else if interrupted {
                self.glue(&format!("{n}... "));
            }
            self.word(node.san.clone());
            for nag in &node.nags {
                self.word(format!("${nag}"));
            }
            interrupted = !node.comments.is_empty();
            self.comments(&node.comments);
            for var in &node.variations {
                self.glue("(");
                self.line(var, pos.clone());
                self.close();
                interrupted = true;
            }
            // The node was read or made against this position, so it plays.
            match node.ply {
                Ply::Move(m) => pos.play_unchecked(m),
                Ply::Null => {
                    pos.play_null();
                }
            }
        }
        self.comments(&line.trailing);
    }

    /// Text the next token starts with.
    fn glue(&mut self, text: &str) {
        self.1.get_or_insert_default().push_str(text);
    }

    /// `)` glued to the last token, unless that is a `;` comment, or the
    /// variation is empty.
    fn close(&mut self) {
        if self.1.take().is_some() {
            self.word("()".into());
            return;
        }
        match self.0.last_mut() {
            Some(t) if !t.ends_line => t.text.push(')'),
            _ => self.word(")".into()),
        }
    }
}

/// Rules 8–9: fill lines to under 80; comments are never split, so a line
/// holding one may be longer, and its own line breaks stay.
fn wrap(toks: &[Tok]) -> String {
    let mut out = String::new();
    let mut col = 0;
    let mut force = false;
    for t in toks {
        let first = t.text.split('\n').next().unwrap_or("").chars().count();
        if col > 0 && (force || col + 1 + first > WIDTH) {
            out.push('\n');
            col = 0;
        } else if col > 0 {
            out.push(' ');
            col += 1;
        }
        out.push_str(&t.text);
        col = match t.text.rsplit_once('\n') {
            Some((_, last)) => last.chars().count(),
            None => col + first,
        };
        force = t.ends_line;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Node, read_pgn};

    #[test]
    fn made_on_the_board() {
        // A game built by the board, not read: an empty variation and a
        // comment holding `}` and a line break.
        let mut game = Game::default();
        let mut pos = Position::default();
        let e4 = pos.parse_san("e4").unwrap();
        let mut node = Node::play(&mut pos, Ply::Move(e4)).unwrap();
        node.comments.push("a } b\nc".into());
        node.variations.push(Line::default());
        game.line.nodes.push(node);
        let text = write_game(&game);
        assert!(text.ends_with("\n\n1. e4 ;a } b\n{c} () *\n"), "{text}");
        // It reads back with the comment as one per line (PGN can't hold
        // both `}` and a line break in one comment), and writes the same.
        let back = read_pgn(text.as_bytes()).games.remove(0).unwrap();
        assert_eq!(back.line.nodes[0].comments, ["a } b", "c"]);
        assert_eq!(back.line.nodes[0].variations, [Line::default()]);
        assert_eq!(write_game(&back), text);
    }
}
