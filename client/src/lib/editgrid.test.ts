import { describe, expect, it } from 'vitest';
import { canPlace, cellAt, clampResize, dropPos, emptyCells, swapPartner, type Placed } from './editgrid';

const grid = { cols: 5, rows: 3 };
const t = (id: string, pos: [number, number], span: [number, number] = [1, 1]): Placed => ({ id, pos, span });
// a b . . .
// c c . . .
// . . . d d
const tiles = [t('a', [0, 0]), t('b', [1, 0]), t('c', [0, 1], [2, 1]), t('d', [3, 2], [2, 1])];

describe('editgrid', () => {
  it('cellAt_maps_points', () => {
    // 5 × 3 cells of 100 × 80 px with a 10 px gap → pitch 110 × 90, box 540 × 260.
    const box = { left: 20, top: 40, width: 540, height: 260 };
    expect(cellAt({ x: 20, y: 40 }, box, grid)).toEqual([0, 0]);
    expect(cellAt({ x: 20 + 115, y: 40 + 95 }, box, grid)).toEqual([1, 1]);
    expect(cellAt({ x: 20 + 539, y: 40 + 259 }, box, grid)).toEqual([4, 2]);
    // Outside the grid: no cell.
    expect(cellAt({ x: 19, y: 50 }, box, grid)).toBeNull();
    expect(cellAt({ x: 100, y: 40 + 261 }, box, grid)).toBeNull();
  });

  it('dropPos_snaps_the_ghost_and_keeps_it_inside', () => {
    const box = { left: 0, top: 0, width: 540, height: 260 };
    // Card's top-left a bit past the middle of cell (1,0) → snaps to (2,0)... nearest wins.
    expect(dropPos({ x: 170, y: 10 }, box, grid, [1, 1])).toEqual([2, 0]);
    expect(dropPos({ x: 150, y: 10 }, box, grid, [1, 1])).toEqual([1, 0]);
    // Dragged past the right edge: a 2-wide card stops at the last column it fits.
    expect(dropPos({ x: 900, y: 500 }, box, grid, [2, 1])).toEqual([3, 2]);
    expect(dropPos({ x: -300, y: -300 }, box, grid, [1, 1])).toEqual([0, 0]);
  });

  it('canPlace_ok_swap_blocked', () => {
    expect(canPlace(tiles, 'a', [2, 0], [1, 1], grid)).toBe('ok');
    // Same place it is now: fine (nothing to do).
    expect(canPlace(tiles, 'a', [0, 0], [1, 1], grid)).toBe('ok');
    // Exactly onto a same-size card: swap.
    expect(canPlace(tiles, 'a', [1, 0], [1, 1], grid)).toBe('swap');
    expect(swapPartner(tiles, 'a', [1, 0], [1, 1])?.id).toBe('b');
    expect(canPlace(tiles, 'c', [3, 2], [2, 1], grid)).toBe('swap');
    // Onto a card of another size, or half over one: refused.
    expect(canPlace(tiles, 'a', [0, 1], [1, 1], grid)).toBe('blocked');
    expect(canPlace(tiles, 'c', [1, 0], [2, 1], grid)).toBe('blocked');
    // Out of bounds.
    expect(canPlace(tiles, 'c', [4, 0], [2, 1], grid)).toBe('blocked');
    expect(canPlace(tiles, 'a', [0, 3], [1, 1], grid)).toBe('blocked');
    // A card from the tray has nothing to swap with.
    expect(canPlace(tiles, 'new', [1, 0], [1, 1], grid)).toBe('blocked');
    expect(canPlace(tiles, 'new', [2, 1], [1, 1], grid)).toBe('ok');
    // Moving onto part of its own old spot is fine.
    expect(canPlace(tiles, 'd', [2, 2], [2, 1], grid)).toBe('ok');
  });

  it('clampResize_stops_at_neighbours_and_bounds', () => {
    // b grows right into free space.
    expect(clampResize(tiles, 'b', [1, 0], [3, 1], grid)).toEqual([3, 1]);
    // ... but not past the grid's edge.
    expect(clampResize(tiles, 'b', [1, 0], [9, 1], grid)).toEqual([4, 1]);
    // Growing down runs into c: stops above it.
    expect(clampResize(tiles, 'b', [1, 0], [1, 3], grid)).toEqual([1, 1]);
    // Growing both ways: the biggest free rectangle within the drag.
    expect(clampResize(tiles, 'b', [1, 0], [4, 2], grid)).toEqual([4, 1]);
    // d at the bottom edge cannot grow down; it can shrink, never below 1 × 1.
    expect(clampResize(tiles, 'd', [3, 2], [2, 3], grid)).toEqual([2, 1]);
    expect(clampResize(tiles, 'd', [3, 2], [0, -1], grid)).toEqual([1, 1]);
    // A free 2 × 2 block in the middle.
    expect(clampResize([t('x', [2, 0])], 'x', [2, 0], [2, 2], grid)).toEqual([2, 2]);
  });

  it('emptyCells_lists_free_cells', () => {
    expect(emptyCells(tiles, grid)).toEqual([[2, 0], [3, 0], [4, 0], [2, 1], [3, 1], [4, 1], [0, 2], [1, 2], [2, 2]]);
  });
});
