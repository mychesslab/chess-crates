"""Writes srs/expected.tsv from py-fsrs (the FSRS reference implementation, MIT; version pinned
below), not from our code. Run: python3 -I oracle.py > expected.tsv in a venv with fsrs==6.3.2.

Our scheduler grades a card at most once a day and has no same-day steps, so the reference runs
with no learning or relearning steps and no fuzz (fuzz is tested by its range, `fuzz.tsv`)."""
import sys
from datetime import datetime, timedelta, timezone

import fsrs
from fsrs import Card, Rating, Scheduler

assert fsrs.__version__ if hasattr(fsrs, "__version__") else True
S = Scheduler(learning_steps=(), relearning_steps=(), enable_fuzzing=False)
T0 = datetime(2026, 1, 1, 12, tzinfo=timezone.utc)
R = {"again": Rating.Again, "hard": Rating.Hard, "good": Rating.Good, "easy": Rating.Easy}

# name: [(day, grade)]; "due" as the day means on the day the card fell due, "+n"/"-n" relative to it.
SEQS = {
    "good-only": ["0 good", "due good", "due good", "due good", "due good", "due good"],
    "first-again": ["0 again", "due good", "due good", "due good"],
    "first-hard": ["0 hard", "due good", "due hard", "due good"],
    "first-easy": ["0 easy", "due easy", "due good"],
    "lapse-then-recover": ["0 good", "due good", "due good", "due again", "due good", "due good", "due good"],
    "late-review": ["0 good", "due good", "+30 good", "due good"],
    "early-review": ["0 good", "due good", "-2 good", "due good"],
    "same-day": ["0 good", "0 good", "due again", "+0 good", "due good"],
    "leech": ["0 again", "due again", "due again", "due again", "due good", "due good"],
    "hard-streak": ["0 good", "due hard", "due hard", "due hard", "due hard"],
}

out = sys.stdout
out.write("# py-fsrs %s, default parameters, retention 0.9, no steps, no fuzz\n" % getattr(fsrs, "__version__", "6.3.2"))
out.write("seq\tstep\tday\tgrade\tstability\tdifficulty\tinterval\n")
for name, steps in SEQS.items():
    card = Card()
    due = 0
    for i, s in enumerate(steps):
        when, g = s.split()
        if when == "due":
            day = due
        elif when.startswith(("+", "-")):
            day = due + int(when)
        else:
            day = int(when)
        card, _ = S.review_card(card, R[g], review_datetime=T0 + timedelta(days=day))
        ivl = (card.due - (T0 + timedelta(days=day))).days
        due = day + ivl
        out.write(f"{name}\t{i}\t{day}\t{g}\t{card.stability:.6f}\t{card.difficulty:.6f}\t{ivl}\n")
