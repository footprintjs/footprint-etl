"""Runs the real program and the judge's own laws on the same invented life, and compares everything.

    judge.py WORLD FROM COUNT [WORKERS]     the days FROM, FROM + 1, …

Each run leaves one line in ../results/judged.txt. The held-out days can be played only once.
"""
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ProcessPoolExecutor
from functools import lru_cache
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import cards  # noqa: E402
import plans  # noqa: E402
import tables  # noqa: E402
import words  # noqa: E402
from laws import Impossible, World  # noqa: E402

SECRET = b'hunter2'
KILLED = -9
COLLECT = Path(__file__).resolve().parent.parent
RESULTS = COLLECT / 'results'
# Each part only once: the first before the first version, the second after the transforms had come.
HELD_OUT = [range(1_000_001, 1_000_201), range(2_000_001, 2_000_201), range(3_000_001, 3_000_201)]


def sum_of(folder):
    """A short sum over all code in one folder. When it is the same, the code is the same."""
    files = sorted(p for p in (COLLECT / folder).rglob('*') if p.suffix in ('.rs', '.toml', '.py', '.js', '.css', '.html'))
    return hashlib.sha256(b''.join(str(p.relative_to(COLLECT)).encode() + b'\0' + p.read_bytes() for p in files)).hexdigest()[:16]


def note(line):
    RESULTS.mkdir(exist_ok=True)
    with open(RESULTS / 'judged.txt', 'a') as file:
        file.write(line + '\n')


def plan_of(seed):
    """A plan that can be played, and what has to come of it."""
    plan = plans.make(seed)
    while True:
        try:
            world = World(plan).play()
            break
        except Impossible as no:
            no.args[0]['restore'] = False
    knows = cards.Knows(world) if world.book.covered is not None else None
    if knows:
        plan['questions'] = plans.questions(seed, knows, plan)
    return plan, world, knows


def real(program, folder, plan, limit=120):
    """The real one, started again after each sudden death. `limit`: so many seconds for each life."""
    (folder / 'plan.json').write_text(json.dumps(plan))
    for deaths in range(500):
        run = subprocess.run([program, folder], capture_output=True, timeout=limit)
        if run.returncode == 0:
            return deaths
        if run.returncode != KILLED:
            raise RuntimeError(f'the world ended with {run.returncode}: {run.stderr.decode()[-600:]}')
    raise RuntimeError('it dies again and again')


def diary(folder, name):
    path = folder / name
    return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []


@lru_cache
def legend(program):
    """What the program says that its words mean."""
    return json.loads(subprocess.run([program, '--words'], capture_output=True, check=True).stdout)


def compare(program, folder, plan, world, knows):
    """The places where the two differ: what it is about, what has to be there, what is there."""
    found, seen, expected = [], tables.found(folder), tables.expected(world)
    seen['totals'], expected['totals'] = tables.without_zeros(seen['totals']), tables.without_zeros(expected['totals'])
    if not seen['said']:
        seen['alive'] = seen['alive'] or None
    in_order = plan['settings'][0]['at_once'] == 1
    def sort(rows):
        return rows if in_order else sorted(rows)
    pairs = {'heard': (world.heard, diary(folder, 'heard.jsonl')), 'asked': (sort(world.asked), sort(diary(folder, 'asked.jsonl'))),
             'looks': (world.looks, diary(folder, 'looks.jsonl')), 'starts': (world.starts, diary(folder, 'starts.jsonl')),
             'health': (world.healths, diary(folder, 'health.jsonl'))}
    said = [heard['message'] for heard in pairs['heard'][1]] + [asked['health'] for asked in pairs['health'][1]]
    if knows:
        pairs['answers'] = ([knows.answer(q) for q in plan['questions']], json.loads((folder / 'answers.json').read_text()))
        said += pairs['answers'][1]
    found += (('a word', *word) for word in words.not_explained(legend(program), said))
    for what, want in expected.items():
        pairs.setdefault(what + ' (table)', (want, seen[what]))
    for what, (want, have) in pairs.items():
        if want == have:
            continue
        if isinstance(want, dict) and isinstance(have, dict):
            for key in [*want, *(k for k in have if k not in want)]:
                if want.get(key) != have.get(key):
                    found.append((what, key, want.get(key), have.get(key)))
        elif isinstance(want, list) and isinstance(have, list):
            for n in range(max(len(want), len(have))):
                pair = [side[n] if n < len(side) else None for side in (want, have)]
                if pair[0] != pair[1]:
                    found.append((what, plan['questions'][n] if what == 'answers' else n, *pair))
        else:
            found.append((what, '', want, have))
    for file in folder.iterdir():
        if file.name != 'plan.json' and SECRET in file.read_bytes():
            found.append(('a secret', file.name, None, None))
    return found


def day(job):
    program, seed = job
    begun = time.monotonic()
    with tempfile.TemporaryDirectory(prefix=f'day-{seed}-') as folder:
        folder = Path(folder)
        try:
            plan, world, knows = plan_of(seed)
            thought = time.monotonic()
            deaths = real(program, folder, plan)
            played = time.monotonic()
            found = compare(program, folder, plan, world, knows)
        except Exception as error:  # a day that cannot be judged is no good day
            import traceback
            return {'seed': seed, 'found': [('it broke', repr(error)[:900], traceback.format_exc()[-1200:], None)], 'counts': {}, 'seconds': time.monotonic() - begun}
        counts = {'looks': len(world.looks), 'saved': sum(look['refused'] is None for look in world.looks), 'deaths': deaths, 'asked': len(world.asked), 'messages': len(world.heard),
                  'rows': sum(map(len, world.book.rows.values())), 'gaps': sum(isinstance(s, tables.Gap) for r in world.book.rows.values() for _, s, _ in r), 'answers': len(plan['questions']),
                  'kept rows': sum(len(row[6]) for row in world.rows.values())}
        return {'seed': seed, 'found': found, 'counts': counts, 'seconds': time.monotonic() - begun, 'thinking': thought - begun, 'playing': played - thought}


def short(thing, most=420):
    text = thing if isinstance(thing, str) else json.dumps(thing, ensure_ascii=False, default=repr)
    return text if len(text) <= most else text[:most] + ' …'


def pinpoint(want, have):
    """Only the fields that differ."""
    if isinstance(want, dict) and isinstance(have, dict):
        keys = [k for k in [*want, *(k for k in have if k not in want)] if want.get(k) != have.get(k)]
        return {k: want.get(k) for k in keys}, {k: have.get(k) for k in keys}
    if isinstance(want, list) and isinstance(have, list) and len(want) == len(have) == 1:
        return pinpoint(want[0], have[0])
    return want, have


def main(program, first, count, workers=4):
    begun, sums, bad = time.monotonic(), {}, []
    days = range(int(first), int(first) + int(count))
    code = f'library {sum_of("library")}, world {sum_of("world")}, judge {sum_of("judge")}'
    if days[-1] >= HELD_OUT[0][0]:
        if days not in HELD_OUT:
            sys.exit('the held-out days are ' + ' and '.join(f'{part[0]} to {part[-1]}' for part in HELD_OUT) + ', each part all together')
        if f'HELD OUT: days {days[0]} to' in ((RESULTS / 'judged.txt').read_text() if (RESULTS / 'judged.txt').exists() else ''):
            sys.exit('the held-out days were played already, and once is the rule')
        note(f'{time.strftime("%Y-%m-%d %H:%M")} HELD OUT: days {days[0]} to {days[-1]} begin. {code}')
    with ProcessPoolExecutor(int(workers)) as pool:
        for result in pool.map(day, [(program, seed) for seed in days]):
            for name, n in result['counts'].items():
                sums[name] = sums.get(name, 0) + n
            if result['found']:
                bad.append(result)
                kinds = {}
                for what, *_ in result['found']:
                    kinds[what] = kinds.get(what, 0) + 1
                print(f'day {result["seed"]}: {kinds}', flush=True)
    result = f'{count} days, {len(bad)} with a difference, {time.monotonic() - begun:.0f} s: ' + ', '.join(f'{n} {name}' for name, n in sums.items())
    print(result)
    note(f'{time.strftime("%Y-%m-%d %H:%M")} days {days[0]} to {days[-1]}: {result}. {code}')
    for result in bad[:int(os.environ.get('SHOW', 3))]:
        for what, where, want, have in result['found'][:int(os.environ.get('EACH', 3))]:
            want, have = pinpoint(want, have)
            print(f'\nday {result["seed"]}, {what}: {short(where, 700)}\n  law:     {short(want)}\n  program: {short(have)}')
    return bool(bad)


if __name__ == '__main__':
    sys.exit(main(*sys.argv[1:]))
