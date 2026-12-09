<!--
  The lyrics look: style (Fisheye and Texting featured, big), backdrop, font and glow. Used on the
  lyrics screen's controls and in Customise. `onpick` gets one changed key at a time.
-->
<script lang="ts">
  import { BACKGROUNDS, FONTS, GLOWS, STYLES, loadBountiful } from '../lib/bountiful';
  import type { LyricsLook } from '../lib/protocol';

  let { look, onpick, compact = false }: {
    look: LyricsLook;
    onpick: (patch: Partial<LyricsLook>) => void;
    /** Customise: smaller cards, same choices. */
    compact?: boolean;
  } = $props();

  // The font chips draw in their own faces: Bountiful's font CSS comes with its chunk.
  $effect(() => { void loadBountiful().catch(() => {}); });

  const featured = STYLES.slice(0, 2);
  const rest = STYLES.slice(2);
</script>

<div class="llp" class:compact>
  <section>
    <h4>Style</h4>
    <div class="featured" role="radiogroup" aria-label="Lyric style">
      {#each featured as s (s.id)}
        <button class="feat {s.id}" role="radio" aria-checked={look.style === s.id} class:on={look.style === s.id} onclick={() => onpick({ style: s.id })}>
          <span class="art" aria-hidden="true">
            {#if s.id === 'fisheye'}
              <span class="fe"><i>soft</i><b>neon</b><i>rain</i></span>
            {:else}
              <span class="tx"><i class="them">are you up?</i><i class="me">on my way</i></span>
            {/if}
          </span>
          <span class="nm">{s.name}</span>
          <span class="bl">{s.blurb}</span>
        </button>
      {/each}
    </div>
    <div class="styles" role="radiogroup" aria-label="More lyric styles">
      {#each rest as s (s.id)}
        <button class="sty" role="radio" aria-checked={look.style === s.id} class:on={look.style === s.id} onclick={() => onpick({ style: s.id })}>
          <span class="nm">{s.name}</span>
          <span class="bl">{s.blurb}</span>
        </button>
      {/each}
    </div>
  </section>

  <section>
    <h4>Backdrop</h4>
    <div class="chips" role="radiogroup" aria-label="Backdrop">
      {#each BACKGROUNDS as b (b.id)}
        <button class="chip" role="radio" aria-checked={look.background === b.id} class:on={look.background === b.id} onclick={() => onpick({ background: b.id })}>{b.name}</button>
      {/each}
    </div>
  </section>

  <section>
    <h4>Font</h4>
    <div class="fonts" role="radiogroup" aria-label="Lyric font">
      {#each FONTS as f (f.id)}
        <button class="font" role="radio" aria-checked={look.font === f.id} class:on={look.font === f.id} style:font-family={f.family} onclick={() => onpick({ font: f.id })}>
          <span class="aa">Aa</span><span class="fn">{f.name}</span>
        </button>
      {/each}
    </div>
  </section>

  <section>
    <h4>Edge glow</h4>
    <div class="chips" role="radiogroup" aria-label="Edge glow">
      {#each GLOWS as g (g.id)}
        <button class="chip" role="radio" aria-checked={look.glow === g.id} class:on={look.glow === g.id} onclick={() => onpick({ glow: g.id })}>{g.name}</button>
      {/each}
    </div>
  </section>
</div>

<style>
  .llp { display: flex; flex-direction: column; gap: 26px; }
  h4 { margin: 0 0 12px; font-size: 12px; font-weight: 800; letter-spacing: 0.14em; text-transform: uppercase; color: var(--faint, rgb(255 255 255 / 0.55)); }
  button { font: inherit; color: inherit; cursor: pointer; transition: transform 160ms var(--ease-out, ease), border-color 160ms, background-color 160ms; }
  button:active { transform: scale(0.97); }

  .featured { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; margin-bottom: 14px; }
  .feat {
    display: grid; grid-template-rows: 1fr auto auto; gap: 4px; text-align: left; padding: 12px 12px 16px;
    min-height: 210px; border-radius: 22px; background: rgb(255 255 255 / 0.06); border: 1px solid rgb(255 255 255 / 0.1);
  }
  .compact .feat { min-height: 160px; }
  .feat.on, .sty.on { border-color: var(--accent); box-shadow: 0 0 0 1px var(--accent), 0 18px 40px -26px var(--accent-glow, var(--accent)); }
  .art {
    position: relative; display: grid; place-items: center; border-radius: 14px; overflow: hidden; min-height: 110px;
    background: radial-gradient(70% 90% at 30% 20%, color-mix(in oklab, var(--accent) 55%, #000), transparent 70%), radial-gradient(80% 80% at 90% 100%, #3a1d6e, transparent 70%), #0b0a12;
  }
  .fe { display: flex; align-items: baseline; gap: 0.3em; font-family: 'BL Jakarta', 'Plus Jakarta Sans', sans-serif; color: #fff; }
  .fe i { font-style: normal; font-weight: 600; font-size: 20px; opacity: 0.55; transform: scaleX(0.85); }
  .fe b { font-weight: 800; font-size: 44px; letter-spacing: -0.02em; text-shadow: 0 0 28px color-mix(in oklab, var(--accent) 70%, #fff); }
  .tx { display: flex; flex-direction: column; gap: 8px; width: 78%; font-family: 'BL Jakarta', 'Plus Jakarta Sans', sans-serif; font-weight: 600; font-size: 15px; }
  .tx i { font-style: normal; padding: 7px 13px; border-radius: 18px; max-width: 80%; }
  .tx .them { align-self: flex-start; background: #26252a; color: #fff; border-bottom-left-radius: 5px; }
  .tx .me { align-self: flex-end; background: #0a84ff; color: #fff; border-bottom-right-radius: 5px; }
  .nm { font-size: 18px; font-weight: 800; padding: 6px 4px 0; }
  .bl { font-size: 13.5px; color: var(--muted, rgb(255 255 255 / 0.65)); padding: 0 4px; }

  .styles { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 10px; }
  .sty { display: flex; flex-direction: column; align-items: flex-start; gap: 2px; padding: 14px 16px; min-height: 72px; border-radius: 16px; text-align: left; background: rgb(255 255 255 / 0.05); border: 1px solid rgb(255 255 255 / 0.09); }
  .sty .nm { font-size: 16px; padding: 0; }
  .sty .bl { padding: 0; font-size: 12.5px; }

  .chips { display: flex; flex-wrap: wrap; gap: 8px; }
  .chip { min-height: 48px; padding: 0 18px; border-radius: 14px; font-size: 15px; font-weight: 700; background: rgb(255 255 255 / 0.06); border: 1px solid rgb(255 255 255 / 0.1); }
  .chip.on, .font.on { color: var(--on-accent, #fff); background: var(--accent); border-color: transparent; }

  .fonts { display: grid; grid-template-columns: repeat(auto-fill, minmax(132px, 1fr)); gap: 8px; }
  .font { display: flex; flex-direction: column; align-items: flex-start; gap: 2px; padding: 10px 14px; min-height: 68px; border-radius: 14px; text-align: left; background: rgb(255 255 255 / 0.05); border: 1px solid rgb(255 255 255 / 0.09); }
  .aa { font-size: 24px; line-height: 1.1; }
  .fn { font-size: 12px; font-family: 'Plus Jakarta Sans', sans-serif; font-weight: 600; opacity: 0.8; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 100%; }
</style>
