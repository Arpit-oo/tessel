/**
 * Screen layout of a level. A portrait viewport draws the host's portrait layout when the level
 * has one (`[portrait]` in the profile). Without it, a wide grid (cols > rows) is drawn transposed
 * — pos [x,y] → [y,x], span [w,h] → [h,w], cols ↔ rows — so it can fill a tablet held upright.
 * Display only: tile ids, and so everything the host sees, stay the same.
 */
import type { Grid, LevelLayout, Orientation, Snapshot, TileView } from './protocol';

/** Every tile of the current level: placed in either orientation, or not placed at all. */
export function levelTiles(s: Pick<Snapshot, 'tiles' | 'portrait' | 'unplaced'>): TileView[] {
  const seen = new Map<string, TileView>();
  for (const t of [...s.tiles, ...(s.portrait?.tiles ?? []), ...s.unplaced.landscape, ...s.unplaced.portrait])
    if (!seen.has(t.id)) seen.set(t.id, t);
  return [...seen.values()];
}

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

/*
 * Cell size for a grid filling a stage. Landscape keeps cells near square (h ≤ 1.15w, w ≤ 1.6h);
 * portrait lets rows stretch to use the height, up to h = 1.6w, and centres what is left.
 */
const MAX_TALL_LANDSCAPE = 1.15;
const MAX_TALL_PORTRAIT = 1.6;
const MAX_WIDE = 1.6;
export function cellSize(stageW: number, stageH: number, grid: Grid, gap: number): { w: number; h: number } {
  const cols = Math.max(1, grid.cols);
  const rows = Math.max(1, grid.rows);
  let w = (stageW - gap * (cols - 1)) / cols;
  let h = (stageH - gap * (rows - 1)) / rows;
  const maxTall = stageH > stageW ? MAX_TALL_PORTRAIT : MAX_TALL_LANDSCAPE;
  if (h > w * maxTall) h = w * maxTall;
  if (w > h * MAX_WIDE) w = h * MAX_WIDE;
  return { w: Math.max(0, Math.floor(w)), h: Math.max(0, Math.floor(h)) };
}
