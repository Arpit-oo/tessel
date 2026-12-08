<!--
  Hotkey from chips: toggle Ctrl / Alt / Shift / Win and pick one key from the palette, or press
  "Record" and type the combo on a keyboard. Emits the host string ("ctrl+shift+b").
-->
<script lang="ts">
  import Icon from './Icon.svelte';
  import { chipFromKey, hotkeyChips, hotkeyString, isModifier, MODIFIERS, NAMED_KEYS, type Modifier } from '../lib/actions';
  import { ui } from '../lib/icons';

  let { value, onchange }: { value: string; onchange: (v: string) => void } = $props();

  const chips = $derived(hotkeyChips(value));
  const mods = $derived(chips.filter(isModifier));
  const key = $derived(chips.find((c) => !isModifier(c)) ?? null);

  const MOD_LABEL: Record<Modifier, string> = { ctrl: 'Ctrl', alt: 'Alt', shift: 'Shift', win: 'Win' };
  const KEY_LABEL: Record<string, string> = {
    enter: 'Enter', esc: 'Esc', tab: 'Tab', space: 'Space', backspace: '⌫ Back', delete: 'Del', insert: 'Ins',
    home: 'Home', end: 'End', pageup: 'PgUp', pagedown: 'PgDn', up: '↑', down: '↓', left: '←', right: '→',
    capslock: 'Caps', printscreen: 'PrtSc', plus: '+',
  };
  const label = (k: string) => (MODIFIERS as readonly string[]).includes(k) ? MOD_LABEL[k as Modifier] : KEY_LABEL[k] ?? k.toUpperCase();

  const SETS: [string, string[]][] = [
    ['Letters', [...'abcdefghijklmnopqrstuvwxyz']],
    ['Numbers', [...'1234567890']],
    ['Function', Array.from({ length: 24 }, (_, i) => `f${i + 1}`)],
    ['Keys', NAMED_KEYS],
    ['Symbols', [...'-=[];\'\\,./`']],
  ];
  let set = $state(0);

  function emit(m: string[], k: string | null) {
    onchange(hotkeyString(k ? [...m, k] : m));
  }
  const toggleMod = (m: Modifier) => emit(mods.includes(m) ? mods.filter((x) => x !== m) : [...mods, m], key);
  const pickKey = (k: string) => emit(mods, key === k ? null : k);

  // ── Record from a keyboard (PC, or a keyboard on the tablet). ──
  let recording = $state(false);
  let held: string[] = [];
  function onKey(e: KeyboardEvent) {
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape' && held.length === 0 && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) {
      recording = false;
      return;
    }
    const c = chipFromKey(e);
    if (!c) return;
    const m: string[] = [];
    if (e.ctrlKey || c === 'ctrl') m.push('ctrl');
    if (e.altKey || c === 'alt') m.push('alt');
    if (e.shiftKey || c === 'shift') m.push('shift');
    if (e.metaKey || c === 'win') m.push('win');
    held = m;
    if (isModifier(c)) {
      onchange(hotkeyString(m));
      return;
    }
    onchange(hotkeyString([...m, c]));
    recording = false;
  }
  $effect(() => {
    if (!recording) return;
    held = [];
    // Capture phase so the sheet's Esc-to-close doesn't see the keys being recorded.
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  });
</script>

<div class="hk">
  <div class="combo" class:recording aria-live="polite">
    {#if chips.length === 0}
      <span class="empty">{recording ? 'Press the keys…' : 'No keys yet'}</span>
    {:else}
      <!-- Keyed by index: a hand-written combo can repeat a key (ctrl+ctrl+b). -->
      {#each chips as c, i (i)}
        {#if i > 0}<span class="plus">+</span>{/if}
        <kbd class:mod={isModifier(c)}>{label(c)}</kbd>
      {/each}
    {/if}
    <button class="rec" class:on={recording} onclick={() => (recording = !recording)} aria-pressed={recording}>
      <span class="led"></span>{recording ? 'Stop' : 'Record'}
    </button>
  </div>

  <div class="mods" role="group" aria-label="Modifiers">
    {#each MODIFIERS as m (m)}
      <button class="mod" class:on={mods.includes(m)} aria-pressed={mods.includes(m)} onclick={() => toggleMod(m)}>{MOD_LABEL[m]}</button>
    {/each}
    {#if chips.length}
      <button class="clear" onclick={() => onchange('')} aria-label="Clear keys"><Icon node={ui.X} size={18} /></button>
    {/if}
  </div>

  <div class="tabs" role="tablist" aria-label="Key sets">
    {#each SETS as [name], i (name)}
      <button role="tab" aria-selected={set === i} class:on={set === i} onclick={() => (set = i)}>{name}</button>
    {/each}
  </div>
  <div class="keys" role="group" aria-label={SETS[set][0]}>
    {#each SETS[set][1] as k (k)}
      <button class="key" class:wide={k.length > 1} class:on={key === k} aria-pressed={key === k} onclick={() => pickKey(k)}>{label(k)}</button>
    {/each}
  </div>
</div>

<style>
  .hk { display: flex; flex-direction: column; gap: 14px; }
  .combo {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
    min-height: 76px;
    padding: 12px 12px 12px 18px;
    border-radius: 18px;
    background: var(--well);
    border: 1px solid var(--line-2);
    transition: border-color 200ms var(--ease-out), box-shadow 200ms var(--ease-out);
  }
  .combo.recording { border-color: var(--danger); box-shadow: 0 0 0 4px color-mix(in oklab, var(--danger) 18%, transparent); }
  .empty { color: var(--faint); font-size: 16px; }
  kbd {
    display: inline-grid;
    place-items: center;
    min-width: 48px;
    height: 48px;
    padding: 0 14px;
    font: inherit;
    font-size: 17px;
    font-weight: 800;
    border-radius: 12px;
    color: var(--text);
    background: linear-gradient(var(--surface-2), var(--surface));
    border: 1px solid var(--line-2);
    box-shadow: inset 0 -3px 0 var(--line-2), 0 6px 14px -10px var(--shadow-soft);
    animation: key-in 240ms var(--ease-out) backwards;
  }
  kbd.mod { color: var(--accent-ink); }
  .plus { color: var(--faint); font-weight: 700; }
  .rec {
    margin-left: auto;
    display: inline-flex;
    align-items: center;
    gap: 10px;
    min-height: 48px;
    padding: 0 18px;
    border-radius: 14px;
    font-weight: 700;
    background: var(--surface);
    border: 1px solid var(--line-2);
  }
  .led { width: 10px; height: 10px; border-radius: 50%; background: var(--danger); }
  .rec.on .led { animation: blink 900ms var(--ease-out) infinite alternate; }
  .mods { display: flex; flex-wrap: wrap; gap: 10px; }
  .mod {
    min-width: 84px;
    min-height: 52px;
    padding: 0 18px;
    border-radius: 14px;
    font-size: 16px;
    font-weight: 800;
    background: var(--surface);
    border: 1px solid var(--line-2);
    transition: background-color 160ms var(--ease-out), color 160ms var(--ease-out), transform 140ms var(--ease-out);
  }
  .mod:active, .key:active { transform: scale(0.94); }
  .mod.on, .key.on { color: var(--on-accent); background: var(--accent); border-color: transparent; }
  .clear { width: 52px; min-height: 52px; display: grid; place-items: center; border-radius: 14px; color: var(--muted); background: var(--surface); border: 1px solid var(--line); }
  .tabs { display: flex; gap: 6px; overflow-x: auto; }
  .tabs button {
    min-height: 40px;
    padding: 0 14px;
    border-radius: 99px;
    font-size: 14px;
    font-weight: 700;
    color: var(--muted);
    white-space: nowrap;
  }
  .tabs button.on { color: var(--text); background: var(--chip-bg); }
  .keys { display: grid; grid-template-columns: repeat(auto-fill, minmax(48px, 1fr)); gap: 8px; }
  .key {
    min-height: 48px;
    border-radius: 12px;
    font-size: 15px;
    font-weight: 700;
    background: var(--surface);
    border: 1px solid var(--line);
    transition: background-color 140ms var(--ease-out), transform 140ms var(--ease-out);
  }
  .key.wide { grid-column: span 2; }
  @keyframes key-in { from { opacity: 0; transform: translateY(4px) scale(0.94); } }
  @keyframes blink { to { opacity: 0.25; } }
</style>
