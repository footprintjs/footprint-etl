"""What the judge knows about transforms: how it invents some, and what has to come of them. Written from the rules 45 to 49 of the
design, not from the library.

A line of an answer is {'n': name, 't': how far its time is from now, 's': series, 'w': its own word, 'v': values}.
"""
from fractions import Fraction

# A value that a transform of ours took away, or should have made.
OURS = '!ours'
LARGEST = 2 ** 63
FACTORS = ['1', '1', '-1', '10', '0.1', '0.001', '1e-9', '2.5', '1000', '0', '-0.05']
ENDS = [('limit', None), ('failed', 7), ('failed', None), ('crash', None), ('not_started', 2), ('too_long', 100), ('unreadable', 3)]


# --- invented ones ---------------------------------------------------------------------------------------------------------------

def invent(d, one, names):
    """Transforms for this source, or none."""
    count = len(one['values'])
    if not d.chance(.4):
        return None
    extra = [d.pick([0, 0, 1, 9]) for _ in range(d.randint(0 if count else 1, 4 - count))]
    places = count + len(extra)
    made = [n for n in range(count) if d.chance(.3)]
    steps, open_ = [], set(made)
    for _ in range(d.pick([1, 1, 2, 3])):
        what = d.pick(['compute', 'compute', 'drop', 'lose', 'spoil', 'no_time', 'shift', 'first', 'total', 'says', 'breaks', 'merge', 'twice', 'rename', 'answers'])
        step = {'do': what}
        if what == 'compute':
            known = [n for n in range(places) if n not in open_]
            if not known:
                continue
            step['all'] = [[into, [[n, d.pick(FACTORS)] for n in d.some(known, 1)]] for into in d.sample(range(places), d.randint(1, min(2, places)))]
            open_ -= {into for into, _ in step['all']}
        else:
            open_ = set()
            step['names'] = d.some(names)
            step['place'] = d.randrange(places)
            if what == 'shift':
                step['ms'] = d.pick([-5000, -70_000, 1, 5000, 40_000])
            if what == 'total':
                step.update(name=d.pick(['all', names[0]]), new_names=d.chance(.8), first_time=d.chance(.3))
            if what == 'merge':
                step['time'] = d.chance(.6)
            if what == 'rename':
                step['new_names'] = d.chance(.7)
            if what == 'says':
                step['word'] = d.pick(['said_refused', 'said_busy'])
            if what == 'breaks':
                step['every'], (step['how'], step['number']) = d.randint(1, 5), d.pick(ENDS)
        steps.append(step)
    if not steps or open_:
        # Nobody makes these, and with that the program would not even start.
        return None
    return {'extra': extra, 'made': made, 'steps': steps}


# --- what they do ----------------------------------------------------------------------------------------------------------------

def is_number(field):
    return isinstance(field, int) and not isinstance(field, bool)


def rounded(number):
    """Half a step goes away from zero."""
    whole, rest = divmod(abs(number), 1)
    whole += rest >= Fraction(1, 2)
    return int(whole if number >= 0 else -whole)


def fits(number):
    return -LARGEST <= number < LARGEST


def made_of(line, into, parts, decimals):
    """Rule 46: the first one that is missing is the reason."""
    total = Fraction(0)
    for n, factor in parts:
        if not is_number(line['v'][n]):
            return line['v'][n]
        total += Fraction(line['v'][n], 10 ** decimals[n]) * Fraction(factor)
    number = rounded(total * 10 ** decimals[into])
    return number if fits(number) else OURS


def compute(step, lines, decimals):
    done = []
    for line in lines:
        v = list(line['v'])
        for into, parts in step['all']:
            v[into] = made_of(line, into, parts, decimals)
        done.append({**line, 'v': v})
    return done


def total(step, lines, places):
    v = []
    for n in range(places):
        fields = [line['v'][n] for line in lines]
        numbers = [field for field in fields if is_number(field)]
        if numbers:
            v.append(sum(numbers) if fits(sum(numbers)) else 'x')
        else:
            v.append('x' if 'x' in fields else None)
    time = {'t': lines[0]['t']} if lines and step['first_time'] and lines[0].get('t') is not None else {}
    return [{'n': step['name'], **time, 'v': v}] if numbers_or_lines(lines) else []


def numbers_or_lines(lines):
    """Whoever says why it has nothing is not added up. When nobody else is there, nothing comes out."""
    return any(not line.get('w') for line in lines)


def own(step, lines, places):
    """What the app's own code gives back, before anybody looks at it."""
    what, names, place = step['do'], step['names'], step['place']
    if what == 'drop':
        return [line for line in lines if line['n'] not in names]
    if what in ('lose', 'spoil'):
        field = None if what == 'lose' else 'x'
        return [{**line, 'v': [field if n == place and line['n'] in names else f for n, f in enumerate(line['v'])]} for line in lines]
    if what == 'no_time':
        return [{key: field for key, field in line.items() if key != 't'} if line['n'] in names else line for line in lines]
    if what == 'shift':
        return [{**line, 't': line['t'] + step['ms']} if line['n'] in names and isinstance(line.get('t'), int) else line for line in lines]
    if what == 'first':
        seen = set()
        return [line for line in lines if not (line['n'] in seen or seen.add(line['n']))]
    if what == 'total':
        return total(step, [line for line in lines if not line.get('w')], places)
    if what == 'says':
        return [{**line, 'w': step['word'], 'v': [None] * places} if line['n'] in names else line for line in lines]
    if what == 'merge':
        done, seen = [], set()
        for line in lines:
            if line.get('w') or line['n'] not in names:
                done.append(line)
            elif line['n'] not in seen:
                seen.add(line['n'])
                mine = [l for l in lines if l['n'] == line['n'] and not l.get('w')]
                times = [l['t'] for l in mine if isinstance(l.get('t'), int)]
                v = [([f for f in fields if f is not None] or [None])[-1] for fields in zip(*(l['v'] for l in mine))]
                done.append({'n': line['n'], **({'t': max(times)} if times and step['time'] else {}), 'v': v})
        return done
    if what == 'twice':
        copy = [{**line, 'v': [7 if n == place else f for n, f in enumerate(line['v'])]} for line in lines if line['n'] in names and not line.get('w')]
        return lines + copy
    if what == 'rename':
        return [{**line, 'n': 'new ' + line['n']} if line['n'] in names else line for line in lines]
    if what == 'answers':
        return [{**{key: field for key, field in line.items() if key != 'w'}, 'v': [1] * places} if line['n'] in names and line.get('w') else line for line in lines]
    return lines


# --- what may be said afterwards -------------------------------------------------------------------------------------------------

class Rules:
    """What the rules need to know about a source: its limits, and what would be said about a value of these lines."""

    def __init__(self, source, verdict):
        self.ahead, self.source, self.verdict = source['ahead'], source, verdict

    def goodness(self, time):
        """No time is from now, and nothing is newer. Not come yet is worse than any that has come, and unreadable is worst."""
        if time is None:
            return 3, 0
        if time == 'bad':
            return 0, 0
        return (1, -time) if time > self.ahead else (2, time)

    def best(self, lines):
        return max((line.get('t') for line in lines), key=self.goodness)

    def worst(self, lines):
        return min((line.get('t') for line in lines), key=self.goodness)

    def says(self, lines, n):
        """The number, or the kind of trouble, that these lines alone would give for value n."""
        said = self.verdict(lines, n, self.source)
        return said if is_number(said) else said.kind

    def disagree(self, lines, places):
        return len(lines) > 1 and any(self.says(lines, n) == 'different' for n in range(places))


def with_time(line, time):
    line = {key: field for key, field in line.items() if key != 't'}
    return line if time is None else {**line, 't': time}


def split(line, mine, rules):
    """Each number keeps the best time that its source had for it. So an older one gets a line of its own."""
    v, apart = list(line['v']), {}
    for n, field in enumerate(v):
        known = [l for l in mine if l['v'][n] is not None]
        if field is None or not known:
            continue
        time = rules.best(known)
        if rules.goodness(line.get('t')) > rules.goodness(time):
            apart.setdefault(time, [None] * len(v))[n] = field
            v[n] = None
    return [{**line, 'v': v}] + [with_time({**line, 'v': values}, time) for time, values in apart.items()]


def came_so(line, mine):
    """Is it still one of the lines that came without a time? Numbers may be new only where nobody has said anything."""
    def same(one, other):
        # No number is no number, whosever fault it is.
        return one == other or {one, other} == {'x', OURS}
    return any(l.get('t') is None and l.get('s') == line.get('s')
               and all(same(line['v'][n], l['v'][n]) or all(one['v'][n] is None for one in mine) for n in range(len(l['v']))) for l in mine)


def judged(given, after, new_names, places, rules):
    """The lines that count, and what went in and is needed to say who took something away: {'lost': True}. Times, names and words
    belong to the source."""
    words = [line for line in given if line.get('w')]
    before = [line for line in given if not line.get('w')]
    by_name = {}
    for line in before:
        by_name.setdefault(line['n'], []).append(line)
    only_a_word = {line['n'] for line in words} - set(by_name)
    came_out, strangers = {}, []
    for line in after:
        if line.get('w') or line['n'] in only_a_word:
            continue
        mine = by_name.get(line['n'])
        if not mine and not new_names:
            strangers.append({'n': line['n'], 'w': 'transform_new_name', 'v': [None] * places})
            continue
        time, possible = line.get('t'), mine or before
        # Nobody knows which lines a new name was made of. So it has a time of its own only when it says which one.
        if time not in [l.get('t') for l in possible] or time is None and not (mine and came_so(line, mine)):
            time = rules.worst(possible)
        line = with_time(line, time)
        came_out.setdefault(line['n'], []).extend(split(line, mine, rules) if mine else [line])
    result = []
    for name, lines in came_out.items():
        mine = by_name.get(name)
        had_less = mine and is_more(has(mine, rules), has(lines, rules))
        lines = [{**line, 'v': list(line['v'])} for line in lines]
        for n in range(places):
            if mine:
                # Also when what nobody could read did not agree with another line: there was no number either way.
                unreadable, number = rules.says(mine, n) in ('no_number', 'different') and any(l['v'][n] == 'x' for l in mine), False
            else:
                had = [l['v'][n] for l in before]
                unreadable, number = 'x' in had, any(is_number(f) or f == OURS for f in had)
            silent = all(l['v'][n] is None for l in lines)
            for line in lines:
                if line['v'][n] == 'x' and not unreadable or silent and number:
                    line['v'][n] = OURS
        spoiled = [n for n in range(places) if len(lines) > 1 and rules.says(lines, n) == 'different']
        if spoiled and not (rules.disagree(mine, places) if mine else any(rules.disagree(one, places) for one in by_name.values())):
            for line in lines:
                line['v'] = [OURS if n in spoiled and field is not None else field for n, field in enumerate(line['v'])]
        result += lines
        if had_less:
            result += [{**line, 'lost': True} for line in mine]
    if not new_names:
        result += [{**line, 'lost': True} for name, lines in by_name.items() if name not in came_out for line in lines]
    return result + strangers + words, bool(came_out or strangers)


def once(lines, aside, places):
    """Each line of the source is lost only once, the first time. Later losses only tell of numbers that came in between."""
    earlier = {line['n'] for line in aside if line.get('lost')}
    again = {name: [line for line in lines if line.get('lost') and line['n'] == name] for name in earlier}
    known = []
    for line in aside:
        if line.get('lost'):
            v = [next((f for f in [field, *(l['v'][n] for l in again[line['n']])] if f is not None), None) for n, field in enumerate(line['v'])]
            line = {**line, 'v': v}
        known.append(line)
    return [line for line in lines if not (line.get('lost') and line['n'] in earlier)] + known


def is_more(before, after):
    return any(after.get(what, 'nothing') != time for what, time in before.items())


def has(lines, rules):
    """The best time of these lines, and that of each value they speak of."""
    times = {'it': rules.best(lines)}
    for n in range(len(lines[0]['v'])):
        says = [line for line in lines if line['v'][n] is not None]
        if says:
            times[n] = rules.best(says)
    return times


def change(changes, lines, source, verdict):
    """All transforms of one answer. Lines and whether they have new names, or the kind, the code and the facts of what broke."""
    rules = Rules(source, verdict)
    decimals = [v['decimals'] for v in source['values']] + changes['extra']
    places, new_names = len(decimals), False
    lines = [{**line, 'v': [None if n in changes['made'] else field for n, field in enumerate(line['v'][:places])]} for line in lines]
    for number, step in enumerate(changes['steps'], 1):
        def is_aside(line):
            return not line['n'] or line.get('lost') or line.get('w') == 'transform_new_name'
        aside, before = [line for line in lines if is_aside(line)], [line for line in lines if not is_aside(line)]
        if all(line.get('w') for line in before):
            new_names = new_names or any(line['n'] for line in lines) and step.get('new_names', False)
            continue
        if step['do'] == 'compute':
            lines = compute(step, before, decimals) + aside
            continue
        if step['do'] == 'breaks' and len(before) % step['every'] == 0:
            how, n = step['how'], step['number']
            facts = {'most_bytes': n} if how == 'too_long' else {'at_line': n} if how == 'unreadable' else {}
            kind = {'crash': 'failed', 'too_long': 'unreadable'}.get(how, how)
            return None, (f'transform_{kind}', ('code', n) if how in ('failed', 'not_started') and n is not None else None, {'transform': number, **facts})
        after, is_new = own(step, before, places), step.get('new_names', False)
        lines, came = judged(before, after, is_new, places, rules)
        if is_new and not came:
            return None, ('transform_gave_none', None, {'transform': number})
        lines, new_names = once(lines, aside, places), new_names or is_new
        # Only after the last one of the app is it clear that nobody makes it. `compute` says itself what it lacks.
        if all(later['do'] == 'compute' for later in changes['steps'][number:]):
            lines = nobody_made(lines, changes['made'])
    return lines, new_names


def nobody_made(lines, made):
    """What no line of a name has, although a transform should have made it, is missing because of us."""
    def counts(line):
        return line['n'] and not line.get('w') and not line.get('lost')
    has_it = {(line['n'], n) for line in lines if counts(line) for n in made if line['v'][n] is not None}
    return [{**line, 'v': [OURS if n in made and (line['n'], n) not in has_it else f for n, f in enumerate(line['v'])]} if counts(line) else line for line in lines]
