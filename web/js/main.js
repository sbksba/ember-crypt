// Wiring. Two responsibilities, deliberately kept apart:
//
//   Scene — knows how to draw, knows nothing about rules.
//   App   — talks to the wasm engine, draws nothing itself.
//
// The interface never recomputes a rule: it asks `game.hints()` and greys out
// accordingly. If a button is enabled, its action is legal.

import init, { Game, decodeShare, inspectMap } from '../pkg/ocd_wasm.js';
import { BOARD_W, BOARD_H, TILE_W, TILE_H, WALL_H, project, depth, setGrid } from './iso.js';
import { Fx } from './fx.js';
import { Director } from './anim.js';
import { t, applyStaticText, detectLanguage, setLanguage, getLanguage, LANGUAGES } from './i18n.js';

const SPRITES = {
  player: `<svg viewBox="0 0 24 34"><path d="M12 1 5 7v13l7 6 7-6V7z" fill="#3d5f96"/><path d="M12 1 5 7l7 4 7-4z" fill="#5580c0"/><path d="M9 11h6v7l-3 3-3-3z" fill="#d9cdb4"/><circle cx="10" cy="14" r="1.1" fill="#1a1a22"/><circle cx="14" cy="14" r="1.1" fill="#1a1a22"/><path d="M12 26v6" stroke="#2a3f63" stroke-width="3"/></svg>`,
  wretch: `<svg viewBox="0 0 24 28"><path d="M12 4c5 0 8 4 8 9s-4 11-8 11-8-6-8-11 3-9 8-9z" fill="#8c2b24"/><path d="M7 11c2-2 8-2 10 0-1 3-9 3-10 0z" fill="#e6d9c2"/><circle cx="9.5" cy="12" r="1.3" fill="#1a0f0d"/><circle cx="14.5" cy="12" r="1.3" fill="#1a0f0d"/><path d="M8 19c2 2 6 2 8 0" stroke="#2b0f0d" stroke-width="1.4" fill="none"/></svg>`,
  warden: `<svg viewBox="0 0 28 42"><path d="M14 2c-3 0-5 2-5 5l1 4h8l1-4c0-3-2-5-5-5z" fill="#c9402b"/><path d="M14 0c1.5 2.5 3 4 3 6s-1.4 3-3 3-3-1-3-3 1.5-3.5 3-6z" fill="#ffb347"/><path d="M6 12h16l-2 20H8z" fill="#4a4038"/><path d="M8 15h12l-1 6H9z" fill="#e6d9c2"/><circle cx="11" cy="18" r="1.4" fill="#8c1d16"/><circle cx="17" cy="18" r="1.4" fill="#8c1d16"/><path d="M5 32h18l-1 8H6z" fill="#332c26"/></svg>`,
};

/** Spell bar layout. Costs mirror `SpellId` in the core; wording lives in i18n.js. */
const SPELLS = [
  { id: 'firebolt', ap: 1, ember: 1, nameKey: 'spellFireboltName', helpKey: 'spellFireboltHelp' },
  { id: 'frostNova', ap: 2, ember: 2, nameKey: 'spellFrostNovaName', helpKey: 'spellFrostNovaHelp' },
  { id: 'blink', ap: 1, ember: 1, nameKey: 'spellBlinkName', helpKey: 'spellBlinkHelp' },
];

/** Entity kind as reported by the engine -> translation key. */
const ACTOR_KEYS = { player: 'actorPlayer', wretch: 'actorWretch', warden: 'actorWarden' };

// ---------------------------------------------------------------------------
// Scene
// ---------------------------------------------------------------------------

class Scene {
  constructor(root, onTile) {
    this.root = root;
    this.board = root.querySelector('#board');
    this.tilesLayer = root.querySelector('#tiles');
    this.actorsLayer = root.querySelector('#actors');
    this.fx = new Fx(root.querySelector('#fx'));
    this.onTile = onTile;
    this.sprites = new Map();
    this.positions = new Map();
    this.tileEls = new Map();
    this.interactive = true;

    // The stylesheet draws tiles from these, so the projection stays defined in
    // one place. Before this, style.css hard-coded half the tile height as a
    // magic 16px, which silently broke the moment the tilt changed.
    const css = document.documentElement.style;
    css.setProperty('--t-w', TILE_W + 'px');
    css.setProperty('--t-h', TILE_H + 'px');
    css.setProperty('--t-h-half', TILE_H / 2 + 'px');

    this.stage = root.querySelector('#stage');
    this.scale = 1;
    this.grid = null;
    window.addEventListener('resize', () => this.focus());
  }

  /** Builds the tile grid once the dungeon's size is known. */
  buildGrid(w, h) {
    if (this.grid && this.grid.w === w && this.grid.h === h) return;
    this.grid = { w, h };
    setGrid(w, h);
    this.tilesLayer.innerHTML = '';
    this.tileEls.clear();
    this.board.style.width = BOARD_W + 'px';
    this.board.style.height = BOARD_H + 'px';
    this.fx.resize();
    this.buildTiles(w, h);
  }

  /**
   * Centres the view on the player. The board used to be scaled to fit the
   * screen, which stops working the moment the map is larger than the screen:
   * now the camera moves instead.
   */
  focus(pos) {
    if (pos) this.focused = pos;
    const at = this.focused;
    if (!at) return;
    const p = project(at.x, at.y);
    const x = this.stage.clientWidth / 2 - p.x * this.scale;
    const y = this.stage.clientHeight / 2 - p.y * this.scale;
    this.board.style.transform = `translate3d(${x}px, ${y}px, 0) scale(${this.scale})`;
  }

  buildTiles(w, h) {
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const p = project(x, y);
        const el = document.createElement('button');
        el.className = 'tile';
        el.type = 'button';
        el.style.left = p.x - TILE_W / 2 + 'px';
        el.style.top = p.y - TILE_H / 2 + 'px';
        el.style.zIndex = depth(x, y, 0);
        el.dataset.x = x;
        el.dataset.y = y;
        el.setAttribute('aria-label', t('tileLabel', x + 1, y + 1));
        el.addEventListener('click', () => {
          if (this.interactive) this.onTile(x, y);
        });
        this.tilesLayer.appendChild(el);
        this.tileEls.set(`${x},${y}`, el);
      }
    }
  }

  // -- entities -------------------------------------------------------------

  sprite(id) {
    return this.sprites.get(id);
  }

  posOf(id) {
    return this.positions.get(id);
  }

  add(id, kind, pos) {
    if (this.sprites.has(id)) return;
    const el = document.createElement('div');
    el.className = `actor actor--${kind}`;
    el.innerHTML = `${SPRITES[kind] ?? SPRITES.wretch}<span class="actor__bar"><i></i></span>`;
    el.title = t(ACTOR_KEYS[kind] ?? kind);
    this.actorsLayer.appendChild(el);
    this.sprites.set(id, el);
    this.place(id, pos);
  }

  place(id, pos) {
    const el = this.sprites.get(id);
    if (!el) return;
    const p = project(pos.x, pos.y);
    el.style.transform = `translate3d(${p.x}px, ${p.y}px, 0)`;
    el.style.zIndex = depth(pos.x, pos.y, 5);
    this.positions.set(id, { x: pos.x, y: pos.y });
  }

  face(id, from, to) {
    const el = this.sprites.get(id);
    if (!el) return;
    const left = to.x - from.x < 0 || to.y - from.y > 0;
    el.classList.toggle('actor--flip', left);
  }

  setHp(id, hp) {
    const el = this.sprites.get(id);
    if (!el) return;
    const max = Number(el.dataset.maxHp || 1);
    el.querySelector('.actor__bar i').style.width = `${Math.max(0, (hp / max) * 100)}%`;
    if (id === 0) this.setPlayerHp(hp, max);
  }

  hurt(id) {
    const el = this.sprites.get(id);
    if (!el) return;
    el.classList.remove('is-hurt');
    void el.offsetWidth;
    el.classList.add('is-hurt');
  }

  cast(id) {
    const el = this.sprites.get(id);
    if (!el) return;
    el.classList.remove('is-casting');
    void el.offsetWidth;
    el.classList.add('is-casting');
  }

  async dissolve(id, ms) {
    const el = this.sprites.get(id);
    if (!el) return;
    if (ms > 0) {
      const a = el.animate(
        [
          { opacity: 1, filter: 'brightness(1)' },
          { opacity: 0, filter: 'brightness(2.4)' },
        ],
        { duration: ms, easing: 'ease-in' },
      );
      await a.finished.catch(() => {});
    }
    el.remove();
    this.sprites.delete(id);
    this.positions.delete(id);
  }

  // -- displayed state ------------------------------------------------------

  /** Realigns the whole view on the engine's state. Safety net. */
  sync(state) {
    this.buildGrid(state.dims.w, state.dims.h);
    const seen = new Set();
    for (const e of state.entities) {
      if (e.hp <= 0) continue;
      // A creature standing in the dark is not drawn at all — that is the whole
      // point of the fog. The player is always drawn.
      const lit = state.visible[e.pos.y * state.dims.w + e.pos.x];
      if (e.id !== 0 && !lit) continue;
      seen.add(e.id);
      if (!this.sprites.has(e.id)) this.add(e.id, e.kind, e.pos);
      const el = this.sprites.get(e.id);
      el.dataset.maxHp = e.maxHp;
      el.classList.toggle('is-slowed', e.slowed);
      this.place(e.id, e.pos);
      this.setHp(e.id, e.hp);
    }
    for (const id of [...this.sprites.keys()]) {
      if (!seen.has(id)) this.dissolve(id, 0);
    }

    const w = state.dims.w;
    state.tiles.forEach((t, i) => {
      const x = i % w;
      const y = Math.floor(i / w);
      const el = this.tileEls.get(`${x},${y}`);
      if (!el) return;
      el.dataset.kind = t;
      el.style.setProperty('--wall-h', t === 'wall' ? WALL_H + 'px' : '0px');
      // Fog is current line of sight only: an unlit tile is simply not drawn.
      el.classList.toggle('is-dark', !state.visible[i]);
      el.classList.toggle('is-arena', inRect(state.arena, x, y));
    });

    this.setTurn(state.turn, state.ap, state.ember);
    this.setPhase(state.phase);
    this.markDanger(
      state.entities.filter((e) => e.hp > 0).flatMap((e) => e.telegraph ?? []),
    );
    const boss = state.entities.find(
      (e) => e.kind === 'warden' && e.hp > 0 && state.visible[e.pos.y * state.dims.w + e.pos.x],
    );
    this.setBoss(boss);
    this.focus(state.entities.find((e) => e.id === 0).pos);
    this.state = state;
  }

  setPlayerHp(hp, max) {
    this.root.querySelector('#hp-fill').style.width = `${Math.max(0, (hp / max) * 100)}%`;
    this.root.querySelector('#hp-text').textContent = `${Math.max(0, hp)} / ${max}`;
    this.root.querySelector('#hp').classList.toggle('is-low', hp <= max * 0.3);
  }

  setBoss(boss) {
    const bar = this.root.querySelector('#boss');
    if (!boss) {
      bar.hidden = true;
      return;
    }
    bar.hidden = false;
    bar.querySelector('#boss-fill').style.width = `${(boss.hp / boss.maxHp) * 100}%`;
    bar.querySelector('#boss-text').textContent = `${boss.hp} / ${boss.maxHp}`;
  }

  setTurn(turn, ap, ember) {
    this.root.querySelector('#turn').textContent = turn;
    if (ap !== undefined) this.setAp(ap);
    if (ember !== undefined) this.setEmber(ember);
  }

  setAp(v) {
    this.ap = v;
    pips(this.root.querySelector('#ap'), v, 3);
  }

  setEmber(v) {
    this.ember = v;
    pips(this.root.querySelector('#ember'), v, 4);
  }

  setPhase(phase) {
    this.root.dataset.phase = phase;
  }

  markDanger(tiles) {
    this.tileEls.forEach((el) => el.classList.remove('is-danger'));
    tiles.forEach((t) => this.tileEls.get(`${t.x},${t.y}`)?.classList.add('is-danger'));
  }

  markTargets(tiles, kind) {
    this.tileEls.forEach((el) => {
      el.classList.remove('is-move', 'is-cast', 'is-hit');
    });
    const cls = kind === 'move' ? 'is-move' : kind === 'hit' ? 'is-hit' : 'is-cast';
    tiles.forEach((t) => this.tileEls.get(`${t.x},${t.y}`)?.classList.add(cls));
  }

  setInteractive(on) {
    this.interactive = on;
    this.root.dataset.busy = on ? 'false' : 'true';
  }

  flashDecay(dmg) {
    const el = this.root.querySelector('#decay');
    el.textContent = t('embersDying', dmg);
    el.classList.remove('is-on');
    void el.offsetWidth;
    el.classList.add('is-on');
  }

  showEnd(victory, rounds) {
    const el = this.root.querySelector('#end');
    el.hidden = false;
    el.querySelector('.card__title').textContent = t(victory ? 'victoryTitle' : 'defeatTitle');
    el.querySelector('.card__sub').textContent = t(
      victory ? 'victoryBody' : 'defeatBody',
      rounds,
    );
    el.dataset.victory = victory;
  }

  hideEnd() {
    this.root.querySelector('#end').hidden = true;
  }

  say(msg) {
    const el = this.root.querySelector('#log');
    el.textContent = msg;
    el.classList.remove('is-on');
    void el.offsetWidth;
    el.classList.add('is-on');
  }
}

function inRect(r, x, y) {
  return x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h;
}

function pips(container, value, max) {
  container.innerHTML = '';
  for (let i = 0; i < max; i++) {
    const p = document.createElement('i');
    if (i < value) p.className = 'on';
    container.appendChild(p);
  }
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

class App {
  constructor(root) {
    this.root = root;
    this.armed = null;
    this.scene = new Scene(root, (x, y) => this.onTile(x, y));
    this.director = new Director(this.scene, this.scene.fx);
    this.buildLanguageButtons();
    this.buildSpellBar();
    this.wire();
  }

  /**
   * Starts a run. `mapText` plays a community dungeon instead of a generated
   * one; the seed still drives crits, spawns and the warden, so a shared map
   * replays from `(map, seed, actions)` exactly as a generated one does from
   * `(seed, actions)`.
   */
  start(seed, mapText = this.mapText) {
    this.seed = seed >>> 0;
    this.mapText = mapText;
    this.game = mapText ? Game.fromMap(mapText, this.seed) : new Game(this.seed);
    this.armed = null;
    this.scene.hideEnd();
    this.scene.fx.clear();
    this.scene.sync(this.game.snapshot());
    this.root.querySelector('#seed').textContent = this.seed;
    this.refreshHints();
  }

  buildLanguageButtons() {
    const box = this.root.querySelector('#langs');
    box.innerHTML = '';
    LANGUAGES.forEach((lang) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'lang';
      b.dataset.lang = lang.code;
      // Each language is named in its own language, so it stays recognisable
      // whatever the current selection is.
      b.textContent = lang.label;
      b.addEventListener('click', () => {
        setLanguage(lang.code);
        this.relabel();
      });
      box.appendChild(b);
    });
  }

  /** Re-renders every piece of text after a language change. */
  relabel() {
    applyStaticText(document);
    this.buildSpellBar();
    this.root
      .querySelectorAll('.lang')
      .forEach((b) => b.classList.toggle('is-on', b.dataset.lang === getLanguage()));
    if (this.game) this.refreshHints();
  }

  /** Back to the menu: a fresh run is set up behind the overlay, so pressing
   *  play never drops the player into a finished board. */
  showMenu() {
    this.scene.hideEnd();
    this.start(randomSeed(), this.mapText);
    this.root.querySelector('#menu').hidden = false;
  }

  hideMenu() {
    this.root.querySelector('#menu').hidden = true;
  }

  buildSpellBar() {
    const bar = this.root.querySelector('#spells');
    bar.innerHTML = '';
    SPELLS.forEach((s) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'spell';
      b.dataset.spell = s.id;
      b.innerHTML = `<span class="spell__name">${t(s.nameKey)}</span>
        <span class="spell__cost">${t('apCost', s.ap, s.ember)}</span>`;
      b.title = t(s.helpKey);
      b.addEventListener('click', () => this.arm(s.id));
      bar.appendChild(b);
    });
  }

  wire() {
    this.root.querySelector('#end-turn').addEventListener('click', () => this.act({ type: 'endTurn' }));
    this.root.querySelector('#undo').addEventListener('click', () => {
      if (this.director.playing) return;
      this.armed = null;
      this.scene.sync(this.game.undo());
      this.refreshHints();
    });
    this.root.querySelector('#play').addEventListener('click', () => this.hideMenu());
    this.root.querySelector('#map-load').addEventListener('click', () => this.loadMap());
    this.root.querySelector('#to-menu').addEventListener('click', () => this.showMenu());
    this.root.querySelector('#again').addEventListener('click', () => this.start(randomSeed()));
    this.root.querySelector('#new').addEventListener('click', () => this.start(randomSeed()));

    // Skip the animation: any press while a sequence is playing.
    const skip = (e) => {
      if (this.director.playing) {
        this.director.skip();
        e.preventDefault();
      }
    };
    this.root.querySelector('#stage').addEventListener('pointerdown', skip);
    window.addEventListener('keydown', (e) => {
      if (e.key === ' ' || e.key === 'Escape') skip(e);
      if (e.key === 'Enter' && !this.director.playing) this.act({ type: 'endTurn' });
      if (['1', '2', '3'].includes(e.key)) this.arm(SPELLS[Number(e.key) - 1].id);
    });

    const speed = this.root.querySelector('#speed');
    speed.addEventListener('click', () => {
      const next = { 1: 2, 2: 4, 4: 1 }[Number(speed.dataset.v)] ?? 1;
      speed.dataset.v = next;
      speed.textContent = `×${next}`;
      this.director.setSpeed(next);
    });
  }

  /** Validates pasted map text and, if it is playable, starts a run on it. */
  loadMap(text = this.root.querySelector('#map-text').value) {
    const msg = this.root.querySelector('#map-msg');
    try {
      const report = inspectMap(text);
      if (report.issues.length) throw new Error(report.issues.join('; '));
      this.start(randomSeed(), text);
      msg.className = 'ok';
      msg.textContent = t('mapLoaded', report.name);
      return true;
    } catch (err) {
      msg.className = 'bad';
      msg.textContent = t('mapRejected', err?.message ?? err);
      return false;
    }
  }

  arm(id) {
    if (this.director.playing) return;
    this.armed = this.armed === id ? null : id;
    this.refreshHints();
  }

  /** Recomputes highlights and buttons from the engine, never from the UI. */
  refreshHints() {
    const hints = this.game.hints();
    this.hints = hints;
    this.scene.markDanger(hints.danger);

    const available = new Set(
      hints.actions.filter((a) => a.type === 'cast').map((a) => a.spell),
    );
    this.root.querySelectorAll('.spell').forEach((b) => {
      const ok = available.has(b.dataset.spell);
      b.disabled = !ok;
      b.classList.toggle('is-armed', this.armed === b.dataset.spell);
    });

    if (this.armed) {
      const targets = hints.actions
        .filter((a) => a.type === 'cast' && a.spell === this.armed)
        .map((a) => a.target);
      this.scene.markTargets(targets, 'cast');
    } else {
      const strikes = hints.actions.filter((a) => a.type === 'attack').map((a) => a.target);
      this.scene.markTargets(hints.reachable, 'move');
      strikes.forEach((t) =>
        this.scene.tileEls.get(`${t.x},${t.y}`)?.classList.add('is-hit'),
      );
    }
  }

  onTile(x, y) {
    if (this.director.playing) return;
    const matches = (a) =>
      (a.to && a.to.x === x && a.to.y === y) || (a.target && a.target.x === x && a.target.y === y);

    if (this.armed) {
      const cast = this.hints.actions.find(
        (a) => a.type === 'cast' && a.spell === this.armed && matches(a),
      );
      if (cast) {
        this.armed = null;
        return this.act(cast);
      }
      this.scene.say(t('outOfRange'));
      return;
    }
    const strike = this.hints.actions.find((a) => a.type === 'attack' && matches(a));
    if (strike) return this.act(strike);
    const move = this.hints.actions.find((a) => a.type === 'moveTo' && matches(a));
    if (move) return this.act(move);
    this.scene.say(t('nothingHere'));
  }

  async act(action) {
    if (this.director.playing) return;
    let out;
    try {
      out = this.game.applyAction(action);
    } catch (err) {
      // Should never happen: we only ever offer legal actions.
      this.scene.say(t('actionRefused', err?.error ?? err));
      return;
    }
    await this.director.play(out.events, out.state);
    this.refreshHints();
  }
}

/** Unsigned 32-bit seed. `| 0` would yield negatives, which cast to 0 in Rust. */
function randomSeed() {
  return (Math.random() * 2 ** 32) >>> 0;
}

// ---------------------------------------------------------------------------

// The loading veil is opaque: if startup fails uncaught, the player is left
// staring at a silent black screen. Show the error in its place instead.
// Language is resolved before `init()`, so even a boot failure is reported in
// the player's language rather than always in English.
setLanguage(detectLanguage());

init()
  .then(() => {
    const app = new App(document.querySelector('#app'));
    app.relabel();

    // A run is always set up first, so the board is drawn behind the menu
    // rather than showing an empty stage. `?seed=` skips the menu entirely,
    // which keeps shared links landing straight in the fight.
    const params = new URLSearchParams(location.search);
    const seed = Number(params.get('seed'));

    // A shared dungeon travels as one link, so the game accepts community maps
    // with no backend at all.
    const code = params.get('map');
    let shared = null;
    if (code) {
      try {
        shared = decodeShare(code);
        document.querySelector('#map-text').value = shared;
      } catch (err) {
        console.error(err);
      }
    }

    if (shared && app.loadMap(shared) && Number.isFinite(seed) && seed) {
      app.hideMenu();
    } else if (shared) {
      app.showMenu();
    } else if (Number.isFinite(seed) && seed) {
      app.hideMenu();
      app.start(seed);
    } else {
      app.showMenu();
    }
    document.querySelector('#loading')?.remove();
  })
  .catch((err) => {
    console.error(err);
    const l = document.querySelector('#loading');
    if (l) l.textContent = t('bootFailed', err?.message ?? err);
  });
