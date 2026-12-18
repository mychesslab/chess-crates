# MyChessLab chess crates

A read-only copy of four crates from MyChessLab (mychesslab.uk), published so that our sister apps and anyone else can build on them. Each sync is one commit, tagged `mcl-<commit>` after the MyChessLab commit it was taken from. Pin a tag or a commit. Changes are made in MyChessLab and synced here; pull requests on this copy aren't merged.

| Crate | What it is |
|---|---|
| `crates/chess-core` | Every chess rule, once: SAN and UCI, FEN and FEN4, position keys (Polyglot h64 + a check hash), move packing, PGN reading |
| `crates/pieces` | The list of piece sets |
| `crates/board` | `<Board>`: an SVG chess board as a Leptos component (legality from `chess-core`); the piece sets' SVGs in `crates/board/pieces/<set>/` |
| `crates/srs` | The repertoire trainer's scheduler: FSRS-6 with its default parameters, one grade per card a day |
| `vendor/cozy-chess` | `chess-core`'s move generator: a copy of [cozy-chess](https://github.com/analog-hors/cozy-chess) 0.3.4 by analog-hors, changed only so WebAssembly builds its slider table at start-up instead of shipping it (`MYCHESSLAB.md`) |

`fixtures/golden/` holds the test fixtures these crates' tests read. Expected values there are hand-derived or independently sourced (see its README). Comments may name MyChessLab's internal documents; they aren't published.

## Licence

The code is dual-licensed under the MIT licence or the Apache Licence 2.0, at your option (`LICENSE-MIT`, `LICENSE-APACHE`). Each piece set in `crates/board/pieces/<set>/` carries its own `LICENSE`: cburnett BSD-3-Clause, celtic, fantasy and spatial MIT, chessnut Apache-2.0, rhosgfx CC0. `vendor/cozy-chess` is analog-hors's, under its own MIT `LICENSE`.
