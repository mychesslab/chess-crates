#![cfg_attr(not(any(feature = "std", test)), no_std)]
#![deny(missing_docs)]
#![doc = include_str!("../README.md")]

// MyChessLab (C-11): the start-up slider table needs a heap (alloc) and, in WebAssembly, a
// OnceLock (std, which wasm32-unknown-unknown has).
extern crate alloc;
#[cfg(target_arch = "wasm32")]
extern crate std;

use cozy_chess_types::*;

pub use color::*;
pub use piece::*;
pub use square::*;
pub use file::*;
pub use rank::*;
pub use bitboard::*;
pub use castling::*;
pub use chess_move::*;

mod board;
mod moves;
pub mod util;

pub use board::*;
pub use moves::*;
