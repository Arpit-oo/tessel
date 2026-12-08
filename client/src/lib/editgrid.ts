/**
 * Grid maths for edit mode: which cell a point is over, where a dragged card snaps, whether it
 * fits there (or swaps with a same-size card), and how far a resize may grow. Pure functions on
 * cell coordinates; the screen layout passes in the grid's on-screen box.
 */
import type { Grid } from './protocol';

export type Cell = [number, number];
export interface Placed { id: string; pos: Cell; span: Cell }
export interface Box { left: number; top: number; width: number; height: number }
export type Fit = 'ok' | 'swap' | 'blocked';

/** Distance from one cell's start to the next, in px (`gap` = space between cells). */
function pitch(box: Box, grid: Grid, gap: number): { x: number; y: number } {
  return { x: (box.width + gap) / grid.cols, y: (box.height + gap) / grid.rows };
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** The cell under `p` (screen px), or `null` outside the grid. */
export function cellAt(p: { x: number; y: number }, box: Box, grid: Grid, gap = 0): Cell | null {
  const x = p.x - box.left;
  const y = p.y - box.top;
  if (x < 0 || y < 0 || x >= box.width || y >= box.height) return null;
  const s = pitch(box, grid, gap);
  return [clamp(Math.floor(x / s.x), 0, grid.cols - 1), clamp(Math.floor(y / s.y), 0, grid.rows - 1)];
}

/**
 * Where a card being dragged snaps: its top-left corner `p` (screen px) goes to the nearest cell
 * start, kept inside the grid for the card's `span`.
 */
export function dropPos(p: { x: number; y: number }, box: Box, grid: Grid, span: Cell, gap = 0): Cell {
  const s = pitch(box, grid, gap);
  return [
    clamp(Math.round((p.x - box.left) / s.x), 0, Math.max(0, grid.cols - span[0])),
    clamp(Math.round((p.y - box.top) / s.y), 0, Math.max(0, grid.rows - span[1])),
  ];
}

function overlaps(a: Cell, as: Cell, b: Cell, bs: Cell): boolean {
  return a[0] < b[0] + bs[0] && b[0] < a[0] + as[0] && a[1] < b[1] + bs[1] && b[1] < a[1] + as[1];
}

function inBounds(pos: Cell, span: Cell, grid: Grid): boolean {
  return pos[0] >= 0 && pos[1] >= 0 && span[0] >= 1 && span[1] >= 1
    && pos[0] + span[0] <= grid.cols && pos[1] + span[1] <= grid.rows;
}

/** Cards other than `id` that the rectangle `pos`/`span` covers. */
function hits(tiles: Placed[], id: string, pos: Cell, span: Cell): Placed[] {
  return tiles.filter((t) => t.id !== id && overlaps(pos, span, t.pos, t.span));
}

/** The card a drop of `id` at `pos` would swap with: one other card filling exactly that spot. */
export function swapPartner(tiles: Placed[], id: string, pos: Cell, span: Cell): Placed | null {
  if (!tiles.some((t) => t.id === id)) return null; // from the tray: no spot to swap into
  const h = hits(tiles, id, pos, span);
  return h.length === 1 && h[0].pos[0] === pos[0] && h[0].pos[1] === pos[1]
    && h[0].span[0] === span[0] && h[0].span[1] === span[1] ? h[0] : null;
}

/**
 * Can card `id` (placed or from the tray) sit at `pos` with `span`? `swap` = exactly onto a
 * same-size card, which takes the dragged card's old spot.
 */
export function canPlace(tiles: Placed[], id: string, pos: Cell, span: Cell, grid: Grid): Fit {
  if (!inBounds(pos, span, grid)) return 'blocked';
  if (hits(tiles, id, pos, span).length === 0) return 'ok';
  return swapPartner(tiles, id, pos, span) ? 'swap' : 'blocked';
}

/**
 * The span card `id` at `pos` gets when its corner is dragged to make it `span`: within the grid,
 * at least 1 × 1, never over another card. Of the free sizes up to the one asked for, the largest
 * (then the widest+tallest) wins.
 */
export function clampResize(tiles: Placed[], id: string, pos: Cell, span: Cell, grid: Grid): Cell {
  const maxW = clamp(Math.round(span[0]), 1, Math.max(1, grid.cols - pos[0]));
  const maxH = clamp(Math.round(span[1]), 1, Math.max(1, grid.rows - pos[1]));
  let best: Cell = [1, 1];
  for (let w = 1; w <= maxW; w++)
    for (let h = 1; h <= maxH; h++) {
      if (hits(tiles, id, pos, [w, h]).length > 0) continue;
      const better = w * h > best[0] * best[1] || (w * h === best[0] * best[1] && w + h > best[0] + best[1]);
      if (better) best = [w, h];
    }
  return best;
}

/** Cells no card covers, row by row. */
export function emptyCells(tiles: Placed[], grid: Grid): Cell[] {
  const out: Cell[] = [];
  for (let y = 0; y < grid.rows; y++)
    for (let x = 0; x < grid.cols; x++)
      if (!tiles.some((t) => overlaps([x, y], [1, 1], t.pos, t.span))) out.push([x, y]);
  return out;
}
