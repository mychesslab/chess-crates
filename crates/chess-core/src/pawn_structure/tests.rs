//! Hand-worked: each position is the textbook structure (or a near miss), set up by hand from
//! the books' descriptions; the expected name and owner were worked out on the board.

use super::*;
use crate::replay_san;

/// A middlegame position: these pawns, plus each side's rooks, queen, dark bishop and king on
/// the back rank (8 pieces besides kings and pawns).
fn pos(white: &str, black: &str) -> Position {
    with_pieces(white, black, "R1BQ1RK1", "r1bq1rk1")
}

fn with_pieces(white: &str, black: &str, w_back: &str, b_back: &str) -> Position {
    let mut grid = [['.'; 8]; 8];
    let mut put = |list: &str, c: char| {
        for s in list.split_whitespace() {
            let b = s.as_bytes();
            grid[usize::from(b[1] - b'1')][usize::from(b[0] - b'a')] = c;
        }
    };
    put(white, 'P');
    put(black, 'p');
    let mut rows = vec![b_back.to_owned()];
    for r in (1..7).rev() {
        let mut row = String::new();
        let mut gap = 0;
        for c in grid[r] {
            if c == '.' {
                gap += 1;
            } else {
                if gap > 0 {
                    row.push_str(&gap.to_string());
                    gap = 0;
                }
                row.push(c);
            }
        }
        if gap > 0 {
            row.push_str(&gap.to_string());
        }
        rows.push(row);
    }
    rows.push(w_back.to_owned());
    Position::from_fen(&format!("{} w - - 0 20", rows.join("/"))).unwrap()
}

fn named(white: &str, black: &str) -> Option<Structure> {
    classify(&pos(white, black))
}

fn s(kind: Kind, owner: Color) -> Option<Structure> {
    Some(Structure {
        kind,
        owner: Some(owner),
    })
}

#[test]
fn start_position_is_nothing() {
    assert_eq!(classify(&Position::default()), None);
}

#[test]
fn isolated_queens_pawn_either_side() {
    // White's d4 alone on the c-, d- and e-files' own side; Black has e6 but no d-pawn.
    assert_eq!(
        named("a2 b2 d4 f2 g2 h2", "a7 b7 e6 f7 g7 h7"),
        s(Kind::Iqp, Color::White)
    );
    // The Tarrasch: Black's d5 alone, White has e3 and no d-pawn.
    assert_eq!(
        named("a2 b2 e3 f2 g2 h2", "a7 b7 d5 f7 g7 h7"),
        s(Kind::Iqp, Color::Black)
    );
}

#[test]
fn isolani_in_an_endgame_isnt_named() {
    // The same white IQP with a rook and a knight each: 4 pieces, under the 6 of a middlegame.
    let p = with_pieces("a2 b2 d4 f2 g2 h2", "a7 b7 e6 f7 g7 h7", "R5K1", "r5k1");
    assert_eq!(classify(&p), None);
    let p = with_pieces("a2 b2 d4 f2 g2 h2", "a7 b7 e6 f7 g7 h7", "RN4K1", "rn4k1");
    assert_eq!(classify(&p), None);
}

#[test]
fn hanging_pawns() {
    // c4 + d4 with no b- or e-pawn beside them; Black has neither c- nor d-pawn.
    assert_eq!(
        named("a2 c4 d4 f2 g2 h2", "a7 b6 e6 f7 g7 h7"),
        s(Kind::HangingPawns, Color::White)
    );
    // Give White a b-pawn and they aren't hanging: c4 + d4 against nothing is no named
    // structure (not an IQP either: there's a c-pawn).
    assert_eq!(named("a2 b3 c4 d4 f2 g2 h2", "a7 b6 e6 f7 g7 h7"), None);
}

#[test]
fn carlsbad_and_its_mirror() {
    // The Queen's Gambit exchange: White d4 + e3, no c-pawn, against c6 + d5, no e-pawn.
    assert_eq!(
        named("a2 b2 d4 e3 f2 g2 h2", "a7 b7 c6 d5 f7 g7 h7"),
        s(Kind::Carlsbad, Color::White)
    );
    // The exchange Caro-Kann is Black's: d5 + e7, no c-pawn, against White's c2 + d4.
    assert_eq!(
        named("a2 b2 c2 d4 f2 g2 h2", "a7 b7 d5 e7 f7 g7 h7"),
        s(Kind::Carlsbad, Color::Black)
    );
}

#[test]
fn carlsbad_with_e5_is_an_advance_not_a_carlsbad() {
    // White's e-pawn on e5 (no longer behind d4): nothing named.
    assert_eq!(named("a2 b2 d4 e5 f2 g2 h2", "a7 b7 c6 d5 f7 g7 h7"), None);
}

#[test]
fn caro_kann() {
    // White d4 and c2, no e-pawn; Black c6 + e6, no d-pawn.
    assert_eq!(
        named("a2 b2 c2 d4 f2 g2 h2", "a7 b7 c6 e6 f7 g7 h7"),
        s(Kind::CaroKann, Color::White)
    );
}

#[test]
fn dutch_stonewall_is_blacks() {
    // Black d5 e6 f5 (plus c6); White's d4 + e3 with f2 is no stonewall, and its c2 rules out
    // a Carlsbad.
    assert_eq!(
        named("a2 b2 c2 d4 e3 f2 g2 h2", "a7 b7 c6 d5 e6 f5 g7 h7"),
        s(Kind::Stonewall, Color::Black)
    );
}

#[test]
fn french_chain() {
    // White c3 d4 e5 against Black c5 d5 e6.
    assert_eq!(
        named("a2 b2 c3 d4 e5 f2 g2 h2", "a7 b7 c5 d5 e6 f7 g7 h7"),
        s(Kind::FrenchChain, Color::White)
    );
}

#[test]
fn kings_indian_chain() {
    // White c4 d5 e4 against Black c7 d6 e5 (and g6).
    assert_eq!(
        named("a2 b2 c4 d5 e4 f2 g2 h2", "a7 b7 c7 d6 e5 f7 g6 h7"),
        s(Kind::KingsIndianChain, Color::White)
    );
}

#[test]
fn benoni() {
    // White d5 + e4, no c-pawn; Black c5 + d6, no e-pawn.
    assert_eq!(
        named("a2 b2 d5 e4 f2 g2 h2", "a7 b7 c5 d6 f7 g6 h7"),
        s(Kind::Benoni, Color::White)
    );
}

#[test]
fn hedgehog_before_maroczy() {
    // c4 + e4 against a6 b6 d6 e6: the hedgehog, though it fits the Maroczy too.
    assert_eq!(
        named("a2 b2 c4 e4 f2 g2 h2", "a6 b6 d6 e6 f7 g7 h7"),
        s(Kind::Hedgehog, Color::White)
    );
    // The accelerated Dragon's version: d6 with e7 and g6, no b6 + e6.
    assert_eq!(
        named("a2 b2 c4 e4 f2 g2 h2", "a7 b7 d6 e7 f7 g6 h7"),
        s(Kind::MaroczyBind, Color::White)
    );
}

#[test]
fn open_sicilians() {
    let w = "a2 b2 c2 e4 f2 g2 h2";
    assert_eq!(
        named(w, "a7 b7 d6 e6 f7 g7 h7"),
        s(Kind::Scheveningen, Color::White)
    );
    assert_eq!(
        named(w, "a6 b7 d6 e5 f7 g7 h7"),
        s(Kind::NajdorfE5, Color::White)
    );
    assert_eq!(
        named(w, "a7 b7 d6 e7 f7 g6 h7"),
        s(Kind::Dragon, Color::White)
    );
    // The Najdorf before …e5 or …e6: d6, e7, g7.
    assert_eq!(
        named(w, "a6 b7 d6 e7 f7 g7 h7"),
        s(Kind::OpenSicilian, Color::White)
    );
    // White's c-pawn on c4 makes it a Maroczy, not an open Sicilian.
    assert_eq!(
        named("a2 b2 c4 e4 f2 g2 h2", "a6 b7 d6 e7 f7 g7 h7"),
        s(Kind::MaroczyBind, Color::White)
    );
}

#[test]
fn grunfeld_centre() {
    // The exchange Grünfeld: White c3 d4 e4; Black has no c- or d-pawn.
    assert_eq!(
        named("a2 b2 c3 d4 e4 f2 g2 h2", "a7 b7 e7 f7 g6 h7"),
        s(Kind::GrunfeldCentre, Color::White)
    );
}

#[test]
fn open_centre_is_nobodys() {
    assert_eq!(
        named("a2 b2 c2 f2 g2 h2", "a7 b7 c7 f7 g7 h7"),
        Some(Structure {
            kind: Kind::OpenCentre,
            owner: None
        })
    );
}

#[test]
fn ids_round_trip() {
    for k in Kind::ALL {
        assert_eq!(Kind::parse(k.id()), Some(k));
    }
    assert_eq!(Kind::parse("closed-centre"), None);
}

const QGD: &str = "d4 d5 c4 e6 Nc3 Nf6 cxd5 exd5 Bg5 Be7 e3 c6 Bd3 Nbd7 Qc2 O-O Nf3 Re8 O-O Nf8 \
                   Rab1 Ng6 b4 a6 a4";

fn game(san: &str, plies: usize) -> Vec<Position> {
    crate::positions(&replay_san(san.split_whitespace().take(plies)).unwrap())
}

#[test]
fn a_carlsbad_held_through_the_middlegame() {
    // The Carlsbad stands from 4…exd5 (ply 8) to the end, 13.a4 (ply 25): positions 8..=25.
    // Within moves 8–30 that's plies 16..26: 10 plies, over the 8 needed.
    let h = held(&game(QGD, 25)).unwrap();
    assert_eq!(
        h,
        Held {
            structure: Structure {
                kind: Kind::Carlsbad,
                owner: Some(Color::White)
            },
            from_ply: 8,
            to_ply: 26,
        }
    );
}

#[test]
fn a_structure_too_short_in_the_middlegame_isnt_held() {
    // Stopped after 11.Rab1 (ply 21): plies 16..22 are 6, under 8.
    assert_eq!(held(&game(QGD, 21)), None);
}

#[test]
fn ply_follows_the_move_number() {
    let p = Position::from_fen("4k3/8/8/8/8/8/8/4K3 b - - 0 12").unwrap();
    assert_eq!(ply_of(&p), 23);
}

fn plans_in(san: &str) -> Vec<(&'static str, u32)> {
    let moves = replay_san(san.split_whitespace()).unwrap();
    let positions = crate::positions(&moves);
    let h = held(&positions).unwrap();
    plans_played(&positions, &moves, &h)
        .into_iter()
        .map(|d| (d.plan.id, d.ply))
        .collect()
}

#[test]
fn the_minority_attack_in_the_qgd() {
    // 12.b4 is White's 12th move: ply 22, within 15 moves of the Carlsbad arising at ply 8.
    assert_eq!(plans_in(QGD), vec![("minority-attack", 22)]);
}

#[test]
fn blacks_carlsbad_mirrors_the_plans() {
    // The exchange Caro-Kann: Black's Carlsbad from 3…cxd5 (ply 6). Black's 12…b5 is the
    // owner's minority attack (ply 23); White's 13.c4 is the other side's c-pawn break (ply 24),
    // which also ends the structure (held 6..25: plies 16..25 are 9, enough).
    let ck = "e4 c6 d4 d5 exd5 cxd5 Bd3 Nc6 c3 Nf6 Bf4 Bg4 Qb3 Qd7 Nd2 e6 Ngf3 Bd6 Bxd6 Qxd6 \
              O-O O-O Rae1 b5 c4";
    let moves = replay_san(ck.split_whitespace()).unwrap();
    let h = held(&crate::positions(&moves)).unwrap();
    assert_eq!(
        (h.structure.kind, h.structure.owner, h.from_ply, h.to_ply),
        (Kind::Carlsbad, Some(Color::Black), 6, 25)
    );
    assert_eq!(
        plans_in(ck),
        vec![("minority-attack", 23), ("c5-break", 24)]
    );
}

#[test]
fn plan_ids_are_unique_and_squares_valid() {
    for k in Kind::ALL {
        let ps = plans(k);
        for (i, a) in ps.iter().enumerate() {
            assert!(ps[i + 1..].iter().all(|b| b.id != a.id), "{}", a.id);
            assert!(a.to.parse::<crate::Square>().is_ok(), "{}", a.to);
        }
    }
}

#[test]
fn pieces_counts_knights_bishops_rooks_and_queens() {
    // The start: 2 knights, 2 bishops, 2 rooks and a queen a side.
    assert_eq!(pieces(&Position::default()), 14);
    // Kings and pawns only.
    let p = Position::from_fen("4k3/pppp4/8/8/8/8/PPPP4/4K3 w - - 0 1").unwrap();
    assert_eq!(pieces(&p), 0);
    // A rook each and a white knight: 3, under the middlegame's 6.
    let p = Position::from_fen("r3k3/8/8/8/8/8/8/R3K1N1 w - - 0 1").unwrap();
    assert_eq!(pieces(&p), 3);
}
