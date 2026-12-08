<!-- Camera viewfinder over the transparent page: dimmed surround, cut-out, corner brackets, Cancel. -->
<script lang="ts">
  import Icon from './Icon.svelte';
  import { ui } from '../lib/icons';

  let { oncancel }: { oncancel: () => void } = $props();
</script>

<div class="scan-overlay" role="dialog" aria-modal="true" aria-label="Scan QR code">
  <p class="hint">Point at the QR code in Tessel's tray window</p>
  <div class="finder" aria-hidden="true">
    <i class="c tl"></i><i class="c tr"></i><i class="c bl"></i><i class="c br"></i>
  </div>
  <button class="cancel" onclick={oncancel}><Icon node={ui.X} size={22} />Cancel</button>
</div>

<style>
  .scan-overlay {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 32px;
    padding: calc(var(--safe-t) + 24px) 24px calc(var(--safe-b) + 24px);
    animation: fade 240ms var(--ease-out) backwards;
  }
  /* The cut-out: its huge shadow is the dimmed surround. */
  .finder {
    position: relative;
    width: 64vmin;
    height: 64vmin;
    border-radius: 28px;
    box-shadow: 0 0 0 200vmax rgb(0 0 0 / 0.62);
    animation: frame 520ms var(--ease-out) backwards;
  }
  .c {
    position: absolute;
    width: 14vmin;
    height: 14vmin;
    max-width: 72px;
    max-height: 72px;
    border: 0 solid var(--accent-ink);
    animation: breathe 2.4s var(--ease-out) infinite;
  }
  .tl { top: -3px; left: -3px; border-top-width: 5px; border-left-width: 5px; border-top-left-radius: 28px; }
  .tr { top: -3px; right: -3px; border-top-width: 5px; border-right-width: 5px; border-top-right-radius: 28px; }
  .bl { bottom: -3px; left: -3px; border-bottom-width: 5px; border-left-width: 5px; border-bottom-left-radius: 28px; }
  .br { bottom: -3px; right: -3px; border-bottom-width: 5px; border-right-width: 5px; border-bottom-right-radius: 28px; }
  .hint {
    position: relative;
    margin: 0;
    max-width: 30ch;
    text-align: center;
    font-size: 17px;
    font-weight: 700;
    line-height: 1.4;
    text-shadow: 0 1px 12px rgb(0 0 0 / 0.7);
  }
  .cancel {
    position: relative;
    min-width: 220px;
    min-height: 60px;
    padding: 0 32px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    border-radius: 18px;
    font-size: 18px;
    font-weight: 800;
    background: rgb(20 20 26 / 0.85);
    border: 1px solid var(--line-2);
    transition: transform 160ms var(--ease-out);
  }
  .cancel:active { transform: scale(0.97); }
  @keyframes fade { from { opacity: 0; } }
  @keyframes frame { from { transform: scale(1.08); opacity: 0; } }
  @keyframes breathe { 0%, 100% { opacity: 1; transform: scale(1); } 50% { opacity: 0.55; transform: scale(0.95); } }
</style>
