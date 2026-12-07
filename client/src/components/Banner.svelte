<script lang="ts">
  import { ui } from '../lib/icons';
  import Icon from './Icon.svelte';

  let { level, text, ondismiss }: { level: string; text: string; ondismiss?: () => void } = $props();
  const icon = $derived(level === 'error' ? ui.CircleAlert : level === 'warn' || level === 'warning' ? ui.TriangleAlert : ui.Info);
  const tone = $derived(level === 'error' ? 'error' : level === 'warn' || level === 'warning' ? 'warn' : 'info');
</script>

<div class="banner {tone}" role={tone === 'error' ? 'alert' : 'status'}>
  <span class="ico"><Icon node={icon} size={18} /></span>
  <span class="text">{text}</span>
  {#if ondismiss}
    <button class="x" aria-label="Dismiss" onclick={ondismiss}><Icon node={ui.X} size={16} /></button>
  {/if}
</div>

<style>
  .banner {
    --tone: var(--info);
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 10px 12px 10px 12px;
    border-radius: 14px;
    background: color-mix(in oklab, var(--tone) 12%, rgb(12 12 16 / 0.92));
    border: 1px solid color-mix(in oklab, var(--tone) 35%, transparent);
    box-shadow: 0 10px 30px rgb(0 0 0 / 0.45);
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
    font-size: 13.5px;
    line-height: 1.4;
    pointer-events: auto;
    animation: in 260ms var(--ease-out) both;
  }
  .error { --tone: var(--danger); }
  .warn { --tone: var(--warn); }
  .ico { color: var(--tone); padding-top: 1px; }
  .text { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .x { color: var(--muted); padding: 2px; border-radius: 8px; margin: -2px -2px -2px 0; }
  @keyframes in {
    from { opacity: 0; transform: translateY(8px) scale(0.98); }
  }
</style>
