//! `[%…]` commands inside comments (WORKSPACE F2). The comment text is the
//! stored form: these functions only read it, so an unknown command, or a
//! known one we can't parse, is kept exactly as written.

use crate::Square;

/// The commands the board reads; any other is kept but not read.
pub const KNOWN: [&str; 6] = ["clk", "emt", "eval", "cal", "csl", "evp"];

/// One `[%name args]` in a comment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command<'a> {
    pub name: &'a str,
    /// The text after the name, trimmed.
    pub args: &'a str,
    /// The whole command, brackets included, as written.
    pub raw: &'a str,
}

/// Every command in `comment`, in order. A `[%` with no name or no closing
/// `]` is plain text.
pub fn commands(comment: &str) -> Vec<Command<'_>> {
    let mut out = Vec::new();
    let mut rest = comment;
    let mut base = 0;
    while let Some(i) = rest.find("[%") {
        let after = &rest[i + 2..];
        let name_len = after
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        let Some(close) = after.find(']') else {
            break;
        };
        if name_len > 0 && close >= name_len {
            let start = base + i;
            let end = base + i + 2 + close + 1;
            out.push(Command {
                name: &after[..name_len],
                args: after[name_len..close].trim(),
                raw: &comment[start..end],
            });
            base = end;
            rest = &comment[end..];
        } else {
            base += i + 2;
            rest = after;
        }
    }
    out
}

/// `%clk` / `%emt` time, `H:MM:SS`, `MM:SS` or `SS`, each with an optional
/// fraction, in milliseconds.
pub fn duration(args: &str) -> Option<u64> {
    let mut parts = args.split(':').rev();
    let secs = parts.next()?;
    let (whole, frac) = secs.split_once('.').unwrap_or((secs, ""));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || !(frac.is_empty() || digits(frac)) {
        return None;
    }
    let mut ms: u64 = whole.parse::<u64>().ok()?.checked_mul(1000)?;
    for (i, d) in frac.bytes().take(3).enumerate() {
        ms += u64::from(d - b'0') * [100, 10, 1][i];
    }
    for unit in [60_000u64, 3_600_000] {
        match parts.next() {
            Some(p) if digits(p) => {
                ms = ms.checked_add(p.parse::<u64>().ok()?.checked_mul(unit)?)?
            }
            Some(_) => return None,
            None => return Some(ms),
        }
    }
    parts.next().is_none().then_some(ms)
}

/// An evaluation, from White's side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Score {
    /// Centipawns.
    Cp(i32),
    /// Mate in N moves; negative when Black mates.
    Mate(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Eval {
    pub score: Score,
    pub depth: Option<u32>,
}

/// `%eval`: `0.17`, `-1.5`, `#3`, `#-2`, each with an optional `,depth`.
pub fn eval(args: &str) -> Option<Eval> {
    let (score, depth) = match args.split_once(',') {
        Some((s, d)) => (s.trim(), Some(d.trim().parse().ok()?)),
        None => (args, None),
    };
    let score = match score.strip_prefix('#') {
        Some(m) => Score::Mate(m.parse().ok()?),
        None => {
            let p: f64 = score.parse().ok()?;
            if !p.is_finite() || p.abs() > 1e6 {
                return None;
            }
            // Pawns to centipawns; a whole number of centipawns at most.
            #[allow(clippy::cast_possible_truncation)]
            Score::Cp((p * 100.0).round() as i32)
        }
    };
    Some(Eval { score, depth })
}

/// A `%cal` arrow: colour letter (`R`, `G`, `B`, `Y`, …), from, to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arrow {
    pub color: char,
    pub from: Square,
    pub to: Square,
}

/// A `%csl` square: colour letter and square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Highlight {
    pub color: char,
    pub square: Square,
}

fn split_color(item: &str) -> Option<(char, &str)> {
    let mut chars = item.chars();
    let color = chars.next().filter(char::is_ascii_uppercase)?;
    Some((color, chars.as_str()))
}

/// `%cal` args: `Ge2e4,Rd1d8`. Items that don't parse are skipped.
pub fn arrows(args: &str) -> Vec<Arrow> {
    args.split(',')
        .filter_map(|item| {
            let (color, sq) = split_color(item.trim())?;
            if sq.len() != 4 {
                return None;
            }
            Some(Arrow {
                color,
                from: sq.get(..2)?.parse().ok()?,
                to: sq.get(2..)?.parse().ok()?,
            })
        })
        .collect()
}

/// `%csl` args: `Gd4,Re5`. Items that don't parse are skipped.
pub fn highlights(args: &str) -> Vec<Highlight> {
    args.split(',')
        .filter_map(|item| {
            let (color, sq) = split_color(item.trim())?;
            Some(Highlight {
                color,
                square: sq.parse().ok()?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(duration("0:03:00"), Some(180_000));
        assert_eq!(duration("1:00:00.25"), Some(3_600_250));
        assert_eq!(duration("02:05"), Some(125_000));
        assert_eq!(duration("7"), Some(7_000));
        for bad in ["", "1:2:3:4", "a:00", "0:00:", "0:00:1.x", "-1"] {
            assert_eq!(duration(bad), None, "{bad}");
        }
    }

    #[test]
    fn evals() {
        let e = |s| eval(s).map(|e| (e.score, e.depth));
        assert_eq!(e("-1.5"), Some((Score::Cp(-150), None)));
        assert_eq!(e("#-2"), Some((Score::Mate(-2), None)));
        assert_eq!(e("0.31,24"), Some((Score::Cp(31), Some(24))));
        for bad in ["", "#", "x", "nan", "inf", "1e9", "0.3,"] {
            assert_eq!(eval(bad), None, "{bad}");
        }
    }

    #[test]
    fn command_scanning() {
        let names = |s| commands(s).iter().map(|c| c.name).collect::<Vec<_>>();
        assert_eq!(names("a [%clk 1] b [% x] [%] [%eval 0.1]"), ["clk", "eval"]);
        assert_eq!(names("[%open never closed"), Vec::<&str>::new());
        assert_eq!(commands("x[%cal Ga1a2]y")[0].raw, "[%cal Ga1a2]");
        // Bad items are skipped, good ones kept.
        assert_eq!(arrows("Ga1a2,zz,Ra1,Bh8h1").len(), 2);
        assert_eq!(highlights("Ge4, Rx9,Yh8").len(), 2);
    }
}
