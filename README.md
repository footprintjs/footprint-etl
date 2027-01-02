# footprint-etl

A loop that asks systems for their numbers day and night, and writes down **for every moment a number, or the reason why there is
none**, with what was seen at that time. So the question "why is there nothing for Tuesday night?" has an answer that was written on
Tuesday night, and nobody has to guess it later: no person and no LLM.

Written in Rust. Each look is a flowchart of [footprint-rust](https://github.com/footprintjs/footprint-rust), and a recorder listens to
its calls. **A study, not a product:** everything was tested with invented systems, on Macs and on Linux.

There are two ways to use it:

- **It asks your systems itself**, with commands that you name. That is the rest of this page.
- **Your own scripts go on as they are**, and it stands between them and your database. Nothing that reads your database can see a
  difference, and there is a live screen. InfluxDB is ready: [`WITH-INFLUXDB.md`](WITH-INFLUXDB.md). For another one, see
  [Another database](#another-database).

## Try it

There are ready programs for Mac and Linux: [`WITH-INFLUXDB.md`](WITH-INFLUXDB.md#get-the-program). To build it yourself, you need Rust 1.88
or newer and SQLite 3.37 or newer. macOS 13 has it. On Ubuntu or Debian the package is `libsqlite3-dev`. Cargo
gets our flowchart engine by itself, in one exact version. The program is then `target/release/footprint-etl`, and the lines below call
it `footprint-etl`.

```bash
cargo build --release -p footprint-etl-app
```

The example has two invented systems: two disks, and clients that come and go.

```bash
cp -R app/example /tmp/etl-example
```

```bash
footprint-etl new /tmp/etl-example/settings.json
```

```bash
footprint-etl run /tmp/etl-example/settings.json
```

It looks every 2 seconds. In a second window, let the disks refuse the login for a while, and then ask for one number:

```bash
touch /tmp/etl-example/refused
```

```bash
footprint-etl card /tmp/etl-example/settings.json 2026-12-30T19:20 2026-12-30T19:22 disks one free
```

The answer is one card. From a real run, shortened:

```json
{
  "source": "disks", "system": "one", "number": "free", "what": "free space", "unit": "GB",
  "minutes_with_a_number": "0:10", "mean": 5.6, "lowest": 5, "highest": 6,
  "minutes_without_a_number": {"refused": "0:10"},
  "gaps": [{"from": "2026-12-30T19:21:06-06:00", "until": "2026-12-30T19:21:16-06:00", "why": "refused", "means": "it refused us",
            "first_look": {"kind": "said_refused", "tries": 1, "failed": 1, "waited_ms": 11}}],
  "adds_up": true
}
```

`adds_up` is the card's own check: the time with a number, the time without one and the time that nobody can know are together exactly
the time that was asked for.

## The commands

| Command | What it does |
|---|---|
| `new` | begin the empty files. It never replaces a file that is there |
| `check` | ask each source once, save nothing, and say what came, what is missing and why, and how many lines were not used. Ends with 1 when a number is missing |
| `run` | look again and again, until Ctrl-C or `kill` |
| `card` | one period of one source, system or number |
| `then` | one moment: the number, or why there is none |
| `connect` | which system in another source belongs to this one, by its name or by the time of a change, and how sure that is |
| `health` | does it look, does it run at all, did somebody stop it, how long ago was its last sign of life, and what is wrong right now? Ends with 1 when it does not look, so another program can watch it. A sudden end shows at once, also when the next look is hours away |
| `forget` | delete what is older than a time, by whole hours, and say from when on everything is kept. A time after the last look is refused |
| `setup`, `up`, `learn`, `addresses`, `service`, `pass`, `show` | for standing between your scripts and your database: [`WITH-INFLUXDB.md`](WITH-INFLUXDB.md) |
| `words` | what all the fields and words in the answers and the messages mean, for an LLM or a screen |

## Change the numbers on the way: the transform

Between asking and saving, a source can have a list of transforms. In the flowchart they are a subflow of their own, one step for each,
so a screen can show them. They run inside each look, and not over a pile of data afterwards.

**The ready one** makes a number out of others of the same line, each times a factor. The example says "used = total - free":

```json
"values": [{"name": "free", "what": "free space", "unit": "GB"}, {"name": "used", "made": true, "what": "used space", "unit": "GB"}],
"reads": [{"name": "total"}],
"transforms": [{"compute": {"used": {"total": 1, "free": -1}}}]
```

`made`: the source does not give it, a transform does. `reads`: what is only read for the transforms and never saved.

**Your own** is a program in any language. It gets one line of JSON for each line of the answer, and prints the lines that count from now
on. This one turns Fahrenheit into Celsius:

```python
import json, sys
for text in sys.stdin:
    line = json.loads(text)
    if line["values"].get("heat") is not None:
        line["values"]["heat"] = round((line["values"]["heat"] - 32) * 5 / 9, 1)
    print(json.dumps(line))
```

```json
"transforms": [{"program": {"command": ["/usr/bin/python3", "celsius.py"], "limit_ms": 500}}]
```

A line looks like this: `{"thing": "one", "at_ms": 1798621200000, "values": {"heat": 98.6}}`. A value that is not there is missing, and
one that cannot be read is `null`. A number that many languages would round comes as a text. The program is started once for each
answer, and gets no settings of ours. When it gives other names than it got, for example one sum for all, it needs `"new_names": true`.
Without it nothing is saved under such a name, and the reason says so. A line with `why` instead of numbers is a word of the source, for
example `said_refused`. Your program can read it, but it cannot change it.
In Rust, your own can also be a function (`Transform`) or a flowchart (`Step::flow`).

**What a transform loses is not blamed on the source.** We compare what comes out with what went in. Whoever has no line then that
counts has the reason `transform_left_out`, a number that is gone has `transform_gave_none`, and when the transform breaks, its source
has no numbers at this look, with the reason why it broke. One exception: when lines of the source about one thing did not agree about
some value already, we can take a disagreement that your transform makes about another value of it for one of the source.

**An old number does not look new.** The times belong to the source. A line can only keep a time that its name came with. If it comes
back with another one, it gets the oldest of them. The same when it comes back without a time, except when it is a line that came
without one and says what it said. So when there are several lines about one thing, give each its `at_ms` back exactly as it came, or
their numbers can get lost.

**When your program counts, it has to count the names and not the lines.** With lines that come through our door (`arrives`), one system can have a
line more for a moment: as long as a round goes on, a number that has not come in it yet still has its line from the round before.

When only some of the lines about one thing have a time, and your program changes a number in a line without one, all numbers of that
line can get lost: we cannot see which line it came from. `compute` has no such trouble.

In three places we have to trust your program: when it writes a number under another value, when it writes the time of one line of a
thing on a number of another line of it, and when it gives a new name a time. Give a sum the oldest `at_ms` of its parts. Without one it
gets the oldest of the whole answer.

What it cannot do yet: put numbers of two sources together, look at earlier numbers (a difference to the last look, a mean of an hour),
or add a fixed number in `compute`. Your own program can do any of that by itself, but then we cannot check it. We also cannot know whether
the number it gives is right, or whether a sum has all its parts. [`DESIGN.md`](DESIGN.md) has all limits.

## Two layers

- [`library/`](library) knows no app: the time line, the reasons, the small database, the flowchart of a look, messages, cards and
  connections.
- [`app/`](app) is the command line around it. What one app looks at is one settings file. See
  [`app/example/settings.json`](app/example/settings.json).

A system is anything that a command can ask. The command prints lines in the format of InfluxDB (`disk,name=one free=812i`), and it may
say with its last number why it has nothing (`"exit_codes": {"3": "said_refused"}`). Apart from the names of the systems, no text from
a script is ever saved or shown, because it can hold a password.

It was built on a Mac. On Linux (Ubuntu 24.04) the checks run at each change, with the real program and real scripts. Nobody has let it run
there for days, and the speed was measured only on the Mac.

Three ways to say who has to come:

- **a fixed list** (`listed`): everybody on it has to have all numbers
- **learned** (`learned`): whoever came is expected from then on, with the numbers that it has had. What your own program makes of them
  (`transform`) is expected of everybody. Whoever left for good goes on the list `gone`. When it is taken off
  that list, it is expected again as soon as it comes
- **things that come and go** (`come_and_go`): only the biggest get rows, but everybody is added up for each hour, so no question about
  them ends in a guess. `{"come_and_go": {}}` keeps a row for everybody. Nobody is missed, so it is right for events, sessions and jobs

### Another database

The library knows no database. What is special about one stands in an adapter behind one interface,
[`Database`](library/src/database/mod.rs): which request saves something, and what its lines say. InfluxDB is the
[first adapter](library/src/adapters/influx), and the only one for a real database. It works for databases that scripts reach with web
requests.

### An app of your own

The command line is a library, too. A small program can give it another name, other databases, and a list of scripts that it knows:
[`app/examples/own_app`](app/examples/own_app) is one, with an invented database. The checks run it from `setup` to the live screen.

## Good to know

- **It does not need its window.** The looks go on when it is closed (`nohup footprint-etl run … &`) and when its screen stands still. A shell
  switches Ctrl-C off for a program that a script starts with `&`. Then `kill` with its number ends it, and that is a stop like any other.
- **When a script ends well, that was its whole answer.** With the script everything ends that it had started. A helper in a session of
  its own lives on, and when it holds the output open, each look takes as long as the time limit.
- **No line gets lost without a word.** Of several lines about the same system the newest counts. When they carry the same time, or none,
  and say different things, the system has no number: "two of its lines did not agree". Lines that nobody could use are counted:
  `not_used`, on each card about a whole source.
- **A card ends at this moment.** A look speaks until the next one is due, but what has not come yet stands under `not_yet`. When our
  program has ended and the time of its last look is over, all that comes after it stands under `after_the_last_look`, until somebody
  starts it again.
- **When somebody sets the clock of the computer right**, the hours before that get their right names at once, back to the last start of
  the computer. Only messages, and the troubles in `health`, keep the time that the clock showed when the trouble began. So the message
  about its beginning and the one about its end name the same moment.
- **When the computer starts again with a clock that shows less than before**, nobody can know which of the two clocks was wrong. So what
  was before that start keeps the names that it had at the last look. Hours from before can then seem to lie ahead of now, in cards and
  in `saved_until`. With the next look somebody gets a message. When the new clock has reached those hours, a card says for them
  `the_clock_showed_twice`, and until then the time between now and them can stand under `the_clock_never_showed`.
- **A source that refuses us is asked less and less often**, down to once an hour, so that no login gets locked. When you have repaired
  the login, stop the program and start it again. Then it asks right away.
- **Messages** go into a file (`tell.file`) or to a program of yours (`tell.program`), each as one line of JSON. The program has
  `tell.limit_s` seconds for one message, 60 if you say nothing. A look waits for it a fifth of its pace, and never more than two
  seconds. That has to fit into the pace together with the calls, or `footprint-etl` refuses to start. The source, the system and the number
  stand in fields of their own, and in the text a name with one of our signs in it (`/ ; ( ) "`) stands in quotes.
- **A message goes out again, with the same `id`, until your program for it ends well.** So it should do that as soon as the message is
  out. The `id` is made from what the message says. Whoever gathers the messages of several collectors has to keep them apart.
- **What you take out of the settings is not gone.** You can still ask for what was saved about it.
- **The notebook** is the file next to the database (`facts.db.notes`). When somebody deletes it while the program runs, the program
  writes a new one at once. Without it nothing that was saved gets lost, and the database still knows who is missing and since when. It
  also knows whether somebody stopped the program, unless it was away itself at that moment. But messages that had not gone out are lost,
  and nobody knows any more who was told, so a trouble can be told twice. When both messages are about the same ones, they have the same
  `id`.
- **In a program of your own:** nobody there may ignore the end of children (`SIGCHLD`) or wait for just any child, or we never hear how
  a script ended. `footprint_etl::door::system::hear_the_children()` puts the first one right.

## How it is tested

| What | Where |
|---|---|
| Its own checks, some with the real program, real scripts and a real sudden end | `cargo test --workspace` |
| A judge in Python that knows what was invented, works out all tables, cards and messages by itself, and compares them exactly. It cannot see the command line, or how the lines of a script are read. For those there are only the own checks | [`judge/`](judge/README.md), [`results/judged.txt`](results/judged.txt) |
| One check that needs none of our rules. The script says when it was asked, so "what was so long ago?" has only one right answer, whatever somebody did to the clock | [`library/src/card/so_long_ago.rs`](library/src/card/so_long_ago.rs) |
| Can anybody tell whether we stand between a script and its database? The same requests go to two invented databases, once directly and once through the real program. What the databases got and what the scripts heard is compared byte by byte, also while the program is killed again and again | [`judge/door.py`](judge/door.py), [`results/door.txt`](results/door.txt) |
| Planted mistakes: does anybody notice when the library is wrong? | [`results/mistakes.txt`](results/mistakes.txt) |
| What a look costs, next to our first try in JavaScript (that try is not in this repo) | [`results/measured.txt`](results/measured.txt), and for the transforms [`results/measured-transforms.txt`](results/measured-transforms.txt) |

[`DESIGN.md`](DESIGN.md) has the rules, the root of each mistake that was found, and the limits.
