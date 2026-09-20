// Isometric projection. One source of truth for both layers: the DOM tiles and
// the canvas effects read the same function, so a particle always lands exactly
// on the tile it aims at.
//
// We deliberately do NOT tilt the container with `rotateX`/`rotateZ`: that would
// flatten sprites and projectiles into the ground plane too. We project the
// coordinates instead, and anything that should stand upright stays upright.

export const TILE_W = 64;

/**
 * Camera tilt: tile height divided by tile width.
 *
 *   0.50  classic 2:1 isometry — widest and shortest, but the side faces of a
 *         wall hide the tiles behind it
 *   0.58  true 30-degree isometry
 *   0.66  current setting
 *   1.00  straight down, tiles become squares stood on a corner
 *
 * `?tilt=0.62` overrides it at runtime so the value can be dialled in against
 * the real board instead of a mock-up. Out-of-range values are ignored rather
 * than allowed to produce a degenerate projection.
 */
function readTilt(fallback) {
  const raw = Number(new URLSearchParams(location.search).get('tilt'));
  return Number.isFinite(raw) && raw >= 0.4 && raw <= 1 ? raw : fallback;
}

export const TILT = readTilt(0.66);
export const TILE_H = Math.round(TILE_W * TILT);

/**
 * Visual height of a wall block. It has to shrink as the view flattens: tall
 * walls on a shallow projection read as towers and swamp the floor. The curve
 * is tuned so 0.50 gives 26px (the original look) and 1.00 gives almost none.
 */
export const WALL_H = Math.max(2, Math.round(52 * (1 - TILT)));

/** Padding so that edge pillars are not clipped. */
const PAD_X = TILE_W / 2;
const PAD_Y = WALL_H + TILE_H;

// The grid is sized by the generator now, so these are set once the first
// snapshot arrives rather than baked in. `export let` gives importers a live
// binding, so everyone sees the update without a second plumbing path.
export let GRID_W = 0;
export let GRID_H = 0;
export let BOARD_W = 0;
export let BOARD_H = 0;

let ORIGIN_X = 0;
let ORIGIN_Y = PAD_Y;

/** Sizes the projection for a dungeon. Call before projecting anything. */
export function setGrid(w, h) {
  GRID_W = w;
  GRID_H = h;
  BOARD_W = (w + h) * (TILE_W / 2) + PAD_X * 2;
  BOARD_H = (w + h) * (TILE_H / 2) + PAD_Y + TILE_H;
  ORIGIN_X = BOARD_W / 2;
}

/** Screen centre of tile (x, y), in board-local pixels. */
export function project(x, y) {
  return {
    x: ORIGIN_X + (x - y) * (TILE_W / 2),
    y: ORIGIN_Y + (x + y) * (TILE_H / 2),
  };
}

/** Draw order: the further back a tile sits, the lower it stacks. */
export function depth(x, y, layer = 0) {
  return (x + y) * 10 + layer;
}

/** Tile under a screen point — the inverse of `project`, for free-form clicks. */
export function unproject(sx, sy) {
  const dx = sx - ORIGIN_X;
  const dy = sy - ORIGIN_Y;
  const x = (dx / (TILE_W / 2) + dy / (TILE_H / 2)) / 2;
  const y = (dy / (TILE_H / 2) - dx / (TILE_W / 2)) / 2;
  return { x: Math.round(x), y: Math.round(y) };
}

/** The four corners of a tile's diamond, for canvas drawing. */
export function diamond(x, y) {
  const c = project(x, y);
  return [
    [c.x, c.y - TILE_H / 2],
    [c.x + TILE_W / 2, c.y],
    [c.x, c.y + TILE_H / 2],
    [c.x - TILE_W / 2, c.y],
  ];
}

export function lerp(a, b, t) {
  return a + (b - a) * t;
}

/** Interpolates along a tile path, with `t` running from 0 to 1. */
export function alongPath(path, t) {
  if (path.length === 1) return project(path[0].x, path[0].y);
  const span = path.length - 1;
  const clamped = Math.max(0, Math.min(1, t));
  const i = Math.min(Math.floor(clamped * span), span - 1);
  const local = clamped * span - i;
  const a = project(path[i].x, path[i].y);
  const b = project(path[i + 1].x, path[i + 1].y);
  return { x: lerp(a.x, b.x, local), y: lerp(a.y, b.y, local) };
}
