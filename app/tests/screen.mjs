// Does the red really get onto the page? A page of paper: only what screen.js needs of a browser. Run by page.rs.
import assert from 'node:assert/strict';
import { file, gone, legend, load, play, round, saved, script, world } from './world.mjs';

class Part {
  constructor(tag) { Object.assign(this, { tag, children: [], parent: null, dataset: {}, its: {}, own: '', hidden: false, names: new Set() }); }
  get classList() { const { names } = this; return { add: (n) => names.add(n), remove: (n) => names.delete(n), contains: (n) => names.has(n), toggle: (n, on = !names.has(n)) => { if (on) names.add(n); else names.delete(n); } }; }
  get className() { return [...this.names].join(' '); }
  set className(text) { this.names = new Set(text.split(' ').filter(Boolean)); }
  get textContent() { return this.own + this.children.map((c) => c.textContent).join(' '); }
  set textContent(text) { this.children = []; this.own = String(text); }
  append(...all) { for (const one of all) { one.parent = this; this.children.push(one); } }
  prepend(one) { one.parent = this; this.children.unshift(one); }
  replaceChildren(...all) { this.own = ''; this.children = []; this.append(...all); }
  remove() { this.parent.children = this.parent.children.filter((c) => c !== this); }
  setAttribute(name, value) { this.its[name] = value; if (name === 'class') this.className = value; }
  getAttribute(name) { return this.its[name] ?? null; }
  all() { return this.children.flatMap((c) => [c, ...c.all()]); }
  querySelectorAll(what) { const name = /^\[data-name="(.*)"\]$/.exec(what)?.[1]; return this.all().filter((c) => name === undefined ? c.tag === what : c.dataset.name === name); }
  querySelector(what) { return this.querySelectorAll(what)[0] ?? null; }
  getBoundingClientRect() { return { left: 0, right: 0, top: 0, bottom: 0 }; }
  focus() {}
}
/** A new page, as the browser has it after loading. `answers`: what the program says to each question. */
function open(answers = () => new Promise(() => {})) {
  const ids = {}, tool = new Part('section'), every = [], time = { now: 0 };
  for (const [tag, id] of file('body.html').matchAll(/<[^>]*\bid="([a-z-]+)"[^>]*>/g)) { ids[id] = new Part('div'); ids[id].hidden = /\shidden\b/.test(tag); }
  const document = { title: '', hidden: true, activeElement: null, body: new Part('body'), documentElement: new Part('html'), getElementById: (id) => ids[id] ?? null, createElement: (tag) => new Part(tag), createElementNS: (_, tag) => new Part(tag), querySelector: (what) => what === '.tool' ? tool : null };
  const its = { document, CSS: { escape: (text) => text }, matchMedia: () => ({ matches: false }), performance: time && { now: () => time.now }, setTimeout: () => 0, setInterval: (what) => every.push(what), addEventListener: () => {}, requestAnimationFrame: () => 0, AbortSignal: { timeout: () => null }, fetch: async (path) => { const said = await answers(path); return { ok: said !== null && !said.is_an_error, status: 500, json: async () => structuredClone(said) }; } };
  const its_own = new Function(...Object.keys(its), `${file('says.js')}\n${file('screen.js')}\nreturn { draw: (n, l) => { legend = l; heard = performance.now(); draw(n); }, ask };`)(...Object.values(its));
  const shows = (change) => its_own.draw(world(change), legend);
  return { ids, document, shows, ask: its_own.ask, red: () => Object.entries(ids).filter(([, part]) => part.names.has('bad')).map(([id]) => id).sort().join(' '), later: (ms) => { time.now += ms; every.forEach((what) => what()); } };
}
const stories = {
  'all is well, and nothing is red'() {
    const page = open();
    page.shows({});
    assert.deepEqual([page.red(), page.ids.all.textContent, page.ids.troubles.hidden, page.document.title], ['', 'Everything comes and goes as it should', true, 'footprint-etl']);
    assert.ok(page.ids.scripts.all().every((part) => !part.names.has('bad')) && page.ids.sources.all().every((part) => !part.names.has('bad')));
    assert.match(page.ids['base-says'].textContent, /took the last 10 lines/);
  },
  'a script that stopped is red, and the line above says it'() {
    const page = open();
    page.shows({});
    page.shows({ scripts: [script({ state: 'late', silent_s: 1200 }), script({ name: 'clients' })], sources: [load({ troubles: 1, came: gone('old') }), saved()], troubles: 1 });
    assert.deepEqual(page.ids.scripts.children.map((card) => [card.dataset.name, card.names.has('bad')]), [['disks', true], ['clients', false]]);
    assert.deepEqual([page.red(), page.ids.all.textContent, page.ids.troubles.hidden, page.document.title], ['all', '1 trouble', false, '(1) footprint-etl']);
    assert.match(page.ids['trouble-list'].textContent, /^disks nothing for 20 minutes/);
    assert.deepEqual(page.ids.ways.children.filter((way) => way.names.has('bad')).length, 1, 'its way');
    const [load_row, saved_row] = page.ids.sources.children.map((row) => row.children[0].names.has('bad'));
    assert.deepEqual([load_row, saved_row], [true, false]);
    // And it is over.
    page.shows({});
    assert.deepEqual([page.red(), page.ids.troubles.hidden, page.ids.scripts.children.map((card) => card.names.has('bad'))], ['', true, [false]]);
  },
  'each box has its own red'() {
    const page = open();
    page.shows({ door: { open: false, listen: 'here', database: 'there' }, scripts: [script({ state: 'closed' })] });
    assert.equal(page.red(), 'all door');
    page.shows({ scripts: [script({ state: 'trouble', rounds: [round({ not_taken: 2, means: 'it refused the login' })] })] });
    assert.equal(page.red(), 'all base');
    page.shows({ collector: { looks: false, runs: false } });
    assert.equal(page.red(), 'all etl');
  },
  'a page that hears nothing does not look well'() {
    const page = open();
    page.shows({});
    page.later(5000);
    assert.deepEqual([page.ids.gone.hidden, page.document.body.names.has('is-old')], [true, false]);
    page.later(1);
    assert.deepEqual([page.ids.gone.hidden, page.document.body.names.has('is-old'), page.ids.all.textContent], [false, true, '']);
  },
  'each round has its own mark, and a pause is seen'() {
    const page = open(), at = (from, not_taken) => round({ from, until: from + 1000, not_taken, count: 2 });
    page.shows({ door: { open: true, listen: 'here', database: 'there', strangers: 2 }, scripts: [script({ rounds: [at(0, 0), at(300_000, 1), at(1_000_000, 2)] })] });
    const marks = page.ids.scripts.children[0].children[1].children.slice(0, 5).map((mark) => mark.className);
    assert.deepEqual(marks, ['cell', 'cell partly', 'cell gap', 'cell bad', 'cell none']);
    assert.equal(page.ids['door-at'].textContent, 'here. 2 sendings without one of these names');
  },
  async 'what is not heard, or cannot be drawn, does not look like now'() {
    let now = world({});
    const page = open((path) => path === '/legend' ? legend : now), is_old = () => { page.later(0); return !page.ids.gone.hidden; };
    await page.ask();
    assert.equal(page.ids.all.textContent, 'Everything comes and goes as it should');
    // It answers with an error, with an error that looks like an answer, and with something that this page does not understand.
    for (const answer of [null, { ...world({}), is_an_error: true }, { scripts: null }]) {
      now = world({});
      await page.ask();
      assert.equal(is_old(), false);
      now = answer;
      page.later(5001);
      await page.ask();
      assert.equal(is_old(), true, JSON.stringify(answer));
    }
    now = world({});
    await page.ask();
    assert.equal(is_old(), false);
  },
  async 'a source says for each system its numbers, or why there are none'() {
    const number = (value) => ({ value }), none = { why: 'old', means: 'the number was too old', from: '2027-01-01T10:20:30+01:00', seen: { kind: 'old', age_s: 90 } };
    const found = { values: [{ name: 'free', what: 'free space', unit: 'GB' }, { name: 'used', what: 'used space', unit: null }], last: { at: '2027-01-01T10:21:00+01:00', is_all: false, things: [{ name: '<i>a', itself: {}, values: [number(1.5), none] }, { name: 'b', itself: none, values: [] }] } };
    const page = open((path) => path === '/source?0' ? found : new Promise(() => {}));
    page.shows({});
    page.ids.sources.children[0].children[0].onclick();
    await new Promise((done) => setImmediate(done));
    const text = page.ids['panel-body'].textContent;
    assert.match(text, /<i>a 1\.5 GB The number was too old, since 10:20:30\. It was 90 seconds old when we noticed it/);
    assert.match(text, /b The number was too old.*These are the first 2\. There are more\. As it stood at 10:21:00/);
    assert.deepEqual(page.ids['panel-body'].all().filter((part) => part.names.has('bad')).map((part) => part.tag), ['td', 'td']);
  },
  'what happened to one sending stands step by step'() {
    const page = open(), pass = { at: 1000, lines: 10, bytes: 99, took: 'not_allowed', means: 'it refused the login', code: 401, ms: 7, copy: true };
    page.shows({ scripts: [script({ name: '<b>disks', state: 'trouble', rounds: [round({ not_taken: 1, count: 1, means: pass.means, passes: [pass] })] })] });
    page.ids.scripts.children[0].onclick();
    assert.equal(page.ids['panel-name'].textContent, '<b>disks');
    assert.match(page.ids['panel-body'].textContent, /We sent it on.*It refused the login its answer was 401, after 7 ms.*got that same answer.*We kept a copy/);
  },
};
await play(stories);
