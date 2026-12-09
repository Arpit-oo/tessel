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
 * M2c, app only: the PC's TLS key fingerprint (pinned), instance id and TLS port, from the pair
 * QR (or the pair answer). While they are stored, every request goes through the app's local
 * relay (`127.0.0.1`), which talks TLS to the PC and accepts only that key. Never plain HTTP.
 */
export const FP_KEY = 'tessel.fp';
export const HOST_ID_KEY = 'tessel.hostId';
export const TLS_PORT_KEY = 'tessel.tlsPort';
export const DEFAULT_TLS_PORT = 7443;
/** How the pin was learned: `qr` (shown on the PC's screen, verified) or `pairing` (from the PC's
 * answer to a typed-address pairing over plain HTTP: trusted on first connect). */
export const PIN_SOURCE_KEY = 'tessel.pinSource';
export type PinSource = 'qr' | 'pairing';

export interface Secure {
  /** base64url SHA-256 of the PC certificate's public key (43 chars). */
  fp: string;
  /** The PC's instance id (mDNS re-find); `null` for none. */
  id: string | null;
  tlsPort: number;
}

/**
 * Where requests go while a pin is stored but the relay is not up yet: a loopback port nothing
 * can listen on without root, so they fail at once instead of leaving over plain HTTP.
 */
export const NO_ROUTE = 'http://127.0.0.1:9';

const FP_RE = /^[A-Za-z0-9_-]{43}$/;
const ID_RE = /^[A-Za-z0-9_-]{8,64}$/;

export function isValidFp(fp: unknown): fp is string {
  return typeof fp === 'string' && FP_RE.test(fp);
}

function validPort(n: unknown): number | null {
  const p = typeof n === 'number' ? n : typeof n === 'string' && /^\d{1,5}$/.test(n) ? Number(n) : NaN;
  return Number.isInteger(p) && p > 0 && p < 65536 ? p : null;
}

/** `{fp, id, tls_port}` (pair answer) or QR params → [`Secure`], or `null` if `fp` is missing.
 * Throws if `fp` is present but malformed: a damaged pin must not silently mean "no TLS". */
export function toSecure(fp: unknown, id: unknown, tlsPort: unknown): Secure | null {
  if (fp == null || fp === '') return null;
  if (!isValidFp(fp)) throw new Error('bad fingerprint');
  const port = tlsPort == null || tlsPort === '' ? DEFAULT_TLS_PORT : validPort(tlsPort);
  if (port == null) throw new Error('bad TLS port');
  return { fp, id: typeof id === 'string' && ID_RE.test(id) ? id : null, tlsPort: port };
}

/** The stored pin (app). */
export function getSecure(): Secure | null {
  if (!isApp()) return null;
  try {
    return toSecure(localStorage.getItem(FP_KEY), localStorage.getItem(HOST_ID_KEY), localStorage.getItem(TLS_PORT_KEY));
  } catch {
    // A damaged stored pin still means "this pairing is TLS": keep requests off plain HTTP.
    return { fp: '', id: null, tlsPort: DEFAULT_TLS_PORT };
  }
}

export function setSecure(s: Secure | null, source?: PinSource): void {
  if (!s) {
    localStorage.removeItem(FP_KEY);
    localStorage.removeItem(HOST_ID_KEY);
    localStorage.removeItem(TLS_PORT_KEY);
    localStorage.removeItem(PIN_SOURCE_KEY);
    return;
  }
  if (source) localStorage.setItem(PIN_SOURCE_KEY, source);
  localStorage.setItem(FP_KEY, s.fp);
  if (s.id) localStorage.setItem(HOST_ID_KEY, s.id);
  else localStorage.removeItem(HOST_ID_KEY);
  localStorage.setItem(TLS_PORT_KEY, String(s.tlsPort));
}

/** How the stored pin was learned; unknown (older builds) reads as `pairing`, the weaker claim. */
export function getPinSource(): PinSource {
  return localStorage.getItem(PIN_SOURCE_KEY) === 'qr' ? 'qr' : 'pairing';
}

/** This app pairing talks TLS (a pin is stored and the host is not USB). */
export function usesTls(): boolean {
  return isApp() && getSecure() !== null && getHost() !== USB_HOST;
}

let relayBase: string | null = null;

/** The local relay's base URL (`http://127.0.0.1:<port>`), set once it runs; `null` = none. */
export function setRelayBase(base: string | null): void {
  relayBase = base;
}

export function getRelayBase(): string | null {
  return relayBase;
}

/**
 * Base URL for requests: browser `''` (relative); app with a pin → the relay (or [`NO_ROUTE`]
 * until it runs); app without one (paired before M2c, or USB) → the stored host.
 */
export function selectBase(o: { app: boolean; tls: boolean; relay: string | null; host: string }): string {
  if (!o.app) return '';
  if (o.tls) return o.relay ?? NO_ROUTE;
  return o.host;
}

export function baseUrl(): string {
  const app = isApp();
  return selectBase({ app, tls: app && usesTls(), relay: relayBase, host: getHost() });
}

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

/** Forget the host and its pin. */
export function clearHost(): void {
  localStorage.removeItem(HOST_KEY);
  setSecure(null);
}

/** `/api/pair` → `http://<host or relay>/api/pair` in the app, unchanged in the browser. */
export function apiUrl(path: string): string {
  return baseUrl() + path;
}

/** Deck WebSocket URL for `token`. */
export function wsUrl(token: string): string {
  const q = `/ws?token=${encodeURIComponent(token)}`;
  const base = baseUrl();
  if (base) return base.replace(/^http/, 'ws') + q;
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
  return `${proto}//${location.host}${q}`;
}

export interface PairLink {
  host: string;
  code: string;
  /** M2c hosts put their pin in the QR; older ones don't. */
  secure?: Secure;
}

/**
 * The pair QR's content (`http://<ip>:7420/#pair=123456[&fp=…&id=…&tls=7443]`) → host, code and
 * pin, or `null`. A QR with a malformed `fp` is rejected, never read as "no TLS".
 */
export function parsePairUrl(text: string): PairLink | null {
  const s = text.trim();
  const code = /(?:#|&)pair=(\d{6})(?!\d)/.exec(s)?.[1];
  if (!code) return null;
  const host = normalizeHost(s);
  if (!host) return null;
  const param = (k: string) => new RegExp(`[#&]${k}=([^&#\\s]*)`).exec(s)?.[1];
  let secure: Secure | null;
  try {
    secure = toSecure(param('fp'), param('id'), param('tls'));
  } catch {
    return null;
  }
  return secure ? { host, code, secure } : { host, code };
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
