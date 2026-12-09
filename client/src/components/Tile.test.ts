import { describe, expect, it } from 'vitest';
import { render } from 'svelte/server';
import { candySwatch } from '../lib/theme';
import type { TileView } from '../lib/protocol';
import Tile from './Tile.svelte';
import src from './Tile.svelte?raw';

const tile = (over: Partial<TileView> = {}): TileView => ({
  id: 't', pos: [0, 0], span: [1, 1], key: null, label: 'Play', icon: null, style: null, widget: null,
  has: { tap: true, long: false, double: false, hold: false }, on: {}, folder: false, ...over,
});
const noop = () => {};

describe('Tile card styles', () => {
  it('carries_its_candy_swatch_from_its_position', () => {
    for (const pos of [[0, 0], [1, 0], [2, 1], [3, 2]] as [number, number][]) {
      const { body } = render(Tile, { props: { tile: tile({ pos }), send: noop } });
      expect(body).toContain(`data-swatch="${candySwatch(pos)}"`);
    }
  });

  it('styles_every_theme_card_style', () => {
    // Each new style has rules keyed on the root's data-tile-style.
    for (const s of ['ink', 'candy', 'glow']) expect(src).toContain(`data-tile-style='${s}'`);
  });
});
