//! Perft: legal move counts to a fixed depth (T-039, `CHESS_LAYER.md` §4 #2).
//! Expected counts are the published values from the chessprogramming wiki
//! ("Perft Results", https://www.chessprogramming.org/Perft_Results, positions
//! 1–6, checked 2026-10-11), an independent source; never regenerate
//! them from this crate's output.
//!
//! The default run stays under ~5M leaf nodes per position so `cargo test`
//! stays quick in debug builds; `cargo test --release -p chess-core --test
//! perft -- --ignored` runs the deeper counts.

use chess_core::Position;

fn pos(fen: &str) -> Position {
    Position::from_fen(fen).unwrap()
}

fn perft(p: &Position, depth: u32) -> u64 {
    let moves = p.legal_moves();
    if depth == 1 {
        return moves.len() as u64;
    }
    moves
        .iter()
        .map(|m| {
            let mut child = p.clone();
            child.play_unchecked(*m);
            perft(&child, depth - 1)
        })
        .sum()
}

/// `(name, fen, counts from depth 1)`.
const CASES: [(&str, &str, &[u64]); 6] = [
    (
        "start",
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
        &[20, 400, 8_902, 197_281, 4_865_609, 119_060_324],
    ),
    (
        "kiwipete",
        "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
        &[48, 2_039, 97_862, 4_085_603, 193_690_690],
    ),
    (
        "position 3",
        "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
        &[14, 191, 2_812, 43_238, 674_624, 11_030_083],
    ),
    (
        "position 4",
        "r3k2r/Pppp1ppp/1b3nbN/nP6/BBP1P3/q4N2/Pp1P2PP/R2Q1RK1 w kq - 0 1",
        &[6, 264, 9_467, 422_333, 15_833_292],
    ),
    (
        "position 5",
        "rnbq1k1r/pp1Pbppp/2p5/8/2B5/8/PPP1NnPP/RNBQK2R w KQ - 1 8",
        &[44, 1_486, 62_379, 2_103_487, 89_941_194],
    ),
    (
        "position 6",
        "r4rk1/1pp1qppp/p1np1n2/2b1p1B1/2B1P1b1/P1NP1N2/1PP1QPPP/R4RK1 w - - 0 10",
        &[46, 2_079, 89_890, 3_894_594, 164_075_551],
    ),
];

fn run(max_nodes: Option<u64>) {
    for (name, fen, counts) in CASES {
        let p = pos(fen);
        for (i, &want) in counts.iter().enumerate() {
            if max_nodes.is_some_and(|m| want > m) {
                break;
            }
            let depth = i as u32 + 1;
            assert_eq!(perft(&p, depth), want, "{name} depth {depth}");
        }
    }
}

#[test]
fn perft_shallow() {
    run(Some(5_000_000));
}

#[test]
#[ignore = "deep: run with --release -- --ignored"]
fn perft_deep() {
    run(None);
}
