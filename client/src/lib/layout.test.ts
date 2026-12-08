import { describe, expect, it } from 'vitest';
import { layoutFor } from './layout';
import type { TileView } from './protocol';

const tile = (id: string, pos: [number, number], span: [number, number] = [1, 1]): TileView => ({
  id, pos, span, key: null, label: id, icon: null, style: null, widget: null,
  has: { tap: true, long: false, double: false, hold: false },
});
const tiles = [tile('a', [0, 0], [2, 1]), tile('b', [4, 2])];

describe('layoutFor', () => {
  it('portrait_transposes_wide_grid', () => {
    const l = layoutFor({ cols: 5, rows: 3 }, tiles, { width: 400, height: 860 });
    expect(l.transposed).toBe(true);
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
    const l = layoutFor({ cols: 5, rows: 3 }, tiles, { width: 1280, height: 800 });
    expect(l.transposed).toBe(false);
    expect(l.grid).toEqual({ cols: 5, rows: 3 });
    expect(l.tiles).toBe(tiles);
  });

  it('portrait_keeps_tall_grid', () => {
    for (const grid of [{ cols: 3, rows: 5 }, { cols: 4, rows: 4 }]) {
      const l = layoutFor(grid, tiles, { width: 400, height: 860 });
      expect(l.transposed).toBe(false);
      expect(l.grid).toEqual(grid);
    }
  });
});
