/** Deck WebSocket: connect with the device token, reconnect with backoff, detect revoked tokens. */
import { localWsUrl } from './desktop';
import { apiUrl, displayHost, getHost, toSecure, USB_HOST, wsUrl, type Secure } from './host';
import type { ClientMsg, ServerMsg } from './protocol';

export const TOKEN_KEY = 'tessel.token';
/** Name this device was paired under (shown in Settings). */
export const NAME_KEY = 'tessel.deviceName';
export const BACKOFF_MIN_MS = 500;
export const BACKOFF_MAX_MS = 5000;

/** Delay before reconnect attempt `n` (0-based): 0.5 s doubling to a 5 s cap. */
export function backoffMs(n: number): number {
  return Math.min(BACKOFF_MAX_MS, BACKOFF_MIN_MS * 2 ** Math.min(n, 16));
}

export type ConnStatus = 'connecting' | 'open' | 'reconnecting';

export interface DeckHandlers {
  onMessage(msg: ServerMsg): void;
  /** Binary frame (visualizer bands). */
  onBinary?(data: ArrayBuffer): void;
  onStatus(s: ConnStatus): void;
  /** The host rejected the token (HTTP 401): forget it and pair again. */
  onUnauthorized(): void;
}

export interface DeckSocket {
  /** `false` when the socket is not open and the message was dropped. */
  send(msg: ClientMsg): boolean;
  close(): void;
}

/**
 * Browsers hide the HTTP status of a failed WebSocket handshake, so after a handshake failure ask
 * `GET /api/whoami?token=` (204 valid, 401 unknown) whether the token was revoked.
 */
async function tokenRejected(token: string): Promise<boolean> {
  try {
    const r = await fetch(apiUrl(`/api/whoami?token=${encodeURIComponent(token)}`), { cache: 'no-store' });
    return r.status === 401;
  } catch {
    return false; // host unreachable: keep the token and retry
  }
}

export function connectDeck(token: string, h: DeckHandlers): DeckSocket {
  return connect(() => wsUrl(token), h, () => tokenRejected(token));
}

/** The PC editor's socket (loopback, no token: never "unauthorized"). */
export function connectPcEditor(h: Omit<DeckHandlers, 'onUnauthorized'>): DeckSocket {
  return connect(localWsUrl, { ...h, onUnauthorized: () => {} }, null);
}

function connect(url: () => string, h: DeckHandlers, rejected: (() => Promise<boolean>) | null): DeckSocket {
  let ws: WebSocket | null = null;
  let attempt = 0;
  let closed = false;
  /** Closed on purpose because the page is hidden; reopened as soon as it is visible. */
  let paused = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const intentional = new WeakSet<WebSocket>();

  function open(quiet = false) {
    if (closed) return;
    if (!quiet) h.onStatus(attempt === 0 ? 'connecting' : 'reconnecting');
    let opened = false;
    const sock = new WebSocket(url());
    sock.binaryType = 'arraybuffer';
    ws = sock;
    sock.onopen = () => { opened = true; attempt = 0; h.onStatus('open'); };
    sock.onmessage = (ev) => {
      if (typeof ev.data !== 'string') {
        if (ev.data instanceof ArrayBuffer) h.onBinary?.(ev.data);
        return;
      }
      let msg: ServerMsg;
      try { msg = JSON.parse(ev.data); } catch { return; }
      h.onMessage(msg);
    };
    sock.onclose = async () => {
      if (ws === sock) ws = null;
      if (closed || intentional.has(sock)) return; // no pill, no backoff for our own close
      h.onStatus('reconnecting');
      if (!opened && rejected && (await rejected())) {
        if (!closed) { closed = true; h.onUnauthorized(); }
        return;
      }
      if (closed || paused) return;
      timer = setTimeout(open, backoffMs(attempt++));
    };
  }

  // A hidden page (locked phone, other app) keeps its socket alive and answers pings, so the host
  // would still count it as a device that can show permission cards. Close it instead.
  const pause = () => {
    if (closed || paused) return;
    paused = true;
    clearTimeout(timer);
    if (ws) {
      intentional.add(ws);
      ws.close();
      ws = null;
    }
  };
  // Coming back: reconnect at once, no backoff.
  const resume = () => {
    if (closed) return;
    const wasPaused = paused;
    paused = false;
    if (!wasPaused && ws) return; // still connected or connecting
    clearTimeout(timer);
    attempt = 0;
    open(wasPaused);
  };
  const onVisibility = () => (document.visibilityState === 'hidden' ? pause() : resume());
  const onPageHide = () => pause();
  document.addEventListener('visibilitychange', onVisibility);
  window.addEventListener('pagehide', onPageHide);
  window.addEventListener('pageshow', onVisibility);
  if (document.visibilityState === 'hidden') paused = true;
  else open();

  return {
    send(msg) {
      if (ws?.readyState !== WebSocket.OPEN) return false;
      ws.send(JSON.stringify(msg));
      return true;
    },
    close() {
      closed = true;
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', onVisibility);
      window.removeEventListener('pagehide', onPageHide);
      window.removeEventListener('pageshow', onVisibility);
      ws?.close();
      ws = null;
    },
  };
}

/** An unreachable LAN address can hang for minutes before the connect fails; give up sooner. */
const PAIR_TIMEOUT_MS = 8000;

/** Pair with `code`. `secure`: the host's pin, id and TLS port from its answer (M2c hosts). */
export async function pair(code: string, name: string): Promise<{ token: string; secure: Secure | null } | { error: string }> {
  const base = getHost();
  let r: Response;
  try {
    r = await fetch(apiUrl('/api/pair'), {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ code, name }),
      ...(base ? { signal: AbortSignal.timeout(PAIR_TIMEOUT_MS) } : {}),
    });
  } catch {
    return {
      error: !base
        ? "Can't reach your PC. Is Tessel running?"
        : base === USB_HOST
          ? "Can't reach your PC over USB. Is the cable in and adb reverse running?"
          : `Can't reach ${displayHost(base)}. Same Wi-Fi? Is Tessel running?`,
    };
  }
  if (r.ok) {
    const j = await r.json();
    let secure: Secure | null = null;
    try {
      secure = toSecure(j.fp, j.id, j.tls_port);
    } catch {
      return { error: 'Your PC sent a damaged security key. Update Tessel on the PC and pair again.' };
    }
    return { token: j.token, secure };
  }
  if (r.status === 429) return { error: 'Too many tries. Wait a minute.' };
  if (r.status === 403) return { error: 'Wrong or expired code.' };
  return { error: `Pairing failed (${r.status}).` };
}

/** Tell the host to forget this device (revokes the token, closes its sockets). A 401 means it already has. */
export async function unpair(): Promise<void> {
  const token = localStorage.getItem(TOKEN_KEY);
  if (!token) return;
  const r = await fetch(apiUrl(`/api/unpair?token=${encodeURIComponent(token)}`), {
    method: 'POST',
    ...(getHost() ? { signal: AbortSignal.timeout(PAIR_TIMEOUT_MS) } : {}),
  });
  if (!r.ok && r.status !== 401) throw new Error(`Unpair failed (${r.status})`);
}
