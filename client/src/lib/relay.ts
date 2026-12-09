/**
 * The app's pinned-TLS relay (M2c). The Tauri side runs a local HTTP/WebSocket relay on
 * `127.0.0.1` that connects to the PC over TLS and accepts only the pinned key; when the PC's
 * address stops answering it finds the PC again by mDNS (same instance id, same key) and says so
 * with a `relay-moved` event. The rest of the client only sees a different base URL (see
 * `baseUrl` in host.ts). Every call is a no-op in the browser.
 */
import { DEFAULT_PORT, getHost, getSecure, isApp, normalizeHost, setRelayBase, TLS_PORT_KEY, usesTls, HOST_KEY, type Secure } from './host';
import { TOKEN_KEY } from './ws';

type Core = typeof import('@tauri-apps/api/core');
let core: Promise<Core> | null = null;

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  core ??= import('@tauri-apps/api/core');
  return (await core).invoke<T>(cmd, args);
}

/** `http://192.168.1.5:7420` → `192.168.1.5` (IPv6 without brackets). */
export function hostName(host: string): string {
  return new URL(host).hostname.replace(/^\[(.*)\]$/, '$1');
}

/** Start (or re-point) the relay to `host`'s TLS port with `secure`'s pin. Resolves to its base
 * URL, which requests now use. Throws if it can't run (then nothing is sent, not even plain). */
export async function startRelay(host: string, secure: Secure): Promise<string> {
  setRelayBase(null);
  const r = await invoke<{ base: string }>('relay_start', {
    host: hostName(host),
    port: secure.tlsPort,
    fp: secure.fp,
    id: secure.id,
  });
  setRelayBase(r.base);
  return r.base;
}

export async function stopRelay(): Promise<void> {
  setRelayBase(null);
  if (!isApp()) return;
  try {
    await invoke('relay_stop');
  } catch (e) {
    console.warn('relay: stop failed', e);
  }
}

/** At start-up: run the relay if this pairing uses TLS. `true` when requests can go out. */
export async function ensureRelay(): Promise<boolean> {
  if (!usesTls()) return true;
  const s = getSecure();
  if (!s) return true;
  try {
    await startRelay(getHost(), s);
    return true;
  } catch (e) {
    console.warn('relay: start failed', e);
    return false;
  }
}

export const RELAY_FAIL_NOTICE =
  "Couldn't start the secure connection. Pair again; if it keeps failing, scan the QR code on your PC.";

/**
 * The relay would not start for a paired app. The token goes (so the Pair screen opens and can
 * show the notice instead of an endless "Connecting…"); the PC address and pin stay, so Pair can
 * retry, or tell the user to scan the QR if the stored key is damaged. Returns the notice.
 */
export function relayStartFailed(): string {
  localStorage.removeItem(TOKEN_KEY);
  return RELAY_FAIL_NOTICE;
}

export interface Moved {
  host: string;
  port: number;
}

/** The new stored host after a move: same plain port as before (Settings shows it; the notify
 * service and the next app start use it), new address. */
export function movedHost(stored: string, m: Moved): string | null {
  let port = DEFAULT_PORT;
  try {
    port = Number(new URL(stored).port) || DEFAULT_PORT;
  } catch {
    /* keep the default */
  }
  const name = m.host.includes(':') ? `[${m.host}]` : m.host;
  return normalizeHost(`http://${name}:${port}`);
}

/** Keep the stored address in step with the relay's mDNS re-find; `then` runs after each move
 * (re-point the notify service). Returns an unsubscribe. */
export function onRelayMoved(then: () => void): () => void {
  if (!isApp()) return () => {};
  let off: (() => void) | null = null;
  let gone = false;
  void import('@tauri-apps/api/event')
    .then(({ listen }) =>
      listen<Moved>('relay-moved', (ev) => {
        const h = movedHost(getHost(), ev.payload);
        if (h) localStorage.setItem(HOST_KEY, h);
        localStorage.setItem(TLS_PORT_KEY, String(ev.payload.port));
        then();
      }),
    )
    .then((u) => {
      if (gone) u();
      else off = u;
    })
    .catch((e) => console.warn('relay: no move events', e));
  return () => {
    gone = true;
    off?.();
  };
}
