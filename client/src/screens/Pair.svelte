<!-- Pair this device: 6-digit code from the PC tray. `#pair=<code>` in the URL submits on load. -->
<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { pair } from '../lib/ws';

  let { onpaired, notice = null }: { onpaired: (token: string) => void; notice?: string | null } = $props();

  let code = $state('');
  let name = $state(defaultName());
  let busy = $state(false);
  let error = $state<string | null>(null);
  let shake = $state(0);
  let input: HTMLInputElement | undefined = $state();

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
    busy = true;
    error = null;
    const r = await pair(code, name.trim() || 'Device');
    busy = false;
    if ('token' in r) {
      onpaired(r.token);
    } else {
      error = r.error;
      shake++;
      code = '';
      await tick();
      input?.focus();
    }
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
    if (!fromHash()) input?.focus();
    // A QR link opened in this tab while it already shows Pair only changes the hash.
    const onHash = () => void fromHash();
    window.addEventListener('hashchange', onHash);
    return () => window.removeEventListener('hashchange', onHash);
  });
</script>

<main class="pair">
  <div class="tess" aria-hidden="true"></div>

  <div class="panel">
    <div class="brand">
      <svg class="mark" viewBox="0 0 32 32" aria-hidden="true">
        <rect x="2" y="2" width="12.5" height="12.5" rx="3.5" class="m1" />
        <rect x="17.5" y="2" width="12.5" height="12.5" rx="3.5" class="m2" />
        <rect x="2" y="17.5" width="12.5" height="12.5" rx="3.5" class="m2" />
        <rect x="17.5" y="17.5" width="12.5" height="12.5" rx="3.5" class="m3" />
      </svg>
      <span class="word">Tessel</span>
    </div>

    <h1>Pair with your PC</h1>
    <p class="lede">Open Tessel from the system tray on your PC and enter the 6-digit code, or scan its QR code.</p>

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

    <p class="status" role={error ? 'alert' : 'status'}>
      {#if busy}<span class="spin"></span>Pairing…{:else if error}<span class="e">{error}</span>{:else if notice}{notice}{:else}&nbsp;{/if}
    </p>

    <label class="name">
      <span>Device name</span>
      <input bind:value={name} maxlength="64" autocomplete="off" spellcheck="false" />
    </label>
  </div>
</main>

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
