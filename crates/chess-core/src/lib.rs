//! Every chess rule, once (brief 6.0): the sanitiser, builder, API and eval
//! worker all link this crate, so no rule exists twice.
//!
//! The S-5 subset (S5_PLAN 4.1): SAN replay, FEN4 with legal-only en passant,
//! `h64` + independent 32-bit `check`, 16-bit move packing, last-visit refs,
//! plus time-control classification (T-029). The annotated game for the
//! workspace board and library (WORKSPACE F2) is [`game`].
//! Every value here is a stored contract, pinned by `fixtures/golden`.

mod board;
pub mod game;
mod key;
mod packed;
pub mod pawn_structure;
pub mod pgn;
mod polyglot;
mod refs;
mod replay;
mod setup;
pub mod structure;
pub mod tc;

pub use board::{
    Color, FenError, Move, MoveError, Position, Role, Square, between, line_through, role_value,
};
pub use key::{PosKey, fen4};
pub use packed::{PackError, PackedMove};
pub use refs::{Ref, last_visit_refs};
pub use replay::{ReplayError, positions, replay_san};
pub use setup::Setup;
