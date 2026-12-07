<!-- One line of text that scrolls (pausing at the start) only when it doesn't fit. -->
<script lang="ts">
  const PX_PER_S = 32;
  const GAP_PX = 40;

  let { text, class: cls = '' }: { text: string; class?: string } = $props();

  let boxW = $state(0);
  let textW = $state(0);
  const overflow = $derived(textW > boxW + 1 && boxW > 0);
  const dist = $derived(textW + GAP_PX);
  /** The scroll is 80% of the cycle; the rest is a pause at the start. */
  const dur = $derived(dist / PX_PER_S / 0.8);
</script>

<div class="mq {cls}" class:overflow bind:clientWidth={boxW} title={text}>
  <div class="run" style:--dist="-{dist}px" style:--dur="{dur}s">
    <span bind:offsetWidth={textW}>{text}</span>
    {#if overflow}<span aria-hidden="true" style:padding-left="{GAP_PX}px">{text}</span>{/if}
  </div>
</div>

<style>
  .mq {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    line-height: 1.25;
  }
  .run { display: inline-flex; }
  .mq:not(.overflow) .run { display: block; overflow: hidden; text-overflow: ellipsis; }
  .overflow {
    mask-image: linear-gradient(90deg, transparent, #000 4%, #000 92%, transparent);
    -webkit-mask-image: linear-gradient(90deg, transparent, #000 4%, #000 92%, transparent);
  }
  .overflow .run { animation: scroll var(--dur) linear infinite; will-change: transform; }
  @keyframes scroll {
    0%, 20% { transform: translateX(0); }
    100% { transform: translateX(var(--dist)); }
  }
  @media (prefers-reduced-motion: reduce) {
    .overflow .run { animation: none; }
  }
</style>
