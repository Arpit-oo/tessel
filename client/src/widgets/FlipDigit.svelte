<!--
  One split-flap card. On change the top flap (old character) folds down to the hinge, then the
  bottom flap (new character) falls into place: 0.6 s, no overshoot. Reduced motion: a crossfade.
  Sized by the parent through --dh (card height).
-->
<script lang="ts">
  import { untrack } from 'svelte';

  const FLIP_MS = 600;

  let { ch }: { ch: string } = $props();

  let cur = $state(untrack(() => ch));
  let prev = $state(untrack(() => ch));
  let flipping = $state(false);
  /** Bumped per change so the flap elements (and their animations) are recreated. */
  let n = $state(0);

  const reduce = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const c = ch;
    untrack(() => {
      if (c === cur) return;
      prev = cur;
      cur = c;
      n++;
      flipping = true;
      clearTimeout(timer);
      timer = setTimeout(() => (flipping = false), FLIP_MS);
    });
  });
  $effect(() => () => clearTimeout(timer));
</script>

<div class="card" class:blank={cur === ' ' && !flipping} aria-hidden="true">
  {#if reduce}
    {#key n}
      <div class="layer fade-in">
        <div class="half top"><span>{cur}</span></div>
        <div class="half bottom"><span>{cur}</span></div>
      </div>
      {#if flipping}
        <div class="layer fade-out">
          <div class="half top"><span>{prev}</span></div>
          <div class="half bottom"><span>{prev}</span></div>
        </div>
      {/if}
    {/key}
  {:else}
    <div class="half top"><span>{cur}</span></div>
    <div class="half bottom"><span>{flipping ? prev : cur}</span></div>
    {#key n}
      {#if flipping}
        <div class="half top flap fold"><span>{prev}</span></div>
        <div class="half bottom flap unfold"><span>{cur}</span></div>
      {/if}
    {/key}
  {/if}
  <i class="hinge"></i>
</div>

<style>
  .card {
    --dw: calc(var(--dh) * 0.68);
    position: relative;
    width: var(--dw);
    height: var(--dh);
    flex: none;
    border-radius: calc(var(--dh) * 0.09);
    perspective: calc(var(--dh) * 4);
    font-size: calc(var(--dh) * 0.8);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    letter-spacing: -0.02em;
    line-height: var(--dh);
    color: var(--flip-ink);
    box-shadow:
      0 calc(var(--dh) * 0.04) calc(var(--dh) * 0.1) -2px var(--shadow-deep),
      0 1px 0 var(--edge-lo);
  }
  .layer { position: absolute; inset: 0; }

  .half {
    position: absolute;
    left: 0;
    right: 0;
    height: 50%;
    overflow: hidden;
    backface-visibility: hidden;
    -webkit-backface-visibility: hidden;
  }
  .half span {
    position: absolute;
    left: 0;
    right: 0;
    height: var(--dh);
    text-align: center;
  }
  .top {
    top: 0;
    border-radius: calc(var(--dh) * 0.09) calc(var(--dh) * 0.09) 0 0;
    background: linear-gradient(180deg, var(--flip-hi), var(--flip-lo));
    box-shadow: inset 0 1px 0 var(--sheen);
    transform-origin: 50% 100%;
  }
  .top span { top: 0; }
  .bottom {
    bottom: 0;
    border-radius: 0 0 calc(var(--dh) * 0.09) calc(var(--dh) * 0.09);
    background: linear-gradient(180deg, var(--flip-back-hi), var(--flip-back-lo));
    transform-origin: 50% 0%;
  }
  .bottom span { bottom: 0; }
  /* The darker band just below the hinge sells the depth. */
  .bottom::before {
    content: '';
    position: absolute;
    inset: 0 0 auto 0;
    height: 18%;
    background: linear-gradient(180deg, color-mix(in oklab, var(--flip-shade) 60%, transparent), transparent);
    z-index: 1;
    pointer-events: none;
  }

  .flap { z-index: 2; will-change: transform; }
  .flap::after {
    content: '';
    position: absolute;
    inset: 0;
    pointer-events: none;
  }
  /* Old top half folds down to the hinge: accelerates like a falling card. */
  .fold { animation: fold 300ms cubic-bezier(0.55, 0, 1, 0.45) both; }
  .fold::after { background: var(--flip-shade); animation: shade-in 300ms ease-in both; }
  /* New bottom half lands from the hinge and settles with an ease-out (no overshoot). */
  .unfold { animation: unfold 300ms var(--ease-out) 300ms both; }
  .unfold::after { background: var(--flip-shade); animation: shade-out 300ms var(--ease-out) 300ms both; }

  @keyframes fold {
    from { transform: rotateX(0deg); }
    to { transform: rotateX(-90deg); }
  }
  @keyframes unfold {
    from { transform: rotateX(90deg); }
    to { transform: rotateX(0deg); }
  }
  @keyframes shade-in { from { opacity: 0; } to { opacity: 1; } }
  @keyframes shade-out { from { opacity: 1; } to { opacity: 0; } }

  .hinge {
    position: absolute;
    left: 0;
    right: 0;
    top: 50%;
    height: max(1px, calc(var(--dh) * 0.012));
    transform: translateY(-50%);
    background: color-mix(in oklab, var(--flip-shade) 140%, transparent);
    z-index: 3;
  }
  .hinge::before,
  .hinge::after {
    /* Axle pins at the card edges. */
    content: '';
    position: absolute;
    top: 50%;
    width: calc(var(--dh) * 0.035);
    height: calc(var(--dh) * 0.09);
    transform: translateY(-50%);
    border-radius: 2px;
    background: linear-gradient(180deg, color-mix(in oklab, var(--flip-hi) 70%, var(--text)), var(--flip-back-lo));
  }
  .hinge::before { left: calc(var(--dh) * -0.012); }
  .hinge::after { right: calc(var(--dh) * -0.012); }

  .blank span { opacity: 0; }

  /* Reduced motion: crossfade (beats the global 1 ms override on purpose). */
  .fade-in { animation: shade-in 300ms ease-out both !important; }
  .fade-out { animation: shade-out 300ms ease-out both !important; }
</style>
