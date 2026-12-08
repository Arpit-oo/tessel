import { afterEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.fn(async (cmd: string, _args?: unknown): Promise<unknown> => {
  if (cmd.endsWith('|check_permissions')) return { notifications: 'prompt' };
  if (cmd.endsWith('|take_open_request')) return { req_id: 'r7' };
  return null;
});
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

import { startNotify, stopNotify, takeOpenRequest } from './notify';

const storage = (host: string | null, extra: Record<string, string> = {}) => ({
  getItem: (k: string) => (k === 'tessel.host' ? host : (extra[k] ?? null)),
});

describe('notify glue', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    invoke.mockClear();
  });

  it('does nothing in the browser', async () => {
    vi.stubGlobal('window', {});
    vi.stubGlobal('localStorage', storage('http://10.0.0.2:7420'));
    await startNotify('tok');
    await stopNotify();
    expect(await takeOpenRequest()).toBeNull();
    expect(invoke).not.toHaveBeenCalled();
  });

  it('starts the service with the stored host and token, then asks for the permission', async () => {
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    vi.stubGlobal('localStorage', storage('192.168.1.5'));
    await startNotify('tok');
    expect(invoke.mock.calls.map((c) => c[0])).toEqual([
      'plugin:tessel-notify|start',
      'plugin:tessel-notify|check_permissions',
      'plugin:tessel-notify|request_permissions',
    ]);
    expect(invoke.mock.calls[0][1]).toEqual({ host: 'http://192.168.1.5:7420', token: 'tok' });
  });

  it('with a pin, connects the service over TLS to the TLS port and hands it the pin', async () => {
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    const fp = 'B'.repeat(43);
    vi.stubGlobal('localStorage', storage('http://192.168.1.5:7420', { 'tessel.fp': fp, 'tessel.tlsPort': '7443' }));
    await startNotify('tok');
    expect(invoke.mock.calls[0]).toEqual(['plugin:tessel-notify|start', { host: 'https://192.168.1.5:7443', pin: fp, token: 'tok' }]);
    invoke.mockClear();
    vi.stubGlobal('localStorage', storage('http://192.168.1.5:7420', { 'tessel.fp': fp, 'tessel.hostId': 'host-id_123' }));
    await startNotify('tok');
    expect(invoke.mock.calls[0][1]).toEqual({ host: 'https://192.168.1.5:7443', pin: fp, id: 'host-id_123', token: 'tok' });
  });

  it('never starts it on plain HTTP when the stored pin is damaged', async () => {
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    vi.stubGlobal('localStorage', storage('http://192.168.1.5:7420', { 'tessel.fp': 'oops' }));
    await startNotify('tok');
    expect(invoke).not.toHaveBeenCalled();
  });

  it('skips the start without a host and never throws', async () => {
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    vi.stubGlobal('localStorage', storage(null));
    await startNotify('tok');
    expect(invoke).not.toHaveBeenCalled();
    vi.stubGlobal('localStorage', storage('http://h:7420'));
    invoke.mockRejectedValueOnce(new Error('no plugin'));
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    await expect(startNotify('tok')).resolves.toBeUndefined();
    warn.mockRestore();
  });

  it('stops and reads the open request in the app', async () => {
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    await stopNotify();
    expect(invoke).toHaveBeenCalledWith('plugin:tessel-notify|stop', undefined);
    expect(await takeOpenRequest()).toBe('r7');
  });
});
