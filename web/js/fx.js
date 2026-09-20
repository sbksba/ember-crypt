// Effects layer. Everything numerous and short-lived lives here, on a canvas:
// hundreds of DOM particles will not hold 60 fps on a phone. The DOM keeps what
// must stay clickable and readable (tiles, sprites, HUD).

import { BOARD_W, BOARD_H, diamond, project } from './iso.js';

const GRAVITY = 380;

export class Fx {
  constructor(canvas) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d');
    this.particles = [];
    this.beams = [];
    this.floats = [];
    this.shake = 0;
    this.last = performance.now();
    this.resize();
    this.loop = this.loop.bind(this);
    requestAnimationFrame(this.loop);
  }

  resize() {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.canvas.width = BOARD_W * dpr;
    this.canvas.height = BOARD_H * dpr;
    this.canvas.style.width = BOARD_W + 'px';
    this.canvas.style.height = BOARD_H + 'px';
    this.ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    this.dpr = dpr;
  }

  // -- emitters -------------------------------------------------------------

  burst(tile, { count = 18, color = '#ff7a3c', speed = 120, life = 0.55, up = 60 } = {}) {
    const c = project(tile.x, tile.y);
    for (let i = 0; i < count; i++) {
      const a = Math.random() * Math.PI * 2;
      const s = speed * (0.4 + Math.random() * 0.8);
      this.particles.push({
        x: c.x,
        y: c.y,
        vx: Math.cos(a) * s,
        // Squash the vertical component: in isometric view the ground axis is
        // flatter than the screen axis, otherwise the spray shoots straight up.
        vy: Math.sin(a) * s * 0.5 - up,
        life,
        max: life,
        color,
        r: 1.5 + Math.random() * 2.5,
      });
    }
  }

  /** Projectile trail between two tiles. */
  beam(from, to, { color = '#ff9a3c', width = 5, life = 0.28 } = {}) {
    this.beams.push({
      a: project(from.x, from.y),
      b: project(to.x, to.y),
      color,
      width,
      life,
      max: life,
    });
  }

  /** Sheet of fire across a list of tiles (the warden's lance). */
  scorch(tiles, { color = '#ff5a2a', life = 0.5 } = {}) {
    tiles.forEach((t, i) => {
      setTimeout(
        () => this.burst(t, { count: 10, color, speed: 90, life: 0.4, up: 40 }),
        i * 24,
      );
    });
  }

  ring(tile, { color = '#8fd7ff', life = 0.45 } = {}) {
    this.floats.push({ kind: 'ring', tile, color, life, max: life });
  }

  /** Floating number (damage, healing, ember). */
  number(tile, text, { color = '#ffd9d0', life = 0.9, dy = -34 } = {}) {
    const c = project(tile.x, tile.y);
    this.floats.push({ kind: 'text', x: c.x, y: c.y - 18, text, color, life, max: life, dy });
  }

  kick(amount = 6) {
    this.shake = Math.max(this.shake, amount);
  }

  clear() {
    this.particles.length = 0;
    this.beams.length = 0;
    this.floats.length = 0;
    this.shake = 0;
  }

  // -- loop -----------------------------------------------------------------

  loop(now) {
    const dt = Math.min((now - this.last) / 1000, 0.05);
    this.last = now;
    const ctx = this.ctx;
    ctx.clearRect(0, 0, BOARD_W, BOARD_H);

    ctx.save();
    if (this.shake > 0.2) {
      ctx.translate((Math.random() - 0.5) * this.shake, (Math.random() - 0.5) * this.shake);
      this.shake *= 0.86;
    }

    ctx.globalCompositeOperation = 'lighter';

    for (let i = this.beams.length - 1; i >= 0; i--) {
      const b = this.beams[i];
      b.life -= dt;
      if (b.life <= 0) {
        this.beams.splice(i, 1);
        continue;
      }
      const t = b.life / b.max;
      ctx.globalAlpha = t;
      ctx.strokeStyle = b.color;
      ctx.lineWidth = b.width * t;
      ctx.lineCap = 'round';
      ctx.beginPath();
      ctx.moveTo(b.a.x, b.a.y);
      ctx.lineTo(b.b.x, b.b.y);
      ctx.stroke();
    }

    for (let i = this.particles.length - 1; i >= 0; i--) {
      const p = this.particles[i];
      p.life -= dt;
      if (p.life <= 0) {
        this.particles.splice(i, 1);
        continue;
      }
      p.vy += GRAVITY * dt;
      p.x += p.vx * dt;
      p.y += p.vy * dt;
      const t = p.life / p.max;
      ctx.globalAlpha = t;
      ctx.fillStyle = p.color;
      ctx.beginPath();
      ctx.arc(p.x, p.y, p.r * t, 0, Math.PI * 2);
      ctx.fill();
    }

    ctx.globalCompositeOperation = 'source-over';

    for (let i = this.floats.length - 1; i >= 0; i--) {
      const f = this.floats[i];
      f.life -= dt;
      if (f.life <= 0) {
        this.floats.splice(i, 1);
        continue;
      }
      const t = f.life / f.max;
      ctx.globalAlpha = t;
      if (f.kind === 'ring') {
        const pts = diamond(f.tile.x, f.tile.y);
        const grow = 1 + (1 - t) * 0.9;
        ctx.save();
        const c = project(f.tile.x, f.tile.y);
        ctx.translate(c.x, c.y);
        ctx.scale(grow, grow);
        ctx.translate(-c.x, -c.y);
        ctx.strokeStyle = f.color;
        ctx.lineWidth = 3;
        ctx.beginPath();
        pts.forEach((p, k) => (k ? ctx.lineTo(p[0], p[1]) : ctx.moveTo(p[0], p[1])));
        ctx.closePath();
        ctx.stroke();
        ctx.restore();
      } else {
        ctx.font = '700 17px Georgia, "Times New Roman", serif';
        ctx.textAlign = 'center';
        ctx.lineWidth = 3;
        ctx.strokeStyle = 'rgba(12,10,9,.85)';
        const y = f.y + f.dy * (1 - t);
        ctx.strokeText(f.text, f.x, y);
        ctx.fillStyle = f.color;
        ctx.fillText(f.text, f.x, y);
      }
    }

    ctx.restore();
    requestAnimationFrame(this.loop);
  }
}
