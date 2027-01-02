"""The judge's own list of the reasons. Written from the plan, not read from the library."""
NO_ANSWER, IN_ANSWER, PROGRAM = 'the_call', 'the_answer', 'our_program'
# What was noticed: the reason, where it was noticed, and how it is said.
KINDS = {
    'limit': ('no_answer', NO_ANSWER, 'our time limit ended the call'),
    'still_hanging': ('no_answer', NO_ANSWER, 'an earlier call was still hanging, so no new one was started'),
    'said_no_answer': ('no_answer', NO_ANSWER, 'the source said that it got no answer in time'),
    'said_no_connection': ('no_connection', NO_ANSWER, 'the source said that there was no connection'),
    'said_refused': ('refused', NO_ANSWER, 'the source said that it was refused'),
    'said_busy': ('busy', NO_ANSWER, 'the source said that the other side was too busy'),
    'said_error': ('error_answer', NO_ANSWER, 'the source said that the other side answered with an error'),
    'script_failed': ('unknown', NO_ANSWER, 'the source failed and did not say why'),
    'too_long': ('unreadable', IN_ANSWER, 'the answer was longer than allowed'),
    'nothing_yet': ('nothing_yet', NO_ANSWER, 'no new whole round of it has come so far'),
    'never_came': ('nothing_yet', NO_ANSWER, 'it has never come, and the door was open for long enough'),
    'no_answer_yet': ('no_answer', NO_ANSWER, 'the database has not answered so far'),
    'packed': ('unreadable', IN_ANSWER, 'it was packed, and we do not unpack it'),
    'no_text': ('unreadable', IN_ANSWER, 'the answer was no text'),
    'no_lines': ('empty', IN_ANSWER, 'there was no line of ours in it'),
    'not_there': ('not_in_answer', IN_ANSWER, 'no line was about it'),
    'no_value': ('not_in_answer', IN_ANSWER, 'a line was about it, but without this number'),
    'never_had': ('nothing_yet', IN_ANSWER, 'a line was about it, and it has never had this number so far'),
    'no_number': ('unreadable', IN_ANSWER, 'what stood there was no number'),
    'no_time': ('unreadable', IN_ANSWER, 'it carried no time that can be read'),
    'different': ('two_answers', IN_ANSWER, 'two of its lines did not agree'),
    'old': ('too_old', IN_ANSWER, 'its time was longer ago than allowed'),
    'ahead_of_us': ('ahead', IN_ANSWER, 'its time was further ahead of our clock than allowed'),
    'step': ('our_error', PROGRAM, 'a step of ours broke'),
    'not_started': ('our_error', PROGRAM, 'the script could not be started'),
    'cut_off': ('cut_off', PROGRAM, 'the look had begun and never ended'),
    'silent': ('no_sign_of_life', PROGRAM, 'the program ended without a goodbye, or the computer was off'),
    'stopped': ('nobody_asked', PROGRAM, 'somebody stopped the program'),
    'late': ('nobody_asked', PROGRAM, 'the look before took too long, or the computer slept'),
    'door_closed': ('our_error', PROGRAM, 'our door was closed for a part of the time, so nothing could come then'),
    'door_ended': ('our_error', PROGRAM, 'our door broke in the middle of it, so nobody knows whether the database took it'),
    'not_sent_on': ('our_error', PROGRAM, 'we could not send it on'),
    'not_noted': ('our_error', PROGRAM, 'we could not write down what came'),
    'not_kept': ('our_error', PROGRAM, 'more came at once than we keep of it'),
    'off_the_list': ('nobody_asked', PROGRAM, 'it was not on the list'),
    'disk': ('not_saved', PROGRAM, 'the place of the database was in trouble'),
    'lost': ('not_saved', PROGRAM, 'it was saved once, but the database has lost it'),
    'several': ('unknown', PROGRAM, 'too many different troubles to keep each of them'),
    'transform_left_out': ('our_transform', PROGRAM, 'it was in the answer, and our transform gave back no line of it that counts'),
    'transform_new_name': ('our_transform', PROGRAM, 'our transform made up this name, and the settings do not say that it may'),
    'transform_gave_none': ('our_transform', PROGRAM, 'our transform gave no number for it that counts'),
    'transform_not_started': ('our_transform', PROGRAM, 'our transform could not be started'),
    'transform_failed': ('our_transform', PROGRAM, 'our transform broke'),
    'transform_limit': ('our_transform', PROGRAM, 'our time limit ended our transform'),
    'transform_unreadable': ('our_transform', PROGRAM, 'what our transform gave back could not be read'),
}
WHY = {
    'no_answer': 'it did not answer in time',
    'no_connection': 'there was no connection to it',
    'refused': 'it refused us',
    'busy': 'it was too busy to answer',
    'error_answer': 'it answered with an error',
    'empty': 'the answer had nothing for us in it',
    'not_in_answer': 'it was not in the answer',
    'unreadable': 'something came, but it could not be read',
    'two_answers': 'there were two different numbers for it',
    'too_old': 'the number was too old',
    'ahead': 'the number carried a time that has not come yet',
    'our_error': 'something of our own did not work',
    'our_transform': 'our own transform gave nothing for it',
    'cut_off': 'our program ended in the middle of this look',
    'no_sign_of_life': 'our program gave no sign of life',
    'not_saved': 'the database did not take it',
    'nothing_yet': 'it has not come so far',
    'nobody_asked': 'nobody asked at that time',
    'unknown': 'we do not know why',
}
# There is no number, and nobody has to do anything about it. The others with this meaning are only about the door.
CALM = {'never_had'}
PLACES = {NO_ANSWER: 'while asking', IN_ANSWER: 'in the answer', PROGRAM: 'in our own program'}
# No number, although nothing went wrong.
QUIET = {
    'not_active': 'the answer was complete and it was not in it, so it was not active',
    'not_active_or_left_out': 'it was not active, or it was one of those that got no row of their own',
    'not_active_or_unreadable': 'it was not active, or its line was one of those that could not be used',
    'not_active_or_left_out_or_unreadable': 'it was not active, or it got no row of its own, or its line could not be used',
    'active_without_a_number': 'it was active, but this number was missing or could not be used',
    'not_added_up': 'it was active, but the settings do not say that this number is added up',
    'rows_not_there': 'somebody asked then, but the rows of that look are not there',
    'nobody_asked_yet': 'nobody had asked for it yet at that time',
    'before_the_first_look': 'our program did not look yet at that time',
    'after_the_last_look': 'that time has come, but our program has not looked since then, or has not saved it yet',
    'not_yet': 'that time has not come yet',
    'no_longer_kept': 'the rows from that time are deleted',
    'the_clock_never_showed': 'the clock jumped over this moment',
    'the_clock_showed_twice': 'the clock was set back and showed this time twice, so both count',
}
LINKS = {
    'same_name': 'exactly one there has this name, maybe written in another way',
    'name_not_known_there': 'nobody there has this name',
    'name_not_there_then': 'things come and go there, and nobody with this name was there in that hour',
    'name_fits_several': 'several there have this name, so nobody can know which one is meant',
    'near_in_time': 'there is no name, and this changed closest in time, so it is only a maybe',
    'several_near_in_time': 'there is no name, and several changed equally close in time',
    'too_far_in_time': 'there is no name, and nothing changed close enough in time',
    'changes_not_kept': 'things come and go there, and nobody writes down when their numbers change, so only a name can connect them',
    'unknown_time': 'nobody knows what was at this moment',
}
# These may go well when they are tried again right away.
AGAIN = {'limit', 'said_no_answer', 'said_no_connection', 'said_error', 'script_failed'}


class Gap:
    """No number, and what was seen instead."""
    __slots__ = ('kind', 'detail', 'facts')

    def __init__(self, kind, detail=None, **facts):
        self.kind, self.detail, self.facts = kind, detail, facts

    @property
    def trouble(self):
        return self.kind, self.detail

    def seen(self, together=1):
        seen = dict(self.facts, kind=self.kind)
        if self.detail:
            seen[self.detail[0]] = self.detail[1]
        if together > 1:
            seen['together'] = together
        return seen

    def __repr__(self):
        return f'<{self.kind} {self.detail or ""} {self.facts}>'


def not_explained(legend, answers):
    """What stands in the answers and not in the legend. An LLM would have to guess what it means."""
    lists = {'why': WHY, 'kind': {word: says for word, (*_, says) in KINDS.items()}, 'noticed_in': PLACES, 'no_number_although_nothing_went_wrong': QUIET, 'connection': LINKS}
    for name, ours in lists.items():
        theirs = {word: about['says'] if isinstance(about, dict) else about for word, about in legend[name].items()}
        if ours != theirs:
            yield name, ours, theirs
    known = {word for name, words in legend.items() if isinstance(words, dict) and name != 'fields' for word in words}
    known.update(field for fields in legend['fields'].values() for field in fields)
    todo = list(answers)
    while todo:
        thing = todo.pop()
        if isinstance(thing, dict):
            for name in thing.keys() - known:
                yield name, 'explained', 'not explained'
                known.add(name)
        todo += thing.values() if isinstance(thing, dict) else thing if isinstance(thing, list) else ()


def same(a, b):
    """Two states are the same as long as the number or the trouble is."""
    if isinstance(a, Gap) and isinstance(b, Gap):
        return a.trouble == b.trouble
    return not isinstance(a, Gap) and not isinstance(b, Gap) and a is not None and b is not None and a == b
