<!--
  Pair this device: 6-digit code from the PC tray. `#pair=<code>` in the URL submits on load.
  In the Tessel app the client is not served by the host, so this also picks the host: scan the
  pair QR, type the PC's address, USB (`adb reverse`) or Bluetooth (the link serves 127.0.0.1). App pairing is encrypted when it can be
  (M2c): with the QR's pin (or the pin already stored for this PC) it pairs through the pinned-TLS
  relay; a typed new address pairs over plain HTTP and then pins the key the PC answers with.
-->
<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Icon from '../components/Icon.svelte';
  import ScanOverlay from '../components/ScanOverlay.svelte';
  import {
    displayHost, getHost, getSecure, isApp, normalizeHost, parsePairUrl, setHost, setSecure, USB_HOST, type Secure,
  } from '../lib/host';
  import { startRelay, stopRelay } from '../lib/relay';
  import {
    BT_HOST, btDevices, btFailure, btPermission, btStart, btStop, describeBt, waitForLink, type BtDevice,
  } from '../lib/bluetooth';
  import { ui } from '../lib/icons';
  import type { ScanHandle } from '../lib/scan';
  import { NAME_KEY, pair } from '../lib/ws';

  let { onpaired, notice = null }: { onpaired: (token: string) => void; notice?: string | null } = $props();

  let code = $state('');
  let name = $state(defaultName());
  let busy = $state(false);
  let error = $state<string | null>(null);
  let shake = $state(0);
  let input: HTMLInputElement | undefined = $state();

  const app = isApp();
  let address = $state(displayHost(getHost()));
  let addressInput: HTMLInputElement | undefined = $state();
  let scanning = $state(false);
  let scan: ScanHandle | null = $state(null);
  const usb = $derived(normalizeHost(address) === USB_HOST);
  const BT_URL = normalizeHost(BT_HOST);
  const bt = $derived(normalizeHost(address) === BT_URL);
  let btBusy = $state(false);
  let btLine = $state<string | null>(null);
  let btList = $state<BtDevice[] | null>(null);
  /** The pin from the last scanned QR, for the address it came with. */
  let scanned: { host: string; secure: Secure } | null = null;

  function defaultName(): string {
    const ua = navigator.userAgent;
    const model = /Android [\d.]+; ([^;)]+)/.exec(ua)?.[1]?.replace(/ Build.*/, '').trim();
    if (model && model !== 'K') return model;
    if (/Android/.test(ua)) return /Mobile/.test(ua) ? 'Android phone' : 'Android tablet';
    if (/iPad|iPhone/.test(ua)) return /iPad/.test(ua) ? 'iPad' : 'iPhone';
    return 'Browser';
  }

  async function submit() {
    if (busy || code.length !== 6) return;
    const prevHost = getHost();
    if (app && !useAddress()) return;
    busy = true;
    error = null;
    const r = app ? await pairApp(prevHost, name.trim() || 'Device') : await pair(code, name.trim() || 'Device');
    busy = false;
    if ('token' in r) {
      localStorage.setItem(NAME_KEY, name.trim() || 'Device');
      onpaired(r.token);
    } else {
      error = r.error;
      shake++;
      code = '';
      await tick();
      input?.focus();
    }
  }

  /**
   * App: pair over the pinned-TLS relay when the pin is known (QR, or already stored for this
   * same PC); else over plain HTTP, then pin the key in the PC's answer. USB stays plain.
   */
  async function pairApp(prevHost: string, deviceName: string): Promise<{ token: string } | { error: string }> {
    const host = getHost();
    const secureFail = { error: "Couldn't start the secure connection. Try again." };
    // Paired another way: the Bluetooth link is not needed (it would only hold the tablet's ports).
    if (host !== BT_URL) void btStop();
    if (host === USB_HOST) {
      await stopRelay();
      setSecure(null);
      return pair(code, deviceName);
    }
    // A stored pin is kept even if the typed address changed (most likely the same PC on a new
    // address): re-pairing never downgrades to plain HTTP. A different PC: scan its QR (or
    // Switch PC, which forgets the pin).
    const stored = getSecure();
    const fromQr = scanned?.host === host;
    if (!fromQr && stored && !stored.fp) {
      return { error: 'The saved security key is damaged. Scan the QR code on your PC to pair again.' };
    }
    const known = fromQr ? scanned!.secure : stored;
    if (known) {
      // No source when re-pairing with the stored pin: it intentionally keeps its existing pinSource.
      setSecure(known, fromQr ? 'qr' : undefined); // requests now go only through the relay, never plain
      try {
        await startRelay(host, known);
      } catch {
        return secureFail;
      }
    } else {
      await stopRelay();
      setSecure(null);
    }
    const r = await pair(code, deviceName);
    if (!('token' in r)) {
      if (known && !fromQr && host !== prevHost && /^Can't reach/.test(r.error)) {
        return { error: `${r.error} To pair a different PC, scan its QR code.` };
      }
      return r;
    }
    if (known) {
      // Answered over TLS with the pinned key, so a different fp here means a confused host.
      if (r.secure && r.secure.fp !== known.fp) return { error: 'Security check failed: the PC key changed. Scan the QR again.' };
      setSecure({ ...known, id: known.id ?? r.secure?.id ?? null });
    } else if (r.secure) {
      setSecure(r.secure, 'pairing');
      try {
        await startRelay(host, r.secure);
      } catch {
        // Don't leave a device on the PC that this app no longer has a token for. Plain HTTP is
        // no new exposure here: this pairing already ran over it.
        setSecure(null);
        await fetch(`${host}/api/unpair?token=${encodeURIComponent(r.token)}`, { method: 'POST' }).catch(() => {});
        return secureFail;
      }
    }
    return r;
  }

  /** App: store the typed address as the host; on a bad one say so and focus it. */
  function useAddress(): boolean {
    const h = setHost(address);
    if (h) {
      address = displayHost(h);
      return true;
    }
    error = address.trim() ? "That doesn't look like an address. Try 192.168.1.5" : "Enter your PC's address first.";
    addressInput?.focus();
    return false;
  }

  /** Bluetooth: ask for the permission, then list the devices paired in Android settings. */
  async function useBluetooth() {
    if (busy || btBusy) return;
    error = null;
    btBusy = true;
    try {
      if (!(await btPermission())) {
        error = 'Tessel needs "Nearby devices" to use Bluetooth. Allow it in Android settings.';
        return;
      }
      const list = await btDevices();
      if (!list.length) {
        error = 'No paired devices. Pair this tablet with your PC in Android Bluetooth settings first.';
        return;
      }
      btList = list;
    } catch {
      error = "Couldn't open Bluetooth. Is it on?";
    } finally {
      btBusy = false;
    }
  }

  /** Start the link to the chosen PC; once it is up, pair through it like a typed address. */
  async function pickBt(d: BtDevice) {
    btList = null;
    btBusy = true;
    error = null;
    btLine = `Connecting to ${d.name}…`;
    try {
      await btStart(d);
      const s = await waitForLink();
      if (s.state !== 'up') {
        btLine = null;
        error = btFailure(s);
        return;
      }
      btLine = describeBt(s);
      address = displayHost(BT_URL!);
      if (code.length === 6) void submit();
      else input?.focus();
    } catch {
      btLine = null;
      error = "Couldn't start Bluetooth. Try again.";
    } finally {
      btBusy = false;
    }
  }

  function useUsb() {
    address = displayHost(USB_HOST);
    error = null;
    if (code.length === 6) void submit();
    else input?.focus();
  }

  /** App: scan the pair page's QR (`http://<ip>:7420/#pair=<code>`) and pair at once. */
  async function scanQr() {
    if (scanning || busy) return;
    scanning = true;
    error = null;
    let found: { host: string; code: string; secure?: Secure } | null = null;
    try {
      const bs = await import('@tauri-apps/plugin-barcode-scanner');
      let perm = await bs.checkPermissions();
      if (perm !== 'granted') perm = await bs.requestPermissions();
      if (perm !== 'granted') {
        error = 'Camera access is off. Allow it in Settings, or type the address and code.';
        return;
      }
      const { scanFlow } = await import('../lib/scan');
      scan = scanFlow({ scan: bs.scan, cancel: bs.cancel, qrFormat: bs.Format.QRCode });
      const r = await scan.result;
      if ('host' in r) found = r;
      else if ('invalid' in r) error = "That isn't a Tessel QR code. Scan the one in Tessel's tray window.";
    } catch {
      error = "Couldn't open the camera. Type the address and code instead.";
    } finally {
      scan = null;
      scanning = false;
    }
    if (!found) return;
    scanned = found.secure ? { host: found.host, secure: found.secure } : null;
    address = displayHost(found.host);
    code = found.code;
    void submit();
  }

  function onInput(e: Event) {
    const el = e.currentTarget as HTMLInputElement;
    code = el.value.replace(/\D/g, '').slice(0, 6);
    el.value = code;
    if (error && code.length > 0) error = null;
    if (code.length === 6) void submit();
  }

  /** `#pair=<code>` (QR link): take the code, clean the URL, submit. */
  function fromHash(): boolean {
    const m = /(?:^#|&)pair=(\d{6})\b/.exec(location.hash);
    if (!m) return false;
    history.replaceState(null, '', location.pathname + location.search);
    code = m[1];
    void submit();
    return true;
  }

  onMount(() => {
    if (app) {
      if (address) input?.focus();
      return;
    }
    if (!fromHash()) input?.focus();
    // A QR link opened in this tab while it already shows Pair only changes the hash.
    const onHash = () => void fromHash();
    window.addEventListener('hashchange', onHash);
    return () => window.removeEventListener('hashchange', onHash);
  });
</script>

{#snippet codeCells()}
  <label class="code" class:busy class:err={!!error}>
    <span class="sr">Pairing code</span>
    <input
      bind:this={input}
      value={code}
      oninput={onInput}
      inputmode="numeric"
      autocomplete="one-time-code"
      pattern="[0-9]*"
      maxlength="6"
      disabled={busy}
      aria-invalid={!!error}
    />
    {#key shake}
      <div class="cells" class:shake={shake > 0} aria-hidden="true">
        {#each Array(6) as _, i (i)}
          <div class="cell" class:filled={i < code.length} class:caret={i === code.length && !busy}>
            {code[i] ?? ''}
          </div>
        {/each}
      </div>
    {/key}
  </label>
{/snippet}

{#snippet statusLine()}
  <p class="status" role={error ? 'alert' : 'status'}>
    {#if busy}<span class="spin"></span>Pairing…{:else if error}<span class="e">{error}</span>{:else if notice}{notice}{:else}&nbsp;{/if}
  </p>
{/snippet}

{#snippet nameField()}
  <label class="name">
    <span>Device name</span>
    <input bind:value={name} maxlength="64" autocomplete="off" spellcheck="false" />
  </label>
{/snippet}

<main class="pair" class:scanning={!!scan}>
  <div class="tess" aria-hidden="true"></div>

  <div class="panel" class:app>
    <div class="brand">
      <svg class="mark" viewBox="0 0 32 32" aria-hidden="true">
        <rect x="2" y="2" width="12.5" height="12.5" rx="3.5" class="m1" />
        <rect x="17.5" y="2" width="12.5" height="12.5" rx="3.5" class="m2" />
        <rect x="2" y="17.5" width="12.5" height="12.5" rx="3.5" class="m2" />
        <rect x="17.5" y="17.5" width="12.5" height="12.5" rx="3.5" class="m3" />
      </svg>
      <span class="word">Tessel</span>
    </div>

    {#if app}
      <h1>Connect to your PC</h1>
      <p class="lede">Open Tessel from the system tray on your PC. Scan its QR code, or type its address and the 6-digit code.</p>

      <div class="ways">
        <button class="scan" onclick={scanQr} disabled={scanning || busy}>
          <span class="scan-ico"><Icon node={ui.ScanQrCode} size={44} stroke={1.75} /></span>
          <span class="scan-t">{scanning ? 'Opening camera…' : 'Scan QR code'}</span>
          <span class="scan-s">Point the camera at the code on your PC</span>
        </button>

        <div class="or" aria-hidden="true"><span>or</span></div>

        <div class="manual">
          <div class="field">
            <span class="lbl" id="addr-lbl">PC address</span>
            <div class="addr-row">
              <label class="addr">
                <Icon node={ui.Monitor} size={20} />
                <input
                  bind:this={addressInput}
                  bind:value={address}
                  aria-labelledby="addr-lbl"
                  placeholder="192.168.1.5"
                  inputmode="url"
                  autocomplete="off"
                  autocapitalize="off"
                  spellcheck="false"
                  disabled={busy}
                  onkeydown={(e) => { if (e.key === 'Enter') { if (code.length === 6) void submit(); else input?.focus(); } }}
                />
              </label>
              <button class="usb" class:on={usb} onclick={useUsb} disabled={busy} aria-pressed={usb}>
                <Icon node={ui.Usb} size={20} />USB
              </button>
              <button class="usb" class:on={bt} onclick={useBluetooth} disabled={busy || btBusy} aria-pressed={bt}>
                <Icon node={ui.Bluetooth} size={20} />{btBusy ? '…' : 'Bluetooth'}
              </button>
            </div>
            {#if btList}
              <div class="bt-list" role="listbox" aria-label="Paired devices">
                <p class="hint">Pick your PC. Not listed? Pair it in Android Bluetooth settings first.</p>
                {#each btList as d (d.address)}
                  <button class="bt-dev" role="option" aria-selected="false" onclick={() => pickBt(d)}>
                    <Icon node={ui.Monitor} size={18} /><span>{d.name}</span>
                  </button>
                {/each}
                <button class="bt-dev cancel" onclick={() => (btList = null)}>Cancel</button>
              </div>
            {:else if btLine}
              <p class="hint">{btLine.replace(/[.…]$/, '')}. Now type the code from your PC.</p>
            {:else if usb}
              <p class="hint">USB cable: run <code>adb reverse tcp:7420 tcp:7420</code> on your PC.</p>
            {/if}
          </div>

          <div class="field">
            <span class="lbl">Pairing code</span>
            {@render codeCells()}
          </div>
        </div>
      </div>

      {@render statusLine()}
      {@render nameField()}
    {:else}
      <h1>Pair with your PC</h1>
      <p class="lede">Open Tessel from the system tray on your PC and enter the 6-digit code, or scan its QR code.</p>

      {@render codeCells()}
      {@render statusLine()}
      {@render nameField()}
    {/if}
  </div>
</main>

{#if scan}<ScanOverlay oncancel={() => scan?.cancel()} />{/if}

<style>
  .pair {
    position: relative;
    flex: 1;
    min-height: 0;
    display: grid;
    place-items: center;
    overflow-y: auto;
  }
  /* Tessellated tiles fading out from the centre. */
  .tess {
    position: absolute;
    inset: 0;
    pointer-events: none;
    background-image:
      linear-gradient(rgb(255 255 255 / 0.035) 1px, transparent 1px),
      linear-gradient(90deg, rgb(255 255 255 / 0.035) 1px, transparent 1px);
    background-size: 56px 56px;
    background-position: center;
    -webkit-mask-image: radial-gradient(60% 55% at 50% 45%, black, transparent 75%);
    mask-image: radial-gradient(60% 55% at 50% 45%, black, transparent 75%);
  }
  .panel {
    position: relative;
    width: min(440px, 100%);
    padding: 28px 8px;
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    animation: rise 600ms var(--ease-out) backwards;
  }
  .brand { display: flex; align-items: center; gap: 10px; margin-bottom: 34px; }
  .mark { width: 30px; height: 30px; }
  .m1 { fill: var(--accent); filter: drop-shadow(0 0 8px var(--accent-glow)); }
  .m2 { fill: rgb(255 255 255 / 0.16); }
  .m3 { fill: rgb(255 255 255 / 0.32); }
  .word { font-size: 21px; font-weight: 800; letter-spacing: -0.035em; }

  h1 { margin: 0; font-size: clamp(26px, 7vw, 34px); font-weight: 800; letter-spacing: -0.035em; line-height: 1.1; }
  .lede { margin: 10px 0 30px; color: var(--muted); font-size: 14.5px; line-height: 1.5; max-width: 34ch; }

  .code { position: relative; display: block; cursor: text; }
  .code input {
    position: absolute;
    inset: 0;
    width: 100%;
    opacity: 0;
    font-size: 16px; /* no zoom on focus */
    caret-color: transparent;
    z-index: 1;
  }
  .cells { display: flex; gap: 10px; }
  .cell {
    width: clamp(42px, 12vw, 56px);
    height: clamp(54px, 15vw, 68px);
    display: grid;
    place-items: center;
    border-radius: 16px;
    font-size: clamp(24px, 7vw, 30px);
    font-weight: 800;
    font-variant-numeric: tabular-nums;
    background: var(--surface);
    border: 1px solid var(--line-2);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.05);
    transition: transform 200ms var(--ease-out);
  }
  .cell.filled {
    border-color: color-mix(in oklab, var(--accent) 60%, transparent);
    background: color-mix(in oklab, var(--accent) 12%, transparent);
    animation: pop 220ms var(--ease-out);
  }
  .cell.caret { position: relative; }
  .cell.caret::after {
    content: '';
    width: 2px;
    height: 40%;
    border-radius: 2px;
    background: var(--accent);
    animation: caret 1s steps(1) infinite;
  }
  .busy .cell.filled { animation: wave 900ms ease-in-out infinite; }
  .busy .cell:nth-child(2) { animation-delay: 80ms; }
  .busy .cell:nth-child(3) { animation-delay: 160ms; }
  .busy .cell:nth-child(4) { animation-delay: 240ms; }
  .busy .cell:nth-child(5) { animation-delay: 320ms; }
  .busy .cell:nth-child(6) { animation-delay: 400ms; }
  .err .cell { border-color: color-mix(in oklab, var(--danger) 55%, transparent); }
  .shake { animation: shake 420ms var(--ease-out); }

  .status { min-height: 22px; margin: 16px 0 26px; font-size: 13.5px; color: var(--muted); display: flex; align-items: center; gap: 8px; }
  .e { color: var(--danger); font-weight: 600; }
  .spin {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid rgb(255 255 255 / 0.15);
    border-top-color: var(--accent);
    animation: spin 700ms linear infinite;
  }

  .name { display: flex; flex-direction: column; gap: 7px; width: min(320px, 100%); text-align: left; }
  .name span { font-size: 11px; font-weight: 700; letter-spacing: 0.12em; text-transform: uppercase; color: var(--faint); }
  .name input {
    font: inherit;
    font-size: 16px;
    font-weight: 600;
    color: var(--text);
    padding: 12px 14px;
    border-radius: 13px;
    background: var(--surface);
    border: 1px solid var(--line);
    -webkit-user-select: text;
    user-select: text;
  }
  /* App mode: scan + manual side by side on a landscape tablet, stacked when narrow. */
  .panel.app { width: min(960px, 100%); }
  .ways {
    width: 100%;
    display: grid;
    grid-template-columns: 1fr;
    gap: 22px;
    align-items: stretch;
  }
  @media (min-width: 820px) {
    .ways { grid-template-columns: 1fr auto 1.15fr; gap: 28px; }
    .or { flex-direction: column; }
    .or::before, .or::after { width: 1px; height: auto; }
  }
  .scan {
    font: inherit;
    color: var(--text);
    min-height: 200px;
    padding: 28px 24px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    border-radius: 24px;
    background:
      radial-gradient(120% 90% at 50% 0%, color-mix(in oklab, var(--accent) 26%, transparent), transparent 70%),
      var(--surface);
    border: 1px solid color-mix(in oklab, var(--accent) 45%, transparent);
    box-shadow: inset 0 1px 0 rgb(255 255 255 / 0.06), 0 18px 50px -24px var(--accent-glow);
    cursor: pointer;
    transition: transform 160ms var(--ease-out), background-color 160ms var(--ease-out);
  }
  .scan:active:not(:disabled) { transform: scale(0.98); }
  .scan:disabled { opacity: 0.6; cursor: default; }
  .scan-ico {
    width: 84px;
    height: 84px;
    display: grid;
    place-items: center;
    border-radius: 22px;
    color: var(--accent-ink);
    background: var(--accent-soft);
    margin-bottom: 6px;
  }
  .scan-t { font-size: 21px; font-weight: 800; letter-spacing: -0.02em; }
  .scan-s { font-size: 13.5px; color: var(--muted); }

  .or { display: flex; align-items: center; gap: 12px; color: var(--faint); font-size: 12px; font-weight: 700; letter-spacing: 0.12em; text-transform: uppercase; }
  .or::before, .or::after { content: ''; flex: 1; height: 1px; background: var(--line-2); }

  /* The whole form column is centred: address row and pairing code share one centred axis. */
  .manual { display: flex; flex-direction: column; gap: 24px; justify-content: center; width: 100%; max-width: 34rem; margin-inline: auto; }
  .field { display: flex; flex-direction: column; gap: 10px; align-items: center; text-align: center; }
  .lbl { font-size: 11px; font-weight: 700; letter-spacing: 0.12em; text-transform: uppercase; color: var(--faint); }
  .addr-row { display: flex; gap: 10px; width: 100%; }
  .addr {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 14px;
    min-height: 56px;
    border-radius: 15px;
    color: var(--muted);
    background: var(--surface);
    border: 1px solid var(--line-2);
  }
  .addr:focus-within { border-color: color-mix(in oklab, var(--accent) 60%, transparent); }
  .addr input {
    flex: 1;
    min-width: 0;
    font: inherit;
    font-size: 17px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    color: var(--text);
    background: none;
    border: 0;
    outline: none;
    -webkit-user-select: text;
    user-select: text;
  }
  .addr input::placeholder { color: var(--faint); font-weight: 600; }
  .usb {
    font: inherit;
    font-size: 15px;
    font-weight: 700;
    color: var(--muted);
    min-height: 56px;
    padding: 0 18px;
    display: flex;
    align-items: center;
    gap: 8px;
    border-radius: 15px;
    background: var(--surface);
    border: 1px solid var(--line-2);
    cursor: pointer;
    transition: transform 160ms var(--ease-out), color 160ms var(--ease-out);
  }
  .usb:active:not(:disabled) { transform: scale(0.97); }
  .usb.on {
    color: var(--accent-ink);
    background: var(--accent-soft);
    border-color: color-mix(in oklab, var(--accent) 50%, transparent);
  }
  .bt-list { display: flex; flex-direction: column; gap: 8px; width: 100%; }
  .bt-dev {
    font: inherit;
    font-size: 16px;
    font-weight: 700;
    color: var(--text);
    min-height: 52px;
    padding: 0 16px;
    display: flex;
    align-items: center;
    gap: 10px;
    border-radius: 14px;
    background: var(--surface);
    border: 1px solid var(--line-2);
    cursor: pointer;
    text-align: left;
    transition: transform 160ms var(--ease-out);
  }
  .bt-dev span { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bt-dev:active { transform: scale(0.98); }
  .bt-dev.cancel { justify-content: center; color: var(--muted); font-weight: 600; }
  .hint { margin: 2px 0 0; text-align: center; font-size: 13px; color: var(--muted); line-height: 1.5; }
  .hint code {
    font-family: ui-monospace, 'Cascadia Mono', Consolas, monospace;
    font-size: 12.5px;
    padding: 2px 6px;
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--text);
    -webkit-user-select: text;
    user-select: text;
  }
  .app .lede { max-width: 56ch; }
  .app .status { justify-content: center; text-align: center; }

  .pair.scanning .panel,
  .pair.scanning .tess { visibility: hidden; }

  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }

  @keyframes rise { from { opacity: 0; transform: translateY(16px); } }
  @keyframes pop { from { transform: scale(0.86); } }
  @keyframes wave { 50% { transform: translateY(-5px); } }
  @keyframes caret { 50% { opacity: 0; } }
  @keyframes spin { to { transform: rotate(360deg); } }
  @keyframes shake {
    20% { transform: translateX(-9px); }
    40% { transform: translateX(8px); }
    60% { transform: translateX(-5px); }
    80% { transform: translateX(3px); }
  }
</style>
