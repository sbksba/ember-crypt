// Isometric projection. One source of truth for both layers: the DOM tiles and
// the canvas effects read the same function, so a particle always lands exactly
// on the tile it aims at.
//
// We deliberately do NOT tilt the container with `rotateX`/`rotateZ`: that would
// flatten sprites and projectiles into the ground plane too. We project the
// coordinates instead, and anything that should stand upright stays upright.

export const TILE_W = 64;
export const TILE_H = 32;
/** Visual height of a wall block, in screen pixels. */
export const WALL_H = 26;

export const GRID_W = 7;
export const GRID_H = 7;

/** Padding so that edge pillars are not clipped. */
const PAD_X = TILE_W / 2;
const PAD_Y = WALL_H + TILE_H;

export const BOARD_W = (GRID_W + GRID_H) * (TILE_W / 2) + PAD_X * 2;
export const BOARD_H = (GRID_W + GRID_H) * (TILE_H / 2) + PAD_Y + TILE_H;

const ORIGIN_X = BOARD_W / 2;
const ORIGIN_Y = PAD_Y;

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
