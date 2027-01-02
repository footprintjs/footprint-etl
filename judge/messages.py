"""The messages, word by word, and how a moment and a trouble are written down."""
import json
from datetime import datetime
from functools import lru_cache
from words import CALM, KINDS


@lru_cache(100_000)
def text(wall):
    return datetime.fromtimestamp(wall).astimezone().isoformat()


def trouble_json(gap):
    return {'kind': gap.kind, **({'detail': {gap.detail[0]: gap.detail[1]}} if gap.detail else {})}


def in_one_line(names_):
    """A name in which one of our own signs stands is put in quotes. Otherwise somebody could take it for two."""
    return ' / '.join(json.dumps(name, ensure_ascii=False) if set(name) & set('/;()"') else name for name in names_)


def names(all_, how):
    more = f'; and {len(all_) - 20} more' if len(all_) > 20 else ''
    return '; '.join(how(in_one_line(o.who), o) for o in all_[:20]) + more


def short(all_):
    """The same trouble always has the same name: whom it is about, since when, and whether nobody asks for it any more."""
    whom, sum_ = sorted(['\x1f'.join(o.who), o.wall, o.trouble[0] == 'off_the_list'] for o in all_), 0xcbf29ce484222325
    for byte in json.dumps(whom, ensure_ascii=False, separators=(',', ':')).encode():
        sum_ = (sum_ ^ byte) * 0x100000001b3 % 2 ** 64
    return f'{sum_:016x}'


def about(o):
    return {'who': in_one_line(o.who), **dict(zip(('source', 'system', 'number'), o.who)), 'since': text(o.wall), 'kind': o.trouble[0]}


def message(area, what, all_, m, words):
    who = [about(o) for o in all_[:20] if o.who]
    return f'{area}_{what}:{short(all_)}', m.wall, words, who, max(0, len(all_) - 20)


def it_begins(area, all_, m):
    since, says = text(all_[0].wall), KINDS[all_[0].trouble[0]][2]
    who = names(all_, lambda who, o: f'{who} ({KINDS[o.trouble[0]][2]}, since {text(o.wall)})')
    return message(area, 'begins', all_, m, {
        'numbers': f'No numbers from {who}.',
        'rows': f'The rows cannot be kept from {who}. Without them there is no number from there.',
        'database': f'Nothing can be saved since {since}: {says}. We go on looking.',
        'program': f'Our own program does not work as it should since {since}: {says}.',
    }[area])


def it_is_over(area, all_, still, m):
    since = text(all_[0].wall)
    if area == 'database':
        return message(area, 'over', all_, m, f'Everything is saved again. Nothing could be saved since {since}.')
    if area == 'program':
        return message(area, 'over', all_, m, f'Our own program works again. It did not since {since}.')
    again, off, not_yet = {
        'numbers': ('Numbers again from', 'Nobody asks any more for', 'Still without numbers:'),
        'rows': ('The rows are kept again from', 'Nobody wants rows any more from', 'They are still not kept from'),
    }[area]
    def since_then(who, o):
        return f'{who} (none since {text(o.wall)})'
    parts = [(again, names([o for o in all_ if o.trouble[0] not in {'off_the_list', *CALM}], since_then)),
             (off, names([o for o in all_ if o.trouble[0] == 'off_the_list'], since_then)),
             ('Nobody waits any more for', names([o for o in all_ if o.trouble[0] in CALM], lambda who, o: f'{who} ({KINDS[o.trouble[0]][2]}, none since {text(o.wall)})')),
             (not_yet, names(still, lambda who, o: who))]
    return message(area, 'over', all_, m, ' '.join(f'{says} {who}.' for says, who in parts if who))
