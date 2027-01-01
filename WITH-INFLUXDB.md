# Between your scripts and your InfluxDB

You have scripts that collect numbers and save them into InfluxDB, and a tool that reads them there. This puts footprint-etl in between.
**Your scripts, your database and your tool stay as they are.** Only one setting of a script changes: the address of its database.

```text
your script ──▶ footprint-etl ──▶ your InfluxDB ──▶ your tool, as before
                     │
                     └──▶ our own facts: a number, or the reason why there is none
```

- What the script sends goes on to your database **exactly as it came**, byte by byte, and at once. We add nothing and take nothing away.
- The script gets **the database's own answer**, also when it refuses something. When there is no answer, the connection ends, as it
  would without us.
- Your database comes first. We keep a copy for our own facts only after its answer has gone back to the script. Only when it lets
  the script wait for more than a second do we make the copy meanwhile, so that our facts go on.
- Our facts go into files of our own. Nothing of ours is ever written into your database.

## Try it with an invented database

Build the program first ([`README.md`](README.md#try-it)). Then, each in a window of its own:

```bash
cp -R app/example-door /tmp/etl-door && cd /tmp/etl-door && python3 database.py 18086 taken.lines
```

```bash
cd /tmp/etl-door && footprint-etl setup etl http://127.0.0.1:18086 disks=5 && footprint-etl up etl/settings.json
```

```bash
cd /tmp/etl-door && DATABASE_URL=http://127.0.0.1:8087/from/disks python3 script.py disks 5
```

Open <http://127.0.0.1:8088>. After the first lines have come, let it learn what is in them. Then end `up` with Ctrl-C and start it
again. The door is closed for that moment, and a script that comes just then cannot save:

```bash
cd /tmp/etl-door && footprint-etl learn etl/settings.json
```

Now cause some trouble, and look at the page: `touch refuse` (the database refuses the login), `touch hang` (it does not
answer any more), `touch disks.half` (one system is not in
the lines), `touch disks.stop` (the script does not come any more). `rm` ends it again.

## With your own

Begin with **one script that matters little**, and if you can, with a test bucket.

1. Say where your database is, and how often each script runs, in seconds. The address is the one that stands in the scripts now.

   ```bash
   footprint-etl setup etl http://your-influxdb:8086 disks=300
   ```

2. Start it. It has to run on the same computer as the scripts.

   ```bash
   footprint-etl up etl/settings.json
   ```

3. Write the new address into the settings of this script, in the place where the old one stands. `footprint-etl addresses
   etl/settings.json` shows it: `http://127.0.0.1:8087/from/disks`. The login, the organisation and the bucket stay as they are. When
   the login stands in the address (`http://name:word@...`), it stays there, too: `http://name:word@127.0.0.1:8087/from/disks`. Change it **only for the script**, and not for the whole computer, or your tool would read through us, too.

4. When the script has come once or twice, let footprint-etl learn what is in its lines, look over `etl/sources.json`, and start `up` again.
   When nothing comes, compare the name at the end of the address with the one in the settings: for a name that we do not know everything
   still goes to your database, but there are no facts about it.

   ```bash
   footprint-etl learn etl/settings.json
   ```

5. Look at your tool. It has to show what it always showed. Then take the next script.

**Going back:** write the old address into the settings of the script again. That is all. Nothing in your database has to be repaired.

**So that it always runs:** `footprint-etl service etl/settings.json` shows the file with which the computer starts it by itself, also after
it was switched on again. It only shows it. Nothing is installed.

## What you should know before

- **It is one more link in the chain.** While footprint-etl does not run, a script with our address cannot save anything. `up` starts the
  door again at once when it breaks, and the door does not depend on the rest of our program. But when the whole computer starts again,
  somebody or the computer's own service manager has to start `up`.
- 64 requests go through at the same time. More than that wait for a moment. A script that gives up on a database that hangs keeps its place
  for 10 more seconds.
- A script waits a little longer for each answer. On one Mac it was 15 to 20 thousandths of a second more
  ([`results/door.txt`](results/door.txt)).
- **When we are stopped in the middle of a request**, the script gets no answer, and nobody knows whether the database took it. That is
  the same as when a network breaks. Half of a request never counts as a whole one: the database sees that a part is missing. When you end `up` the normal way, requests that are on their way get 20 seconds to finish.
- One request may have 64 MB (`most_mb`), and the database has 300 seconds for one answer (`limit_s`). A larger one gets the
  answer 413 from us, and the page shows that we did not send it on.
- The connection between your script and us is not encrypted, so the door only listens on this computer, and only to programs that call it
  `127.0.0.1` or `localhost`. A page in a browser gets the answer 403. To the database it is `https` when
  your address says so. When your database has a certificate that this computer does not know, name its file in `certificate`.
- When your computer sends all web requests through a proxy, the script must not do that for `127.0.0.1` (`NO_PROXY=127.0.0.1`).
- The login of the script goes through us to your database. We never write it down and never show it. The copies of the lines are files that
  only your user can read, and they go after an hour (`keep_s`). Those of the last round
  of each script stay.
- The live screen shows the names of your systems and their numbers to everybody who is logged in on this computer. Nobody can change
  anything with it. Without `"show"` in the settings there is none.
- Lines that the script packs (`gzip`) go on as they are, but there are no facts about them, and the page says so.
- Lines without a label have no name to go by, and texts are not numbers. Both go to your database like everything else, but there are no
  facts about them.
- It was tested with invented databases, on one Mac. Nobody has tried it with a real InfluxDB so far.

## Ask it

```bash
footprint-etl then etl/settings.json 2026-12-31T20:30 disk_space north-1 free_gb
```

That gives the number of this moment, or why there is none. For each script there is also a source `database takes disks`: how many lines
the database took at the last round, and if it took none, why. All commands are in [`README.md`](README.md#the-commands).
