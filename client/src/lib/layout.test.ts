import { describe, expect, it } from 'vitest';
import { layoutFor, orientationOf } from './layout';
import type { LevelLayout, TileView } from './protocol';

const tile = (id: string, pos: [number, number], span: [number, number] = [1, 1]): TileView => ({
  id, pos, span, key: null, label: id, icon: null, style: null, widget: null,
  has: { tap: true, long: false, double: false, hold: false },
  on: {},
  folder: false,
});
const tiles = [tile('a', [0, 0], [2, 1]), tile('b', [4, 2])];
const snap = (grid: { cols: number; rows: number }, portrait: LevelLayout | null = null) => ({ grid, tiles, portrait });

describe('layoutFor', () => {
  it('portrait_transposes_wide_grid', () => {
    const l = layoutFor(snap({ cols: 5, rows: 3 }), { width: 400, height: 860 });
    expect(l.transposed).toBe(true);
    expect(l.orientation).toBe('portrait');
    expect(l.grid).toEqual({ cols: 3, rows: 5 });
    expect(l.tiles.map((t) => [t.id, t.pos, t.span])).toEqual([
      ['a', [0, 0], [1, 2]],
      ['b', [2, 4], [1, 1]],
    ]);
    // Ids (what the host resolves) never change.
    expect(tiles[0].pos).toEqual([0, 0]);
    expect(tiles[0].span).toEqual([2, 1]);
  });

  it('landscape_unchanged', () => {
    const l = layoutFor(snap({ cols: 5, rows: 3 }), { width: 1280, height: 800 });
    expect(l.transposed).toBe(false);
    expect(l.orientation).toBe('landscape');
    expect(l.grid).toEqual({ cols: 5, rows: 3 });
    expect(l.tiles).toBe(tiles);
  });

  it('portrait_keeps_tall_grid', () => {
    for (const grid of [{ cols: 3, rows: 5 }, { cols: 4, rows: 4 }]) {
      const l = layoutFor(snap(grid), { width: 400, height: 860 });
      expect(l.transposed).toBe(false);
      expect(l.grid).toEqual(grid);
    }
  });

  it('layout_uses_host_portrait_when_present', () => {
    const portrait: LevelLayout = { grid: { cols: 2, rows: 6 }, tiles: [tile('b', [0, 5], [2, 1])] };
    const l = layoutFor(snap({ cols: 5, rows: 3 }, portrait), { width: 1200, height: 1920 });
    expect(l.transposed).toBe(false);
    expect(l.orientation).toBe('portrait');
    expect(l.grid).toEqual({ cols: 2, rows: 6 });
    expect(l.tiles).toBe(portrait.tiles);
    // Landscape still draws the landscape layout.
    const w = layoutFor(snap({ cols: 5, rows: 3 }, portrait), { width: 1920, height: 1200 });
    expect(w.grid).toEqual({ cols: 5, rows: 3 });
    expect(w.tiles).toBe(tiles);
  });

  it('orientation_of_viewport', () => {
    expect(orientationOf({ width: 1200, height: 1920 })).toBe('portrait');
    expect(orientationOf({ width: 1920, height: 1200 })).toBe('landscape');
    expect(orientationOf({ width: 800, height: 800 })).toBe('landscape');
  });
});
