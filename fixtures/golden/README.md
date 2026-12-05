# Golden fixture

The fixture that pins every `chess-core` rule (brief 5.11 #6, S5_PLAN 4.3). It carries into the rebuild unchanged. **Expected values are hand-derived or independently sourced. Never regenerate them from the code to make a test pass**: a failure means the code or the hand derivation is wrong, and you decide which by reasoning, not by overwriting.

| File | Contents | Source of truth |
|---|---|---|
| `vectors.tsv` | input FEN → FEN4, `h64`, `check` | `h64` rows marked `polyglot` are the published Polyglot reference values (independent). `pinned` rows and every `check` value were produced once by `cargo run -p chess-core --example keys` and frozen. They catch drift; they don't prove correctness |
| `games.pgn` | fixture games, each tagged `[FixtureId "Gnnn"]` and `[Note "…"]` | |
| `expected/refs.tsv` | per game: `ply, fen4, move` of every last-visit ref (D-5.2), `END` at the final position | Hand-derived from the moves |
| `explorer/` | explorer answers (S5_GOLDEN_PLAN): 35 designed games as fake TWIC issues 9001–9002 + a fake Lichess selection; `expected/explorer.tsv` (191 rows: 14 positions × 4 fills × 5 filters), `expected/explorer_games.tsv` (top/recent lists) | Hand-derived in `explorer/WORKINGS.md`, then checked against `explorer/oracle.py` (python-chess, written from the rules, not from our code): 0 differences on 2026-10-11 |
| `annotated/` | the annotated game (WORKSPACE F2): `NN-name.in.pgn` inputs, `NN-name.out.pgn` their normal form (`session/brief/PGN_NORMAL_FORM.md`), `06-errors.expected.tsv` the refusals and warnings with lines; tested by `crates/chess-core/tests/annotated.rs` (each input → its output, each output a fixed point) | Inputs hand-written (01 is the Opera game's moves, public domain; comments ours), move legality and check marks confirmed with python-chess 1.11. Outputs hand-derived from the written rule; line filling by `annotated/wrap.py`, which knows no chess. Not the owner's real exports yet: those make the F2 round-trip set (ruling #14) |
| `puzzles/` | puzzles stage 1 (`spec/PUZZLES.md` §13): `lichess20.csv` 20 rows of Lichess's puzzle file (CC0, 2 Oct 2026; one per theme kind: mates in 1–5, en passant, castling, under-promotion, defensive, equality, super GM, opening, under 20 plays…), `expected.tsv` their line length, final mate, trivial recapture, few plays and final FEN; `handmade.tsv` hand-made positions for the trivial-recapture rule and an alternative mate; the Glicko-2 values in `crates/puzzles/tests/golden.rs` | `expected.tsv` written by `puzzles/oracle.py` (python-chess 1.11, from the spec's rules, not our code). `handmade.tsv` hand-derived, then confirmed by the oracle (0 differences, 2026-10-23). Glicko-2: Glickman's worked example (glicko2.pdf: 1464.06 / 151.52 / 0.05999) |
| `srs/` | the repertoire trainer's scheduler (FSRS-6, REPERTOIRE_R4 D-R4.2): `expected.tsv` 10 grade sequences (47 reviews: stability, difficulty, interval), `fuzz.tsv` the fuzz range for 403 intervals; tested by `crates/srs/tests/golden.rs` | Written by py-fsrs 6.3.2 (the reference implementation, MIT) through `oracle.py` and `fuzz_oracle.py`, with no steps and no fuzz; independent of our code. Python's `round()` rounds halves to even, so ours does too |
| `tablebase/` | the endgame tables (T-194): `lichess.jsonl` 400 positions of 2–5 pieces (15 hand-picked: Lucena, bishop and knight, mate, stalemate, en passant; the rest random legal placements over every material, more of the materials with cursed wins and of en passant), each with its category, DTZ and every legal move's; tested by `crates/tablebase/tests/lichess.rs` against the Syzygy files on Hostbrr | Lichess's tablebase API (tablebase.lichess.ovh, its own Syzygy reader), fetched by `ops/tablebase/golden.py` on 2026-11-14; independent of our code. Where a table stores DTZ in moves, ours is marked rounded and may be one ply short of Lichess's precise value |

## Coverage so far (4 of ~100 games)
- [x] G001 game ending by repetition (one `END`, at a position visited earlier)
- [x] G002 repeat-then-deviate (the start position is credited the deviation)
- [x] G003 legal en passant in FEN4
- [x] G004 both castlings, castling rights in FEN4, castling packed as the king's move
- [x] Pinned en passant dropped: `vectors.tsv` + unit test (a game reaching it is still to add)
- [x] Promotion to each piece: unit test over all legal moves (a game is still to add)
- [x] Forced `h64` collision separated by `check` (`chess-core` level; S-5 harness extends it to hot and cold paths)
- [x] Transposition (explorer set: P09, P10 from both move orders); naming it waits for `pos_opening` (5.6a)
- [x] Short GM draw duplicated in two "issues" (explorer set X05 = X13): dedup (brief 6.3) keeps X13, X05 not counted (WORKINGS §6)
- [x] `classical_inferred`, "Rapid & Blitz" and `INT` games; unknown-title player (explorer set)
- [ ] The remaining real games from TWIC, up to ~100
- [x] Explorer answers: 14 positions × 4 fills × 5 filter sets (hot at T = 8: OTB P01–P04, P09; club P01)
- [x] Builder end-to-end test (`spikes/s5/builder/tests/explorer_golden.rs`): refs scan + hot tables + L5 = hand answers
- [ ] The same answers through the S-5 thin API (4.2)
