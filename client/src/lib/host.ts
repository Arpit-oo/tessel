import { TOKEN_KEY } from './ws';

/**
 * Where the host lives. In the browser the client is served by the host itself, so every URL is
 * relative. In the Tessel app (Tauri) the client is loaded from `http://tauri.localhost` and talks
 * to the host by absolute URL, stored in `localStorage['tessel.host']` at pairing.
 */
export const HOST_KEY = 'tessel.host';
export const DEFAULT_PORT = 7420;
/** USB mode: `adb reverse tcp:7420 tcp:7420` forwards the tablet's localhost to the PC. */
export const USB_HOST = `http://localhost:${DEFAULT_PORT}`;

/**
 * The PC settings window: the client served by the host's loopback listener at `/settings`. It
 * has no token; the loopback listener only lets local pages in, so its URLs carry none.
 */
export function isPcEditor(): boolean {
  return typeof location !== 'undefined' && /^\/settings(\/|$)/.test(location.pathname ?? '');
}

/** Running inside the Tauri app's webview. */
export function isApp(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

/**
 * `192.168.1.5`, `192.168.1.5:7420/`, `http://pc.local/#pair=…` → `http://192.168.1.5:7420`
 * (scheme defaults to http, port to 7420; path, query and hash dropped). `null` if not a host.
 */
export function normalizeHost(input: string): string | null {
  let s = input.trim();
  if (!s) return null;
  if (!/^[a-z][a-z\d+.-]*:\/\//i.test(s)) {
    if (/^[a-z][a-z\d+.-]*:(?!\d)/i.test(s)) return null; // `javascript:x`, `mailto:x`
    s = `http://${s}`;
  }
  let url: URL;
  try {
    url = new URL(s);
  } catch {
    return null;
  }
  if ((url.protocol !== 'http:' && url.protocol !== 'https:') || !url.hostname) return null;
  const authority = s.slice(s.indexOf('//') + 2).split(/[/?#]/)[0];
  if (!/:\d+$/.test(authority)) url.port = String(DEFAULT_PORT);
  return url.origin;
}

/** Host for display in a form: no `http://`. */
export function displayHost(host: string): string {
  return host.replace(/^http:\/\//, '');
}

/** The host base URL: `''` in the browser (relative) or when the app has none yet. */
export function getHost(): string {
  if (!isApp()) return '';
  const raw = localStorage.getItem(HOST_KEY);
  return (raw && normalizeHost(raw)) || '';
}

/** Store a host (app mode). Returns the normalized value, or `null` (nothing stored) if invalid. */
export function setHost(input: string): string | null {
  const h = normalizeHost(input);
  if (h) localStorage.setItem(HOST_KEY, h);
  return h;
}

export function clearHost(): void {
  localStorage.removeItem(HOST_KEY);
}

/** `/api/pair` → `http://<host>/api/pair` in the app, unchanged in the browser. */
export function apiUrl(path: string): string {
  return getHost() + path;
}

/** Deck WebSocket URL for `token`. */
export function wsUrl(token: string): string {
  const q = `/ws?token=${encodeURIComponent(token)}`;
  const base = getHost();
  if (base) return base.replace(/^http/, 'ws') + q;
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
  return `${proto}//${location.host}${q}`;
}

/** The pair QR's content (`http://<ip>:7420/#pair=123456`) → host + code, or `null`. */
export function parsePairUrl(text: string): { host: string; code: string } | null {
  const s = text.trim();
  const code = /(?:#|&)pair=(\d{6})(?!\d)/.exec(s)?.[1];
  if (!code) return null;
  const host = normalizeHost(s);
  return host ? { host, code } : null;
}

/** URL of an uploaded image (`<sha256>.<ext>` as stored in the config), with this device's token. */
export function mediaUrl(file: string): string {
  if (isPcEditor()) return `/media/${encodeURIComponent(file)}`;
  const token = localStorage.getItem(TOKEN_KEY) ?? '';
  return apiUrl(`/media/${encodeURIComponent(file)}?token=${encodeURIComponent(token)}`);
}

/** Upload an image (JPEG/PNG/WebP, up to 15 MB) and resolve to the stored file name for the config. */
export async function uploadMedia(blob: Blob): Promise<string> {
  const url = isPcEditor()
    ? '/api/media'
    : apiUrl(`/api/media?token=${encodeURIComponent(localStorage.getItem(TOKEN_KEY) ?? '')}`);
  const r = await fetch(url, {
    method: 'POST',
    headers: { 'content-type': blob.type || 'application/octet-stream' },
    body: blob,
  });
  if (r.status === 413) throw new Error('Image is over 15 MB.');
  if (r.status === 415) throw new Error('Only JPEG, PNG or WebP images.');
  if (r.status === 401) throw new Error('This device is not paired.');
  if (!r.ok) throw new Error(`Upload failed (${r.status}).`);
  return (await r.json()).file as string;
}
