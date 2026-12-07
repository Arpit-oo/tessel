/**
 * Screen layout of a level. A wide grid (cols > rows) on a portrait viewport is drawn transposed
 * — pos [x,y] → [y,x], span [w,h] → [h,w], cols ↔ rows — so it can fill a phone held upright.
 * Display only: tile ids, and so everything the host sees, stay the same.
 */
import type { Grid, TileView } from './protocol';

export interface Layout {
  grid: Grid;
  tiles: TileView[];
  transposed: boolean;
}

export function layoutFor(grid: Grid, tiles: TileView[], viewport: { width: number; height: number }): Layout {
  const portrait = viewport.height > viewport.width;
  if (!portrait || grid.cols <= grid.rows) return { grid, tiles, transposed: false };
  return {
    grid: { cols: grid.rows, rows: grid.cols },
    tiles: tiles.map((t) => ({ ...t, pos: [t.pos[1], t.pos[0]], span: [t.span[1], t.span[0]] })),
    transposed: true,
  };
}
