//! Golden tests against `fixtures/golden` (brief 5.11 #6, S5_PLAN 4.3).
//! Expected values there are hand-derived or independently sourced; never
//! regenerate them from this crate's output to make a test pass.

use std::{collections::BTreeMap, fs, path::PathBuf};

use chess_core::{PosKey, Position, fen4, last_visit_refs, pgn::read_games, positions};

fn golden(path: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/golden")
        .join(path);
    fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// Data rows of a TSV with a header line.
fn tsv(path: &str) -> Vec<Vec<String>> {
    golden(path)
        .lines()
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').map(str::to_owned).collect())
        .collect()
}

fn pos(fen: &str) -> Position {
    Position::from_fen(fen).unwrap()
}

#[test]
fn hash_vectors() {
    let rows = tsv("vectors.tsv");
    assert!(rows.len() >= 11);
    for r in rows {
        let p = pos(&r[0]);
        let key = PosKey::of(&p);
        assert_eq!(fen4(&p), r[1], "fen4 of {}", r[0]);
        assert_eq!(
            format!("{:016x}", key.h64),
            r[2],
            "h64 of {} ({})",
            r[0],
            r[4]
        );
        assert_eq!(format!("{:08x}", key.check), r[3], "check of {}", r[0]);
    }
}

#[test]
fn last_visit_refs_match_hand_derived() {
    let mut expected: BTreeMap<String, Vec<(u16, String, String)>> = BTreeMap::new();
    for r in tsv("expected/refs.tsv") {
        expected.entry(r[0].clone()).or_default().push((
            r[1].parse().unwrap(),
            r[2].clone(),
            r[3].clone(),
        ));
    }

    let games = read_games(golden("games.pgn").as_bytes());
    let mut checked = 0;
    for game in games {
        let game = game.expect("fixture games are valid");
        let id = game.tag("FixtureId").expect("FixtureId tag").to_owned();
        let Some(want) = expected.remove(&id) else {
            continue;
        };
        let ps = positions(&game.moves);
        let got: Vec<(u16, String, String)> = last_visit_refs(&game.moves)
            .iter()
            .map(|r| {
                let p = &ps[usize::from(r.ply)];
                assert_eq!(r.key, PosKey::of(p), "{id} ply {}: key", r.ply);
                (r.ply, fen4(p), r.mv.to_string())
            })
            .collect();
        assert_eq!(got, want, "{id}");
        assert_eq!(
            got.iter().filter(|r| r.2 == "END").count(),
            1,
            "{id}: one END"
        );
        checked += 1;
    }
    assert!(
        expected.is_empty(),
        "expected refs without a game: {:?}",
        expected.keys()
    );
    assert!(checked >= 4);
}

/// Seed of the forced-collision test (D-5.1): two different positions forced
/// onto one `h64` stay apart because `check` is part of the key. The S-5
/// harness extends this to the hot and cold paths of every engine.
#[test]
fn forced_h64_collision_is_separated_by_check() {
    let a = PosKey::of(&Position::default());
    let b = PosKey::of(&pos(
        "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1",
    ));
    let forced = PosKey { h64: a.h64, ..b };
    assert_ne!(a.check, forced.check);
    assert_ne!(a, forced);

    let mut counts = BTreeMap::new();
    for k in [a, forced, a] {
        *counts.entry(k).or_insert(0) += 1;
    }
    assert_eq!(counts.len(), 2);
    assert_eq!(counts[&a], 2);
}
