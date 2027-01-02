// Everything that is shown goes through `textContent`, so a strange name is only a strange name.
const $ = (id) => document.getElementById(id);
const SVG = 'http://www.w3.org/2000/svg';
const make = (tag, className, text) => { const e = document.createElement(tag); if (className) e.className = className; if (text !== undefined) e.textContent = text; return e; };
const icon = (name, className) => { const svg = document.createElementNS(SVG, 'svg'), use = document.createElementNS(SVG, 'use'); if (className) svg.setAttribute('class', className); use.setAttribute('href', `#${name}`); svg.append(use); return svg; };
const flash = (element) => { element.classList.add('now'); setTimeout(() => element.classList.remove('now'), 500); };
let heard = 0, chosen = null;

// ---------- the cells: each is one round, and a thin line is a time in which nothing came ----------
function cells(script, most, onChoose) {
  const box = make('div', 'cells'), rounds = script.rounds.slice(-most);
  const gap = (from, until) => { const c = make('span', 'cell gap'); c.title = `nothing came from ${clock(from)} to ${clock(until)}`; box.append(c); };
  rounds.forEach((round, n) => {
    const before = rounds[n - 1];
    if (before && round.from - before.until > script.late_after_s * 1000) gap(before.until, round.from);
    const c = make(onChoose ? 'button' : 'span', `cell ${round.not_taken === 0 ? '' : round.not_taken === round.count ? 'bad' : 'partly'}`);
    c.title = `${clock(round.from)}: ${round.means ?? 'the database took it'}`;
    if (onChoose) { c.type = 'button'; c.setAttribute('aria-label', c.title); c.classList.toggle('chosen', round.from === chosen.from); c.onclick = () => onChoose(round); }
    box.append(c);
  });
  if (script.state === 'late') gap(last(script).until, now.now);
  for (let n = rounds.length; !onChoose && n < most; n++) box.append(make('span', 'cell none'));
  return box;
}

// ---------- the boxes ----------
function drawScripts(before) {
  const list = $('scripts');
  for (const script of now.scripts) {
    let card = list.querySelector(`[data-name="${CSS.escape(script.name)}"]`);
    if (!card) { card = make('button', 'box script'); card.type = 'button'; card.dataset.name = script.name; card.onclick = () => openPanel({ script: script.name }); list.append(card); }
    const head = make('div', 'head'), words = make('div');
    words.append(make('b', '', script.name), make('p', 'says', scriptSays(script)));
    head.append(icon('i-script', 'icon'), words, make('span', 'every', `every ${long(script.every_s)}`));
    card.replaceChildren(head, cells(script, 30));
    card.classList.toggle('bad', isBad(script));
    const old = before?.scripts.find((s) => s.name === script.name);
    if (old && last(script) && (last(old)?.until !== last(script).until)) travel(script);
  }
  for (const card of [...list.children]) if (!now.scripts.some((s) => s.name === card.dataset.name)) card.remove();
}
function drawWay() {
  const { door } = now;
  for (const id of ['door', 'base']) $(id).hidden = !door;
  if (!door) return;
  const says = { door: doorSays(), base: baseSays() };
  for (const id of ['door', 'base']) { $(id).classList.toggle('bad', says[id].bad); $(`${id}-says`).textContent = says[id].text; }
  $('door-at').textContent = `${door.listen}${door.strangers ? `. ${count(door.strangers, 'sending', 'sendings')} without one of these names` : ''}`;
  $('base-name').textContent = `Your ${door.title}`;
  $('base-at').textContent = door.database;
}
function drawCollector(before) {
  const c = now.collector, { bad, text } = collectorSays();
  $('etl').classList.toggle('bad', bad);
  $('collector-says').textContent = text;
  if (!bad && before && before.collector.saved_until !== c.saved_until) ['extract', 'transform', 'load'].forEach((id, n) => setTimeout(() => flash($(id)), n * 260));
  const list = now.sources.map((source, n) => {
    const answer = sourceAnswer(source), row = make('li'), button = make('button', `source ${answer.none ? 'none' : answer.bad ? 'bad' : ''}`);
    button.type = 'button'; button.onclick = () => openPanel({ source: n });
    button.append(icon(answer.bad ? 'i-bad' : 'i-ok'), make('b', '', source.name), make('span', '', answer.text)); row.append(button); return row;
  });
  // Whoever goes through the page with the keyboard stays where they were.
  const at = [...$('sources').querySelectorAll('button')].indexOf(document.activeElement);
  $('sources').replaceChildren(...list);
  if (at >= 0) $('sources').querySelectorAll('button')[at]?.focus();
}
function drawTroubles() {
  const { list, count: n, all } = troubles();
  $('trouble-list').replaceChildren(...list.map(({ who, what }) => { const li = make('li'); li.append(make('b', '', who), make('span', '', what)); return li; }));
  $('troubles').hidden = list.length === 0;
  $('all').textContent = all;
  $('all').classList.toggle('bad', n > 0);
  document.title = `${n ? `(${n}) ` : ''}${now.app}`;
}

// ---------- the ways between the boxes, and what travels on them ----------
const ways = {};
function drawWays() {
  const stage = $('stage').getBoundingClientRect(), svg = $('ways');
  const box = (e) => { const r = e.getBoundingClientRect(); return { l: r.left - stage.left, r: r.right - stage.left, t: r.top - stage.top, b: r.bottom - stage.top, x: (r.left + r.right) / 2 - stage.left, y: (r.top + r.bottom) / 2 - stage.top }; };
  const line = (name, d, bad) => { let p = ways[name]; if (!p) { p = ways[name] = document.createElementNS(SVG, 'path'); svg.prepend(p); } if (p.getAttribute('d') !== d) p.setAttribute('d', d); p.setAttribute('class', bad ? 'bad' : ''); };
  const bend = (a, b) => `M${a.r} ${a.y}C${(a.r + b.l) / 2} ${a.y} ${(a.r + b.l) / 2} ${b.y} ${b.l} ${b.y}`;
  const [door, base, tool, etl, facts] = ['door', 'base', null, 'etl', 'facts'].map((id) => box(id ? $(id) : document.querySelector('.tool')));
  if (now.door) {
    for (const card of $('scripts').children) line(`s:${card.dataset.name}`, bend(box(card), door), now.scripts.some((s) => s.name === card.dataset.name && isSilent(s)));
    line('base', bend(door, base), $('base').classList.contains('bad'));
    line('tool', bend(base, tool));
    line('etl', `M${door.x} ${door.b}V${etl.t}`);
  }
  line('facts', `M${etl.r} ${etl.y}H${facts.l}`);
}
function dot(way, bad, then) {
  const path = ways[way];
  if (!path || matchMedia('(prefers-reduced-motion: reduce)').matches || document.hidden) { then?.(); return; }
  const c = document.createElementNS(SVG, 'circle'), length = path.getTotalLength(), begun = performance.now(), time = 320 + length * 0.9;
  c.setAttribute('r', 5); if (bad) c.setAttribute('class', 'bad'); $('ways').append(c);
  const go = (t) => { const part = Math.min(1, Math.max(0, (t - begun) / time)), p = path.getPointAtLength(length * part); c.setAttribute('cx', p.x); c.setAttribute('cy', p.y); if (part < 1) requestAnimationFrame(go); else { c.remove(); then?.(); } };
  requestAnimationFrame(go);
}
function travel(script) {
  const bad = last(script).not_taken === last(script).count, copy = last(script).passes.some((p) => p.copy);
  dot(`s:${script.name}`, false, () => { flash($('door')); dot('base', bad, () => bad || flash($('base'))); if (copy) dot('etl', false, () => dot('facts', false, () => flash($('facts')))); });
}

// ---------- the panel: what happened, step by step ----------
function openPanel(what) { chosen = what; $('panel').hidden = false; $('panel-body').replaceChildren(); drawPanel(); $('close').focus(); }
function closePanel() { const name = chosen?.script; chosen = null; $('panel').hidden = true; if (name) $('scripts').querySelector(`[data-name="${CSS.escape(name)}"]`)?.focus(); }
function drawPanel() {
  if (!chosen) return;
  if (chosen.script !== undefined) drawScript(now.scripts.find((s) => s.name === chosen.script)); else drawSource(chosen.source);
}
function drawScript(script) {
  if (!script) return closePanel();
  $('panel-name').textContent = script.name;
  $('panel-says').textContent = upper(scriptSays(script));
  const body = $('panel-body');
  if (!script.rounds.length && !script.waits) { body.replaceChildren(make('p', 'says', 'As soon as the script runs with its new address, its first round stands here.')); return; }
  const round = script.rounds.find((r) => r.from === chosen.from) ?? last(script);
  if (!round) { body.replaceChildren(make('p', 'says', 'Its first round still waits for the answer of the database.')); return; }
  const choose = (r) => { chosen.from = r.from; drawPanel(); };
  const all = [make('h3', '', `Its last ${count(script.rounds.length, 'round', 'rounds')}`), cells(script, 30, choose), make('h3', '', `The round of ${day(round.from)}, ${clock(round.from)}${round === last(script) ? ', the newest' : ''}`)];
  if (hangs(script)) all.unshift(make('p', 'says', 'Our facts do not wait for that. What has come is in our own copy, as far as we could make one.'));
  const shown = round.passes.slice(-6);
  if (round.count > shown.length) all.push(make('p', 'says', `${round.count} sendings. These are the last ${shown.length}.`));
  for (const pass of shown) all.push(steps(pass, script.name));
  const open = body.querySelector('details')?.open;
  body.replaceChildren(...all);
  if (open) body.querySelectorAll('details').forEach((d) => { d.open = true; });
}
function steps(pass, name) {
  const list = make('ol', 'what'), step = (kind, title, text) => { const li = make('li', kind); li.append(make('b', '', title), make('span', '', text)); list.append(li); };
  const good = pass.took === 'yes', answered = pass.code !== null && ['yes', 'not_allowed', 'not_understood', 'busy', 'error'].includes(pass.took);
  // It said how much it has, and that was more than the settings allow. So nobody looked into it, and the script heard that from us.
  const tooLarge = pass.took === 'not_sent' && pass.code === 413;
  step('', `${name} came`, `${clock(pass.at)}, ${tooLarge ? 'too much at once' : pass.is_unread ? 'lines that our adapter could not read' : pass.lines === null ? 'packed lines' : count(pass.lines, 'line', 'lines')}, ${count(pass.bytes, 'byte', 'bytes')}`);
  step(pass.took === 'not_sent' ? 'bad' : '', pass.took === 'not_sent' ? 'We could not send it on' : 'We sent it on', pass.took === 'not_sent' ? tooLarge ? 'it is larger than "most_mb" in our settings allows' : 'that is our own trouble, and not the database\'s' : 'exactly as it came. Your database comes first');
  step(good ? '' : 'bad', upper(pass.means), answered ? `its answer was ${pass.code}, after ${pass.ms} ms` : `after ${pass.ms} ms`);
  if (tooLarge) step('bad', 'The script heard that from us', 'our answer was 413');
  else step(answered ? '' : 'bad', answered ? 'The script got that same answer' : 'The script got no answer', answered ? 'word for word' : 'its connection ended, as it would without us');
  step(pass.copy ? '' : 'not', pass.copy ? 'We kept a copy for our facts' : 'There is no copy for our facts', pass.copy ? 'the next look reads it' : tooLarge ? 'nothing of it came in' : pass.is_unread ? 'something of our own broke at it' : pass.lines === null ? 'packed lines cannot be read' : 'this does not touch your database');
  return list;
}
async function drawSource(n) {
  const mine = chosen, source = now.sources[n];
  if (!source) return closePanel();
  $('panel-name').textContent = source.name;
  $('panel-says').textContent = source.script ? `Made from the lines of ${source.script}` : source.database_for ? `How it goes between ${source.database_for} and your database` : 'Asked at each look';
  let found; try { found = await (await fetch(`/source?${n}`)).json(); } catch { return; }
  if (chosen !== mine) return;
  const body = $('panel-body');
  if (!found.last) { body.replaceChildren(make('p', 'says', 'Nobody has looked yet.')); return; }
  const table = make('table'), head = make('tr');
  head.append(make('th', '', 'Who'), ...found.values.map((v) => { const th = make('th', '', v.name); th.title = v.what; return th; }));
  table.append(head);
  const because = (a) => `${upper(a.means)}${a.from ? `, since ${a.from.slice(11, 19)}` : ''}${a.seen?.age_s !== undefined ? `. It was ${long(a.seen.age_s)} old when we noticed it` : ''}`;
  for (const thing of found.last.things) {
    const row = make('tr'); row.append(make('td', '', thing.name));
    if (thing.itself?.why) { const td = make('td', isCalm(thing.itself) ? '' : 'bad', because({ ...thing.itself, means: noticed(source, thing.itself) })); td.colSpan = found.values.length; row.append(td); }
    else thing.values.forEach((a, i) => { const td = make('td', a?.why && !isCalm(a) ? 'n bad' : 'n', a ? (a.why ? because(a) : String(a.value)) : ''); if (a && !a.why && found.values[i].unit) td.append(make('span', 'unit', ` ${found.values[i].unit}`)); row.append(td); });
    table.append(row);
  }
  body.replaceChildren(...(source.came?.why ? [make('h3', '', because({ ...source.came, means: noticed(source, source.came) }))] : []), table, ...(found.last.is_all ? [] : [make('p', 'small', `These are the first ${found.last.things.length}. There are more.`)]), make('p', 'small', `As it stood at ${found.last.at.slice(11, 19)}`));
}

// ---------- once a second ----------
function draw(next) {
  const before = now; now = next;
  try {
    drawScripts(before); drawWay(); drawCollector(before); drawTroubles(); drawWays(); drawPanel(); flash($('beat'));
  } catch (error) {
    // The next one is compared with the last one that could be drawn.
    now = before;
    throw error;
  }
}
async function ask() {
  try {
    legend ??= await (await fetch('/legend')).json();
    const answer = await fetch('/now', { signal: AbortSignal.timeout(4000) });
    if (!answer.ok) throw new Error(answer.status);
    draw(await answer.json());
    // What could not be drawn was not heard. Then the old picture would look like now.
    heard = performance.now();
  } catch { /* The clock below says it. */ }
  setTimeout(ask, 1000);
}
// Nothing may look well only because nobody tells us anything any more.
setInterval(() => {
  const silent = performance.now() - heard, old = silent > 5000;
  document.body.classList.toggle('is-old', old);
  $('gone').hidden = !old;
  if (old) { $('gone').textContent = `This screen has heard nothing for ${long(silent / 1000)}. What you see below is old. Your scripts do not depend on this screen.`; $('all').textContent = ''; }
  $('clock').textContent = clock(Date.now());
}, 500);
const theme = (name) => { document.documentElement.dataset.theme = name; $('theme').textContent = name === 'dark' ? 'Light' : 'Dark'; };
theme(matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark');
$('theme').onclick = () => theme(document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark');
$('close').onclick = closePanel;
addEventListener('keydown', (e) => { if (e.key === 'Escape' && chosen) closePanel(); });
addEventListener('resize', () => now && drawWays());
ask();
