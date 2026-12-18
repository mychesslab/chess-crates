# MyChessLab's copy of cozy-chess 0.3.4

Upstream: https://github.com/analog-hors/cozy-chess (MIT, `LICENSE`), the crates.io 0.3.4 release
source. Copied 2026-12-18 (session 2026-12-18-2) for the Sentinel's C-11, owner ruled A
(`session/brief/CHESSCORE_TABLE_2026-12-18.md`).

**The one change:** in WebAssembly the 87,988-entry slider table is not written into the
program by `build.rs`; `src/moves.rs` builds it once, at the first rook or bishop lookup, by the
same loop, behind a `OnceLock`. Native builds keep the shipped table, as upstream. It saves
~40 KB gzipped on every MyChessLab page part that uses `chess-core`.

Also: `mcl_built_sliding_table` / `mcl_shipped_sliding_table` (hidden) so `chess-core`'s test
checks the two tables are equal entry for entry; `Cargo.toml` without the benches and their
dev-dependency; `extern crate alloc` (and `std` in WebAssembly) in `src/lib.rs`.

Outside the workspace's lint and format runs (`exclude` in the root `Cargo.toml`): it is
upstream's code, kept as it is. On an upstream release, copy it again and redo the change.
