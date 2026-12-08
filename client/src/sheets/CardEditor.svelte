<!--
  Card editor sheet. A new card (from an empty "+" cell) starts at a chooser: Button or Widget.
  Tabs: Look (label, icon, colours, picture, glass, accent), Actions (tap / long / double / hold),
  Widget (gallery with live previews and options). Footer: Delete (confirm), Remove from this
  layout (to the "Not placed" tray), Save. A live preview of the card sits beside the tabs.

  Saves send one `add_tile` / `update_tile` with only what changed, quietly: a refusal (say the
  config would be invalid) shows here, in the sheet, and the draft stays.
-->
<script lang="ts">
  import { untrack } from 'svelte';
  import ActionPicker from '../components/ActionPicker.svelte';
  import ColorField from '../components/ColorField.svelte';
  import Icon from '../components/Icon.svelte';
  import IconPicker, { rememberIcon } from '../components/IconPicker.svelte';
  import Sheet from '../components/Sheet.svelte';
  import Tile from '../components/Tile.svelte';
  import WidgetGallery, { previewId } from '../components/WidgetGallery.svelte';
  import {
    draftError, draftOf, TRIGGER_LABEL, TRIGGERS, tilePatch, widgetSpan, ACTION_LABEL,
    type CardDraft, type CardOrig, type Trigger,
  } from '../lib/actions';
  import { ops, type CardRequest, type Editor } from '../lib/edit';
  import { mediaUrl, uploadMedia } from '../lib/host';
  import { ui } from '../lib/icons';
  import type { EditOp, EditTarget, Grid, Snapshot, TileView } from '../lib/protocol';

  let { req, snap, tiles, grid, target, editor, onclose }: {
    /** What to edit; `null` = closed. */
    req: CardRequest | null;
    snap: Snapshot;
    /** Cards placed in the layout on screen. */
    tiles: TileView[];
    grid: Grid;
    target: EditTarget;
    editor: Editor;
    onclose: () => void;
  } = $props();

  const MAX_UPLOAD = 15 * 1024 * 1024;
  const BG = ['#16161e', '#2a1f4d', '#0f2a3d', '#123524', '#3b1d1d', '#3d2f12', '#f2ede3', '#ffffff'];
  const FG = ['#ffffff', '#f3f3f6', '#c9c2ff', '#9be7c4', '#ffd38a', '#1c2333', '#000000'];
  const ACCENTS = ['#7c5cff', '#ff4d8d', '#22d3ee', '#38d996', '#ffb547', '#ff5b6e', '#66a6ff'];

  type Tab = 'look' | 'actions' | 'widget';
  type Stage = 'choose' | 'edit';

  // ── The card being edited ──

  /** The level and orientation the request was made in (kept if the screen turns meanwhile). */
  let at = $state<EditTarget>(untrack(() => target));
  const tileNow = $derived.by(() => {
    if (req?.mode !== 'edit') return null;
    const id = req.id;
    const all = [...tiles, ...snap.tiles, ...(snap.portrait?.tiles ?? []), ...snap.unplaced.landscape, ...snap.unplaced.portrait];
    return all.find((t) => t.id === id) ?? null;
  });
  const placedNow = $derived(
    req?.mode === 'edit' && at.orientation === target.orientation && tiles.some((t) => t.id === req.id),
  );

  let orig = $state<CardOrig | null>(null);
  let folder = $state(false);
  let draft = $state<CardDraft>(draftOf(null));
  let stage = $state<Stage>('edit');
  /** What the chooser picked for a new card (the title follows it before a widget is chosen). */
  let flow = $state<'button' | 'widget'>('button');
  let tab = $state<Tab>('look');
  let busy = $state<null | 'save' | 'delete' | 'unplace'>(null);
  let error = $state<string | null>(null);
  let confirmDelete = $state(false);
  let uploading = $state(false);
  /** The card went away while open (another device deleted it). */
  const gone = $derived(req?.mode === 'edit' && orig != null && tileNow == null && busy == null);

  // A new request starts a fresh draft from the card as it is now (later snapshots don't reset it).
  $effect(() => {
    const r = req;
    untrack(() => {
      error = null;
      confirmDelete = false;
      busy = null;
      if (!r) return;
      at = target;
      if (r.mode === 'edit') {
        const t = tileNow;
        orig = t ? { label: t.label, icon: t.icon, style: t.style, on: t.on, widget: t.widget } : null;
        folder = !!t?.folder;
        draft = draftOf(orig);
        stage = 'edit';
        tab = t?.widget ? 'widget' : 'look';
      } else {
        orig = null;
        folder = false;
        draft = draftOf(null);
        stage = 'choose';
        tab = 'look';
      }
    });
  });

  const isWidget = $derived(draft.widget != null);
  const tabs = $derived<{ id: Tab; label: string }[]>(
    folder
      ? [{ id: 'look', label: 'Look' }, { id: 'actions', label: 'Actions' }]
      : isWidget
        ? [{ id: 'widget', label: 'Widget' }, { id: 'look', label: 'Look' }, { id: 'actions', label: 'Actions' }]
        : [{ id: 'look', label: 'Look' }, { id: 'actions', label: 'Actions' }, { id: 'widget', label: 'Widget' }],
  );

  const title = $derived(
    req?.mode === 'new'
      ? stage === 'choose' ? 'New card' : isWidget || (flow === 'widget' && tab === 'widget') ? 'New widget' : 'New button'
      : orig?.label || (orig?.widget ? 'Edit widget' : 'Edit card'),
  );

  function choose(kind: 'button' | 'widget') {
    stage = 'edit';
    flow = kind;
    tab = kind === 'widget' ? 'widget' : 'look';
  }

  // ── Preview ──

  const span = $derived.by((): [number, number] => {
    if (tileNow) return tileNow.span;
    if (req?.mode === 'new' && draft.widget) return widgetSpan(draft.widget.kind, req.pos, tiles, grid);
    return [1, 1];
  });
  const preview = $derived<TileView>({
    id: draft.widget ? previewId(draft.widget.kind) : '@preview/card',
    pos: [0, 0],
    span,
    key: null,
    label: draft.label.trim() || null,
    icon: draft.icon,
    style: draft.style,
    widget: draft.widget,
    has: {
      tap: draft.on.tap.kind !== 'none',
      long: draft.on.long.kind !== 'none',
      double: draft.on.double.kind !== 'none',
      hold: draft.on.hold.kind !== 'none',
    },
    on: {},
    folder,
  });
  const noop = () => {};

  const summary = (t: Trigger) => {
    const a = draft.on[t];
    if (a.kind === 'hotkey') return a.keys || 'Hotkey';
    if (a.kind === 'none') return null;
    return ACTION_LABEL[a.kind];
  };

  // ── Look: picture ──

  let fileInput: HTMLInputElement | undefined = $state();
  async function onFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const f = input.files?.[0];
    input.value = '';
    if (!f) return;
    if (f.size > MAX_UPLOAD) { error = 'That picture is over 15 MB.'; return; }
    uploading = true;
    error = null;
    try {
      draft.style.image = await uploadMedia(f);
    } catch (err) {
      error = err instanceof Error ? err.message : 'Upload failed.';
    } finally {
      uploading = false;
    }
  }

  // ── Footer ──

  async function run(kind: 'save' | 'delete' | 'unplace', op: EditOp) {
    busy = kind;
    error = null;
    const r = await editor.sendEdit(op, { quiet: true });
    busy = null;
    if (r.ok) {
      onclose();
      return true;
    }
    error = r.msg ?? 'That didn’t work.';
    return false;
  }

  async function save() {
    if (!req || busy) return;
    const bad = draftError(draft);
    if (bad) { error = bad; tab = 'actions'; return; }
    if (req.mode === 'new') {
      if (stage === 'choose') return;
      const tile = tilePatch(null, draft);
      if (Object.keys(tile).length === 0) { error = 'Give the card a label, an icon, an action or a widget.'; return; }
      if (await run('save', ops.addTile(at, tile, req.pos, span))) remember();
    } else {
      if (!tileNow) return;
      const patch = tilePatch(orig, draft);
      if (Object.keys(patch).length === 0) { onclose(); return; }
      if (await run('save', ops.updateTile(at, tileNow.id, patch))) remember();
    }
  }
  function remember() {
    if (draft.icon) rememberIcon(draft.icon);
  }

  const del = () => tileNow && run('delete', ops.deleteTile(at, tileNow.id));
  const unplace = () => tileNow && run('unplace', ops.unplace(at, tileNow.id));

  function onKey(e: KeyboardEvent) {
    // Ctrl/Cmd+Enter saves (PC editor).
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey) && stage === 'edit') { e.preventDefault(); void save(); }
  }
</script>

<Sheet open={req != null} {title} onclose={() => { if (!busy) onclose(); }}>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="ce" onkeydown={onKey}>
    {#if stage === 'choose'}
      <div class="choose">
        <button class="pick" onclick={() => choose('button')}>
          <span class="badge"><Icon node={ui.MousePointerClick} size={30} /></span>
          <span class="pt">Button</span>
          <span class="ps">Hotkeys, apps, links, media, text — on tap, long press, double tap or hold.</span>
        </button>
        <button class="pick" onclick={() => choose('widget')}>
          <span class="badge"><Icon node={ui.LayoutGrid} size={30} /></span>
          <span class="pt">Widget</span>
          <span class="ps">Flip clock, now playing, visualizer, volume, gauges and a focus timer.</span>
        </button>
      </div>
    {:else}
      <div class="top">
        <div class="stage" aria-label="Preview">
          <div class="pv" style:--cols={span[0]} style:--rows={span[1]} inert>
            {#key draft.widget?.kind}
              <Tile tile={preview} send={noop} />
            {/key}
          </div>
          <ul class="binds">
            {#each TRIGGERS as t (t)}
              {@const s = summary(t)}
              {#if s}<li><span>{TRIGGER_LABEL[t]}</span><b class:mono={draft.on[t].kind === 'hotkey'}>{s}</b></li>{/if}
            {/each}
          </ul>
        </div>

        <div class="main">
          <div class="tabs" role="tablist" aria-label="Card editor">
            {#each tabs as t (t.id)}
              <button role="tab" aria-selected={tab === t.id} class:on={tab === t.id} onclick={() => (tab = t.id)}>{t.label}</button>
            {/each}
          </div>

          {#if tab === 'look'}
            <section class="pane" role="tabpanel">
              <label class="lbl" for="ce-label">Label</label>
              <input id="ce-label" class="text" bind:value={draft.label} maxlength="40" placeholder={isWidget ? 'Optional' : 'OBS, Mute mic, Discord…'} autocomplete="off" />

              <div class="lbl">Icon</div>
              <IconPicker value={draft.icon} onpick={(n) => (draft.icon = n)} />

              <div class="colors">
                <ColorField label="Background" value={draft.style.bg} swatches={BG} onchange={(v) => (draft.style.bg = v)} />
                <ColorField label="Text & icon" value={draft.style.fg} swatches={FG} onchange={(v) => (draft.style.fg = v)} />
                <ColorField label="Glow accent" value={draft.style.accent} swatches={ACCENTS} onchange={(v) => (draft.style.accent = v)} />
              </div>

              <div class="row2">
                <div class="block">
                  <div class="lbl">Picture</div>
                  <div class="photo">
                    {#if draft.style.image}
                      <div class="thumb" style:background-image="url('{mediaUrl(draft.style.image)}')"></div>
                    {:else}
                      <div class="thumb empty"><Icon node={ui.ImageIcon} size={26} /></div>
                    {/if}
                    <div class="photo-actions">
                      <button class="btn" onclick={() => fileInput?.click()} disabled={uploading}>
                        <Icon node={ui.Upload} size={18} />{uploading ? 'Uploading…' : draft.style.image ? 'Replace' : 'Choose picture'}
                      </button>
                      {#if draft.style.image}
                        <button class="btn ghost" onclick={() => (draft.style.image = null)}>Remove</button>
                      {/if}
                    </div>
                    <input bind:this={fileInput} type="file" accept="image/jpeg,image/png,image/webp" hidden onchange={onFile} />
                  </div>
                </div>
                <div class="block">
                  <div class="lbl">Surface</div>
                  <div class="seg" role="radiogroup" aria-label="Surface">
                    {#each [[null, 'Theme'], [true, 'Glass'], [false, 'Solid']] as const as [v, l] (l)}
                      <button role="radio" aria-checked={draft.style.glass === v} class:on={draft.style.glass === v} onclick={() => (draft.style.glass = v)}>{l}</button>
                    {/each}
                  </div>
                </div>
              </div>
            </section>
          {:else if tab === 'actions'}
            <section class="pane" role="tabpanel">
              {#if isWidget}
                <p class="hint"><Icon node={ui.Info} size={16} /> Widgets have their own touch controls; actions set here run as well.</p>
              {/if}
              {#each TRIGGERS as t (t)}
                <div class="trig">
                  <div class="th">
                    <span class="tn">{TRIGGER_LABEL[t]}</span>
                    {#if t === 'hold'}<span class="tag">Safe for power</span>{/if}
                  </div>
                  <ActionPicker trigger={t} value={draft.on[t]} pages={snap.pages} onchange={(a) => (draft.on[t] = a)} />
                </div>
              {/each}
            </section>
          {:else}
            <section class="pane" role="tabpanel">
              <WidgetGallery value={draft.widget} onchange={(w) => (draft.widget = w)} />
              {#if isWidget}
                <button class="link" onclick={() => (draft.widget = null)}>Make it a plain button instead</button>
              {/if}
            </section>
          {/if}
        </div>
      </div>
    {/if}

    <footer>
      {#if gone}
        <p class="err" role="alert">This card was removed on another device.</p>
      {:else if error}
        <p class="err" role="alert">{error}</p>
      {/if}

      {#if confirmDelete}
        <div class="confirm" role="alertdialog" aria-label="Delete card">
          <p>
            <b>Delete “{orig?.label || 'this card'}”?</b> It goes from this page in landscape and portrait, on every
            device that shows the page. You can bring it back with Undo.
          </p>
          <div class="bar">
            <button class="btn" onclick={() => (confirmDelete = false)} disabled={busy != null}>Keep it</button>
            <button class="btn solid-danger" onclick={del} disabled={busy != null}>
              <Icon node={ui.Trash} size={18} />{busy === 'delete' ? 'Deleting…' : 'Delete card'}
            </button>
          </div>
        </div>
      {:else}
        <div class="bar">
          {#if req?.mode === 'edit' && !gone}
            <button class="btn danger" onclick={() => (confirmDelete = true)} disabled={busy != null}><Icon node={ui.Trash} size={18} />Delete</button>
            {#if placedNow}
              <button class="btn" onclick={unplace} disabled={busy != null}>
                <Icon node={ui.SquareDashed} size={18} />{busy === 'unplace' ? 'Removing…' : 'Remove from this layout'}
              </button>
            {/if}
          {:else if req?.mode === 'new' && stage === 'edit'}
            <button class="btn" onclick={() => (stage = 'choose')} disabled={busy != null}><Icon node={ui.ChevronLeft} size={18} />Back</button>
          {/if}
          <span class="grow"></span>
          <button class="btn" onclick={onclose} disabled={busy != null}>Cancel</button>
          {#if stage === 'edit'}
            <button class="btn primary" onclick={save} disabled={busy != null || gone || uploading || (req?.mode === 'new' && tab === 'widget' && !isWidget)}>
              {busy === 'save' ? 'Saving…' : req?.mode === 'new' ? 'Add card' : 'Save'}
            </button>
          {/if}
        </div>
      {/if}
    </footer>
  </div>
</Sheet>

<style>
  .ce { display: flex; flex-direction: column; gap: 24px; min-height: 0; }

  .choose { display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 20px; }
  .pick {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 12px;
    min-height: 220px;
    padding: 28px;
    text-align: left;
    border-radius: 24px;
    background:
      radial-gradient(120% 90% at 0% 0%, var(--accent-soft), transparent 60%),
      var(--surface);
    border: 1px solid var(--line-2);
    transition: transform 200ms var(--ease-out), border-color 200ms var(--ease-out), box-shadow 240ms var(--ease-out);
    animation: rise 380ms var(--ease-out) backwards;
  }
  .pick + .pick { animation-delay: 60ms; }
  .pick:hover { border-color: var(--accent); box-shadow: 0 24px 50px -30px var(--accent-glow); }
  .pick:active { transform: scale(0.985); }
  .badge {
    width: 64px;
    height: 64px;
    display: grid;
    place-items: center;
    border-radius: 20px;
    color: var(--on-accent);
    background: var(--accent);
    box-shadow: 0 14px 30px -14px var(--accent-glow);
  }
  .pt { margin-top: auto; font-size: 24px; font-weight: 800; letter-spacing: -0.02em; }
  .ps { font-size: 15px; line-height: 1.5; color: var(--muted); }

  .top { display: grid; grid-template-columns: minmax(200px, 260px) minmax(0, 1fr); gap: 28px; align-items: start; }
  .stage {
    position: sticky;
    top: 0;
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 20px;
    border-radius: 24px;
    background:
      radial-gradient(100% 70% at 50% 0%, var(--accent-soft), transparent 70%),
      var(--well);
    border: 1px solid var(--line);
  }
  .pv {
    display: grid;
    grid-template-columns: repeat(var(--cols), 1fr);
    grid-template-rows: repeat(var(--rows), 96px);
    gap: 10px;
    width: calc(var(--cols) / 2 * 100%);
    max-width: 100%;
    min-width: 50%;
    margin: 0 auto;
  }
  .binds { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .binds li { display: flex; justify-content: space-between; gap: 10px; font-size: 13px; }
  .binds span { color: var(--faint); font-weight: 600; }
  .binds b { font-weight: 700; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

  .main { display: flex; flex-direction: column; gap: 20px; min-width: 0; }
  .tabs { display: flex; gap: 6px; padding: 6px; border-radius: 18px; background: var(--well); border: 1px solid var(--line); align-self: flex-start; }
  .tabs button {
    min-height: 48px;
    padding: 0 22px;
    border-radius: 13px;
    font-size: 16px;
    font-weight: 700;
    color: var(--muted);
    transition: background-color 200ms var(--ease-out), color 200ms var(--ease-out);
  }
  .tabs button.on { color: var(--text); background: var(--surface-2); box-shadow: inset 0 1px 0 var(--sheen), 0 6px 16px -10px var(--shadow-soft); }

  .pane { display: flex; flex-direction: column; gap: 14px; animation: rise 260ms var(--ease-out) backwards; }
  .lbl { font-size: 12px; font-weight: 700; letter-spacing: 0.12em; text-transform: uppercase; color: var(--faint); margin-top: 10px; }
  .lbl:first-child { margin-top: 0; }
  .text {
    width: 100%;
    min-height: 56px;
    padding: 0 18px;
    font: inherit;
    font-size: 18px;
    font-weight: 600;
    color: var(--text);
    border-radius: 16px;
    background: var(--well);
    border: 1px solid var(--line-2);
    outline: none;
    user-select: text;
    -webkit-user-select: text;
    transition: border-color 160ms var(--ease-out), box-shadow 160ms var(--ease-out);
  }
  .text:focus { border-color: var(--accent); box-shadow: 0 0 0 4px var(--accent-soft); }
  .colors { display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 24px; margin-top: 12px; }
  .row2 { display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 24px; margin-top: 12px; }
  .block { display: flex; flex-direction: column; gap: 12px; }
  .block .lbl { margin-top: 0; }
  .photo { display: flex; align-items: center; gap: 16px; }
  .thumb {
    flex: none;
    width: 88px;
    height: 88px;
    border-radius: 18px;
    background: center / cover no-repeat var(--surface);
    border: 1px solid var(--line-2);
  }
  .thumb.empty { display: grid; place-items: center; color: var(--faint); }
  .photo-actions { display: flex; flex-wrap: wrap; gap: 10px; }
  .photo-actions .btn { white-space: nowrap; }
  .seg { display: flex; flex-wrap: wrap; gap: 8px; }
  .seg button {
    min-height: 52px;
    padding: 0 20px;
    border-radius: 14px;
    font-size: 15px;
    font-weight: 700;
    background: var(--surface);
    border: 1px solid var(--line-2);
    transition: background-color 160ms var(--ease-out), color 160ms var(--ease-out);
  }
  .seg button.on { color: var(--on-accent); background: var(--accent); border-color: transparent; }

  .trig { display: flex; flex-direction: column; gap: 12px; padding-bottom: 20px; border-bottom: 1px solid var(--line); }
  .trig:last-child { border-bottom: 0; padding-bottom: 0; }
  .th { display: flex; align-items: center; gap: 10px; }
  .tn { font-size: 18px; font-weight: 800; letter-spacing: -0.01em; }
  .tag { font-size: 12px; font-weight: 700; padding: 4px 10px; border-radius: 99px; color: var(--muted); background: var(--chip-bg); }
  .hint { display: flex; gap: 8px; align-items: flex-start; margin: 0; font-size: 14px; color: var(--muted); }
  .hint :global(svg) { margin-top: 2px; }
  .link { align-self: flex-start; min-height: 44px; font-weight: 700; color: var(--accent-ink); }

  footer {
    position: sticky;
    bottom: -24px;
    margin: 0 -24px -24px;
    padding: 20px 24px 24px;
    display: flex;
    flex-direction: column;
    gap: 14px;
    border-radius: 0 0 28px 28px;
    background: linear-gradient(to bottom, transparent, var(--bg-2) 18px);
    z-index: 2;
  }
  .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 12px; }
  .grow { flex: 1; }
  .btn {
    min-height: 56px;
    padding: 0 22px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    border-radius: 16px;
    font-size: 16px;
    font-weight: 700;
    background: var(--surface);
    border: 1px solid var(--line-2);
    transition: transform 160ms var(--ease-out);
  }
  .btn:active:not(:disabled) { transform: scale(0.97); }
  .btn:disabled { opacity: 0.55; cursor: default; }
  .btn.primary { min-width: 140px; color: var(--on-accent); background: var(--accent); border-color: transparent; box-shadow: 0 14px 30px -16px var(--accent-glow); }
  .btn.danger { color: var(--danger); border-color: color-mix(in oklab, var(--danger) 40%, transparent); }
  .btn.solid-danger { color: #fff; background: var(--danger); border-color: transparent; }
  .btn.ghost { background: transparent; }
  .confirm {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 20px 24px;
    border-radius: 20px;
    background: color-mix(in oklab, var(--danger) 10%, var(--bg-2));
    border: 1px solid color-mix(in oklab, var(--danger) 35%, transparent);
    animation: rise 240ms var(--ease-out) backwards;
  }
  .confirm p { margin: 0; font-size: 16px; line-height: 1.55; }
  .confirm .bar { justify-content: flex-end; }
  .err { margin: 0; color: var(--danger); font-weight: 600; font-size: 15px; }

  @media (max-width: 820px) {
    .top { grid-template-columns: 1fr; }
    .stage { position: static; flex-direction: row; align-items: center; }
    .pv { width: min(100%, calc(var(--cols) * 150px)); min-width: 0; flex: none; }
  }
  @keyframes rise { from { opacity: 0; transform: translateY(10px); } }
</style>
