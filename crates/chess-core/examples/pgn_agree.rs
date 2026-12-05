//! The two PGN readers over whole files (T-091, REVIEW_CODE_HEALTH M5): e.g. a TWIC issue.
//!   cargo run --release -p chess-core --example pgn_agree -- <file.pgn>…
//! Prints each file's games read by both and every disagreement; exits 1 if there is one.

#[path = "../tests/common/agree.rs"]
mod agree;

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut failed = false;
    for path in std::env::args().skip(1) {
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("{path}: {e}");
                return ExitCode::from(2);
            }
        };
        let (both, bad) = agree::disagreements(&bytes);
        println!(
            "{path}: {both} games read by both, {} disagreements",
            bad.len()
        );
        for b in &bad {
            println!("  {b}");
        }
        failed |= !bad.is_empty();
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
