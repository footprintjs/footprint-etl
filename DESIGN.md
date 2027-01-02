# The design: the facts are made while we collect, in Rust

30 December 2026, written before the code. It repairs each finding of our earlier tries where it begins. Invented data only, and no AI.

## Question, baseline, success

**Question.** Can one loop in Rust, built from flowcharts and running day and night, write down for every moment a number or the
reason why there is none, so that a small card answers an LLM's question without going through the data again?

**Baseline.** Two JavaScript tries of the same day. They are not in this repo. Speed is measured with both on one Mac, in turns.

**Success, all of it:**
1. Each finding below has a check that fails without its repair.
2. A judge in another language (Python) knows what was planted. It works out the whole tables, cards and messages by itself and
   compares **everything, exactly**. 200 invented days that no earlier run has seen: not one difference.
3. All mistakes that stayed unnoticed so far (17 and one more), and those planted before as far as they fit, are planted here again.
   All get noticed.
4. A quiet look at 3 sources costs less than 1 ms of work (JavaScript: 1.5 to 3.2 ms), the recorder less than 0.1 ms (0.3 ms), a
   crowded look with thousands of clients less than 30 ms. The memory does not grow over 100,000 looks.
5. The work for a card does not grow with the time it covers: 30 days read at most twice as many rows as one hour with the same gaps.
6. A fresh helper tries to break it, and what it finds is repaired at its root.

## How it ended

This is the version before the transforms. How those ended stands [in their own part](#the-transform-a-subflow-and-bring-your-own).

| Goal | Reached? |
|---|---|
| 1. Each finding has a check that fails without its repair | Yes. Each repair is taken away once, as a planted mistake, and a check fails |
| 2. 200 invented days that no earlier run has seen, no difference | Yes. The 200 days were played once, on 2026-12-31 04:08, after the code was locked: 22,786 looks, 0 days with a difference. Before that, 3,000 practice days with exactly this version: 0 with a difference |
| 3. All planted mistakes get noticed | Yes. 408 mistakes planted one at a time: 408 noticed by our own checks, 216 by the judge, 0 by nobody. Of the 17 that stayed unnoticed in JavaScript, the helper had described 14. All 14 are planted here again. The other three they called unimportant and did not describe |
| 4. Speed and memory | Yes, measured in 3 turns with both languages. A quiet look at 3 sources: 0.22 ms of work (JavaScript 1.00 to 1.26). The recorder: 0.07 ms, below 0.1, on a quiet Mac. An earlier version on a busy one needed 0.14, and that is above the goal. In JavaScript the three turns gave -0.14 to 0.10, so there it could not be measured. A crowded look, 10 systems with 2,000 clients: 6.4 to 7.3 ms, measured on the version that went public. Before that this test had more clients, so the goal of 30 ms has become easier, and there is no number from JavaScript for it. Memory: at most 7.4 MB after 1,000 looks, 12.0 MB after 100,000, and only 1.3 MB of that came after look 30,000 |
| 5. The work for a card does not grow with the time it covers | Yes, up to 30 days: `thirty_days_cost_little_more_than_an_hour` |
| 6. A fresh helper tries to break it | Seven looks by the same fresh helper, each at the version of that time. First "Not ready" with 18 findings, then one of medium weight and eight small ones, then "Ready to freeze", then two decisions about health, then "Ready to freeze" with small points, then "Ready to freeze" with two small points of which one had a larger root, then one decision about a restarted computer (it is a limit now), and after a last read "Ready to freeze". All repaired at the root, or written below as a limit |

The version of that time: library `eb6dca7e40360560`, program `75a8d250c8060693`, invented world `b5732f7c1914acd1`, judge `acde3985790e2b81`. The numbers come
from [`results/`](results).

**The version that went public** has other sizes and lengths of time in some checks and invented days, and it tells of a trouble after ten
minutes, if the settings say nothing. So everything ran again, on 2026-12-31: all own checks, all 488 planted mistakes in one run (all
noticed by our own checks, 213 also by the judge), 1,000 practice days and the 200 held-out days 3,000,001 to 3,000,200, played once:
21,462 looks, 0 days with a difference. Library `acda92265288791c`, program `be0bdda2e6f68e42`, invented world `339db14bb06e587a`,
judge `8d359f4ac3c379ca`.

## One table, one law

Everything that is watched is a **series**, and the series form a tree:

```text
our program ─> a source (asked with one call) ─> a thing in its answer ─> one value of it
"it looked"    "14 lines came"                   "it is there"            "free: 812"
```

**The law: a row says what holds from its moment on, until the next row of the same series. It is a number or a reason, never both,
never nothing. A gap further up hides what is below.** So:

- A reason is written once, at the level where it happened. A source with 800 things that does not answer costs one row, not 800,
  and when it is back only what really changed gets a row.
- "No row" means only one thing: nothing changed. While nobody looked, the program's own series has a gap.
- Each row carries the sums up to its moment: seconds with a number, number times seconds, seconds with this same reason. Two
  look-ups and a subtraction give the sums for any period. Nothing is added up later, and a card for a month costs what a card for
  an hour costs.
- How many sources failed together does not have to be stored. The rows of the sources say it.
- Each source has one more series: how many lines of its answer nobody could use.

Where things come and go (clients), the source's own number is how many were there, and another series says how many of them were left
out. Each kept client gets one short row for each look, with all its values. And **everybody** gets a total for each hour, before
somebody is left out. So "how much did this client do?" has a right answer also for a client without a row, and "it was not there" is
never a guess.

## The root of each finding, and the rule that ends it

| Finding | Its root | The rule now |
|---|---|---|
| Deleting old rows makes the card lie | Rows were deleted by when they were written, but a row counts as long as it holds | A row may go only when a later row of its series holds at the new limit. The database refuses everything else itself |
| A wrong clock stops all writing | One clock was used for two things: the order, and the hour | Order and length come from **our own time line**. It never goes back. The clock on the wall only says which hour that was. When it is set, one small table changes and no row |
| Locked out after a quick return | Two places decided which moments were free | Only the saving step decides that, from what is saved, in the same transaction. Holes are never planned ahead |
| A refused save is silent, a busy file is not waited for | The answer of a save could be ignored | The answer of a save is the result of the look, and the compiler complains when nobody reads it. Busy files are waited for. A refusal is told at once |
| A refused login is asked again at every look | Each look began without a memory | "Is it time to ask?" is the first decision of each reading, with a memory that outlives the program. After a refusal the waiting doubles, up to an hour |
| A script's own time limit is called "no connection" | We guessed the kind of failure from an error text | Whoever makes the call names the failure, with one word from a fixed list. Nobody guesses. Text cannot be handed over at all |
| "müller-1" and "möller-1" are the same | The rule for names dropped letters that it did not know | A rule for names never drops a letter or a digit. And it counts only where it keeps all names of one source apart |
| One refused save blocks all later ones | The end of a transaction depended on every path remembering it | A transaction is a thing that ends by itself, also when something breaks in the middle |
| Messages are forgotten while the database is full | The one who has to speak about the database needed the database to remember it | What was said lives in a little book of its own, with its place on the disk reserved from the start |
| No "it is over" for a source taken off the list | We went through the sources that were asked | We go through the troubles that were told. Each one gets its end |
| Nobody hears it when the program stands still | Nobody can report his own death | A tiny second command asks for the last sign of life. Something outside has to call it |
| Far too slow with thousands of clients | One row for each number | What arrives together is kept together |
| The work for a card grows with the hours | Totals had fixed pieces of one hour | The sums stand in the rows. Lowest and highest come from pieces of one hour and then always four times as long, up to 43 days |
| 17 planted mistakes stayed unnoticed | The checks looked at what their writer had thought of | The judge builds the whole expected tables, cards and messages and asks: equal, or not? Time is invented too, so even waiting times are exact |

A hanging call, which a time limit of the script does not end, must not hold up the others. So each source is asked in a thread of
its own, and the loop stops waiting for it.

**The check behind each repair.** Each of them fails when the repair is taken away ([`results/mistakes.txt`](results/mistakes.txt)
has the runs):

| Finding | Check |
|---|---|
| Deleting old rows | `what_is_deleted_is_a_time_that_nobody_can_know`, `the_fast_sums_say_what_a_slow_count_says` |
| A wrong clock | `a_clock_that_is_set_changes_one_small_table_and_no_row`, `a_clock_that_was_wrong_from_the_start_gets_right_afterwards` |
| Locked out after a quick return | `the_book_is_right`, `a_look_of_which_the_program_died_is_told_by_the_next_start` |
| A refused save, a busy file | `rows_of_those_who_come_and_go_are_kept_before_the_facts`, `three_misses_and_ten_minutes_but_the_database_at_once` |
| A refused login | `a_refused_login_is_asked_again_less_and_less_often`, `a_program_that_always_dies_while_it_asks_does_not_lock_the_login`, `whoever_is_left_alone_says_for_how_long` |
| A script's own time limit | `whatever_goes_wrong_has_its_own_word` |
| Names | `only_what_does_not_matter_is_dropped` |
| One refused save blocks all later ones | `a_refused_save_leaves_nothing_behind_and_the_next_one_works`, `a_crash_in_the_middle_ends_the_transaction_too` |
| Messages are forgotten | `when_the_telling_breaks_the_looks_go_on_and_somebody_hears_it_later`, `it_never_grows` |
| Taken off the list | `whoever_is_taken_off_the_list_is_not_back` |
| The program stands still | `a_whole_life_with_a_refusal_an_accident_and_a_goodbye` |
| A call that hangs | `a_call_that_hangs_is_left_alone_and_not_made_again`, `all_sources_are_asked_at_the_same_time` |
| The work for a card | `thirty_days_cost_little_more_than_an_hour` |

## One look is one flowchart

```text
timer ─> begin                 how late is it, and what was before? The little notebook hears of this look before anybody is asked
         ─> each source        a subflow each: time to ask? ─> ask ─> sort ─> keep the rows    a RECORDER listens: tries, waiting
         ─> compare            only what changed gets a row
         ─> anything missing?  ─ yes ─> WHY? a subflow for each kind of gap: which rule fits first?
         ─> save together      one transaction: all of it, or nothing
         ─> did the database take it?
         ─> who has to hear it? a subflow for each new case: is it time?
         ─> words ─> note ─> send    first into the little notebook, then out
```

The big data (lines, numbers) stays outside the record of the run. The record has counts, facts and decisions, never text from
outside.

The end of the program is a small flowchart of its own. It writes down only what the book does not know yet:

```text
somebody stops it ─> compare ─> anything missing?  ─ yes ─> WHY? ─> save: the reasons, the clocks, and that somebody stopped it
```

## What building it taught: seven more rules

The first version broke some of these. Each one has a check that failed before the repair.

1. **A trouble is over only when somebody tried again and it went well.** Not being asked is no good news.
2. **What is known before a look is told together with its beginning.** Otherwise a program that dies in its first look tells nobody
   that it was away.
3. **An intention is written down before the act.** Whoever refused us counts as refused again until we know better, so a program that
   dies in the middle of each call cannot lock out a login.
4. **Each gap has its own evidence.** What many have in common is explained once, and what was seen at each one stands only there.
5. **A goodbye closes the time up to itself, and explains only what comes after it.**
6. **An hour is a real stretch of time.** It ends at the next full hour or where somebody sets the clock, and a look that lies in two
   hours counts in both.
7. **What is written has to be readable.** The hourly totals stood in the file, and no question could reach them. Now cards, single
   moments and connections answer from them.

## What the judge taught: six more

The judge plays invented days and works out by itself what has to come. It found six mistakes that no check of mine had seen, and a
new check found the seventh. Their roots:

8. **Who has to come is known from the book, before the look begins.** Whoever had a number, or is missing for a known reason, has to
   come again. Without the book nobody knows, and then nobody is called missing and nobody is called back.
9. **A time begins with its first moment and ends before its last one**, everywhere: in cards, connections, hours and in "this can
   still change". Two of the seven mistakes stood exactly on such an edge.
10. **What is always 1 has no lowest and highest number to save**, but a card about it must say so and not say "nothing is known".
11. **A table for the hours is there from the first look on**, also for a source that never answered. A question must never end with an
    error of the database.
12. **Old hours go like old rows**, for each source, also where nothing is added up.
13. **A row that somebody took away by hand is a hole and never "nobody asked".** The first row of a series counts from 1. When a
    later one is the first that is there, somebody took rows away, and the card says that it does not add up.

## What the checks and the measurements taught: five more

14. **Whoever ends gives the lock back.** To close the file is not enough: a script that is just being started has a copy of all our
    open files for a moment, and the lock lives as long as one of the copies. So a start right after an end was refused now and then.
    And a start waits a little for a lock, as it waits for a busy database.
15. **We say how much of a file may stay in memory.** Our own memory never grew (47 KB at each count). But every computer has its own
    default for the database, and this Mac allows 8 MB for each file, so the program seemed to grow for its first days.
16. **Whatever is not in the book has a reason, also when no step told one.** A look could break in a way that nobody had thought of,
    and then it was missing without a word.
17. **What a crash says never gets onto the screen.** It can hold a password. The screen hears only the place in the code.
18. **A file that can be used is used, also when it is not as we want it.** A database has a way of writing in which readers and the
    writer do not wait for each other, and we want it. A copy that somebody puts back does not have it, and it cannot be changed while
    somebody holds the file. So the book could not even be opened, and a whole look was lost, although the book was free again when
    it was time to save. Now it is used as it is and made ready at the next look. The file with the rows did not get ready at all
    after a copy was put back. Both files share one way now.

## What a fresh helper and the longer runs taught: fifteen more

A helper that had written none of this tried to break it for 48 minutes. Its verdict was "not ready", with 4 serious, 7 medium and 7 small
findings. Longer runs of the judge and one more reading of the code found the others. The rules that end them:

19. **The screen is only a guest.** The looks never wait for it and never end because of it. Before, with its window closed, the whole
    program ended at the first line about a trouble.
20. **Each line of an answer counts somewhere.** It is about somebody who was asked for, and from a good time, or it is counted as not
    used, for every source. Of several lines about the same system the newest counts, and lines from the same time have to agree. With a fixed list the unused lines were counted
    only while a system was missing, so something could get lost without a word.
21. **A script that ends well has said all.** Then its answer counts, also while something that it left behind still holds its output
    open. At the end of the time limit only the whole lines are taken, because the last one may stop in the middle of a number.
22. **Old rows go by whole hours, a few at a time, and the hour of the last look always stays.** Of an hour there is one sum, so a limit
    in the middle took all of it away. And a time that has not come yet is refused. Before, a slip in the year emptied the book.
23. **All names that a source ever had decide who can be meant**, and only then it is asked whether that one was there. Two names that
    look alike came in different hours, and for each hour the answer was "sure".
24. **The book answers about the past. The settings only add what never came.** What somebody took out of them can still be asked for,
    and an old number keeps its old meaning and unit.
25. **"Learned" means that whoever came is expected from then on.** Whoever was taken off is expected again only when it came again.
26. **When the notebook is lost, the book says what the notes would say**, as far as the saved looks tell: who is missing, and since when.
    A book counts as known only when all of that was read.
27. **A gap that nobody could see is not counted.** Somebody was taken off the list while the whole source was silent.
28. **Whatever goes out has its meaning right beside it.** A field without one does not even compile. The judge reports each word of an
    answer or a message that is not explained.
29. **A name with one of our own signs in it stands in quotes.** Otherwise "a / b" could be one system, or a system and its number. A
    program gets the source, the system and the number as three fields anyway.
30. **Which of two time lines is newer is decided by the starts of the computer and by the clock that nobody can set**, never by a
    rounded moment. Otherwise somebody could hear twice that the clock was set, with two different numbers.
31. **A look waits for one message at most, and that wait counts in the longest look.** Another message goes out only when it will be
    out before the next look begins. Settings that leave no time for that are refused.
32. **Whoever cannot hear how its scripts end starts none.** Otherwise each of them would seem too late, for ever. An end that
    somebody else has taken away never counts as a good one, and a program that may belong to a stranger is never ended.
33. **Whoever is on no list is not missing**, from the look on in which it was taken off, also while its whole source is silent. Before,
    nobody heard "nobody asks any more" until the source was back. And after a lost notebook the book gave another beginning than the
    notes.

## What the helper's second look taught: four more

It looked again at the repaired version, for half an hour. Of the 18 first findings 16 were repaired. Two held only in part: the judge
cannot see the command line, and the results of the last runs were not saved yet. It found one new one of medium weight and eight small
ones. The rules that end them:

34. **A goodbye goes into the book, too**, with the reasons from before it and with the clocks. Until then only the little notebook knew
    that somebody had stopped the program. When that got lost, a stop looked like a sudden end, and somebody got a message about it.
35. **Whoever has missed looks believes the book.** An old copy of the notebook knows who was missing then, and that somebody stopped the
    program then. It knows nothing of what came after. So an old goodbye explained a later crash, and nobody heard of a new trouble.
    The same is true for one look when the program ends between saving it and noting it: whoever was missing for the first time in that
    look stands only in the book. Before, such a trouble began one look too late.
36. **A message is named after what it says**: whom it is about, and since when. Before, its name came from the moment of writing. So the
    same news had two names, and nobody could leave the second one out.
37. **What is wrong with one line is wrong with this line only.** One name with a letter as old programs write it took the numbers of all
    the other systems away, because the whole answer was read as one text. And a line that is cut off at the end of an answer counts as
    one that nobody could use. Before, nobody counted it. Its system is still "not in the answer", because half a line does not say for
    sure whom it is about.

## What the helper's third look taught, and the question that nobody had asked: four more

Its verdict was "ready to freeze". It found one more fault: the notebook was deleted while the loop ran. The judge plays such days and
had not noticed, because nobody had ever told it to ask for `health`. So now it asks at every wait and also while nobody looks. That
brought two more faults, and one of them stood in the judge's own laws, too: both sides had it from this page. One more reading of the
code found the last one. The rules that end them:

38. **What we have open must be what lies at its place**, the notebook as well as the book. Whoever writes into a deleted file writes for
    nobody. Before, `health` said that nobody looks, and a second program could begin beside the first one. Now the loop looks after it
    each time that it waits, and writes a new one at once. When another program was faster, it ends, and leaves the book to that one.
39. **Whoever starts says so at once**, also when its first look is hours away. And whoever has the later sign of life, the book or the
    notes, is right about how the program ended. Before, a script that is asked every few hours counted as "stopped by somebody" until
    its first look. When it died in that time, that was told as a stop as well.
40. **While the computer was off, only the clock on the wall went on.** So after a new start it counts as set back only when it shows a
    time before our last sign of life. That a look has told a time in advance says nothing about the clock. Before, a computer that was
    started again between two looks seemed to have a wrong clock: a false message, and the same hours told twice.
41. **Whether our program runs is seen from outside, and never believed from its last word.** While it runs, it has its notebook for
    itself, and that ends with the program, however it ends. Before, `health` said "it looks" for the time of three looks after a sudden
    end. For a script that is asked every eight hours that is a whole day.

## What the helper's fourth look taught: one more

Its verdict was "the changed parts are ready", with one thing to decide first: what a card says right after a look. No rule said it, and
the judge had not noticed it, because it had the same opinion as the program.

42. **Nobody says anything about time that has not come yet.** A look speaks until the next one is due, so that no second between two
    looks is without an answer. But until then this time still lies ahead. Before, a card right after a look that comes every eight hours
    said "eight hours with a number". Now every question is asked at a time: the reader looks at the clocks, and all after this second is
    `not_yet`. Where things come and go, an hour counts a look with all of its time as soon as it is saved. So everybody in the newest
    answer stands in one more row, and whoever reads takes away what has not come yet. `health` had the same fault: "everything is saved
    until noon", at six in the morning.

## What the helper's fifth look taught: two words instead of one

Its verdict was "ready to freeze". One of its small points was about a word, and that word had the oldest fault of all: it meant two
things.

43. **Time that has come is never "not yet".** `not_yet` says that the clock has not shown this time yet. `after_the_last_look` says that
    it has, but our program has not looked since then, or has not saved it yet. Before, both were `not_yet`. So when our program had died
    in the evening, a card about the night said "not yet" on the next morning, as if all were well. After the next start this time is a
    gap with a reason of its own: `no_sign_of_life`.

While we read what it had seen, we found two more that are small. An answer about a time without a look said neither what the number
means nor its unit, although that does not depend on the time. And the sentence of a refused `forget` was wrong when both of its times
were the same.

## What the helper's sixth look taught: one more

It read only the last changes. Its verdict was "ready to freeze", with one place where a word can still be wrong: when nobody runs, and
somebody sets the clock back. The root was larger than the word.

44. **Whoever asks reads the clock, too.** Within one start of the computer the newest reading of the clock on the wall counts for all
    of it, so that the hours before get their right names when somebody sets it right. But that reading came only with the next look.
    Until then a card named all hours by a clock that was known to be wrong, for up to eight hours when a script is asked every eight hours,
    and for ever when nobody runs. Now the question itself is the newest reading, and the next look changes no answer because of the
    clock. `saved_until` in `health` had the same fault. The judge had met such clocks in its questions all the time and said nothing:
    it had its law from this page. One thing keeps its old name on purpose, the beginning of a trouble in a message: both messages about
    it have to name the same moment. The rule ends at a new start of the computer: see the limits.

**A check without any rule.** The last three findings had one root: what the program says depends on when somebody asks, and program and
judge had the same wrong rule about that. So there is one more check now, and it needs no rule from this page. Its invented script
answers with the moment in which it was asked, on the clock that nobody can set. Then "what was so long ago?" has only one right answer,
whatever somebody did to the clock on the wall, and whether the program runs or has died, as long as the computer is not started again.
It compares single moments, the closest change, `saved_until`, and cards: whatever a card says has to be true for exactly the time that
it names, except for a few seconds at its edges, also where things come and go. When each of the three faults is planted again, it notices all of them by itself
(`so_long_ago_is_so_long_ago_whatever_somebody_did_to_the_clock`). `LIVES=600` plays 600 lives instead of 16.

**The check behind each of these repairs:**

| What went wrong | Check |
|---|---|
| The window was closed, and the program ended | `a_closed_screen_ends_neither_the_loop_nor_its_messages`, `a_screen_that_stands_still_holds_up_nobody`, `started_for_a_life_without_its_terminal_it_goes_on_when_that_is_closed` |
| A slow mail program got the same message again and again | `whoever_needs_longer_than_the_limit_gets_more_time_and_is_not_cut_off_again`, `the_program_for_the_messages_gets_the_time_of_the_settings` |
| A wrong year emptied the book | `with_a_time_that_has_not_come_yet_nothing_is_deleted`, `the_hour_of_the_last_look_always_stays` |
| "Sure", for two different systems | `where_things_come_and_go_all_names_decide_who_can_be_meant` |
| A good answer was thrown away | `when_the_script_has_ended_well_its_answer_counts_whoever_still_holds_the_output` |
| New looks were "no longer kept" | `no_hour_is_ever_torn_apart` |
| Nobody could ask for what was taken out of the settings | `what_somebody_took_out_of_the_settings_can_still_be_asked_for` |
| A false alarm about somebody who was taken off | `whoever_was_taken_off_is_expected_again_only_when_it_came_again` |
| With a lost notebook a trouble began anew | `with_a_lost_notebook_a_trouble_is_told_again_with_its_true_beginning`, `whatever_had_no_number_at_the_end_is_told_with_its_true_beginning`, `a_book_is_a_new_one_until_the_notebook_knows_it` |
| A line that nobody could read was "not in the answer" | `a_mark_at_the_beginning_of_a_text_belongs_to_no_name`, `a_broken_line_is_still_about_its_thing_but_none_of_its_numbers_counts` |
| Lines got lost without a word | `how_many_lines_were_not_used_is_counted` |
| Fields that nobody explained | `each_field_of_an_answer_is_explained_and_nothing_else` |
| One name could be two | `nobody_takes_one_name_for_two` |
| `health` used the pace of the settings, not of the running loop | `it_looks_as_long_as_there_was_a_sign_of_life_within_three_looks` |
| A gap that nobody could see was counted | `a_gap_that_nobody_can_see_does_not_count` |
| The older time line won | `what_the_goodbye_noticed_counts_also_right_after_a_look` |
| The wait for a message was not counted | `it_does_not_even_start_with_settings_that_cannot_work` |
| Off the list, and still missing | `whoever_is_off_the_list_is_not_missing_also_under_a_silent_source`, `whoever_is_taken_off_the_list_under_a_silent_source_is_off_it_at_once`, `a_lost_notebook_changes_nothing_about_who_is_missing_and_since_when` |
| The end of a script that nobody hears | `when_nobody_would_hear_how_it_ended_nothing_is_started`, `when_somebody_else_waited_for_it_nobody_says_that_it_ended_well`, `whoever_starts_it_may_ignore_the_end_of_children` |
| With a lost notebook, a stop looked like a sudden end | `a_stop_is_still_a_stop_when_the_notebook_is_lost`, `why_nothing_was_saved_before_a_stop_stands_in_the_book_as_well`, `what_the_goodbye_noticed_about_the_clock_stands_in_the_book_as_well`, `a_goodbye_goes_into_the_book_that_is_there_now` |
| An old copy of the notebook was believed | `an_old_notebook_knows_nothing_of_what_came_after_it`, `an_old_notebook_hides_no_new_trouble`, `notes_that_have_missed_something_believe_the_book`, `the_moments_of_an_old_notebook_stay_where_they_are`, `a_trouble_of_which_only_the_book_has_heard_keeps_its_beginning` |
| The same news had two names | `the_same_trouble_gives_the_same_name`, `with_a_lost_notebook_a_trouble_is_told_again_with_its_true_beginning` |
| One strange letter took all numbers away | `a_line_that_is_no_text_takes_nothing_from_the_others` |
| Half a line at the end was dropped | `when_the_script_has_ended_well_its_answer_counts_whoever_still_holds_the_output` |
| The notebook was deleted while the loop ran | `whoever_deletes_it_gets_it_back_with_the_next_word`, `a_running_program_takes_back_its_place_or_ends`, `a_second_program_never_looks_next_to_the_first_one` |
| After a start it counted as stopped until its first look | `whoever_starts_says_so_at_once_also_when_the_next_look_is_hours_away`, `whoever_dies_while_it_waits_was_not_stopped`, `a_computer_that_sleeps_while_we_wait_makes_us_late`, `a_shorter_pace_begins_when_the_time_of_the_last_look_is_over` |
| After a sudden end it still "looked" for three looks | `whoever_only_looks_sees_who_has_it_and_is_in_nobodys_way`, `it_looks_as_long_as_there_was_a_sign_of_life_within_three_looks`, `a_whole_life_with_a_refusal_an_accident_and_a_goodbye` |
| A computer that was started again seemed to have a wrong clock | `a_restarted_computer_is_no_clock_that_somebody_set`, `after_a_restart_a_clock_that_went_back_is_told_as_far_as_that_is_known` |
| A card counted time that had not come yet | `nobody_says_anything_about_a_time_that_has_not_come_yet`, `an_hour_that_still_goes_on_counts_only_what_has_come_of_it`, `of_a_look_that_still_speaks_each_number_counts_only_what_has_come`, `what_has_not_come_yet_can_still_change_and_what_the_last_look_told_can_not`, `the_second_that_goes_on_has_come_and_the_next_one_has_not` |
| Time that had come was "not yet" | `what_has_come_and_what_has_not_are_two_times`, `one_moment_is_a_number_or_a_reason` |
| Somebody set the clock, and until the next look all hours kept their wrong names | `nobody_has_to_wait_for_the_next_look_after_somebody_set_the_clock`, `whoever_asks_sees_too_that_the_clock_was_set`, `it_looks_as_long_as_there_was_a_sign_of_life_within_three_looks` |
| An answer about a time without a look did not say what the number means | `what_a_number_means_does_not_depend_on_the_time` |
| Nobody asked about a source where things come and go and that never answered | `whoever_asks_about_a_source_that_never_answered_gets_a_reason` |
| Two settings that nobody watched | `a_look_waits_for_the_message_program_a_fifth_of_its_pace_and_two_seconds_at_the_most`, `a_message_program_without_any_time_is_refused` |

## The transform: a subflow, and bring your own

31 December 2026, written before the code. Until now a source gave its numbers, and we saved them as they were.

**Question.** Can an app change what came, with ready steps or with its own code, without one number that gets lost or old on the way
looking as if the source had been at fault?

**How.** Between "ask" and "sort" there is a subflow `transform`, with one step for each transform of that source, in the order of the
settings. A source without transforms has no such subflow, so it pays nothing for it.

```text
ask -> transform -> sort -> keep the rows
         `- compute -> your program -> your flowchart -> your function
```

- **`compute`** is ready made: a new number out of others of the same line, each times a factor (`used = total - free`, bytes to GB).
  Whole numbers all the way, so nothing gets rounded in between.
- **Your own** can be a program in any language (lines of JSON in, lines of JSON out), a flowchart of footprint-rust, or a function in Rust.

**Why not a recorder?** A recorder hears what happens. It can add up on the way with a function of yours, and a screen can show that. But
it cannot change what gets saved, and when it breaks, the run goes on without a word. A number that gets saved needs a step: when a step
breaks, that is written down as the reason. It still runs at once, inside each look, and not over a pile of data afterwards.

**The rules**

45. **What our transform loses is never the fault of the source.** Who was in the answer, and is not in it after the transform, gets the
    reason `transform_left_out`. A number that was there before, and is not there afterwards, gets `transform_gave_none`.
46. **What the source did not say stays the fault of the source, and its words are its own.** `compute` gives a number only when all
    that it needs is there. If not, the reason is the one of the first that is missing, as long as no other transform of the app comes
    after it: then it can be `transform_gave_none`. A line in which the source says itself why it has nothing goes on as it is. A transform
    can read it, but nothing that it gives back about it counts.
47. **No number gets younger on the way, and whoever gives back what came changes nothing.** The times belong to the source. A line
    keeps one of the times that its name came with. When it comes back with one that the source has not given, it gets the oldest of
    them. "No time" is believed only of a line that came without one: it says what it said, and at most has new numbers where nobody had
    said anything. When a transform puts an older number into a newer line, that number keeps its own time. A new name can have one of
    all the times that went in, or it gets the oldest, because nobody knows from which lines it was made.
48. **A transform that breaks costs its source this look, and nobody else.** The evidence says which transform it was, and how it ended.
    The source is not asked again for it, and it is not left alone either, because it did nothing wrong.
49. **Whoever gives new names has to say so** (`new_names`), for example a sum for each group. If not, nothing gets saved under such a
    name, and its reason is `transform_new_name`. If it does, nobody can say who was left out. So whoever is missing afterwards gets
    `transform_gave_none`, and not "no line was about it". A name that went in and came back is still compared as in rule 45.

**What building it added to these rules**

- What went in stays beside what came out wherever something got lost: somebody is gone, a number is gone, or only an older line is left.
  These lines give no numbers. The sorting looks at them only where a number is missing, to say whose fault that is.
- Times, names and words belong to the source, and a transform can only pass them on. The first version believed whatever a transform
  wrote there. A program that stamped each line with "now" made an old number look new, and the judge could not see it, because it had
  the same rule from the same page. A fresh helper saw it.
- The next version was too strict: a line without a time beside one with a time lost its number, although the transform had given both
  back as they came. The helper saw that, too. Now 20,000 invented answers go through unchanged each time the checks run.
- When a transform makes two lines about one thing that do not agree, that is `transform_gave_none`, and not "two of its lines did not
  agree". But when lines of the source about that thing did not agree before, about any value of it, it stays with the source.
- With several transforms, a line of the source is lost only once. The first version kept a mark for each transform, so one line could
  count twice among those that were not used. The judge saw it, in 2 of 2,000 days.
- With new names, and when something went in, nothing coming out is `transform_gave_none` for the whole source. "Nobody was active" would
  be a lie.
- A new name is compared with all that went in, because nobody knows from which lines it was made.
- A flowchart of an app reads `came` and writes `lines`. The engine does not let a flowchart overwrite what it was given.
- `check` runs the transforms, too. The first version did not, so it would have said something else than the looks afterwards.

**What counts as success**
1. Each rule has a check that fails without it, and a planted mistake that gets noticed.
2. The judge works out transforms by itself, from these rules, and finds no difference in 200 days that no run has seen (2,000,001 to
   2,000,200, played once after the last change).
3. All that worked before still does. A quiet look without a transform takes no more time than before.
4. A fresh helper tries to break it.

**How it ended**

| Goal | Reached? |
|---|---|
| 1. Checks and planted mistakes | Yes. 488 mistakes planted one at a time, all noticed by our own checks, 212 also by the judge. In the full run 4 stayed unnoticed. They were gaps in the checks, not in the program. A check for each was added, and only those 4 were tried again |
| 2. 200 invented days that no run has seen | Yes. Played once, on 2026-12-31 13:38: 20,134 looks, 0 days with a difference. The judge does not know programs, flowcharts, or the command `check`: for those there are only the own checks |
| 3. No more time without a transform | Almost. 0.223 to 0.229 ms for a quiet look, before 0.221 to 0.226, measured in turns. With a transform for each source 0.24 to 0.25 |
| 4. A fresh helper tries to break it | Six looks. First "ready after repairs" with 10 findings: an old number could look new. The repairs twice took good numbers away, and once they opened a new way for an old number. Each time the helper found it. At the end no code was left to repair, only sentences |

The version of that time: library `8e9c42a0f0f17d74`, program `54420d5359343917`, invented world `339db14bb06e587a`, judge `82e33089f10e3da8`.

**What it cannot do**

- A transform sees one answer of one source: no other source, and no earlier look. `compute` only multiplies and adds. It has no fixed
  number to add.
- A function or a flowchart of an app runs inside our program. Nobody can end it from outside when it never comes to its end. A program
  can be ended.
- A program is started once for each answer. With a look every second that is one start each second.
- We compare names, times, and whether there is a number. We cannot know whether the new number is right. And when a transform gives a
  number of an old line to a value of another name, or writes the time of a newer line on an older number when both say something about
  the same value, or gives a new name the time of its newest part, we cannot know that either. So a sum should come with the oldest time
  of its parts.
- When there are several lines about one thing, and a program does not give their times back exactly, those lines get the oldest one.
  The same when only some of the lines have a time, and it changes a number in a line that has none: that could be either line. Then
  they can disagree, or be too old, and the numbers are gone, with a reason of our transform. With one line for each name nothing gets
  lost.
- A sum with a new name is made of whoever was there. When somebody is missing, it is too small, and only the program that adds up can
  notice that: it sees all lines, also those with a reason instead of a number.
- After `new_names`, somebody whom the source itself has left out gets `transform_gave_none` as well. We cannot know who should have
  given it.
- `compute` gives no number when one single part is beyond 38 digits, also when another part would take it back. A factor can have 18
  digits, so bytes to GiB (1/1073741824) needs a program of your own. A factor of more than 15 digits has to be written as a text.
- A program that ends but leaves something behind that still holds its output makes the look wait until the limit. And when our own
  program is killed hard, a transform program that hangs at that moment goes on running.
- The lines for a flowchart stand in the record of the look, so it is for small answers.

## Two layers

`library/` knows no app and no database (see "The database: a port, and one adapter for each"). The app layer is one settings file: which commands to run, what each number means, its unit, how many
tries, how old is too old, who hears what and after how many misses. `world/` is the invented world for the checks, `judge/` the
independent judge.

## Limits known before the start

Numbers only (whole, or with a fixed count of decimals). One pace for each program. The Mac's own SQLite, through a small door of
our own, because no ready one is on this Mac. Threads that hang cannot be killed, only left alone. One source is one call: when one
script asks several systems and only one of them refuses, the app has to make that one a source of its own before it can be left alone.
While nothing can be saved, a clock that is set is known only from the next saved look on, so inside that gap an hour can be off. An
answer without any line means "nobody was there" where things come and go. If the program dies during the very first call that is
refused, nobody knows of the refusal.

## Limits found while building

- A program that starts while its book is away does not know who has to come from a source that is learned. It misses only those who
  were missing before.
- "It is over", for our own program or for the database, is told with the next look that is saved.
- When the file of the database is busy too long, the reason is "the place of the database was in trouble". The exact number of the
  error stands in the evidence.
- The little notebook is written after each look, but it is not forced onto the disk. A power cut can cost the last seconds of it. The
  database is the truth, and the notebook follows it at the next start.
- Whatever a script starts in a session of its own lives on when we end the script.
- A name longer than 200 bytes, or with a control character in it, is not used. Where things come and go it is counted.
- **Every number counts as a level**: it holds until the next one, and a mean goes by time. That is right for free space. For a counter
  that only grows it is wrong. There the difference counts, and nothing here takes it.
- **A number counts until the next look is due, also when our program ends before that.** With a look every eight hours, up to eight hours
  after a stop still have a number, and the gap begins only then. In that time nobody would have looked anyway. `health` knows of the end
  at once.
- The judge keeps every second of an invented day. With a look every few hours such a day can last weeks, and then the judge needs up
  to 1.9 GB (our program: 7 MB). Play such days with one worker.
- There is no median, no percentile, no standard deviation and no search for outliers.
- Without its notebook nobody knows who was told. So a trouble can be told twice, and when the number is back within the first looks,
  whoever heard of the trouble never hears that it is over. A source that refuses us is asked once more right away. Troubles of our own
  program and of the database are not known any more. When the new notes begin while the book is away, nothing is taken over. And after a
  cleaning up a beginning is known only as far as the rows are kept.
- **What only the notebook has heard is lost with it:** messages that had not gone out, a start that had not looked yet, and a goodbye
  that the database could not take. In the last case the stop looks like a sudden end, and somebody gets a message about it.
- **A source that refused us is asked less and less often, down to once an hour**, so that no login gets locked. So its gap lasts until we
  ask again, and that can be up to an hour after it would have let us in. After a stop and a new start it is asked right away.
- Messages go out only in a look. What a new start finds out goes out with its first look.
- A shorter pace begins when the time of the last look is over. After a pace of eight hours that can be eight hours later.
- Our own line has only whole seconds. So each time that somebody sets the clock, the times before that can be off by half a second more.
- A clock that is set by less than a thousandth of the time since the last look is taken for one that goes a little too fast or too slow.
  That is at most 29 seconds after eight hours. The next look sees it, but a question before that does not.
- **When a computer starts again with a clock that shows less than at our last look, nobody can know which of the two clocks was wrong.**
  So what was before that start keeps the names that it had at the last look, also when a question in between already knew a better one.
  Hours from before can then seem to lie ahead of now, in a card and in `saved_until`, which rule 42 forbids otherwise. With the
  next look the message "somebody set the clock" goes out. When the new clock has reached those hours, a card says for them
  `the_clock_showed_twice`, and until then the time between now and them can stand under `the_clock_never_showed`. The judge has the
  same rule, so it was the helper's seventh look that saw this.
- When a computer starts with a wrong clock that is set right a little later, nobody knows how long it was off. For that time a card says
  that the clock jumped over it.
- **A message goes out again, always with the same `id`, until the program for it ends well.** A program that sends it and then fails
  sends it again and again, with a rest of up to five minutes in between. One that is much slower than its limit gets a message once more
  each time that its limit is doubled.
- When a trouble is told twice, both messages have the same `id` only if they are about the same ones. A message about two systems and
  a later one about three have two names. Each of them says for every system since when it is so, and that stays the same.
- A notebook is believed about who has heard of what, also when it comes from another book. Then somebody can hear "numbers again" about
  a trouble that this book never had.
- The program can end just between saving a look and noting that. If a system had a number in exactly this one look and is missing again
  right after it, its trouble goes on in the messages. The cards have both.
- When the database and the notebook are both put back from an old copy, nothing says that there ever was more. The time since that copy
  then has the reason that the copy knows: somebody had stopped the program, or it gave no sign of life.
- `health` reads only the notebook. When that gets lost while the program is stopped, `health` says that nobody looks, but not that
  somebody has stopped it.
- When the output of `footprint-etl` is closed (`>&-`), a question ends with 0 although nobody can read the answer. The language puts an empty
  place there before our program begins.
- When a script leaves something behind that holds its output open, its answer counts, but each look takes as long as the limit.
- A script that prints only half of its lines and then ends well is believed, and so is a last line that stops in the middle of a number.
- After a name is taken out of `gone`, nobody hears of it when it never comes back.
- After a sudden end (`kill -9`) a script that was running may go on.
- When an app around the library waits for just any child, the end of a script can be lost. Then the reason is only "the source failed and
  did not say why", and what it had started is left alone.
- A letter with an accent can be written in two ways that look alike on the screen. Such names count as two different ones. That can
  miss a connection, but it never makes a wrong one.

## The special situations of the first try, and the check for each

The JavaScript try had a list of special situations (`edges.mjs`). Each of them has a check here.

| Situation | Check |
|---|---|
| The program dies in the middle of a look and comes back | `a_look_of_which_the_program_died_is_told_by_the_next_start`, and real sudden deaths in the judge's days |
| The clock on the wall goes back | `a_clock_that_is_set_changes_one_small_table_and_no_row` |
| Two programs with the same files | `nobody_else_may_write`, `only_one_may_hold_a_file` |
| The disk is really full | `a_full_disk_is_told_once_and_all_that_is_missing_has_this_reason` |
| Trouble that is not the disk stays loud | `a_trouble_is_over_only_when_it_was_tried_again_and_went_well` |
| Which trouble may be waited out | `only_trouble_with_the_place_may_be_waited_out` |
| Several sources at the same time | `all_sources_are_asked_at_the_same_time` |
| Somebody deletes rows by hand | `a_card_from_which_somebody_took_rows_says_that_it_does_not_add_up` |
| A step of ours forgets a system | `each_expected_thing_is_there_or_a_gap` |
| 400 systems and one reason | `many_equal_troubles_need_only_one_reason` |
| Settings that cannot work | `it_does_not_even_start_with_settings_that_cannot_work` |
| A card before anything was saved | `a_whole_life_with_a_refusal_an_accident_and_a_goodbye` |
| One slow source, and the others go on | `a_call_that_hangs_is_left_alone_and_not_made_again`, and the judge's days |

## The door: between somebody's scripts and their database

Somebody has scripts that work, and a tool that reads what they save. Neither may break. So we do not write their database: we let
everything through, and make our facts out of a copy. One pass is one flowchart, and its order is the point:

```text
note that it begins ─> send it on ─> was there an answer? ─ yes ─> give it to the script ─> keep a copy ─> note how it ended
                                                           ─ no ──> hang up, as the database would ─────────┘
```

Its rules:

1. **Nobody can tell whether we are there.** What the database gets, and what the script hears, is the same byte by byte. Only what
   belongs to one connection is our own: its length, whether it stays open, and the host. Whatever is only unusual goes through. Only what
   could be read in two ways does not.
2. **We never make up an answer.** No answer from the database means no answer for the script. Only three answers are ours: 400 for a
   request that could be read in two ways, 413 for one that is too large, and 403 for a page in a browser. None of these requests goes on
   to the database, and none of them leaves a copy.
   Why the last one: any page from anywhere can send something to this computer with the browser of somebody here.
   A proxy in between has nothing to say either: its "200" only means that the way is open, so curl keeps that to itself.
3. **The database first, then the script, then we.** A full disk of ours costs us a fact, and the database nothing. Only while the
   database lets us wait for more than a second do we make our copy meanwhile.
4. **We never send anything twice.** Whether a script tries again is its own business.
5. **The login is in no file, in no record, in no message and in no command line.** And the door never adds one. An address of the
   database with a login in it is refused, because then everybody who comes without a login would get this one.
6. **The door is a program of its own, and it needs only its own settings.** When the looks or the screen break, or when there is a slip
   in their settings, it goes on. Without a place for its notes it goes on, too, and the notes begin as soon as there is one.
7. **Half of something never looks whole.** We can be killed at any moment, and curl goes on with what it has until then. So curl hears the
   length of the body before the body, and then the database sees that a part is missing. And the last one of its orders is the
   only one that allows it to speak to anybody, so half of the orders do nothing.
8. **We look at ourselves before we blame somebody.** When nothing comes, there are four who can be the reason: the script, the
   database, our closed door, and our folder in which nobody can write. So our door and our folder are asked first. What did happen counts
   more than what might work: when our own notes say that something came and there is no copy of it, then that is why our facts lack
   something, and not the script. That also holds for a single system among many: "we could not write it down", or "more came at once than
   we keep of it". How a sending ended can be impossible to write down, too. Then it is owed, and written as soon as that works.
   **A closed door excuses only for as long as it was closed.** So the door writes down when it was there, with a sign of life every five
   seconds, and only the time without it is taken off a script's silence. Whoever was late before that stays late. A script that never
   came at all has its time from the moment at which the door first knew its name, and then the facts say "it has never come".
   A clock that was ahead looks like a long sleep. When it goes back, nothing that lies ahead of it counts any more. And whoever reads does
   not wait for the first sign after a sleep: a door without one for 15 seconds was not there, whatever its lock says. When the door runs and
   only cannot write its signs, that is our own trouble and is told as such. It is not taken for a closed door.
9. **A round is what belongs together.** A script can send its lines in many parts, so everything that comes shortly after one another is
   one round, but never longer than nine tenths of its rhythm. Parts can overlap, and the one that came first can be done last. So the
   order in which they came decides, and not the order in which they were noted. Only a clock that was set back changes that. While the newest
   round after a pause still goes on, nobody knows yet how it ends. That is no trouble. A part is done
   when its answer is there, so with a slow database a round is longer. The source of the numbers and the source about the database go by
   the same times.
10. **Whoever has given us everything may leave, and we still owe the database all of it.** So we never count how long a sending takes,
   only how long nothing moves (`limit_s`). Without us a script could also say everything, leave, and its lines would arrive.
11. **A place at the door is for a request that somebody waits for.** 64 go through at the same time. Whoever connects has 10 seconds to say
   what he wants. When a script leaves, its request goes on beside the door, and the place is free. 64 can be there, too. Somebody who has
   only stopped speaking and still listens looks the same to us, so he gets his answer in any case.
12. **Tidying is not keeping.** Once a second, and never while a script waits, copies go that are too old or too many. Whether a copy could
   be made does not depend on it.

Two sources come of it, and they are sources like any other, so all the rules about reasons hold for them. `arrives` has the newest line
of everybody, each with its own time. When a script stops, its lines get old, and that is the reason. `database takes NAME` has how it went
with the database at the last round that is over. Both depend only on what lies on the disk, so a new start changes nothing. Whoever is in
a line of the last round is there, also when its clock is wrong from the very beginning: then it stands on the list with "too old". A line
that a database finds says less, because somebody in it can be long gone.

Why we use the computer's own `curl`: many databases speak `https`, and a library for that would be the largest thing in this program.
It costs the start of one small program for each request.

Limits: a script whose address is ours cannot save while the door is closed. Nobody takes what it sends then, and we cannot know that it
tried: our facts say that it did not come. Whoever is logged in on this computer can send lines under the name of a script. The database checks the login, and
we do not, so lines with a refused login are in our facts as well. When somebody starts `up` with other rights, our folder can
belong to another user. Then nobody can see whether the door is open, and our facts and the page say just that.
A text in a line that goes over several lines is not understood: the protocol of InfluxDB does not allow it, and our facts count its parts as
lines that nobody can use. Whatever is packed (`Content-Encoding: gzip`) goes on as it is, but there are no facts about it.
A script that reads the database through the same address works, too, and is not noted.
When a copy could not be made, the number before it stays in our facts with its own time, until the script would be late. Only then they say
why there is no newer one. And while a clock is ahead, nobody can tell that from a sleep.
On a computer that is on for only a part of each day, only that part counts. So a daily script that has stopped is late after about six days
when the computer is on for eight hours a day. We cannot know at which hour it should have come.

Small differences that a script could see if it looked for them: an answer comes when all of it is there, and not piece by piece. Lines after
the body (trailers) are dropped, in both directions. An answer with a line in its head that has no colon is none for curl, so the
script hears nothing. HTTP/1.0 goes on as 1.1. We ourselves say "go on" (100) to a script that asks first.
A pause of more than 60 seconds in the middle of a request ends the connection. And when the door is killed, its curl can keep the
connection to the database open until nothing has moved for `limit_s`.

## The database: a port, and one adapter for each

The library does not know which database somebody has. It knows a **port**, `database::Database`, in our own words. What one database
really says stands in an **adapter**, a folder of its own: `adapters/influx/`. No name and no habit of a database gets past it, and
a check looks for that in all files of the library.

| The door and the facts ask | The adapter for InfluxDB answers |
|---|---|
| Does this request save something? And how are its times meant? | `POST` to `/write`, `/api/v2/write` or `/api/v3/write_lp`, and the unit from `precision=` |
| How many lines are in it? | all that are neither empty nor a remark |
| What does this text say, line by line? | name, labels, fields with their numbers, and the time in thousandths of a second |
| Can this be the address of the database? | not when it ends with `/write` or `/query`, because the script adds that itself |
| What is it called? | `influxdb` in the settings, and "InfluxDB" on the page |

1. **The port is our shape, and the adapter is theirs.** A line is a `Row`: a name, labels, fields and a time. Which of its labels is the
   name of a system, which field is which number, and what a word like "timeout" means belongs to the settings (`Format`), and no adapter
   has to do it again. The same goes for the proposals of `learn`.
2. **An adapter says what it cannot read.** A line that nobody can use is counted and not passed over, and a line of which only a part
   can be read is not whole, so none of its numbers counts.
3. **The word for the times goes with the copy.** It is a part of its file name, and the same adapter reads it later. We only keep it.
4. **The door stays the same for all.** It sends on every byte as it came, whatever the adapter says. An adapter that is wrong, or that
   breaks, costs us facts, and the database nothing. Then our facts say that we could not write down what came, and they blame nobody else.
   One thing it can cost is time: what it is asked about a request it is asked before the request goes on. So an adapter has to be quick,
   and one that never ends would hold the lines back.
5. **Proof:** the checks have a second, invented database that is different in everything: another address, one JSON text for many
   lines, times as texts. The door, the looks and `learn` work with it, and nothing in them was changed for that.

**What `learn` may expect.** To expect something is a claim, and when it is wrong, somebody hears of a trouble that is none. Two rules
keep that from happening.

*The looks know who has ever had which number.* Where things are learned, their numbers are learned, too. When a line of a thing comes
without a number that this thing has never had, while others have it, the answer is `never_had`: it is written down, and nobody is told. As
soon as it has had the number once, it can miss it. A number that *nobody* has ever had stays a trouble, because then its name in the
settings is probably wrong. On a fixed list everybody has to have all numbers, because somebody has said so. So `learn` leaves no number
out.

"Never" is said only by a round that is over, and only when we have all of it. While a round goes on, a number that has not come in it yet can
still come. So until then the round before speaks for it, and before the first round is over the answer is `nothing_yet`. When our door did
not take a request, or did not keep or note it, the number can have been in it. Then the reason is what we lack ourselves, and that is told.
For somebody who has never had the number, while others have it, the reason is `packed` when a part was packed, and nobody is told. And for
somebody who has never had it, what we lack counts for as long as a number of then, and not only until the next round: a line can come less
often than its script. (Whoever has had it misses it. Then the reason is ours only until the next round, and after that it is that the line
came without it.) What a whole round has shown before stays "never". A request that never reached our door is unknown to us, so about that
nobody can say anything.

What nobody misses and what somebody misses are two troubles. When the one becomes the other, the one is over, and the other one begins at
that moment: the quiet time before is no reason for a message, and somebody who was told of a trouble hears that nobody waits any more.
The notebook, the book without its notebook, and the judge each have this rule.

*`learn` counts how the lines came*, in all rounds of which there are copies, and by the time that stands in the lines:

| What the rounds show | What is proposed |
|---|---|
| everybody comes in time | everybody is learned, with all numbers |
| the numbers of most things get older than those of a script with this timer | the same, with an `oldest_s` that fits |
| the lines came only once in a longer time | the same, and the `oldest_s` is a guess. It is called one |
| some have stopped coming | they are still learned, and `learn` names them: a system that is down looks the same |
| some have stopped and others have begun, together more than half of them | they come and go: nobody is expected |
| a number is there in less than half of the times of those who have had it | it gets a source of its own, where nobody is expected |
| the lines come each time with the same old time | the `oldest_s` is a guess: twice as old as so far |
| that time is older than 31 days | no `oldest_s`. `learn` says that such a number does not count |

*Then it tries its own proposal on the same rounds*, and names everybody of whom somebody would have heard: whose numbers got older than
that before new ones came, and who has had a number that was not there each time. There is no threshold for this, so what is usual for
half of them is named as well. It also names numbers that have stopped coming, labels and fields that it left out, and things whose name
cannot be used.

*Who is who?* The name is made of the fewest labels that tell all apart. Somebody who is two things for us is said to be gone one day, and
somebody hears of that. But two who are one thing for us would never be missed. And lines cannot prove that two are one: a second system that
was added just now looks exactly like a label that has changed. So a label that tells two apart is left out only when it says itself that it is a version (`version`,
`firmware` or `revision` is one of its words) and the old ones are gone: each has come more than once and never again since the next one came,
and by now it has been away for longer than ever before, and for longer than it may be late. Of another label that could be one, `learn` only
says so, with the line to write for somebody who knows better. It is a guess for a person, and it changes nothing. Of a label that sounds like a
name (`host`, `pod_name`, `container_id`) it says nothing, only that one of them has stopped coming. It looks for `id` anywhere in the word, so
it says nothing of `valid` or `idle` either. And a label that only some lines have is no part of the name, and `learn` says what follows from that.
A label that only sounds like a version (`osversion`) is not left out, but it is never the whole name while there is another label.

About a source that is there `learn` only says what it sees, and it goes by what somebody has said there already: who is `gone`, and after
how long a number is too old.

What `learn` cannot know, or does not see yet:

- **A system that is added later can become one with an old one.** The name has only what tells those apart who are there when `learn` looks. With
  one array the label `array` is the same in all lines, so it is no part of the name. When a second array comes that has pools with the same
  names, each pool of the one is the same thing for us as that of the other. When their numbers are the same, as with `ok=1`, nobody hears of it when
  one of the arrays is gone. When they differ, somebody hears that two lines did not agree. But when one array is gone after that, the message is
  "Numbers again". And `learn` does not notice any of it: it says that there is nothing new. So whoever adds a second system of the same kind has to
  look at `thing_from`.
- When one single line has no label at all, `learn` leaves out all lines with this name, and says that they have no labels.
- An event that lasts for days looks like a system, and from one round nobody can know how often a line comes.
- **What is broken when the looks begin looks as if it had never been there.** So nobody hears of it. `learn` names it when a copy still has
  the number. The same is true for a source that gets a new name.
- A number that comes for the first time and is gone again while the book is away was never there for the book. So nobody hears of it.
- A line that nobody can read says of nobody that he was there. When `heat=31 C` comes from the very beginning, this heat was never there. The
  database refuses such a line, and that is told.
- When a system is replaced by another one, and the two differ only in a label with the word "version", they are one for `learn`. It says which
  label it left out, and how many things there would be with it.
- When a label says how something is, like `state=ok`, each state is a thing of its own, and somebody hears that one of them is gone. `learn`
  says so before, but not when one of them had two states in the same round.

What does not fit: a database that is not reached with web requests. The door stands in the way of HTTP. Our own facts stay in SQLite. That
is our own file, and nobody else has to have it.

**An app of its own.** The program is a library, too: `footprint_etl_app::start(Kit { … })`. The kit has the name of the app, the databases
that it knows, and the scripts that it knows with their rhythms. So an app for one place is a small program with its own list, and no copy
of this one.

**When a script is late** can be said for each script (`late_after_s`). Without it, it is after two of its rounds and a minute, or after
three rounds when it comes more often than once a minute.
One rule says how soon that can be: more than one round and the time that a round may take (half of it, and at most a minute). Until the
next round is over, the last one has to speak for the script. With less, a healthy script would have a gap in each round.
The same time says how old a number can be. So when one system is missing in an answer that came, its last number also counts for that long.

## The live screen

`show` is a program of its own that only reads what others wrote: the door's notes, the notebook and the book. So it can never slow down or
stop the collecting. It asks for the newest state once a second. It answers only on this computer and only to its own name, so that no page
from elsewhere can read it with somebody's browser. The page loads nothing from anywhere.

**Red wins:** whatever is wrong now is red wherever it is shown, and has its reason in words. **One cause is one trouble:** when a script
does not come, its missing numbers stand under it, and not beside it. A database that does not answer is a trouble of the database, and
not of each script that waits for it. What has not come so far, right after the beginning, is no trouble.
**What is over is over, and nothing else is:** when a script comes again, or the database answers again, what our last look said about that
silence is no news any more, and the page says that our next look reads it. So the notebook writes down when our last look was, and only
what came after that can be news. **And nothing is the cause of what was missing before it.** Each trouble has the time at which it was
noticed first. A script that does not come, a database that lets it wait and a closed door can only explain what began after the script
should have come again, counted from when its last lines came, and not from when the database answered. After a long wait the numbers are
too old already, so that is part of the wait until the next round. The same holds while a script is sending and its answer is not late.
Whoever was missing earlier keeps a line of its own, also when its whole source is missing by now. And whoever was not in an answer that
came is missing for another reason in any case. Some limits, each of them until our next look or a little longer. One that stops so shortly
before a silence that our looks did not miss it before, hangs under it until the script comes again. That is about two rounds and the time
between two looks. And the page keeps 30 rounds of each script. When more of them lie between two looks, which `setup` never writes, a pause
that is over can stay red until the next look. Who is missing for good while every answer is slow, or while a script is nearly always
sending, can look well for one look more. After a long wait for the database, the systems can be red for themselves once more between the
next round and our next look. And so they can while the first sending after a refusal waits for its answer.

What the page says, and whom it blames, stands in a file without any page in it (`app/src/show/page/says.js`). So it has stories of its
own that check it (`app/tests/page.mjs`), and planted mistakes like everything else. That the red gets onto the page is checked with a page
of paper (`app/tests/screen.mjs`), which has only what our script needs of a browser. Both need `node`.

What it does not have: the four answers of a person (ask again now, leave it alone, it is gone for good, I know about it), and the
flowchart of a look that went wrong. The rule for the answers, when they come: the loop never waits for a person. Only the sick source waits.

## What our other libraries could make easier

Nothing in them was changed. These are only notes for them.

**The engine, footprint-rust 0.2.0**
- A listener cannot say which kinds of events it wants. It gets all of them, about 140 in a look at four sources, and each one is
  built first. That is most of what our recorder costs.
- When one item of a batch fails and the others go on, the batch keeps only "nothing" for it, and not the error. And a crash in one item
  ends the whole batch. So each source here catches its own errors.
- An error of a run that nobody catches does not say in which step it was.
- The plan of a chart does not show the inner charts of a batch.
- There is no ready part for one short run, again and again, for ever. The timer, the notebook and the lock had to be built here.

**The flowchart lens, footprint-explainable-ui 0.38.0**
- A failed step that the walk has passed is green with a small cross. For failures it has to be red.
- It always opens at the first step, and there is no setting for another one.
- From a saved record it lights only the steps of the outer chart by itself. The draft gives it the inner ones.
- Inside an inner chart it does not join the branches of a decision again.
