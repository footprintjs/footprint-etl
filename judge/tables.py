"""All tables as they must stand in the file, made from the states of the book. Sums are measured here, not carried along."""
import json
import sqlite3
from bisect import bisect_right
import unicodedata
from words import KINDS, Gap

SIZES = [3600 * 4 ** n for n in range(6)]
PART = 2 ** 62


def plain(name):
    """What is left of a name when only its letters and digits count, and where the one goes over into the other."""
    parts, last = [], None
    for sign in ''.join(c.lower() for c in name):
        if sign in '-_.' or sign.isspace():
            last = None
            continue
        kind = unicodedata.category(sign) in ('Nd', 'Nl', 'No')
        if kind == last:
            parts[-1] += sign
        else:
            parts.append(sign)
        last = kind
    return '-'.join(parts) or name


class Seconds:
    """A set of times, as pieces in their order."""

    def __init__(self, pieces):
        self.pieces = [(a, b) for a, b in pieces if a < b]
        self.starts = [a for a, _ in self.pieces]
        self.before, sum_ = [], 0
        for a, b in self.pieces:
            self.before.append(sum_)
            sum_ += b - a

    def until(self, x):
        """How many of them lie before this moment."""
        n = bisect_right(self.starts, x) - 1
        return 0 if n < 0 else self.before[n] + min(x, self.pieces[n][1]) - self.pieces[n][0]

    def also_in(self, pieces):
        found, mine = [], iter(self.pieces)
        one = next(mine, None)
        for a, b in pieces:
            while one and one[1] <= a:
                one = next(mine, None)
            while one and one[0] < b:
                found.append((max(a, one[0]), min(b, one[1])))
                if one[1] > b:
                    break
                one = next(mine, None)
        return Seconds(found)


def good_times(book):
    """For each series: when did it have a number, and everything above it, too?"""
    good = {}
    for series in book.order:
        rows, end = book.rows[series], book.covered
        with_a_number = [(at, rows[n + 1][0] if n + 1 < len(rows) else end) for n, (at, state, _) in enumerate(rows) if not isinstance(state, Gap)]
        good[series] = good[series[:-2]].also_in(with_a_number) if series else Seconds(with_a_number)
    return good


def said(book):
    good, found = good_times(book), {}
    for series in book.order:
        rows, total, last = book.rows[series], 0, {}
        above = (lambda x: x) if not series else good[series[:-2]].until
        for n, (at, state, together) in enumerate(rows):
            if n:
                before, old = rows[n - 1][0], rows[n - 1][1]
                if not isinstance(old, Gap):
                    total += old * (above(at) - above(before))
            sums = (above(at), good[series].until(at), total % PART, total // PART)
            if isinstance(state, Gap):
                why, place, _ = KINDS[state.kind]
                # It goes on from the row before with this reason, if that was still there when this one was written.
                before, same, times = last.get(why, (None, 0, 0))
                if before is None or book.gone.get((series, before), book.strokes + 1) < book.written[series, at]:
                    same = times = 0
                row = (None, why, place, state.seen(together), *sums, same, times + 1)
                end = rows[n + 1][0] if n + 1 < len(rows) else book.covered
                # A gap that something further up hid all the time does not count. Nobody can see it.
                seconds = above(end) - above(at)
                last[why] = at, same + seconds, times + (seconds > 0)
            else:
                row = (state, None, None, None, *sums, None, None)
            if (series, at) not in book.gone:
                found[series, at] = row
    return found


def pieces(book):
    found = {}
    for series in book.order:
        if not series or series[-2] == 'thing':
            continue
        for at, state, _ in book.rows[series]:
            if isinstance(state, Gap):
                continue
            for size in SIZES:
                piece = at // size
                if piece >= book.kept_from // size:
                    low, high = found.get((series, size, piece), (state, state))
                    found[series, size, piece] = min(low, state), max(high, state)
    return found


def expected(world):
    book = world.book
    if book.covered is None:
        # Not even one look was saved. Then nothing stands in the tables but our program itself.
        return {'alive': None, 'clock': [], 'series': [(1, None, 'program', 'our program', '')], 'said': {}, 'pieces': {}, 'meaning': {}, 'added': {}, 'totals': {}, 'names': {}, 'newest': {},
                'looks': looks(world), 'came': came(world)}
    number = {series: n + 1 for n, series in enumerate(book.order)}
    c = book.line.clocks
    return {
        'alive': (book.first, book.covered, book.kept_from, int(book.goodbye), c.wall, c.steady, c.awake, c.boot),
        'clock': book.clock,
        'series': [(1, None, 'program', 'our program', '')] + [(number[s], number[s[:-2]], s[-2], s[-1], plain(s[-1])) for s in book.order[1:]],
        'said': said(book),
        'pieces': pieces(book),
        'meaning': book.meaning,
        'added': {(source, name): n for source, names in book.columns.items() for n, name in enumerate(names)},
        'totals': {key: (there, kept, {name: (total % PART, total // PART, good, none) for name, (total, good, none) in sums.items()}) for key, (there, kept, sums) in book.totals.items()},
        # Everybody who has a total, with the newest hour of them.
        'names': {(source, name): hour for source, hour, name in sorted(book.totals)},
        # And everybody in the newest answer, until all of its time is deleted.
        'newest': {source: (until, came) for source, answers in book.answers.items() for _, until, came in answers[-1:] if until > book.kept_from},
        'looks': looks(world),
        'came': came(world),
    }


def looks(world):
    return {key: (until, wall, came_, left_out, not_used, names) for key, (until, wall, came_, left_out, not_used, names, _) in world.rows.items()}


def came(world):
    return {(*key, name): numbers for key, row in world.rows.items() for name, numbers in row[6].items()}


def found(folder):
    """What really stands in the two files."""
    facts, rows = sqlite3.connect(folder / 'facts.db'), sqlite3.connect(folder / 'rows.db')
    try:
        series = facts.execute('SELECT id, above, kind, name, plain FROM series ORDER BY id').fetchall()
        path = {1: ()}
        for id_, above, kind, name, _ in series[1:]:
            path[id_] = path[above] + (kind, name)
        said_ = {(path[s], at): (number, why, place, json.loads(seen) if seen else None, *rest) for s, at, number, why, place, seen, *rest in
                 facts.execute('SELECT series, at, number, why, place, seen, above, good, total, over, same, nth FROM said')}
        added = facts.execute('SELECT source, place, name FROM added').fetchall()
        totals, names = {}, {}
        for source in {s for s, *_ in added} | {int(n[7:]) for n, in facts.execute("SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE 'totals_%'")}:
            columns = [(place, name) for s, place, name in added if s == source]
            cells = ''.join(f', total{p}, over{p}, good{p}, none{p}' for p, _ in columns)
            for hour, name, there, kept, *sums in facts.execute(f'SELECT hour, name, there, kept{cells} FROM totals_{source}'):
                values = {column: tuple(sums[4 * n:4 * n + 4]) for n, (_, column) in enumerate(columns)}
                totals[path[source][1], hour, name] = there, kept, values
            names.update({(path[source][1], name): last for name, last in facts.execute(f'SELECT name, last FROM names_{source}')})
        return {
            'alive': facts.execute('SELECT first, covered, kept_from, goodbye, wall, steady, awake, boot FROM alive').fetchone(),
            'clock': facts.execute('SELECT at, era, shift FROM clock ORDER BY at').fetchall(),
            'series': series,
            'said': said_,
            'pieces': {(path[s], size, piece): (low, high) for s, size, piece, low, high in facts.execute('SELECT series, size, piece, low, high FROM pieces')},
            'meaning': {(source, name): (what, unit, decimals) for source, name, what, unit, decimals in facts.execute('SELECT source, name, what, unit, decimals FROM meaning')},
            'added': {(path[source][1], name): place for source, place, name in added},
            'totals': totals,
            'names': names,
            'newest': {path[source][1]: (until, {name: (kept, dict(zip(json.loads(values), numbers))) for name, kept, numbers in json.loads(came)})
                       for source, until, values, came in facts.execute('SELECT source, until, names, came FROM newest')},
            'looks': {(source, at): (*rest, json.loads(names)) for source, at, *rest, names in rows.execute('SELECT source, at, until, wall, came, left_out, not_used, names FROM looks')},
            'came': {(source, at, name): json.loads(numbers) for source, at, name, numbers in rows.execute('SELECT source, at, name, numbers FROM came')},
        }
    finally:
        facts.close()
        rows.close()


def without_zeros(totals):
    """A column that was added later stands with zeros in the older rows. For the comparison that is the same as no column."""
    return {key: (there, kept, {name: sums for name, sums in values.items() if any(sums)}) for key, (there, kept, values) in totals.items()}
