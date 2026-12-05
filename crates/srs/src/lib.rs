//! The repertoire trainer's scheduler (T-140 R4, `session/brief/REPERTOIRE_R4.md` D-R4.2 A):
//! FSRS-6 with its published default parameters.
//!
//! A card is one thing to remember ("here I play this"). It keeps two numbers: **stability**
//! (days until the chance of remembering it falls to 90%) and **difficulty** (1–10). Each grade
//! updates both, and the next review falls on the day the chance falls to the target retention.
//!
//! Ours differs from Anki's use in one way: a card is graded at most once a day (a slip comes back
//! in the session ungraded), so there are no same-day learning steps. With no steps and no fuzz,
//! every figure here equals the reference implementation's (py-fsrs 6.3.2,
//! `fixtures/golden/srs/`). Days are whole day numbers (the caller picks the calendar).
//!
//! No dependencies, so the trainer page runs the same code offline.

/// FSRS-6's default parameters (py-fsrs 6.3.2 `DEFAULT_PARAMETERS`).
pub const DEFAULT_W: [f64; 21] = [
    0.212, 1.2931, 2.3065, 8.2956, 6.4133, 0.8334, 3.0194, 0.001, 1.8722, 0.1666, 0.796, 1.4835,
    0.0614, 0.2629, 1.6483, 0.6014, 1.8729, 0.5425, 0.0912, 0.0658, 0.1542,
];

const STABILITY_MIN: f64 = 0.001;
const DIFFICULTY_MIN: f64 = 1.0;
const DIFFICULTY_MAX: f64 = 10.0;

/// How a review went. The trainer grades by itself (D-R4.3 A): the main move first time is
/// Good, an "also fine" move is Good too (D-R4.3, as revised), a wrong move is Again. Hard and
/// Easy are kept for the model and for later use (a hint, a "know it cold" tap).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    Again = 1,
    Hard = 2,
    Good = 3,
    Easy = 4,
}

impl Grade {
    fn n(self) -> f64 {
        f64::from(self as u8)
    }
}

/// What the model knows about a card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Memory {
    pub stability: f64,
    pub difficulty: f64,
}

/// A card's schedule. `memory` and `last` are `None` until its first review.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Card {
    pub memory: Option<Memory>,
    /// The day of the last review.
    pub last: Option<i32>,
    /// The day it's due (meaningless before the first review).
    pub due: i32,
    pub reps: u32,
    pub lapses: u32,
}

/// The scheduler's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scheduler {
    pub w: [f64; 21],
    /// The chance of remembering a card on the day it's due (0.9 by default).
    pub retention: f64,
    /// The longest gap, in days.
    pub max_interval: u32,
}

impl Default for Scheduler {
    fn default() -> Self {
        Self {
            w: DEFAULT_W,
            retention: 0.9,
            max_interval: 36_500,
        }
    }
}

impl Scheduler {
    fn decay(&self) -> f64 {
        -self.w[20]
    }

    fn factor(&self) -> f64 {
        0.9_f64.powf(1.0 / self.decay()) - 1.0
    }

    /// The chance of remembering a card `elapsed` days after its last review.
    pub fn retrievability(&self, m: Memory, elapsed: u32) -> f64 {
        (1.0 + self.factor() * f64::from(elapsed) / m.stability).powf(self.decay())
    }

    /// Grades `card` on `day`; returns the card with its new memory and due day (no fuzz: see
    /// [`fuzz`] for spreading cards learnt together).
    pub fn review(&self, card: &Card, grade: Grade, day: i32) -> Card {
        let memory = match (card.memory, card.last) {
            (Some(m), Some(last)) => {
                let elapsed = day - last;
                let stability = if elapsed < 1 {
                    self.short_term_stability(m.stability, grade)
                } else {
                    let r = self.retrievability(m, elapsed as u32);
                    self.next_stability(m, r, grade)
                };
                Memory {
                    stability,
                    difficulty: self.next_difficulty(m.difficulty, grade),
                }
            }
            _ => Memory {
                stability: self.w[grade as usize - 1].max(STABILITY_MIN),
                difficulty: self
                    .initial_difficulty(grade)
                    .clamp(DIFFICULTY_MIN, DIFFICULTY_MAX),
            },
        };
        let interval = self.interval(memory.stability);
        Card {
            memory: Some(memory),
            last: Some(day),
            due: day + interval as i32,
            reps: card.reps + 1,
            lapses: card.lapses + u32::from(grade == Grade::Again && card.memory.is_some()),
        }
    }

    /// The gap, in whole days, after which the chance of remembering falls to the target.
    pub fn interval(&self, stability: f64) -> u32 {
        let days = stability / self.factor() * (self.retention.powf(1.0 / self.decay()) - 1.0);
        // py-fsrs rounds with Python's round(), which rounds halves to even.
        (days.round_ties_even().max(1.0) as u32).min(self.max_interval)
    }

    fn initial_difficulty(&self, g: Grade) -> f64 {
        self.w[4] - (self.w[5] * (g.n() - 1.0)).exp() + 1.0
    }

    fn next_difficulty(&self, d: f64, g: Grade) -> f64 {
        let delta = -(self.w[6] * (g.n() - 3.0));
        let damped = d + (10.0 - d) * delta / 9.0;
        let easy = self.initial_difficulty(Grade::Easy);
        (self.w[7] * easy + (1.0 - self.w[7]) * damped).clamp(DIFFICULTY_MIN, DIFFICULTY_MAX)
    }

    fn short_term_stability(&self, s: f64, g: Grade) -> f64 {
        let mut inc = (self.w[17] * (g.n() - 3.0 + self.w[18])).exp() * s.powf(-self.w[19]);
        if g != Grade::Again {
            inc = inc.max(1.0);
        }
        (s * inc).max(STABILITY_MIN)
    }

    fn next_stability(&self, m: Memory, r: f64, g: Grade) -> f64 {
        let (d, s) = (m.difficulty, m.stability);
        let next = if g == Grade::Again {
            let long = self.w[11]
                * d.powf(-self.w[12])
                * ((s + 1.0).powf(self.w[13]) - 1.0)
                * ((1.0 - r) * self.w[14]).exp();
            let short = s / (self.w[17] * self.w[18]).exp();
            long.min(short)
        } else {
            let hard = if g == Grade::Hard { self.w[15] } else { 1.0 };
            let easy = if g == Grade::Easy { self.w[16] } else { 1.0 };
            s * (1.0
                + self.w[8].exp()
                    * (11.0 - d)
                    * s.powf(-self.w[9])
                    * (((1.0 - r) * self.w[10]).exp() - 1.0)
                    * hard
                    * easy)
        };
        next.max(STABILITY_MIN)
    }

    /// The range a gap of `interval` days may be spread over, as py-fsrs's fuzz: none under 3
    /// days, then about ±15%, narrowing to ±5% for long gaps.
    pub fn fuzz_range(&self, interval: u32) -> (u32, u32) {
        if interval < 3 {
            return (interval, interval);
        }
        let i = f64::from(interval);
        let mut delta = 1.0;
        for (start, end, factor) in [
            (2.5, 7.0, 0.15),
            (7.0, 20.0, 0.1),
            (20.0, f64::INFINITY, 0.05),
        ] {
            delta += factor * (i.min(end) - start).max(0.0);
        }
        let max = ((i + delta).round_ties_even() as u32).min(self.max_interval);
        let min = ((i - delta).round_ties_even() as u32).max(2).min(max);
        (min, max)
    }
}

/// `interval` spread over its fuzz range, picked by `seed` (the same seed, the same day: a card
/// reviewed twice from two devices lands on one due day). Cards learnt together then fall due on
/// different days.
pub fn fuzz(s: &Scheduler, interval: u32, seed: u64) -> u32 {
    let (lo, hi) = s.fuzz_range(interval);
    lo + (splitmix(seed) % u64::from(hi - lo + 1)) as u32
}

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_card_good_is_due_in_two_days() {
        let c = Scheduler::default().review(&Card::default(), Grade::Good, 100);
        assert_eq!((c.due, c.reps, c.lapses), (102, 1, 0));
    }

    #[test]
    fn a_first_again_is_not_a_lapse() {
        let s = Scheduler::default();
        let c = s.review(&Card::default(), Grade::Again, 0);
        assert_eq!(c.lapses, 0);
        let c = s.review(&s.review(&c, Grade::Good, 1), Grade::Again, 3);
        assert_eq!(c.lapses, 1);
    }

    #[test]
    fn fuzz_stays_in_range_and_repeats() {
        let s = Scheduler::default();
        for seed in 0..500 {
            let d = fuzz(&s, 100, seed);
            assert!((93..=108).contains(&d));
            assert_eq!(d, fuzz(&s, 100, seed));
        }
        assert_eq!(fuzz(&s, 2, 7), 2);
    }
}
