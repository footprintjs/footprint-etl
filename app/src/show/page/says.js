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
  if (script.state === 'never') return `it has never come. It should come every ${long(script.every_s)}. The new address may not be in its settings`;
  if (script.state === 'hangs') return `${count(script.waits, 'sending waits', 'sendings wait')} for the database, ${long(script.waits_s)} so far`;
  if (script.state === 'reopened') return `nothing for ${long(script.silent_s)}. Our door was closed for a part of that time, so it is not late yet`;
  if (isSending(script)) return 'it is sending right now';
  if (script.state === 'waiting') return 'nothing has come so far';
  if (script.state === 'late') return `nothing for ${long(script.silent_s)}. It should come every ${long(script.every_s)}`;
  if (script.state === 'trouble') return round.means;
  const lines = round.lines === null ? 'its lines were taken' : `${count(round.lines, 'line', 'lines')} taken`;
  if (script.state === 'partly') return `${lines}, but ${round.not_taken} of ${round.count} sendings were not: ${round.means}`;
  return `${lines}, ${script.silent_s < 2 ? 'just now' : `${long(script.silent_s)} ago`}`;
}
// Its lines are on their way to the database, and the answer is not late so far.
const isSending = (script) => ['fine', 'waiting'].includes(script.state) && script.waits > 0;
// Whatever a silence or a wait has made old: the new numbers are on their way.
const isComing = (script) => script.is_back || isSending(script) || (script.is_held && script.state === 'fine');
// It does not come, and that is its own doing.
const isSilent = (script) => ['late', 'never'].includes(script.state);
const isBad = (script) => isSilent(script) || ['trouble', 'partly'].includes(script.state);
// It has come, and the database does not answer. That is a trouble of the database, and only there.
const hangs = (script) => script.state === 'hangs';
const hanging = () => { const all = now.scripts.filter(hangs); return all.length ? `has not answered ${all.map((s) => s.name).join(', ')} for ${long(Math.max(...all.map((s) => s.waits_s)))}` : ''; };
// What we have done ourselves is told at the door, and not at the script or the database.
const isOurs = (script) => ['trouble', 'partly'].includes(script.state) && last(script).ours;
const DOOR = ['door_closed', 'not_noted', 'not_kept'];
// Only this can come from a silence. Whoever was not in an answer that came was missing for another reason.
const SILENCE = ['old', 'no_answer_yet', 'never_came', 'door_closed'];
const scriptOf = (source) => now.scripts.find((s) => s.name === (source?.script ?? source?.database_for));
// The whole source is missing, and that was our own doing.
const byDoor = (source) => source?.came?.why && DOOR.includes(source.came.seen?.kind) ? source.came.seen.kind : null;
// One cause is one trouble. What else is missing because of it hangs under it: 'back' (it is over), 'door', or the script. null: this
// one is missing for a reason of its own. And nothing can be the cause of what was missing before it.
function causeOf(source, { kind, since }) {
  const script = scriptOf(source);
  if (!script) return null;
  // How it goes with the database is only about its rounds.
  // When nobody knows when it was due (null), everything is after that.
  const isAfter = Boolean(source.database_for) || since * 1000 >= script.was_due;
  const bySilence = SILENCE.includes(kind) && isAfter;
  if (bySilence && isComing(script)) return 'back';
  if (DOOR.includes(kind) && source.script && isOurs(script)) return script;
  if (DOOR.includes(kind) && byDoor(source)) return 'door';
  if (now.door && (!now.door.open || script.state === 'hidden') && (bySilence || source.database_for)) return 'door';
  if (source.database_for) return isBad(script) || hangs(script) ? script : null;
  return bySilence && (isSilent(script) || hangs(script) || (script.is_held && isBad(script))) ? script : null;
}
// At the door it is told only when nothing else explains it.
const atTheDoor = (source) => source.troubles.some((t) => causeOf(source, t) === 'door') ? byDoor(source) : null;
const sum = (all) => all.reduce((n, one) => n + one.n, 0);
const missing = (source) => sum(source.troubles);
// What was noticed there is more exact than the reason. And "it did not answer" would sound like the script when the database is meant.
const noticed = (source, a) => (source.database_for && a.seen?.kind === 'old' ? 'nothing new has come for it' : source.database_for || byDoor(source) || a.seen?.kind === 'no_answer_yet' ? legend?.kind[a.seen?.kind]?.says : null) ?? a.means;
const isCalm = (answer) => Boolean(answer?.why) && (legend?.calm ?? []).includes(answer.seen?.kind);
const comingSays = (script) => isSending(script) ? 'it is sending right now. Our next look after that reads it' : script.is_held ? 'the database has answered only now. The next round brings new numbers' : 'it has come again. Our next look reads it';
function sourceAnswer(source) {
  const answer = answerOf(source);
  return answer.bad && source.troubles.length && source.troubles.every((t) => causeOf(source, t) === 'back') ? { none: true, text: comingSays(scriptOf(source)) } : answer;
}
function answerOf(source) {
  const { came, expected } = source, troubles = missing(source);
  if (!came || ['nobody_asked_yet', 'before_the_first_look'].includes(came.why)) return { none: true, text: 'not looked at yet' };
  if (came.why) return isCalm(came) ? { none: true, text: noticed(source, came) } : { bad: true, text: noticed(source, came) };
  if (source.database_for) return source.not_taken > 0 ? { bad: true, text: 'only a part of it' } : { bad: false, text: 'yes' };
  // A line that is missing below with its reason needs no second word.
  const text = (expected === null ? `${count(came.value, 'thing', 'things')} came` : `${came.value} of ${expected} came`) + (came.not_used > 0 && !troubles ? `, ${count(came.not_used, 'line', 'lines')} not used` : '');
  return { bad: troubles > 0 || (expected !== null && came.value < expected), text: troubles > 0 ? `${text}, ${troubles} missing` : text };
}

// ---------- the boxes ----------
function doorSays() {
  const { door } = now, ours = now.scripts.filter(isOurs), lost = now.sources.map(atTheDoor);
  if (door.hidden) return { bad: true, text: 'its folder belongs to somebody else, so we cannot see whether it is open' };
  if (!door.open) return { bad: true, text: 'closed. Nothing can come through' };
  if (ours.length) return { bad: true, text: `${ours.map((s) => s.name).join(', ')}: ${last(ours[0]).means}` };
  if (door.no_sign && !door.cannot_write) return { bad: true, text: 'it gives no sign of life. Nobody knows whether anything can come through' };
  if (door.cannot_write || lost.includes('not_noted')) return { bad: true, text: 'open, but it cannot write down what comes' };
  return lost.includes('not_kept') ? { bad: true, text: 'open, but more came at once than we keep of it' } : { bad: false, text: 'open. Each line goes on exactly as it came' };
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
  else if (now.door?.cannot_write) add('The door', `${legend?.kind.not_noted?.says}. Is the disk full, or does its folder belong to somebody else?`);
  else if (now.door?.no_sign) add('The door', 'it is there, and it gives no sign of life. Start "up" again');
  else if (now.door) for (const kind of DOOR) {
    const its = [...new Set(now.sources.filter((source) => atTheDoor(source) === kind).map((source) => source.script ?? source.database_for))];
    if (its.length) add('The door', `${legend?.kind[kind]?.says ?? kind}: ${its.join(', ')}`);
  }
  const sourceOf = (t) => now.sources.find((source) => source.name === t.source), all = now.the_first_of_them ?? [], seconds = (t) => Date.parse(t.since) / 1000;
  // While the script is silent, the newest reason of everybody is that silence. Of these only one thing is known: it began before.
  const isBefore = (t) => { const s = scriptOf(sourceOf(t)); return SILENCE.includes(t.kind) && s && (isSilent(s) || hangs(s) || ['closed', 'hidden'].includes(s.state)) && seconds(t) * 1000 < s.was_due; };
  const explained = now.sources.flatMap((source) => source.troubles.map((t) => ({ source, n: t.n, cause: causeOf(source, t) }))).filter((t) => t.cause);
  const missingFrom = (scripts) => sum(explained.filter((t) => t.source.script && scripts.includes(t.cause)));
  const because = (n) => n ? `. ${count(n, 'thing is', 'things are')} missing in our facts because of it` : '';
  if (hanging()) add(`Your ${now.door.title}`, `${hanging()}. The scripts wait for it, as they would without us${because(missingFrom(now.scripts.filter(hangs)))}`);
  for (const script of now.scripts.filter(isBad)) {
    // When nothing can be written down, nobody knows whether it came.
    if (isSilent(script) && now.sources.some((s) => s.database_for === script.name && atTheDoor(s))) continue;
    add(script.name, `${scriptSays(script)}${because(missingFrom([script]))}`);
  }
  if (now.collector.unreadable || !now.collector.looks) add('Our looks', collectorSays().text);
  const own = all.filter((t) => !causeOf(sourceOf(t), { kind: t.kind, since: seconds(t) }) && !(legend?.calm ?? []).includes(t.kind)), kind = (t) => legend?.kind[t.kind];
  for (const t of own) add(t.who || legend?.about[t.about] || t.about, isBefore(t) ? 'it was missing before that, for a reason of its own' : (DOOR.includes(t.kind) ? kind(t) : legend?.why[kind(t)?.why])?.says ?? t.kind, t.since.slice(11, 19));
  const more = now.troubles - sum(explained) - own.length;
  if (more > 0) add('And more', count(more, 'other trouble', 'other troubles'));
  const n = list.length + Math.max(0, more - 1);
  return { list, count: n, all: n ? count(n, 'trouble', 'troubles') : now.scripts.length && now.scripts.every((s) => s.state === 'waiting') ? 'Waiting for the first script' : 'Everything comes and goes as it should' };
}
