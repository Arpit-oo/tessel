<!--
  Big modal sheet shared by Settings and the editor. `form` ≈ 85vw / 56rem, `wide` ≈ 95vw / 72rem;
  full-screen on a portrait phone. Esc, Back, the scrim and the close button call `onclose`.
  `see` lets the screen behind show through (Customise): `drag` = no dim, see-through panel;
  `peek` = the sheet fades out while held.
-->
<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import { ui } from '../lib/icons';
  import { scrimGuard } from '../lib/scrim';
  import { backStack } from '../lib/back';

  let { open, title, size = 'form', see = null, onclose, children }: {
    open: boolean;
    title: string;
    size?: 'form' | 'wide';
    see?: 'drag' | 'peek' | null;
    onclose: () => void;
    children: Snippet;
  } = $props();

  let panel: HTMLElement | undefined = $state();
  /** The scrim closes only on a press that starts on it (not the ghost click of the opening tap). */
  const guard = scrimGuard();

  $effect(() => {
    if (!open) return;
    const before = document.activeElement as HTMLElement | null;
    panel?.focus();
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') onclose(); };
    window.addEventListener('keydown', key);
    // Android Back closes this sheet (the top one) instead of leaving the app.
    const dropBack = backStack().push(() => onclose());
    return () => {
      dropBack();
      window.removeEventListener('keydown', key);
      before?.focus?.();
    };
  });
</script>

{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="scrim" class:see-drag={see === 'drag'} class:see-peek={see === 'peek'} onpointerdown={guard.down} onclick={(e) => { if (guard.click(e)) onclose(); }}>
    <div class="sheet {size}" role="dialog" aria-modal="true" aria-label={title} tabindex="-1" bind:this={panel}>
      <header>
        <h2>{title}</h2>
        <button class="close" aria-label="Close" onclick={onclose}><Icon node={ui.X} size={22} /></button>
      </header>
      <div class="body">{@render children()}</div>
    </div>
  </div>
{/if}

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 40;
    display: grid;
    place-items: center;
    /* A definite row, so the sheet's max-height: 100% caps it and its body scrolls. */
    grid-template-rows: minmax(0, 1fr);
    padding: calc(var(--safe-t) + 16px) calc(var(--safe-r) + 16px) calc(var(--safe-b) + 16px) calc(var(--safe-l) + 16px);
    background: var(--backdrop-dim);
    animation: fade 220ms var(--ease-out) backwards;
  }
  .sheet {
    width: 85vw;
    max-width: 56rem;
    max-height: 100%;
    display: flex;
    flex-direction: column;
    border-radius: 28px;
    background: var(--bg-2);
    border: 1px solid var(--line-2);
    box-shadow: 0 40px 90px -30px var(--shadow-deep);
    outline: none;
    animation: rise 320ms var(--ease-out) backwards;
  }
  .sheet.wide { width: 95vw; max-width: 72rem; }
  .scrim, .sheet { transition: background-color 260ms var(--ease-out), opacity 260ms var(--ease-out); }
  .scrim.see-drag, .scrim.see-peek { background: transparent; }
  .see-drag .sheet { background: color-mix(in oklab, var(--bg-2) 72%, transparent); }
  .see-peek .sheet { opacity: 0; }
  header {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 24px 24px 0;
  }
  h2 { margin: 0; font-size: 24px; font-weight: 800; letter-spacing: -0.03em; }
  .close {
    width: 48px;
    height: 48px;
    display: grid;
    place-items: center;
    border-radius: 14px;
    color: var(--muted);
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 24px;
    display: flex;
    flex-direction: column;
    gap: 24px;
  }
  @media (max-width: 600px) and (orientation: portrait) {
    .scrim { padding: 0; }
    .sheet, .sheet.wide { width: 100vw; max-width: none; height: 100%; border-radius: 0; border: 0; }
    header { padding-top: calc(var(--safe-t) + 16px); }
  }
  @keyframes fade { from { opacity: 0; } }
  @keyframes rise { from { opacity: 0; transform: translateY(18px); } }
</style>
