import { describe, expect, it } from 'vitest';
import { btFailure, describeBt, normalizeStatus, sortDevices } from './bluetooth';

describe('bluetooth', () => {
  it('normalizes status from the plugin', () => {
    expect(normalizeStatus(null).state).toBe('off');
    expect(normalizeStatus({ state: 'weird' as never }).state).toBe('off');
    const s = normalizeStatus({ state: 'up', name: 'DESK', address: 'AA:BB:CC:DD:EE:FF', port_busy: true });
    expect(s).toEqual({ state: 'up', name: 'DESK', address: 'AA:BB:CC:DD:EE:FF', error: null, port_busy: true });
  });

  it('puts PC-looking devices first', () => {
    const got = sortDevices([
      { name: 'Mivi Roam', address: '1' },
      { name: 'Galaxy Watch', address: '2' },
      { name: 'ARPIT-LAPTOP', address: '3' },
      { name: 'Air buds', address: '4' },
    ]).map((d) => d.address);
    expect(got[0]).toBe('3');
    expect(got.slice(1)).toEqual(['4', '2', '1']);
  });

  it('puts computers by device class first, even with plain names', () => {
    const got = sortDevices([
      { name: 'Airdopes', address: '1' },
      { name: 'ARPIT-LAPTOP', address: '2' },
      { name: 'BELLA', address: '3', computer: true },
    ]).map((d) => d.address);
    expect(got).toEqual(['3', '2', '1']);
  });

  it('describes states', () => {
    const base = normalizeStatus({ name: 'DESK' });
    expect(describeBt({ ...base, state: 'up' })).toBe('Connected to DESK over Bluetooth');
    expect(describeBt({ ...base, state: 'up', port_busy: true })).toMatch(/USB cable/);
    expect(describeBt({ ...base, state: 'connecting' })).toBe('Connecting to DESK…');
    expect(describeBt({ ...base, state: 'bluetooth_off' })).toMatch(/Bluetooth is off/);
    expect(btFailure({ ...base, state: 'connecting' })).toMatch(/Is Tessel running/);
    expect(btFailure({ ...base, state: 'no_permission' })).toMatch(/Nearby devices/);
  });
});
