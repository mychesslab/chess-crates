//! The annotated game (WORKSPACE F2) against `fixtures/golden/annotated`:
//! hand-written inputs and their hand-derived normal forms
//! (`session/brief/PGN_NORMAL_FORM.md`). Never regenerate an expected file
//! from this code.

use std::fs;
use std::path::PathBuf;

use chess_core::game::command::{Arrow, Eval, Highlight, Score};
use chess_core::game::{
    Encoding, IndexRow, Limits, read_pgn, read_pgn_with, write_game, write_games,
};
use chess_core::{PackedMove, PosKey, Position};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/golden/annotated")
}

fn read(name: &str) -> Vec<u8> {
    fs::read(dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Each `NN-name.in.pgn` written out equals `NN-name.out.pgn`, and the
/// expected file is a fixed point: read and written again, it is unchanged.
#[test]
fn inputs_normalise_to_the_hand_derived_files() {
    let mut seen = 0;
    for entry in fs::read_dir(dir()).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        let Some(stem) = name.strip_suffix(".in.pgn") else {
            continue;
        };
        let Ok(expected) = fs::read_to_string(dir().join(format!("{stem}.out.pgn"))) else {
            continue;
        };
        seen += 1;
        for (what, input) in [
            ("input", read(&name)),
            ("expected", expected.clone().into_bytes()),
        ] {
            let file = read_pgn(&input);
            let games: Vec<_> = file
                .games
                .into_iter()
                .map(|g| g.unwrap_or_else(|e| panic!("{stem} {what}: {e:?}")))
                .collect();
            assert_eq!(write_games(&games), expected, "{stem} from its {what}");
        }
    }
    assert_eq!(seen, 5);
}

#[test]
fn encodings() {
    assert_eq!(
        read_pgn(&read("05-windows-1252.in.pgn")).encoding,
        Encoding::Windows1252
    );
    assert_eq!(read_pgn(&read("01-basics.in.pgn")).encoding, Encoding::Utf8);
    let bom = [b"\xef\xbb\xbf".as_slice(), &read("01-basics.in.pgn")].concat();
    let f = read_pgn(&bom);
    assert_eq!(f.encoding, Encoding::Utf8);
    assert_eq!(
        write_game(f.games[0].as_ref().unwrap()),
        fs::read_to_string(dir().join("01-basics.out.pgn")).unwrap()
    );
    // UTF-16 with a byte-order mark, both ways round.
    let text = "[Event \"Ø\"]\n\n1. e4 *\n";
    let le: Vec<u8> = [0xff, 0xfe]
        .into_iter()
        .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    let be: Vec<u8> = [0xfe, 0xff]
        .into_iter()
        .chain(text.encode_utf16().flat_map(u16::to_be_bytes))
        .collect();
    for (bytes, enc) in [(le, Encoding::Utf16Le), (be, Encoding::Utf16Be)] {
        let f = read_pgn(&bytes);
        assert_eq!(f.encoding, enc);
        assert_eq!(f.games[0].as_ref().unwrap().tag("Event"), Some("Ø"));
    }
}

#[test]
fn bad_games_are_reported_and_the_file_reads_on() {
    let file = read_pgn(&read("06-errors.in.pgn"));
    assert_eq!(file.games.len(), 5);
    let expected = String::from_utf8(read("06-errors.expected.tsv")).unwrap();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    for row in expected.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = row.split('\t').collect();
        let entry = (
            f[0].parse::<usize>().unwrap(),
            f[1].parse::<usize>().unwrap(),
            f[3].to_owned(),
        );
        match f[2] {
            "error" => errors.push(entry),
            _ => warnings.push(entry),
        }
    }
    let got_errors: Vec<_> = file
        .games
        .iter()
        .enumerate()
        .filter_map(|(i, g)| g.as_ref().err().map(|e| (i, e.line, e.message.clone())))
        .collect();
    assert_eq!(got_errors, errors);
    let got_warnings: Vec<_> = file
        .warnings
        .iter()
        .map(|w| (w.game, w.line, w.message.clone()))
        .collect();
    assert_eq!(got_warnings, warnings);
    // The good games are whole.
    assert_eq!(file.games[0].as_ref().unwrap().line.nodes.len(), 2);
    assert_eq!(file.games[4].as_ref().unwrap().line.nodes.len(), 2);
}

#[test]
fn known_commands_are_read_and_all_are_kept() {
    let file = read_pgn(&read("03-commands.in.pgn"));
    let game = file.games[0].as_ref().unwrap();
    let n = &game.line.nodes;
    assert_eq!(
        n[0].eval(),
        Some(Eval {
            score: Score::Cp(17),
            depth: None
        })
    );
    assert_eq!(n[0].clock(), Some(180_000));
    assert_eq!(n[1].clock(), Some(178_500));
    assert_eq!(
        n[1].eval(),
        Some(Eval {
            score: Score::Cp(20),
            depth: None
        })
    );
    assert!(n[2].comments.is_empty(), "empty comment dropped");
    let sq = |s: &str| s.parse().unwrap();
    assert_eq!(
        n[3].arrows(),
        [
            Arrow {
                color: 'G',
                from: sq("f8"),
                to: sq("c5")
            },
            Arrow {
                color: 'R',
                from: sq("d8"),
                to: sq("h4")
            },
        ]
    );
    assert_eq!(
        n[3].highlights(),
        [Highlight {
            color: 'R',
            square: sq("f7")
        }]
    );
    assert_eq!(n[4].comments, [" a line comment"]);
    assert_eq!(n[5].comments, [" it has } in it"]);
    let unknown: Vec<_> = n[6].commands().map(|c| (c.name, c.args, c.raw)).collect();
    assert_eq!(
        unknown,
        [("xyz", "keep  this   exactly", "[%xyz keep  this   exactly]")]
    );
    assert_eq!(n[8].elapsed(), Some(12_000));
}

#[test]
fn limits() {
    let pgn = |movetext: &str| format!("[Event \"x\"]\n\n{movetext}\n");
    let small = Limits {
        game: 60,
        comment: 8,
        unknown_command: 12,
        depth: 2,
    };
    let err = |movetext: &str| {
        read_pgn_with(pgn(movetext).as_bytes(), &small).games[0]
            .as_ref()
            .err()
            .map(|e| e.message.clone())
    };
    assert_eq!(err("1. e4 {12345678} *"), None);
    assert_eq!(
        err("1. e4 {123456789} *").as_deref(),
        Some("comment is over 0 KB")
    );
    let small = Limits {
        comment: 100,
        ..small
    };
    let err = |movetext: &str| {
        read_pgn_with(pgn(movetext).as_bytes(), &small).games[0]
            .as_ref()
            .err()
            .map(|e| e.message.clone())
    };
    assert_eq!(
        err("1. e4 {[%ab 1234567]} *").as_deref(),
        Some("[%ab] is over 12 bytes")
    );
    // Known commands are not held to the unknown-command limit.
    assert_eq!(err("1. e4 {[%clk 0:00:01]} *"), None);
    assert_eq!(err("1. e4 {[%abc 1]} *"), None);
    assert_eq!(err("1. e4 (1. d4 (1. c4)) *"), None);
    assert_eq!(
        err("1. e4 (1. d4 (1. c4 (1. f4))) *").as_deref(),
        Some("variations nested over 2 deep")
    );
    assert!(
        err(&"1. e4 e5 ".repeat(10))
            .unwrap()
            .starts_with("game is over")
    );
}

#[test]
fn bad_movetext() {
    let err = |movetext: &str| {
        read_pgn(format!("[Event \"x\"]\n\n{movetext}\n").as_bytes()).games[0]
            .as_ref()
            .err()
            .map(|e| e.message.clone())
    };
    assert_eq!(
        err("1. e4 e5 2. Nf3 xyz *").as_deref(),
        Some("not a move: xyz")
    );
    assert_eq!(
        err("1. e4 e5 ) *").as_deref(),
        Some(") with no variation open")
    );
    assert_eq!(
        err("(1. d4) 1. e4 *").as_deref(),
        Some("variation with no move before it")
    );
    assert_eq!(
        err("1. e4 (1. d4 *").as_deref(),
        Some("result inside a variation")
    );
    assert_eq!(
        err("1. e4 (1. d4").as_deref(),
        Some("variation not closed with )")
    );
    assert_eq!(
        err("$1 1. e4 *").as_deref(),
        Some("annotation with no move before it")
    );
    assert_eq!(err("1. e4 !!! *").as_deref(), Some("bad annotation !!!"));
    assert_eq!(err("1. e4 * e5").as_deref(), Some("text after the result"));
    assert_eq!(
        err("1. e4 e5 2. Qh5 Nc6 3. Qxf7+ Kxf7 4. -- *").as_deref(),
        None
    );
    assert_eq!(
        err("1. e4 f6 2. Qh5+ -- *").as_deref(),
        Some("null move while in check")
    );
    // No result at all: the game reads, and `*` is written.
    let f = read_pgn(b"[Event \"x\"]\n\n1. e4\n");
    assert_eq!(
        write_game(f.games[0].as_ref().unwrap()).lines().last(),
        Some("1. e4 *")
    );
}

/// The position index: every position of the main line and the variations, once each, none
/// past a null move. The FENs are written by hand.
#[test]
fn keys_cover_every_line_once() {
    let key = |fen: &str| PosKey::of(&Position::from_fen(fen).unwrap());
    let one = |pgn: &str| {
        let file = read_pgn(pgn.as_bytes());
        file.games.into_iter().next().unwrap().unwrap().keys()
    };
    let mut want = vec![
        key("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1"),
        key("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1"),
        key("rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq - 0 1"),
        key("rnbqkbnr/ppp1pppp/8/3p4/3P4/8/PPP1PPPP/RNBQKBNR w KQkq - 0 2"),
        key("rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2"),
        key("rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2"),
    ];
    want.sort_unstable();
    assert_eq!(one("1. e4 (1. d4 d5) e5 2. Nf3 (2. -- Nc6 3. Nc3) *"), want);
    // Five positions; the last is the start again, counted once.
    assert_eq!(one("1. Nf3 Nf6 2. Ng1 Ng8 *").len(), 4);
}

/// The index with the move played (SEARCH.md part 1): one row per (position, move), the
/// end of a line (and a null move) as no move, a main-line move marked main. Written by hand
/// from the game in `keys_cover_every_line_once`.
#[test]
fn index_rows_carry_the_move_played() {
    let at = |fen: &str| Position::from_fen(fen).unwrap();
    let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
    let d4 = "rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq - 0 1";
    let d4d5 = "rnbqkbnr/ppp1pppp/8/3p4/3P4/8/PPP1PPPP/RNBQKBNR w KQkq - 0 2";
    let e4 = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
    let e4e5 = "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2";
    let nf3 = "rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2";
    let row = |fen: &str, uci: Option<&str>, main: bool| {
        let p = at(fen);
        IndexRow {
            key: PosKey::of(&p),
            next: uci.map(|u| PackedMove::pack(p.parse_uci(u).unwrap())),
            main,
        }
    };
    let mut want = vec![
        row(start, Some("e2e4"), true),
        row(start, Some("d2d4"), false),
        row(d4, Some("d7d5"), false),
        row(d4d5, None, false),
        row(e4, Some("e7e5"), true),
        row(e4e5, Some("g1f3"), true),
        row(e4e5, None, false),
        row(nf3, None, true),
    ];
    want.sort_unstable_by_key(|r| (r.key, r.next));
    let file = read_pgn(b"1. e4 (1. d4 d5) e5 2. Nf3 (2. -- Nc6 3. Nc3) *");
    let g = file.games.into_iter().next().unwrap().unwrap();
    let mut got = g.index_rows();
    got.sort_unstable_by_key(|r| (r.key, r.next));
    assert_eq!(got, want);
    let mut keys: Vec<PosKey> = got.iter().map(|r| r.key).collect();
    keys.dedup();
    assert_eq!(keys, g.keys());
    // The main line packed; a move in both lines counts as main.
    let p = at(start);
    let e2e4 = PackedMove::pack(p.parse_uci("e2e4").unwrap());
    assert_eq!(g.main_line_packed().len(), 3);
    assert_eq!(g.main_line_packed()[0], e2e4);
    let twice = read_pgn(b"1. e4 (1. e4 c5) e5 *").games.remove(0).unwrap();
    let first: Vec<IndexRow> = twice
        .index_rows()
        .into_iter()
        .filter(|r| r.key == PosKey::of(&p))
        .collect();
    assert_eq!(
        first,
        [IndexRow {
            key: PosKey::of(&p),
            next: Some(e2e4),
            main: true
        }]
    );
}

/// PGN_NORMAL_FORM "not standard chess": a variant is refused, but Lichess's "From Position"
/// is standard chess from a set position (its `FEN` read and kept), as is "Standard".
#[test]
fn variants() {
    let pgn = "[Variant \"From Position\"]\n[FEN \"8/8/8/4k3/8/8/4P3/4K3 w - - 0 1\"]\n[SetUp \"1\"]\n\n1. Kd2 Kd5 *\n\n\
               [Variant \"Standard\"]\n\n1. e4 *\n\n\
               [Variant \"Chess960\"]\n[FEN \"bbqnnrkr/pppppppp/8/8/8/8/PPPPPPPP/BBQNNRKR w HFhf - 0 1\"]\n[SetUp \"1\"]\n\n1. e4 *\n";
    let file = read_pgn(pgn.as_bytes());
    let set = file.games[0].as_ref().unwrap();
    assert_eq!(set.start.fen(), "8/8/8/4k3/8/8/4P3/4K3 w - - 0 1");
    assert_eq!(set.line.nodes.len(), 2);
    assert_eq!(file.games[1].as_ref().unwrap().line.nodes.len(), 1);
    let e = file.games[2].as_ref().unwrap_err();
    assert_eq!(e.message, "not standard chess (Variant \"Chess960\")");
}

/// Any whitespace is a space (T-091): a form feed, a vertical tab or a no-break space (PGN pasted
/// from a web page) once left the reader on an empty word forever. Each read here must return.
#[test]
fn every_whitespace_is_a_space() {
    for ws in ["\u{c}", "\u{b}", "\u{a0}", "\u{2003}"] {
        let pgn = format!("{ws}[Event \"x\"]\n\n1.{ws}e4{ws}e5 2. Nf3{ws}*{ws}\n");
        let file = read_pgn(pgn.as_bytes());
        let g = file.games[0]
            .as_ref()
            .unwrap_or_else(|e| panic!("{ws:?}: {e:?}"));
        assert_eq!(g.tag("Event"), Some("x"), "{ws:?}");
        assert_eq!(g.line.nodes.len(), 3, "{ws:?}");
    }
    // The input that found it: two bytes of a ChessBase file.
    assert_eq!(read_pgn(b"\x0c[").games.len(), 1);
}

/// A file that mixes Windows-1252 and UTF-8 lines (TWIC 1039's team names, T-091) reads each
/// line by its own encoding, as the sanitiser reads each tag (D-T29.4).
#[test]
fn mixed_encodings_read_line_by_line() {
    let mut pgn = b"[Site \"Lecher\xeda VEN\"]\n".to_vec();
    pgn.extend_from_slice("[BlackTeam \"SK Ðakovo\"]\n\n1. e4 *\n".as_bytes());
    let file = read_pgn(&pgn);
    assert_eq!(file.encoding, Encoding::Windows1252);
    let g = file.games[0].as_ref().unwrap();
    assert_eq!(g.tag("Site"), Some("Lechería VEN"));
    assert_eq!(g.tag("BlackTeam"), Some("SK Ðakovo"));
}
