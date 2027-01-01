# The judge

An independent check of the library, in another language. It makes a plan for an invented life of the program, works out by itself what
has to stand in every table, card and message, and what `health` has to say at each moment, lets the library live that life, and compares **everything that it can see, exactly**.

```text
plans.py   dice make a plan: systems, their answers, troubles, clocks, stops, sudden deaths
changes.py  the transforms: invents some, and works out by the rules 45 to 49 what has to come of them
laws.py    plays the plan by the written laws (../DESIGN.md), not by the code of the library
messages.py  the messages, word by word
health.py  what `health` has to say, asked each time that the program waits, and also while nobody looks
tables.py  the whole tables that must come out, made from periods of time, without any running sum
cards.py   the cards, single moments and connections that must come out, second by second where that is possible. Each question has a
           time of its own, and often the last look still speaks then
judge.py   runs ../world on the same plan and compares
words.py   its own list of the reasons, and whether each word of an answer or a message is explained

planted.py    the planted mistakes: a title, the place in the code, and what is wrong there
door.py       compares what two invented databases and their scripts see, with and without the door in between. It uses the real
              program, and none of our rules
mistakes.py   wakes one of them at a time, and asks the own checks and the judge whether they notice
```

Every run leaves its result in [`../results`](../results): `judged.txt` gets one line for each run, also for a bad one. Each result
names the sums of the code that it is about, so nobody can take an old result for a new one.

**What is real:** the library, SQLite, the flowchart engine, `kill -9`. **What is invented:** the time, the systems, the team.

**What it cannot see:** how a transform runs that is a program or a flowchart of an app (the invented ones are functions), the command line, the settings file, how a script is started and how its lines, numbers and times are read, how
a mail program is called, and time zones. The invented world hands over its lines directly. For all of that there are only the own
checks of the library and the program, and the planted mistakes that show whether they notice something.

**Rules, written before the first run**
1. Days below 1,000,000 are for finding mistakes. As many runs as needed. (At first this said "1 to 9,999". More were needed.)
2. Days 1,000,001 to 1,000,200 are the held-out ones. They run **once**, after the last change of the library and of the judge. The
   judge refuses to play them a second time. When the transforms came, these days were used up. So days 2,000,001 to 2,000,200 are the
   held-out ones for that version, with the same rule. Then the code went public, and some lengths of time in the invented days were
   changed. So for this version it is days 3,000,001 to 3,000,200.
3. Success: not one difference in any of the 200, and all planted mistakes noticed (`mistakes.py`).
4. When the two differ, the written law decides who is wrong. If there is no law yet, it is written down first.
