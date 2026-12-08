/**
 * Locked-tablet approvals (Android app only). The native `tessel-notify` plugin runs a foreground
 * service with its own notify-role WebSocket to the host: Claude permission requests become
 * notifications with Allow / Deny while the deck is not on screen. Started whenever the app has a
 * pairing, stopped on unpair / switch PC. Every call is a no-op in the browser.
 */
import { getHost, isApp } from './host';

type Core = typeof import('@tauri-apps/api/core');
let core: Promise<Core> | null = null;

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  core ??= import('@tauri-apps/api/core');
  const { invoke } = await core;
  return invoke<T>(`plugin:tessel-notify|${cmd}`, args);
}

/** Start (or re-point) the service for `token` on the stored host; asks for the notification
 * permission the first time (Android 13+). Never throws. */
export async function startNotify(token: string): Promise<void> {
  const host = getHost();
  if (!isApp() || !host || !token) return;
  try {
    await call('start', { host, token });
    const p = await call<{ notifications?: string } | null>('check_permissions');
    if (p?.notifications === 'prompt') await call('request_permissions', { permissions: ['notifications'] });
  } catch (e) {
    console.warn('tessel-notify: start failed', e);
  }
}

/** Stop the service and forget its pairing. Never throws. */
export async function stopNotify(): Promise<void> {
  if (!isApp()) return;
  try {
    await call('stop');
  } catch (e) {
    console.warn('tessel-notify: stop failed', e);
  }
}

/** The request id whose notification ("Allow…") opened the app, once; `null` if none. */
export async function takeOpenRequest(): Promise<string | null> {
  if (!isApp()) return null;
  try {
    const r = await call<{ req_id?: string | null } | null>('take_open_request');
    return r?.req_id ?? null;
  } catch {
    return null;
  }
}
