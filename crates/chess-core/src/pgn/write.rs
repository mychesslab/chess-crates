//! Writing our games as PGN: one writer for every export (single games in the game viewer, a
//! position's games, PGN packs later; `session/brief/EXPORT.md` D-XP.3). Our normalised headers
//! only: never a source's own annotations or tags (D-4.6).

/// A game as we export it. Dates are ours (`YYYY-MM-DD`, `YYYY-MM`, `YYYY` or empty).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExportGame {
    pub event: String,
    /// Where it was played; a Lichess game's page is used instead (see [`ExportGame::to_pgn`]).
    pub site: Option<String>,
    pub date: String,
    pub round: Option<String>,
    pub white: String,
    pub black: String,
    /// `1-0`, `0-1`, `1/2-1/2` or `*`.
    pub result: String,
    pub white_title: Option<String>,
    pub black_title: Option<String>,
    pub white_elo: Option<u16>,
    pub black_elo: Option<u16>,
    /// Our opening (the deepest named position on the game's path): (ECO, name).
    pub opening: Option<(String, String)>,
    /// `twic:<issue>:<n>`, `lichess:<id>` or `lichess:<id>@<account>` (a store game).
    pub natural_id: String,
    /// The moves in SAN from the standard start.
    pub sans: Vec<String>,
}

/// `YYYY-MM-DD` / `YYYY-MM` / `YYYY` / empty → PGN's `YYYY.MM.DD` with `??` for the unknown.
pub fn pgn_date(d: &str) -> String {
    let mut parts: Vec<&str> = d.split('-').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        parts.push("????");
    }
    while parts.len() < 3 {
        parts.push("??");
    }
    parts.join(".")
}

/// Where a game came from, in words, and its Lichess page for Lichess games.
fn source(natural_id: &str) -> (String, Option<String>) {
    let mut p = natural_id.split(':');
    match (p.next(), p.next(), p.next()) {
        (Some("twic"), Some(issue), Some(_)) => (format!("The Week in Chess, issue {issue}"), None),
        // A store game carries the account it was read under (`lichess:<id>@<account>`).
        (Some("lichess"), Some(id), None) => (
            "Lichess (CC0)".into(),
            Some(format!(
                "https://lichess.org/{}",
                id.split_once('@').map_or(id, |(g, _)| g)
            )),
        ),
        _ => (natural_id.to_owned(), None),
    }
}

fn tag(out: &mut String, k: &str, v: &str) {
    let v = v.replace('\\', "\\\\").replace('"', "\\\"");
    out.push('[');
    out.push_str(k);
    out.push_str(" \"");
    out.push_str(&v);
    out.push_str("\"]\n");
}

impl ExportGame {
    /// The game as PGN: the seven-tag roster, titles and ratings when known, our ECO and
    /// opening, `Source` and `MyChessLabId`, then the moves wrapped under 80 columns.
    pub fn to_pgn(&self) -> String {
        let (src, lichess) = source(&self.natural_id);
        let mut out = String::new();
        tag(&mut out, "Event", &self.event);
        let site = lichess.or_else(|| self.site.clone()).unwrap_or("?".into());
        tag(&mut out, "Site", &site);
        tag(&mut out, "Date", &pgn_date(&self.date));
        tag(&mut out, "Round", self.round.as_deref().unwrap_or("?"));
        tag(&mut out, "White", &self.white);
        tag(&mut out, "Black", &self.black);
        tag(&mut out, "Result", &self.result);
        for (side, title, elo) in [
            ("White", &self.white_title, self.white_elo),
            ("Black", &self.black_title, self.black_elo),
        ] {
            if let Some(t) = title.as_deref().filter(|t| *t != "unknown") {
                tag(&mut out, &format!("{side}Title"), t);
            }
            if let Some(r) = elo {
                tag(&mut out, &format!("{side}Elo"), &r.to_string());
            }
        }
        if let Some((eco, name)) = &self.opening {
            tag(&mut out, "ECO", eco);
            tag(&mut out, "Opening", name);
        }
        tag(&mut out, "Source", &src);
        tag(&mut out, "MyChessLabId", &self.natural_id);
        out.push('\n');
        let mut line = String::new();
        let mut push = |t: &str, out: &mut String| {
            if !line.is_empty() && line.len() + 1 + t.len() > 79 {
                out.push_str(&line);
                out.push('\n');
                line.clear();
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(t);
        };
        for (i, san) in self.sans.iter().enumerate() {
            if i % 2 == 0 {
                push(&format!("{}.", i / 2 + 1), &mut out);
            }
            push(san, &mut out);
        }
        push(&self.result, &mut out);
        out.push_str(&line);
        out.push_str("\n\n");
        out
    }

    /// A file name for one game, e.g. `carlsen-caruana-2024.pgn` (ASCII only: Unicode case
    /// tables would cost the site's WebAssembly several KB).
    pub fn file_name(&self) -> String {
        let surname = |n: &str| {
            n.split(',')
                .next()
                .unwrap_or(n)
                .bytes()
                .filter(u8::is_ascii_alphanumeric)
                .map(|b| char::from(b.to_ascii_lowercase()))
                .collect::<String>()
        };
        let mut name = format!("{}-{}", surname(&self.white), surname(&self.black));
        if let Some(y) = self.date.get(..4) {
            name.push('-');
            name.push_str(y);
        }
        format!("{name}.pgn")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(id: &str, date: &str) -> ExportGame {
        ExportGame {
            event: "Norway \"Chess\"".into(),
            site: Some("Stavanger NOR".into()),
            date: date.into(),
            round: Some("5.1".into()),
            white: "Carlsen, Magnus".into(),
            black: "Caruana, Fabiano".into(),
            result: "1/2-1/2".into(),
            white_title: Some("GM".into()),
            black_title: Some("unknown".into()),
            white_elo: Some(2850),
            black_elo: None,
            opening: Some(("B90".into(), "Sicilian Defense: Najdorf Variation".into())),
            natural_id: id.into(),
            sans: ["e4", "c5", "Nf3"].map(String::from).to_vec(),
        }
    }

    #[test]
    fn pgn_has_our_headers_source_and_moves() {
        let p = game("twic:1665:0412", "2024-06").to_pgn();
        assert!(p.starts_with("[Event \"Norway \\\"Chess\\\"\"]\n[Site \"Stavanger NOR\"]\n[Date \"2024.06.??\"]\n[Round \"5.1\"]\n"), "{p}");
        assert!(p.contains("[WhiteTitle \"GM\"]\n[WhiteElo \"2850\"]\n"));
        assert!(!p.contains("BlackTitle") && !p.contains("BlackElo"));
        assert!(p.contains("[ECO \"B90\"]\n[Opening \"Sicilian Defense: Najdorf Variation\"]\n[Source \"The Week in Chess, issue 1665\"]\n[MyChessLabId \"twic:1665:0412\"]\n\n"));
        assert!(p.ends_with("\n1. e4 c5 2. Nf3 1/2-1/2\n\n"), "{p}");
        let l = game("lichess:abcdEFGH", "").to_pgn();
        assert!(
            l.contains("[Site \"https://lichess.org/abcdEFGH\"]")
                && l.contains("[Date \"????.??.??\"]")
        );
        assert_eq!(
            game("twic:1:1", "2024-06-02").file_name(),
            "carlsen-caruana-2024.pgn"
        );
    }

    #[test]
    fn long_games_wrap_under_80() {
        let mut g = game("twic:1:1", "2024");
        g.sans = (0..120)
            .map(|i| {
                if i % 2 == 0 {
                    "Nf3".into()
                } else {
                    "Nf6".into()
                }
            })
            .collect();
        assert!(g.to_pgn().lines().all(|l| l.len() < 80));
    }

    #[test]
    fn store_games_link_to_the_game() {
        // `lichess:<id>@<account>`: the link is the game's own page, the ID kept whole.
        let l = game("lichess:abcdEFGH@knightowl_77", "").to_pgn();
        assert!(l.contains("[Site \"https://lichess.org/abcdEFGH\"]"), "{l}");
        assert!(
            l.contains("[MyChessLabId \"lichess:abcdEFGH@knightowl_77\"]"),
            "{l}"
        );
    }
}
