//! Print `fen4 <TAB> h64 <TAB> check` for each FEN on stdin (one per line).
//! Used to pin new vectors in `fixtures/golden/vectors.tsv`.

use std::io::{self, BufRead};

use chess_core::{PosKey, Position, fen4};

fn main() {
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let pos = Position::from_fen(line).expect("valid, legal FEN");
        let key = PosKey::of(&pos);
        println!("{}\t{:016x}\t{:08x}", fen4(&pos), key.h64, key.check);
    }
}
