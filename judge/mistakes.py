"""Does anybody notice when the library is wrong?

One copy of the library gets all the mistakes of planted.py at once, each of them asleep. PLANTED=17 wakes number 17. So the
copy is built only once. The real library stays as it is.

    mistakes.py where                  does each text still stand in its file exactly once?
    mistakes.py make                   write the copy and build it
    mistakes.py own [NUMBER ...]       the library's and the program's own checks, one mistake awake at a time: these, or all
                                       that have no result yet
    mistakes.py judge [ROUNDS [DAY]]   the judge's practice days, for all that the judge has not noticed yet
    mistakes.py show                   the table, into ../results/mistakes.txt. Ends with 1 when somebody was not noticed, or was tried
                                       with an older version
"""
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ProcessPoolExecutor, ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import judge  # noqa: E402
import planted  # noqa: E402

REAL = HERE.parent
COPY = REAL / 'target' / 'planted'
BUILT, RESULTS, TABLE = COPY / 'built.json', COPY / 'results.json', judge.RESULTS / 'mistakes.txt'
SWITCH = '''
/// Only in this copy: is the planted mistake with this number awake?
pub fn planted(number: u32) -> bool {
    static AWAKE: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *AWAKE.get_or_init(|| std::env::var("PLANTED").ok().and_then(|n| n.parse().ok()).unwrap_or(0)) == number
}
'''


def read(path, otherwise):
    return json.loads(path.read_text()) if path.exists() else otherwise


# ---------------------------------------------------------------- the copy
def version():
    """What the mistakes are planted in."""
    return {part: judge.sum_of(part) for part in ('library', 'app')}


def where():
    """The texts of all files with every mistake in its place."""
    texts, wrong = {}, []
    for n, (title, changes) in enumerate(planted.ALL, 1):
        for file, old, new in changes:
            real = (REAL / file).read_text()
            texts.setdefault(file, real)
            counts = real.count(old), texts[file].count(old)
            if counts != (1, 1):
                wrong.append(f'{n} {title}: {file} has it {counts[0]} times, with the mistakes before it {counts[1]} times: {old[:90]!r}')
            asks = f'(globalThis.PLANTED === {n})' if file.endswith('.js') else f'{"crate" if file.startswith("library/") else "footprint_etl"}::planted({n})'
            texts[file] = texts[file].replace(old, new.replace('@@', asks), 1)
    titles = [title for title, _ in planted.ALL]
    wrong += [f'twice: {title}' for title in {t for t in titles if titles.count(t) > 1}]
    print('\n'.join(wrong) or f'all {len(titles)} mistakes have their place, in {len(texts)} files')
    if wrong:
        sys.exit(1)
    return texts


def make():
    texts = where()
    for part in ['library', 'app', 'world']:
        shutil.copytree(REAL / part, COPY / part, dirs_exist_ok=True)
    for name in ['Cargo.toml', 'Cargo.lock']:
        texts[name] = (REAL / name).read_text()
    texts['library/src/lib.rs'] = texts.get('library/src/lib.rs', (REAL / 'library/src/lib.rs').read_text()) + SWITCH
    for file, text in texts.items():
        (COPY / file).write_text(text)
    common = ['--manifest-path', COPY / 'Cargo.toml', '--target-dir', COPY / 'target', '--message-format', 'json-render-diagnostics']
    built = {'of': version()}
    for words in [['test', '--no-run', '-p', 'footprint-etl', '-p', 'footprint-etl-app'], ['build', '--release', '-p', 'world']]:
        run = subprocess.run(['cargo', *words, *common], stdout=subprocess.PIPE, text=True)
        if run.returncode:
            sys.exit(run.returncode)
        for made in map(json.loads, run.stdout.splitlines()):
            if made.get('executable'):
                built[f'{made["target"]["kind"][0]} {made["target"]["name"]}{" checks" if made["profile"]["test"] else ""}'] = made['executable']
    BUILT.write_text(json.dumps(built, indent=1))
    print('\n'.join(name for name in built if name != 'of'))


# ---------------------------------------------------------------- the own checks
# So many seconds the checks have. When that is too short, `in_time` finds out whether they hang or the Mac is only busy.
LONGEST, NEVER = 45, ['they never end']


def run(command, awake, folder, longest=LONGEST, threads=4):
    """What the checks print, or nothing when they do not come to an end. Whatever they started ends with them."""
    with tempfile.TemporaryDirectory(prefix=f'planted-{awake}-') as place:
        env = {**os.environ, 'PLANTED': str(awake), 'RUST_TEST_THREADS': str(threads), 'RUST_BACKTRACE': '0', 'TMPDIR': place}
        going = subprocess.Popen(command, env=env, cwd=folder, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, start_new_session=True)
        try:
            return going.communicate(timeout=longest)[0]
        except subprocess.TimeoutExpired:
            return None
        finally:
            try:
                os.killpg(going.pid, signal.SIGKILL)
            except (ProcessLookupError, PermissionError):
                pass
            going.wait()


# All that has checks of its own: the library, the parts of the program, and the whole program from the outside.
OWN = [('lib footprint_etl checks', 'library'), ('lib footprint_etl_app checks', 'app'), ('test program checks', 'app'), ('test door checks', 'app'), ('test page checks', 'app')]


def failed(printed):
    return NEVER if printed is None else re.findall(r'^test (\S+)(?: - should panic)? \.\.\. FAILED', printed, re.M)


def in_time(command, n, folder):
    """The names of the checks that fail. A check that hangs has noticed something, but a slow Mac has not. So before that counts, the
    same with nothing planted has to come to its end, and shows how long that takes right now."""
    names = failed(run(command, n, folder))
    if names != NEVER:
        return names
    begun = time.monotonic()
    if run(command, 0, folder, 900) is None:
        sys.exit('nothing planted, and yet the checks never end')
    return failed(run(command, n, folder, max(LONGEST, 4 * (time.monotonic() - begun))))


def places(n):
    """Which checks to try, in this order: those beside the mistake, those in the same folder, those of a whole look, and then all."""
    files = [file for file, *_ in planted.ALL[n - 1][1]]
    if all(file.startswith('app/') for file in files):
        return [(*program, []) for program in OWN[1:]]
    # library/src/look/goodbye.rs has its checks in look::goodbye
    parts = [part for part in Path(files[0]).with_suffix('').parts[2:] if part not in ('mod', 'lib')]
    near = ['::'.join(parts) + '::', parts[0] + '::'] if parts else []
    if 'look::' not in near:
        near.append('look::tests::')
    return [(*OWN[0], [names]) for names in dict.fromkeys(near)] + [(*program, []) for program in OWN]


def own_checks(n):
    """The first checks that notice it."""
    built = read(BUILT, {})
    for command, folder, near in places(n):
        program, place = built[command], COPY / folder
        names = in_time([program, *near], n, place)
        if names and names != NEVER:
            # A check that fails now and then by itself has noticed nothing.
            again = [program, '--exact', *names]
            sure = set(failed(run(again, n, place, 300))) - set(failed(run(again, 0, place, 300)))
            names = [name for name in names if name in sure]
        if names:
            return n, names
    return n, []


def own(*numbers):
    begun, results = time.monotonic(), read(RESULTS, {})
    numbers = [int(n) for n in numbers] or [n for n, (title, _) in enumerate(planted.ALL, 1) if 'own' not in results.get(title, {})]
    alone = [name for command, folder in OWN for name in failed(run([read(BUILT, {})[command]], 0, COPY / folder))]
    print(f'nothing planted: {alone or "all is well"}', flush=True)
    with ThreadPoolExecutor(int(os.environ.get('WORKERS', 4))) as pool:
        for n, names in pool.map(own_checks, numbers):
            title = planted.ALL[n - 1][0]
            results[title] = {**results.get(title, {}), 'own': names, 'of': read(BUILT, {}).get('of')}
            RESULTS.write_text(json.dumps(results, indent=1, ensure_ascii=False))
            if not names:
                print(f'  not noticed: {n} {title}', flush=True)
    print(f'{len(numbers)} mistakes, {time.monotonic() - begun:.0f} s')


# ---------------------------------------------------------------- the judge
def judge_day(job):
    """One day for many mistakes. What has to come of the day is worked out only once."""
    program, seed, numbers = job
    plan, world, knows = judge.plan_of(seed)

    def differs(n, limit=20):
        """Where the day is not as it has to be. Nothing at all: it did not come to its end in so many seconds."""
        os.environ['PLANTED'] = str(n)
        with tempfile.TemporaryDirectory(prefix=f'planted-day-{seed}-') as folder:
            folder = Path(folder)
            try:
                judge.real(program, folder, plan, limit)
                return judge.compare(program, folder, plan, world, knows)
            except subprocess.TimeoutExpired:
                return None
            except Exception as error:
                return [(f'it broke: {error!r}'[:160], '', None, None)]

    found = {}
    for n in [0, *numbers]:
        different = differs(n)
        if different is None:
            # Does it hang, or is the Mac only busy? The same day with nothing planted shows how long it takes right now.
            begun = time.monotonic()
            different = differs(n, max(20, 4 * (time.monotonic() - begun))) if differs(0, 600) is not None else None
            different = [('it never ends', '', None, None)] if different is None else different
        if different:
            kinds = list(dict.fromkeys(what for what, *_ in different))
            found[n] = f'day {seed}: {", ".join(kinds[:4])}{" …" if len(kinds) > 4 else ""}'
    return seed, found


def judge_all(rounds=1, day=1):
    begun, results, workers = time.monotonic(), read(RESULTS, {}), int(os.environ.get('WORKERS', 6))
    program = read(BUILT, {})['bin world']
    left = [n for n, (title, changes) in enumerate(planted.ALL, 1) if not results.get(title, {}).get('judge') and changes[0][0].startswith('library/')]
    with ProcessPoolExecutor(workers) as pool:
        for turn in range(int(rounds)):
            seeds = range(int(day) + turn * workers, int(day) + (turn + 1) * workers)
            for seed, found in pool.map(judge_day, [(program, seed, left) for seed in seeds]):
                if 0 in found:
                    sys.exit(f'nothing planted, and yet a difference: {found[0]}')
                for n, what in found.items():
                    results.setdefault(planted.ALL[n - 1][0], {}).setdefault('judge', what)
            left = [n for n in left if not results.get(planted.ALL[n - 1][0], {}).get('judge')]
            print(f'days {seeds[0]} to {seeds[-1]}: {len(left)} not noticed so far, {time.monotonic() - begun:.0f} s', flush=True)
            RESULTS.write_text(json.dumps(results, indent=1, ensure_ascii=False))
    for n in left:
        print(f'  not noticed by the judge: {n} {planted.ALL[n - 1][0]}')


# ---------------------------------------------------------------- the table
def show():
    results, lines, nobody, counts = read(RESULTS, {}), [], [], {'own': 0, 'judge': 0}
    for n, (title, changes) in enumerate(planted.ALL, 1):
        result = results.get(title, {})
        names, day = result.get('own') or [], result.get('judge')
        counts['own'] += bool(names)
        counts['judge'] += bool(day)
        if not names and not day:
            nobody.append(title)
        own_ = names[0] if names else 'no own check'
        lines.append(f'{n:3} {title}\n      {changes[0][0]} | {own_} | {day or "not the judge"}')
    # The copy may be older than the library is now.
    older = [title for title, _ in planted.ALL if results.get(title, {}).get('of') != version()]
    head = [f'{len(planted.ALL)} planted mistakes. Noticed by a check of the library or of the program: {counts["own"]}. By the judge: {counts["judge"]}. By nobody: {len(nobody)}.',
            f'Made on {time.strftime("%-d %B %Y, %H:%M")}. The library has the sum {version()["library"]}, the program {version()["app"]}, the judge {judge.sum_of("judge")}.',
            *([f'Tried with an older version: {len(older)}.'] if older else []), *(f'  by nobody: {title}' for title in nobody), '']
    TABLE.parent.mkdir(exist_ok=True)
    TABLE.write_text('\n'.join(head + lines) + '\n')
    print('\n'.join(head))
    return bool(nobody or older)


if __name__ == '__main__':
    command, *rest = sys.argv[1:] or ['']
    commands = {'where': where, 'make': make, 'own': own, 'judge': judge_all, 'show': show}
    if command not in commands:
        sys.exit(__doc__)
    sys.exit(commands[command](*rest) is True)
