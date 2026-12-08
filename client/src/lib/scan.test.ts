import { describe, expect, it } from 'vitest';
import { scanFlow, type ScanEnv, type ScanPlugin } from './scan';

function fakeEnv() {
  const classes = new Set<string>();
  let back: (() => void) | null = null;
  let disposed = false;
  const env: ScanEnv = {
    root: { classList: { add: (c) => classes.add(c), remove: (c) => classes.delete(c) } },
    onBack: (cb) => { back = cb; return () => { disposed = true; }; },
  };
  return { env, classes, pressBack: () => back?.(), disposed: () => disposed };
}

/** A plugin whose scan stays pending until `finish` / `cancel` (which rejects, like the real one). */
function fakePlugin() {
  let resolve!: (v: { content: string }) => void;
  let reject!: (e: unknown) => void;
  const p = { cancelCalls: 0, opts: undefined as unknown };
  const plugin: ScanPlugin = {
    qrFormat: 'qr',
    scan: (o) => { p.opts = o; return new Promise((res, rej) => { resolve = res; reject = rej; }); },
    cancel: async () => { p.cancelCalls++; reject(new Error('cancelled')); },
  };
  return { plugin, p, finish: (content: string) => resolve({ content }) };
}

describe('scanFlow', () => {
  it('scans windowed for QR codes and shows the scanning class meanwhile', async () => {
    const { env, classes } = fakeEnv();
    const f = fakePlugin();
    const h = scanFlow(f.plugin, env);
    expect(classes.has('scanning')).toBe(true);
    expect(f.p.opts).toEqual({ windowed: true, formats: ['qr'] });
    f.finish('http://192.168.1.5:7420/#pair=123456');
    expect(await h.result).toEqual({ host: 'http://192.168.1.5:7420', code: '123456' });
    expect(classes.has('scanning')).toBe(false);
  });

  it('cancel() resolves { cancelled } and restores the page', async () => {
    const { env, classes, disposed } = fakeEnv();
    const f = fakePlugin();
    const h = scanFlow(f.plugin, env);
    h.cancel();
    expect(await h.result).toEqual({ cancelled: true });
    expect(f.p.cancelCalls).toBe(1);
    expect(classes.has('scanning')).toBe(false);
    expect(disposed()).toBe(true);
  });

  it('Android Back cancels', async () => {
    const { env, classes, pressBack } = fakeEnv();
    const f = fakePlugin();
    const h = scanFlow(f.plugin, env);
    pressBack();
    expect(await h.result).toEqual({ cancelled: true });
    expect(classes.has('scanning')).toBe(false);
  });

  it('a foreign QR is invalid, not an error', async () => {
    const { env } = fakeEnv();
    const f = fakePlugin();
    const h = scanFlow(f.plugin, env);
    f.finish('https://example.com/');
    expect(await h.result).toEqual({ invalid: true });
  });

  it('a plugin failure rejects and still restores the page', async () => {
    const { env, classes } = fakeEnv();
    const h = scanFlow(
      { qrFormat: 'qr', scan: () => Promise.reject(new Error('no camera')), cancel: async () => {} },
      env,
    );
    await expect(h.result).rejects.toThrow('no camera');
    expect(classes.has('scanning')).toBe(false);
  });
});
