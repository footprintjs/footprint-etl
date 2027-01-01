'use strict';
// What the page says, and who is to blame. Here is no page at all, only what /now and /legend have said. So it can be checked without one.
let now = null, legend = null;
const count = (n, one, many) => `${n.toLocaleString('en')} ${n === 1 ? one : many}`;
const clock = (ms) => new Date(ms).toLocaleTimeString('en-GB');
const day = (ms) => new Date(ms).toLocaleDateString('en-GB', { day: 'numeric', month: 'short' });
const long = (s) => s < 120 ? count(Math.round(s), 'second', 'seconds') : s < 7200 ? count(Math.round(s / 60), 'minute', 'minutes') : count(Math.round(s / 3600), 'hour', 'hours');
const upper = (text) => text.charAt(0).toUpperCase() + text.slice(1);


// ---------- one script ----------
const last = (script) => script.rounds[script.rounds.length - 1];
function scriptSays(script) {
  const round = last(script);
  if (script.state === 'closed') return `the door is closed, so nothing can come${round ? `. It came last ${long(script.silent_s)} ago` : ''}`;
  if (script.state === 'hidden') return 'we cannot see whether it comes';
  if (script.state === 'never') return `it has never come. It should come every ${long(script.every_s)}. Is the new address in its settings?`;
  if (script.state === 'hangs') return `${count(script.waits, 'sending waits', 'sendings wait')} for the database, ${long(script.waits_s)} so far`;
  if (script.state === 'reopened') return 'nothing since the door has opened again. It is not late yet';
  if (script.state === 'waiting') return 'nothing has come so far';
  if (script.state === 'late') return `nothing for ${long(script.silent_s)}. It should come every ${long(script.every_s)}`;
  if (script.state === 'trouble') return round.means;
  const lines = round.lines === null ? 'its lines were taken' : `${count(round.lines, 'line', 'lines')} taken`;
  if (script.state === 'partly') return `${lines}, but ${round.not_taken} of ${round.count} sendings were not: ${round.means}`;
  return `${lines}, ${script.silent_s < 2 ? 'just now' : `${long(script.silent_s)} ago`}`;
}
// It does not come, and that is its own doing.
const isSilent = (script) => ['late', 'never'].includes(script.state);
const isBad = (script) => isSilent(script) || ['trouble', 'partly'].includes(script.state);
// It has come, and the database does not answer. That is a trouble of the database, and only there.
const hangs = (script) => script.state === 'hangs';
const hanging = () => { const all = now.scripts.filter(hangs); return all.length ? `has not answered ${all.map((s) => s.name).join(', ')} for ${long(Math.max(...all.map((s) => s.waits_s)))}` : ''; };
// What we have done ourselves is told at the door, and not at the script or the database.
const isOurs = (script) => ['trouble', 'partly'].includes(script.state) && last(script).ours;
const DOOR = ['door_closed', 'not_noted', 'not_kept'];
// The script has come again, and what our last look said about it is over.
const isBack = (source) => now.scripts.some((s) => s.is_back && (source?.script === s.name || source?.database_for === s.name));
const byDoor = (source) => !isBack(source) && source?.came?.why && DOOR.includes(source.came.seen?.kind) ? source.came.seen.kind : null;
// What was noticed there is more exact than the reason.
const noticed = (source, a) => (source.database_for && a.seen?.kind === 'old' ? 'nothing new has come for it' : source.database_for || byDoor(source) ? legend?.kind[a.seen?.kind]?.says : null) ?? a.means;
const isCalm = (answer) => Boolean(answer?.why) && (legend?.calm ?? []).includes(answer.seen?.kind);
function sourceAnswer(source) {
  const answer = answerOf(source);
  return answer.bad && isBack(source) ? { none: true, text: 'it has come again. Our next look reads it' } : answer;
}
function answerOf(source) {
  const { came, expected, troubles } = source;
  if (!came) return { none: true, text: 'not looked at yet' };
  if (came.why) return isCalm(came) ? { none: true, text: came.means } : { bad: true, text: noticed(source, came) };
  if (source.database_for) return source.not_taken > 0 ? { bad: true, text: 'only a part of it' } : { bad: false, text: 'yes' };
  const text = (expected === null ? `${count(came.value, 'thing', 'things')} came` : `${came.value} of ${expected} came`) + (came.not_used > 0 ? `, ${count(came.not_used, 'line', 'lines')} not used` : '');
  return { bad: troubles > 0 || (expected !== null && came.value < expected), text: troubles > 0 ? `${text}, ${troubles} missing` : text };
}
// One cause is one trouble. When a script does not come, its numbers are missing with it. And before that our own door is asked.
const causeOf = (source) => isBack(source) ? 'back' : byDoor(source) ?? (now.door && !now.door.open && (source?.script || source?.database_for) ? 'door_closed' : now.scripts.find((s) => (isBad(s) || hangs(s)) && (source?.database_for === s.name || ((isSilent(s) || hangs(s)) && source?.script === s.name))));

// ---------- the boxes ----------
function doorSays() {
  const { door } = now, ours = now.scripts.filter(isOurs), lost = now.sources.some((source) => byDoor(source) === 'not_noted');
  if (door.hidden) return { bad: true, text: 'its folder belongs to somebody else, so we cannot see whether it is open' };
  if (!door.open) return { bad: true, text: 'closed. Nothing can come through' };
  if (ours.length) return { bad: true, text: `${ours.map((s) => s.name).join(', ')}: ${last(ours[0]).means}` };
  return lost ? { bad: true, text: 'open, but it cannot write down what comes' } : { bad: false, text: 'open. Each line goes on exactly as it came' };
}
function baseSays() {
  // An old answer to somebody who does not come any more says nothing about the database of today.
  const silent = hanging(), refused = now.scripts.filter((s) => ['trouble', 'partly'].includes(s.state) && !isOurs(s));
  if (silent) return { bad: true, text: silent };
  if (refused.length) return { bad: true, text: `${refused.map((s) => s.name).join(', ')}: ${last(refused[0]).means}` };
  const newest = now.scripts.map(last).filter(Boolean).sort((a, b) => b.until - a.until)[0];
  if (!newest) return { bad: false, text: 'nothing has gone to it so far' };
  if (newest.not_taken > 0) return { bad: false, text: 'nobody knows right now' };
  return { bad: false, text: `took the last ${newest.lines === null ? 'packed lines' : count(newest.lines, 'line', 'lines')} in ${newest.slowest_ms} ms` };
}
function collectorSays() {
  const c = now.collector;
  const text = c.unreadable ? `our notes cannot be read: ${c.unreadable}` : c.looks ? `looks every ${long(now.pace_s)}` : c.stopped_by_somebody ? 'somebody has stopped it' : c.runs ? 'it runs, but it does not look' : 'it does not run';
  return { bad: Boolean(c.unreadable) || !c.looks, text };
}

// ---------- the list of all troubles, and the one line above everything ----------
function troubles() {
  const list = [], add = (who, what, since) => list.push({ who, what: since ? `${what}, since ${since}` : what });
  if (now.door?.hidden) add('The door', 'we cannot see whether it is open, and it cannot write anything down. Its folder belongs to somebody else. Was "up" once started with "sudo"?');
  else if (now.door && !now.door.open) add('The door', 'it is closed, so no script can save anything. Start "up" again, or write the old address into the scripts');
  else if (now.door) for (const kind of DOOR) {
    const its = [...new Set(now.sources.filter((source) => byDoor(source) === kind).map((source) => source.script ?? source.database_for))];
    if (its.length) add('The door', `${legend?.kind[kind]?.says ?? kind}: ${its.join(', ')}`);
  }
  const sourceOf = (t) => now.sources.find((source) => source.name === t.source), all = now.collector.the_first_of_them ?? [];
  const inTrouble = now.sources.filter((source) => source.troubles > 0), its = inTrouble.filter(causeOf);
  const missingFrom = (its_scripts) => its.filter((source) => its_scripts.some((s) => s.name === source.script && causeOf(source) === s)).reduce((sum, source) => sum + source.troubles, 0);
  const because = (n) => n ? `. ${count(n, 'thing is', 'things are')} missing in our facts because of it` : '';
  if (hanging()) add('Your InfluxDB', `${hanging()}. The scripts wait for it, as they would without us${because(missingFrom(now.scripts.filter(hangs)))}`);
  for (const script of now.scripts.filter(isBad)) {
    // When nothing can be written down, nobody knows whether it came.
    if (isSilent(script) && now.sources.some((s) => s.database_for === script.name && byDoor(s))) continue;
    add(script.name, `${scriptSays(script)}${because(missingFrom([script]))}`);
  }
  if (now.collector.unreadable || !now.collector.looks) add('Our looks', collectorSays().text);
  const own = all.filter((t) => !causeOf(sourceOf(t)) && !(legend?.calm ?? []).includes(t.kind)), kind = (t) => legend?.kind[t.kind];
  for (const t of own) add(t.who || legend?.about[t.about] || t.about, legend?.why[kind(t)?.why]?.says ?? t.kind, t.since.slice(11, 19));
  const more = now.troubles - its.reduce((sum, source) => sum + source.troubles, 0) - own.length;
  if (more > 0) add('And more', count(more, 'other trouble', 'other troubles'));
  const n = list.length + Math.max(0, more - 1);
  return { list, count: n, all: n ? count(n, 'trouble', 'troubles') : now.scripts.length && now.scripts.every((s) => s.state === 'waiting') ? 'Waiting for the first script' : 'Everything comes and goes as it should' };
}
