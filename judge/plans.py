"""Dice make a plan for an invented life. The same number always makes the same plan."""
import math
from changes import invent
from copy import deepcopy
from datetime import datetime
from laws import Clocks, usable
from random import Random

PACES = [1, 2, 5, 7, 10, 10, 10, 15, 30, 60, 60, 90, 300, 900, 1000, 3600, 5000, 28800]
GRACE = 500
# Outside of the sources, and in them. Where several sources are asked at once, only the first ones have a fixed order.
STEPS = ['begin', 'compare', 'save', 'how-did-it-end', 'who-is-missing', 'words', 'note', 'send', 'told', 'last-word', 'sleep']
INSIDE = ['time-to-ask', 'leave-alone', 'ask', 'asked', 'transform-1', 'transform-2', 'sort', 'keep-rows', 'came']
SOURCES = ['Storage North', 'Storage South', 'Switches', 'Clients', 'Büro 1', 'a/b', 'left out', 'our program']
NAMES = ['a', 'b', 'c', 'vol-1', 'vol-2', 'VOL_1', 'vol 1', 'vol-10', 'vol-01', 'Müller 1', 'müller-1', 'MÜLLER_1', '東京-1', 'x' * 200, 'İstanbul', 'STRASSE', 'straße',
         'node.11.2', 'node-1-12', '...', '---', 'a"b', "a'b; DROP TABLE said", '%', '🙂', 'a\u00a0b', 'Σίσυφος', 'number', 'value', 'null']
BAD = ['', ' ', '\t', 'a\nb', 'x' * 201, '\x1b[2J', 'é' * 101, '\x7f', '\u0085', 'a\x1fb']
WORDS = ['said_no_answer', 'said_no_connection', 'said_refused', 'said_busy', 'said_error']
FAILS = ['limit', 'limit', 'said_no_answer', 'said_no_connection', 'said_no_connection', 'said_refused', 'said_refused', 'said_busy', 'said_busy', 'said_error', 'script_failed',
         'script_failed', 'too_long', 'no_text', 'still_hanging', 'not_started', 'it_breaks']
# Here the clocks of this Mac's time zone jump by an hour, if they do.
HOURS = range(1_767_225_600, 1_830_297_600, 3600)
JUMPS = [at for at in HOURS if datetime.fromtimestamp(at).astimezone().utcoffset() != datetime.fromtimestamp(at - 1).astimezone().utcoffset()] or [HOURS[0]]


class Dice(Random):
    def chance(self, p):
        return self.random() < p

    def pick(self, things):
        return things[int(self.random() * len(things))]

    def around(self, middle):
        """Something between a quarter of it and four times as much."""
        return max(1, int(middle * 4 ** self.uniform(-1, 1)))

    def some(self, things, least=0):
        return self.sample(things, self.randint(min(least, len(things)), len(things)))


# --- the settings ----------------------------------------------------------------------------------------------------------------

def value(d, name):
    return {'name': name, 'what': d.pick(['so many', 'how full it is']), 'unit': d.pick(['', 'GB', 'ms']), 'decimals': d.pick([0, 0, 0, 1, 2, 3, 9])}


def ranking(d, values):
    return d.sample(range(values), d.randint(1, values))


def keep(d, values):
    if not values:
        return {'most': None, 'by': [], 'add_up': []}
    most = d.pick([None, 0, 1, 2, 3, 5, 8])
    return {'most': most, 'by': [ranking(d, values) for _ in range(d.randint(1, 3))] if most is not None or d.chance(.3) else [], 'add_up': d.some(range(values))}


def source(d, name):
    values = [value(d, v) for v in d.sample(['used', 'free', 'wait', 'number'], d.pick([0, 1, 1, 1, 2, 2, 3]))]
    made = {'name': name, 'listed': None, 'gone': None, 'keep': None, 'values': values}
    kind = d.pick(['listed', 'listed', 'learned', 'learned', 'keep', 'keep'])
    if kind == 'listed':
        made['listed'] = d.sample(NAMES, d.randint(1, 6))
    elif kind == 'learned':
        made['gone'] = []
    else:
        made['keep'] = keep(d, len(values))
    made = {**made, 'oldest': d.pick([0, 999, 5000, 60_000, 60_000, 600_000]), 'ahead': d.pick([0, 1, 5000, 5000, 30_000])}
    return with_changes(d, made)


def with_changes(d, one):
    one['changes'] = invent(d, one, NAMES)
    totals = [step['name'] for step in (one['changes'] or {'steps': []})['steps'] if step['do'] == 'total']
    if totals and one['listed'] is not None and totals[0] not in one['listed'] and d.chance(.7):
        one['listed'].append(totals[0])
    renamed = [f'new {name}' for step in (one['changes'] or {'steps': []})['steps'] if step['do'] == 'rename' for name in step['names'] if name in (one['listed'] or [])]
    one['listed'] = one['listed'] and one['listed'] + [name for name in dict.fromkeys(renamed) if d.chance(.7) and usable(name)]
    return one


def longest(setting):
    """So long a look can wait for others: all tries of all sources, files that somebody holds, and one message."""
    each = [one['tries'] * (one['limit'] + GRACE + one['pause']) - one['pause'] + bool(one['keep']) for one in setting['sources']]
    return 1 + setting['telling'] + max(each) + (0 if setting['at_once'] >= len(each) else (sum(each) - max(each)) // setting['at_once'])


def fit(d, setting):
    """All tries of a look have to fit into its time, or the program does not even start."""
    together = setting['at_once'] > 1
    for one in setting['sources']:
        tries = 1 if together else d.pick([1, 2, 2, 3])
        one.update(tries=tries, pause=0 if tries == 1 else d.pick([0, 1, 200, 500, 2000]), limit=d.pick([200, 1000, 2000, 10_000]))
    while longest(setting) > setting['pace'] * 1000:
        one = max(setting['sources'], key=lambda one: one['tries'] * (one['limit'] + GRACE + one['pause']))
        if one['limit'] > 20:
            one['limit'] //= 2
        elif one['pause'] > 0:
            one['pause'] //= 2
        elif one['tries'] > 1:
            one['tries'] -= 1
        else:
            setting['sources'].pop()
    return setting


def first_setting(d):
    pace, together = d.pick(PACES), d.chance(.2)
    count = 1 if pace == 1 and not together else min(d.pick([1, 1, 2, 2, 3, 4]), pace) if not together else d.randint(2, 4)
    return fit(d, {
        'pace': pace, 'at_once': d.randint(2, 4) if together else 1, 'misses': d.pick([1, 2, 3, 3, 5]), 'seconds': d.pick([0, 0, pace, 3 * pace, 3 * pace + 1, 600]),
        'clock': d.pick([1, 2, 60, 60, 3600]), 'telling': d.pick([0, 1, 20, 300, pace * 400]), 'sources': [source(d, name) for name in d.sample(SOURCES, count)],
    })


def changed(d, old):
    """The same app with other settings."""
    new = deepcopy(old)
    sources = new['sources']
    for _ in range(d.randint(1, 4)):
        what, one = d.randrange(9), d.pick(sources)
        if what == 0:
            at = PACES.index(new['pace']) + d.pick([-1, 1])
            new['pace'] = PACES[min(max(at, 0), len(PACES) - 1)]
        elif what == 1 and len(sources) > 1:
            sources.remove(one)
        elif what == 2 and len(sources) < 4 and (new['at_once'] > 1 or new['pace'] >= 5):
            sources.insert(d.randint(0, len(sources)), source(d, d.pick([name for name in SOURCES if name not in [s['name'] for s in sources]])))
        elif what == 3:
            d.shuffle(sources)
        elif what in (4, 5):
            if one['listed'] is not None:
                one['listed'] = d.some(one['listed'], 1) + d.sample([n for n in NAMES if n not in one['listed']], d.randint(0, 2))
                if d.chance(.2):
                    one['listed'], one['gone'] = None, []
            elif one['keep']:
                one['keep'] = keep(d, len(one['values']))
            elif d.chance(.2):
                with_changes(d, one)
            elif d.chance(.2):
                one['listed'], one['gone'] = d.sample(NAMES, 3), None
            else:
                one['gone'] = d.sample(NAMES, d.randint(0, 6))
        elif what == 6 and one['values']:
            free = [n for n in ('used', 'free', 'wait', 'number') if n not in [v['name'] for v in one['values']]]
            if d.chance(.5) and free:
                one['values'].append(value(d, d.pick(free)))
            elif len(one['values']) > 1:
                one['values'].pop(d.randrange(len(one['values'])))
            if one['keep']:
                one['keep'] = keep(d, len(one['values']))
            with_changes(d, one)
        elif what == 7:
            for one in sources:
                for v in one['values']:
                    v['what'] = d.pick(['so many', 'how full it is'])
        elif what == 8:
            new.update(misses=d.pick([1, 2, 3]), seconds=d.pick([0, new['pace'], 600]), clock=d.pick([1, 60]))
    if len(sources) > new['pace'] and new['at_once'] == 1:
        new['pace'] = old['pace'] if old['pace'] >= len(sources) else 10
    if new['pace'] == 1 and new['at_once'] == 1:
        del sources[1:]
    new['telling'] = min(new['telling'], new['pace'] * 400)
    return fit(d, new)


def one_meaning(settings):
    """A value keeps its unit and its decimals, and a source its kind. Everything else can change."""
    values, kinds = {}, {}
    for setting in settings:
        for one in list(setting['sources']):
            for v in one['values']:
                v['unit'], v['decimals'] = values.setdefault((one['name'], v['name']), (v['unit'], v['decimals']))
            if kinds.setdefault(one['name'], bool(one['keep'])) != bool(one['keep']):
                one.update(keep=keep_or_not(one, kinds[one['name']]), listed=None, gone=None if kinds[one['name']] else [])
    return settings


def keep_or_not(one, comes_and_goes):
    return {'most': None, 'by': [], 'add_up': list(range(len(one['values'])))} if comes_and_goes else None


def wrong(d, setting):
    """With these it must not start, because old and new numbers would not fit together."""
    bad = deepcopy(setting)
    one = d.pick(bad['sources'])
    if one['values'] and d.chance(.5):
        d.pick(one['values'])['unit'] += '!'
    else:
        one.update(keep=keep_or_not(one, not one['keep']), listed=None, gone=[] if one['keep'] else None)
    return bad


# --- what a system says ----------------------------------------------------------------------------------------------------------

class System:
    """One invented system while time goes by."""

    def __init__(self, d, one, together):
        self.d, self.one, self.together = d, one, together
        listed = one['listed'] or []
        others = [n for n in NAMES if n not in listed]
        self.all = listed + d.sample(others, d.randint(0, 2)) if listed else d.sample(NAMES, d.randint(1, 7)) if not one['keep'] else d.sample(NAMES, d.randint(2, 12)) + [f'vm-{n}' for n in range(d.randint(0, 12))]
        self.there = set(d.some(self.all, len(self.all) * 2 // 3))
        self.numbers = {name: [self.number() for _ in range(4)] for name in self.all}
        # Some never have one of the numbers that the others have.
        self.lacks = {name: d.randrange(4) for name in self.all if d.chance(.25)}
        self.big = d.chance(.1)

    def number(self):
        d = self.d
        if getattr(self, 'big', False):
            return d.pick([2 ** 63 - 1, -(2 ** 63), 2 ** 62, -(2 ** 62), d.randint(-10 ** 18, 10 ** 18)])
        return d.pick([0, 1, d.randint(0, 9), d.randint(0, 5000), d.randint(-300, 300)])

    def goes_on(self):
        """Something about it changes."""
        d = self.d
        for _ in range(d.pick([0, 1, 1, 2, 4])):
            name = d.pick(self.all)
            if d.chance(.4):
                self.there ^= {name}
            elif d.chance(.1):
                # From now on it has the number that it never had, or it lacks one that it had.
                self.lacks.pop(name) if name in self.lacks else self.lacks.update({name: d.randrange(4)})
            else:
                self.numbers[name][d.randrange(4)] = self.number()

    def took(self):
        d, limit = self.d, self.one['limit']
        return 0 if self.together else d.pick([0, 1, 7, 40, d.randint(0, limit), d.randint(0, limit)])

    def fails(self, kind):
        d, limit = self.d, self.one['limit']
        says = {'took': self.took(), 'fail': kind}
        if kind == 'limit' and not self.together:
            says['took'] = limit + d.pick([0, 1, 200, 499])
        if kind == 'said_busy' and d.chance(.7):
            says['number'] = d.pick([0, 1, 5, 30, 90, 3600, 3601, 10 ** 6])
        if kind == 'script_failed' and d.chance(.7):
            says['number'] = d.pick([1, 2, 137, 255])
        if kind in ('too_long', 'not_started'):
            says['number'] = d.pick([2, 13, 100_000])
        return says

    def answers(self, strange):
        """What it says now. `strange`: how much of it is not as it should be."""
        d, lines = self.d, []
        def line(name, **more):
            v = list(self.numbers.get(name) or [self.number() for _ in range(4)])
            for n in range(4):
                if d.chance(strange):
                    v[n] = d.pick([None, None, 'x'])
            if name in self.lacks:
                v[self.lacks[name]] = None
            lines.append({'n': name, 'v': v, **more})
        for name in sorted(self.there):
            line(name, **self.stamp(strange))
            while d.chance(strange):
                # Once more, about the same or about something else of the same thing.
                again = deepcopy(lines[-1])
                again.update(self.stamp(.5))
                if d.chance(.4):
                    again['v'] = [self.number() for _ in range(4)]
                if d.chance(.3):
                    again['s'] = d.pick(['cpu0', 'cpu1'])
                lines.append(again)
        while d.chance(strange):
            line(d.pick(BAD + NAMES), **self.stamp(strange))
        d.shuffle(lines)
        took = self.took()
        if not self.together and d.chance(strange / 4):
            # It came, but much too late to belong to this moment. Or just in time.
            took = self.one['limit'] + d.pick([1499, 1500, 1501, 9000])
        return {'took': took, 'lines': lines}

    def stamp(self, strange):
        d, more = self.d, {}
        if d.chance(max(strange, .3)):
            old, ahead = self.one['oldest'], self.one['ahead']
            usual = -d.randint(0, old)
            more['t'] = d.pick(['bad', -old, -old - 1, -old - 5000, ahead, ahead + 1, ahead + 9000]) if d.chance(strange) else usual
        if d.chance(strange / 2):
            more['w'] = d.pick(WORDS)
        return more


def life(d, one, setting, length):
    """All that a system says, from the beginning of the world until its end."""
    system, look = System(d, one, setting['at_once'] > 1), setting['pace'] * 1000
    entries, t, strange = [], 0, d.pick([0, .02, .05, .15])
    while t < length and len(entries) < 500:
        mood = d.random()
        until = t + look * d.pick([.3, 1, 1, 2, 3, 5, 8, 20, 40])
        if mood < .25:
            kind = d.pick(FAILS)
            while t < until:
                entries.append((t, system.fails(kind)))
                t += d.around(look * 3)
                kind = d.pick([kind, kind, d.pick(FAILS)])
        elif mood < .35:
            # It cannot make up its mind, so a second try hears something else.
            until = min(until, t + 30_000)
            while t < until:
                entries.append((t, system.fails(d.pick(FAILS)) if d.chance(.6) else system.answers(strange)))
                t += d.randint(50, 900)
        elif mood < .42:
            entries.append((t, {'took': system.took(), 'lines': []}))
        else:
            while t < until:
                system.goes_on()
                entries.append((t, system.answers(strange if d.chance(.7) else .3)))
                t += d.around(look * 2)
        t = int(max(t, until)) if d.chance(.7) else int(t) + 1
    return [(int(t), says) for t, says in entries]


# --- what happens to the program -------------------------------------------------------------------------------------------------

def troubles(d, settings, length):
    look, together = settings[0]['pace'] * 1000, settings[0]['at_once'] > 1
    # Sources that are asked at the same moment have no order. So nothing may happen at the very first moment.
    events, free, copied, now, last = [], {'facts': 0, 'rows': 0, 'ears': 0}, False, 0, int(together)
    good = [n for n, setting in enumerate(settings) if not setting.get('wrong')]
    bad = [n for n, setting in enumerate(settings) if setting.get('wrong')]
    current = 0

    def again(at):
        nonlocal current
        if d.chance(.3):
            current = d.pick(good)
        pause = d.pick([0, 0, 1, 700, d.around(look), d.around(5 * look), d.around(30 * look)])
        boot = [f'boot-{at}', d.pick([0, 5000, d.randint(0, 10 ** 9)])] if d.chance(.3) else None
        notes = 'lost' if d.chance(.12) else 'old' if copied and d.chance(.15) else 'there'
        return {'pause': pause, 'boot': boot, 'settings': current, 'restore': copied and at >= free['facts'] and d.chance(.25), 'notes': notes}

    def soon(at, start):
        """Something happens while the new program still waits for its first look."""
        first = at + start['pause'] + d.pick([1, 1, d.around(look // 4)])
        return d.pick([
            {'t': at, 'do': 'kill', 'step': 'sleep', 'edge': 'start', 'skip': d.pick([0, 0, 1]), 'again': again(at)},
            {'t': first, 'do': 'nap', 'ms': d.pick([100, look, d.around(10 * look)])},
            {'t': first, 'do': 'stop', 'again': again(first)},
            {'t': first, 'do': 'notes', 'now': 'old' if copied and d.chance(.3) else 'lost'},
        ])

    while True:
        now += d.around(look * d.pick([1, 5, 12, 25]))
        # Often right at the edge of a look.
        t = now - now % look + d.pick([-1, 0, 1, 30]) if d.chance(.2) else now
        if t >= length:
            break
        # Each one comes after the one before it, or a file would be used while it is away.
        t = last = max(t, last)
        what = d.random()
        long = d.around(look * d.pick([.1, 1, 3, 6]))
        if what < .12:
            size = d.pick([400, 999, 1000, 1001, 1500, 5000, look, 60_000, d.around(3_600_000), 86_400_000])
            events.append({'t': t, 'do': 'wall', 'by': d.pick([-1, 1]) * size})
        elif what < .2:
            events.append({'t': t, 'do': 'nap', 'ms': d.pick([100, 1000, long, d.around(10 * look), d.around(3_600_000)])})
        elif what < .4:
            file, (begin, end) = d.pick(['facts', 'facts', 'rows']), d.pick([('hold', 'release'), ('away', 'back')])
            if t >= free[file]:
                events += [{'t': t, 'do': begin, 'file': file}, {'t': t + long, 'do': end, 'file': file}]
                free[file] = t + long + 1
                if d.chance(.3):
                    # The program ends in the middle of it, and begins again without this file.
                    inside = t + d.randint(0, long)
                    events.append({'t': inside, 'do': 'stop', 'again': {**again(inside), 'pause': d.pick([0, 1, 700, long // 4]), 'restore': False}})
        elif what < .5:
            if t >= free['ears']:
                events += [{'t': t, 'do': 'deaf'}, {'t': t + 2 * long, 'do': 'hears'}]
                free['ears'] = t + 2 * long + 1
        elif what < .58:
            if t >= free['facts']:
                events.append({'t': t, 'do': 'copy'})
                copied = True
        elif what < .61:
            events.append({'t': t, 'do': 'notes', 'now': 'old' if copied and d.chance(.5) else 'lost'})
        elif what < .66:
            if t >= free['facts'] and t >= free['rows']:
                events.append({'t': t, 'do': 'forget', 'keep': d.pick([0, 1, look // 1000, d.randint(0, max(1, t // 1000)), 3600])})
        elif what < .82:
            if bad and d.chance(.2):
                # Somebody starts it with wrong settings, and notices it soon.
                events.append({'t': t, 'do': 'stop', 'again': {**again(t), 'settings': d.pick(bad)}})
                t += d.randint(1, 60_000)
                now, last = max(now, t), t
            start = again(t)
            events.append({'t': t, 'do': 'stop', 'again': start})
            if d.chance(.4):
                events.append(soon(t, start))
        else:
            step = d.pick(STEPS if together else STEPS + INSIDE + INSIDE)
            edge = 'end' if step in ('asked', 'told') else 'start' if step == 'sleep' else d.pick(['start', 'end'])
            events.append({'t': t, 'do': 'kill', 'step': step, 'edge': edge, 'skip': d.pick([0, 0, 0, 1, 2, 5]), 'again': again(t)})
    events = [e for e in events if e['t'] < length]
    for file in ('facts', 'rows'):
        away = [e['do'] for e in events if e.get('file') == file]
        if away and away[-1] == 'away':
            events.append({'t': length - 1, 'do': 'back', 'file': file})
    events.sort(key=lambda e: e['t'])
    return events + [{'t': length, 'do': 'end'}]


def make(seed):
    d = Dice(seed)
    settings = [first_setting(d)]
    for _ in range(d.pick([0, 0, 1, 1, 2])):
        settings.append(changed(d, settings[-1]))
    one_meaning(settings)
    if d.chance(.3):
        settings.append({**wrong(d, settings[0]), 'wrong': True})
    pace = min(setting['pace'] for setting in settings)
    looks = int(math.exp(d.uniform(math.log(40), math.log(500 if len(settings) == 1 else 300))))
    length = looks * pace * 1000
    answers = {}
    for setting in settings:
        for one in setting['sources']:
            if one['name'] not in answers:
                answers[one['name']] = life(d, one, setting, length)
    wall = d.randint(1_700_000_000_000, 1_900_000_000_000)
    if d.chance(.3):
        wall = wall - wall % 3_600_000 + d.pick([0, 0, -1, 1, -30_000])
    if d.chance(.1):
        wall = d.pick(JUMPS) * 1000 - d.randint(0, length)
    steady = d.randint(0, 10 ** 9)
    return {
        'settings': settings, 'answers': answers, 'events': troubles(d, settings, length), 'questions': [],
        'start': {'wall': wall, 'steady': steady, 'awake': steady - d.randint(0, steady), 'boot': 'boot-0'},
    }


# --- what is asked afterwards ----------------------------------------------------------------------------------------------------

def questions(seed, knows, plan):
    """About all moments at which something happened, and a little next to them."""
    d, book, asked = Dice(f'questions {seed}'), knows.book, []
    moments = sorted({at for rows in book.rows.values() for at, *_ in rows} | {at for at, *_ in book.clock} | {at for _, at in knows.rows} | {book.covered, book.kept_from})
    pace = plan['settings'][0]['pace']
    all_ = {}
    for setting in plan['settings']:
        if not setting.get('wrong'):
            all_.update((source['name'], source) for source in setting['sources'])
    sources = sorted(all_)

    ahead = max(0, book.covered * 1000 - book.line.go_on(knows.clocks)[0].moment())

    def now():
        """Many ask while the last look still speaks, and some long after. And meanwhile somebody can set the clock, or start the
        computer again."""
        later = d.pick([0, 0, d.randint(0, ahead), d.randint(0, ahead), max(0, ahead + d.pick([-1001, -1000, -1, 0, 1])), d.around(pace * 1000), d.around(86_400_000)])
        end = knows.clocks
        clocks = {'wall': end.wall + later, 'steady': end.steady + later, 'awake': end.awake + later, 'boot': end.boot}
        if d.chance(.15):
            clocks['wall'] += d.pick([-1, 1]) * d.pick([999, 1001, 1499, 1500, 3_600_000, d.around(pace * 1000)])
        if d.chance(.1):
            clocks.update(steady=d.randint(0, 100_000), awake=0, boot='the next one')
            if d.chance(.4):
                # Until somebody sets it right, its clock shows a time before our last sign of life.
                clocks['wall'] = end.wall - d.pick([1, 1000, d.around(pace * 1000), d.around(86_400_000)])
        return clocks

    def moment():
        """Mostly where something happened. And often where the time ends that has come."""
        at = knows.known - d.pick([0, 1, 1, 2, d.randint(1, pace)]) if d.chance(.25) else d.pick(moments) + d.pick([0, 0, -1, 1, d.randint(-2 * pace, 2 * pace)])
        wall = knows.wall(min(max(at, book.first), book.covered - 1)) + (at - min(max(at, book.first), book.covered - 1))
        return wall - wall % 3600 + d.pick([0, 0, -1, 1]) if d.chance(.15) else wall

    def about(thing=.8, value=.8):
        source = d.pick(sources)
        crowd = {name for s, _, name in book.totals if s == source}
        known = sorted(crowd | set(book.under(('source', source), 'thing')))
        found = {'source': source}
        if d.chance(thing):
            newest = sorted(book.answers[source][-1][2]) if source in book.answers else []
            found['thing'] = d.pick(newest) if newest and d.chance(.3) else d.pick(known) if known and d.chance(.9) else d.pick(NAMES)
            if d.chance(value):
                values = [v['name'] for v in all_[source]['values']]
                found['value'] = d.pick(values) if values and d.chance(.95) else d.pick(['used', 'free', 'wait'])
        return found

    def card():
        begin = moment()
        return {**about(), 'from': begin, 'to': d.pick([moment(), begin + d.pick([0, 1, pace, 3600, 7200, d.around(20 * pace), 86_400])])}

    def all_of_it():
        return {**about(), 'from': knows.wall(book.first) - 5, 'to': knows.wall(d.pick([knows.known, book.covered]) - 1) + 7}

    def then():
        return {**about(), 'at': moment()}

    def by_name():
        one = about(1)
        name = one.pop('thing')
        spelled = d.pick([name, name.upper(), name.lower(), name.replace('-', '_'), name.replace(' ', '-'), name.replace('-', '')])
        return {**one, 'name': spelled, 'at': moment()}

    def by_time():
        one = about(1, 1)
        one.pop('thing')
        seconds = d.pick([0, 1, pace, 2 * pace, d.randint(0, 10 * pace)])
        return {**one, 'changed': one['value'], 'seconds': seconds, 'least': d.pick([0, 1, 1, 5, 100]), 'at': moment()}

    for what, question, times in (('card', card, 25), ('card', all_of_it, 2), ('then', then, 25), ('name', by_name, 12), ('near', by_time, 10)):
        for _ in range(times):
            # Each question has its own time, and is about what can be known then.
            clocks = now()
            knows.now(Clocks(**clocks))
            asked.append({'ask': what, **question(), 'now': clocks})
    return asked
