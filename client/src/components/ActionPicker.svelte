<!--
  One trigger's action: pick a kind (or Nothing), then fill in its form. Restart / Shut down are
  offered only on Hold. A sequence (`multi`) or unknown action is shown read-only and kept as is
  unless another kind is picked.
-->
<script lang="ts">
  import HotkeyBuilder from './HotkeyBuilder.svelte';
  import Icon from './Icon.svelte';
  import {
    ACTION_LABEL, actionError, actionToToml, blankAction, kindsFor, MEDIA_CMDS, MEDIA_LABEL, POWER_LABEL, powerChoices,
    type ActionDraft, type ActionKind, type EditableKind, type Trigger,
  } from '../lib/actions';
  import { ui, type IconNode } from '../lib/icons';
  import type { PageInfo } from '../lib/protocol';

  let { trigger, value, pages, onchange }: {
    trigger: Trigger;
    value: ActionDraft;
    pages: PageInfo[];
    onchange: (a: ActionDraft) => void;
  } = $props();

  const KIND_ICON: Record<ActionKind, IconNode> = {
    none: ui.Ban, hotkey: ui.Keyboard, text: ui.Type, launch: ui.Rocket, url: ui.Link, media: ui.Play, power: ui.Power,
    folder: ui.FolderOpen, back: ui.CornerUpLeft, profile: ui.LayoutGrid, open_screen: ui.Bot, lyrics: ui.MicVocal, timer: ui.Timer,
    kill_active: ui.X, processes: ui.Cpu,
    multi: ui.ListOrdered, other: ui.Sparkles,
  };
  const kinds = $derived(['none', ...kindsFor(trigger)] as (EditableKind | 'none')[]);
  const error = $derived(actionError(trigger, value));
  /** Show a problem only once the user has typed something (a fresh form isn't an error yet). */
  let touched = $state(false);
  $effect(() => { void trigger; touched = false; });

  function pick(k: EditableKind | 'none') {
    if (k === value.kind) return;
    touched = false;
    onchange(blankAction(k, trigger));
  }
  const patch = (p: Partial<ActionDraft>) => { touched = true; onchange({ ...value, ...p } as ActionDraft); };
  const field = (e: Event) => (e.currentTarget as HTMLInputElement).value;
</script>

<div class="ap">
  <div class="kinds" role="radiogroup" aria-label="Action">
    {#each kinds as k (k)}
      <button class="kind" class:on={value.kind === k} role="radio" aria-checked={value.kind === k} onclick={() => pick(k)}>
        <Icon node={KIND_ICON[k]} size={20} />
        <span>{ACTION_LABEL[k]}</span>
      </button>
    {/each}
    {#if value.kind === 'multi' || value.kind === 'other'}
      <button class="kind on" role="radio" aria-checked="true">
        <Icon node={KIND_ICON[value.kind]} size={20} /><span>{ACTION_LABEL[value.kind]}</span>
      </button>
    {/if}
  </div>

  {#if value.kind !== 'none' && value.kind !== 'back' && value.kind !== 'lyrics'}
    <div class="form">
      {#if value.kind === 'hotkey'}
        <HotkeyBuilder value={value.keys} onchange={(keys) => patch({ keys })} />
      {:else if value.kind === 'text'}
        <label class="lbl" for="ap-text-{trigger}">Text to type on the PC</label>
        <textarea id="ap-text-{trigger}" rows="3" value={value.text} oninput={(e) => patch({ text: field(e) })} placeholder="e.g. Be right back!"></textarea>
      {:else if value.kind === 'launch'}
        <label class="lbl" for="ap-path-{trigger}">App, file or command</label>
        <input id="ap-path-{trigger}" class="mono" value={value.path} oninput={(e) => patch({ path: field(e) })} placeholder="C:\Program Files\OBS Studio\bin\64bit\obs64.exe" spellcheck="false" autocomplete="off" />
        <label class="lbl" for="ap-args-{trigger}">Arguments <span class="opt">one per line, optional</span></label>
        <textarea
          id="ap-args-{trigger}"
          class="mono"
          rows="2"
          value={value.args.join('\n')}
          oninput={(e) => patch({ args: field(e).split('\n') })}
          spellcheck="false"
        ></textarea>
      {:else if value.kind === 'url'}
        <label class="lbl" for="ap-url-{trigger}">Address</label>
        <input id="ap-url-{trigger}" type="url" inputmode="url" value={value.url} oninput={(e) => patch({ url: field(e) })} placeholder="https://" spellcheck="false" autocomplete="off" />
      {:else if value.kind === 'media'}
        <div class="seg">
          {#each MEDIA_CMDS as c (c)}
            <button class:on={value.cmd === c} aria-pressed={value.cmd === c} onclick={() => patch({ cmd: c })}>{MEDIA_LABEL[c]}</button>
          {/each}
        </div>
      {:else if value.kind === 'power'}
        <div class="seg">
          {#each powerChoices(trigger) as c (c)}
            <button class:on={value.cmd === c} class:warn={c === 'restart' || c === 'shutdown'} aria-pressed={value.cmd === c} onclick={() => patch({ cmd: c })}>{POWER_LABEL[c]}</button>
          {/each}
        </div>
        {#if trigger !== 'hold'}
          <p class="note"><Icon node={ui.Info} size={16} /> Restart and Shut down can only be set on <b>Hold</b>, so they never fire by accident.</p>
        {/if}
      {:else if value.kind === 'folder'}
        <label class="lbl" for="ap-folder-{trigger}">Folder id</label>
        <input id="ap-folder-{trigger}" class="mono" value={value.id} oninput={(e) => patch({ id: field(e) })} placeholder="apps" spellcheck="false" autocomplete="off" />
      {:else if value.kind === 'profile'}
        <div class="seg">
          {#each pages as p (p.key)}
            <button class:on={value.key === p.key} aria-pressed={value.key === p.key} onclick={() => patch({ key: p.key })}>{p.name}</button>
          {/each}
        </div>
      {:else if value.kind === 'open_screen'}
        <div class="seg">
          <button class:on={value.screen === 'agents'} aria-pressed={value.screen === 'agents'} onclick={() => patch({ screen: 'agents' })}>Agents</button>
          <button class:on={value.screen === 'deck'} aria-pressed={value.screen === 'deck'} onclick={() => patch({ screen: 'deck' })}>Deck</button>
        </div>
      {:else if value.kind === 'timer'}
        <label class="lbl" for="ap-min-{trigger}">Minutes</label>
        <input
          id="ap-min-{trigger}"
          type="number"
          min="1"
          inputmode="numeric"
          value={value.minutes}
          oninput={(e) => patch({ minutes: Math.round(Number(field(e))) })}
        />
      {:else if value.kind === 'kill_active'}
        <p class="note"><Icon node={ui.Info} size={16} /> Ends the app in front on your PC, like End task. Unsaved work in it is lost. Windows system processes and the desktop are never closed.</p>
      {:else if value.kind === 'processes'}
        <p class="note"><Icon node={ui.Info} size={16} /> Opens the task list on this screen: the busiest apps with End task on each (hold to end).</p>
      {:else if value.kind === 'multi' || value.kind === 'other'}
        <p class="note"><Icon node={ui.Info} size={16} /> Set in the config file. It stays as it is unless you pick another action.</p>
        <pre class="mono raw">{JSON.stringify(actionToToml(value), null, 2)}</pre>
      {/if}
      {#if error && (touched || value.kind === 'power' || value.kind === 'kill_active')}<p class="err" role="alert">{error}</p>{/if}
    </div>
  {/if}
</div>

<style>
  .ap { display: flex; flex-direction: column; gap: 16px; }
  .kinds { display: flex; flex-wrap: wrap; gap: 8px; }
  .kind {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 48px;
    padding: 0 16px 0 12px;
    border-radius: 14px;
    font-size: 15px;
    font-weight: 700;
    color: var(--muted);
    background: var(--surface);
    border: 1px solid var(--line);
    transition: background-color 160ms var(--ease-out), color 160ms var(--ease-out), transform 140ms var(--ease-out);
  }
  .kind:active { transform: scale(0.96); }
  .kind.on { color: var(--on-accent); background: var(--accent); border-color: transparent; box-shadow: 0 10px 24px -14px var(--accent-glow); }
  .form {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 20px;
    border-radius: 20px;
    background: var(--surface);
    border: 1px solid var(--line);
    animation: rise 240ms var(--ease-out) backwards;
  }
  .lbl { font-size: 12px; font-weight: 700; letter-spacing: 0.12em; text-transform: uppercase; color: var(--faint); }
  .opt { text-transform: none; letter-spacing: 0; font-weight: 500; }
  input, textarea {
    width: 100%;
    min-height: 56px;
    padding: 14px 16px;
    font: inherit;
    font-size: 17px;
    color: var(--text);
    border-radius: 14px;
    background: var(--well);
    border: 1px solid var(--line-2);
    outline: none;
    resize: vertical;
    user-select: text;
    -webkit-user-select: text;
    transition: border-color 160ms var(--ease-out), box-shadow 160ms var(--ease-out);
  }
  input.mono, textarea.mono { font-size: 15px; }
  input:focus, textarea:focus { border-color: var(--accent); box-shadow: 0 0 0 4px var(--accent-soft); }
  .seg { display: flex; flex-wrap: wrap; gap: 8px; }
  .seg button {
    min-height: 52px;
    padding: 0 20px;
    border-radius: 14px;
    font-size: 15px;
    font-weight: 700;
    background: var(--surface-2);
    border: 1px solid var(--line-2);
    transition: background-color 160ms var(--ease-out), color 160ms var(--ease-out);
  }
  .seg button.on { color: var(--on-accent); background: var(--accent); border-color: transparent; }
  .seg button.warn.on { background: var(--danger); color: #fff; }
  .note { display: flex; align-items: flex-start; gap: 8px; margin: 0; font-size: 14px; line-height: 1.5; color: var(--muted); }
  .note :global(svg) { margin-top: 3px; }
  .raw { margin: 0; padding: 14px 16px; border-radius: 14px; background: var(--well); font-size: 13px; overflow-x: auto; user-select: text; -webkit-user-select: text; }
  .err { margin: 0; color: var(--danger); font-weight: 600; font-size: 14px; }
  @keyframes rise { from { opacity: 0; transform: translateY(6px); } }
</style>
