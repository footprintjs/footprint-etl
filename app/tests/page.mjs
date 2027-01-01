// Whom does the page blame? Each story is what /now says, and the page has to say who it was. Run by page.rs.
import assert from 'node:assert/strict';
import { AFTER, BEFORE, file, gone, legend, listed, load, play, round, saved, script, world } from './world.mjs';

const page = new Function(`${file('says.js')}\nreturn { tell: (n, l) => { now = n; legend = l; }, scriptSays, sourceAnswer, doorSays, baseSays, collectorSays, troubles, isBad, count, long, upper };`)();

const AT = Date.parse('2027-01-01T10:20:30.000Z') / 1000;
const sumOf = (all) => all.reduce((n, one) => n + one[2], 0);
/** Everything that is red, in few words. */
function red(change) {
  const its = world(change);
  page.tell(its, legend);
  const { list, count, all } = page.troubles();
  const boxes = [...its.scripts.filter(page.isBad).map((s) => s.name), ...(its.door && page.doorSays().bad ? ['door'] : []), ...(its.door && page.baseSays().bad ? ['base'] : []), ...(page.collectorSays().bad ? ['looks'] : []), ...its.sources.filter((s) => page.sourceAnswer(s).bad).map((s) => s.name)];
  return { boxes: boxes.join(' '), who: list.map((one) => one.who).join(', '), what: list.map((one) => one.what).join(' | '), count, all };
}
const stories = {
  'all is well'() {
    const { boxes, count, all } = red({});
    assert.deepEqual([boxes, count, all], ['', 0, 'Everything comes and goes as it should']);
    assert.equal(page.baseSays().text, 'took the last 10 lines in 7 ms');
  },
  'at the beginning nothing is red'() {
    const { boxes, all } = red({ scripts: [script({ state: 'waiting', rounds: [], silent_s: null })], sources: [load({ troubles: 1, came: gone('nothing_yet') }), saved({ came: null })], troubles: 0 });
    assert.deepEqual([boxes, all], ['', 'Waiting for the first script']);
    assert.equal(page.baseSays().text, 'nothing has gone to it so far');
  },
  'packed lines are no trouble'() {
    assert.equal(red({ sources: [load({ came: { why: 'packed', means: 'packed', seen: { kind: 'packed' } } }), saved()] }).boxes, '');
  },
  'a script that stopped is one trouble, and its numbers hang under it'() {
    for (const [state, says] of [['late', /^nothing for 20 minutes\. It should come every 5 minutes\. 1 thing is missing/], ['never', /^it has never come.*new address may not be in its settings\. 1 thing is missing/]]) {
      const all = red({ scripts: [script({ state, silent_s: 1200, rounds: state === 'never' ? [] : [round()] })], sources: [load({ troubles: 1, came: gone('old') }), saved({ troubles: 1, came: gone('old') })], troubles: 2, the_first_of_them: [listed('load', 'old', AT)] });
      assert.deepEqual([all.boxes, all.who, all.count, all.all], ['disks load saved', 'disks', 1, '1 trouble'], state);
      assert.match(all.what, says);
    }
  },
  'when the door is closed it is only the door'() {
    const all = red({ door: { open: false, listen: 'here', database: 'there' }, scripts: [script({ state: 'closed', silent_s: 900 })], sources: [load({ troubles: 1, came: gone('door_closed') }), saved({ troubles: 1, came: gone('door_closed') })], troubles: 2 });
    assert.deepEqual([all.boxes, all.who, all.count], ['door load saved', 'The door', 1]);
  },
  'a door without a sign of life is one trouble, whatever our facts say'() {
    const its = { scripts: [script({ state: 'hidden' })], sources: [load({ troubles: 1, came: gone('door_closed') }), saved({ troubles: 1, came: gone('door_closed') })], troubles: 2 };
    const hangs = red({ ...its, door: { open: true, no_sign: true, cannot_write: false } }), full = red({ ...its, door: { open: true, no_sign: true, cannot_write: true } });
    assert.deepEqual([hangs.boxes, hangs.who, hangs.count, full.boxes, full.who, full.count], ['door load saved', 'The door', 1, 'door load saved', 'The door', 1]);
    assert.match(hangs.what, /no sign of life/);
    assert.match(full.what, /could not write it down\. Is the disk full/);
    assert.deepEqual([hangs, full].map(() => page.doorSays().text), Array(2).fill('open, but it cannot write down what comes'));
  },
  'a folder that we may not see is the door, too'() {
    const all = red({ door: { open: false, hidden: true, listen: 'here', database: 'there' }, scripts: [script({ state: 'hidden' })], sources: [load({ troubles: 1, came: gone('not_noted') })], troubles: 1 });
    assert.deepEqual([all.boxes, all.who, all.count], ['door load', 'The door', 1]);
    assert.match(all.what, /belongs to somebody else/);
  },
  'what we could not write down is no fault of the script'() {
    const all = red({ scripts: [script({ state: 'late', silent_s: 900 })], sources: [load({ troubles: 1, came: gone('not_noted') }), saved({ troubles: 1, came: gone('not_noted') })], troubles: 2 });
    assert.deepEqual([all.who, all.count], ['The door', 1]);
    assert.match(all.what, /could not write it down: disks/);
  },
  'a database that hangs is one trouble, and only there'() {
    const all = red({ scripts: [script({ state: 'hangs', waits: 2, waits_s: 300 })], sources: [load({ troubles: 1, came: gone('no_answer_yet') }), saved({ troubles: 1, came: gone('no_answer_yet') })], troubles: 2 });
    assert.deepEqual([all.boxes, all.who, all.count], ['base load saved', 'Your InfluxDB', 1]);
    assert.match(all.what, /has not answered disks for 5 minutes.*1 thing is missing/);
    assert.equal(page.sourceAnswer(load({ came: gone('no_answer_yet') })).text, 'the database has not answered so far');
  },
  'a refusal is at the script and the database, and our own failure at the door'() {
    const refused = { rounds: [round({ not_taken: 2, lines: 0, means: 'it refused the login' })], state: 'trouble' };
    assert.deepEqual([red({ scripts: [script(refused)] }).boxes, red({ scripts: [script(refused)] }).what], ['disks base', 'it refused the login']);
    const ours = { ...refused, rounds: [round({ not_taken: 2, means: 'we could not send it on', ours: true })] };
    assert.equal(red({ scripts: [script(ours)] }).boxes, 'disks door');
    const partly = red({ scripts: [script({ state: 'partly', rounds: [round({ not_taken: 1, means: 'too much to do' })] })] });
    assert.deepEqual([partly.boxes, partly.what], ['disks base', '10 lines taken, but 1 of 2 sendings were not: too much to do']);
  },
  'whoever has come again is no trouble until our next look'() {
    const all = red({ scripts: [script({ is_back: true })], sources: [load({ troubles: 1, came: gone('old') }), saved()], troubles: 1 });
    assert.deepEqual([all.boxes, all.count], ['', 0]);
  },
  'a database that has answered only now has no new numbers'() {
    const all = red({ scripts: [script({ is_held: true })], sources: [load({ troubles: [['old', AFTER, 3]], came: { value: 0 } }), saved()], troubles: 3 });
    assert.deepEqual([all.boxes, all.count], ['', 0]);
    assert.match(page.sourceAnswer(load({ troubles: [['old', AFTER, 3]], came: { value: 0 } })).text, /answered only now/);
    page.tell(world({ scripts: [script({ is_back: true })] }), legend);
    assert.match(page.sourceAnswer(load({ troubles: [['old', AFTER, 3]], came: { value: 0 } })).text, /come again/);
  },
  'whoever is sending right now has come, and nothing is taken so far'() {
    const sending = script({ waits: 1, waits_s: 1 }), old = { troubles: [['old', AFTER, 3]], came: { value: 0 } };
    const all = red({ scripts: [sending], sources: [load(old), saved()], troubles: 3 });
    assert.deepEqual([all.boxes, all.count], ['', 0]);
    assert.match(page.sourceAnswer(load(old)).text, /^it is sending right now/);
    assert.deepEqual([sending, script({ state: 'waiting', rounds: [], waits: 1 }), script()].map(page.scriptSays), ['it is sending right now', 'it is sending right now', '10 lines taken, just now']);
    // While the newest round goes on, its answer is not known. So that is what the page says, and not that nothing has come.
    assert.deepEqual(page.sourceAnswer(saved({ came: gone('nothing_yet') })), { none: true, text: 'no new whole round' });
  },
  'a script is blamed only for its own source'() {
    const ours = script({ name: 'clients', state: 'trouble', rounds: [round({ not_taken: 2, means: 'we could not send it on', ours: true })] }), late = script({ name: 'clients', state: 'late', silent_s: 900 });
    for (const [other, kind] of [[ours, 'not_kept'], [late, 'old']]) {
      const all = red({ scripts: [script(), other], sources: [load({ troubles: [[kind, AFTER, 1]], came: { value: 2 } }), saved()], troubles: 1, the_first_of_them: [listed('load / c', kind, AFTER)] });
      assert.deepEqual([all.who, all.count], ['clients, load / c', 2]);
    }
  },
  'a closed door is over, too, when the script has come again'() {
    assert.equal(red({ scripts: [script({ is_back: true })], sources: [load({ troubles: 1, came: gone('door_closed') }), saved({ troubles: 1, came: gone('door_closed') })], troubles: 2 }).count, 0);
  },
  'nothing is the cause of what was missing before it'() {
    // One is missing for itself, and then something happens to all the others.
    const c = (since) => [listed('load / c', 'old', since)];
    const silences = [[{ state: 'late', silent_s: 900 }, 'disks'], [{ state: 'never', rounds: [] }, 'disks'], [{ state: 'hangs', waits: 1, waits_s: 90 }, 'Your InfluxDB'], [{ state: 'closed' }, 'The door', { open: false }], [{ state: 'hidden' }, 'The door', { open: true, no_sign: true }], [{ is_back: true }, ''], [{ is_held: true }, ''], [{ waits: 1, waits_s: 1 }, ''],
      [{ state: 'trouble', is_held: true, rounds: [round({ not_taken: 2, means: 'it did not answer' })] }, 'disks']];
    for (const [change, who, door = { open: true }] of silences) {
      const of = (since, more = []) => red({ door, scripts: [script(change)], sources: [load({ troubles: [['old', since, 1], ...more], came: { value: 2 } }), saved()], troubles: 1 + sumOf(more), the_first_of_them: c(since) });
      const own = of(BEFORE), its = of(AFTER), both = of(BEFORE, [['old', AFTER, 2]]);
      const name = JSON.stringify(change), and = (text) => [who, text].filter(Boolean).join(', ');
      assert.deepEqual([own.who, own.count], [and('load / c'), who ? 2 : 1], name);
      assert.deepEqual([its.who, its.count], [who, who ? 1 : 0], name);
      assert.deepEqual([both.who, both.count], [and('load / c'), who ? 2 : 1], name);
      assert.match(own.what, change.state && change.state !== 'trouble' ? /it was missing before that, for a reason of its own/ : /it is too old/, name);
      assert.ok(own.boxes.split(' ').includes('load') && both.boxes.split(' ').includes('load'), name);
      if (['late', 'never', 'hangs', 'trouble'].includes(change.state)) assert.deepEqual([own, its, both].map((one) => /(\d) things? (is|are) missing/.exec(one.what)?.[1]), [undefined, '1', '2'], name);
    }
    // How it goes with the database is about its rounds alone. So there the cause is never somebody else's.
    for (const [change, who, door = { open: true }] of silences) {
      const all = red({ door, scripts: [script(change)], sources: [load(), saved({ troubles: [['old', BEFORE, 1]], came: gone('old') })], troubles: 1, the_first_of_them: [{ ...listed('saved / disks', 'old', BEFORE), source: 'saved' }] });
      assert.equal(all.who, who, JSON.stringify(change));
    }
    // Without any round from before nobody can know better.
    assert.equal(red({ scripts: [script({ state: 'never', rounds: [], was_due: null })], sources: [load({ troubles: [['never_came', 1, 1]], came: gone('never_came') })], troubles: 1, the_first_of_them: [listed('load', 'never_came', 1)] }).who, 'disks');
  },
  'no silence is the cause of what is not in an answer'() {
    for (const change of [{ state: 'late', silent_s: 900 }, { state: 'hangs', waits: 1, waits_s: 90 }, { is_back: true }]) {
      const all = red({ scripts: [script(change)], sources: [load({ troubles: [['not_there', AFTER, 1]], came: { value: 2 } }), saved()], troubles: 1, the_first_of_them: [listed('load / c', 'not_there', AFTER)] });
      assert.match(all.who, /load \/ c$/, JSON.stringify(change));
    }
    // And we ourselves still cannot write anything down.
    const ours = red({ scripts: [script({ is_back: true })], sources: [load({ troubles: 1, came: gone('not_noted') }), saved()], troubles: 1 });
    assert.deepEqual([ours.boxes, ours.who], ['door load', 'The door']);
  },
  'a refusal is not the cause of what got too old'() {
    // Neither for a script that comes, nor for one that is sending again right now.
    for (const change of [{}, { waits: 1, waits_s: 1 }]) {
      const all = red({ scripts: [script({ state: 'trouble', rounds: [round({ not_taken: 2, means: 'it refused the login' })], ...change })], sources: [load({ troubles: [['old', AFTER, 1]], came: { value: 2 } }), saved()], troubles: 1, the_first_of_them: [listed('load / c', 'old', AFTER)] });
      assert.deepEqual([all.who, all.count], ['disks, load / c', 2]);
    }
  },
  'what we could not send on is one trouble with all that it lacks'() {
    const large = [script({ state: 'trouble', rounds: [round({ not_taken: 2, means: 'we could not send it on', ours: true })] })];
    const all = red({ scripts: large, sources: [load({ troubles: [['not_kept', AFTER, 1]], came: { value: 2 } }), saved()], troubles: 1, the_first_of_them: [listed('load / c', 'not_kept', AT)] });
    assert.deepEqual([all.who, all.what, all.count], ['disks', 'we could not send it on. 1 thing is missing in our facts because of it', 1]);
    assert.equal(red({ scripts: large, sources: [load({ troubles: 1, came: gone('not_kept') }), saved()], troubles: 1 }).count, 1);
  },
  'more than we keep is told at the door, and with its own words'() {
    const all = red({ sources: [load({ troubles: 1, came: gone('not_kept') }), saved()], troubles: 1 });
    assert.deepEqual([all.boxes, all.who, all.what], ['door load', 'The door', 'there was too much to keep: disks']);
    const one = red({ sources: [load({ troubles: [['not_kept', AFTER, 1]], came: { value: 2 } }), saved()], troubles: 1, the_first_of_them: [listed('load / c', 'not_kept', AT)] });
    assert.equal(one.what, 'there was too much to keep, since 10:20:30');
  },
  'before our first look nothing is red'() {
    for (const why of ['nobody_asked_yet', 'before_the_first_look']) assert.deepEqual([red({ sources: [load({ came: { why, means: why } })] }).boxes, page.sourceAnswer(load({ came: { why, means: why } })).text], ['', 'not looked at yet']);
  },
  'of all that wait, the longest time counts'() {
    const two = [script({ state: 'hangs', waits: 1, waits_s: 30 }), script({ name: 'clients', state: 'hangs', waits: 1, waits_s: 90 })];
    assert.match(red({ scripts: two }).what, /disks, clients for 90 seconds/);
  },
  'one thing that is missing has its own line, and what is calm has none'() {
    const first = (kind) => [listed('load / b', kind, AT)];
    const all = red({ sources: [load({ troubles: 1, came: { value: 2 } }), saved()], troubles: 1, the_first_of_them: first('not_there') });
    assert.deepEqual([all.boxes, all.who, all.what, all.count], ['load', 'load / b', 'it is not there, since 10:20:30', 1]);
    assert.equal(red({ the_first_of_them: first('nothing_yet') }).count, 0);
  },
  'more than are listed are counted'() {
    const all = red({ sources: [load({ troubles: 5, came: { value: 1 } }), saved()], troubles: 5 });
    assert.deepEqual([all.who, all.what, all.count], ['And more', '5 other troubles', 5]);
  },
  'when nobody looks, the page says so'() {
    for (const [collector, says] of [[{ looks: false, runs: false }, 'it does not run'], [{ looks: false, runs: true }, 'it runs, but it does not look'], [{ looks: false, stopped_by_somebody: true }, 'somebody has stopped it'], [{ looks: true, unreadable: 'x' }, 'our notes cannot be read: x']]) {
      const all = red({ collector });
      assert.deepEqual([all.boxes, all.who, all.what], ['looks', 'Our looks', says]);
    }
  },
  'lines that nobody could use are told'() {
    page.tell(world({}), legend);
    assert.equal(page.sourceAnswer(load({ came: { value: 3, not_used: 1 } })).text, '3 of 3 came, 1 line not used');
    assert.equal(page.sourceAnswer(load({ troubles: 3, came: { value: 0, not_used: 3 } })).text, '0 of 3 came, 3 missing');
    assert.equal(page.sourceAnswer(load({ expected: null, came: { value: 1, not_used: 0 } })).text, '1 thing came');
  },
  'without a door there is nothing about it'() {
    assert.equal(red({ door: null, scripts: [], sources: [load({ script: null })] }).count, 0);
  },
  'numbers and times are words'() {
    assert.deepEqual([page.count(1, 'line', 'lines'), page.count(2500, 'line', 'lines'), page.long(119), page.long(120), page.long(7200), page.upper('ab')], ['1 line', '2,500 lines', '119 seconds', '2 minutes', '2 hours', 'Ab']);
  },
};
await play(stories);
