<!-- Hold-to-confirm ring: fills over `ms` while `active`; snaps back when released. -->
<script lang="ts">
  let { active = false, ms = 800, size = 56, stroke = 3 }: {
    active?: boolean;
    ms?: number;
    size?: number | string;
    stroke?: number;
  } = $props();
</script>

<svg class="ring" class:active width={size} height={size} viewBox="0 0 40 40" style:--ms="{ms}ms" aria-hidden="true">
  <circle class="track" cx="20" cy="20" r="17" stroke-width={stroke} />
  <circle class="fill" cx="20" cy="20" r="17" stroke-width={stroke} pathLength="100" />
</svg>

<style>
  .ring { display: block; transform: rotate(-90deg); overflow: visible; }
  circle { fill: none; }
  .track { stroke: rgb(255 255 255 / 0.1); }
  .fill {
    stroke: var(--accent);
    stroke-linecap: round;
    stroke-dasharray: 100;
    stroke-dashoffset: 100;
    opacity: 0;
    filter: drop-shadow(0 0 4px var(--accent-glow));
    transition: stroke-dashoffset 180ms var(--ease-out), opacity 180ms;
  }
  .active .fill {
    opacity: 1;
    /* !important beats the reduced-motion override: the ring is the only hold feedback. */
    animation: fill var(--ms) linear forwards !important;
  }
  @keyframes fill {
    from { stroke-dashoffset: 100; }
    to { stroke-dashoffset: 0; }
  }
</style>
