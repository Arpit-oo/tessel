import { afterEach, describe, expect, it, vi } from 'vitest';

const invoke = vi.fn(async (cmd: string, _args?: unknown): Promise<unknown> => {
  if (cmd === 'relay_start') return { base: 'http://127.0.0.1:40001' };
  return null;
});
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

import { apiUrl, getHost, getRelayBase, getSecure, setHost, setSecure } from './host';
import { TOKEN_KEY } from './ws';
import { ensureRelay, hostName, movedHost, RELAY_FAIL_NOTICE, relayStartFailed, startRelay, stopRelay } from './relay';

function memStorage() {
  const m = new Map<string, string>();
  return {
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, String(v)),
    removeItem: (k: string) => void m.delete(k),
  };
}

const FP = 'A'.repeat(43);

describe('relay glue', () => {
  afterEach(async () => {
    await stopRelay();
    vi.unstubAllGlobals();
    invoke.mockClear();
  });

  it('starts the relay with the PC address, TLS port, pin and id, then uses it', async () => {
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    vi.stubGlobal('localStorage', memStorage());
    setHost('192.168.1.5');
    setSecure({ fp: FP, id: 'host-id_123', tlsPort: 7443 });
    expect(await ensureRelay()).toBe(true);
    expect(invoke).toHaveBeenCalledWith('relay_start', { host: '192.168.1.5', port: 7443, fp: FP, id: 'host-id_123' });
    expect(getRelayBase()).toBe('http://127.0.0.1:40001');
    expect(apiUrl('/api/whoami')).toBe('http://127.0.0.1:40001/api/whoami');
  });

  it('does nothing for a pairing without a pin, or in the browser', async () => {
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    vi.stubGlobal('localStorage', memStorage());
    setHost('192.168.1.5');
    expect(await ensureRelay()).toBe(true);
    vi.stubGlobal('window', {});
    expect(await ensureRelay()).toBe(true);
    await stopRelay();
    expect(invoke).not.toHaveBeenCalled();
  });

  it('a failed start drops the token (so Pair opens) but keeps the host and pin', () => {
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    vi.stubGlobal('localStorage', memStorage());
    setHost('192.168.1.5');
    setSecure({ fp: FP, id: null, tlsPort: 7443 });
    localStorage.setItem(TOKEN_KEY, 'tok');
    expect(relayStartFailed()).toBe(RELAY_FAIL_NOTICE);
    expect(localStorage.getItem(TOKEN_KEY)).toBeNull();
    expect(getHost()).toBe('http://192.168.1.5:7420');
    expect(getSecure()?.fp).toBe(FP);
  });

  it('reports a relay that cannot start, and leaves no base set', async () => {
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    vi.stubGlobal('localStorage', memStorage());
    setHost('192.168.1.5');
    setSecure({ fp: FP, id: null, tlsPort: 7443 });
    invoke.mockRejectedValueOnce(new Error('bad fp'));
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {});
    expect(await ensureRelay()).toBe(false);
    warn.mockRestore();
    expect(getRelayBase()).toBeNull();
    expect(apiUrl('/x')).toBe('http://127.0.0.1:9/x');
  });

  it('startRelay strips brackets from IPv6 hosts', async () => {
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    await startRelay('http://[fe80::1]:7420', { fp: FP, id: null, tlsPort: 9443 });
    expect(invoke).toHaveBeenCalledWith('relay_start', { host: 'fe80::1', port: 9443, fp: FP, id: null });
  });
});

describe('address helpers', () => {
  it('hostName', () => {
    expect(hostName('http://192.168.1.5:7420')).toBe('192.168.1.5');
    expect(hostName('http://[fe80::1]:7420')).toBe('fe80::1');
  });
  it('movedHost keeps the plain port and takes the new address', () => {
    expect(movedHost('http://192.168.1.5:7420', { host: '192.168.1.77', port: 7443 })).toBe('http://192.168.1.77:7420');
    expect(movedHost('http://192.168.1.5:8000', { host: '10.0.0.3', port: 7443 })).toBe('http://10.0.0.3:8000');
    expect(movedHost('', { host: '10.0.0.3', port: 7443 })).toBe('http://10.0.0.3:7420');
  });
});
