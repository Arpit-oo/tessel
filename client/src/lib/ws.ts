/** Deck WebSocket: connect with the device token, reconnect with backoff, detect revoked tokens. */
import type { ClientMsg, ServerMsg } from './protocol';

export const TOKEN_KEY = 'tessel.token';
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
  send(msg: ClientMsg): void;
  close(): void;
}

function wsUrl(token: string): string {
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
  return `${proto}//${location.host}/ws?token=${encodeURIComponent(token)}`;
}

/**
 * Browsers hide the HTTP status of a failed WebSocket handshake, so after a handshake failure ask
 * `GET /api/whoami?token=` (204 valid, 401 unknown) whether the token was revoked.
 */
async function tokenRejected(token: string): Promise<boolean> {
  try {
    const r = await fetch(`/api/whoami?token=${encodeURIComponent(token)}`, { cache: 'no-store' });
    return r.status === 401;
  } catch {
    return false; // host unreachable: keep the token and retry
  }
}

export function connectDeck(token: string, h: DeckHandlers): DeckSocket {
  let ws: WebSocket | null = null;
  let attempt = 0;
  let closed = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  function open() {
    if (closed) return;
    h.onStatus(attempt === 0 ? 'connecting' : 'reconnecting');
    let opened = false;
    const sock = new WebSocket(wsUrl(token));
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
      if (closed) return;
      h.onStatus('reconnecting');
      if (!opened && (await tokenRejected(token))) {
        if (!closed) { closed = true; h.onUnauthorized(); }
        return;
      }
      if (closed) return;
      timer = setTimeout(open, backoffMs(attempt++));
    };
  }

  // Coming back from the background: retry at once instead of waiting out the backoff.
  const onVisible = () => {
    if (document.visibilityState === 'visible' && !ws && !closed) {
      clearTimeout(timer);
      attempt = 0;
      open();
    }
  };
  document.addEventListener('visibilitychange', onVisible);
  open();

  return {
    send(msg) {
      if (ws?.readyState === WebSocket.OPEN) ws.send(JSON.stringify(msg));
    },
    close() {
      closed = true;
      clearTimeout(timer);
      document.removeEventListener('visibilitychange', onVisible);
      ws?.close();
      ws = null;
    },
  };
}

export async function pair(code: string, name: string): Promise<{ token: string } | { error: string }> {
  let r: Response;
  try {
    r = await fetch('/api/pair', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ code, name }),
    });
  } catch {
    return { error: "Can't reach your PC. Is Tessel running?" };
  }
  if (r.ok) return { token: (await r.json()).token };
  if (r.status === 429) return { error: 'Too many tries. Wait a minute.' };
  if (r.status === 403) return { error: 'Wrong or expired code.' };
  return { error: `Pairing failed (${r.status}).` };
}
