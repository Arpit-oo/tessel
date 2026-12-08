<!--
  "Not placed": cards of this level that have no spot in the current orientation's layout. Drag
  one up onto the grid to place it; drag a card from the grid down here to take it off this layout.
  The tray only reports the press; the edit layer tracks the drag.
-->
<script lang="ts">
  import { ui } from '../lib/icons';
  import type { TileView } from '../lib/protocol';
  import Icon from './Icon.svelte';
  import Tile from './Tile.svelte';

  let { tiles, dropping, picked = null, onpickup }: {
    tiles: TileView[];
    /** The card being dragged out (its spot here dims). */
    picked?: string | null;
    /** A card from the grid is held over the tray. */
    dropping: boolean;
    /** A press on a tray card (the drag starts once the finger moves up). */
    onpickup: (tile: TileView, e: PointerEvent, el: HTMLElement) => void;
  } = $props();

  const noop = () => {};
</script>

<section class="tray" class:dropping aria-label="Not placed">
  <div class="head">
    <Icon node={ui.Inbox} size={16} />
    <span>Not placed</span>
    {#if tiles.length > 0}<span class="count">{tiles.length}</span>{/if}
  </div>
  <div class="items">
    {#each tiles as tile (tile.id)}
      <div
        class="item"
        class:picked={picked === tile.id}
        role="button"
        tabindex="-1"
        aria-label="Place {tile.label ?? tile.widget?.kind ?? 'card'}"
        onpointerdown={(e) => onpickup(tile, e, e.currentTarget as HTMLElement)}
      >
        <Tile tile={{ ...tile, pos: [0, 0], span: [1, 1] }} send={noop} />
      </div>
    {:else}
      <p class="empty">{dropping ? 'Let go to take it off this layout' : 'Every card has a spot. Drag one here to take it off this layout.'}</p>
    {/each}
  </div>
</section>

<style>
  .tray {
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 14px;
    height: 84px;
    padding: 0 10px 0 16px;
    border-radius: 20px;
    background: var(--chrome-bg);
    -webkit-backdrop-filter: blur(14px) saturate(1.3);
    backdrop-filter: blur(14px) saturate(1.3);
    border: 1px solid var(--line);
    box-shadow: inset 0 1px 0 var(--sheen);
    transition: border-color 220ms var(--ease-out), background-color 220ms var(--ease-out), box-shadow 220ms var(--ease-out);
  }
  .tray.dropping {
    border-color: var(--accent);
    background: color-mix(in oklab, var(--accent) 14%, var(--chrome-bg));
    box-shadow: inset 0 1px 0 var(--sheen), 0 0 28px -6px var(--accent-glow);
  }
  .head {
    flex: none;
    display: flex;
    align-items: center;
    gap: 7px;
    font-size: 11px;
    font-weight: 800;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--faint);
  }
  .count {
    min-width: 20px;
    height: 20px;
    padding: 0 6px;
    border-radius: 99px;
    display: grid;
    place-items: center;
    font-size: 11px;
    letter-spacing: 0;
    color: var(--on-accent);
    background: var(--accent);
  }
  .items {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .items::-webkit-scrollbar { display: none; }
  .item {
    flex: none;
    width: 64px;
    height: 64px;
    /* Sideways = scroll the tray (the browser's); upwards = drag the card out (ours). */
    touch-action: pan-x;
    cursor: grab;
    animation: item-in 300ms var(--ease-out) backwards;
  }
  .item.picked { opacity: 0.3; transition: opacity 160ms var(--ease-out); }
  .item > :global(.tile) { width: 100%; height: 100%; pointer-events: none; --radius: 14px; }
  .empty { margin: 0; font-size: 13.5px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  @keyframes item-in { from { opacity: 0; transform: translateY(8px) scale(0.9); } }
</style>
