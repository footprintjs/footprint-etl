"""Does it still look, and what is wrong right now? Whoever asks that has only the little notebook, as it lies on the disk, and sees
whether a program has it right now."""
from messages import about, text
from words import CALM


def health(notes, now, runs):
    line, open_ = notes.line, [o for o in notes.open if not o.hidden and o.trouble[0] not in CALM]
    same = line is not None and line.goes_on_to(now)
    # Within one start of the computer nobody can set the steady clock. Without it only the wall can tell.
    passed = None if line is None else now.steady - line.clocks.steady if same else now.wall - line.clocks.wall
    # Three looks long nobody worries. And whoever waits for the end of a longer look has nothing to do before that.
    waits = same and notes.end is not None and line.moment() + passed < notes.end * 1000
    ago = None if passed is None else passed // 1000
    # Somebody may have set the wall since then, and whoever asks sees that.
    behind = None if line is None else line.go_on(now)[0].shift if same else line.shift
    return {
        'looks': runs and not notes.goodbye and same and (ago <= 3 * notes.pace or waits),
        'runs': runs,
        'stopped_by_somebody': notes.goodbye,
        'last_sign_s_ago': None if ago is None or ago < 0 else ago,
        # What the last look has told ahead of its time is not saved before it has come.
        'saved_until': None if line is None or notes.saved is None else text(min(notes.saved, line.has_come(now)) - behind),
        'messages_waiting': len(notes.out),
        'troubles': len(open_),
        'the_first_of_them': [{'about': o.area, **(about(o) if o.who else {'since': text(o.wall), 'kind': o.trouble[0]})} for o in open_[:20]],
    }
