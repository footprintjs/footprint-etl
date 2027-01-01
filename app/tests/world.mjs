// What /now and /legend say, for the stories. Each story changes only what it is about.
import { readFileSync } from 'node:fs';

globalThis.PLANTED = Number(process.env.PLANTED ?? 0);
export const file = (name) => readFileSync(new URL(`../src/show/page/${name}`, import.meta.url), 'utf8');

export const legend = {
  calm: ['nothing_yet', 'packed'],
  kind: {
    nothing_yet: { why: 'nothing_yet', says: 'nothing has come so far' }, never_came: { why: 'nothing_yet', says: 'it has never come' }, old: { why: 'old', says: 'too old' },
    door_closed: { why: 'door', says: 'our door was closed' }, not_noted: { why: 'door', says: 'we could not write it down' }, not_kept: { why: 'door', says: 'there was too much to keep' },
    not_there: { why: 'not_there', says: 'it was not in the answer' }, no_answer_yet: { why: 'wait', says: 'the database has not answered so far' }, not_allowed: { why: 'login', says: 'it refused the login' },
  },
  why: { not_there: { says: 'it is not there' }, old: { says: 'it is too old' }, door: { says: 'we were not there' }, nothing_yet: { says: 'nothing came' } },
  about: { numbers: 'The numbers', database: 'The rows' },
};
export const round = (change) => ({ from: 1000, until: 2000, count: 2, lines: 10, not_taken: 0, slowest_ms: 7, means: null, ours: false, passes: [], ...change });
export const script = (change) => ({ name: 'disks', every_s: 300, late_after_s: 660, state: 'fine', is_back: false, waits: 0, waits_s: null, silent_s: 1, rounds: [round()], ...change });
// Which troubles it has. When nothing at all came, that is the one.
const kinds = ({ came, troubles }) => !troubles ? [] : [came?.seen?.kind ?? 'not_there'];
// What comes from the script, and how it goes with the database.
export const load = (change = {}) => ({ name: 'load', script: 'disks', database_for: null, expected: 3, troubles: 0, kinds: kinds(change), came: { value: 3 }, ...change });
export const saved = (change = {}) => ({ name: 'saved', script: null, database_for: 'disks', expected: 1, troubles: 0, kinds: kinds(change), not_taken: 0, came: { value: 1 }, ...change });
export const gone = (kind) => ({ why: legend.kind[kind].why, means: legend.why[legend.kind[kind].why]?.says ?? kind, seen: { kind } });
export const world = (change) => ({ now: 9000, pace_s: 10, door: { open: true, hidden: false, listen: 'here', database: 'there', strangers: 0 }, scripts: [script()], sources: [load(), saved()], troubles: 0, collector: { looks: true, runs: true, the_first_of_them: [] }, ...change });
/** Plays all stories, and says which of them went wrong. */
export function play(stories) {
  let wrong = 0;
  for (const [name, story] of Object.entries(stories)) {
    try { story(); } catch (error) { wrong += 1; console.log(`${name}: ${error.message}`); }
  }
  console.log(`${Object.keys(stories).length} stories, ${wrong} wrong`);
  process.exit(wrong ? 1 : 0);
}
