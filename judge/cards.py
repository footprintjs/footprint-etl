"""The answers that must come out, looked up in what the judge knows, moment by moment."""
from bisect import bisect_left, bisect_right
from fractions import Fraction
from laws import Clocks
from messages import text
from tables import plain
from words import KINDS, LINKS, QUIET, WHY, Gap

LEFT_OUT, NOT_USED = ('count', 'left out'), ('count', 'not used')


def minutes(seconds):
    return f'{seconds // 60}:{seconds % 60:02d}'


def as_read(number, decimals):
    """412 with one decimal is 41.2. What other programs would round is a text."""
    sign, digits = '-' if number < 0 else '', str(abs(number)).rjust(decimals + 1, '0')
    whole, part = (digits[:-decimals], digits[-decimals:].rstrip('0')) if decimals else (digits, '')
    if not part:
        return int(sign + whole) if -2 ** 63 <= int(sign + whole) < 2 ** 63 else sign + whole
    shown = f'{sign}{whole}.{part}'
    return float(shown) if len((whole + part).lstrip('0')) <= 15 else shown


def mean(total, seconds, decimals):
    if seconds == 0:
        return None
    places = max(decimals, 3)
    exact = abs(Fraction(total * 10 ** (places - decimals), seconds))
    rounded = int(exact + Fraction(1, 2))
    return as_read(rounded if total > 0 else -rounded, places)


class Knows:
    """Everything that a reader can ask."""

    def __init__(self, world):
        self.book, self.rows, self.clocks = world.book, world.rows, world.clocks()
        self.moments = {series: [at for at, *_ in rows] for series, rows in self.book.rows.items()}
        # Only these count now. What was in others is in the book, if somebody ever looked with them.
        self.today = {source['name']: source for source in world.plan['settings'][world.settings]['sources']}
        self.now(self.clocks)

    def now(self, clocks):
        """Somebody asks while the clocks show this. A look speaks until the next one is due, but whatever has not come yet nobody can
        know."""
        book = self.book
        self.known = min(book.covered, book.line.has_come(clocks))
        # The seconds that the clock on the wall has not shown yet begin here.
        self.to_come = clocks.wall // 1000 + 1
        self.eras = []
        for at, era, shift in book.clock:
            if not self.eras or self.eras[-1][3] != era:
                if at >= self.known:
                    # Somebody stopped the program before its first look in this start of the computer. No time lies in it so far.
                    break
                if self.eras:
                    self.eras[-1][1] = at
                self.eras.append([at, self.known, shift, era])
            # Whatever the clock shows last counts for all of this start.
            self.eras[-1][2] = shift
        # And whoever asks sees the clock last. Unless the computer has begun again: then this clock says nothing about the time before.
        if self.eras[-1][3] == book.line.era and book.line.goes_on_to(clocks):
            self.eras[-1][2] = book.line.go_on(clocks)[0].shift

    # --- time

    def wall(self, at):
        era = next((e for e in reversed(self.eras) if e[0] <= at), self.eras[0])
        return at - era[2]

    def shown(self, at):
        return text(self.wall(at))

    def shown_end(self, at):
        return text(self.wall(at - 1) + 1)

    def period(self, a, b):
        """Where this time of the wall lies on our line, and how much of it nobody can know."""
        b = max(a, b)
        found = []
        for begin, end, shift, _ in self.eras:
            x, y = max(begin, a + shift), min(end, b + shift)
            if x < y:
                if found and found[-1][1] == x:
                    found[-1] = (found[-1][0], y)
                else:
                    found.append((x, y))
        first, last = min(e[0] - e[2] for e in self.eras), max(e[1] - e[2] for e in self.eras)
        last = max(last, a)
        nobody = {'before_the_first_look': len(range(a, min(first, b))), 'after_the_last_look': len(range(last, min(b, self.to_come))), 'not_yet': len(range(max(last, self.to_come), b))}
        return found, nobody, b - a - sum(nobody.values()) - sum(y - x for x, y in found)

    def hour(self, at):
        begin, end = self.book.hour(at)
        return begin, min(end, self.known)

    # --- what holds

    def row(self, series, at):
        """The number of the row that holds at this moment."""
        n = bisect_right(self.moments.get(series, []), at) - 1
        return None if n < 0 else n

    def holds(self, series, at):
        """From our program down: the first thing that is wrong, or the number."""
        for n in range(0, len(series) + 1, 2):
            path = series[:n]
            row = self.row(path, at)
            if row is None:
                return n, None, None
            state = self.book.rows[path][row][1]
            if isinstance(state, Gap):
                return n, row, state
        return len(series), row, state

    def sums(self, series, a, b):
        """Each stretch in which nothing changes, one after the other."""
        cuts = {a, b}
        for n in range(0, len(series) + 1, 2):
            cuts.update(at for at in self.moments.get(series[:n], []) if a < at < b)
        cuts = sorted(cuts)
        good, total, numbers, gaps = 0, 0, [], {}
        for x, y in zip(cuts, cuts[1:]):
            level, row, state = self.holds(series, x)
            if row is not None and not isinstance(state, Gap):
                good, total = good + y - x, total + state * (y - x)
                numbers.append(state)
            else:
                gaps[level, row] = gaps.get((level, row), 0) + y - x
        listed = []
        for (level, row), seconds in gaps.items():
            path = series[:level]
            if row is None:
                until = min(self.moments.get(path, [b])[0], b)
                listed.append((a, level, -1, until, None, seconds, 'nobody_asked', 'our_program', {'kind': 'off_the_list'}))
                continue
            at, gap, together = self.book.rows[path][row]
            later = self.moments[path][row + 1] if row + 1 < len(self.moments[path]) else b
            why, place, _ = KINDS[gap.kind]
            listed.append((max(at, a), level, row, min(later, b), at if at < a else None, seconds, why, place, gap.seen(together)))
        return good, total, numbers, sorted(listed, key=lambda gap: gap[:3])

    # --- cards

    def in_the_book(self, source):
        return ('source', source) in self.book.rows

    def crowd(self, source):
        """Do things come and go there? The book is right about what it has."""
        return ('source', source, *LEFT_OUT) in self.book.rows if self.in_the_book(source) else bool(self.today.get(source, {}).get('keep'))

    def meaning(self, source, thing, value):
        if value is not None:
            return self.book.meaning.get((source, value), ('we never heard of this number', '', 0))
        if thing is not None:
            return '1 means that it was in the answer', '', 0
        return 'how many different things were in the answer', 'things', 0

    def hour_sums(self, source, name, value, hours):
        """there, kept, total, good, none: from each look as long as it spoke in these hours"""
        sums, looks = [0] * 5, self.book.answers.get(source, [])
        for begin, end in hours:
            # The first one that still spoke when this hour began, and all others in it.
            for at, until, came in looks[bisect_right(looks, begin, key=lambda look: look[1]):bisect_left(looks, end, key=lambda look: look[0])]:
                if name in came:
                    kept, numbers = came[name]
                    number, is_added = numbers.get(value), value in numbers
                    seconds = min(until, end) - max(at, begin)
                    for n, part in enumerate((1, kept, number or 0, number is not None, is_added and number is None)):
                        sums[n] += part * seconds
        return sums

    def card(self, source, thing, value, a, b):
        what, unit, decimals = self.meaning(source, thing, value)
        # A card knows only the book. If nobody ever looked there, nobody was left out either.
        crowd = self.in_the_book(source) and self.crowd(source)
        guest = thing is not None and crowd
        pieces, nobody, never = self.period(a, b)
        kept_from, no_longer = self.book.kept_from, 0
        hours = sorted({self.hour(at) for x, y in pieces for at in (x, *(h for h in range(x, y) if self.hour(h)[0] == h))}) if guest else []
        if hours:
            a, b = min(self.wall(h[0]) for h in hours) - nobody['before_the_first_look'], max(self.wall(h[1] - 1) + 1 for h in hours) + nobody['after_the_last_look'] + nobody['not_yet']
            never = b - a - sum(nobody.values()) - sum(y - x for x, y in hours)
            no_longer = sum(y - x for x, y in hours if x < kept_from)
            pieces = [h for h in hours if h[0] >= kept_from]
        else:
            no_longer = sum(min(y, max(x, kept_from)) - x for x, y in pieces)
            pieces = [(max(x, kept_from), y) for x, y in pieces if y > kept_from]
        path = ('source', source) + (() if guest or thing is None else ('thing', thing)) + (() if guest or value is None else ('value', value))
        good = total = 0
        numbers, gaps, without = [], [], {}
        for x, y in pieces:
            g, t, n, listed = self.sums(path, x, y)
            good, total = good + g, total + t
            numbers += n
            gaps += listed
        for gap in gaps:
            without[gap[6]] = without.get(gap[6], 0) + gap[5]
        answer = {'source': source, **({'system': thing} if thing is not None else {}), **({'number': value} if value is not None else {}), 'what': what, 'unit': unit}
        no_row = 0
        if guest:
            there, kept, t, g, none = self.hour_sums(source, thing, value, pieces)
            quiet = {'not_active': good - there}
            if value is None:
                good, total = there, there
            else:
                quiet.update(active_without_a_number=none, not_added_up=there - g - none)
                good, total = g, t
            without.update({word: seconds for word, seconds in quiet.items() if seconds})
            no_row = there - kept
        nobody['no_longer_kept'] = no_longer
        parts = [good, *without.values(), *nobody.values()]
        cannot_know = {word: minutes(seconds) for word, seconds in nobody.items()}
        if never:
            cannot_know['the_clock_never_showed' if never > 0 else 'the_clock_showed_twice'] = minutes(abs(never))
        answer.update({'from': text(a), 'to': text(b)}, **({'only_whole_hours': True} if guest else {}))
        answer.update(minutes_with_a_number=minutes(good), mean=mean(total, good, decimals))
        if not guest:
            answer.update(lowest=as_read(min(numbers), decimals) if numbers else None, highest=as_read(max(numbers), decimals) if numbers else None)
        answer['minutes_without_a_number'] = {why: minutes(seconds) for why, seconds in without.items()}
        if no_row > 0:
            answer['minutes_active_without_a_row'] = minutes(no_row)
        if thing is None:
            for word, count in ((('left_out', LEFT_OUT),) if crowd else ()) + (('not_used', NOT_USED),):
                g = t = 0
                n = []
                for x, y in pieces:
                    one = self.sums(('source', source, *count), x, y)
                    g, t, n = g + one[0], t + one[1], n + one[2]
                answer[word] = {'mean': mean(t, g, 0), 'lowest': min(n, default=None), 'highest': max(n, default=None)}
        answer['minutes_nobody_can_know'] = cannot_know
        answer['adds_up'] = sum(parts) + never == b - a and min(parts) >= 0
        answer['gaps'] = [{'from': self.shown(x), 'until': self.shown_end(y), **({'began': self.shown(began)} if began is not None else {}), 'minutes': minutes(seconds), 'why': why,
                           'means': WHY[why], 'noticed_in': place, 'first_look': seen} for x, _, _, y, began, seconds, why, place, seen in gaps[:20]]
        answer['more_gaps'] = max(0, len(gaps) - 20)
        return answer

    # --- one moment

    def then(self, source, thing, value, wall):
        what, unit, _ = self.meaning(source, thing, value)
        base = {'source': source, **({'system': thing} if thing is not None else {}), **({'number': value} if value is not None else {}), 'at': text(wall), 'what': what, 'unit': unit, 'value': None}
        pieces, nobody, _ = self.period(wall, wall + 1)
        if not pieces:
            return [{**base, **quiet(next((word for word, seconds in nobody.items() if seconds), 'the_clock_never_showed'))}]
        return [{**base, **quiet('no_longer_kept')} if at < self.book.kept_from else self.one(base, source, thing, value, at) for at, _ in pieces]

    def one(self, base, source, thing, value, at):
        _, _, decimals = self.meaning(source, thing, value)
        comes_and_goes = self.crowd(source)
        guest = thing is not None and comes_and_goes
        path = ('source', source) + (() if guest or thing is None else ('thing', thing)) + (() if guest or value is None else ('value', value))
        level, row, state = self.holds(path, at)
        if row is None:
            return {**base, **quiet('nobody_asked_yet')}
        moments = self.moments[path[:level]]
        if isinstance(state, Gap):
            why, place, _ = KINDS[state.kind]
            until = {'until': self.shown_end(moments[row + 1])} if row + 1 < len(moments) else {}
            return {**base, 'why': why, 'means': WHY[why], 'noticed_in': place, 'from': self.shown(moments[row]), **until, 'seen': state.seen(self.book.rows[path[:level]][row][2])}
        left_out, not_used = [self.holds(('source', source, *count), at)[2] if thing is None or guest else None for count in (LEFT_OUT, NOT_USED)]
        if not guest:
            counts = {'left_out': left_out, 'not_used': not_used} if comes_and_goes else {'not_used': not_used}
            return {**base, 'value': as_read(state, decimals), 'came': self.shown(moments[row]), **(counts if thing is None else {})}
        there, kept, *_ = self.hour_sums(source, thing, None, [self.hour(at)])
        begins = max((begin for name, begin in self.rows if name == source and begin <= at), default=None)
        look = self.rows[source, begins] if begins is not None and at < self.rows[source, begins][0] else None
        if look is None and kept > 0:
            return {**base, **quiet('rows_not_there')}
        # Nobody knows the end of a look that still speaks.
        time = {'from': self.shown(begins), **({'until': self.shown_end(look[0])} if look[0] <= self.known else {})} if look else {}
        numbers = look[6].get(thing) if look else None
        if numbers is None:
            left, unread = left_out > 0 and there > kept, not_used > 0
            word = 'not_active' + '_or_left_out' * left + '_or_unreadable' * unread
            seen = {'came': state, 'left_out': left_out, 'not_used': not_used, 'active_s_in_this_hour': there, 'with_a_row_s_in_this_hour': kept}
            return {**base, **quiet(word), **time, 'seen': seen}
        if value is None:
            return {**base, 'value': 1, 'came': time['from']}
        number = dict(zip(look[5], numbers)).get(value)
        if number is None:
            return {**base, **quiet('nobody_asked_yet')}
        if isinstance(number, str):
            why, place, _ = KINDS[number]
            return {**base, 'why': why, 'means': WHY[why], 'noticed_in': place, **time, 'seen': {'kind': number}}
        return {**base, 'value': as_read(number, decimals), 'came': time['from']}

    # --- connections

    def by_name(self, source, name, value, wall):
        """All names that this source ever had decide who can be meant, and then the question is whether this one was there."""
        moments = [at for at, _ in self.period(wall, wall + 1)[0]]
        if self.crowd(source):
            known = {n for s, _, n in self.book.totals if s == source}
        else:
            known = set(self.today.get(source, {}).get('listed') or []) | (set(self.book.under(('source', source), 'thing')) if self.in_the_book(source) else set())
        fits = [name] if name in known else sorted(n for n in known if plain(n) == plain(name))
        if len(fits) > 1:
            link = 'name_fits_several'
        elif not self.crowd(source):
            link = 'same_name' if fits else 'name_not_known_there'
        elif fits and any((source, self.hour(at)[0], fits[0]) in self.book.totals for at in moments):
            link = 'same_name'
        else:
            looked = any(at >= self.book.kept_from and not isinstance(self.holds(('source', source), at)[2], (Gap, type(None))) for at in moments)
            link, fits = 'name_not_there_then' if looked else 'unknown_time', fits or [name]
        systems = [{'system': n, **({'then': self.then(source, n, value, wall)} if link != 'name_fits_several' else {})} for n in fits[:20]]
        return {'answer': link, 'means': LINKS[link], 'sure': link == 'same_name', **({'systems': systems} if systems else {}), **({'more_systems': len(fits) - 20} if len(fits) > 20 else {})}

    def numbers(self, series, a, b):
        """From a until b, b included: each moment at which something can change, and what could be seen from then on."""
        cuts = {a, *(at for n in range(0, len(series) + 1, 2) for at in self.moments.get(series[:n], []) if a < at <= b)}
        cuts.update(at for at in (self.book.kept_from, self.book.covered) if a < at <= b)
        found = []
        for at in sorted(cuts):
            level, row, state = self.holds(series, at) if self.book.kept_from <= at < self.book.covered else (0, None, None)
            found.append((at, None if row is None or isinstance(state, Gap) else state))
        return found

    def by_time(self, source, changed, seconds, least, value, wall):
        def answer(link, more):
            return {'answer': link, 'means': LINKS[link], 'sure': False, **more}
        if self.crowd(source):
            return answer('changes_not_kept', {})
        covered, pieces = self.book.covered, self.period(wall, wall + 1)[0]
        if len(pieces) != 1 or pieces[0][0] < self.book.kept_from:
            return answer('unknown_time', {'can_still_change': True} if wall >= self.wall(self.known) else {})
        moment, changes, without = pieces[0][0], [], 0
        _, _, decimals = self.book.meaning.get((source, changed), ('', '', 0))
        for thing in sorted(self.book.under(('source', source), 'thing')) if ('source', source) in self.book.rows else []:
            # A change needs a number in the second before it. So that second counts, too.
            first = moment - seconds - 1
            told = [(at, number) for at, number in self.numbers(('source', source, 'thing', thing, 'value', changed), first, moment + seconds) if at < covered]
            without += any(number is None for _, number in told)
            for (_, old), (at, new) in zip(told, told[1:]):
                if old is not None and new is not None and new != old and abs(new - old) >= least:
                    changes.append((abs(at - moment), thing, at, old, new))
        best = min((away for away, *_ in changes), default=None)
        closest = [c for c in changes if c[0] == best]
        link = 'too_far_in_time' if not closest else 'near_in_time' if len(closest) == 1 else 'several_near_in_time'
        systems = [{'system': thing, 'seconds_away': away, 'changed': {'at': self.shown(at), 'from': as_read(old, decimals), 'to': as_read(new, decimals)},
                    'then': self.then(source, thing, value, wall)} for away, thing, at, old, new in closest[:20]]
        # The next look can begin right where the last one ends. What it finds there may be just as close, or closer.
        open_ = covered - moment <= (seconds if best is None else best)
        return answer(link, {**({'systems': systems} if systems else {}), **({'more_systems': len(closest) - 20} if len(closest) > 20 else {}), 'systems_without_numbers_then': without,
                             **({'can_still_change': True} if open_ else {})})

    def answer(self, q):
        self.now(Clocks(**q['now']))
        if not self.in_the_book(q['source']) and q['source'] not in self.today:
            return 'nobody ever heard of it'
        if q['ask'] == 'card':
            return self.card(q['source'], q.get('thing'), q.get('value'), q['from'], q['to'])
        if q['ask'] == 'then':
            return self.then(q['source'], q.get('thing'), q.get('value'), q['at'])
        if q['ask'] == 'name':
            return self.by_name(q['source'], q['name'], q.get('value'), q['at'])
        return self.by_time(q['source'], q['changed'], q['seconds'], q['least'], q.get('value'), q['at'])


def quiet(word):
    return {'why': word, 'means': QUIET[word], 'seen': {}}
