<!-- Settings sheet: this device, the connected PC (and, in the app, whether the link is encrypted),
  haptics, Switch PC (app), Unpair, version. -->
<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import Sheet from '../components/Sheet.svelte';
  import { displayHost, getHost, getPinSource, isApp, USB_HOST, usesTls } from '../lib/host';
  import { ui } from '../lib/icons';
  import { btStatus, btStop, describeBt, type BtStatus } from '../lib/bluetooth';
  import { NAME_KEY, unpair } from '../lib/ws';

  let { open, onclose, onswitch, onunpaired }: {
    open: boolean;
    onclose: () => void;
    /** App only: token and host were cleared; show the connect screen. */
    onswitch: () => void;
    /** The host forgot this device. */
    onunpaired: () => void;
  } = $props();

  const app = isApp();
  const deviceName = localStorage.getItem(NAME_KEY) || 'This device';
  // Re-read on open: the relay may have found the PC at a new address since (mDNS).
  const pc = $derived(open && getHost() ? displayHost(getHost()) : location.host);
  /** App: `tls` pinned and encrypted; `plain` paired before encryption existed; `usb` cable. */
  const link = $derived(!app || !open ? null : usesTls() ? 'tls' : getHost() === USB_HOST ? 'usb' : 'plain');
  /** The pin came from the QR (verified on the PC screen), not from a typed-address pairing. */
  const pinFromQr = $derived(link === 'tls' && getPinSource() === 'qr');

  /** App: the Bluetooth link, re-read each time the sheet opens. */
  let bt = $state<BtStatus | null>(null);
  $effect(() => {
    if (!app || !open) return;
    let live = true;
    const read = () => btStatus().then((s) => { if (live) bt = s.state === 'off' ? null : s; });
    void read();
    const t = setInterval(read, 2000);
    return () => { live = false; clearInterval(t); };
  });
  async function btOff() {
    await btStop();
    bt = null;
  }

  let haptics = $state(localStorage.getItem('tessel.haptics') !== 'off');
  let confirming = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  function setHaptics(on: boolean) {
    haptics = on;
    if (on) localStorage.removeItem('tessel.haptics');
    else localStorage.setItem('tessel.haptics', 'off');
  }

  async function doUnpair() {
    busy = true;
    error = null;
    try {
      await unpair();
      onunpaired();
    } catch {
      error = "Couldn't reach your PC to unpair. Check the connection and try again.";
    } finally {
      busy = false;
    }
  }

  // Leaving the sheet cancels a half-finished unpair.
  $effect(() => { if (!open) { confirming = false; error = null; } });
</script>

<Sheet {open} title="Settings" size="form" {onclose}>
  <div class="rows">
    <div class="row">
      <div><span class="k">Device name</span><span class="v">{deviceName}</span></div>
    </div>
    <div class="row">
      <div><span class="k">Connected PC</span><span class="v">{pc}</span></div>
    </div>
    {#if link === 'tls'}
      <div class="row">
        {#if pinFromQr}
          <div><span class="k">Connection</span><span class="v">Encrypted</span><span class="s">Only your PC's key is trusted</span></div>
        {:else}
          <div>
            <span class="k">Connection</span><span class="v">Encrypted (key learned on first connect)</span>
            <span class="s">To verify it, tap Switch PC and scan the QR code on your PC.</span>
          </div>
        {/if}
        <span class="lock" aria-hidden="true"><Icon node={ui.Lock} size={22} /></span>
      </div>
    {:else if link === 'plain'}
      <div class="row hint">
        <div>
          <span class="k">Connection</span><span class="v">Not encrypted</span>
          <span class="s">Re-pair for encryption: tap Switch PC, then scan the QR code on your PC.</span>
        </div>
      </div>
    {/if}
    {#if bt}
      <div class="row">
        <div>
          <span class="k">Bluetooth</span><span class="v">{describeBt(bt)}</span>
          <span class="s">Works with the app closed. A USB cable also works with this pairing.</span>
        </div>
        <button class="btn small" onclick={btOff}>Turn off</button>
      </div>
    {/if}
    <div class="row">
      <div><span class="k">Haptics</span><span class="s">Vibrate on presses and alerts</span></div>
      <button class="switch" role="switch" aria-checked={haptics} aria-label="Haptics" onclick={() => setHaptics(!haptics)}>
        <span class="knob"></span>
      </button>
    </div>
  </div>

  <div class="actions">
    {#if app}
      <button class="btn" onclick={onswitch}><Icon node={ui.ArrowLeftRight} size={22} />Switch PC</button>
    {/if}
    {#if !confirming}
      <button class="btn danger" onclick={() => (confirming = true)}><Icon node={ui.LogOut} size={22} />Unpair this device</button>
    {/if}
  </div>

  {#if confirming}
    <div class="confirm" role="alertdialog" aria-label="Confirm unpair">
      <p>Unpair this device? Your PC will forget it. Your layouts and settings stay. You will need a new code to connect again.</p>
      {#if error}<p class="err" role="alert">{error}</p>{/if}
      <div class="confirm-row">
        <button class="btn" onclick={() => (confirming = false)} disabled={busy}>Keep paired</button>
        <button class="btn danger solid" onclick={doUnpair} disabled={busy}>{busy ? 'Unpairing…' : 'Unpair'}</button>
      </div>
    </div>
  {/if}

  <p class="ver">Tessel {__APP_VERSION__}</p>
</Sheet>

<style>
  .rows { display: flex; flex-direction: column; border-radius: 20px; background: var(--surface); border: 1px solid var(--line); }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 20px 24px; min-height: 72px; }
  .row + .row { border-top: 1px solid var(--line); }
  .row > div { display: flex; flex-direction: column; gap: 4px; min-width: 0; }
  .k { font-size: 11px; font-weight: 700; letter-spacing: 0.12em; text-transform: uppercase; color: var(--faint); }
  .v { font-size: 18px; font-weight: 700; overflow-wrap: anywhere; }
  .s { font-size: 14px; color: var(--muted); }
  .lock { flex: none; color: var(--accent); }
  .hint .v { color: var(--warn, #ffb547); }

  .switch {
    flex: none;
    width: 64px;
    height: 36px;
    padding: 4px;
    border-radius: 99px;
    background: var(--surface-2);
    border: 1px solid var(--line-2);
    transition: background-color 200ms var(--ease-out);
  }
  .knob { display: block; width: 26px; height: 26px; border-radius: 50%; background: var(--text); transition: transform 200ms var(--ease-out); }
  .switch[aria-checked='true'] { background: var(--accent); border-color: transparent; }
  .switch[aria-checked='true'] .knob { transform: translateX(28px); background: var(--on-accent); }

  .actions { display: flex; flex-wrap: wrap; gap: 16px; }
  .btn {
    min-height: 56px;
    padding: 0 24px;
    display: flex;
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
  .btn:disabled { opacity: 0.6; cursor: default; }
  .btn.small { flex: 0 0 auto; min-height: 44px; padding: 0 16px; font-size: 14px; }
  .btn.danger { color: var(--danger); border-color: color-mix(in oklab, var(--danger) 40%, transparent); }
  .btn.solid { background: var(--danger); color: #fff; border-color: transparent; }

  .confirm {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 24px;
    border-radius: 20px;
    background: color-mix(in oklab, var(--danger) 8%, transparent);
    border: 1px solid color-mix(in oklab, var(--danger) 30%, transparent);
    animation: rise 260ms var(--ease-out) backwards;
  }
  .confirm p { margin: 0; font-size: 15px; line-height: 1.5; }
  .err { color: var(--danger); font-weight: 600; }
  .confirm-row { display: flex; flex-wrap: wrap; gap: 16px; }
  .ver { margin: 0; font-size: 13px; color: var(--faint); text-align: center; }
  @keyframes rise { from { opacity: 0; transform: translateY(8px); } }
</style>
