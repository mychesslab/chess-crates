//! The scheduler against the reference implementation's figures (`fixtures/golden/srs/`, written
//! by py-fsrs 6.3.2 through `oracle.py` and `fuzz_oracle.py`, never from this code).

use srs::{Card, Grade, Scheduler};

fn rows(name: &str) -> Vec<Vec<String>> {
    let path = format!(
        "{}/../../fixtures/golden/srs/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .lines()
        .filter(|l| !l.starts_with('#'))
        .skip(1)
        .map(|l| l.split('\t').map(str::to_owned).collect())
        .collect()
}

fn grade(s: &str) -> Grade {
    match s {
        "again" => Grade::Again,
        "hard" => Grade::Hard,
        "good" => Grade::Good,
        "easy" => Grade::Easy,
        _ => panic!("grade {s}"),
    }
}

#[test]
fn sequences_match_py_fsrs() {
    let s = Scheduler::default();
    let mut seq = String::new();
    let mut card = Card::default();
    let rows = rows("expected.tsv");
    assert!(rows.len() >= 40);
    for r in rows {
        if r[0] != seq {
            seq = r[0].clone();
            card = Card::default();
        }
        let day: i32 = r[2].parse().unwrap();
        card = s.review(&card, grade(&r[3]), day);
        let m = card.memory.unwrap();
        let (st, d, ivl): (f64, f64, i32) = (
            r[4].parse().unwrap(),
            r[5].parse().unwrap(),
            r[6].parse().unwrap(),
        );
        let at = format!("{} step {}", r[0], r[1]);
        assert!(
            (m.stability - st).abs() < 5e-6,
            "{at}: stability {} vs {st}",
            m.stability
        );
        assert!(
            (m.difficulty - d).abs() < 5e-6,
            "{at}: difficulty {} vs {d}",
            m.difficulty
        );
        assert_eq!(card.due - day, ivl, "{at}: interval");
    }
}

#[test]
fn fuzz_ranges_match_py_fsrs() {
    let s = Scheduler::default();
    for r in rows("fuzz.tsv") {
        let (i, lo, hi): (u32, u32, u32) = (
            r[0].parse().unwrap(),
            r[1].parse().unwrap(),
            r[2].parse().unwrap(),
        );
        assert_eq!(s.fuzz_range(i), (lo, hi), "interval {i}");
    }
}
