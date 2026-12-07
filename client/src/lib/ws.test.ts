import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { backoffMs, connectDeck } from './ws';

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
