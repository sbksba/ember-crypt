// The editor's half of the editor/engine agreement check.
//
// Runs the editor's own validate() and shareCode() under a DOM stub, so what is
// tested is the shipped code, not a re-implementation of it. Holds the result to
// tools/xcheck/expected.tsv, the same file ocd-core/tests/xcheck.rs uses.
//
//   node tools/xcheck/check_editor.js

const vm = require('vm');
const fs = require('fs');
const path = require('path');
const here = __dirname;
const html = fs.readFileSync(path.join(here, '..', 'editor.html'), 'utf8');
const script = html.slice(html.indexOf('<script>') + 8, html.lastIndexOf('</script>'));

const anything = () => new Proxy(function () {}, {
  get: (t, k) => (k === Symbol.toPrimitive ? () => '' : k in t ? t[k] : anything()),
  set: (t, k, v) => { t[k] = v; return true; },
  apply: () => anything(),
});
const els = {};
const el = (id) => (els[id] ??= Object.assign(anything(), {
  value: { kind: 'dungeon', name: 'x', w: '11', h: '9' }[id] ?? '',
  children: [], classList: { toggle() {}, add() {}, remove() {} },
  dataset: {}, style: {}, textContent: '', className: '',
  addEventListener() {}, appendChild() {},
  getContext: () => anything(), getBoundingClientRect: () => ({ left: 0, top: 0, width: 1, height: 1 }),
}));
const ctx = vm.createContext({
  document: { getElementById: el, createElement: () => el('_' + Math.random()) },
  window: { addEventListener() {} }, navigator: { clipboard: { writeText: async () => {} } },
  // A real URL object, so location.hostname and `new URL(..., href)` behave as
  // they do in a browser; the object-URL helpers are bolted on beside it.
  location: Object.assign(new URL('http://localhost:8081/editor.html'), { protocol: 'http:' }),
  URL: Object.assign(URL, { createObjectURL: () => '', revokeObjectURL() {} }),
  Blob: function () {}, TextEncoder, btoa, console,
});
vm.runInContext(script, ctx);

// The editor's own "load from text" path, replicated: it lives in a click
// handler, so it is the one piece that has to be restated here.
function load(text) {
  const cut = text.indexOf('\n---');
  if (cut < 0) return 'PARSE:missing the --- separator';
  const head = text.slice(0, cut);
  const rows = text.slice(cut + 4).split('\n').map(r => r.replace(/\s+$/, '')).filter(Boolean);
  const w = [...rows[0]].length;
  const bad = rows.findIndex(r => [...r].length !== w);
  if (bad >= 0) return `PARSE:row ${bad} is ${[...rows[bad]].length} wide, expected ${w}`;
  const known = new Set(vm.runInContext("GLYPHS.map(g => g.g)", ctx));
  for (let y = 0; y < rows.length; y++) {
    const cs = [...rows[y]];
    for (let x = 0; x < cs.length; x++)
      if (!known.has(cs[x])) return `PARSE:unknown glyph '${cs[x]}' at row ${y}, column ${x}`;
  }
  const kind = (head.match(/kind:\s*(\w+)/) || [])[1];
  el('kind').value = kind;
  ctx.__rows = rows;
  vm.runInContext(`reset(${w}, ${rows.length});
    __rows.forEach((r, y) => [...r].forEach((c, x) => { cells[y * ${w} + x] = c; }));`, ctx);
  if (kind !== 'dungeon' && !vm.runInContext("cells.includes('+')", ctx))
    return 'PARSE:no + door, so nothing can connect to it';
  const issues = vm.runInContext('validate()', ctx);
  return issues.length ? issues.join(' | ') : 'valid';
}

const out = [];
for (const block of fs.readFileSync(path.join(here, 'vectors.txt'), 'utf8').split('@@@\n')) {
  const nl = block.indexOf('\n');
  const label = block.slice(0, nl).trim(), text = block.slice(nl + 1);
  ctx.__t = text;
  out.push(`${label}\t${load(text)}\t${vm.runInContext('shareCode(__t)', ctx)}`);
}
const expected = Object.fromEntries(
  fs.readFileSync(path.join(here, 'expected.tsv'), 'utf8').trim().split('\n')
    .map(l => { const [k, v, c] = l.split('\t'); return [k, { v, c }]; }));

// Issue order is not part of the contract, so verdicts compare as sets.
const asSet = (s) => new Set(s.split(' | '));
const sameSet = (a, b) => a.size === b.size && [...a].every(x => b.has(x));

let failures = 0;
for (const line of out) {
  const [label, v, c] = line.split('\t');
  const want = expected[label];
  if (!want) { console.log(`${label}: missing from expected.tsv`); failures++; continue; }
  if (!sameSet(asSet(v), asSet(want.v))) {
    console.log(`${label}: verdict\n  editor: ${v}\n  engine: ${want.v}`); failures++;
  }
  if (c !== want.c) { console.log(`${label}: share link differs from the engine`); failures++; }
}
console.log(failures ? `${failures} disagreement(s)` : `editor agrees with the engine on ${out.length} vectors`);
process.exit(failures ? 1 : 0);
