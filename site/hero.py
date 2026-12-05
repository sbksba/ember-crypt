#!/usr/bin/env python3
"""Renders a prefab as an isometric SVG for the landing page hero.

The hero is generated from `prefabs/chandelier.map`, not drawn by hand, so the
picture on the front page is always the boss room that actually ships. Same
projection as the game: tilt 0.66, walls extruded, depth sorted by x + y.
"""

import sys

TILE_W = 44
TILT = 0.66
TILE_H = round(TILE_W * TILT)
WALL_H = max(2, round(52 * (1 - TILT)))
PAD = TILE_W

FLOOR = ("#7a6a5b", "#6a5b4d")
RUBBLE = "#4e4136"
BRAZIER = "#8a6a45"
WALL_TOP, WALL_LEFT, WALL_RIGHT = "#6a5c4e", "#3a322b", "#2a241f"
WARDEN, WRETCH = "#c9402b", "#8c2b24"


def read_grid(path):
    """Grid rows from a prefab, header stripped."""
    with open(path, encoding="utf-8") as fh:
        body = fh.read().split("\n---", 1)[1]
    rows = [r.rstrip() for r in body.splitlines() if r.strip()]
    width = len(rows[0])
    for i, r in enumerate(rows):
        if len(r) != width:
            raise SystemExit(f"{path}: row {i} is {len(r)} wide, expected {width}")
    return rows


def render(rows):
    h, w = len(rows), len(rows[0])
    board_w = (w + h) * TILE_W / 2 + PAD * 2
    board_h = (w + h) * TILE_H / 2 + WALL_H + TILE_H * 2 + PAD
    ox, oy = board_w / 2, WALL_H + TILE_H + PAD / 2

    def diamond(cx, cy):
        return (
            f"{cx:.1f},{cy - TILE_H / 2:.1f} {cx + TILE_W / 2:.1f},{cy:.1f} "
            f"{cx:.1f},{cy + TILE_H / 2:.1f} {cx - TILE_W / 2:.1f},{cy:.1f}"
        )

    out = []
    # Back to front: a tile further along x + y is drawn later, so its wall
    # correctly overlaps whatever stands behind it.
    for s in range(w + h):
        for y in range(h):
            x = s - y
            if not 0 <= x < w:
                continue
            glyph = rows[y][x]
            cx = ox + (x - y) * TILE_W / 2
            cy = oy + (x + y) * TILE_H / 2
            if glyph == "#":
                top = cy - WALL_H
                out.append(
                    f'<polygon points="{cx:.1f},{top - TILE_H / 2:.1f} '
                    f'{cx + TILE_W / 2:.1f},{top:.1f} {cx + TILE_W / 2:.1f},{top + WALL_H:.1f} '
                    f'{cx:.1f},{top + WALL_H + TILE_H / 2:.1f} {cx - TILE_W / 2:.1f},{top + WALL_H:.1f} '
                    f'{cx - TILE_W / 2:.1f},{top:.1f}" fill="{WALL_RIGHT}"/>'
                )
                out.append(
                    f'<polygon points="{cx - TILE_W / 2:.1f},{top:.1f} {cx:.1f},{top + TILE_H / 2:.1f} '
                    f'{cx:.1f},{top + TILE_H / 2 + WALL_H:.1f} {cx - TILE_W / 2:.1f},{top + WALL_H:.1f}" '
                    f'fill="{WALL_LEFT}"/>'
                )
                out.append(
                    f'<polygon points="{diamond(cx, top)}" fill="{WALL_TOP}" '
                    f'stroke="#1d1815" stroke-width="0.5"/>'
                )
                continue

            fill = {",": RUBBLE, "*": BRAZIER}.get(glyph, FLOOR[(x + y) % 2])
            out.append(
                f'<polygon points="{diamond(cx, cy)}" fill="{fill}" '
                f'stroke="#241e19" stroke-width="0.5"/>'
            )
            if glyph == "*":
                out.append(
                    f'<circle class="ember" cx="{cx:.1f}" cy="{cy - 2:.1f}" r="4" fill="#ff8a34"/>'
                )
            if glyph in "Ww":
                colour = WARDEN if glyph == "W" else WRETCH
                radius = 8 if glyph == "W" else 6
                out.append(
                    f'<circle cx="{cx:.1f}" cy="{cy - TILE_H * 0.35:.1f}" r="{radius}" '
                    f'fill="{colour}" stroke="#2a0d0a" stroke-width="0.5"/>'
                )

    body = "\n".join(out)
    return (
        f'<svg class="hero__board" viewBox="0 0 {board_w:.0f} {board_h:.0f}" '
        f'role="img" aria-label="The Chandelier arena, drawn in isometric view: '
        f'a pillared hall with four braziers, the warden at its centre and two minions flanking it.">\n'
        f"{body}\n</svg>"
    )


if __name__ == "__main__":
    src = sys.argv[1] if len(sys.argv) > 1 else "ocd-core/prefabs/chandelier.map"
    print(render(read_grid(src)))
