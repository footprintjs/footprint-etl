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
/** A new page, as the browser has it after loading. */
function open() {
  const ids = {}, tool = new Part('section'), every = [], time = { now: 0 };
  for (const [tag, id] of file('body.html').matchAll(/<[^>]*\bid="([a-z-]+)"[^>]*>/g)) { ids[id] = new Part('div'); ids[id].hidden = /\shidden\b/.test(tag); }
  const document = { title: '', hidden: true, activeElement: null, body: new Part('body'), documentElement: new Part('html'), getElementById: (id) => ids[id] ?? null, createElement: (tag) => new Part(tag), createElementNS: (_, tag) => new Part(tag), querySelector: (what) => what === '.tool' ? tool : null };
  const its = { document, CSS: { escape: (text) => text }, matchMedia: () => ({ matches: false }), performance: time && { now: () => time.now }, setTimeout: () => 0, setInterval: (what) => every.push(what), addEventListener: () => {}, requestAnimationFrame: () => 0, fetch: () => new Promise(() => {}) };
  const draw = new Function(...Object.keys(its), `${file('says.js')}\n${file('screen.js')}\nreturn (n, l) => { legend = l; heard = performance.now(); draw(n); };`)(...Object.values(its));
  const shows = (change) => draw(world(change), legend);
  return { ids, document, shows, red: () => Object.entries(ids).filter(([, part]) => part.names.has('bad')).map(([id]) => id).sort().join(' '), later: (ms) => { time.now += ms; every.forEach((what) => what()); } };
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
  'what happened to one sending stands step by step'() {
    const page = open(), pass = { at: 1000, lines: 10, bytes: 99, took: 'not_allowed', means: 'it refused the login', code: 401, ms: 7, copy: true };
    page.shows({ scripts: [script({ name: '<b>disks', state: 'trouble', rounds: [round({ not_taken: 1, count: 1, means: pass.means, passes: [pass] })] })] });
    page.ids.scripts.children[0].onclick();
    assert.equal(page.ids['panel-name'].textContent, '<b>disks');
    assert.match(page.ids['panel-body'].textContent, /We sent it on.*It refused the login its answer was 401, after 7 ms.*got that same answer.*We kept a copy/);
  },
};
play(stories);
