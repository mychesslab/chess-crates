//! The two PGN readers agree (T-091, REVIEW_CODE_HEALTH M5) on every PGN fixture: the golden
//! games, the explorer fixture's raw TWIC issues and Lichess months, and the annotated inputs.
//! The rules are in `common/agree.rs`; `examples/pgn_agree.rs` runs them over any file (a TWIC
//! issue).

mod common {
    pub mod agree;
}

use std::path::PathBuf;

fn golden(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/golden")
        .join(rel)
}

#[test]
fn the_readers_agree_on_every_fixture() {
    let mut files = vec![
        golden("games.pgn"),
        golden("explorer/raw-zips/twic/9001/twic9001.pgn"),
        golden("explorer/raw-zips/twic/9002/twic9002.pgn"),
        golden("explorer/lichess/2025-06.pgn"),
        golden("explorer/lichess/2026-03.pgn"),
    ];
    let mut annotated: Vec<PathBuf> = std::fs::read_dir(golden("annotated"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".in.pgn"))
        .collect();
    annotated.sort();
    assert_eq!(annotated.len(), 6);
    files.extend(annotated);
    let (mut both, mut bad) = (0, vec![]);
    for f in &files {
        let bytes = std::fs::read(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
        let (n, d) = common::agree::disagreements(&bytes);
        both += n;
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        bad.extend(d.into_iter().map(|x| format!("{name} {x}")));
    }
    assert!(bad.is_empty(), "the readers disagree:\n{}", bad.join("\n"));
    assert!(both >= 20, "only {both} games read by both");
}
