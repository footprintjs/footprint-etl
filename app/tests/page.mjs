// Whom does the page blame? Each story is what /now says, and the page has to say who it was. Run by page.rs.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

globalThis.PLANTED = Number(process.env.PLANTED ?? 0);
const text = readFileSync(new URL('../src/show/page/says.js', import.meta.url), 'utf8');
const page = new Function(`${text}\nreturn { tell: (n, l) => { now = n; legend = l; }, scriptSays, sourceAnswer, doorSays, baseSays, collectorSays, troubles, isBad, count, long, upper };`)();

const legend = {
  calm: ['nothing_yet', 'packed'],
  kind: {
    nothing_yet: { why: 'nothing_yet', says: 'nothing has come so far' }, never_came: { why: 'nothing_yet', says: 'it has never come' }, old: { why: 'old', says: 'too old' },
    door_closed: { why: 'door', says: 'our door was closed' }, not_noted: { why: 'door', says: 'we could not write it down' }, not_kept: { why: 'door', says: 'there was too much to keep' },
    not_there: { why: 'not_there', says: 'it was not in the answer' }, no_answer_yet: { why: 'wait', says: 'it has not answered so far' }, not_allowed: { why: 'login', says: 'it refused the login' },
  },
  why: { not_there: { says: 'it is not there' }, old: { says: 'it is too old' }, door: { says: 'we were not there' }, nothing_yet: { says: 'nothing came' } },
  about: { numbers: 'The numbers', database: 'The rows' },
};
const round = (change) => ({ from: 1000, until: 2000, count: 2, lines: 10, not_taken: 0, slowest_ms: 7, means: null, ours: false, passes: [], ...change });
const script = (change) => ({ name: 'disks', every_s: 300, late_after_s: 660, state: 'fine', is_back: false, waits: 0, waits_s: null, silent_s: 1, rounds: [round()], ...change });
// What comes from the script, and how it goes with the database.
const load = (change) => ({ name: 'load', script: 'disks', database_for: null, expected: 3, troubles: 0, came: { value: 3 }, ...change });
const saved = (change) => ({ name: 'saved', script: null, database_for: 'disks', expected: 1, troubles: 0, not_taken: 0, came: { value: 1 }, ...change });
const gone = (kind) => ({ why: legend.kind[kind].why, means: legend.why[legend.kind[kind].why]?.says ?? kind, seen: { kind } });
const world = (change) => ({ now: 9000, pace_s: 10, door: { open: true, hidden: false, listen: 'here', database: 'there', strangers: 0 }, scripts: [script()], sources: [load(), saved()], troubles: 0, collector: { looks: true, runs: true, the_first_of_them: [] }, ...change });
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
    for (const [state, says] of [['late', /^nothing for 20 minutes\. It should come every 5 minutes\. 1 thing is missing/], ['never', /^it has never come.*new address/]]) {
      const all = red({ scripts: [script({ state, silent_s: 1200, rounds: state === 'never' ? [] : [round()] })], sources: [load({ troubles: 1, came: gone('old') }), saved({ troubles: 1, came: gone('old') })], troubles: 2, collector: { looks: true, the_first_of_them: [{ about: 'numbers', who: 'load', source: 'load', kind: 'old', since: '2027-01-01T10:20:30.000Z' }] } });
      assert.deepEqual([all.boxes, all.who, all.count, all.all], ['disks load saved', 'disks', 1, '1 trouble'], state);
      assert.match(all.what, says);
    }
  },
  'when the door is closed it is only the door'() {
    const all = red({ door: { open: false, listen: 'here', database: 'there' }, scripts: [script({ state: 'closed', silent_s: 900 })], sources: [load({ troubles: 1, came: gone('door_closed') }), saved({ troubles: 1, came: gone('door_closed') })], troubles: 2 });
    assert.deepEqual([all.boxes, all.who, all.count], ['door load saved', 'The door', 1]);
  },
  'a folder that we may not see is the door, too'() {
    const all = red({ door: { open: false, hidden: true, listen: 'here', database: 'there' }, scripts: [script({ state: 'hidden' })], sources: [load({ troubles: 1, came: gone('not_noted') })], troubles: 1 });
    assert.deepEqual([all.who, all.count], ['The door', 1]);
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
  'one thing that is missing has its own line, and what is calm has none'() {
    const first = (kind) => [{ about: 'numbers', who: 'load / b', source: 'load', kind, since: '2027-01-01T10:20:30.000Z' }];
    const all = red({ sources: [load({ troubles: 1, came: { value: 2 } }), saved()], troubles: 1, collector: { looks: true, the_first_of_them: first('not_there') } });
    assert.deepEqual([all.boxes, all.who, all.what, all.count], ['load', 'load / b', 'it is not there, since 10:20:30', 1]);
    assert.equal(red({ collector: { looks: true, the_first_of_them: first('nothing_yet') } }).count, 0);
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
    assert.equal(page.sourceAnswer(load({ expected: null, came: { value: 1, not_used: 0 } })).text, '1 thing came');
  },
  'without a door there is nothing about it'() {
    assert.equal(red({ door: null, scripts: [], sources: [load({ script: null })] }).count, 0);
  },
  'numbers and times are words'() {
    assert.deepEqual([page.count(1, 'line', 'lines'), page.count(2500, 'line', 'lines'), page.long(119), page.long(120), page.long(7200), page.upper('ab')], ['1 line', '2,500 lines', '119 seconds', '2 minutes', '2 hours', 'Ab']);
  },
};
let wrong = 0;
for (const [name, story] of Object.entries(stories)) {
  try { story(); } catch (error) { wrong += 1; console.log(`${name}: ${error.message}`); }
}
console.log(`${Object.keys(stories).length} stories, ${wrong} wrong`);
process.exit(wrong ? 1 : 0);
