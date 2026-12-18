//! The Sentinel's C-11 (owner ruled A, 2026-12-18-2): our copy of cozy-chess builds its slider
//! table at start-up in WebAssembly instead of shipping it. The table it builds must be the
//! shipped one, entry for entry (vendor/cozy-chess/MYCHESSLAB.md).

#[test]
fn start_up_slider_table_is_the_shipped_one() {
    let built = cozy_chess::mcl_built_sliding_table();
    // 87,988 entries with magic lookups (cozy-chess-types' SLIDING_MOVE_TABLE_SIZE).
    assert_eq!(built.len(), 87_988);
    // WebAssembly ships none to compare with: there the golden and perft tests, run by
    // ops/check.sh as WebAssembly, use the built table.
    let Some(shipped) = cozy_chess::mcl_shipped_sliding_table() else {
        if cfg!(target_arch = "wasm32") {
            return;
        }
        panic!("native builds ship the table");
    };
    assert_eq!(built.len(), shipped.len());
    let first_diff = built.iter().zip(shipped).position(|(a, b)| a != b);
    assert_eq!(
        first_diff, None,
        "the built table differs from the shipped one"
    );
}
