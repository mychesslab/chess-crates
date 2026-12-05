//! SAN tokens in movetext: syntax only, no position. Whether a token names a
//! legal move is [`Position::parse_san`](crate::Position::parse_san)'s job.
//!
//! The grammar is the one the sanitiser has read with since D-T29.2, so the
//! accept/reject of every TWIC record stays as it was (`CHESS_LAYER.md` §2):
//! - normal: optional piece letter (`P` is dropped), `[file][rank][x]<square>`
//!   read eagerly without backtracking (`e4b` is an error, not `e4` + `b`),
//!   optional `=` + promotion letter in either case;
//! - castling `O-O`, `O-O-O` (`O-O-` + anything else is an error);
//! - null `--` / `Z0`, drops `N@f3`: syntax only, never legal here;
//! - an optional `+` or `#`.
//!
//! A token is returned normalised: `Pe4` → `e4`, `e8=q` → `e8=Q`, `Z0` → `--`.

/// The byte at `i`, or 0 past the end (0 is no class, so the end of the input
/// ends a token like any other non-SAN byte).
fn byte(a: &[u8], i: usize) -> u8 {
    a.get(i).copied().unwrap_or(0)
}

fn is_file(b: u8) -> bool {
    (b'a'..=b'h').contains(&b)
}

fn is_rank(b: u8) -> bool {
    (b'1'..=b'8').contains(&b)
}

/// The leading piece letter to print (none for a pawn) and its width.
fn lead(b: u8) -> (Option<u8>, usize) {
    match b {
        b'P' => (None, 1),
        b'N' | b'B' | b'R' | b'Q' | b'K' => (Some(b), 1),
        _ => (None, 0),
    }
}

/// A SAN token at the start of `a`, normalised, and the bytes it used
/// (suffix included). Everything that could continue the token is taken.
pub(crate) fn prefix(a: &[u8]) -> Option<(String, usize)> {
    let (piece, skip) = lead(byte(a, 0));
    let (mut san, mut len) = match normal_shape(a, skip) {
        Some(shape) => normal(a, piece, shape)?,
        None => special(a)?,
    };
    if let c @ (b'+' | b'#') = byte(a, len) {
        san.push(char::from(c));
        len += 1;
    }
    Some((san, len))
}

/// All of `a` as one SAN token, normalised.
pub(crate) fn full(a: &[u8]) -> Option<String> {
    prefix(a).and_then(|(san, len)| (len == a.len()).then_some(san))
}

/// `[file][rank][x]<square>` from `base`.
struct Shape {
    base: usize,
    file: bool,
    rank: bool,
    capture: bool,
    to: usize,
    end: usize,
}

fn normal_shape(a: &[u8], base: usize) -> Option<Shape> {
    let mut i = base;
    let file = is_file(byte(a, i));
    if file {
        i += 1;
    }
    let rank = is_rank(byte(a, i));
    if rank {
        i += 1;
    }
    let (file, rank, capture, to) = if byte(a, i) == b'x' {
        if !is_file(byte(a, i + 1)) || !is_rank(byte(a, i + 2)) {
            return None;
        }
        (file, rank, true, i + 1)
    } else if is_file(byte(a, i)) {
        if !is_rank(byte(a, i + 1)) {
            return None;
        }
        (file, rank, false, i)
    } else if file && rank {
        // What looked like the origin is the destination.
        (false, false, false, base)
    } else {
        return None;
    };
    Some(Shape {
        base,
        file,
        rank,
        capture,
        to,
        end: to + 2,
    })
}

/// A normal move; `None` when a `=` isn't followed by a piece letter.
fn normal(a: &[u8], piece: Option<u8>, s: Shape) -> Option<(String, usize)> {
    let mut san = String::with_capacity(8);
    san.extend(piece.map(char::from));
    if s.file {
        san.push(char::from(a[s.base]));
    }
    if s.rank {
        san.push(char::from(a[s.base + usize::from(s.file)]));
    }
    if s.capture {
        san.push('x');
    }
    san.push(char::from(a[s.to]));
    san.push(char::from(a[s.to + 1]));
    let mut len = s.end;
    if byte(a, len) == b'=' {
        let p = byte(a, len + 1).to_ascii_uppercase();
        if !matches!(p, b'P' | b'N' | b'B' | b'R' | b'Q' | b'K') {
            return None;
        }
        san.push('=');
        san.push(char::from(p));
        len += 2;
    }
    Some((san, len))
}

/// Castling, null moves and drops.
fn special(a: &[u8]) -> Option<(String, usize)> {
    if a.starts_with(b"O-O-O") {
        return Some(("O-O-O".into(), 5));
    }
    if a.starts_with(b"O-O-") {
        return None;
    }
    if a.starts_with(b"O-O") {
        return Some(("O-O".into(), 3));
    }
    if a.starts_with(b"--") || a.starts_with(b"Z0") {
        return Some(("--".into(), 2));
    }
    let (piece, skip) = lead(byte(a, 0));
    let (f, r) = (byte(a, skip + 1), byte(a, skip + 2));
    if byte(a, skip) != b'@' || !is_file(f) || !is_rank(r) {
        return None;
    }
    let mut san: String = piece.map(char::from).into_iter().collect();
    san.extend(['@', char::from(f), char::from(r)]);
    Some((san, skip + 3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grammar() {
        let ok = |s: &str| full(s.as_bytes());
        for (tok, norm) in [
            ("e4", "e4"),
            ("Pe4", "e4"),
            ("exd5", "exd5"),
            ("Nbd2", "Nbd2"),
            ("R1e2", "R1e2"),
            ("Qh4xe1+", "Qh4xe1+"),
            ("e8=q#", "e8=Q#"),
            ("Pa2xb1=Q#", "a2xb1=Q#"),
            ("O-O", "O-O"),
            ("O-O-O+", "O-O-O+"),
            ("Z0", "--"),
            ("--", "--"),
            ("N@f3", "N@f3"),
            ("@e4", "@e4"),
            ("e8=K", "e8=K"),
        ] {
            assert_eq!(ok(tok).as_deref(), Some(norm), "{tok}");
        }
        for tok in [
            "e8Q", "e4b", "N", "O-O-", "O-O-O-O", "e9", "i4", "Nf3=X", "e4++", "o-o", "0-0", "",
        ] {
            assert_eq!(ok(tok), None, "{tok}");
        }
        // A prefix takes everything that could continue the token.
        assert_eq!(prefix(b"e4!"), Some(("e4".into(), 2)));
        assert_eq!(prefix(b"Nf3=X"), None);
        assert_eq!(prefix(b"O-O-O-O"), Some(("O-O-O".into(), 5)));
    }
}
