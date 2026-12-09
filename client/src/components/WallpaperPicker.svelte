<!--
  Wallpaper studio (inside Customise): the six kinds as preview tiles, then the chosen kind's
  editor — colour swatches, a gradient builder (2–3 stops + angle), a photo from the gallery, the
  live styles (three shaders, two still patterns), album art — then dim / blur / saturation and tilt parallax.

  `oninput` previews a patch (a drag in progress), `onchange` saves one; both carry
  set_wallpaper patches from `wallpaperPatch`.
-->
<script lang="ts">
  import { wallPaint, wallpaperPatch, type Patch } from '../lib/customise';
  import { mediaUrl, uploadMedia } from '../lib/host';
  import { ui } from '../lib/icons';
  import type { AlbumLook, LiveKind, WallKind, Wallpaper } from '../lib/protocol';
  import { livePalette } from '../lib/theme';
  import { isPattern } from '../wallpapers/pattern';
  import Icon from './Icon.svelte';
  import Slider from './Slider.svelte';

  let { wall, accent, albumArt, note = () => null, oninput, onchange, oncancel, ondrag }: {
    /** The resolved wallpaper being edited (with any unsaved preview applied). */
    wall: Wallpaper;
    accent: string;
    /** Current album art, if music is playing. */
    albumArt: string | null;
    /** "This device overrides this" for a wallpaper key, if it won't show here. */
    note?: (key: string) => string | null;
    oninput: (p: Patch) => void;
    onchange: (p: Patch) => void;
    oncancel: () => void;
    ondrag: (dragging: boolean) => void;
  } = $props();

  const MAX_UPLOAD = 15 * 1024 * 1024;
  const KINDS: { kind: WallKind; label: string }[] = [
    { kind: 'none', label: 'None' },
    { kind: 'color', label: 'Colour' },
    { kind: 'gradient', label: 'Gradient' },
    { kind: 'image', label: 'Photo' },
    { kind: 'live', label: 'Live' },
    { kind: 'album_art', label: 'Album art' },
  ];
  const LIVE: { live: LiveKind; label: string; blurb: string }[] = [
    { live: 'aurora', label: 'Aurora', blurb: 'Flowing bands' },
    { live: 'orbs', label: 'Orbs', blurb: 'Slow colour blobs' },
    { live: 'grain', label: 'Grain', blurb: 'Film grain over a gradient' },
    { live: 'drip', label: 'Drip', blurb: 'Blobs melting from the top' },
    { live: 'sparkle', label: 'Sparkle', blurb: 'Faint stars, still' },
  ];
  /** Album-art looks: Tessel's drift, then Bountiful Lyrics' backdrops. */
  const ALBUM: { look: AlbumLook; label: string; blurb: string }[] = [
    { look: 'drift', label: 'Drift', blurb: 'Blurred, slowly moving' },
    { look: 'frosted', label: 'Frosted', blurb: 'Behind frosted glass' },
    { look: 'grain', label: 'Film grain', blurb: 'Album colours, live grain' },
    { look: 'cinematic', label: 'Cinematic', blurb: 'Deep blur, dark edges' },
    { look: 'ambient', label: 'Ambient', blurb: 'Glowing colour light' },
  ];
  const COLORS = ['#0b0b10', '#05070f', '#12002b', '#0b1a12', '#1a0f0a', '#0e0e0e', '#f2ede3', '#e9eef5'];
  const GRADIENTS: string[][] = [
    ['#1a1033', '#3b1f5e', '#7c5cff'],
    ['#05070f', '#0d1838', '#1d3a7a'],
    ['#12002b', '#5a0a6e', '#00d4ff'],
    ['#07130d', '#14301f', '#2a5a3c'],
    ['#2b0f1e', '#a1304f', '#ffb547'],
    ['#0b1320', '#2a4d6e', '#9be7ff'],
    ['#140806', '#5a1a0e', '#ff6b3d'],
    ['#0e0e12', '#2a2a33', '#5a5a66'],
  ];

  let uploading = $state(false);
  let error = $state<string | null>(null);
  let fileInput: HTMLInputElement | undefined = $state();

  const palette = $derived(livePalette(wall, accent));
  const stops = $derived(wall.gradient.length >= 2 ? wall.gradient : [palette[0], palette[1], palette[3]]);
  const sameStops = (a: string[], b: string[]) => a.length === b.length && a.every((c, i) => c.toLowerCase() === b[i].toLowerCase());

  function pickKind(k: WallKind) {
    error = null;
    switch (k) {
      case 'color': return onchange(wallpaperPatch('color', wall.color));
      case 'gradient': return onchange({ ...wallpaperPatch('gradient', stops), angle: wall.angle });
      case 'live': return onchange(wallpaperPatch('live', wall.live));
      case 'image': return wall.image ? onchange(wallpaperPatch('image', wall.image)) : fileInput?.click();
      default: return onchange(wallpaperPatch('kind', k));
    }
  }

  function setStop(i: number, c: string, save: boolean) {
    const next = [...stops];
    next[i] = c;
    (save ? onchange : oninput)(wallpaperPatch('gradient', next));
  }
  const addStop = () => onchange(wallpaperPatch('gradient', [...stops, palette[2]]));
  const dropStop = (i: number) => onchange(wallpaperPatch('gradient', stops.filter((_, j) => j !== i)));

  async function onFile(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const f = input.files?.[0];
    input.value = '';
    if (!f) return;
    if (f.size > MAX_UPLOAD) { error = 'That photo is over 15 MB.'; return; }
    uploading = true;
    error = null;
    try {
      onchange(wallpaperPatch('image', await uploadMedia(f)));
    } catch (err) {
      error = err instanceof Error ? err.message : 'Upload failed.';
    } finally {
      uploading = false;
    }
  }

  const tileBg = (k: WallKind) =>
    k === 'image' && wall.image ? `center / cover no-repeat url('${mediaUrl(wall.image)}')`
    : k === 'album_art' && albumArt ? `center / cover no-repeat url('${albumArt}')`
    : wallPaint({ ...wall, kind: k, gradient: k === 'gradient' ? stops : wall.gradient }, accent);

  const pct = (v: number) => `${Math.round(v * 100)}%`;
  const sourceNote = $derived(['kind', 'color', 'gradient', 'image', 'live'].map((k) => note(k)).find((n) => n) ?? null);
</script>

<div class="studio">
  <div class="kinds" role="radiogroup" aria-label="Wallpaper">
    {#each KINDS as k (k.kind)}
      <button class="kind" role="radio" aria-checked={wall.kind === k.kind} class:on={wall.kind === k.kind} onclick={() => pickKind(k.kind)}>
        <span class="sw" class:blurred={k.kind === 'album_art' && !!albumArt} style:background={tileBg(k.kind)}>
          {#if k.kind === 'image' && !wall.image}<Icon node={ui.ImageIcon} size={22} />{/if}
          {#if k.kind === 'album_art' && !albumArt}<Icon node={ui.Music} size={22} />{/if}
          {#if k.kind === 'live'}<Icon node={ui.Sparkles} size={20} />{/if}
        </span>
        <span class="kl">{k.label}</span>
      </button>
    {/each}
  </div>

  {#if sourceNote}<p class="shadow" role="status">{sourceNote}</p>{/if}

  <div class="panel">
    {#if wall.kind === 'none'}
      <p class="hint">Tessel’s classic dark backdrop with a soft glow in your accent colour.</p>
    {:else if wall.kind === 'color'}
      <div class="row">
        {#each COLORS as c (c)}
          <button class="dot" style:--c={c} class:on={wall.color.toLowerCase() === c} aria-label={c} onclick={() => onchange(wallpaperPatch('color', c))}></button>
        {/each}
        <label class="dot pick" title="Any colour">
          <input type="color" value={wall.color} aria-label="Any colour"
            oninput={(e) => oninput(wallpaperPatch('color', e.currentTarget.value))}
            onchange={(e) => onchange(wallpaperPatch('color', e.currentTarget.value))} />
          <Icon node={ui.Palette} size={18} />
        </label>
      </div>
    {:else if wall.kind === 'gradient'}
      <div class="grad">
        <div class="gprev" style:background={wallPaint({ ...wall, gradient: stops }, accent)}>
          <span class="arrow" style:transform="rotate({wall.angle}deg)"></span>
        </div>
        <div class="gside">
          <div class="stops">
            {#each stops as c, i (i)}
              <div class="stop">
                <label class="chip" style:--c={c}>
                  <input type="color" value={c} aria-label="Colour stop {i + 1}"
                    oninput={(e) => setStop(i, e.currentTarget.value, false)}
                    onchange={(e) => setStop(i, e.currentTarget.value, true)} />
                </label>
                {#if stops.length > 2}
                  <button class="x" aria-label="Remove stop {i + 1}" onclick={() => dropStop(i)}><Icon node={ui.X} size={14} stroke={2.6} /></button>
                {/if}
              </div>
            {/each}
            {#if stops.length < 3}
              <button class="chip add" aria-label="Add a colour stop" onclick={addStop}><Icon node={ui.Plus} size={20} /></button>
            {/if}
          </div>
          <Slider label="Angle" value={wall.angle} min={0} max={360} step={5} reset={155} format={(v) => `${v}°`} note={note('angle')}
            oninput={(v) => oninput(wallpaperPatch('angle', v))} onchange={(v) => onchange(wallpaperPatch('angle', v))} {oncancel} {ondrag} />
        </div>
      </div>
      <div class="row">
        {#each GRADIENTS as g (g.join())}
          <button class="gsw" class:on={sameStops(g, wall.gradient)} style:background="linear-gradient({wall.angle}deg, {g.join(', ')})"
            aria-label="Gradient {g.join(' to ')}" onclick={() => onchange(wallpaperPatch('gradient', g))}></button>
        {/each}
      </div>
    {:else if wall.kind === 'image'}
      <div class="photo">
        <div class="thumb" style:background-image={wall.image ? `url('${mediaUrl(wall.image)}')` : null}>
          {#if !wall.image}<Icon node={ui.ImageIcon} size={28} />{/if}
        </div>
        <div class="pside">
          <button class="btn" onclick={() => fileInput?.click()} disabled={uploading}>
            <Icon node={ui.Upload} size={18} />{uploading ? 'Uploading…' : wall.image ? 'Choose another photo' : 'Choose from gallery'}
          </button>
          <p class="hint">JPEG, PNG or WebP up to 15 MB. Kept on your PC.</p>
        </div>
      </div>
    {:else if wall.kind === 'live'}
      <div class="lives">
        {#each LIVE as l (l.live)}
          <button class="live {l.live}" class:on={wall.live === l.live} aria-pressed={wall.live === l.live}
            style:--l0={palette[0]} style:--l1={palette[1]} style:--l2={palette[2]} style:--l3={palette[3]}
            onclick={() => onchange(wallpaperPatch('live', l.live))}>
            <span class="lv" style:background={isPattern(l.live) ? wallPaint({ ...wall, live: l.live }, accent, 0.22) : undefined}><i></i><i></i><i></i></span>
            <span class="ln">{l.label}</span>
            <span class="lb">{l.blurb}</span>
          </button>
        {/each}
      </div>
    {:else if wall.kind === 'album_art'}
      <div class="looks" role="radiogroup" aria-label="Album art look">
        {#each ALBUM as a (a.look)}
          <button class="alook {a.look}" role="radio" aria-checked={(wall.album_look ?? 'drift') === a.look} class:on={(wall.album_look ?? 'drift') === a.look}
            onclick={() => onchange(wallpaperPatch('album_look', a.look))}>
            <span class="av" style:--art={albumArt ? `url('${albumArt}')` : 'none'} style:--l0={palette[0]} style:--l1={palette[1]}><i></i></span>
            <span class="ln">{a.label}</span>
            <span class="lb">{a.blurb}</span>
          </button>
        {/each}
      </div>
      <p class="hint">{albumArt ? 'The cover of what’s playing on your PC. Frosted, Film grain, Cinematic and Ambient are Bountiful Lyrics backdrops in the album’s colours.' : 'Shows the cover of what’s playing on your PC. Until music plays, Drift shows your theme’s colours and the other looks a soft default.'}</p>
    {/if}
    {#if error}<p class="err" role="alert">{error}</p>{/if}
    <input bind:this={fileInput} type="file" accept="image/*" hidden onchange={onFile} />
  </div>

  {#if wall.kind !== 'none'}
    <div class="adjust">
      <Slider label="Dim" value={wall.dim} min={0} max={0.9} step={0.01} reset={0.35} format={pct} note={note('dim')}
        oninput={(v) => oninput(wallpaperPatch('dim', v))} onchange={(v) => onchange(wallpaperPatch('dim', v))} {oncancel} {ondrag} />
      <Slider label="Saturation" value={wall.saturation} min={0} max={2} step={0.05} reset={1} format={pct} note={note('saturation')}
        oninput={(v) => oninput(wallpaperPatch('saturation', v))} onchange={(v) => onchange(wallpaperPatch('saturation', v))} {oncancel} {ondrag} />
      {#if wall.kind === 'image' || (wall.kind === 'album_art' && (wall.album_look ?? 'drift') === 'drift')}
        <Slider label="Blur" value={wall.blur} min={0} max={48} step={1} reset={0} format={(v) => `${v} px`} note={note('blur')}
          oninput={(v) => oninput(wallpaperPatch('blur', v))} onchange={(v) => onchange(wallpaperPatch('blur', v))} {oncancel} {ondrag} />
      {/if}
    </div>
  {/if}

  <div class="toggle">
    <div><span class="tk">Tilt parallax</span><span class="ts">The wallpaper shifts a few pixels as you tilt the tablet</span></div>
    <button class="switch" role="switch" aria-checked={wall.parallax} aria-label="Tilt parallax"
      onclick={() => onchange(wallpaperPatch('parallax', !wall.parallax))}><span class="knob"></span></button>
  </div>
  {#if note('parallax')}<p class="shadow" role="status">{note('parallax')}</p>{/if}
</div>

<style>
  .looks { display: grid; grid-template-columns: repeat(auto-fill, minmax(120px, 1fr)); gap: 10px; }
  .alook { display: flex; flex-direction: column; gap: 4px; padding: 6px 6px 12px; border-radius: 18px; text-align: left; background: var(--surface); border: 1px solid var(--line); transition: transform 180ms var(--ease-out), border-color 180ms var(--ease-out); }
  .alook:active { transform: scale(0.96); }
  .alook.on { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent), 0 14px 30px -20px var(--accent-glow); }
  .alook .ln { font-size: 14px; font-weight: 800; padding: 4px 6px 0; }
  .alook .lb { font-size: 12px; color: var(--muted); padding: 0 6px; }
  .av { position: relative; aspect-ratio: 16 / 10; border-radius: 12px; overflow: hidden; background: linear-gradient(135deg, var(--l0), var(--l1)); }
  .av::before { content: ''; position: absolute; inset: -20%; background: var(--art) center / cover; }
  .av i { position: absolute; inset: 0; }
  .drift .av::before { filter: blur(10px) saturate(1.2); }
  .frosted .av::before { filter: blur(9px) saturate(1.5) brightness(0.7); }
  .frosted .av i { background: linear-gradient(160deg, rgb(255 255 255 / 0.16), transparent 40%, rgb(0 0 0 / 0.2)); }
  .grain .av::before { opacity: 0; }
  .grain .av { background: color-mix(in oklab, var(--l0) 22%, #0e0d0c); }
  .grain .av i { opacity: 0.35; background-image: url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='120' height='120'><filter id='n'><feTurbulence type='fractalNoise' baseFrequency='.85' numOctaves='3' stitchTiles='stitch'/><feColorMatrix values='0 0 0 0 1  0 0 0 0 1  0 0 0 0 1  0 0 0 .55 0'/></filter><rect width='100%' height='100%' filter='url(%23n)'/></svg>"); }
  .cinematic .av::before { filter: blur(14px) saturate(1.3) brightness(0.5); }
  .cinematic .av i { background: radial-gradient(110% 85% at 50% 48%, transparent 25%, rgb(0 0 0 / 0.75)); }
  .ambient .av::before { opacity: 0; }
  .ambient .av { background: radial-gradient(60% 70% at 30% 35%, var(--l0), transparent 70%), radial-gradient(60% 70% at 75% 70%, var(--l1), transparent 70%), #08070c; }
  .studio { display: flex; flex-direction: column; gap: 22px; }
  .kinds { display: grid; grid-template-columns: repeat(auto-fill, minmax(104px, 1fr)); gap: 10px; }
  .kind { display: flex; flex-direction: column; gap: 8px; padding: 6px 6px 10px; border-radius: 18px; background: var(--surface); border: 1px solid var(--line); transition: transform 180ms var(--ease-out), border-color 180ms var(--ease-out); }
  .kind:active { transform: scale(0.96); }
  .kind.on { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent), 0 14px 30px -20px var(--accent-glow); }
  .sw { position: relative; aspect-ratio: 16 / 10; border-radius: 12px; display: grid; place-items: center; color: rgb(255 255 255 / 0.8); overflow: hidden; box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.08); }
  .sw.blurred { filter: saturate(1.2); }
  .kl { font-size: 13.5px; font-weight: 700; text-align: center; }

  .panel { display: flex; flex-direction: column; gap: 16px; animation: rise 240ms var(--ease-out) backwards; }
  .row { display: flex; flex-wrap: wrap; gap: 10px; }
  .dot { position: relative; width: 48px; height: 48px; border-radius: 15px; display: grid; place-items: center; background: var(--c, var(--surface-2)); border: 1px solid var(--line-2); color: #fff; overflow: hidden; transition: transform 160ms var(--ease-out); }
  .dot:active { transform: scale(0.92); }
  .dot.on { box-shadow: 0 0 0 2px var(--bg-2), 0 0 0 4px var(--text); }
  .pick { background: conic-gradient(from 90deg, #ff5b6e, #ffb547, #38d996, #66a6ff, #b44cff, #ff5b6e); cursor: pointer; }
  .pick input, .chip input { position: absolute; inset: 0; width: 100%; height: 100%; opacity: 0; cursor: pointer; border: 0; padding: 0; }

  .grad { display: grid; grid-template-columns: minmax(140px, 220px) minmax(0, 1fr); gap: 20px; align-items: center; }
  .gprev { position: relative; aspect-ratio: 16 / 10; border-radius: 16px; display: grid; place-items: center; box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.08); }
  .arrow { width: 44px; height: 44px; border-radius: 50%; border: 2px solid rgb(255 255 255 / 0.7); position: relative; transition: transform 120ms linear; }
  .arrow::after { content: ''; position: absolute; left: 50%; top: -2px; width: 2px; height: 50%; margin-left: -1px; background: #fff; border-radius: 2px; }
  .gside { display: flex; flex-direction: column; gap: 14px; min-width: 0; }
  .stops { display: flex; gap: 12px; align-items: center; }
  .stop { position: relative; }
  .chip { position: relative; display: grid; place-items: center; width: 56px; height: 56px; border-radius: 18px; background: var(--c, var(--surface)); border: 1px solid var(--line-2); box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.15); cursor: pointer; overflow: hidden; }
  .chip.add { color: var(--muted); border-style: dashed; background: transparent; }
  .x { position: absolute; top: -8px; right: -8px; width: 26px; height: 26px; display: grid; place-items: center; border-radius: 50%; color: var(--text); background: var(--bg-2); border: 1px solid var(--line-2); }
  .gsw { width: 64px; height: 44px; border-radius: 14px; border: 1px solid var(--line-2); transition: transform 160ms var(--ease-out); }
  .gsw:active { transform: scale(0.94); }
  .gsw.on { box-shadow: 0 0 0 2px var(--bg-2), 0 0 0 4px var(--text); }

  .photo { display: flex; align-items: center; gap: 18px; flex-wrap: wrap; }
  .thumb { flex: none; width: 160px; aspect-ratio: 16 / 10; border-radius: 16px; display: grid; place-items: center; color: var(--faint); background: center / cover no-repeat var(--surface); border: 1px solid var(--line-2); }
  .pside { display: flex; flex-direction: column; gap: 10px; align-items: flex-start; }
  .btn { min-height: 52px; padding: 0 20px; display: inline-flex; align-items: center; gap: 10px; border-radius: 15px; font-size: 15px; font-weight: 700; background: var(--surface); border: 1px solid var(--line-2); }
  .btn:disabled { opacity: 0.55; }
  .hint { margin: 0; font-size: 14px; line-height: 1.5; color: var(--muted); max-width: 46ch; }
  .shadow { margin: 0; font-size: 13px; line-height: 1.4; font-weight: 600; color: var(--warn); }
  .err { margin: 0; color: var(--danger); font-weight: 600; font-size: 14px; }

  .lives { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; }
  .live { display: flex; flex-direction: column; gap: 4px; padding: 6px 6px 12px; text-align: left; border-radius: 18px; background: var(--surface); border: 1px solid var(--line); transition: transform 180ms var(--ease-out); }
  .live:active { transform: scale(0.97); }
  .live.on { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent); }
  .lv { position: relative; aspect-ratio: 16 / 9; margin-bottom: 6px; border-radius: 12px; overflow: hidden; background: linear-gradient(160deg, var(--l0), var(--l1)); isolation: isolate; }
  .lv i { position: absolute; display: block; }
  .ln { padding: 0 6px; font-size: 15px; font-weight: 800; }
  .lb { padding: 0 6px; font-size: 12.5px; color: var(--muted); }

  /* Aurora: soft diagonal bands sliding across. */
  .aurora .lv i { inset: -40% -60%; background: linear-gradient(115deg, transparent 30%, color-mix(in oklab, var(--l2) 70%, transparent) 42%, transparent 54%, color-mix(in oklab, var(--l3) 60%, transparent) 66%, transparent 78%); filter: blur(6px); animation: band 9s ease-in-out infinite alternate; }
  .aurora .lv i:nth-child(2) { animation-duration: 13s; animation-direction: alternate-reverse; opacity: 0.6; }
  .aurora .lv i:nth-child(3) { display: none; }
  @keyframes band { from { transform: translateX(-12%) rotate(-4deg); } to { transform: translateX(12%) rotate(4deg); } }
  /* Orbs: three blurred blobs wandering. */
  .orbs .lv i { width: 55%; aspect-ratio: 1; border-radius: 50%; filter: blur(14px); animation: orb 11s ease-in-out infinite alternate; }
  .orbs .lv i:nth-child(1) { left: -8%; top: -10%; background: var(--l3); }
  .orbs .lv i:nth-child(2) { right: -6%; bottom: -20%; background: var(--l2); animation-duration: 15s; animation-direction: alternate-reverse; }
  .orbs .lv i:nth-child(3) { left: 30%; top: 30%; width: 35%; background: color-mix(in oklab, var(--l3) 50%, var(--l2)); animation-duration: 9s; }
  @keyframes orb { from { transform: translate3d(0, 0, 0); } to { transform: translate3d(18%, 14%, 0); } }
  /* Grain: noise shimmering over the gradient. */
  .grain .lv { background: linear-gradient(160deg, var(--l0), var(--l1) 55%, var(--l3)); }
  .grain .lv i { inset: -50%; opacity: 0.35; mix-blend-mode: overlay; background-image: url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='120' height='120'><filter id='n'><feTurbulence type='fractalNoise' baseFrequency='1.1' numOctaves='2' stitchTiles='stitch'/></filter><rect width='100%' height='100%' filter='url(%23n)'/></svg>"); animation: grain 0.9s steps(4) infinite; }
  .grain .lv i:nth-child(n + 2) { display: none; }
  /* Drip, sparkle: the pattern itself (inline background), nothing moving. */
  .drip .lv i,
  .sparkle .lv i { display: none; }
  @keyframes grain { 0% { transform: translate(0, 0); } 25% { transform: translate(-6%, 4%); } 50% { transform: translate(5%, -5%); } 75% { transform: translate(-3%, -6%); } 100% { transform: translate(0, 0); } }

  .adjust { display: grid; grid-template-columns: repeat(auto-fit, minmax(220px, 1fr)); gap: 18px 28px; }
  .toggle { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
  .toggle > div { display: flex; flex-direction: column; gap: 3px; }
  .tk { font-size: 15px; font-weight: 700; }
  .ts { font-size: 13px; color: var(--muted); }
  .switch { flex: none; width: 64px; height: 36px; padding: 4px; border-radius: 99px; background: var(--surface-2); border: 1px solid var(--line-2); transition: background-color 200ms var(--ease-out); }
  .knob { display: block; width: 26px; height: 26px; border-radius: 50%; background: var(--muted); transition: transform 240ms var(--ease-out), background-color 200ms var(--ease-out); }
  .switch[aria-checked='true'] { background: var(--accent); border-color: transparent; }
  .switch[aria-checked='true'] .knob { transform: translateX(28px); background: var(--on-accent); }

  @media (max-width: 640px) {
    .grad { grid-template-columns: 1fr; }
    .lives { grid-template-columns: 1fr 1fr; }
  }
  @keyframes rise { from { opacity: 0; transform: translateY(8px); } }
</style>
