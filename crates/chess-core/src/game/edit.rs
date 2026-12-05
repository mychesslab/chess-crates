//! Moving through a [`Game`] and editing it (WORKSPACE F1): a cursor
//! ([`Path`]), playing into the tree (a different move always starts a new
//! variation, never overwrites), promoting a line, making it the main line,
//! deleting from a move, and a move's comment text and drawn shapes.
//!
//! In PGN a variation hangs on the move it replaces: `1. e4 (1. d4) e5` has
//! `1. d4` as a variation of `1. e4`. So the moves that can follow a position
//! are the next move of its line, then the first move of each of that move's
//! variations.

use super::command::{self, Arrow, Highlight};
use super::{Game, Line, Node, Ply};
use crate::{Color, Position};

/// Where the board is: after one move of the tree, or at the start.
///
/// The steps are `[i0, v0, i1, v1, …, ik]`: move `i0` of the main line, its
/// variation `v0`, move `i1` of that variation, and so on, ending on move
/// `ik` of the innermost line. The start is no steps.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Path(Vec<usize>);

impl Path {
    /// The start of the game, before any move.
    pub fn start() -> Path {
        Path(Vec::new())
    }

    /// A path from its steps (`[i0, v0, …, ik]`), or `None` when the count
    /// isn't odd (and not zero for the start).
    pub fn new(steps: Vec<usize>) -> Option<Path> {
        (steps.is_empty() || !steps.len().is_multiple_of(2)).then_some(Path(steps))
    }

    pub fn steps(&self) -> &[usize] {
        &self.0
    }

    pub fn is_start(&self) -> bool {
        self.0.is_empty()
    }

    /// On the main line (no variation on the way).
    pub fn is_main(&self) -> bool {
        self.0.len() <= 1
    }

    /// Moves played from the start to here.
    pub fn plies(&self) -> usize {
        if self.0.is_empty() {
            return 0;
        }
        self.0.iter().step_by(2).sum::<usize>() + 1
    }

    /// The forks on the way (pairs of move and variation), and the index of
    /// the move in the innermost line. `None` at the start.
    fn split(&self) -> Option<(&[usize], usize)> {
        let (&last, forks) = self.0.split_last()?;
        Some((forks, last))
    }

    fn with(forks: &[usize], index: usize) -> Path {
        let mut v = forks.to_vec();
        v.push(index);
        Path(v)
    }
}

/// The position before move `index` of the line reached through `forks`:
/// the previous move of that line, or (at a line's first move) the position
/// before the move it is a variation of.
fn before(forks: &[usize], index: usize) -> Path {
    if index > 0 {
        return Path::with(forks, index - 1);
    }
    match forks {
        [] => Path::start(),
        [outer @ .., i, _] => before(outer, *i),
        [_] => unreachable!("forks come in pairs"),
    }
}

/// The text of a comment with its `[%…]` commands taken out.
pub fn plain_text(comment: &str) -> String {
    let mut out = comment.to_owned();
    for c in command::commands(comment).iter().rev() {
        if let Some(at) = out.rfind(c.raw) {
            out.replace_range(at..at + c.raw.len(), "");
        }
    }
    tidy(&out)
}

/// Runs of spaces left by a removed command closed up; ends trimmed.
fn tidy(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for (i, line) in s.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let mut space = false;
        for ch in line.chars() {
            if ch == ' ' {
                if !space && !out.ends_with('\n') && !out.is_empty() {
                    out.push(' ');
                }
                space = true;
            } else {
                out.push(ch);
                space = false;
            }
        }
        while out.ends_with(' ') {
            out.pop();
        }
    }
    out.trim().to_owned()
}

/// The comments with these commands removed and `text` (if any) in place of
/// their plain text; every other command is kept as written, in its order.
/// `put` is written first (new drawn shapes).
fn rewrite(comments: &[String], drop: &[&str], put: &str, text: Option<&str>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    let mut texts: Vec<String> = Vec::new();
    for c in comments {
        for cmd in command::commands(c) {
            if !drop.contains(&cmd.name) {
                kept.push(cmd.raw.to_owned());
            }
        }
        let p = plain_text(c);
        if !p.is_empty() {
            texts.push(p);
        }
    }
    let mut head: Vec<String> = Vec::new();
    if !put.is_empty() {
        head.push(put.to_owned());
    }
    head.extend(kept);
    let body = match text {
        Some(t) => t.trim().to_owned(),
        None => texts.join("\n"),
    };
    let mut first = head.join(" ");
    if !body.is_empty() {
        if !first.is_empty() {
            first.push(' ');
        }
        first.push_str(&body);
    }
    if first.is_empty() {
        Vec::new()
    } else {
        vec![first]
    }
}

impl Node {
    /// The comments after the move as plain text, `[%…]` commands left out;
    /// several comments one per line.
    pub fn text(&self) -> String {
        self.comments
            .iter()
            .map(|c| plain_text(c))
            .filter(|c| !c.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Replaces the plain text after the move. Every `[%…]` command stays,
    /// byte for byte, ahead of the new text in one comment.
    pub fn set_text(&mut self, text: &str) {
        self.comments = rewrite(&self.comments, &[], "", Some(text));
    }

    /// Replaces the drawn arrows (`%cal`) and coloured squares (`%csl`);
    /// the text and every other command stay.
    pub fn set_shapes(&mut self, arrows: &[Arrow], squares: &[Highlight]) {
        self.comments = rewrite(
            &self.comments,
            &["cal", "csl"],
            &shape_commands(arrows, squares),
            None,
        );
    }
}

/// `[%csl …] [%cal …]` for these shapes; empty for none.
fn shape_commands(arrows: &[Arrow], squares: &[Highlight]) -> String {
    let mut put = Vec::new();
    if !squares.is_empty() {
        let items: Vec<String> = squares
            .iter()
            .map(|h| format!("{}{}", h.color, h.square))
            .collect();
        put.push(format!("[%csl {}]", items.join(",")));
    }
    if !arrows.is_empty() {
        let items: Vec<String> = arrows
            .iter()
            .map(|a| format!("{}{}{}", a.color, a.from, a.to))
            .collect();
        put.push(format!("[%cal {}]", items.join(",")));
    }
    put.join(" ")
}

/// The shapes drawn on the start position. PGN keeps them where ChessBase and Lichess studies
/// do, in the comment before the first move (`{[%cal Ge2e4]} 1. e4`): there is no move of
/// the start's own to hold them. A game with no moves has nowhere to keep them.
impl Game {
    /// `%cal` arrows on the start position.
    pub fn start_arrows(&self) -> Vec<Arrow> {
        self.start_commands("cal")
            .flat_map(|args| command::arrows(&args))
            .collect()
    }

    /// `%csl` coloured squares on the start position.
    pub fn start_highlights(&self) -> Vec<Highlight> {
        self.start_commands("csl")
            .flat_map(|args| command::highlights(&args))
            .collect()
    }

    /// Replaces the start position's arrows and squares; the comment's text and every other
    /// command stay. `false` when the game has no first move to keep them before.
    pub fn set_start_shapes(&mut self, arrows: &[Arrow], squares: &[Highlight]) -> bool {
        let Some(first) = self.line.nodes.first_mut() else {
            return false;
        };
        first.before = rewrite(
            &first.before,
            &["cal", "csl"],
            &shape_commands(arrows, squares),
            None,
        );
        true
    }

    fn start_commands(&self, name: &'static str) -> impl Iterator<Item = String> + '_ {
        self.line
            .nodes
            .first()
            .into_iter()
            .flat_map(|n| n.before.iter())
            .flat_map(move |c| {
                command::commands(c)
                    .into_iter()
                    .filter(|cmd| cmd.name == name)
                    .map(|cmd| cmd.args.to_owned())
                    .collect::<Vec<_>>()
            })
    }
}

impl Game {
    fn line_at(&self, forks: &[usize]) -> Option<&Line> {
        let mut line = &self.line;
        for pair in forks.chunks(2) {
            line = line.nodes.get(pair[0])?.variations.get(pair[1])?;
        }
        Some(line)
    }

    fn line_at_mut(&mut self, forks: &[usize]) -> Option<&mut Line> {
        let mut line = &mut self.line;
        for pair in forks.chunks(2) {
            line = line.nodes.get_mut(pair[0])?.variations.get_mut(pair[1])?;
        }
        Some(line)
    }

    /// Where the game first reaches a position that `is_it` accepts (SEARCH.md part 2: a game
    /// opens at the matching move): the start, else the main line's earliest move, else each
    /// variation in turn (outer lines before the lines inside them). A line is followed up to a
    /// null move, as [`Game::keys`] does. `None` if it never does. The caller says what "the
    /// same position" means: the site compares FEN4s (`Position::fen4`), which is what a
    /// [`crate::PosKey`] is taken from.
    pub fn path_to(&self, is_it: impl Fn(&Position) -> bool) -> Option<Path> {
        fn search(
            line: &Line,
            start: Position,
            forks: &[usize],
            is_it: &dyn Fn(&Position) -> bool,
        ) -> Option<Path> {
            // This line first, then its variations (the line replayed to reach each).
            let mut pos = start.clone();
            for (i, node) in line.nodes.iter().enumerate() {
                match node.ply {
                    Ply::Move(m) => pos.play_unchecked(m),
                    Ply::Null => break,
                }
                if is_it(&pos) {
                    return Some(Path::with(forks, i));
                }
            }
            let mut pos = start;
            for (i, node) in line.nodes.iter().enumerate() {
                for (v, var) in node.variations.iter().enumerate() {
                    let mut f = forks.to_vec();
                    f.extend([i, v]);
                    if let Some(p) = search(var, pos.clone(), &f, is_it) {
                        return Some(p);
                    }
                }
                match node.ply {
                    Ply::Move(m) => pos.play_unchecked(m),
                    Ply::Null => break,
                }
            }
            None
        }
        if is_it(&self.start) {
            return Some(Path::start());
        }
        search(&self.line, self.start.clone(), &[], &is_it)
    }

    /// Whether the path leads to a move of this game.
    pub fn has(&self, p: &Path) -> bool {
        p.is_start() || self.node(p).is_some()
    }

    /// The move the path ends on (`None` at the start).
    pub fn node(&self, p: &Path) -> Option<&Node> {
        let (forks, i) = p.split()?;
        self.line_at(forks)?.nodes.get(i)
    }

    pub fn node_mut(&mut self, p: &Path) -> Option<&mut Node> {
        let (forks, i) = p.split()?;
        self.line_at_mut(forks)?.nodes.get_mut(i)
    }

    /// The position after the path's moves.
    pub fn position(&self, p: &Path) -> Option<Position> {
        let mut pos = self.start.clone();
        let Some((forks, last)) = p.split() else {
            return Some(pos);
        };
        let mut line = &self.line;
        let play = |line: &Line, upto: usize, pos: &mut Position| -> Option<()> {
            for node in line.nodes.get(..upto)? {
                match node.ply {
                    Ply::Move(m) => pos.play_unchecked(m),
                    Ply::Null => {
                        if !pos.play_null() {
                            return None;
                        }
                    }
                }
            }
            Some(())
        };
        for pair in forks.chunks(2) {
            play(line, pair[0], &mut pos)?;
            line = line.nodes.get(pair[0])?.variations.get(pair[1])?;
        }
        play(line, last + 1, &mut pos)?;
        Some(pos)
    }

    /// The move number and side of the move the path ends on (for `12…`).
    pub fn move_number(&self, p: &Path) -> (u32, Color) {
        let plies = p.plies().saturating_sub(1);
        let first = self.start.fullmove();
        let black_first = self.start.turn() == Color::Black;
        let half = plies + usize::from(black_first);
        let number = first as usize + half / 2;
        let side = if half.is_multiple_of(2) {
            Color::White
        } else {
            Color::Black
        };
        (u32::try_from(number).unwrap_or(u32::MAX), side)
    }

    /// The moves that can follow the path's position: the main one first,
    /// then each variation's first move.
    pub fn next(&self, p: &Path) -> Vec<Path> {
        let (forks, next) = match p.split() {
            None => (&[][..], 0),
            Some((forks, i)) => (forks, i + 1),
        };
        let Some(node) = self.line_at(forks).and_then(|l| l.nodes.get(next)) else {
            return Vec::new();
        };
        let mut out = vec![Path::with(forks, next)];
        for v in 0..node.variations.len() {
            let mut steps = forks.to_vec();
            steps.extend([next, v, 0]);
            out.push(Path(steps));
        }
        out
    }

    /// One move back (`None` at the start).
    pub fn back(&self, p: &Path) -> Option<Path> {
        let (forks, i) = p.split()?;
        Some(before(forks, i))
    }

    /// The end of the line from the path, always taking the main move.
    pub fn line_end(&self, p: &Path) -> Path {
        let mut p = p.clone();
        while let Some(n) = self.next(&p).into_iter().next() {
            p = n;
        }
        p
    }

    /// Plays `ply` after the path and returns where that leaves the board.
    /// An existing continuation with that move is followed, never added
    /// twice; otherwise the move goes on the end of the line, or starts a new
    /// variation (never overwriting). `None` when the path isn't in the game
    /// or the move isn't legal there (a null move in check).
    pub fn play(&mut self, p: &Path, ply: Ply) -> Option<Path> {
        if let Some(found) = self
            .next(p)
            .into_iter()
            .find(|n| self.node(n).is_some_and(|n| n.ply == ply))
        {
            return Some(found);
        }
        let mut pos = self.position(p)?;
        let node = Node::play(&mut pos, ply)?;
        let (forks, next) = match p.split() {
            None => (Vec::new(), 0),
            Some((forks, i)) => (forks.to_vec(), i + 1),
        };
        let line = self.line_at_mut(&forks)?;
        if next == line.nodes.len() {
            line.nodes.push(node);
            return Some(Path::with(&forks, next));
        }
        let host = &mut line.nodes[next];
        host.variations.push(Line {
            nodes: vec![node],
            trailing: Vec::new(),
        });
        let mut steps = forks;
        steps.extend([next, host.variations.len() - 1, 0]);
        Some(Path(steps))
    }

    /// Promotes the line the path is on one level: it swaps places with the
    /// line it is a variation of. Returns the path's new place (unchanged on
    /// the main line).
    pub fn promote(&mut self, p: &Path) -> Path {
        let Some((forks, index)) = p.split() else {
            return p.clone();
        };
        let [outer @ .., i, v] = forks else {
            return p.clone();
        };
        let (i, v) = (*i, *v);
        let Some(parent) = self.line_at_mut(outer) else {
            return p.clone();
        };
        let Some(var) = parent.nodes.get_mut(i).map(|n| n.variations.remove(v)) else {
            return p.clone();
        };
        // The old continuation from move i becomes the variation, in v's
        // slot; the other variations of move i move to the new main move.
        let old_tail: Vec<Node> = parent.nodes.split_off(i);
        let old_trailing = std::mem::replace(&mut parent.trailing, var.trailing);
        let mut old = Line {
            nodes: old_tail,
            trailing: old_trailing,
        };
        let mut siblings = std::mem::take(&mut old.nodes[0].variations);
        siblings.insert(v, old);
        let mut new_nodes = var.nodes;
        let own = std::mem::take(&mut new_nodes[0].variations);
        siblings.extend(own);
        new_nodes[0].variations = siblings;
        parent.nodes.extend(new_nodes);
        Path::with(outer, i + index)
    }

    /// Makes the line the path is on the main line, promoting it level by
    /// level. Returns the path's new place.
    pub fn make_main(&mut self, p: &Path) -> Path {
        let mut p = p.clone();
        while !p.is_main() {
            p = self.promote(&p);
        }
        p
    }

    /// Deletes the path's move and everything after it in its line. A line's
    /// first move takes its whole variation with it. A move that has
    /// variations of its own is replaced by the first of them, so no
    /// alternative is lost with it. Returns where the board goes: the
    /// position before the deleted move.
    pub fn delete_from(&mut self, p: &Path) -> Path {
        let Some((forks, index)) = p.split() else {
            return p.clone();
        };
        let back = before(forks, index);
        if index == 0
            && let [outer @ .., i, v] = forks
        {
            if let Some(host) = self.line_at_mut(outer).and_then(|l| l.nodes.get_mut(*i))
                && *v < host.variations.len()
            {
                host.variations.remove(*v);
            }
            return back;
        }
        let Some(line) = self.line_at_mut(forks) else {
            return p.clone();
        };
        if index >= line.nodes.len() {
            return p.clone();
        }
        let mut removed = line.nodes.split_off(index);
        let mut alts = std::mem::take(&mut removed[0].variations);
        if !alts.is_empty() {
            let mut first = alts.remove(0);
            let own = std::mem::take(&mut first.nodes[0].variations);
            alts.extend(own);
            first.nodes[0].variations = alts;
            line.nodes.extend(first.nodes);
            line.trailing = first.trailing;
        }
        back
    }

    /// Moves the line the path is on one place down. On a side line it swaps
    /// with the next variation of the same move (nothing when it's the
    /// last). On the main line the move's first variation takes over from
    /// this move, and the old main line becomes that move's first variation.
    /// Returns the path's new place (unchanged when nothing moved).
    pub fn demote(&mut self, p: &Path) -> Path {
        let Some((forks, index)) = p.split() else {
            return p.clone();
        };
        let [outer @ .., i, v] = forks else {
            if self.node(p).is_none_or(|n| n.variations.is_empty()) {
                return p.clone();
            }
            self.promote(&Path(vec![index, 0, 0]));
            return Path(vec![index, 0, 0]);
        };
        let (i, v) = (*i, *v);
        let Some(host) = self.line_at_mut(outer).and_then(|l| l.nodes.get_mut(i)) else {
            return p.clone();
        };
        if v + 1 >= host.variations.len() {
            return p.clone();
        }
        host.variations.swap(v, v + 1);
        let mut steps = outer.to_vec();
        steps.extend([i, v + 1, index]);
        Path(steps)
    }

    /// Whether [`Game::demote`] would move anything.
    pub fn can_demote(&self, p: &Path) -> bool {
        let Some((forks, _)) = p.split() else {
            return false;
        };
        match forks {
            [] => self.node(p).is_some_and(|n| !n.variations.is_empty()),
            [outer @ .., i, v] => self
                .line_at(outer)
                .and_then(|l| l.nodes.get(*i))
                .is_some_and(|h| v + 1 < h.variations.len()),
            [_] => false,
        }
    }

    /// Deletes the whole side line the path is on, from its first move.
    /// Returns where the board goes: the position the line started from
    /// (unchanged on the main line, which has no variation to delete).
    pub fn delete_variation(&mut self, p: &Path) -> Path {
        match p.split() {
            Some((forks, _)) if !forks.is_empty() => self.delete_from(&Path::with(forks, 0)),
            _ => p.clone(),
        }
    }

    /// The plain text of the comment written before the path's move (empty
    /// at the start, which has no move).
    pub fn text_before(&self, p: &Path) -> String {
        self.node(p)
            .map(|n| {
                n.before
                    .iter()
                    .map(|c| plain_text(c))
                    .filter(|c| !c.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    }

    /// Sets the plain text of the comment before the path's move; its
    /// `[%…]` commands stay. Before a game's first move it is the game's
    /// opening comment, as [`Game::set_text_at`] at the start.
    pub fn set_text_before(&mut self, p: &Path, text: &str) {
        if let Some(n) = self.node_mut(p) {
            n.before = rewrite(&n.before, &[], "", Some(text));
        }
    }

    /// The plain text of the comment at the path: the move's comment, or at
    /// the start the game's opening comment.
    pub fn text_at(&self, p: &Path) -> String {
        if p.is_start() {
            let first = self.line.nodes.first().map(|n| &n.before);
            let cs = first.unwrap_or(&self.line.trailing);
            return cs
                .iter()
                .map(|c| plain_text(c))
                .filter(|c| !c.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
        }
        self.node(p).map(Node::text).unwrap_or_default()
    }

    /// Sets the plain text of the comment at the path (see [`Game::text_at`]).
    pub fn set_text_at(&mut self, p: &Path, text: &str) {
        if p.is_start() {
            let cs = match self.line.nodes.first_mut() {
                Some(n) => &mut n.before,
                None => &mut self.line.trailing,
            };
            *cs = rewrite(cs, &[], "", Some(text));
        } else if let Some(n) = self.node_mut(p) {
            n.set_text(text);
        }
    }

    /// The moves from the start to the path, then on along its main moves,
    /// as a game of one line with the same tags and start (for "copy line").
    pub fn line_through(&self, p: &Path) -> Game {
        let end = self.line_end(p);
        let mut nodes = Vec::new();
        let mut cur = end;
        while let Some(n) = self.node(&cur) {
            let mut n = n.clone();
            n.variations.clear();
            nodes.push(n);
            cur = self.back(&cur).unwrap_or_default();
        }
        nodes.reverse();
        Game {
            tags: self.tags.clone(),
            start: self.start.clone(),
            line: Line {
                nodes,
                trailing: Vec::new(),
            },
            result: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{read_pgn, write_game};

    fn game(movetext: &str) -> Game {
        let f = read_pgn(movetext.as_bytes());
        f.games.into_iter().next().unwrap().unwrap()
    }

    /// The movetext only (the tags are the roster's unknowns).
    fn moves(g: &Game) -> String {
        let s = write_game(g);
        let body = s.split("\n\n").nth(1).unwrap_or("");
        body.trim().replace('\n', " ")
    }

    fn mv(g: &Game, p: &Path, san: &str) -> Ply {
        let pos = g.position(p).unwrap();
        Ply::Move(pos.parse_san(san).unwrap())
    }

    fn path(steps: &[usize]) -> Path {
        Path::new(steps.to_vec()).unwrap()
    }

    #[test]
    fn path_to_finds_the_first_place_a_position_is_reached() {
        // The same position by FEN4, as the site compares them.
        let key = |fen: &str| {
            let want = Position::from_fen(fen).unwrap().fen4();
            move |p: &Position| p.fen4() == want
        };
        // Main line 1. e4 e5 2. Nf3 Nc6; a variation 1... c5 2. Nf3 d6; inside it 2. c3.
        let g = game("1. e4 e5 (1... c5 2. Nf3 (2. c3) 2... d6) 2. Nf3 Nc6 *");
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        assert_eq!(g.path_to(key(start)), Some(Path::start()));
        // After 1. e4 e5 2. Nf3: main line, its third move.
        let nf3 = "rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2";
        assert_eq!(g.path_to(key(nf3)), Some(path(&[2])));
        // After 1. e4 c5 2. Nf3 d6: only in the variation on move 1 (index 1), its third move.
        let d6 = "rnbqkbnr/pp2pppp/3p4/2p5/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 0 3";
        assert_eq!(g.path_to(key(d6)), Some(path(&[1, 0, 2])));
        // After 1. e4 c5 2. c3: the variation inside it (on its move 1), first move.
        let c3 = "rnbqkbnr/pp1ppppp/8/2p5/4P3/2P5/PP1P1PPP/RNBQKBNR b KQkq - 0 2";
        assert_eq!(g.path_to(key(c3)), Some(path(&[1, 0, 1, 0, 0])));
        // 1. d4 isn't in the game.
        let d4 = "rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq - 0 1";
        assert_eq!(g.path_to(key(d4)), None);
        // A transposition: 1. Nf3 Nc6 2. e4 e5 reaches the main line's 2... Nc6 position.
        let t = game("1. Nf3 Nc6 2. e4 e5 *");
        let nc6 = "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3";
        assert_eq!(t.path_to(key(nc6)), Some(path(&[3])));
        assert_eq!(g.path_to(key(nc6)), Some(path(&[3])));
    }

    #[test]
    fn a_different_move_starts_a_variation() {
        let mut g = game("1. e4 e5 2. Nf3 *");
        let p = path(&[0]);
        let m = mv(&g, &p, "c5");
        let at = g.play(&p, m).unwrap();
        assert_eq!(at, path(&[1, 0, 0]));
        assert_eq!(moves(&g), "1. e4 e5 (1... c5) 2. Nf3 *");
        // The same move again is followed, not added.
        assert_eq!(g.play(&p, m).unwrap(), at);
        let e5 = mv(&g, &p, "e5");
        assert_eq!(g.play(&p, e5).unwrap(), path(&[1]));
        assert_eq!(moves(&g), "1. e4 e5 (1... c5) 2. Nf3 *");
    }

    #[test]
    fn playing_at_the_end_of_a_line_extends_it() {
        let mut g = game("1. e4 e5 (1... c5) *");
        let p = path(&[1, 0, 0]);
        let m = mv(&g, &p, "Nf3");
        assert_eq!(g.play(&p, m).unwrap(), path(&[1, 0, 1]));
        assert_eq!(moves(&g), "1. e4 e5 (1... c5 2. Nf3) *");
        let start = Path::start();
        let d4 = mv(&g, &start, "d4");
        assert_eq!(g.play(&start, d4).unwrap(), path(&[0, 0, 0]));
        assert_eq!(moves(&g), "1. e4 (1. d4) 1... e5 (1... c5 2. Nf3) *");
    }

    #[test]
    fn next_back_and_line_end() {
        let g = game("1. e4 (1. d4 d5 (1... Nf6)) 1... e5 *");
        assert_eq!(g.next(&Path::start()), vec![path(&[0]), path(&[0, 0, 0])]);
        assert_eq!(
            g.next(&path(&[0, 0, 0])),
            vec![path(&[0, 0, 1]), path(&[0, 0, 1, 0, 0])]
        );
        assert_eq!(g.back(&path(&[0, 0, 1, 0, 0])), Some(path(&[0, 0, 0])));
        assert_eq!(g.back(&path(&[0, 0, 0])), Some(Path::start()));
        assert_eq!(g.back(&Path::start()), None);
        assert_eq!(g.line_end(&path(&[0, 0, 0])), path(&[0, 0, 1]));
        assert_eq!(g.node(&path(&[0, 0, 1, 0, 0])).unwrap().san, "Nf6");
        assert_eq!(
            g.position(&path(&[0, 0, 1, 0, 0])).unwrap().fen(),
            "rnbqkb1r/pppppppp/5n2/8/3P4/8/PPP1PPPP/RNBQKBNR w KQkq - 1 2"
        );
        assert_eq!(path(&[0, 0, 1, 0, 0]).plies(), 2);
        assert_eq!(g.move_number(&path(&[0, 0, 1, 0, 0])), (1, Color::Black));
        assert_eq!(g.move_number(&path(&[1])), (1, Color::Black));
    }

    #[test]
    fn move_numbers_from_a_black_start() {
        let mut g = Game::from_fen("4k3/8/8/8/8/8/8/4K3 b - - 0 30").unwrap();
        let p = Path::start();
        let m = mv(&g, &p, "Kd7");
        let a = g.play(&p, m).unwrap();
        assert_eq!(g.move_number(&a), (30, Color::Black));
        let m = mv(&g, &a, "Kd2");
        let b = g.play(&a, m).unwrap();
        assert_eq!(g.move_number(&b), (31, Color::White));
    }

    #[test]
    fn promote_swaps_with_the_line_above() {
        let mut g = game("1. e4 e5 (1... c5 {Sicilian} 2. Nf3) (1... e6) 2. Nf3 {main} *");
        let p = g.promote(&path(&[1, 0, 1]));
        assert_eq!(p, path(&[2]));
        assert_eq!(
            moves(&g),
            "1. e4 c5 {Sicilian} (1... e5 2. Nf3 {main}) (1... e6) 2. Nf3 *"
        );
        assert_eq!(g.node(&p).unwrap().san, "Nf3");
        // Promoting the old main line back restores the order.
        let q = g.promote(&path(&[1, 0, 0]));
        assert_eq!(q, path(&[1]));
        assert_eq!(
            moves(&g),
            "1. e4 e5 (1... c5 {Sicilian} 2. Nf3) (1... e6) 2. Nf3 {main} *"
        );
    }

    #[test]
    fn make_main_lifts_a_nested_line_to_the_top() {
        let mut g = game("1. e4 (1. d4 d5 (1... Nf6 2. c4)) 1... e5 *");
        let p = g.make_main(&path(&[0, 0, 1, 0, 1]));
        assert_eq!(p, path(&[2]));
        assert_eq!(moves(&g), "1. d4 (1. e4 e5) 1... Nf6 (1... d5) 2. c4 *");
        assert_eq!(g.node(&p).unwrap().san, "c4");
    }

    #[test]
    fn delete_from_a_move() {
        let mut g = game("1. e4 e5 2. Nf3 Nc6 *");
        assert_eq!(g.delete_from(&path(&[2])), path(&[1]));
        assert_eq!(moves(&g), "1. e4 e5 *");
        // A variation's first move takes the variation.
        let mut g = game("1. e4 e5 (1... c5 2. Nf3) (1... e6) *");
        assert_eq!(g.delete_from(&path(&[1, 0, 0])), path(&[0]));
        assert_eq!(moves(&g), "1. e4 e5 (1... e6) *");
        // A main move with variations: the first one takes its place.
        let mut g = game("1. e4 e5 (1... c5 2. Nf3) (1... e6) 2. Nc3 *");
        assert_eq!(g.delete_from(&path(&[1])), path(&[0]));
        assert_eq!(moves(&g), "1. e4 c5 (1... e6) 2. Nf3 *");
        // The first move of the game.
        let mut g = game("1. e4 e5 *");
        assert_eq!(g.delete_from(&path(&[0])), Path::start());
        assert_eq!(moves(&g), "*");
    }

    #[test]
    fn demote_moves_a_line_down() {
        // The main line: the move's first variation takes over from it.
        let mut g = game("1. e4 e5 (1... c5 2. Nf3) (1... e6) 2. Nf3 *");
        assert!(g.can_demote(&path(&[1])));
        assert_eq!(g.demote(&path(&[1])), path(&[1, 0, 0]));
        assert_eq!(moves(&g), "1. e4 c5 (1... e5 2. Nf3) (1... e6) 2. Nf3 *");
        // A side line swaps with the next variation of the same move.
        assert_eq!(g.demote(&path(&[1, 0, 1])), path(&[1, 1, 1]));
        assert_eq!(moves(&g), "1. e4 c5 (1... e6) (1... e5 2. Nf3) 2. Nf3 *");
        // The last variation, and a main move with none, stay where they are.
        assert!(!g.can_demote(&path(&[1, 1, 0])));
        assert_eq!(g.demote(&path(&[1, 1, 0])), path(&[1, 1, 0]));
        assert!(!g.can_demote(&path(&[2])));
        assert_eq!(g.demote(&path(&[2])), path(&[2]));
        assert_eq!(moves(&g), "1. e4 c5 (1... e6) (1... e5 2. Nf3) 2. Nf3 *");
        assert!(!g.can_demote(&Path::start()));
    }

    #[test]
    fn delete_variation_takes_the_whole_side_line() {
        let mut g = game("1. e4 e5 (1... c5 2. Nf3 d6) (1... e6) 2. Nf3 *");
        assert_eq!(g.delete_variation(&path(&[1, 0, 2])), path(&[0]));
        assert_eq!(moves(&g), "1. e4 e5 (1... e6) 2. Nf3 *");
        // The main line has no variation to delete.
        assert_eq!(g.delete_variation(&path(&[2])), path(&[2]));
        assert_eq!(moves(&g), "1. e4 e5 (1... e6) 2. Nf3 *");
    }

    #[test]
    fn a_comment_before_a_move() {
        let mut g = game("1. e4 e5 2. Nf3 *");
        assert_eq!(g.text_before(&path(&[2])), "");
        g.set_text_before(&path(&[2]), "  The usual  ");
        assert_eq!(moves(&g), "1. e4 e5 {The usual} 2. Nf3 *");
        assert_eq!(g.text_before(&path(&[2])), "The usual");
        // Commands in it stay; an empty text leaves only them. (Read back, a comment between
        // two moves belongs to the first, so this one is set by hand.)
        let mut g = game("1. e4 e5 2. Nf3 *");
        g.node_mut(&path(&[2])).unwrap().before = vec!["[%csl Gf3] idea".into()];
        assert_eq!(g.text_before(&path(&[2])), "idea");
        g.set_text_before(&path(&[2]), "");
        assert_eq!(moves(&g), "1. e4 e5 {[%csl Gf3]} 2. Nf3 *");
        // Before the first move it's the game's opening comment.
        let mut g = game("1. e4 *");
        g.set_text_before(&path(&[0]), "Opening");
        assert_eq!(g.text_at(&Path::start()), "Opening");
    }

    #[test]
    fn null_moves() {
        let mut g = game("1. e4 *");
        let p = g.play(&path(&[0]), Ply::Null).unwrap();
        assert_eq!(moves(&g), "1. e4 -- *");
        assert_eq!(g.position(&p).unwrap().turn(), Color::White);
        // Not while in check.
        let mut g = game("1. e4 f5 2. Qh5+ *");
        assert_eq!(g.play(&path(&[2]), Ply::Null), None);
    }

    #[test]
    fn comment_text_keeps_every_command() {
        let mut g = game("1. e4 {[%clk 0:03:00] Best by test [%zz keep me]} *");
        let p = path(&[0]);
        assert_eq!(g.node(&p).unwrap().text(), "Best by test");
        g.set_text_at(&p, "King's pawn");
        assert_eq!(
            g.node(&p).unwrap().comments,
            vec!["[%clk 0:03:00] [%zz keep me] King's pawn"]
        );
        assert_eq!(g.node(&p).unwrap().clock(), Some(180_000));
        g.set_text_at(&p, "");
        assert_eq!(
            g.node(&p).unwrap().comments,
            vec!["[%clk 0:03:00] [%zz keep me]"]
        );
        let mut g = game("1. e4 {plain} *");
        g.set_text_at(&path(&[0]), "  ");
        assert!(g.node(&path(&[0])).unwrap().comments.is_empty());
    }

    #[test]
    fn the_opening_comment() {
        let mut g = game("{Before it all} 1. e4 *");
        assert_eq!(g.text_at(&Path::start()), "Before it all");
        g.set_text_at(&Path::start(), "Changed");
        assert_eq!(moves(&g), "{Changed} 1. e4 *");
        let mut g = Game::default();
        g.set_text_at(&Path::start(), "Empty game");
        assert_eq!(g.text_at(&Path::start()), "Empty game");
    }

    #[test]
    fn start_shapes_go_before_the_first_move_and_read_back() {
        // Inventory §2.13: shapes drawn at the start position were lost.
        let mut g = game("{A note on the opening.} 1. e4 e5 *");
        let a = Arrow {
            color: 'G',
            from: "d2".parse().unwrap(),
            to: "d4".parse().unwrap(),
        };
        let h = Highlight {
            color: 'R',
            square: "e5".parse().unwrap(),
        };
        assert!(g.set_start_shapes(&[a], &[h]));
        let pgn = write_game(&g);
        assert!(
            pgn.contains("{[%csl Re5] [%cal Gd2d4] A note on the opening.} 1. e4"),
            "{pgn}"
        );
        let back = game(&pgn);
        assert_eq!(back.start_arrows(), vec![a]);
        assert_eq!(back.start_highlights(), vec![h]);
        // The first move's own shapes are separate.
        assert!(back.node(&path(&[0])).unwrap().arrows().is_empty());
        let mut back = back;
        assert!(back.set_start_shapes(&[], &[]));
        assert_eq!(back.line.nodes[0].before, vec!["A note on the opening."]);
        assert!(back.start_arrows().is_empty());
    }

    #[test]
    fn start_shapes_need_a_first_move() {
        let mut g = game("*");
        let a = Arrow {
            color: 'G',
            from: "e2".parse().unwrap(),
            to: "e4".parse().unwrap(),
        };
        assert!(!g.set_start_shapes(&[a], &[]));
        assert!(g.start_arrows().is_empty());
    }

    #[test]
    fn shapes_replace_only_cal_and_csl() {
        let mut g = game("1. e4 {[%cal Ge2e4] [%clk 0:01:00] text [%csl Rd4]} *");
        let n = g.node_mut(&path(&[0])).unwrap();
        let a = Arrow {
            color: 'R',
            from: "g1".parse().unwrap(),
            to: "f3".parse().unwrap(),
        };
        let h = Highlight {
            color: 'G',
            square: "e5".parse().unwrap(),
        };
        n.set_shapes(&[a], &[h]);
        assert_eq!(
            n.comments,
            vec!["[%csl Ge5] [%cal Rg1f3] [%clk 0:01:00] text"]
        );
        assert_eq!(n.arrows(), vec![a]);
        n.set_shapes(&[], &[]);
        assert_eq!(n.comments, vec!["[%clk 0:01:00] text"]);
    }

    #[test]
    fn copy_a_line() {
        let g = game("1. e4 e5 (1... c5 {x} 2. Nf3 d6) 2. Nf3 *");
        let line = g.line_through(&path(&[1, 0, 0]));
        assert_eq!(moves(&line), "1. e4 c5 {x} 2. Nf3 d6 *");
    }
}
