# Between your scripts and your InfluxDB

You have scripts that collect numbers and save them into InfluxDB, and a tool that reads them there. This puts footprint-etl in between.
**Your scripts, your database and your tool stay as they are.** Only one setting of a script changes: the address of its database.

```text
your script ──▶ footprint-etl ──▶ your InfluxDB ──▶ your tool, as before
                     │
                     └──▶ our own facts: a number, or the reason why there is none
```

- What the script sends goes on to your database **exactly as it came**, byte by byte, as soon as we have all of it. We add
  nothing and take nothing away.
- The script gets **the database's own answer**, also when it refuses something. When there is no answer, the connection ends, as it
  would without us.
- Your database comes first. We keep a copy for our own facts only after its answer has gone back to the script. Only when it lets
  the script wait for more than a second do we make the copy meanwhile, so that our facts go on.
- Our facts go into files of our own. Nothing of ours is ever written into your database.

## Get the program

It is ready for these computers. It needs `curl`, which a Mac and nearly every Linux server have, and nothing else.

| Computer | Name of the download |
|---|---|
| Linux, Intel or AMD (`uname -m` says `x86_64`) | `linux-x86_64` |
| Linux, ARM (`aarch64`) | `linux-arm64` |
| Mac with an M chip (`arm64`), macOS 13 or newer | `mac-arm64` |
| Mac with Intel (`x86_64`), macOS 13 or newer | `mac-x86_64` |

Linux means one with glibc 2.28 or newer: RHEL 8, Debian 10, Ubuntu 20.04 and what came after them, but not Alpine. Each package was tried
on AlmaLinux 8 and 9, Debian 12 and Ubuntu 22.04 (Intel) or Ubuntu 24.04 (ARM), and on macOS 15. Write the name of yours into the first line:

```bash
name=footprint-etl-0.1.1-linux-x86_64
page=https://github.com/footprintjs/footprint-etl/releases/download/v0.1.1
curl -fLO $page/$name.tar.gz -O $page/SHA256SUMS
```

Look whether it came whole. It has to say `OK` (on a Mac `shasum -a 256` in place of `sha256sum`):

```bash
grep $name SHA256SUMS | sha256sum -c
```

```bash
tar xzf $name.tar.gz && cd $name && export PATH="$PWD:$PATH"
```

On a Mac get it with `curl`, as above, and not with a browser. The program is not signed by Apple, and a Mac refuses to start what came
through a browser. To build it yourself: [`README.md`](README.md#try-it).

## Try it with an invented database

It needs `python3` for the invented database and the invented script. The database, `up` and the script each need a window of their own, and
in each one first `cd` into the folder of the program and the `export` from above:

```bash
cp -R app/example-door /tmp/etl-door && cd /tmp/etl-door && python3 database.py 18086 taken.lines
```

```bash
cd /tmp/etl-door && footprint-etl setup etl http://127.0.0.1:18086 disks=5
```

```bash
cd /tmp/etl-door && footprint-etl up etl/settings.json
```

```bash
cd /tmp/etl-door && DATABASE_URL=http://127.0.0.1:8087/from/disks python3 script.py disks 5
```

Open <http://127.0.0.1:8090>. After the first lines have come, let it learn what is in them:

```bash
cd /tmp/etl-door && footprint-etl learn etl/settings.json
```

Then end `up` with Ctrl-C and start it again with the same line (`up`, not `setup`). The door is closed for that moment, and a script that
comes just then cannot save.

Now cause some trouble in the folder `/tmp/etl-door`, and look at the page. It can take 20 seconds until it shows:

| Type this | What happens |
|---|---|
| `touch refuse` | the database refuses the login |
| `touch hang` | the database does not answer any more |
| `touch disks.half` | one system is not in the lines |
| `touch disks.stop` | the script does not come any more |

`rm` and the same name ends it again. At the end Ctrl-C in all windows, and delete `/tmp/etl-door`.

## With your own

Begin with **one script that matters little**, and if you can, with a test bucket. Read [what you should know
before](#what-you-should-know-before) first: while this does not run, that script cannot save.

1. Say where your database is, and how often the script runs, in seconds. The address is the one that stands in the script now, but only up to
   the port: `http://your-influxdb:8086`, and nothing after it. `disks` is a name that you choose. Do it in a place where `etl`, the folder
   that it makes, can stay. Not inside the folder of the program, because a new version brings a new one.

   ```bash
   footprint-etl setup etl http://your-influxdb:8086 disks=300
   ```

2. Start it. It has to run on the same computer as the scripts.

   ```bash
   footprint-etl up etl/settings.json
   ```

   It listens at the ports 8087 (for the scripts) and 8090 (the page), only for this computer. When it says that another program listens there
   already, write another port into `etl/settings.json`: `"listen"` is the one for the scripts, `"show"` the one for the page.

3. Write the new address into the settings of this script, in the place where the old one stands. Some scripts have a host and a port
   instead of one address. Then host and port are `127.0.0.1` and `8087`, and `/from/disks` has to stand in front of the path
   (`/from/disks/api/v2/write`). Without it everything still goes to your database, but there are no facts about it. `footprint-etl addresses
   etl/settings.json` shows it: `http://127.0.0.1:8087/from/disks`. The login, the organisation and the bucket stay as they are. When
   the login stands in the address (`http://name:word@...`), it stays there, too: `http://name:word@127.0.0.1:8087/from/disks`. Change it **only for the script**, and not for the whole computer, or your tool would read through us, too.

4. When the script has come once or twice, let footprint-etl learn what is in its lines, look over `etl/sources.json`, and start `up` again.
   Whoever comes at our next look after that is expected from then on. So start `up` soon after `learn`: a system that stops coming in
   between is not missed by anybody. While `up` starts again, the script cannot save. So do it right after it has come.
   When nothing comes, compare the name at the end of the address with the one in the settings: for a name that we do not know everything
   still goes to your database, but there are no facts about it.

   ```bash
   footprint-etl learn etl/settings.json
   ```

   **Read what it says.** Whoever is expected and does not come is a trouble, and you hear of it. So `learn` counts how the lines came so
   far, and tells you what it makes of that: who is expected, and after how long a number is too old. A number that one of your systems has
   never had, like the temperature of a disk without a sensor, is not missed there. **But what is broken already when `up` starts looks the
   same: as if it had never been there.** `learn` names the numbers that were there in an older copy and are not there any more. Look after
   those yourself. It also names everybody of whom you would have heard so far. And it says when two things could be one whose label has
   changed: only you can know that. (All this is newer than 0.1.1. And that version
   cannot go on with facts that a newer one has written: if you may want to go back, keep a copy of `etl/facts.db`, made
   while `up` does not run.)

   It cannot know everything from a few rounds. When a thing can end by itself, like an event, a session or a snapshot, write this in
   `etl/sources.json`, in place of `"things": {"learned": {}}`, and before you start `up`:

   ```json
   "things": {"come_and_go": {}}
   ```

   When lines come less often than their script, write beside `"things"` after how many seconds their numbers are too old, for example
   `"oldest_s": 4000` for lines that come once an hour. When that is longer than an hour, the copies of the lines have to stay as long:
   `"keep_s": 4000` in `"pass"` in `etl/settings.json`.

   When `up` has already run with `learned`, the source also needs a new `"name"` before it can have `come_and_go`. Otherwise it is refused,
   and until that is repaired the page stands still and there are no new facts. The lines still go to your database. You can use
   `learn` again at any time: what stands in the file stays as it is, but it says when some things have stopped coming, or when there is a new
   number.

   **When you add a second system of the same kind later, look at `"thing_from"` in `etl/sources.json`.** With one array the name of a pool can be
   only `["pool"]`, because nothing else was needed to tell the lines apart. When a second array has pools with the same names, both are one
   thing for us, and you may never hear that one of them is gone. `learn` does not notice this. Write the label in that tells the two
   apart, `["array", "pool"]`, and give the source a new `"name"`. With the old one the old names would be missed from then on. Then start `up` again.

   With **InfluxDB 3**, write the unit of the times into the address when your script lets you (`precision=second` or the like). Without it
   InfluxDB 3 guesses the unit from the length of the number. For the address `/api/v3/write_lp` we do the same. For the older ones
   (`/write`, `/api/v2/write`) we take billionths of a second, as InfluxDB 1 and 2 do.

5. Look at your tool. It has to show what it always showed.

6. **The next script:** write it into `"scripts"` in `etl/settings.json`, beside the first one, and start `up` again. (`setup` is only for
   the beginning.) Then go on with step 3. `footprint-etl addresses etl/settings.json` shows its new address, too.

   ```json
   "scripts": [{"name": "disks", "every_s": 300}, {"name": "clients", "every_s": 60}]
   ```

   A script is late after two of its rounds and a minute, or after three rounds when it comes more often than once a minute. When you want
   to hear it earlier or later, write it beside the script, in seconds: `"late_after_s": 500`. It has to be more than one round and a minute
   (a round and a half, when it comes more often than every two minutes). Leave some room above that for the time that the script itself and
   your database need. The same time counts for one single system that is missing while its script still comes: with a longer time you hear
   that later, too. (This is newer than 0.1.1. That version refuses the word.)

**Going back:** write the old address into the settings of the script again. That is all. Nothing in your database has to be repaired.
**To take it away:** first all old addresses, then end `up` (or take the service away, as its file says), and delete the two folders: the one
of the program and `etl`.

**So that it always runs:** `footprint-etl service etl/settings.json` shows the file with which the computer starts it by itself, also after
it was switched on again. It only shows it. Nothing is installed. The file
names the program where it is now, so put its folder into its final place first. On a Mac it begins when this user logs in, and not before.

## What you should know before

- **It is one more link in the chain.** While footprint-etl does not run, a script with our address cannot save anything. `up` starts the
  door again at once when it breaks, and the door does not depend on the rest of our program. But when the whole computer starts again,
  somebody or the computer's own service manager has to start `up`. Start it always as the same user, and not once with `sudo`: then our
  folder belongs to somebody else, and we can neither write our notes nor see whether the door is open.
- 64 requests go through at the same time. More than that wait for a moment. **Whoever has given us everything may leave:** we still send
  all of it on, however slow the line is. 64 more can be on their way like that. Only when even more than that have left and your database
  does not answer, a new request can wait until we have given up one of them (`limit_s`).
- We take the whole request first, and then we send it. So over a slow line a script with little patience (`timeout=6`) can hear "no answer"
  although its lines arrive, where it would have got one without us. Give such a script more time. When it sends the same lines again,
  your database has each point once, as long as the lines have their own times.
- **Memory:** a request is in memory about three times while it goes through. For a few thousand lines nobody notices that. Four requests
  of 60 MB at the same time need about 700 MB.
- A script waits a little longer for each answer. On one Mac it was about 13 thousandths of a second more
  ([`results/door.txt`](results/door.txt)).
- **When we are stopped in the middle of a request**, the script gets no answer, and nobody knows whether the database took it. That is
  the same as when a network breaks. Half of a request never counts as a whole one: the database sees that a part is missing. When you end `up` the normal way, requests that are on their way get 20 seconds to finish.
- One request may have 64 MB (`most_mb`), and when nothing at all moves for 300 seconds (`limit_s`), we give up. A larger one gets
  the answer 413 from us, and the page shows that we did not send it on. An answer of the database may have 256 MB. Larger ones do not
  come back, so read large amounts directly.
- A script that says nothing for 60 seconds in the middle of its request loses the connection. The answer comes in one piece, when all of it
  is there.
- The connection between your script and us is not encrypted, so the door only listens on this computer, and only to programs that call it
  `127.0.0.1` or `localhost`. A page in a browser gets the answer 403, and so does a script in a container that calls this computer by
  another name (`host.docker.internal`). To the database it is `https` when
  your address says so. When your database has a certificate that this computer does not know, name its file in `certificate`.
- When your computer sends all web requests through a proxy, the script must not do that for `127.0.0.1` (`NO_PROXY=127.0.0.1`).
  And the door itself does **not** use the proxy of your computer. When your database can only be reached through one, name it in `pass`:
  `"curl": {"command": ["/usr/bin/curl"], "settings": {"https_proxy": "http://proxy.example:3128"}}`. That is for an address with `https`. With `http`
  it has to be called `http_proxy`, and then the proxy can read the login, as it can without us. This was only tried with an invented proxy.
- When the disk is full, your database still gets everything, and our facts keep the last number with its own time until the script would be
  late. Only then they say that we could not write anything down.
- The login of the script goes through us to your database. We never write it down and never show it. The copies of the lines are files that
  only your user can read, and they go after an hour (`keep_s`). Of each script the newest one stays, and until the
  script would be late, all of them. Nobody keeps more than 10,000 copies or 256 MB of one script. When more than that comes at once,
  your database gets all of it, and our facts say "more came at once than we keep of it".
- The live screen shows the names of your systems and their numbers to everybody who is logged in on this computer. Nobody can change
  anything with it. Without `"show"` in the settings there is none.
- Lines that the script packs (`gzip`) go on as they are, but there are no facts about them, and the page says so. Some programs pack
  everything unless somebody tells them not to. Telegraf is one of them, as far as we know (`content_encoding = "identity"`).
- Lines without a label have no name to go by, and texts are not numbers. Both go to your database like everything else, but there are no
  facts about them.
- It was tested with invented databases, on Macs and on Linux. Nobody has tried it with a real InfluxDB so far, and it has not run for
  days without a pause.

## Ask it

```bash
footprint-etl then etl/settings.json 2026-12-31T20:30 disk_space north-1 free_gb
```

That gives the number of this moment, or why there is none. For each script there is also a source `database takes disks`: how many lines
the database took at the last round, and if it took none, why. All commands are in [`README.md`](README.md#the-commands).
