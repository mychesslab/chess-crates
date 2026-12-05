"""Writes srs/fuzz.tsv: py-fsrs's fuzz range (min, max days) for each interval 1..400 and a few
long ones. Run: python3 -I fuzz_oracle.py > fuzz.tsv in a venv with fsrs==6.3.2."""
import random
from datetime import timedelta

from fsrs import Scheduler

S = Scheduler()
print("# py-fsrs 6.3.2 fuzz range: min = its draw at random()=0; max = its draw just under 1, less one")
print("# (it draws from [min, max+1) and rounds, so max+1 only comes up on a round-half; the range is [min, max])")
print("interval\tmin\tmax")
import fsrs.scheduler as m

for d in list(range(1, 401)) + [1000, 5000, 36500]:
    m.random = lambda: 0.0
    lo = S._get_fuzzed_interval(interval=timedelta(days=d)).days
    m.random = lambda: 0.999999
    hi = S._get_fuzzed_interval(interval=timedelta(days=d)).days
    if d >= 3 and hi < S.maximum_interval:
        hi -= 1
    print(f"{d}\t{lo}\t{hi}")
