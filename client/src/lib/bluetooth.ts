/**
 * Bluetooth link (Android app only). The native `tessel-notify` plugin runs `BtLink`: a secure
 * RFCOMM connection to a PC already paired in Android's Bluetooth settings, which serves this
 * device's `127.0.0.1:7420` and `:7443` like a wireless `adb reverse`. So a Bluetooth pairing is
 * an ordinary typed-address pairing to `127.0.0.1` (TLS, key pinned from the PC's answer), and the
 * same pairing also works over a USB cable. Every call is a no-op (or empty) in the browser.
 */
import { isApp } from './host';

/** The address the app pairs with over Bluetooth (the link listens there). */
export const BT_HOST = '127.0.0.1';

export type BtState = 'off' | 'connecting' | 'up' | 'no_permission' | 'no_adapter' | 'bluetooth_off';

export interface BtStatus {
  state: BtState;
  address: string | null;
  name: string | null;
  error: string | null;
  port_busy: boolean;
}

export interface BtDevice {
  name: string;
  address: string;
  /** Android reports the device class as a computer. */
  computer?: boolean;
}

const OFF: BtStatus = { state: 'off', address: null, name: null, error: null, port_busy: false };

type Core = typeof import('@tauri-apps/api/core');
let core: Promise<Core> | null = null;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  core ??= import('@tauri-apps/api/core');
  const { invoke } = await core;
  return invoke<T>(`plugin:tessel-notify|${cmd}`, args);
}

/** Ask for Android's "Nearby devices" permission if needed. `true` when granted. */
export async function btPermission(): Promise<boolean> {
  if (!isApp()) return false;
  const r = await call<{ state?: string } | null>('bt_permission');
  return r?.state === 'granted';
}

/** Devices paired in Android's Bluetooth settings, PC-looking names first. */
export async function btDevices(): Promise<BtDevice[]> {
  if (!isApp()) return [];
  const r = await call<{ devices?: BtDevice[] } | null>('bt_devices');
  return sortDevices(r?.devices ?? []);
}

export async function btStart(d: BtDevice): Promise<BtStatus> {
  return normalizeStatus(await call<Partial<BtStatus> | null>('bt_start', { address: d.address, name: d.name }));
}

export async function btStop(): Promise<void> {
  if (!isApp()) return;
  try {
    await call('bt_stop');
  } catch (e) {
    console.warn('bluetooth: stop failed', e);
  }
}

export async function btStatus(): Promise<BtStatus> {
  if (!isApp()) return OFF;
  try {
    return normalizeStatus(await call<Partial<BtStatus> | null>('bt_status'));
  } catch {
    return OFF;
  }
}

/** Poll until the link is up, it can't come up, or `ms` passes. Resolves to the last status. */
export async function waitForLink(ms = 20_000, every = 500): Promise<BtStatus> {
  const until = Date.now() + ms;
  let s = await btStatus();
  while (s.state === 'connecting' && Date.now() < until) {
    await new Promise((r) => setTimeout(r, every));
    s = await btStatus();
  }
  return s;
}

const STATES: BtState[] = ['off', 'connecting', 'up', 'no_permission', 'no_adapter', 'bluetooth_off'];

export function normalizeStatus(r: Partial<BtStatus> | null | undefined): BtStatus {
  if (!r) return OFF;
  return {
    state: STATES.includes(r.state as BtState) ? (r.state as BtState) : 'off',
    address: typeof r.address === 'string' ? r.address : null,
    name: typeof r.name === 'string' ? r.name : null,
    error: typeof r.error === 'string' ? r.error : null,
    port_busy: r.port_busy === true,
  };
}

const PC_NAME = /desktop|laptop|pc\b|windows|book|-pc|thinkpad|vivobook|zenbook|ideapad|legion|omen|pavilion|rog|tuf|dell|hp|lenovo|asus|acer|msi/i;

/** Computers (by device class, else by name) first, then alphabetical. Headphones and watches sink. */
export function sortDevices(list: BtDevice[]): BtDevice[] {
  const rank = (d: BtDevice) => (d.computer ? 0 : PC_NAME.test(d.name) ? 1 : 2);
  return [...list].sort((a, b) => rank(a) - rank(b) || a.name.localeCompare(b.name));
}

/** One line for the connect screen and Settings. */
export function describeBt(s: BtStatus): string {
  const pc = s.name || 'your PC';
  switch (s.state) {
    case 'up':
      return s.port_busy ? `Connected to ${pc} (USB cable in use meanwhile)` : `Connected to ${pc} over Bluetooth`;
    case 'connecting':
      return `Connecting to ${pc}…`;
    case 'bluetooth_off':
      return 'Bluetooth is off. Turn it on in Android settings.';
    case 'no_permission':
      return 'Allow "Nearby devices" for Tessel in Android settings.';
    case 'no_adapter':
      return 'This device has no Bluetooth.';
    default:
      return 'Bluetooth off';
  }
}

/** Why connecting failed, in words, for the connect screen. */
export function btFailure(s: BtStatus): string {
  if (s.state !== 'connecting') return describeBt(s);
  return `Couldn't reach ${s.name || 'your PC'} over Bluetooth. Is Tessel running on it, with Bluetooth on?`;
}
