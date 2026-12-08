<!--
  Colour choice for a card: "Theme" (no colour set), curated swatches, any colour from the system
  picker, or a typed hex. `value` null = follow the theme.
-->
<script lang="ts">
  import Icon from './Icon.svelte';
  import { ui } from '../lib/icons';

  let { label, value, swatches, onchange }: {
    label: string;
    value: string | null;
    swatches: readonly string[];
    onchange: (v: string | null) => void;
  } = $props();

  const HEX = /^#(?:[0-9a-f]{3}|[0-9a-f]{6})$/i;
  let typed = $state('');
  $effect(() => { typed = value ?? ''; });

  /** `<input type=color>` needs #rrggbb. */
  const full = (c: string | null) => {
    if (!c || !HEX.test(c)) return '#7c5cff';
    return c.length === 4 ? '#' + [...c.slice(1)].map((x) => x + x).join('') : c;
  };
  const custom = $derived(value != null && !swatches.some((s) => s.toLowerCase() === value!.toLowerCase()));

  function commitTyped() {
    const t = typed.trim();
    if (t === '') onchange(null);
    else if (HEX.test(t.startsWith('#') ? t : `#${t}`)) onchange((t.startsWith('#') ? t : `#${t}`).toLowerCase());
    else typed = value ?? '';
  }
</script>

<div class="field" role="group" aria-label={label}>
  <div class="head">
    <span class="k">{label}</span>
    <label class="hex">
      <span class="dot" style:background={value ?? 'transparent'} class:none={!value}></span>
      <input
        class="mono"
        bind:value={typed}
        placeholder="Theme"
        maxlength="7"
        spellcheck="false"
        autocomplete="off"
        aria-label="{label} hex"
        onblur={commitTyped}
        onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); commitTyped(); } }}
      />
    </label>
  </div>
  <div class="row">
    <button class="sw theme" class:on={value == null} aria-label="Theme colour" aria-pressed={value == null} onclick={() => onchange(null)}>
      <Icon node={ui.Ban} size={18} stroke={2.2} />
    </button>
    {#each swatches as s (s)}
      <button
        class="sw"
        class:on={value?.toLowerCase() === s.toLowerCase()}
        style:--c={s}
        aria-label={s}
        aria-pressed={value?.toLowerCase() === s.toLowerCase()}
        onclick={() => onchange(s)}
      ></button>
    {/each}
    <label class="sw pick" class:on={custom} style:--c={custom ? value : null} title="Any colour">
      <input type="color" value={full(value)} aria-label="{label}: any colour" oninput={(e) => onchange((e.currentTarget as HTMLInputElement).value)} />
      {#if !custom}<Icon node={ui.Palette} size={18} stroke={2.2} />{/if}
    </label>
  </div>
</div>

<style>
  .field { display: flex; flex-direction: column; gap: 12px; min-width: 0; }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .k { font-size: 12px; font-weight: 700; letter-spacing: 0.12em; text-transform: uppercase; color: var(--faint); }
  .hex {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    padding: 0 12px 0 8px;
    border-radius: 12px;
    background: var(--well);
    border: 1px solid var(--line);
  }
  .hex:focus-within { border-color: var(--accent); }
  .dot { width: 20px; height: 20px; border-radius: 7px; border: 1px solid var(--line-2); }
  .dot.none { background: repeating-linear-gradient(45deg, var(--line-2) 0 3px, transparent 3px 6px) !important; }
  .hex input {
    width: 76px;
    font-size: 14px;
    font-weight: 600;
    color: var(--text);
    background: transparent;
    border: 0;
    outline: none;
    text-transform: lowercase;
    user-select: text;
    -webkit-user-select: text;
  }
  .hex input::placeholder { text-transform: none; color: var(--faint); }
  .row { display: flex; flex-wrap: wrap; gap: 10px; }
  .sw {
    position: relative;
    width: 44px;
    height: 44px;
    display: grid;
    place-items: center;
    border-radius: 14px;
    background: var(--c, var(--surface-2));
    border: 1px solid var(--line-2);
    color: var(--muted);
    cursor: pointer;
    transition: transform 160ms var(--ease-out), box-shadow 180ms var(--ease-out);
  }
  .sw:active { transform: scale(0.92); }
  .sw.on { box-shadow: 0 0 0 2px var(--bg-2), 0 0 0 4px var(--text); }
  .pick { overflow: hidden; background: var(--c, conic-gradient(from 90deg, #ff5b6e, #ffb547, #38d996, #66a6ff, #b44cff, #ff5b6e)); color: #fff; }
  .pick input { position: absolute; inset: 0; width: 100%; height: 100%; opacity: 0; cursor: pointer; border: 0; padding: 0; }
  .pick:focus-within { outline: 2px solid var(--accent); outline-offset: 2px; }
</style>
