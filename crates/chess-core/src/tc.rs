//! Time-control classification (brief 6.4, D-5.4, D-6.4). Ported from the S-5
//! spike's enrich rules; the stored `u8` codes are unchanged.
//!
//! Order: a parseable `TimeControl` tag → the event-name patterns → OTB games
//! fall back to `classical_inferred`, online games to `unknown`.

/// Stored codes (`as u8`); [`Tc::NAMES`] decodes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Tc {
    Classical = 0,
    ClassicalInferred = 1,
    Rapid = 2,
    Blitz = 3,
    /// Ultrabullet folds in here: the stored classes have no ultrabullet.
    Bullet = 4,
    Unknown = 5,
}

impl Tc {
    pub const NAMES: [&str; 6] = [
        "classical",
        "classical_inferred",
        "rapid",
        "blitz",
        "bullet",
        "unknown",
    ];

    pub const ALL: [Tc; 6] = [
        Tc::Classical,
        Tc::ClassicalInferred,
        Tc::Rapid,
        Tc::Blitz,
        Tc::Bullet,
        Tc::Unknown,
    ];

    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    /// Decode a stored code.
    pub fn from_code(code: u8) -> Option<Tc> {
        Self::ALL.get(usize::from(code)).copied()
    }
}

/// Which rule set the class (`tc_source`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum TcSource {
    Tag = 0,
    EventName = 1,
    Inferred = 2,
    /// No rule fired (online game with no tag or event pattern).
    None = 3,
}

impl TcSource {
    pub const NAMES: [&str; 4] = ["tag", "event-name", "inferred", "none"];
    pub const ALL: [TcSource; 4] = [
        TcSource::Tag,
        TcSource::EventName,
        TcSource::Inferred,
        TcSource::None,
    ];

    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }

    /// Decode a stored code.
    pub fn from_code(code: u8) -> Option<TcSource> {
        Self::ALL.get(usize::from(code)).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TcClass {
    pub tc: Tc,
    pub source: TcSource,
    /// The `TimeControl` tag was present but not parseable.
    pub tag_unparsed: bool,
}

/// Classify one game from its `TimeControl` tag and `Event` name.
pub fn classify(tag: Option<&str>, event: &str, online: bool) -> TcClass {
    let tag = tag.map(str::trim).filter(|t| !t.is_empty() && *t != "?");
    let class = |tc, source, tag_unparsed| TcClass {
        tc,
        source,
        tag_unparsed,
    };
    if let Some(tc) = tag.and_then(|t| from_tag(t, online)) {
        return class(tc, TcSource::Tag, false);
    }
    let unparsed = tag.is_some();
    let e = event.to_ascii_lowercase();
    if ["simul", "exhibition", "blindfold"]
        .iter()
        .any(|p| e.contains(p))
    {
        return class(Tc::Unknown, TcSource::EventName, unparsed);
    }
    let rapid = e.contains("rapid");
    let blitz = e.contains("blitz") || e.contains("armageddon") || e.contains("titled tue");
    let bullet = e.contains("bullet");
    match (rapid, blitz, bullet) {
        (false, false, false) if online => match event_minutes_inc(&e) {
            Some(tc) => class(tc, TcSource::EventName, unparsed),
            None => class(Tc::Unknown, TcSource::None, unparsed),
        },
        // An event name that gives the speed away ("Bl", speed chess, GCL, esports; review
        // decision 3, owner 2026-11-21-3), else classical by inference.
        (false, false, false) => match otb_event_speed(&e) {
            Some(tc) => class(tc, TcSource::EventName, unparsed),
            None => class(Tc::ClassicalInferred, TcSource::Inferred, unparsed),
        },
        (true, false, false) => class(Tc::Rapid, TcSource::EventName, unparsed),
        (false, true, false) => class(Tc::Blitz, TcSource::EventName, unparsed),
        (false, false, true) => class(Tc::Bullet, TcSource::EventName, unparsed),
        // "Rapid & Blitz" and the like: D-6.4 overrides not seeded yet.
        _ => class(Tc::Unknown, TcSource::EventName, unparsed),
    }
}

/// A speed the event's name gives away beyond [`classify`]'s words, for an over-the-board game
/// [`classify`] inferred to be classical (no tag, no "rapid"/"blitz" in the name): `Blitz` for
/// TWIC's "Bl" abbreviation ("FIDE World Bl Team"), `Unknown` for formats that mix speeds or are
/// played on screens (speed chess, the Global Chess League, esports, Total Chess) and for
/// tiebreaks and playoffs. `None`: the
/// name says nothing more. Such events had filled top players' classical figures (review
/// 2026-11-21-3).
pub fn otb_event_speed(event: &str) -> Option<Tc> {
    let e = event.to_ascii_lowercase();
    let words: Vec<&str> = e
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    if words.contains(&"bl") {
        return Some(Tc::Blitz);
    }
    // Tiebreaks and playoffs are played faster than their event ("31st Sigeman & Co TB").
    let mixed = [
        "speedchess",
        "speed",
        "gcl",
        "esports",
        "sports",
        "tb",
        "tiebreak",
        "tiebreaks",
        "playoff",
        "playoffs",
    ]
    .iter()
    .any(|w| words.contains(w))
        || e.contains("total chess")
        || e.contains("global chess league")
        || e.contains("tie break")
        || e.contains("tie-break")
        || e.contains("play-off");
    mixed.then_some(Tc::Unknown)
}

/// Online arenas named by their control, e.g. chess.com "1st 3-0 Thu …": a
/// whitespace token `M-S` (minutes, increment seconds), both ≤ 60.
fn event_minutes_inc(event: &str) -> Option<Tc> {
    event.split_whitespace().find_map(|tok| {
        let (m, s) = tok.split_once('-')?;
        let (m, s): (u32, u32) = (m.parse().ok()?, s.parse().ok()?);
        (m <= 60 && s <= 60).then(|| from_tag(&format!("{}+{s}", m * 60), true))?
    })
}

/// Lichess's rule: `est = base + 40 × inc` seconds. `-` (correspondence) and
/// unrecognised text return `None`.
pub fn from_tag(t: &str, online: bool) -> Option<Tc> {
    let (base, inc) = tag_seconds(t, online)?;
    Some(match base + 40 * inc {
        0..180 => Tc::Bullet,
        180..480 => Tc::Blitz,
        480..1500 => Tc::Rapid,
        _ => Tc::Classical,
    })
}

/// `(base, increment)` in seconds. TWIC tags (2026 sample) come in three forms:
/// - `base[+inc]`: seconds online ("180", "300"), but often **minutes** OTB
///   ("90+30", "10+5", "3+2"), so an OTB base under 180 is read as minutes;
/// - FIDE multi-period `40/5400:1800+30`: first period's base, and its
///   increment, else the last period's;
/// - free text with "min" ("90 min + 30 sec", "10 minutes with 3 seconds …"):
///   the first number followed by "min…" is the base in minutes (else the first number:
///   "40 moves in 90 min" is 90 minutes, not 40; review 14-1 #9), a number before "sec" the
///   increment.
pub fn tag_seconds(t: &str, online: bool) -> Option<(u32, u32)> {
    let lower = t.to_ascii_lowercase();
    if lower.contains("min") {
        let nums = numbers_and_units(&lower);
        let base = nums
            .iter()
            .find(|(_, unit)| unit.starts_with("min"))
            .or(nums.first())?
            .0
            .saturating_mul(60);
        let inc = nums
            .iter()
            .find(|(_, unit)| unit.starts_with("sec"))
            .map_or(0, |n| n.0);
        return Some((base, inc));
    }
    let period = |p: &str| -> Option<(u32, Option<u32>)> {
        let p = p.rsplit('/').next()?;
        match p.split_once('+') {
            Some((b, i)) => Some((b.trim().parse().ok()?, Some(i.trim().parse().ok()?))),
            None => Some((p.trim().parse().ok()?, None)),
        }
    };
    let periods: Vec<&str> = t.split(':').collect();
    let (base, inc) = period(periods[0])?;
    let inc = match inc {
        Some(i) => i,
        None => period(periods.last()?)?.1.unwrap_or(0),
    };
    if !online && base < 180 {
        Some((base * 60, inc))
    } else {
        Some((base, inc))
    }
}

/// Each run of digits with the letters that follow it ("90min" → (90, "min")).
fn numbers_and_units(s: &str) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        let Some(mut n) = c.to_digit(10) else {
            continue;
        };
        while let Some(d) = chars.peek().and_then(|c| c.to_digit(10)) {
            n = n.saturating_mul(10).saturating_add(d);
            chars.next();
        }
        while chars.peek().is_some_and(|c| *c == ' ' || *c == '.') {
            chars.next();
        }
        let mut unit = String::new();
        while let Some(c) = chars.peek().filter(|c| c.is_ascii_alphabetic()) {
            unit.push(*c);
            chars.next();
        }
        out.push((n, unit));
    }
    out
}

#[cfg(test)]
mod tests {

    #[test]
    fn otb_event_names_that_give_the_speed_away() {
        assert_eq!(otb_event_speed("FIDE World Bl Team"), Some(Tc::Blitz));
        assert_eq!(otb_event_speed("SpeedChess Final 2025"), Some(Tc::Unknown));
        assert_eq!(
            otb_event_speed("Speed Chess Championship"),
            Some(Tc::Unknown)
        );
        assert_eq!(otb_event_speed("TechM GCL 2026"), Some(Tc::Unknown));
        assert_eq!(
            otb_event_speed("Tech Mahindra Global Chess League"),
            Some(Tc::Unknown)
        );
        assert_eq!(otb_event_speed("Esports World Cup 2025"), Some(Tc::Unknown));
        assert_eq!(otb_event_speed("ASEAN E-Sports"), Some(Tc::Unknown));
        assert_eq!(otb_event_speed("Total Chess Pilot GpC"), Some(Tc::Unknown));
        assert_eq!(otb_event_speed("31st Sigeman & Co TB"), Some(Tc::Unknown));
        assert_eq!(otb_event_speed("ch-GBR Play-off"), Some(Tc::Unknown));
        assert_eq!(otb_event_speed("World Cup Tiebreaks"), Some(Tc::Unknown));
        assert_eq!(otb_event_speed("31st Sigeman & Co 2026"), None);
        // Classical events stay classical (no word gives a speed away).
        assert_eq!(otb_event_speed("81st Tata Steel GpA"), None);
        assert_eq!(otb_event_speed("8th Norway Chess 2020"), None);
        assert_eq!(otb_event_speed("Blackpool Open"), None);
        assert_eq!(otb_event_speed("Bled Olympiad"), None);
        // classify takes it for an untagged over-the-board game; a tag still wins.
        let c = classify(None, "FIDE World Bl Team", false);
        assert_eq!((c.tc, c.source), (Tc::Blitz, TcSource::EventName));
        let c = classify(None, "SpeedChess Final 2025", false);
        assert_eq!((c.tc, c.source), (Tc::Unknown, TcSource::EventName));
        assert_eq!(
            classify(Some("5400+30"), "TechM GCL 2026", false).tc,
            Tc::Classical
        );
        assert_eq!(
            classify(None, "81st Tata Steel GpA", false).tc,
            Tc::ClassicalInferred
        );
    }

    use super::*;

    #[test]
    fn codes_round_trip() {
        for t in Tc::ALL {
            assert_eq!(Tc::from_code(t as u8), Some(t));
        }
        for s in TcSource::ALL {
            assert_eq!(TcSource::from_code(s as u8), Some(s));
        }
        assert_eq!(Tc::from_code(6), None);
        assert_eq!(TcSource::from_code(4), None);
    }

    fn c(tag: Option<&str>, event: &str, online: bool) -> (Tc, TcSource, bool) {
        let k = classify(tag, event, online);
        (k.tc, k.source, k.tag_unparsed)
    }

    #[test]
    fn classify_rules() {
        use Tc::*;
        use TcSource as S;
        let otb = |t, e| c(t, e, false);
        assert_eq!(otb(Some("180+2"), "x"), (Blitz, S::Tag, false));
        assert_eq!(otb(Some("600+5"), "x"), (Rapid, S::Tag, false));
        assert_eq!(otb(Some("5400+30"), "x"), (Classical, S::Tag, false));
        assert_eq!(c(Some("60"), "x", true), (Bullet, S::Tag, false));
        assert_eq!(
            otb(None, "Norway Chess 2026"),
            (ClassicalInferred, S::Inferred, false)
        );
        assert_eq!(otb(None, "World Rapid 2025"), (Rapid, S::EventName, false));
        assert_eq!(
            otb(None, "Armageddon tiebreak"),
            (Blitz, S::EventName, false)
        );
        assert_eq!(
            otb(None, "Superbet Rapid & Blitz"),
            (Unknown, S::EventName, false)
        );
        assert_eq!(otb(None, "Carlsen simul"), (Unknown, S::EventName, false));
        assert_eq!(
            otb(Some("bogus"), "Open"),
            (ClassicalInferred, S::Inferred, true)
        );
        assert_eq!(c(None, "Some online open", true), (Unknown, S::None, false));
        assert_eq!(
            c(None, "Titled Tuesday", true),
            (Blitz, S::EventName, false)
        );
        assert_eq!(
            c(None, "1st 3-0 Thu 1st Oct 2026", true),
            (Blitz, S::EventName, false)
        );
        assert_eq!(
            c(None, "Bundesliga 2025-26", true),
            (Unknown, S::None, false)
        );
    }

    #[test]
    fn tag_formats_seen_in_twic() {
        use Tc::*;
        // Formats seen in TWIC 1661–1665.
        assert_eq!(from_tag("40/5400:1800+30", false), Some(Classical));
        assert_eq!(from_tag("40/5400+30:1800+30", false), Some(Classical));
        assert_eq!(from_tag("90+30", false), Some(Classical));
        assert_eq!(from_tag("10+5", false), Some(Rapid));
        assert_eq!(from_tag("12+5", false), Some(Rapid));
        assert_eq!(from_tag("3+2", false), Some(Blitz));
        assert_eq!(from_tag("2700+30", false), Some(Classical));
        assert_eq!(from_tag("180", true), Some(Blitz));
        assert_eq!(from_tag("300", true), Some(Blitz));
        assert_eq!(
            from_tag(
                "100 minutes/40 moves + 40 minutes/rest with 30 seconds increment from move 1.",
                false
            ),
            Some(Classical)
        );
        assert_eq!(
            from_tag("10 minutes with 3 seconds increment", false),
            Some(Rapid)
        );
        assert_eq!(
            from_tag("90 min. + 30 sec. increment from move 1", false),
            Some(Classical)
        );
        assert_eq!(
            from_tag("90min + 30sec/move + 30min/move 40", false),
            Some(Classical)
        );
        assert_eq!(from_tag("-", false), None);
    }

    /// A move count before the minutes (review 14-1 #9). Expected values by hand: the base is
    /// the number followed by "min", in minutes; the increment the number before "sec".
    #[test]
    fn move_count_before_the_minutes() {
        // 90 min = 5,400 s, 30 s increment.
        assert_eq!(
            tag_seconds("40 moves in 90 min + 30 sec", false),
            Some((5400, 30))
        );
        // 100 min = 6,000 s (the second period's 50 minutes don't count), 30 s increment.
        assert_eq!(
            tag_seconds(
                "40 moves in 100 minutes, then 50 minutes + 30 seconds",
                false
            ),
            Some((6000, 30))
        );
        // 10 min = 600 s, no increment: 600 + 40 × 0 = 600, rapid (480..1500), not classical.
        assert_eq!(tag_seconds("25 moves in 10 min", false), Some((600, 0)));
        assert_eq!(from_tag("25 moves in 10 min", false), Some(Tc::Rapid));
    }
}
