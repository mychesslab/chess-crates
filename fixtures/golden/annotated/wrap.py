"""Fill hand-written movetext tokens into lines under 80 characters
(PGN_NORMAL_FORM.md rules 8-9). Independent of our code: it knows nothing
about chess. Usage: python3 wrap.py < tokens.txt, one token per line; a token
ending in a tab must end its line (a `;` comment); `\\n` inside a token is a
line break kept as written."""
import sys

out, col, force = [], 0, False
for raw in sys.stdin.read().split('\n'):
    if raw == '':
        continue
    ends = raw.endswith('\t')
    t = raw.rstrip('\t').replace('\\n', '\n')
    first = len(t.split('\n')[0])
    if col > 0 and (force or col + 1 + first > 79):
        out.append('\n'); col = 0
    elif col > 0:
        out.append(' '); col += 1
    out.append(t)
    col = len(t.rsplit('\n', 1)[1]) if '\n' in t else col + first
    force = ends
sys.stdout.write(''.join(out) + '\n')
