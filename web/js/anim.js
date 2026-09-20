// The director. It consumes the event stream produced by the Rust core and
// decides how long each beat lasts on screen.
//
// This is where — and only where — milliseconds are mentioned. The engine knows
// nothing about time; the view knows nothing about rules.
//
// Two non-negotiable requirements in a turn-based game:
//   - input is locked while a sequence plays;
//   - the player can always skip (`skip`) straight to the final state.
// Without the second, the 200th attack of a run becomes a chore.

import { alongPath, project } from './iso.js';
import { t } from './i18n.js';

/** Base durations in ms, before the speed multiplier is applied. */
const D = {
  stepPerTile: 130,
  swing: 200,
  impact: 260,
  death: 380,
  bolt: 260,
  nova: 420,
  blink: 300,
  telegraph: 420,
  lance: 520,
  spawn: 340,
  decay: 420,
  turnBreak: 180,
};

const SPELL_LOOK = {
  firebolt: { color: '#ff8a34', ring: '#ffb457' },
  frostNova: { color: '#7fd4ff', ring: '#bfeaff' },
  blink: { color: '#c79bff', ring: '#e0c8ff' },
};

export class Director {
  /**
   * @param scene DOM renderer (see main.js): moves and updates sprites, and
   *              never knows a rule.
   * @param fx    canvas layer.
   */
  constructor(scene, fx) {
    this.scene = scene;
    this.fx = fx;
    this.speed = 1;
    this.skipping = false;
    this.playing = false;
    this.reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  }

  setSpeed(mult) {
    this.speed = mult;
  }

  /** Cuts the running sequence short: everything plays back with no waiting. */
  skip() {
    if (this.playing) this.skipping = true;
  }

  wait(ms) {
    if (this.skipping || this.reduced) return Promise.resolve();
    return new Promise((r) => setTimeout(r, ms / this.speed));
  }

  /**
   * Plays a sequence, then settles the view on the final state. Even when
   * skipped, the displayed state at the end is exactly the engine's: an
   * animation cannot make the display drift away from the game.
   */
  async play(events, finalState) {
    this.playing = true;
    this.skipping = false;
    this.scene.setInteractive(false);
    try {
      for (const ev of events) {
        await this.one(ev);
      }
    } finally {
      this.fx.clear();
      this.scene.sync(finalState);
      this.playing = false;
      this.skipping = false;
      this.scene.setInteractive(true);
    }
  }

  async one(ev) {
    switch (ev.type) {
      case 'moved':
        return this.moved(ev);
      case 'attackSwing':
        return this.swing(ev);
      case 'spellCast':
        return this.spell(ev);
      case 'damaged':
        return this.damaged(ev);
      case 'died':
        return this.died(ev);
      case 'spawned':
        return this.spawned(ev);
      case 'telegraph':
        return this.telegraph(ev);
      case 'lanceFired':
        return this.lance(ev);
      case 'embersDying':
        return this.decay(ev);
      case 'blocked':
        return this.blocked(ev);
      case 'emberChanged':
        this.scene.setEmber(ev.value);
        return;
      case 'apChanged':
        this.scene.setAp(ev.value);
        return;
      case 'turnStarted':
        this.scene.setTurn(ev.turn, ev.ap, ev.ember);
        return this.wait(D.turnBreak);
      case 'phaseChanged':
        this.scene.setPhase(ev.phase);
        return;
      case 'gameOver':
        return this.scene.showEnd(ev.victory, ev.turns);
      default:
        return;
    }
  }

  // -- handlers -------------------------------------------------------------

  async moved(ev) {
    const path = ev.path;
    if (path.length < 2) return;
    const el = this.scene.sprite(ev.who);
    if (!el) return;
    const ms = D.stepPerTile * (path.length - 1);

    if (this.skipping || this.reduced) {
      this.scene.place(ev.who, path[path.length - 1]);
      return;
    }

    this.scene.face(ev.who, path[0], path[1]);
    const frames = [];
    const steps = (path.length - 1) * 4;
    for (let i = 0; i <= steps; i++) {
      const t = i / steps;
      const p = alongPath(path, t);
      // A small hop on each tile crossed: it reads better than linear motion.
      const hop = Math.abs(Math.sin(t * (path.length - 1) * Math.PI)) * 5;
      frames.push({
        offset: t,
        transform: `translate3d(${p.x}px, ${p.y - hop}px, 0)`,
      });
    }
    const anim = el.animate(frames, { duration: ms / this.speed, easing: 'linear' });
    await anim.finished.catch(() => {});
    this.scene.place(ev.who, path[path.length - 1]);
  }

  async swing(ev) {
    const el = this.scene.sprite(ev.who);
    const from = this.scene.posOf(ev.who);
    if (el && from && !this.skipping && !this.reduced) {
      const a = project(from.x, from.y);
      const b = project(ev.at.x, ev.at.y);
      const lunge = { x: a.x + (b.x - a.x) * 0.34, y: a.y + (b.y - a.y) * 0.34 };
      el.animate(
        [
          { transform: `translate3d(${a.x}px, ${a.y}px, 0)` },
          { transform: `translate3d(${lunge.x}px, ${lunge.y}px, 0)`, offset: 0.45 },
          { transform: `translate3d(${a.x}px, ${a.y}px, 0)` },
        ],
        { duration: D.swing / this.speed, easing: 'ease-out' },
      );
    }
    await this.wait(D.swing * 0.6);
    this.fx.burst(ev.at, { count: 10, color: '#ffd2b0', speed: 90, life: 0.3, up: 30 });
  }

  async spell(ev) {
    const look = SPELL_LOOK[ev.spell] ?? SPELL_LOOK.firebolt;
    this.scene.cast(ev.who);

    if (ev.spell === 'blink') {
      this.fx.ring(ev.from, { color: look.ring });
      this.fx.beam(ev.from, ev.to, { color: look.color, width: 7, life: 0.22 });
      await this.wait(D.blink * 0.5);
      this.scene.place(ev.who, ev.to);
      this.fx.ring(ev.to, { color: look.ring });
      this.fx.burst(ev.to, { count: 16, color: look.color, speed: 110, life: 0.4 });
      await this.wait(D.blink * 0.5);
      return;
    }

    if (ev.spell === 'frostNova') {
      this.fx.ring(ev.from, { color: look.ring, life: 0.6 });
      ev.area.forEach((t) =>
        this.fx.burst(t, { count: 14, color: look.color, speed: 70, life: 0.5, up: 50 }),
      );
      this.fx.kick(5);
      await this.wait(D.nova);
      return;
    }

    // Firebolt: the trail follows the tiles the engine actually walked, not an
    // arbitrary straight line, so it stops exactly where the rules say it does.
    let prev = ev.from;
    for (const tile of ev.area) {
      this.fx.beam(prev, tile, { color: look.color, width: 6, life: 0.2 });
      prev = tile;
      await this.wait(D.bolt / Math.max(ev.area.length, 1));
    }
    this.fx.burst(ev.to, { count: 22, color: look.color, speed: 140, life: 0.5 });
    this.fx.ring(ev.to, { color: look.ring });
    this.fx.kick(4);
    await this.wait(D.impact * 0.4);
  }

  async damaged(ev) {
    const at = this.scene.posOf(ev.who);
    this.scene.setHp(ev.who, ev.remaining);
    if (at) {
      this.fx.number(at, `-${ev.amount}`, {
        color: ev.crit ? '#ffd45e' : '#ff9d8f',
        life: ev.crit ? 1.1 : 0.85,
      });
      this.fx.burst(at, {
        count: ev.crit ? 24 : 12,
        color: ev.crit ? '#ffcf5e' : '#c2262a',
        speed: ev.crit ? 160 : 100,
        life: 0.45,
      });
    }
    this.scene.hurt(ev.who);
    this.fx.kick(ev.crit ? 9 : 5);
    await this.wait(ev.crit ? D.impact * 1.3 : D.impact);
  }

  async died(ev) {
    this.fx.burst(ev.at, { count: 30, color: '#8a1d20', speed: 130, life: 0.7, up: 40 });
    this.fx.ring(ev.at, { color: '#e0dcd0', life: 0.5 });
    await this.scene.dissolve(ev.who, this.skipping ? 0 : D.death / this.speed);
    await this.wait(D.death * 0.3);
  }

  async spawned(ev) {
    this.scene.add(ev.who, ev.kind, ev.at);
    this.fx.ring(ev.at, { color: '#b3302f', life: 0.5 });
    this.fx.burst(ev.at, { count: 18, color: '#7d1a1d', speed: 80, life: 0.5, up: 55 });
    await this.wait(D.spawn);
  }

  async telegraph(ev) {
    this.scene.markDanger(ev.area);
    this.fx.scorch(ev.area, { color: '#a8341f', life: 0.35 });
    await this.wait(D.telegraph);
  }

  async lance(ev) {
    if (ev.area.length) {
      this.fx.beam(ev.area[0], ev.area[ev.area.length - 1], {
        color: '#ffb347',
        width: 16,
        life: 0.4,
      });
    }
    this.fx.scorch(ev.area, { color: '#ff6a2a' });
    this.fx.kick(12);
    await this.wait(D.lance);
    this.scene.markDanger([]);
  }

  async decay(ev) {
    this.scene.flashDecay(ev.damage);
    await this.wait(D.decay);
  }

  async blocked(ev) {
    this.fx.ring(ev.at, { color: '#8fd7ff', life: 0.4 });
    this.fx.number(ev.at, t('frozen'), { color: '#bfeaff', life: 0.7, dy: -24 });
    await this.wait(D.impact * 0.8);
  }
}
