"""One invented life of the program, played by the written laws. What it leaves behind is what the real program has to leave behind."""
from bisect import bisect_right
from changes import OURS, change
from copy import deepcopy
from dataclasses import dataclass, field, replace
from health import health
from messages import it_begins, it_is_over, text, trouble_json
from words import AGAIN, CALM, Gap, same

EVER = -(10 ** 15)
HOUR = 3600


class Death(Exception):
    """kill -9"""


class Impossible(Exception):
    """Nobody can put a copy into the place of a file that is not there, or that somebody holds."""


@dataclass(frozen=True)
class Clocks:
    wall: int
    steady: int
    awake: int
    boot: str


@dataclass(frozen=True)
class Line:
    """Our own time line: which start of the computer, and how far the wall is behind it."""
    era: int
    shift: int
    clocks: Clocks

    def moment(self):
        return self.clocks.wall + self.shift * 1000

    def goes_on_to(self, now):
        return now.boot == self.clocks.boot and now.steady >= self.clocks.steady

    def go_on(self, now):
        """The line up to these clocks, and by how much somebody set the wall meanwhile. It never believes a clock that somebody set."""
        era, by = self.era, 0
        if self.goes_on_to(now):
            passed = now.steady - self.clocks.steady
            off = now.wall - self.clocks.wall - passed
            if abs(off) > max(1000, passed // 1000):
                by = (off + 500) // 1000
        else:
            # Nothing but the wall can tell how long the computer was off. It is wrong when it shows a time before the last sign of life.
            era += 1
            missing = self.clocks.wall - now.wall
            if missing > 0:
                by = -(-(-missing // 1000))
        return Line(era, self.shift - by, now), by

    def has_come(self, now):
        """The end of the second that goes on when the clocks show this. The last sign of life has come, whatever the wall shows."""
        return max(self.moment(), self.go_on(now)[0].moment()) // 1000 + 1

    def away(self, now):
        """What is known about the time from here until now."""
        if not self.goes_on_to(now):
            return {'computer_restarted': 1}
        asleep = (now.steady - self.clocks.steady) - (now.awake - self.clocks.awake)
        return {'computer_restarted': 0, 'slept_s': max(asleep, 0) // 1000}


@dataclass
class Open:
    """An open trouble. `misses` is counted from the look it began with."""
    area: str
    who: tuple
    trouble: tuple
    since: int
    wall: int
    first_look: int
    told: bool = False
    hidden: bool = False


@dataclass
class Notes:
    """What the little notebook knows."""
    line: Line = None
    belongs: bool = False
    pace: int = 0                                # of the program that wrote this
    # Times without a saved look: from, until, why. Closed on both sides, so none of them has to be guessed later.
    known: list = field(default_factory=list)
    end: int = None
    saved: int = None
    begun: tuple = None
    goodbye: bool = False
    looks: int = 0
    rests: dict = field(default_factory=dict)
    open: list = field(default_factory=list)
    out: list = field(default_factory=list)

    def free(self):
        if self.begun:
            return self.begun[0] + 1
        return EVER if self.end is None else self.end

    def until_now(self, at, meanwhile):
        """Everything before this moment gets its reason."""
        if self.begun:
            begin, end = self.begun
            self.known.append((begin, min(end, at), Gap('cut_off')))
            self.begun, self.end = None, min(end, at)
        if self.end is not None and self.end < at:
            self.known.append((self.end, at, meanwhile))
            self.end = at


@dataclass
class Moment:
    at: int
    until: int
    wall: int
    end: int
    line: Line
    meanwhile: Gap
    last_sign: tuple
    set: int
    refused: Gap


@dataclass
class Reading:
    state: object
    things: list = field(default_factory=list)   # (name, state, [states of the values])
    crowd: object = None
    not_used: int = 0                            # lines that told nothing: of somebody else, or from another time


@dataclass
class Crowd:
    members: list                                # (name, [number or Gap], kept)

    def left_out(self):
        return sum(not kept for _, _, kept in self.members)


class Book:
    """What the facts have to say. Each series has all of its states with their first moments, nothing else is stored."""

    def __init__(self):
        self.order = [()]                        # the series in the order in which they got their number
        self.rows = {(): []}                     # series -> [(at, state, together)]
        self.strokes = 0                         # each save and each deleting is one stroke
        self.written = {}                        # (series, at): with which stroke
        self.gone = {}                           # (series, at): deleted with which stroke, because it was old
        self.covered = self.first = self.kept_from = None
        self.goodbye = False                     # somebody stopped the program where the told time ends
        self.clock = []                          # (at, era, shift)
        self.line = None
        self.meaning = {}
        self.columns = {}                        # source -> [value names that are added up]
        self.totals = {}                         # (source, hour, name) -> [there, kept, {value: [total, good, none]}]
        self.answers = {}                        # source -> [(at, until, {name: (kept, {value that is added up: number or None})})]

    def last(self, series):
        rows = self.rows.get(series)
        return rows[-1][1] if rows else None

    def enter(self, series):
        for n in range(0, len(series) + 1, 2):
            if series[:n] not in self.rows:
                self.rows[series[:n]] = []
                self.order.append(series[:n])

    def under(self, series, kind):
        return [s[-1] for s in self.order if len(s) == len(series) + 2 and s[:len(series)] == series and s[-2] == kind]

    def learned(self, source):
        """Whoever came once, until somebody took it off. Then it has to come again first."""
        def is_off(name):
            state = self.last(('source', source, 'thing', name))
            return state is None or isinstance(state, Gap) and state.kind == 'off_the_list'
        return [name for name in self.under(('source', source), 'thing') if not is_off(name)]

    def numbers_so_far(self, source):
        """Who had which numbers, and which numbers anybody had, also somebody who is on no list any more."""
        path, places = ('source', source['name'], 'thing'), {value['name']: n for n, value in enumerate(source['values'])}
        of = {name: set() for name in self.under(path[:2], 'thing')}
        for series, rows in self.rows.items():
            if len(series) == 6 and series[:3] == path and series[5] in places and any(not isinstance(state, Gap) for _, state, _ in rows):
                of[series[3]].add(places[series[5]])
        return of, set().union(*of.values()), True

    def hour(self, at):
        """The hour that this moment lies in: from a full hour on the wall of that time, or from where somebody set the clock."""
        n = max(0, bisect_right(self.clock, at, key=lambda row: row[0]) - 1)
        since, _, shift = self.clock[n]
        begin = at - (at - shift) % HOUR
        end = min(begin + HOUR, self.covered)
        return max(begin, since), end if n + 1 == len(self.clock) else min(end, self.clock[n + 1][0])

    def forget(self, before):
        """The hour of this moment is the first one that stays. Whatever holds no longer when it begins may go."""
        limit = self.kept_from = max(self.kept_from, self.hour(min(before, self.covered - 1))[0])
        self.strokes += 1
        for series, rows in self.rows.items():
            holds = max((at for at, *_ in rows if at <= limit), default=None)
            if holds is not None:
                for at, *_ in rows:
                    if at < holds:
                        self.gone.setdefault((series, at), self.strokes)
        self.totals = {key: sums for key, sums in self.totals.items() if key[1] >= limit}
        return limit


# --- one answer ------------------------------------------------------------------------------------------------------------------

def usable(name):
    return bool(name.strip()) and len(name.encode()) <= 200 and not any(ord(c) < 32 or 127 <= ord(c) < 160 for c in name)


def dated(line, limits):
    """Is the time of this line good, old, ahead or none? With the thousandths of a second it is away."""
    offset = line.get('t')
    if isinstance(offset, str):
        return 'none', 0
    offset = offset or 0
    if -offset > limits['oldest']:
        return 'old', -offset
    if offset > limits['ahead']:
        return 'ahead', offset
    return 'good', offset


def is_number(field):
    return isinstance(field, int) and not isinstance(field, bool)


def one_value(lines, n, limits):
    """`lines`: (kind of time, distance, line). The number of value `n`, or why there is none."""
    def what(line):
        return line['v'][n] if n < len(line['v']) else None
    good = [(distance, line.get('s'), what(line)) for kind, distance, line in lines if kind == 'good' and not line.get('w') and not line.get('lost') and what(line) is not None]
    if not good:
        lost = [what(line) for kind, _, line in lines if kind == 'good' and line.get('lost')]
        if any(is_number(field) or field == OURS for field in lost):
            return Gap('transform_gave_none')
        if 'x' in lost:
            return Gap('no_number')
        old = [distance for kind, distance, line in lines if kind == 'old' and is_number(what(line))]
        if old:
            return Gap('old', age_s=min(old) // 1000, limit_s=limits['oldest'] // 1000)
        return Gap('no_value')
    # The newest lines of each series. All that they say has to be one and the same.
    say = set()
    for series in {s for _, s, _ in good}:
        newest = max(distance for distance, s, _ in good if s == series)
        say.update(('number', w) if is_number(w) else ('ours',) if w == OURS else ('none',) for distance, s, w in good if s == series and distance == newest)
    if len(say) > 1:
        return Gap('different', lines=len(good))
    only = say.pop()
    return only[1] if only[0] == 'number' else Gap('transform_gave_none' if only[0] == 'ours' else 'no_number')


def one_thing(lines, values, limits):
    good_time = [line for kind, _, line in lines if kind == 'good']
    if any(not line.get('w') and not line.get('lost') for line in good_time):
        return 1, [one_value(lines, n, limits) for n in range(values)]
    if any(line.get('lost') for line in good_time):
        return Gap('transform_left_out'), []
    if good_time:
        return Gap(good_time[0]['w']), []
    for kind, word, fact, limit in (('ahead', 'ahead_of_us', 'ahead_s', 'ahead'), ('old', 'old', 'age_s', 'oldest')):
        away = [distance for k, distance, _ in lines if k == kind]
        if away:
            return Gap(word, **{fact: min(away) // 1000, 'limit_s': limits[limit] // 1000}), []
    return Gap('no_time'), []


def counted(lines):
    """What a transform lost stands next to what came of it. It is a line of its own only when nothing came of it."""
    left = [one for one in lines if not one[2].get('lost')]
    return left or lines


def read_after(changes, lines, source, expected, had):
    """The same after the transforms of this source."""
    lines, more = change(changes, lines, source, lambda some, n, limits: one_value([(*dated(line, limits), line) for line in some], n, limits))
    if lines is None:
        kind, detail, facts = more
        return Reading(Gap(kind, detail, **facts))
    reading = read(lines, source, expected, had)
    if more:
        # After new names nobody can say that somebody was not in the answer, or was left out.
        reading.things = [(name, Gap('transform_gave_none') if isinstance(state, Gap) and state.kind in ('not_there', 'transform_left_out') else state, values) for name, state, values in reading.things]
    return reading


def read(answer, source, expected, had):
    """From the lines of an answer to what holds now. `had`: what is known of the numbers that came before, see `numbers_so_far`."""
    by_name = {}
    for line in answer:
        by_name.setdefault(line['n'], []).append((*dated(line, source), line))
    values = len(source['values'])
    gone = source.get('gone') or []
    if not expected:
        # Somebody was there, and nobody has a place where the reason could stand. "Nobody came" would be a lie.
        of_somebody = [one for name in sorted(by_name) if usable(name) and name not in gone for one in by_name[name]]
        state = one_thing(of_somebody, 0, source)[0] if of_somebody else 1
        if isinstance(state, Gap) and state.kind != 'transform_left_out':
            return Reading(state)
    if source.get('keep'):
        return crowd(by_name, values, source['keep'])
    if not by_name:
        return Reading(Gap('no_lines'))
    learns = source.get('listed') is None
    def is_new(name):
        return learns and usable(name) and name not in gone and any(kind == 'good' and not line.get('w') and not line.get('lost') for kind, _, line in by_name[name])
    strangers = [name for name in by_name if name not in expected]
    new = sorted(name for name in strangers if is_new(name))
    facts = {'came': len(by_name), 'expected': len(expected), 'not_on_the_list': len(strangers) - len(new)}
    things = []
    for name in sorted(expected) + new:
        things.append((name, *(one_thing(by_name[name], values, source) if name in by_name else (Gap('not_there', **facts), []))))
    if learns:
        things = [(name, state, [never(name, n, number, things, had) for n, number in enumerate(numbers)]) for name, state, numbers in things]
    looked_at = sum(kind == 'good' for name in [*expected, *new] for kind, *_ in counted(by_name.get(name, [])))
    all_lines = sum(len(counted(lines)) for lines in by_name.values())
    return Reading(sum(not isinstance(state, Gap) for _, state, _ in things), things, not_used=all_lines - looked_at)


def never(name, n, number, things, had):
    """Whoever never had a number does not miss it, when somebody else has or had it. `had`: for each name that is known the places of its
    numbers, then those that anybody had, and whether it is known who never came."""
    of, anybody, is_all_known = had
    if not isinstance(number, Gap) or number.kind != 'no_value':
        return number
    has_had_it = n in of[name] if name in of else not is_all_known
    is_somebody = not is_all_known or n in anybody or any(n < len(numbers) and not isinstance(numbers[n], Gap) for _, _, numbers in things)
    return number if has_had_it or not is_somebody else Gap('never_had')


def crowd(by_name, values, keep):
    members, not_used = [], 0
    for name in sorted(by_name):
        lines = by_name[name]
        good = [line for kind, _, line in lines if kind == 'good' and not line.get('w') and not line.get('lost')] if usable(name) else []
        not_used += len(counted(lines)) - len(good)
        if good:
            # Only its kind is kept for somebody who comes and goes.
            members.append((name, [one_value(lines, n, {'oldest': 0, 'ahead': 0}) for n in range(values)]))
    most = keep['most']
    names = {name for name, _ in members}
    if most is not None and len(members) > most:
        names = set()
        for ranking in keep['by']:
            def score(member):
                numbers = [member[1][n] for n in ranking if not isinstance(member[1][n], Gap)]
                return (0, -sum(numbers), member[0]) if numbers else (1, 0, member[0])
            names.update(name for name, _ in sorted(members, key=score)[:most])
    return Reading(len(members), [], Crowd([(name, numbers, name in names) for name, numbers in members]), not_used)


# --- the program -----------------------------------------------------------------------------------------------------------------

class Program:
    """One life of it, from its start until it stops or dies."""

    def __init__(self, world, setting):
        self.w, self.s = world, setting
        self.sources = setting['sources']
        self.notes = deepcopy(world.disk)
        now = world.clocks()
        self.before = self.notes.line
        self.line = self.notes.line or Line(0, 0, now)
        self.took, self.first, self.set = None, True, 0
        self.expected, self.known, self.had = None, {}, {}
        self.opened = False
        world.is_ours = True                     # it has whatever lies there
        self.look_for_the_book()

    def write(self):
        self.w.disk, self.w.is_ours = deepcopy(self.notes), True

    def look_for_the_book(self):
        """The book is right about what it has. Its answer: nothing, or why it cannot be used."""
        if 'facts' in self.w.away:
            self.opened = False
            return Gap('disk', ('code', 14))
        book, notes = self.w.book, self.notes
        if not self.opened:
            self.opened = True
            # Whoever gave the later sign of life knows more about the clocks, and about how the program ended.
            later = notes.belongs and (not book.line or (notes.line.era, notes.line.clocks.steady) >= (book.line.era, book.line.clocks.steady))
            if book.line and not later:
                # Without notes the time line of the book goes on, and also when they are an old copy.
                self.before = self.line = book.line
            notes.belongs, notes.line = True, self.line
            if book.covered is not None:
                begun, until = notes.begun or (EVER, notes.end)
                if until is None or until < book.covered:
                    # The book had looks that these notes never saw. So it says who is missing.
                    notes.open = self.from_the_book()
                elif notes.begun and begun < book.covered:
                    # The last look was saved, and nobody noted it any more. Whoever was missing in it for the first time stands in the book.
                    known = {(o.area, o.who) for o in notes.open}
                    notes.open += [o for o in self.from_the_book() if (o.area, o.who) not in known]
                if not later:
                    notes.goodbye = book.goodbye
        covered = book.covered
        if covered is None:
            notes.saved = None
            return None
        if notes.begun and notes.begun[0] < covered:
            # It died after the look was saved.
            notes.begun = None
        if notes.saved is not None and notes.saved > covered:
            notes.known = [(covered, notes.saved, Gap('lost'))] + [k for k in notes.known if k[0] >= notes.saved]
        notes.known = [(max(a, covered), b, why) for a, b, why in notes.known if b > covered]
        notes.end = max(covered, covered if notes.end is None else notes.end)
        notes.saved = covered
        return None

    def from_the_book(self):
        """The notes got lost. What would they say, as far as the saved looks tell? Each moment at which something changed once more, one
        source after the other. Only who was told of it stays lost, and in which order it was noticed. So the order is that of the settings."""
        book, found = self.w.book, []
        for source in self.sources:
            path = ('source', source['name'])
            learned = book.learned(source['name']) if not source.get('keep') else []
            names = sorted(learned if source.get('listed') is None else source['listed'])
            names = [name for name in names if name not in (source.get('gone') or [])]
            things = [path + ('thing', name) for name in names]
            numbers = {thing: [thing + ('value', value['name']) for value in source['values']] for thing in things}
            rows = {series: [(at, state) for at, state, _ in book.rows.get(series, []) if (series, at) not in book.gone]
                    for series in [path, *things, *(n for all_ in numbers.values() for n in all_)]}
            one, holds, places = Program.__new__(Program), dict.fromkeys(rows), dict.fromkeys(rows, 0)
            one.w, one.s, one.sources, one.notes = self.w, self.s, [source], Notes()
            # Without a row nobody knows how it was: somebody cleaned up. Then nothing is known to be missing.
            def state(series):
                return 1 if holds[series] is None else holds[series]
            # What nobody asked for at that time is missed by nobody: a source, a thing in it, or one of its numbers.
            def is_asked(series):
                return not (isinstance(holds[series], Gap) and holds[series].kind == 'off_the_list')
            one.is_asked = lambda o, _: all(is_asked(series) for series in [path, path + ('thing', *o.who[1:2]), path + ('thing', *o.who[1:2], 'value', *o.who[2:])][:len(o.who)])
            for at in sorted({at for all_ in rows.values() for at, _ in all_}):
                for series, all_ in rows.items():
                    while places[series] < len(all_) and all_[places[series]][0] <= at:
                        holds[series] = all_[places[series]][1]
                        places[series] += 1
                if not is_asked(path):
                    # At that time nobody asked this source, so nobody missed anything.
                    one.notes.open = []
                    continue
                reading = Reading(state(path), crowd=True if source.get('keep') and not isinstance(holds[path], Gap) else None)
                if not isinstance(holds[path], Gap):
                    reading.things = [(thing[-1], state(thing), [] if isinstance(holds[thing], Gap) else [state(n) if is_asked(n) else 1 for n in numbers[thing]]) for thing in things if is_asked(thing)]
                shift = [shift for since, _, shift in book.clock if since <= at][-1]
                one.who_is_missing(Moment(at, None, at - shift, None, None, None, None, 0, None), [reading], None)
            values = [value['name'] for value in source['values']]
            def place(o):
                return o.who[1:2], values.index(o.who[2]) + 1 if len(o.who) > 2 else 0, o.area == 'rows'
            found += [replace(o, first_look=self.notes.looks, told=False) for o in sorted(one.notes.open, key=place)]
        return found

    def go_on(self):
        """Our own line up to now, in thousandths of a second."""
        self.line, by = self.line.go_on(self.w.clocks())
        self.set += by
        return self.line.moment()

    def moment(self, now, refused):
        line, notes, pace = self.line, self.notes, self.s['pace']
        at = now // 1000
        until = at + pace - (at - line.shift) % pace
        facts = self.before.away(line.clocks) if self.before else {}
        if not self.first:
            meanwhile = Gap('late', **facts, **({} if self.took is None else {'took_ms': self.took}))
        else:
            meanwhile = Gap('stopped' if notes.goodbye else 'silent', **facts)
        sign = notes.begun[0] if notes.begun else notes.end
        if sign is None or (self.first and notes.goodbye):
            sign = None
        else:
            sign = (sign, sign - (self.before or line).shift)
        return Moment(at, until, at - line.shift, line.clocks.steady + until * 1000 - now, line, meanwhile, sign, self.set, refused)

    def wait(self):
        while not self.w.stopped:
            if not self.w.is_ours:
                # Somebody deleted the notebook, or put another one there. Whoever looks after the book puts it back at once.
                self.write()
            now, free = self.go_on(), self.notes.free()
            if now < free * 1000:
                if self.first:
                    self.hello(now)
                self.w.sleep(free * 1000 - now)
                says = self.w.healths[-1]['health']
                assert says['looks'] and not says['stopped_by_somebody'], 'it waits for its next look, and the law about health does not know that'
                continue
            refused = self.look_for_the_book()
            now, free = self.go_on(), self.notes.free()
            if now >= free * 1000:
                return self.moment(now, refused)
        return None

    def hello(self, now):
        """It begins in the time that the last look has told already. It has nothing to do yet, but nobody may think that it is stopped."""
        m = self.moment(now, None)
        self.news_of_before(m)
        self.notes.goodbye = False
        self.write()
        self.before, self.set, self.first = m.line, 0, False

    def run(self):
        while (moment := self.wait()) is not None:
            self.look(moment)
        self.goodbye()

    def goodbye(self):
        """First into the notebook, then into the book: all of the time until now, why nothing was saved in it, and that somebody
        stopped the program here. A book in which no look ever was has nothing that could end."""
        w, notes, book = self.w, self.notes, self.w.book
        refused = self.look_for_the_book()
        now = max(self.go_on(), notes.free() * 1000)
        m = self.moment(now, None)
        self.news_of_before(m)
        notes.until_now(m.at, m.meanwhile)
        notes.goodbye = True
        notes.rests = {}
        self.write()
        if refused is None:
            w.edge('compare', 'start')
            w.edge('compare', 'end')
            w.edge('save', 'start')
            if book.covered is not None and 'facts' not in w.held | w.away:
                self.into_the_book(self.own_rows(book.covered, m.at), m.line, m.at)
                book.covered, book.goodbye = m.at, True
                notes.known, notes.saved = [], m.at
                self.write()
            w.edge('save', 'end')
        says = health(w.disk, w.clocks(), False)
        assert says['stopped_by_somebody'] and not says['looks'], 'it is stopped, and the law about health does not know that'

    def news_of_before(self, m):
        """What has to be told of the time before this moment."""
        if m.last_sign and m.at - m.last_sign[0] >= max(self.s['seconds'], self.s['misses'] * self.s['pace']):
            self.notes.out.append((f'program_was_silent:{m.last_sign[0]}', m.wall, f'Our program gave no sign of life from {text(m.last_sign[1])} until {text(m.wall)}. It is back.', [], 0))
        if abs(m.set) >= self.s['clock']:
            # When the computer was off meanwhile, only the least that it can be is known.
            restarted = self.notes.line is not None and self.notes.line.era != m.line.era
            how = 'forward by about' if m.set > 0 else 'back by at least' if restarted else 'back by about'
            self.notes.out.append((f'clock_was_set:{m.at}', m.wall, f'Somebody set the clock of this computer {how} {abs(m.set)} seconds.', [], 0))
        self.notes.line, self.notes.pace = m.line, self.s['pace']

    # --- one look

    def look(self, m):
        w, notes, begun = self.w, self.notes, self.w.steady
        self.before, self.set, self.first = m.line, 0, False
        w.edge('begin', 'start')
        self.news_of_before(m)
        notes.until_now(m.at, m.meanwhile)
        notes.end, notes.begun, notes.goodbye = m.at, (m.at, m.until), False
        self.write()
        refused = m.refused
        self.expected = [self.who_has_to_come(source, refused is None) for source in self.sources]
        w.edge('begin', 'end')
        readings = [self.one_source(n, m) for n in range(len(self.sources))]
        w.edge('compare', 'start')
        if refused is None and 'facts' in w.away:
            refused = Gap('disk', ('code', 14))
        w.edge('compare', 'end')
        w.edge('save', 'start')
        if refused is None and 'facts' in w.held:
            refused = Gap('disk', ('code', 5))
        if refused is None:
            self.save(m, readings)
            self.known = {source['name']: self.w.book.learned(source['name']) for source in self.sources}
            self.had = {source['name']: self.w.book.numbers_so_far(source) for source in self.sources}
        w.edge('save', 'end')
        w.edge('how-did-it-end', 'start')
        notes.looks += 1
        notes.begun, notes.end = None, m.until
        if refused is None:
            notes.known, notes.saved = [], m.until
        else:
            notes.known.append((m.at, m.until, refused))
        w.edge('how-did-it-end', 'end')
        w.edge('who-is-missing', 'start')
        over = self.who_is_missing(m, readings, refused)
        w.edge('who-is-missing', 'end')
        w.edge('words', 'start')
        self.words(m, over)
        w.edge('words', 'end')
        w.edge('note', 'start')
        self.write()
        w.edge('note', 'end')
        w.edge('send', 'start')
        self.send(m)
        w.edge('send', 'end')
        w.edge('last-word', 'start')
        w.edge('last-word', 'end')
        self.took = w.steady - begun
        broke = next((r.state.detail[1] for r in readings if isinstance(r.state, Gap) and r.state.kind == 'step'), None)
        w.looks.append({'t': w.t, 'at': m.at, 'refused': refused and trouble_json(refused), 'broke': broke, 'waiting': len(notes.out)})

    def who_has_to_come(self, source, book_is_there):
        """Those on the list. Without a list: whoever came at a look that was saved. The book knows them. While it is away, what it
        knew last counts, and whoever is noted as missing is known from then on. Otherwise a trouble would be over that is not, and
        whoever comes back and is missing again would not be missed."""
        if source.get('keep'):
            return []
        if source.get('listed') is not None:
            return source['listed']
        name, gone = source['name'], source.get('gone') or []
        if book_is_there:
            self.known[name] = self.w.book.learned(name)
            self.had[name] = self.w.book.numbers_so_far(source)
        else:
            noted = [o.who[1] for o in self.notes.open if o.area == 'numbers' and len(o.who) > 1 and o.who[0] == name]
            of, anybody, is_all_known = self.had.get(name, ({}, set(), False))
            # Of somebody whom only the notebook knows, it also knows which numbers never came. All others may have been there.
            places = {value['name']: n for n, value in enumerate(source['values'])}
            new = {thing: {*places.values()} for thing in noted if thing not in self.known.get(name, [])}
            for o in self.notes.open:
                if o.area == 'numbers' and o.who[0:1] == (name,) and len(o.who) > 2 and o.who[1] in new and o.trouble[0] == 'never_had':
                    new[o.who[1]].discard(places.get(o.who[2]))
            self.had[name] = {**of, **new}, anybody, is_all_known
            self.known[name] = {*self.known.get(name, []), *noted}
        return sorted({*self.known[name]} - {*gone})

    def one_source(self, n, m):
        w, source = self.w, self.sources[n]
        name = source['name']
        w.edge('time-to-ask', 'start')
        rest = self.notes.rests.get(name)
        resting = max(0, rest['until'] - m.at) if rest else 0
        w.edge('time-to-ask', 'end')
        if resting > 0:
            w.edge('leave-alone', 'start')
            reading = Reading(Gap(rest['kind'], asked=0, rests_s=resting))
            w.edge('leave-alone', 'end')
        else:
            w.edge('ask', 'start')
            reading = self.ask(n, m)
            w.edge('ask', 'end')
        if not (isinstance(reading.state, Gap) and reading.state.kind == 'step'):
            for number in range(1, len((source.get('changes') or {'steps': []})['steps']) + 1):
                w.edge(f'transform-{number}', 'start')
                w.edge(f'transform-{number}', 'end')
            w.edge('sort', 'start')
            w.edge('sort', 'end')
            w.edge('keep-rows', 'start')
            if reading.crowd:
                refused = w.keep_rows(source, m, reading.crowd, reading.not_used)
                if refused:
                    reading = Reading(refused)
            w.edge('keep-rows', 'end')
        w.edge('came', 'start')
        w.edge('came', 'end')
        return reading

    def ask(self, n, m):
        w, source = self.w, self.sources[n]
        name, before = source['name'], self.notes.rests.get(source['name'])
        if before and before['kind'] == 'said_refused':
            # The program may die in this call. So it counts as refused until we know better.
            self.leave_alone(name, self.rest(before, {'fail': 'said_refused'}, m.at))
        begun, tries, failed, answer, failure = w.steady, 0, 0, None, None
        while tries < source['tries']:
            tries += 1
            if tries > 1:
                w.wait(source['pause'])
            asked = w.steady
            says = w.answer(name)
            word = says.get('fail')
            if word == 'it_breaks':
                return Reading(Gap('step', ('step', 'ask')))
            if word == 'still_hanging' and failure:
                failed += 1
                break
            if w.steady - asked > source['limit'] + 1500:
                says = {'fail': 'limit'}
            elif not word:
                answer = says
                break
            failed += 1
            failure = says
            if says['fail'] not in AGAIN or w.steady + source['pause'] >= m.end:
                break
        waited = w.steady - begun
        self.leave_alone(name, self.rest(before, None if answer else failure, m.at))
        if answer:
            had = self.had.get(source['name'])
            return read_after(source['changes'], answer['lines'], source, self.expected[n], had) if source.get('changes') else read(answer['lines'], source, self.expected[n], had)
        facts, detail, number = {'tries': tries, 'failed': failed, 'waited_ms': waited}, None, failure.get('number')
        if failure['fail'] == 'script_failed' and number is not None:
            detail = ('code', number)
        if failure['fail'] == 'not_started':
            detail = ('code', number or 0)
        if failure['fail'] == 'said_busy' and number is not None:
            facts['come_back_after_s'] = number
        if failure['fail'] == 'too_long':
            facts['most_bytes'] = number or 0
        return Reading(Gap(failure['fail'], detail, **facts))

    def rest(self, before, failure, at):
        """Whoever refuses us is asked less and less often. Whoever is busy says how long to wait."""
        if failure is None:
            return None
        refusals = before['times'] if before and before['kind'] == 'said_refused' else 0
        if failure['fail'] == 'said_refused':
            wait = self.s['pace']
            for _ in range(refusals):
                wait = min(wait * 2, max(HOUR, self.s['pace']))
            return {'until': at + min(wait, max(HOUR, self.s['pace'])), 'times': refusals + 1, 'kind': 'said_refused'}
        if failure['fail'] == 'said_busy' and failure.get('number') is not None:
            return {'until': at + min(max(failure['number'], 0), HOUR), 'times': 1, 'kind': 'said_busy'}
        return {'until': at, 'times': refusals, 'kind': 'said_refused'} if refusals else None

    def leave_alone(self, name, rest):
        if self.notes.rests.get(name) != rest:
            self.notes.rests.pop(name, None)
            if rest:
                self.notes.rests[name] = rest
            self.write()

    # --- into the book

    def save(self, m, readings):
        book = self.w.book
        news = []                                # series, at, state, whose
        begins = m.at if book.covered is None else book.covered
        if book.covered is None and self.notes.known:
            begins = min(begins, self.notes.known[0][0])
        news += [*self.own_rows(begins, m.at), ((), m.at, 1, None)]
        on_the_list = {()}
        for source in self.sources:
            path = ('source', source['name'])
            on_the_list.add(path)
            on_the_list.add(path + ('count', 'not used'))
            if source.get('keep'):
                on_the_list.add(path + ('count', 'left out'))
            # Whoever was taken off and came now is on it again.
            for thing in {*self.who_has_to_come(source, True), *(name for name, *_ in readings[self.sources.index(source)].things)}:
                on_the_list.add(path + ('thing', thing))
                on_the_list.update(path + ('thing', thing, 'value', value['name']) for value in source['values'])
        for series in book.order:
            if series and series not in on_the_list and series[:-2] in on_the_list:
                news.append((series, m.at, Gap('off_the_list'), None))
        for n, (source, reading) in enumerate(zip(self.sources, readings)):
            path = ('source', source['name'])
            news.append((path, m.at, reading.state, n))
            if isinstance(reading.state, Gap):
                continue
            if reading.crowd:
                news.append((path + ('count', 'left out'), m.at, reading.crowd.left_out(), n))
            news.append((path + ('count', 'not used'), m.at, reading.not_used, n))
            for thing, state, numbers in reading.things:
                news.append((path + ('thing', thing), m.at, state, n))
                news.extend((path + ('thing', thing, 'value', value['name']), m.at, number, n) for value, number in zip(source['values'], numbers))
        self.into_the_book(news, m.line, m.at)
        if book.first is None:
            book.first = book.kept_from = begins
            book.clock = [(begins, m.line.era, m.line.shift)]
        for source, reading in zip(self.sources, readings):
            if source.get('keep'):
                columns = book.columns.setdefault(source['name'], [])
                names = [source['values'][n]['name'] for n in source['keep']['add_up']]
                columns.extend(name for name in names if name not in columns)
            if reading.crowd:
                self.add_up(source, reading.crowd, m)
        for source in self.sources:
            for value in source['values']:
                book.meaning[source['name'], value['name']] = (value['what'], value['unit'], value['decimals'])
        book.covered, book.goodbye = m.until, False

    def own_rows(self, begins, now):
        """What our own program has to say about the time between."""
        at, news = begins, []
        for begin, end, why in self.notes.known:
            assert begin == at, f'a time without a reason: {at} to {begin}'
            news.append(((), begin, why, None))
            at = end
        assert at == now, f'a time without a reason: {at} to {now}'
        return news

    def into_the_book(self, news, line, now):
        """Only what is new gets a row. The clock gets one when it was set since the last time, and it counts from now on."""
        book = self.w.book
        last, fresh = {}, []
        for series, at, state, whose in news:
            before = last[series] if series in last else book.last(series)
            if not same(before, state):
                fresh.append((series, at, state, whose))
            last[series] = state
        shared = {}
        for series, at, state, whose in fresh:
            if isinstance(state, Gap):
                shared[whose, at, state.trouble] = shared.get((whose, at, state.trouble), 0) + 1
        book.strokes += 1
        for series, at, state, whose in fresh:
            book.enter(series)
            book.written[series, at] = book.strokes
            book.rows[series].append((at, state, shared.get((whose, at, state.trouble)) if isinstance(state, Gap) else None))
        if book.clock and book.clock[-1][1:] != (line.era, line.shift):
            # A look right at the moment of a goodbye: no time lies between them, so only the newer one counts.
            book.clock = [row for row in book.clock if row[0] < now] + [(now, line.era, line.shift)]
        book.line = line

    def add_up(self, source, crowd, m):
        """Second by second into the hours that the clock on the wall showed."""
        book = self.w.book
        added = [(n, source['values'][n]['name']) for n in source['keep']['add_up']]
        came = {name: (kept, {value: None if isinstance(numbers[n], Gap) else numbers[n] for n, value in added}) for name, numbers, kept in crowd.members}
        book.answers.setdefault(source['name'], []).append((m.at, m.until, came))
        since, _, shift = book.clock[-1]
        hours, at = {}, m.at
        while at < m.until:
            end = min(m.until, at + HOUR - (at - shift) % HOUR)
            hour = max(at - (at - shift) % HOUR, since)
            hours[hour] = hours.get(hour, 0) + end - at
            at = end
        for hour, seconds in hours.items():
            for name, numbers, kept in crowd.members:
                sums = book.totals.setdefault((source['name'], hour, name), [0, 0, {}])
                sums[0] += seconds
                sums[1] += seconds if kept else 0
                for n in source['keep']['add_up']:
                    one = sums[2].setdefault(source['values'][n]['name'], [0, 0, 0])
                    if isinstance(numbers[n], Gap):
                        one[2] += seconds
                    else:
                        one[0] += numbers[n] * seconds
                        one[1] += seconds

    # --- who has to hear of it

    def who_is_missing(self, m, readings, refused):
        notes = self.notes
        missing = []
        for source, reading in zip(self.sources, readings):
            path = (source['name'],)
            if isinstance(reading.state, Gap):
                missing.append(('rows' if reading.state.kind == 'disk' else 'numbers', path, reading.state))
            for thing, state, numbers in reading.things:
                if isinstance(state, Gap):
                    missing.append(('numbers', path + (thing,), state))
                missing.extend(('numbers', path + (thing, value['name']), number) for value, number in zip(source['values'], numbers) if isinstance(number, Gap))
        if refused:
            missing.append(('database', (), refused))
        before = {(o.area, o.who): o for o in notes.open}
        now = {(area, who): state for area, who, state in missing}
        def above(who):
            return [who[:n] for n in range(len(who) - 1, 0, -1)]
        told_above = {key for key, o in before.items() if o.told and not o.hidden}
        kept, new, over, turned = [], [], [], set()
        def is_calm(o):
            return o.trouble[0] in CALM
        for key, state in now.items():
            if key in before:
                was_calm, before[key].trouble = is_calm(before[key]), state.trouble
                if was_calm == (state.kind in CALM):
                    continue
                # What nobody missed is another trouble than what somebody misses. So the one is over, and the other one begins.
                turned.add(key)
            # What hung under a trouble that is over has been missing just as long, when somebody missed the one and the other.
            parent = next((before[key[0], up] for up in above(key[1]) if (key[0], up) in before), None)
            if parent and is_calm(parent) == (state.kind in CALM):
                new.append(replace(parent, who=key[1], trouble=state.trouble, hidden=False))
            else:
                new.append(Open(key[0], key[1], state.trouble, m.at, m.wall, notes.looks - 1))
        for o in notes.open:
            if (o.area, o.who) in turned:
                if is_calm(o):
                    o.hidden = False
                    over.append(o)
                continue
            is_there = (o.area, o.who) in now
            if not is_there and not self.shows(o, readings, refused):
                # Nobody tried it, so this is neither good news nor a miss.
                o.first_look += 1
                kept.append(o)
                continue
            o.told = o.told or o.trouble[0] not in CALM and any((o.area, up) in told_above for up in above(o.who))
            o.hidden = any((o.area, up) in now for up in above(o.who))
            if not is_there and not self.is_asked(o, readings):
                # Whoever is on no list is not missing, also while something further up is.
                o.trouble, o.hidden = ('off_the_list', None), False
            (kept if is_there or o.hidden else over).append(o)
        notes.open = kept + new
        return over

    def place(self, who):
        return next((n for n, source in enumerate(self.sources) if who and source['name'] == who[0]), None)

    def shows(self, o, readings, refused):
        """Does this look show that the trouble is over? Without that it is not over."""
        if o.area in ('database', 'program'):
            return refused is None
        n = self.place(o.who)
        if n is None:
            return True
        reading, source = readings[n], self.sources[n]
        if o.area == 'rows':
            return reading.crowd is not None or not source.get('keep')
        return not (isinstance(reading.state, Gap) and reading.state.kind == 'disk')

    def is_asked(self, o, readings):
        if o.area in ('database', 'program'):
            return True
        n = self.place(o.who)
        if n is None:
            return False
        source = self.sources[n]
        if o.area == 'rows':
            return bool(source.get('keep'))
        # A silent source has no things, and yet each of them is asked for.
        if len(o.who) > 1 and o.who[1] not in self.expected[n] and o.who[1] not in [thing for thing, *_ in readings[n].things]:
            return False
        return len(o.who) < 3 or o.who[2] in [value['name'] for value in source['values']]

    def words(self, m, over):
        notes, s = self.notes, self.s
        def long_enough(o):
            return o.area != 'numbers' or (notes.looks - o.first_look >= s['misses'] and m.at - o.since >= s['seconds'])
        new = [o for o in notes.open if not o.told and not o.hidden and o.trouble[0] not in CALM and long_enough(o)]
        for area in ('program', 'database', 'rows', 'numbers'):
            back = [o for o in over if o.area == area and o.told and not o.hidden]
            still = [o for o in notes.open if o.area == area and o.told and not o.hidden]
            begins = [o for o in new if o.area == area]
            if back:
                notes.out.append(it_is_over(area, back, still, m))
            if begins:
                notes.out.append(it_begins(area, begins, m))
        for o in new:
            o.told = True

    def send(self, m):
        notes, sent = self.notes, False
        while notes.out:
            if not self.w.tell(notes.out[0]):
                break
            notes.out.pop(0)
            sent = True
            # Another one only when it will be out before the next look begins.
            if self.w.steady + self.s['telling'] >= m.end:
                break
        if sent:
            self.write()


# --- the invented world ----------------------------------------------------------------------------------------------------------

class World:
    """The same simple rules as in ../world: when time passes, whatever is planned for it happens."""

    def __init__(self, plan):
        self.plan, start = plan, plan['start']
        self.t, self.wall, self.steady, self.awake, self.boot = 0, start['wall'], start['steady'], start['awake'], start['boot']
        self.next, self.deaf, self.held, self.away, self.armed = 0, False, set(), set(), []
        self.settings, self.stopped = 0, None
        self.book, self.copy, self.disk = Book(), None, Notes()
        self.old_notes = Notes()                 # as they were when somebody made the copy
        self.is_ours = True                      # the notebook that lies there is the one that the program has
        self.rows = {}                           # (source, at) -> (until, wall, came, left out, not used, names, {name: numbers})
        self.heard, self.asked, self.looks, self.starts, self.healths = [], [], [], [], []

    def clocks(self):
        return Clocks(self.wall, self.steady, self.awake, self.boot)

    def step(self, ms):
        self.t, self.wall, self.steady, self.awake = self.t + ms, self.wall + ms, self.steady + ms, self.awake + ms

    def pass_(self, ms, wakes=False):
        events = self.plan['events']
        while True:
            event = events[self.next] if self.next < len(events) and events[self.next]['t'] <= self.t + ms else None
            if event is None:
                self.step(ms)
                return
            some = max(0, event['t'] - self.t)
            self.step(some)
            ms -= some
            self.next += 1
            self.happen(event)
            if wakes and event['do'] in ('stop', 'end'):
                return
            if wakes and event['do'] == 'notes':
                ms = 0                           # what else is due by now happens before it wakes up

    def sleep(self, ms):
        """Our program waits. It wakes up at once when somebody stops it or touches its notebook."""
        self.ask_health(self.is_ours)
        self.edge('sleep', 'start')
        self.pass_(ms, wakes=True)

    def ask_health(self, runs):
        self.healths.append({'t': self.t, 'health': health(self.disk, self.clocks(), runs)})

    def wait(self, ms):
        """All of it, on the steady clock. A wish to stop wakes whoever sleeps, and then the rest is slept. A sleep of the computer counts."""
        end = self.steady + ms
        while self.steady < end:
            self.sleep(end - self.steady)

    def happen(self, e):
        what = e['do']
        if what == 'wall':
            self.wall += e['by']
        elif what == 'nap':
            self.t, self.wall, self.steady = self.t + e['ms'], self.wall + e['ms'], self.steady + e['ms']
        elif what in ('hold', 'away'):
            getattr(self, {'hold': 'held', 'away': 'away'}[what]).add(e['file'])
        elif what in ('release', 'back'):
            getattr(self, {'release': 'held', 'back': 'away'}[what]).discard(e['file'])
        elif what in ('deaf', 'hears'):
            self.deaf = what == 'deaf'
        elif what == 'copy':
            self.copy, self.old_notes = deepcopy(self.book), deepcopy(self.disk)
        elif what == 'notes':
            self.change_the_notes(e['now'])
        elif what == 'forget':
            if self.book.covered is not None:
                limit = self.book.forget(self.book.covered - e['keep'])
                self.rows = {key: row for key, row in self.rows.items() if key[1] >= limit}
        elif what == 'kill':
            self.armed.append(dict(e))
        else:
            self.stopped = e

    def edge(self, step, edge):
        if self.stopped and self.stopped['do'] == 'end':
            return
        kill = next((k for k in self.armed if k['step'] == step and k['edge'] == edge), None)
        if kill is None:
            return
        if kill['skip'] > 0:
            kill['skip'] -= 1
            return
        self.armed.remove(kill)
        raise Death(kill['again'])

    def answer(self, name):
        self.asked.append([self.t, name])
        says = [says for since, says in self.plan['answers'][name] if since <= self.t][-1]
        self.pass_(says['took'])
        self.edge('asked', 'end')
        return says

    def tell(self, message):
        if self.deaf:
            return False
        id_, wall, words, who, more = message
        self.heard.append({'t': self.t, 'message': {'id': id_, 'at': text(wall), 'text': words, **({'who': who} if who else {}), **({'more': more} if more else {})}})
        self.pass_(self.plan['settings'][self.settings]['telling'])
        self.edge('told', 'end')
        return True

    def keep_rows(self, source, m, crowd, not_used):
        if 'rows' in self.away or 'rows' in self.held:
            return Gap('disk', ('code', 14 if 'rows' in self.away else 5))
        numbers = {name: [n.kind if isinstance(n, Gap) else n for n in values] for name, values, kept in crowd.members if kept}
        self.rows[source['name'], m.at] = (m.until, m.wall, len(crowd.members), crowd.left_out(), not_used, [v['name'] for v in source['values']], numbers)
        return None

    def play(self):
        again = None
        while True:
            if again:
                self.go_on(again)
            again = None
            if not self.stopped:
                try:
                    self.one_life()
                except Death as death:
                    again, self.stopped = death.args[0], None
                    continue
            if self.stopped:
                if self.stopped['do'] == 'end':
                    self.ask_health(False)
                    return self
                again, self.stopped = self.stopped['again'], None

    def go_on(self, again):
        if again['restore'] and (self.away | self.held) & {'facts'}:
            raise Impossible(again)
        self.ask_health(False)
        self.change_the_notes(again['notes'])
        if again['restore']:
            self.book = deepcopy(self.copy)
        self.settings = again['settings']
        self.pass_(again['pause'])
        if again['boot']:
            self.boot, self.steady = again['boot']
            self.awake = self.steady

    def change_the_notes(self, now):
        if now != 'there':
            self.disk, self.is_ours = deepcopy(self.old_notes) if now == 'old' else Notes(), False

    def one_life(self):
        self.ask_health(False)
        setting = self.plan['settings'][self.settings]
        error = 'there is no book at HERE. A new one has to be begun first' if 'facts' in self.away else self.does_not_fit(setting)
        if error:
            self.starts.append({'t': self.t, 'error': error})
            self.pass_(5000, wakes=True)
            return
        Program(self, setting).run()

    def does_not_fit(self, setting):
        """Old and new numbers have to fit together, or it does not start."""
        for source in setting['sources']:
            name, comes_and_goes = source['name'], bool(source.get('keep'))
            if self.book.under(('source', name), 'thing') if comes_and_goes else 'left out' in self.book.under(('source', name), 'count'):
                return f'the book at HERE cannot be used: in the source "{name}" things were on a list and now they come and go, or the other way round. Give it a new name'
            for value in source['values']:
                _, unit, decimals = self.book.meaning.get((name, value['name']), (0, value['unit'], value['decimals']))
                if (unit, decimals) != (value['unit'], value['decimals']):
                    return f'the book at HERE cannot be used: the saved numbers of "{value["name"]}" in "{name}" have another unit or other decimals. Give the new ones a new name'
        return None
