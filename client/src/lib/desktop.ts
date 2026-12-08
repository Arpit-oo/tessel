/**
 * PC settings window (the editor in the PC's browser, `http://127.0.0.1:7421/settings`): the
 * device-shaped preview's size and zoom, the keyboard shortcuts, and the loopback socket URL.
 */
import type { DeviceViewport, Orientation } from './protocol';

/** A device that never reported its screen: a 16:10 tablet. */
export const DEFAULT_VIEWPORT = { w: 1920, h: 1200 } as const;

/** Space kept around the preview inside its canvas, px (bezel, and the shortcut hints below it). */
export const PREVIEW_MARGIN = 56;

/**
 * The preview frame (CSS px of the device's screen) for `orientation`: the device's last reported
 * screen turned to that orientation, else 1920 × 1200.
 */
export function previewSize(viewport: Pick<DeviceViewport, 'w' | 'h'> | null | undefined, orientation: Orientation): { w: number; h: number } {
  const v = viewport && viewport.w > 0 && viewport.h > 0 ? viewport : DEFAULT_VIEWPORT;
  const long = Math.max(v.w, v.h);
  const short = Math.min(v.w, v.h);
  return orientation === 'portrait' ? { w: short, h: long } : { w: long, h: short };
}

/** The orientation a device was last seen in (landscape when it never reported). */
export function naturalOrientation(viewport: Pick<DeviceViewport, 'w' | 'h'> | null | undefined): Orientation {
  return viewport && viewport.h > viewport.w ? 'portrait' : 'landscape';
}

/** Zoom that fits `frame` into a `box` (minus a margin on every side), never above 1.5×. */
export function fitScale(frame: { w: number; h: number }, box: { w: number; h: number }, margin = PREVIEW_MARGIN): number {
  if (frame.w <= 0 || frame.h <= 0) return 1;
  const s = Math.min((box.w - 2 * margin) / frame.w, (box.h - 2 * margin) / frame.h, 1.5);
  return Number.isFinite(s) && s > 0.05 ? s : 0.05;
}

export type Shortcut = 'undo' | 'redo' | 'delete' | 'edit' | 'deselect';

/**
 * The editor command for a key press: Ctrl/⌘+Z undo, Ctrl/⌘+Shift+Z or Ctrl+Y redo, Delete or
 * Backspace delete the selected card, Enter edits it, Esc lets go of it. `null` for anything else,
 * and always while typing in a field (`typing`), so text editing keeps its own keys.
 */
export function shortcutOf(
  e: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey'>,
  typing = false,
): Shortcut | null {
  if (typing || e.altKey) return null;
  const mod = e.ctrlKey || e.metaKey;
  const key = e.key.length === 1 ? e.key.toLowerCase() : e.key;
  if (mod && key === 'z') return e.shiftKey ? 'redo' : 'undo';
  if (mod && key === 'y' && !e.shiftKey) return 'redo';
  if (mod || e.shiftKey) return null;
  if (key === 'Delete' || key === 'Backspace') return 'delete';
  if (key === 'Enter') return 'edit';
  if (key === 'Escape') return 'deselect';
  return null;
}

/** Focus is in something that takes text (a field, a text area, an editable element). */
export function isTyping(target: EventTarget | null): boolean {
  const el = target as (HTMLElement & { type?: string }) | null;
  if (!el || typeof el.tagName !== 'string') return false;
  if (el.isContentEditable) return true;
  if (el.tagName === 'TEXTAREA' || el.tagName === 'SELECT') return true;
  return el.tagName === 'INPUT' && !['button', 'checkbox', 'radio', 'range', 'color', 'submit', 'reset'].includes(el.type ?? 'text');
}

/** The PC editor's WebSocket on the loopback listener (no token: the host only lets local pages in). */
export function localWsUrl(): string {
  const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
  return `${proto}//${location.host}/ws-local`;
}

/** `1340 × 800` (and `· 1.5×` when the pixel ratio isn't 1). */
export function describeViewport(v: DeviceViewport | null | undefined): string {
  if (!v) return 'Screen size not reported yet';
  const dpr = Math.round(v.dpr * 100) / 100;
  return `${v.w} × ${v.h}${dpr !== 1 ? ` · ${dpr}×` : ''}`;
}
