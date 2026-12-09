import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  apiUrl, clearHost, displayHost, FP_KEY, getHost, getPinSource, getSecure, HOST_KEY, isApp, mediaUrl, NO_ROUTE, normalizeHost,
  parsePairUrl, selectBase, setHost, setRelayBase, setSecure, USB_HOST, usesTls, wsUrl,
} from './host';

function memStorage() {
  const m = new Map<string, string>();
  return {
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, String(v)),
    removeItem: (k: string) => void m.delete(k),
  };
}

describe('normalizeHost', () => {
  it.each([
    ['192.168.1.5', 'http://192.168.1.5:7420'],
    ['192.168.1.5:7420', 'http://192.168.1.5:7420'],
    ['  192.168.1.5:8000  ', 'http://192.168.1.5:8000'],
    ['http://192.168.1.5:7420/', 'http://192.168.1.5:7420'],
    ['http://192.168.1.5:7420/#pair=123456', 'http://192.168.1.5:7420'],
    ['http://192.168.1.5/some/path?x=1', 'http://192.168.1.5:7420'],
    ['https://my-pc.local', 'https://my-pc.local:7420'],
    ['HTTP://My-PC.local:7420', 'http://my-pc.local:7420'],
    ['localhost:7420', 'http://localhost:7420'],
    ['localhost', 'http://localhost:7420'],
    ['[fe80::1]', 'http://[fe80::1]:7420'],
    ['[fe80::1]:9000', 'http://[fe80::1]:9000'],
    ['http://192.168.1.5:80', 'http://192.168.1.5'], // explicit default port is kept as given
  ])('%s → %s', (input, out) => {
    expect(normalizeHost(input)).toBe(out);
  });

  it.each(['', '   ', 'ftp://192.168.1.5', 'http://', 'not a host', 'javascript:alert(1)', '192.168.1.5:99999'])(
    'rejects %j',
    (input) => {
      expect(normalizeHost(input)).toBeNull();
    },
  );
});

describe('displayHost', () => {
  it('drops the http scheme, keeps https', () => {
    expect(displayHost('http://192.168.1.5:7420')).toBe('192.168.1.5:7420');
    expect(displayHost('https://pc.local:7420')).toBe('https://pc.local:7420');
    expect(displayHost('')).toBe('');
  });
});

describe('parsePairUrl', () => {
  it('reads host and code from the QR link', () => {
    expect(parsePairUrl('http://192.168.1.5:7420/#pair=123456')).toEqual({ host: 'http://192.168.1.5:7420', code: '123456' });
    expect(parsePairUrl('  http://10.0.0.2:7420/#x=1&pair=000042\n')).toEqual({ host: 'http://10.0.0.2:7420', code: '000042' });
  });
  it('adds the default port when the link has none', () => {
    expect(parsePairUrl('192.168.1.5#pair=123456')).toEqual({ host: 'http://192.168.1.5:7420', code: '123456' });
  });
  it('rejects links without a 6-digit code or with a foreign scheme', () => {
    expect(parsePairUrl('http://192.168.1.5:7420/')).toBeNull();
    expect(parsePairUrl('http://192.168.1.5:7420/#pair=12345')).toBeNull();
    expect(parsePairUrl('http://192.168.1.5:7420/#pair=1234567')).toBeNull();
    expect(parsePairUrl('ftp://192.168.1.5/#pair=123456')).toBeNull();
    expect(parsePairUrl('hello')).toBeNull();
    expect(parsePairUrl('')).toBeNull();
  });
});

describe('browser mode', () => {
  beforeEach(() => {
    vi.stubGlobal('window', {});
    vi.stubGlobal('localStorage', memStorage());
    vi.stubGlobal('location', { protocol: 'https:', host: 'pc:7420' });
  });
  afterEach(() => vi.unstubAllGlobals());

  it('uses relative URLs and ignores a stored host', () => {
    localStorage.setItem(HOST_KEY, 'http://1.2.3.4:7420');
    expect(isApp()).toBe(false);
    expect(getHost()).toBe('');
    expect(apiUrl('/api/pair')).toBe('/api/pair');
    expect(wsUrl('a b')).toBe('wss://pc:7420/ws?token=a%20b');
  });
});

describe('app mode', () => {
  beforeEach(() => {
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    vi.stubGlobal('localStorage', memStorage());
    vi.stubGlobal('location', { protocol: 'http:', host: 'tauri.localhost' });
  });
  afterEach(() => vi.unstubAllGlobals());

  it('has no host until one is set', () => {
    expect(isApp()).toBe(true);
    expect(getHost()).toBe('');
  });

  it('stores the normalized host and builds absolute URLs', () => {
    expect(setHost('192.168.1.5')).toBe('http://192.168.1.5:7420');
    expect(localStorage.getItem(HOST_KEY)).toBe('http://192.168.1.5:7420');
    expect(getHost()).toBe('http://192.168.1.5:7420');
    expect(apiUrl('/api/whoami?token=x')).toBe('http://192.168.1.5:7420/api/whoami?token=x');
    expect(wsUrl('t')).toBe('ws://192.168.1.5:7420/ws?token=t');
    setHost('https://pc.local:9000');
    expect(wsUrl('t')).toBe('wss://pc.local:9000/ws?token=t');
  });

  it('refuses an invalid host and keeps the old one', () => {
    setHost('10.0.0.1');
    expect(setHost('ftp://nope')).toBeNull();
    expect(getHost()).toBe('http://10.0.0.1:7420');
  });

  it('normalizes a hand-edited stored value and clears', () => {
    localStorage.setItem(HOST_KEY, '10.0.0.9/');
    expect(getHost()).toBe('http://10.0.0.9:7420');
    localStorage.setItem(HOST_KEY, 'garbage value');
    expect(getHost()).toBe('');
    setHost('10.0.0.1');
    clearHost();
    expect(getHost()).toBe('');
    expect(localStorage.getItem(HOST_KEY)).toBeNull();
  });
});

describe('mediaUrl', () => {
  const file = `${'a'.repeat(64)}.jpg`;
  afterEach(() => vi.unstubAllGlobals());

  it('is relative in the browser, with the token', () => {
    vi.stubGlobal('window', {});
    vi.stubGlobal('localStorage', memStorage());
    localStorage.setItem('tessel.token', 'tok en');
    expect(mediaUrl(file)).toBe(`/media/${file}?token=tok%20en`);
  });

  it('is absolute in the app, with the token', () => {
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    vi.stubGlobal('localStorage', memStorage());
    setHost('192.168.1.5');
    localStorage.setItem('tessel.token', 'abc');
    expect(mediaUrl(file)).toBe(`http://192.168.1.5:7420/media/${file}?token=abc`);
  });
});

const FP = 'q'.repeat(20) + '_-' + 'Z9'.repeat(10) + 'x'; // 43 base64url chars

describe('parsePairUrl with a pin (M2c)', () => {
  it('reads fp, id and TLS port', () => {
    expect(parsePairUrl(`http://192.168.1.5:7420/#pair=123456&fp=${FP}&id=host-id_123&tls=7443`)).toEqual({
      host: 'http://192.168.1.5:7420',
      code: '123456',
      secure: { fp: FP, id: 'host-id_123', tlsPort: 7443 },
    });
  });
  it('defaults the TLS port and drops a malformed id', () => {
    expect(parsePairUrl(`http://10.0.0.2:7420/#pair=000042&fp=${FP}&id=x`)?.secure).toEqual({ fp: FP, id: null, tlsPort: 7443 });
  });
  it('rejects a QR whose fp or TLS port is damaged rather than pairing without TLS', () => {
    expect(parsePairUrl(`http://192.168.1.5:7420/#pair=123456&fp=${FP.slice(1)}`)).toBeNull();
    expect(parsePairUrl(`http://192.168.1.5:7420/#pair=123456&fp=${FP}=`)).toBeNull();
    expect(parsePairUrl(`http://192.168.1.5:7420/#pair=123456&fp=${FP}&tls=99999`)).toBeNull();
  });
});

describe('selectBase', () => {
  it('is relative in the browser whatever is stored', () => {
    expect(selectBase({ app: false, tls: true, relay: 'http://127.0.0.1:5000', host: 'http://h:7420' })).toBe('');
  });
  it('uses the relay when the app has a pin', () => {
    expect(selectBase({ app: true, tls: true, relay: 'http://127.0.0.1:5000', host: 'http://h:7420' })).toBe('http://127.0.0.1:5000');
  });
  it('never falls back to plain HTTP while the relay is not up', () => {
    expect(selectBase({ app: true, tls: true, relay: null, host: 'http://h:7420' })).toBe(NO_ROUTE);
  });
  it('uses the stored host for pairings without a pin (before M2c, or USB)', () => {
    expect(selectBase({ app: true, tls: false, relay: null, host: 'http://h:7420' })).toBe('http://h:7420');
  });
});

describe('app mode with a pin', () => {
  beforeEach(() => {
    vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
    vi.stubGlobal('localStorage', memStorage());
    vi.stubGlobal('location', { protocol: 'http:', host: 'tauri.localhost' });
  });
  afterEach(() => {
    setRelayBase(null);
    vi.unstubAllGlobals();
  });

  it('routes API and WebSocket through the relay', () => {
    setHost('192.168.1.5');
    setSecure({ fp: FP, id: 'host-id_123', tlsPort: 7443 });
    expect(usesTls()).toBe(true);
    expect(apiUrl('/api/whoami')).toBe(`${NO_ROUTE}/api/whoami`);
    setRelayBase('http://127.0.0.1:41234');
    expect(apiUrl('/api/whoami')).toBe('http://127.0.0.1:41234/api/whoami');
    expect(wsUrl('t')).toBe('ws://127.0.0.1:41234/ws?token=t');
    // Settings and the notify service still see the PC's own address.
    expect(getHost()).toBe('http://192.168.1.5:7420');
  });

  it('keeps an old pairing (no pin) on plain HTTP, and USB too', () => {
    setHost('192.168.1.5');
    expect(usesTls()).toBe(false);
    expect(apiUrl('/x')).toBe('http://192.168.1.5:7420/x');
    setHost(USB_HOST);
    setSecure({ fp: FP, id: null, tlsPort: 7443 });
    expect(usesTls()).toBe(false);
  });

  it('treats a damaged stored pin as TLS (no plain fallback)', () => {
    setHost('192.168.1.5');
    localStorage.setItem(FP_KEY, 'garbage');
    expect(getSecure()).toEqual({ fp: '', id: null, tlsPort: 7443 });
    expect(usesTls()).toBe(true);
    expect(apiUrl('/x')).toBe(`${NO_ROUTE}/x`);
  });

  it('remembers how the pin was learned; unknown reads as the weaker claim', () => {
    setHost('192.168.1.5');
    setSecure({ fp: FP, id: null, tlsPort: 7443 });
    expect(getPinSource()).toBe('pairing');
    setSecure({ fp: FP, id: null, tlsPort: 7443 }, 'qr');
    expect(getPinSource()).toBe('qr');
    setSecure({ fp: FP, id: 'host-id_123', tlsPort: 7443 }); // re-pair with the stored pin keeps it
    expect(getPinSource()).toBe('qr');
  });

  it('forgets the pin with the host', () => {
    setHost('192.168.1.5');
    setSecure({ fp: FP, id: 'host-id_123', tlsPort: 7443 }, 'qr');
    clearHost();
    expect(getPinSource()).toBe('pairing');
    expect(getSecure()).toBeNull();
    expect(localStorage.getItem(FP_KEY)).toBeNull();
  });
});
