import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { backoffMs, connectDeck, pair } from './ws';

describe('reconnect backoff', () => {
  it('starts at 500 ms, doubles, caps at 5 s', () => {
    expect([0, 1, 2, 3, 4, 5, 50].map(backoffMs)).toEqual([500, 1000, 2000, 4000, 5000, 5000, 5000]);
  });
});

describe('visibility', () => {
  class FakeWS {
    static OPEN = 1;
    static all: FakeWS[] = [];
    readyState = 0;
    binaryType = '';
    closed = false;
    onopen?: () => void;
    onclose?: () => void;
    onmessage?: (e: unknown) => void;
    constructor(public url: string) { FakeWS.all.push(this); }
    close() { this.closed = true; this.readyState = 3; queueMicrotask(() => this.onclose?.()); }
    open() { this.readyState = 1; this.onopen?.(); }
  }
  let doc: EventTarget & { visibilityState: string };
  let win: EventTarget;

  beforeEach(() => {
    FakeWS.all = [];
    doc = Object.assign(new EventTarget(), { visibilityState: 'visible' });
    win = new EventTarget();
    vi.stubGlobal('WebSocket', FakeWS);
    vi.stubGlobal('document', doc);
    vi.stubGlobal('window', win);
    vi.stubGlobal('location', { protocol: 'http:', host: 'pc:7420' });
  });
  afterEach(() => vi.unstubAllGlobals());

  const setVis = (v: string) => {
    doc.visibilityState = v;
    doc.dispatchEvent(new Event('visibilitychange'));
  };
  const tick = () => new Promise((r) => setTimeout(r, 0));

  it('closes_ws_when_hidden', async () => {
    const statuses: string[] = [];
    const s = connectDeck('t', { onMessage() {}, onStatus: (x) => statuses.push(x), onUnauthorized() {} });
    FakeWS.all[0].open();
    setVis('hidden');
    await tick();
    expect(FakeWS.all[0].closed).toBe(true);
    expect(statuses).toEqual(['connecting', 'open']); // no reconnecting pill
    await new Promise((r) => setTimeout(r, 700)); // longer than the first backoff
    expect(FakeWS.all.length).toBe(1);
    s.close();
  });

  it('uses_relative_urls_in_browser', async () => {
    const s = connectDeck('t k', { onMessage() {}, onStatus() {}, onUnauthorized() {} });
    expect(FakeWS.all[0].url).toBe('ws://pc:7420/ws?token=t%20k');
    s.close();
  });

  it('uses_stored_host_in_app_and_asks_it_about_the_token', async () => {
    vi.stubGlobal('window', Object.assign(win, { __TAURI_INTERNALS__: {} }));
    const store = new Map([['tessel.host', 'http://10.0.0.7:7420']]);
    vi.stubGlobal('localStorage', { getItem: (k: string) => store.get(k) ?? null });
    const fetchMock = vi.fn(async () => ({ status: 401 }));
    vi.stubGlobal('fetch', fetchMock);
    let unauthorized = false;
    const s = connectDeck('t', { onMessage() {}, onStatus() {}, onUnauthorized: () => (unauthorized = true) });
    expect(FakeWS.all[0].url).toBe('ws://10.0.0.7:7420/ws?token=t');
    FakeWS.all[0].onclose?.(); // handshake failed
    await tick();
    expect(fetchMock).toHaveBeenCalledWith('http://10.0.0.7:7420/api/whoami?token=t', { cache: 'no-store' });
    expect(unauthorized).toBe(true);
    s.close();
  });

  it('closes_ws_on_pagehide', async () => {
    const s = connectDeck('t', { onMessage() {}, onStatus() {}, onUnauthorized() {} });
    FakeWS.all[0].open();
    win.dispatchEvent(new Event('pagehide'));
    expect(FakeWS.all[0].closed).toBe(true);
    s.close();
  });

  it('reconnects_when_visible', async () => {
    const statuses: string[] = [];
    const s = connectDeck('t', { onMessage() {}, onStatus: (x) => statuses.push(x), onUnauthorized() {} });
    FakeWS.all[0].open();
    setVis('hidden');
    await tick();
    setVis('visible');
    expect(FakeWS.all.length).toBe(2); // immediately, no backoff
    FakeWS.all[1].open();
    expect(statuses).toEqual(['connecting', 'open', 'open']);
    s.close();
  });
});

describe('pair', () => {
  afterEach(() => vi.unstubAllGlobals());
  const respond = (status: number, body: unknown = {}) =>
    vi.stubGlobal('fetch', vi.fn(async () => ({ ok: status < 300, status, json: async () => body })));

  it('maps host answers to messages', async () => {
    vi.stubGlobal('window', {});
    respond(200, { token: 'abc' });
    expect(await pair('123456', 'Tab')).toEqual({ token: 'abc', secure: null });
    respond(200, { token: 'abc', fp: 'C'.repeat(43), id: 'host-id_123', tls_port: 7443 });
    expect(await pair('123456', 'Tab')).toEqual({ token: 'abc', secure: { fp: 'C'.repeat(43), id: 'host-id_123', tlsPort: 7443 } });
    respond(200, { token: 'abc', fp: 'short' });
    expect(await pair('123456', 'Tab')).toHaveProperty('error');
    respond(403);
    expect(await pair('123456', 'Tab')).toEqual({ error: 'Wrong or expired code.' });
    respond(429);
    expect(await pair('123456', 'Tab')).toEqual({ error: 'Too many tries. Wait a minute.' });
    vi.stubGlobal('fetch', vi.fn(async () => { throw new TypeError('Failed to fetch'); }));
    expect(await pair('123456', 'Tab')).toEqual({ error: "Can't reach your PC. Is Tessel running?" });
  });

  it('posts to the stored host in the app and names it when unreachable', async () => {
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    vi.stubGlobal('localStorage', { getItem: (k: string) => (k === 'tessel.host' ? 'http://192.168.1.5:7420' : null) });
    const f = vi.fn(async (_url: string, _init: RequestInit) => { throw new TypeError('Failed to fetch'); });
    vi.stubGlobal('fetch', f);
    expect(await pair('123456', 'Tab')).toEqual({ error: "Can't reach 192.168.1.5:7420. Same Wi-Fi? Is Tessel running?" });
    expect(f.mock.calls[0][0]).toBe('http://192.168.1.5:7420/api/pair');
    expect(f.mock.calls[0][1].signal).toBeInstanceOf(AbortSignal);
  });
});
