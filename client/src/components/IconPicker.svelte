<!--
  Icon search over every Lucide icon (the full list loads lazily, on first open), with the icons
  picked recently on this device first. `value` null = no icon.
-->
<script module lang="ts">
  const RECENT_KEY = 'tessel.recentIcons';
  const RECENT_MAX = 12;

  export function recentIcons(): string[] {
    try {
      const v = JSON.parse(localStorage.getItem(RECENT_KEY) ?? '[]');
      return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string').slice(0, RECENT_MAX) : [];
    } catch {
      return [];
    }
  }

  /** Remember `name` as the most recent pick (call when a card is saved with it). */
  export function rememberIcon(name: string) {
    const next = [name, ...recentIcons().filter((n) => n !== name)].slice(0, RECENT_MAX);
    try { localStorage.setItem(RECENT_KEY, JSON.stringify(next)); } catch { /* private mode */ }
  }
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import Icon from './Icon.svelte';
  import { loadIconList, searchIcons, ui, type IconEntry } from '../lib/icons';

  let { value, onpick }: { value: string | null; onpick: (name: string | null) => void } = $props();

  const PAGE = 96;
  let all = $state<IconEntry[] | null>(null);
  let failed = $state(false);
  let q = $state('');
  let limit = $state(PAGE);
  const recent = recentIcons();

  onMount(() => {
    loadIconList().then((l) => (all = l), () => (failed = true));
  });

  const hits = $derived(all ? searchIcons(all, q, limit + 1) : []);
  $effect(() => { void q; limit = PAGE; });
</script>

<div class="picker">
  <label class="search">
    <Icon node={ui.Search} size={20} />
    <input
      type="search"
      bind:value={q}
      placeholder={all ? `Search ${all.length.toLocaleString()} icons` : 'Search icons'}
      autocomplete="off"
      spellcheck="false"
      aria-label="Search icons"
    />
    {#if value}
      <span class="current"><Icon name={value} size={18} /> <span class="mono">{value}</span></span>
    {/if}
  </label>

  {#if recent.length && !q}
    <div class="sub">Recent</div>
    <div class="grid">
      {#each recent as n (n)}
        <button class="ic" class:on={value === n} title={n} aria-label={n} aria-pressed={value === n} onclick={() => onpick(n)}>
          <Icon name={n} size={26} stroke={1.8} />
        </button>
      {/each}
    </div>
  {/if}

  {#if !q}<div class="sub">All icons</div>{/if}
  <div class="grid scroll" aria-busy={!all && !failed}>
    {#if !q}
      <button class="ic none" class:on={value == null} aria-label="No icon" aria-pressed={value == null} onclick={() => onpick(null)}>
        <Icon node={ui.Ban} size={22} stroke={1.8} />
        <span>None</span>
      </button>
    {/if}
    {#if failed}
      <p class="msg">Couldn't load the icon set.</p>
    {:else if !all}
      {#each Array(24) as _, i (i)}<div class="ic skel" style:--i={i}></div>{/each}
    {:else if hits.length === 0}
      <p class="msg">No icon matches “{q}”.</p>
    {:else}
      {#each hits.slice(0, limit) as e (e.name)}
        <button class="ic" class:on={value === e.name} title={e.name} aria-label={e.name} aria-pressed={value === e.name} onclick={() => onpick(e.name)}>
          <Icon node={e.node} size={26} stroke={1.8} />
        </button>
      {/each}
      {#if hits.length > limit}
        <button class="more" onclick={() => (limit += PAGE * 2)}>Show more</button>
      {/if}
    {/if}
  </div>
</div>

<style>
  .picker { display: flex; flex-direction: column; gap: 12px; min-width: 0; }
  .search {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 56px;
    padding: 0 16px;
    border-radius: 16px;
    color: var(--muted);
    background: var(--well);
    border: 1px solid var(--line-2);
    transition: border-color 160ms var(--ease-out), box-shadow 160ms var(--ease-out);
  }
  .search:focus-within { border-color: var(--accent); box-shadow: 0 0 0 4px var(--accent-soft); }
  .search input {
    flex: 1;
    min-width: 0;
    font: inherit;
    font-size: 17px;
    color: var(--text);
    background: transparent;
    border: 0;
    outline: none;
    user-select: text;
    -webkit-user-select: text;
  }
  .current {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 10px;
    border-radius: 10px;
    font-size: 13px;
    color: var(--text);
    background: var(--chip-bg);
  }
  .sub { font-size: 12px; font-weight: 700; letter-spacing: 0.12em; text-transform: uppercase; color: var(--faint); }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(56px, 1fr)); gap: 8px; }
  .scroll { max-height: 300px; overflow-y: auto; padding: 2px; margin: -2px; overscroll-behavior: contain; }
  .ic {
    aspect-ratio: 1;
    min-height: 56px;
    display: grid;
    place-items: center;
    border-radius: 14px;
    color: var(--text);
    background: var(--surface);
    border: 1px solid var(--line);
    transition: transform 140ms var(--ease-out), background-color 160ms var(--ease-out);
  }
  .ic:hover { background: var(--surface-2); }
  .ic:active { transform: scale(0.92); }
  .ic.on { color: var(--on-accent); background: var(--accent); border-color: transparent; box-shadow: 0 10px 24px -12px var(--accent-glow); }
  .ic.none { gap: 2px; align-content: center; color: var(--muted); font-size: 11px; font-weight: 700; }
  .ic.none.on { color: var(--on-accent); }
  .skel { background: var(--surface); animation: shimmer 1.2s var(--ease-out) calc(var(--i) * 30ms) infinite alternate; }
  .msg { grid-column: 1 / -1; margin: 8px 0; color: var(--muted); }
  .more {
    grid-column: 1 / -1;
    min-height: 48px;
    border-radius: 14px;
    font-weight: 700;
    color: var(--muted);
    background: var(--surface);
    border: 1px dashed var(--line-2);
  }
  @keyframes shimmer { to { opacity: 0.35; } }
</style>
