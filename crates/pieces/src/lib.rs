//! The piece sets the site ships (D-B.5), on their own with no dependencies so the API can
//! check a chosen set without pulling in Leptos (D-SH.2, `session/brief/SHELL.md`). `board`
//! re-exports all of this; the art itself lives in `crates/board/pieces/<id>/`.

/// A piece set shipped in `pieces/<id>/` (12 SVGs, `LICENSE`, `SOURCE.md`), served by the
/// host at `{base}/<id>/` (D-B.5). Licences are all on the permissive allow-list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PieceSet {
    pub id: &'static str,
    pub name: &'static str,
    pub artist: &'static str,
    pub licence: &'static str,
}

pub const PIECE_SETS: &[PieceSet] = &[
    PieceSet {
        id: "cburnett",
        name: "Classic",
        artist: "Colin M.L. Burnett, with later edits by Wikimedia Commons contributors",
        licence: "BSD-3-Clause",
    },
    PieceSet {
        id: "chessnut",
        name: "Chessnut",
        artist: "Alexis Luengas",
        licence: "Apache-2.0",
    },
    PieceSet {
        id: "rhosgfx",
        name: "Rhos",
        artist: "RhosGFX",
        licence: "CC0-1.0",
    },
    PieceSet {
        id: "fantasy",
        name: "Fantasy",
        artist: "Maurizio Monge",
        licence: "MIT",
    },
    PieceSet {
        id: "celtic",
        name: "Celtic",
        artist: "Maurizio Monge",
        licence: "MIT",
    },
    PieceSet {
        id: "spatial",
        name: "Spatial",
        artist: "Maurizio Monge",
        licence: "MIT",
    },
];

/// The set a user gets until they choose another in settings.
pub const DEFAULT_PIECE_SET: &str = "cburnett";

pub fn piece_set(id: &str) -> Option<&'static PieceSet> {
    PIECE_SETS.iter().find(|s| s.id == id)
}

/// The shape the accounts database checks (`^[a-z0-9-]{1,30}$`); the list itself is checked
/// here and in the API, so adding a set needs no migration (D-SH.2).
pub fn id_shape_ok(id: &str) -> bool {
    (1..=30).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_listed() {
        assert!(piece_set(DEFAULT_PIECE_SET).is_some());
    }

    #[test]
    fn ids_are_unique_and_fit_the_database_shape() {
        for (i, s) in PIECE_SETS.iter().enumerate() {
            assert!(id_shape_ok(s.id), "{} doesn't fit the shape", s.id);
            assert!(
                PIECE_SETS[..i].iter().all(|t| t.id != s.id),
                "{} listed twice",
                s.id
            );
        }
    }

    #[test]
    fn shape() {
        for ok in ["a", "cburnett", "kiwen-suwi", "set2", &"x".repeat(30)] {
            assert!(id_shape_ok(ok), "{ok}");
        }
        for bad in ["", "Classic", "a_b", "a b", "ä", "../x", &"x".repeat(31)] {
            assert!(!id_shape_ok(bad), "{bad}");
        }
    }
}
