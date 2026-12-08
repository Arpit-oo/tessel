/**
 * Screen layout of a level. A portrait viewport draws the host's portrait layout when the level
 * has one (`[portrait]` in the profile). Without it, a wide grid (cols > rows) is drawn transposed
 * — pos [x,y] → [y,x], span [w,h] → [h,w], cols ↔ rows — so it can fill a tablet held upright.
 * Display only: tile ids, and so everything the host sees, stay the same.
 */
import type { Grid, LevelLayout, Orientation, Snapshot, TileView } from './protocol';

export interface Layout {
  grid: Grid;
  tiles: TileView[];
  transposed: boolean;
  orientation: Orientation;
}

export interface Viewport { width: number; height: number }

export function orientationOf(v: Viewport): Orientation {
  return v.height > v.width ? 'portrait' : 'landscape';
}

export function layoutFor(
  snap: Pick<Snapshot, 'grid' | 'tiles'> & { portrait: LevelLayout | null },
  viewport: Viewport,
): Layout {
  const { grid, tiles } = snap;
  const orientation = orientationOf(viewport);
  if (orientation === 'landscape') return { grid, tiles, transposed: false, orientation };
  if (snap.portrait) return { grid: snap.portrait.grid, tiles: snap.portrait.tiles, transposed: false, orientation };
  if (grid.cols <= grid.rows) return { grid, tiles, transposed: false, orientation };
  return {
    grid: { cols: grid.rows, rows: grid.cols },
    tiles: tiles.map((t) => ({ ...t, pos: [t.pos[1], t.pos[0]], span: [t.span[1], t.span[0]] })),
    transposed: true,
    orientation,
  };
}
